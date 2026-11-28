//! Drives a ferry over a `cairn-core` [`Node`] (sans-I/O).
//!
//! The node has no message queue (R7-37): [`Node::send`] returns
//! `Err(Capped)` at the send cap and keeps no copy of the body. The ferry is
//! the queue: [`send_due`] hands each due body to `Node::send`; a body the node
//! did not take is handed back to the ferry ([`Ferry::unsent`]) and goes out
//! on a later call. Received frames go through [`receive`], which hands the
//! bodies the node delivered from the peer to the ferry's owner.
//!
//! One ferry per session instance (the session gives replay protection; the
//! ferry only dedups its own retransmissions). Build it with [`ferry_for`],
//! which binds it to the peer and to the session's pairing transcript hash
//! (`Node::session_th`, public and new at every pairing), and derives its
//! first message id from the session's send position, so ids never repeat
//! within the session, across reboots included. [`send_due`] refuses a ferry
//! bound to another peer or to none. A ferry whose session instance is gone
//! (a re-pair, whose new session starts its ids again at the bottom) is
//! stale: [`send_due`] sends and acks nothing of it and [`receive`] feeds it
//! nothing; both replace it with a fresh ferry for the current session, and
//! its queued messages are reported Failed (ruling 14 of 2026-11-23).

use alloc::vec::Vec;
use cairn_core::caps::limits;
use cairn_core::node::{Node, Output};
use cairn_core::{Capabilities, CoreError, Fingerprint, Profile};
use cairn_primitives::Entropy;
use cairn_store::Medium;

use crate::ferry::{Ferry, FerryConfig, FerryError, Outgoing, Tag};

/// Room `Node::send` keeps for a ratchet proposal: the session refuses a
/// body when `body + FRAME_OVERHEAD + 33 > max_frame` while a proposal is due
/// (`crates/cairn-core/src/session.rs`, `send_check`). The ferry stays under
/// that bound so a body is never refused for length.
pub const PROPOSAL_ROOM: usize = 33;

/// The largest body the ferry should use on `profile`, with a peer on the
/// same profile. R7-C8 (draft `docs/spec-drafts/v0.4/capabilities.md`
/// §7.8.4): a full session's user body is at most `min(max_frame - 54, peer
/// max_body) - 1` after the capability exchange, the 54 bytes already
/// holding the proposal room and the 1 the application type byte. For a
/// peer whose statement is known, `Node::max_user_body` gives the limit now.
#[must_use]
pub fn max_body(profile: &Profile) -> usize {
    let own = Capabilities::of(profile);
    limits(&own, Some(&own)).max_user_body
}

/// Bits of a message id below the epoch: a send position is `block * 32 +
/// index` with `block < 2^19` (`cairn_core::chain::MAX_BLOCK`) and 32 entries
/// a block (`ENTRIES_PER_BLOCK`), so it is below `2^24`.
const POSITION_BITS: u32 = 24;

/// Why [`ferry_for`] could not build a ferry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkError {
    /// The node holds no loaded session with this peer, or it is at the
    /// counter limit.
    NoSession,
    Ferry(FerryError),
}

/// The first message id for a new ferry to `peer`: the session's next send
/// position, `epoch << 24 | block * 32 + index`. Every id an earlier ferry of
/// this session put on the carrier is below it: each such message was sent
/// at least once, in order, and every send uses a fresh entry.
#[must_use]
pub fn first_id<M: Medium, E: Entropy>(node: &Node<M, E>, peer: &Fingerprint) -> Option<u64> {
    let (epoch, block, index) = node.send_position(peer)?;
    let position = u64::from(block)
        .checked_mul(u64::from(cairn_core::chain::ENTRIES_PER_BLOCK))?
        .checked_add(u64::from(index))?;
    if position >= 1 << POSITION_BITS {
        return None;
    }
    Some((u64::from(epoch) << POSITION_BITS) | position)
}

/// A ferry for `peer`'s session on `node`: bound to the peer and the
/// session's transcript hash, first id from [`first_id`].
///
/// # Errors
/// [`LinkError::NoSession`], or the ferry's own configuration error.
pub fn ferry_for<M: Medium, E: Entropy>(
    node: &Node<M, E>,
    peer: &Fingerprint,
    config: FerryConfig,
) -> Result<Ferry, LinkError> {
    let id = first_id(node, peer).ok_or(LinkError::NoSession)?;
    let session = node.session_th(peer).ok_or(LinkError::NoSession)?;
    let mut ferry = Ferry::new(config, id).map_err(LinkError::Ferry)?;
    ferry.bind(*peer, session);
    Ok(ferry)
}

/// How a round of sends ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SendStop {
    /// Every due body was taken.
    Done,
    /// The node said `Capped`; the rest waits for the peer to be heard.
    Capped,
    /// The node refused for another reason (unknown peer, Pending, halted,
    /// a store error). Nothing of this round after it was sent.
    Refused(CoreError),
    /// The ferry was not built by [`ferry_for`] for this peer; nothing was
    /// polled or sent.
    Unbound,
    /// The ferry's session instance is gone (re-paired or deleted). Nothing
    /// was polled or sent. When the node holds a session with the peer, the
    /// ferry was replaced by a fresh one bound to it, and the old ferry's
    /// queued messages are reported Failed.
    Stale,
}

/// Anything that owns a ferry: the bare [`crate::ferry::Ferry`] (a wallet)
/// or a [`crate::signer::Signer`].
pub trait FerryHost {
    /// What one received body gives the owner.
    type Received;
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing>;
    fn unsent(&mut self, tag: Tag);
    fn on_body(&mut self, body: &[u8], session: Option<[u8; 32]>, now_ms: u64) -> Self::Received;
    /// The ferry's configuration, for its replacement.
    fn ferry_config(&self) -> FerryConfig;
    /// The peer the ferry is bound to ([`Ferry::peer`]).
    fn bound_peer(&self) -> Option<Fingerprint>;
    /// The session instance the ferry is bound to ([`Ferry::session`]).
    fn bound_session(&self) -> Option<[u8; 32]>;
    /// Replace the ferry with `fresh`, built for the current session.
    #[doc(hidden)]
    fn renew(&mut self, fresh: Ferry);
}

impl FerryHost for crate::ferry::Ferry {
    type Received = Result<Option<Vec<u8>>, FerryError>;
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        crate::ferry::Ferry::poll(self, now_ms)
    }
    fn unsent(&mut self, tag: Tag) {
        crate::ferry::Ferry::unsent(self, tag);
    }
    fn on_body(&mut self, body: &[u8], session: Option<[u8; 32]>, now_ms: u64) -> Self::Received {
        crate::ferry::Ferry::on_body(self, body, session, now_ms)
    }
    fn ferry_config(&self) -> FerryConfig {
        self.config()
    }
    fn bound_peer(&self) -> Option<Fingerprint> {
        self.peer()
    }
    fn bound_session(&self) -> Option<[u8; 32]> {
        self.session()
    }
    fn renew(&mut self, fresh: Ferry) {
        crate::ferry::Ferry::renew(self, fresh);
    }
}

impl FerryHost for crate::signer::Signer {
    type Received = Vec<crate::signer::SignerOutput>;
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        crate::signer::Signer::poll(self, now_ms)
    }
    fn unsent(&mut self, tag: Tag) {
        crate::signer::Signer::unsent(self, tag);
    }
    fn on_body(&mut self, body: &[u8], session: Option<[u8; 32]>, now_ms: u64) -> Self::Received {
        crate::signer::Signer::on_body(self, body, session, now_ms)
    }
    fn ferry_config(&self) -> FerryConfig {
        self.ferry().config()
    }
    fn bound_peer(&self) -> Option<Fingerprint> {
        self.ferry().peer()
    }
    fn bound_session(&self) -> Option<[u8; 32]> {
        self.ferry().session()
    }
    fn renew(&mut self, fresh: Ferry) {
        self.renew_ferry(fresh);
    }
}

/// Replace `host`'s ferry by a fresh one for `peer`'s current session on
/// `node`, when there is one; otherwise the stale ferry stays, refused.
fn renew<M: Medium, E: Entropy, H: FerryHost>(host: &mut H, node: &Node<M, E>, peer: &Fingerprint) {
    if let Ok(fresh) = ferry_for(node, peer, host.ferry_config()) {
        host.renew(fresh);
    }
}

/// Send what `host`'s ferry has due to `peer` through `node`. Returns the
/// node's outputs (carrier frames, status) for the platform and how the round
/// ended. Bodies not taken are handed back to the ferry.
pub fn send_due<M: Medium, E: Entropy, H: FerryHost>(
    host: &mut H,
    node: &mut Node<M, E>,
    peer: &Fingerprint,
    now_ms: u64,
) -> (Vec<Output>, SendStop) {
    let mut outputs = Vec::new();
    if host.bound_peer() != Some(*peer) {
        return (outputs, SendStop::Unbound);
    }
    let current = node.session_th(peer);
    if current.is_none() || host.bound_session() != current {
        renew(host, node, peer);
        return (outputs, SendStop::Stale);
    }
    let mut stop = SendStop::Done;
    for item in host.poll(now_ms) {
        if stop != SendStop::Done {
            host.unsent(item.tag);
            continue;
        }
        match node.send(peer, &item.body) {
            Ok(out) => outputs.extend(out),
            Err(CoreError::Capped) => {
                stop = SendStop::Capped;
                host.unsent(item.tag);
            }
            Err(e) => {
                stop = SendStop::Refused(e);
                host.unsent(item.tag);
            }
        }
    }
    (outputs, stop)
}

/// One frame from the carrier: `node` takes it, and the bodies it delivered
/// from `peer` go to `host`, in order, when `host`'s ferry is bound to `peer`
/// and to the session that accepted the frame. Returns every node output
/// (frames, status, other peers' bodies are the platform's to route; the
/// bodies from `peer` were handed to `host` and must not be fed again) and
/// what `host` gave for each body.
///
/// When `host`'s ferry is bound to a session instance that is gone (a
/// re-pair, or a frame that promoted the session that replaces it), nothing
/// is fed: the ferry is replaced by a fresh one for the current session, and
/// the peer's retransmission reaches that one. A ferry is only ever built for
/// the session `send` uses, so a frame that changed that session always
/// finds the host bound to the old one. A body is therefore never handed to
/// a ferry of another session, so a re-pair can neither make a stale ferry
/// ack a message it did not get nor deliver one twice.
pub fn receive<M: Medium, E: Entropy, H: FerryHost>(
    host: &mut H,
    node: &mut Node<M, E>,
    peer: &Fingerprint,
    frame: &[u8],
    now_ms: u64,
) -> (Vec<Output>, Vec<H::Received>) {
    let outputs = node.on_carrier(frame);
    let mut received = Vec::new();
    if host.bound_peer() != Some(*peer) {
        return (outputs, received);
    }
    let after = node.session_th(peer);
    if host.bound_session() != after {
        renew(host, node, peer);
        return (outputs, received);
    }
    if after.is_none() {
        return (outputs, received);
    }
    for body in delivered(&outputs, peer) {
        received.push(host.on_body(body, after, now_ms));
    }
    (outputs, received)
}

/// The bodies in `outputs` delivered from `peer`, in order. Feed each to the
/// ferry with the session read by `Node::session_th` right after the
/// `on_carrier` call, or use [`receive`], which does both.
#[must_use]
pub fn delivered<'a>(outputs: &'a [Output], peer: &Fingerprint) -> Vec<&'a [u8]> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Deliver { peer: from, body } if from == peer => Some(body.as_slice()),
            _ => None,
        })
        .collect()
}

//! Drives a ferry over a `cairn-core` [`Node`] (sans-I/O).
//!
//! The node has no message queue (R7-37): [`Node::send`] returns
//! `Err(Capped)` at the send cap and keeps no copy of the body. The ferry is
//! the queue: [`send_due`] hands each due body to `Node::send`; a body the node
//! did not take is handed back to the ferry ([`Ferry::unsent`]) and goes out
//! on a later call. Received bodies arrive as [`Output::Deliver`]; [`delivered`]
//! picks those of one peer for the ferry's owner.
//!
//! One ferry per session (the session gives replay protection; the ferry only
//! dedups its own retransmissions). Build it with [`ferry_for`], which binds
//! it to the peer and derives its first message id from the session's send
//! position, so ids never repeat within the session, across reboots included;
//! [`send_due`] refuses a ferry bound to another peer or to none. Drop the
//! ferry when the session is deleted or replaced.

use alloc::vec::Vec;
use cairn_core::frame::FRAME_OVERHEAD;
use cairn_core::node::{Node, Output};
use cairn_core::{CoreError, Fingerprint, Profile};
use cairn_primitives::Entropy;
use cairn_store::Medium;

use crate::ferry::{Ferry, FerryConfig, FerryError, Outgoing, Tag};

/// Room `Node::send` keeps for a ratchet proposal: the session refuses a
/// body when `body + FRAME_OVERHEAD + 33 > max_frame` while a proposal is due
/// (`crates/cairn-core/src/session.rs`, `send_check`). The ferry stays under
/// that bound so a body is never refused for length.
pub const PROPOSAL_ROOM: usize = 33;

/// The largest body the ferry should use on `profile`.
#[must_use]
pub fn max_body(profile: &Profile) -> usize {
    profile
        .max_frame
        .saturating_sub(FRAME_OVERHEAD)
        .saturating_sub(PROPOSAL_ROOM)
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

/// A ferry for `peer`'s session on `node`: bound to the peer, first id from
/// [`first_id`].
///
/// # Errors
/// [`LinkError::NoSession`], or the ferry's own configuration error.
pub fn ferry_for<M: Medium, E: Entropy>(
    node: &Node<M, E>,
    peer: &Fingerprint,
    config: FerryConfig,
) -> Result<Ferry, LinkError> {
    let id = first_id(node, peer).ok_or(LinkError::NoSession)?;
    let mut ferry = Ferry::new(config, id).map_err(LinkError::Ferry)?;
    ferry.bind(*peer);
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
}

/// Anything that owns a ferry: the bare [`crate::ferry::Ferry`] (a wallet)
/// or a [`crate::signer::Signer`].
pub trait FerryHost {
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing>;
    fn unsent(&mut self, tag: Tag);
    /// The peer the ferry is bound to ([`Ferry::peer`]).
    fn bound_peer(&self) -> Option<Fingerprint>;
}

impl FerryHost for crate::ferry::Ferry {
    fn bound_peer(&self) -> Option<Fingerprint> {
        self.peer()
    }
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        crate::ferry::Ferry::poll(self, now_ms)
    }
    fn unsent(&mut self, tag: Tag) {
        crate::ferry::Ferry::unsent(self, tag);
    }
}

impl FerryHost for crate::signer::Signer {
    fn bound_peer(&self) -> Option<Fingerprint> {
        self.ferry().peer()
    }
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        crate::signer::Signer::poll(self, now_ms)
    }
    fn unsent(&mut self, tag: Tag) {
        crate::signer::Signer::unsent(self, tag);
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

/// The bodies in `outputs` delivered from `peer`, in order.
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

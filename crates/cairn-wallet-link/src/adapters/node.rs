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
//! dedups its own retransmissions). Drop the ferry when the session is deleted
//! or replaced.

use alloc::vec::Vec;
use cairn_core::frame::FRAME_OVERHEAD;
use cairn_core::node::{Node, Output};
use cairn_core::{CoreError, Fingerprint, Profile};
use cairn_primitives::Entropy;
use cairn_store::Medium;

use crate::ferry::{Outgoing, Tag};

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
}

/// Anything that owns a ferry: the bare [`crate::ferry::Ferry`] (a wallet)
/// or a [`crate::signer::Signer`].
pub trait FerryHost {
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing>;
    fn unsent(&mut self, tag: Tag);
}

impl FerryHost for crate::ferry::Ferry {
    fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        crate::ferry::Ferry::poll(self, now_ms)
    }
    fn unsent(&mut self, tag: Tag) {
        crate::ferry::Ferry::unsent(self, tag);
    }
}

impl FerryHost for crate::signer::Signer {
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

//! The node's half of receipt-durable delivery (ruling R7-C11, draft
//! `docs/spec-drafts/v0.4/inbox.md` §8.6): releasing held bodies, the
//! removal `tick` makes for every marked body, and the outputs of the new
//! rows, each built over wiped stack (finding HSR-1).

use alloc::vec::Vec;
use cairn_primitives::Entropy;
use cairn_store::{Medium, MAX_SESSIONS};

use super::{InboxId, Node, Output, Status};
use crate::error::{CoreError, FailureId};
use crate::session::{scrub_stack, Session};
use crate::Fingerprint;

/// Push `Output::Received` for the body `session` holds, if any (draft
/// §8.6.3 items 2 and 3). The platform's copy of the content is made in a
/// vector of exact size; the value is built over stack just wiped, so the
/// unused bytes of the output carry nothing an earlier call left there.
pub(super) fn push_held(outputs: &mut Vec<Output>, at: usize, session: &Session) {
    let Some((id, content)) = session.held_release() else {
        return;
    };
    let mut body = Vec::with_capacity(content.len());
    body.extend_from_slice(content);
    let peer = session.peer();
    scrub_stack();
    insert_built(outputs, at.min(outputs.len()), peer, InboxId(id), body);
}

#[inline(never)]
fn insert_built(
    outputs: &mut Vec<Output>,
    at: usize,
    peer: Fingerprint,
    id: InboxId,
    body: Vec<u8>,
) {
    outputs.insert(at, Output::Received { peer, id, body });
}

/// Push a status output of the inbox's rows over wiped stack (HSR-1).
pub(super) fn push_status(outputs: &mut Vec<Output>, peer: Fingerprint, status: Status) {
    scrub_stack();
    push_status_built(outputs, peer, status);
}

#[inline(never)]
fn push_status_built(outputs: &mut Vec<Output>, peer: Fingerprint, status: Status) {
    outputs.push(Output::Status {
        peer: Some(peer),
        status,
    });
}

impl<M: Medium, E: Entropy> Node<M, E> {
    /// Draft §8.6.3 item 6: at each `tick`, before any other tick work, a
    /// hot commit of its own for every loaded session holding a marked body,
    /// whatever its state (Pending, Paired, holding a boot RESYNC, halted by
    /// a protocol row, capped). A session halted in RAM makes no commit; its
    /// body waits for the reboot. A removal refused without stopping the
    /// store (H-02) is retried at the next tick and shown once; one that
    /// stops the store is shown as any failed commit (H-03).
    pub(super) fn remove_marked(&mut self, outputs: &mut Vec<Output>) {
        for index in 0..MAX_SESSIONS {
            let Some(row) = self.rows.get_mut(index) else {
                continue;
            };
            let Some(session) = row.session.as_mut() else {
                continue;
            };
            if !session.holds_marked() || session.ram_halted() {
                continue;
            }
            let peer = session.peer();
            let result = session.commit_removal::<M, E>(&mut self.store);
            match result {
                Ok(()) => row.removal_refusal_shown = false,
                Err(CoreError::Reject(FailureId::M08)) => {
                    push_status(outputs, peer, Status::StoreError);
                }
                Err(CoreError::Store(_)) if self.store.poisoned().is_none() => {
                    if !core::mem::replace(&mut row.removal_refusal_shown, true) {
                        push_status(outputs, peer, Status::StoreError);
                    }
                }
                Err(_) => {}
            }
        }
    }
}

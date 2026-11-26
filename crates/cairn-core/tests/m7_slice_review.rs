//! Probes of the M7 slice review (`stages/03_verify/output/m7_slice_review.md`).
//! Each test kills a hand mutant that survived every other test of the
//! repository (M7S findings); the mutant is named in the test.
#![forbid(unsafe_code)]

mod node_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, Status};
use cairn_core::Role;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN};
use node_support::*;

/// `MemMedium` that refuses one key-slot program: the one after `skip` more
/// have succeeded. A commit then fails with nothing written and the store
/// goes on (1.4a); later programs succeed.
struct Once {
    inner: cairn_store::mem::MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Once {
    fn refused(&self) -> bool {
        match self.skip.get() {
            None => false,
            Some(0) => {
                self.skip.set(None);
                true
            }
            Some(n) => {
                self.skip.set(Some(n - 1));
                false
            }
        }
    }
}

impl Medium for Once {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
        prefer_not: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in, prefer_not)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(&self, id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(id, slot)
    }
    fn write_record(&mut self, id: u16, slot: RecordSlot, b: &[u8]) -> Result<(), MediumError> {
        self.inner.write_record(id, slot, b)
    }
    fn destroy_record(&mut self, id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(id, slot)
    }
}

/// Decision of 2026-11-25 item 4 (Q-5): the table commit of a promotion must
/// succeed before the session sends. R (Pending) accepts I's first message
/// while its table commit is refused, so it is Paired in RAM only. A `send`
/// whose retried table commit is refused again returns an error and outputs
/// nothing, although the session's own commit would succeed. Kills the
/// mutant "send goes on after a refused promotion commit" (`node/carrier.rs`
/// `send`, `self.finish_promotion(index)?`).
#[test]
fn a_send_whose_promotion_commit_is_refused_sends_nothing() {
    let skip = Rc::new(Cell::new(None));
    let medium = Once {
        inner: medium(),
        skip: skip.clone(),
    };
    let mut r = Node::<Once, SeqEntropy>::boot(medium, SeqEntropy { next: 1_000 }, config())
        .unwrap()
        .0;
    let (mut i, _) = boot(node_support::medium(), 1);
    i.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    // The receipt commit of I's first frame succeeds; the table commit of
    // the promotion that follows it is refused.
    let mut refused_shown = false;
    for frame in frames(&i.send(&fp(2), b"first").unwrap()) {
        let before = r.sessions();
        let listed_pending = before
            .iter()
            .any(|row| row.peer == fp(1) && row.status == SessionStatus::Pending);
        if listed_pending {
            skip.set(Some(1));
        }
        let out = r.on_carrier(&frame);
        skip.set(None);
        refused_shown |= statuses(&out).contains(&(Some(fp(1)), Status::StoreError));
    }
    assert!(
        refused_shown,
        "premise: the promotion's table commit was refused"
    );
    // The next send retries the table commit, which is refused once more.
    skip.set(Some(0));
    let sent = r.send(&fp(1), b"reply");
    skip.set(None);
    assert!(
        sent.is_err(),
        "a send went out while the table still said Pending: {sent:?}"
    );
    // With the store accepting again, the send commits the promotion and goes.
    let sent = r.send(&fp(1), b"reply").unwrap();
    assert!(!frames(&sent).is_empty());
    assert!(statuses(&sent).contains(&(Some(fp(1)), Status::Paired)));
}

/// §8 Session deletion ("discard ... any boot RESYNC held for it",
/// `Node::delete_session`): a boot RESYNC held for pacing (Q-3) of a deleted
/// session is never sent, also when a new session takes its index and
/// releases frames. Kills the mutant "held boot RESYNC of a cleared row kept"
/// (`node/rows.rs` `clear_row`): `release_next_held` drops a held frame of an
/// empty row, but `release` sends every held frame of the index it releases
/// for.
#[test]
fn a_held_boot_resync_of_a_deleted_session_is_never_sent() {
    let (mut i, _) = boot(medium(), 1);
    let mut peers = Vec::new();
    for n in [3u8, 2] {
        let (mut r, _) = boot(medium(), 1_000 * u128::from(n));
        let hello = i
            .install_session(seed(Role::I, 1, n), InstallStatus::Paired)
            .unwrap();
        r.install_session(seed(Role::R, 1, n), InstallStatus::Pending)
            .unwrap();
        feed(&mut r, &frames(&hello));
        feed(&mut r, &frames(&i.send(&fp(n), b"x").unwrap()));
        peers.push(r);
    }
    let (mut i, out) = reboot(i, 59);
    let released = carriers(&out);
    assert_eq!(
        released.len(),
        1,
        "premise: one boot RESYNC released, one held"
    );
    let held_peer = if released[0].0 == fp(3) { fp(2) } else { fp(3) };
    let held_n = held_peer[0];
    i.delete_session(&held_peer).unwrap();
    // A new session takes the first free index, the deleted one's.
    let mut out = i
        .install_session(seed(Role::I, 1, 4), InstallStatus::Paired)
        .unwrap();
    out.extend(i.send(&fp(4), b"new").unwrap());
    for t in 1..6u64 {
        out.extend(i.tick(t * 100_000));
    }
    out.extend(i.send(&fp(4), b"again").unwrap());
    for (peer, _) in carriers(&out) {
        assert_ne!(
            peer[0], held_n,
            "a boot RESYNC of the deleted session was sent"
        );
    }
}

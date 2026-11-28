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
    // R7-C8: the first frame I sends R is a statement (no user message
    // before the exchange), played by hand so that R may send.
    let frame = forged_statement(Role::I, 1, 2);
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
        // R7-C8: the capability exchange before the first user message.
        complete_exchange(&mut i, &mut r, 0);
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
    // R7-C8: the peer's statement, played by hand, opens the gate.
    out.extend(i.on_carrier(&forged_statement(Role::R, 1, 4)));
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

/// M7S-5 (d), M7R-3 fix choice (b) of 2026-11-25: a RESYNC commit refused in
/// `tick` with nothing written (M-08, 1.4a) is shown once "until a poll of
/// that row succeeds". I's hello is refused at install and twice more by
/// `tick`: shown once. A later tick sends it, then R's RESYNC far ahead makes
/// I's rule (c) due (G10: I's b of R's chain >= L + 64, L = 0 from the
/// hello); its emission commit is refused, and so is the next tick's: that
/// refusal is shown again, because a poll of the row succeeded in between.
/// Kills mutant 34 (`refusal_shown` never reset, `node/carrier.rs`
/// `poll_row`).
#[test]
fn a_refusal_in_tick_is_shown_again_after_a_poll_of_the_row_succeeds() {
    let skip = Rc::new(Cell::new(None));
    let medium = Once {
        inner: medium(),
        skip: skip.clone(),
    };
    let mut i = Node::<Once, SeqEntropy>::boot(medium, SeqEntropy { next: 1 }, config())
        .unwrap()
        .0;
    let (mut r, _) = boot(node_support::medium(), 1_000);
    // Creation programs the hot slot and the table's; the hello's is next.
    skip.set(Some(2));
    let out = i
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    assert!(frames(&out).is_empty(), "premise: the hello was refused");
    let store_error = (Some(fp(2)), Status::StoreError);
    let shown = |out: &[cairn_core::node::Output]| {
        statuses(out).iter().filter(|s| **s == store_error).count()
    };
    skip.set(Some(0));
    let out = i.tick(1_000);
    assert!(frames(&out).is_empty());
    assert_eq!(shown(&out), 1, "the first refusal in tick is shown");
    skip.set(Some(0));
    let out = i.tick(2_000);
    assert!(frames(&out).is_empty());
    assert_eq!(shown(&out), 0, "shown once until a poll succeeds");
    let out = i.tick(3_000);
    let mut hello = frames(&out);
    // R7-C8: the same poll then releases I's first statement (a DATA frame).
    assert_eq!(hello.len(), 2, "the poll succeeds and sends the hello");
    assert_eq!(hello[0][0], 0x05, "the hello (RESYNC) first");
    assert_eq!(hello[1][0], 0x01, "then I's statement");
    hello.truncate(1);
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    let out = feed(&mut r, &hello);
    assert!(statuses(&out).contains(&(Some(fp(1)), Status::Paired)));
    // R7-C8: I's statement, played by hand under the entry of the one I's
    // poll released (not delivered), opens R's gate; R sends no frame for it.
    let out = feed(&mut r, &[forged_statement(Role::I, 1, 2)]);
    assert!(frames(&out).is_empty());
    // R sends 66 blocks unheard; only its last RESYNC reaches I.
    let mut last_resync = None;
    for n in 0..66 * 32u32 {
        for frame in frames(&r.send(&fp(1), &n.to_be_bytes()).unwrap()) {
            if frame[0] == 0x05 {
                last_resync = Some(frame);
            }
        }
    }
    let last_resync = last_resync.expect("R's block-start RESYNCs");
    // The receipt commit succeeds; the emission commit of rule (c) does not.
    skip.set(Some(1));
    let out = i.on_carrier(&last_resync);
    skip.set(None);
    assert!(
        frames(&out).is_empty(),
        "premise: the rule (c) RESYNC was refused at the receipt: {out:?}"
    );
    skip.set(Some(0));
    let out = i.tick(4_000);
    skip.set(None);
    assert!(frames(&out).is_empty());
    assert_eq!(
        shown(&out),
        1,
        "a refusal after a successful poll of the row is shown again: {out:?}"
    );
    let out = i.tick(5_000);
    assert_eq!(frames(&out).len(), 1, "rule (c) is still owed and now sent");
}

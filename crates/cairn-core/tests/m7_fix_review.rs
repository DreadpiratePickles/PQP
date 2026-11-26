//! Independent review of the fixes of M7R-1 to M7R-4
//! (`stages/03_verify/output/m7_fix_review.md`). Each test names the
//! specification text and the mutation it kills, or the finding (M7FR-n) it
//! reproduces; a reproduction is ignored and fails until the finding is fixed.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use cairn_core::controller::{ControllerMsg, Mode, PairResult};
use cairn_core::node::{Node, Output, Status};
use cairn_core::{CoreError, Role};
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN};
use wiring_support::*;

/// `MemMedium` that refuses key-slot programs after `skip` of them: a commit
/// then fails with nothing written and the store still running (1.4a).
struct Flaky {
    inner: MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Flaky {
    fn refused(&self) -> bool {
        match self.skip.get() {
            None => false,
            Some(0) => true,
            Some(n) => {
                self.skip.set(Some(n - 1));
                false
            }
        }
    }
}

impl Medium for Flaky {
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

type FN = Node<Flaky, SeqEntropy>;

/// R on a [`Flaky`] medium, provisioned by its phone.
fn flaky_r(skip: &Rc<Cell<Option<u32>>>) -> (FN, Phone) {
    let medium = Flaky {
        inner: medium(),
        skip: skip.clone(),
    };
    let mut r = FN::boot(medium, SeqEntropy { next: 500_000 }, config())
        .unwrap()
        .0;
    let mut phone = Phone::from_seed(72);
    let report = controller_msgs(&r.key_report().unwrap());
    let install = phone
        .on_key_report(&report[0], ISSUED_AT, NOT_AFTER)
        .unwrap();
    r.on_controller(&install);
    (r, phone)
}

/// An optical pairing of `i` with `r` up to Done on both sides; I's hello does
/// not arrive over the link. R's outputs.
fn pair_without_hello(i: &mut Side, r: &mut FN, r_phone: &mut Phone, replace: bool) -> Vec<Output> {
    i.node.set_pairing_role(Role::I);
    r.set_pairing_role(Role::R);
    let (start_r, _) = r_phone.pair_start(Mode::Optical.byte(), &OS);
    let (start_i, _) = i.phone.pair_start(Mode::Optical.byte(), &OS);
    // (to R, over the link, bytes)
    let mut queue = VecDeque::from([(true, false, start_r), (false, false, start_i)]);
    let mut log = Vec::new();
    while let Some((to_r, link, bytes)) = queue.pop_front() {
        let out = match (to_r, link) {
            (true, true) => r.on_pairing_link(&bytes),
            (true, false) => r.on_controller(&bytes),
            (false, true) => i.node.on_pairing_link(&bytes),
            (false, false) => i.node.on_controller(&bytes),
        };
        for o in &out {
            match o {
                // The hello's record is shorter than flights 1 to 3 and is the
                // only chunk I sends that is.
                Output::PairingLink(b) if to_r || b.len() > 100 => {
                    queue.push_back((!to_r, true, b.clone()));
                }
                Output::Controller(m) => {
                    if let Ok(ControllerMsg::PeerCert(cert)) = ControllerMsg::parse_from_node(m) {
                        let phone = if to_r { &mut *r_phone } else { &mut i.phone };
                        let verdict = phone.peer_verdict(&cert[..], NOW, replace);
                        queue.push_back((to_r, false, verdict));
                    }
                }
                _ => {}
            }
        }
        if to_r {
            log.extend(out);
        } else {
            i.log.extend(out);
        }
    }
    log
}

fn statuses_of(r: &FN) -> Vec<SessionStatus> {
    r.sessions().into_iter().map(|row| row.status).collect()
}

/// R paired with I, its promotion committed by a send that was then refused
/// for its own reason (M7R-1): RESULT paired is still owed.
fn owed(skip: &Rc<Cell<Option<u32>>>) -> (Side, FN, Phone) {
    let mut i = provisioned(71, 400_000);
    let (mut r, mut r_phone) = flaky_r(skip);
    let log = pair_without_hello(&mut i, &mut r, &mut r_phone, false);
    assert_eq!(results(&log), vec![PairResult::Pending]);
    let hello = carrier_frames(&i.log).pop().expect("I's hello");
    // The receipt commit succeeds, the table commit of the promotion does not.
    skip.set(Some(1));
    let out = r.on_carrier(&hello);
    assert!(statuses(&out).contains(&Status::StoreError), "{out:?}");
    assert!(results(&out).is_empty());
    skip.set(None);
    assert_eq!(r.send(&i.fp(), b""), Err(CoreError::BodyEmpty));
    assert_eq!(statuses_of(&r), vec![SessionStatus::Paired]);
    (i, r, r_phone)
}

/// M7R-1, §6.4 "R's node then sends RESULT paired": the kept outputs hold the
/// controller message too, not only the status, and once.
#[test]
fn a_kept_promotion_sends_result_paired_once() {
    let skip = Rc::new(Cell::new(None));
    let (_, mut r, _) = owed(&skip);
    assert_eq!(results(&r.tick(1)), vec![PairResult::Paired]);
    assert_eq!(results(&r.tick(2)), vec![]);
}

/// M7FR-1 (minor), §6.4 Session status: RESULT paired tells R's phone that the
/// pairing in hand is complete ("until R's phone shows paired"). An owed RESULT
/// of the old session is output while a replacing pairing with the same peer
/// has just left its new session Pending.
#[test]
fn a_kept_promotion_is_not_shown_for_the_session_that_replaces_it() {
    let skip = Rc::new(Cell::new(None));
    let (mut i, mut r, mut r_phone) = owed(&skip);
    let log = pair_without_hello(&mut i, &mut r, &mut r_phone, true);
    assert_eq!(results(&log), vec![PairResult::Pending]);
    let mut held = statuses_of(&r);
    held.sort_by_key(|status| *status == SessionStatus::Pending);
    assert_eq!(held, vec![SessionStatus::Paired, SessionStatus::Pending]);
    let out = r.tick(1);
    assert_eq!(results(&out), vec![], "the new session is Pending: {out:?}");
}

/// M7FR-1, §6.4 Session status (spec lines 424 and 428): the RESULT paired of
/// the replacing session is sent when that session is promoted, once, and
/// nothing of the replaced one's kept promotion is shown before it.
#[test]
fn the_replacing_session_shows_result_paired_once_at_its_own_promotion() {
    let skip = Rc::new(Cell::new(None));
    let (mut i, mut r, mut r_phone) = owed(&skip);
    pair_without_hello(&mut i, &mut r, &mut r_phone, true);
    let out = r.tick(1);
    assert_eq!(results(&out), vec![], "{out:?}");
    assert!(!statuses(&out).contains(&Status::Paired), "{out:?}");
    let hello = carrier_frames(&i.log).pop().expect("I's second hello");
    let out = r.on_carrier(&hello);
    assert_eq!(results(&out), vec![PairResult::Paired], "{out:?}");
    assert_eq!(statuses(&out), vec![Status::Paired], "{out:?}");
    assert_eq!(statuses_of(&r), vec![SessionStatus::Paired]);
    assert_eq!(results(&r.tick(2)), vec![]);
}

/// M7FR-1, §6.4: while a pairing runs, R's phone reads a RESULT as the answer
/// to the ceremony in hand (RESULT carries no fingerprint), so a kept RESULT
/// paired waits; the status, which names its peer, is shown. When the
/// ceremony fails, the kept RESULT paired is sent, once.
#[test]
fn a_kept_result_paired_waits_while_a_pairing_runs() {
    let skip = Rc::new(Cell::new(None));
    let (i, mut r, mut r_phone) = owed(&skip);
    r.set_pairing_role(Role::R);
    let (start, _) = r_phone.pair_start(Mode::Optical.byte(), &OS);
    assert_eq!(results(&r.on_controller(&start)), vec![]);
    let out = r.tick(1);
    assert_eq!(results(&out), vec![], "a pairing runs: {out:?}");
    let shown_paired = out.iter().any(
        |o| matches!(o, Output::Status { peer: Some(p), status: Status::Paired } if *p == i.fp()),
    );
    assert!(shown_paired, "{out:?}");
    // A message of no defined type fails the running pairing (P-11).
    let failed = r.on_controller(&[0xEE]);
    assert_eq!(results(&failed), vec![PairResult::Failed], "{failed:?}");
    assert_eq!(results(&r.tick(2)), vec![PairResult::Paired]);
    assert_eq!(results(&r.tick(3)), vec![]);
}

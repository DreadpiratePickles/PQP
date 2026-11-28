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
use cairn_core::{CoreError, Fingerprint, Role};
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
    pair_without_hello_then(i, r, r_phone, replace, &mut |_| Vec::new())
}

/// [`pair_without_hello`], with `after_start` called on R once, right after R
/// took its PAIR_START (the pairing runs from then on); its outputs are R's.
fn pair_without_hello_then(
    i: &mut Side,
    r: &mut FN,
    r_phone: &mut Phone,
    replace: bool,
    after_start: &mut dyn FnMut(&mut FN) -> Vec<Output>,
) -> Vec<Output> {
    let mut started = false;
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
            if !std::mem::replace(&mut started, true) {
                log.extend(after_start(r));
            }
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
/// paired is not sent while it runs; the status, which names its peer, is
/// shown. When the ceremony fails, the kept RESULT paired is not sent either:
/// it was dropped when the pairing started (ruling of 2026-11-26, item 1,
/// which replaced "sent, once, after the ceremony").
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
    assert_eq!(results(&r.tick(2)), vec![]);
    assert_eq!(results(&r.tick(3)), vec![]);
}

/// An optical pairing of `b` (as I) with `r` in which R's phone refuses B's
/// certificate (PEER_VERDICT reject): the ceremony fails at R. R's outputs.
fn pairing_refused_by_r(b: &mut Side, r: &mut FN, r_phone: &mut Phone) -> Vec<Output> {
    b.node.set_pairing_role(Role::I);
    r.set_pairing_role(Role::R);
    let (start_r, _) = r_phone.pair_start(Mode::Optical.byte(), &OS);
    let (start_b, _) = b.phone.pair_start(Mode::Optical.byte(), &OS);
    // (to R, over the link, bytes)
    let mut queue = VecDeque::from([(true, false, start_r), (false, false, start_b)]);
    let mut log = Vec::new();
    while let Some((to_r, link, bytes)) = queue.pop_front() {
        let out = match (to_r, link) {
            (true, true) => r.on_pairing_link(&bytes),
            (true, false) => r.on_controller(&bytes),
            (false, true) => b.node.on_pairing_link(&bytes),
            (false, false) => b.node.on_controller(&bytes),
        };
        for o in &out {
            match o {
                Output::PairingLink(chunk) => queue.push_back((!to_r, true, chunk.clone())),
                Output::Controller(m) => {
                    if let Ok(ControllerMsg::PeerCert(cert)) = ControllerMsg::parse_from_node(m) {
                        // R's phone rejects (its clock is at the certificate's
                        // not_after); B's phone accepts.
                        let verdict = if to_r {
                            r_phone.peer_verdict(&cert[..], NOT_AFTER, false)
                        } else {
                            b.phone.peer_verdict(&cert[..], NOW, false)
                        };
                        queue.push_back((to_r, false, verdict));
                    }
                }
                _ => {}
            }
        }
        if to_r {
            log.extend(out);
        } else {
            b.log.extend(out);
        }
    }
    log
}

/// A message each way between `a` and `r` over the carrier, each delivered
/// once.
fn usable(a: &mut Side, r: &mut FN) {
    let r_fp = r.fingerprint().expect("provisioned");
    // R7-C8: the capability exchange before the first user message.
    if r.max_user_body(&a.fp()).is_none() {
        let (seen_a, _) = complete_exchange_nodes(&mut a.node, r);
        a.log.extend(seen_a);
    }
    let out = r.send(&a.fp(), b"to A").expect("R sends to A");
    let mut got = Vec::new();
    for frame in carrier_frames(&out) {
        got.extend(delivered(&a.node.on_carrier(&frame)));
    }
    assert_eq!(got, vec![b"to A".to_vec()]);
    let out = a.node.send(&r_fp, b"from A").expect("A sends to R");
    let mut got = Vec::new();
    for frame in carrier_frames(&out) {
        got.extend(delivered(&r.on_carrier(&frame)));
    }
    assert_eq!(got, vec![b"from A".to_vec()]);
}

fn rows_of(r: &FN) -> Vec<(Fingerprint, SessionStatus)> {
    r.sessions()
        .into_iter()
        .map(|row| (row.peer, row.status))
        .collect()
}

/// Ruling of 2026-11-26, item 1 (M7FR-1 residue; v0.3 §6.4: RESULT names no
/// peer): a RESULT paired owed for peer A is dropped, not held, when a pairing
/// with peer B starts. B's ceremony fails; R's phone never receives RESULT
/// paired, during the ceremony or after it, and the session with A stays
/// established and usable.
#[test]
fn an_owed_result_paired_is_dropped_when_a_pairing_with_another_peer_starts() {
    let skip = Rc::new(Cell::new(None));
    let (mut a, mut r, mut r_phone) = owed(&skip);
    let mut b = provisioned(73, 600_000);
    let mut seen = pairing_refused_by_r(&mut b, &mut r, &mut r_phone);
    assert_eq!(
        results(&seen),
        vec![PairResult::Failed],
        "{:?}",
        statuses(&seen)
    );
    for now in 1..=3 {
        seen.extend(r.tick(now));
    }
    assert_eq!(
        results(&seen),
        vec![PairResult::Failed],
        "{:?}",
        statuses(&seen)
    );
    assert_eq!(rows_of(&r), vec![(a.fp(), SessionStatus::Paired)]);
    usable(&mut a, &mut r);
    assert!(!results(&r.tick(4)).contains(&PairResult::Paired));
}

/// The same ruling when the RESULT paired falls due while the pairing with B
/// runs (the table commit of A's promotion succeeds only at a tick during the
/// ceremony): it is not held for after the ceremony.
#[test]
fn a_result_paired_that_falls_due_during_a_pairing_is_not_held() {
    let skip = Rc::new(Cell::new(None));
    let mut a = provisioned(71, 400_000);
    let (mut r, mut r_phone) = flaky_r(&skip);
    let log = pair_without_hello(&mut a, &mut r, &mut r_phone, false);
    assert_eq!(results(&log), vec![PairResult::Pending]);
    let hello = carrier_frames(&a.log).pop().expect("A's hello");
    // The receipt commit succeeds, the table commit of the promotion does not.
    skip.set(Some(1));
    let out = r.on_carrier(&hello);
    assert!(statuses(&out).contains(&Status::StoreError), "{out:?}");
    skip.set(None);
    // A pairing starts; the next tick commits A's promotion and shows it.
    r.set_pairing_role(Role::R);
    let (start, _) = r_phone.pair_start(Mode::Optical.byte(), &OS);
    let mut seen = r.on_controller(&start);
    assert!(statuses(&seen).is_empty(), "{seen:?}");
    let out = r.tick(1);
    let shown_paired = out.iter().any(
        |o| matches!(o, Output::Status { peer: Some(p), status: Status::Paired } if *p == a.fp()),
    );
    assert!(
        shown_paired,
        "A's promotion is committed during the pairing: {out:?}"
    );
    seen.extend(out);
    // A message of no defined type fails the running pairing (P-11).
    seen.extend(r.on_controller(&[0xEE]));
    for now in 2..=4 {
        seen.extend(r.tick(now));
    }
    assert_eq!(results(&seen), vec![PairResult::Failed], "{seen:?}");
    usable(&mut a, &mut r);
}

/// M7S-5 (c) of the M7 slice review, M7FR-1 (§6.4 lines 424 and 428): a
/// RESULT paired kept for an earlier session is dropped when a pairing saves a
/// session (`Node::forget_owed_results`), because it names no peer and R's
/// phone would read it as this ceremony's answer. The state: A's promotion is
/// committed after B's pairing started (so PAIR_START did not drop it), by a
/// send that is then refused for its own reason (M7R-1), so its RESULT paired
/// is still owed when B's session is saved Pending. After the ceremony A's
/// promotion shows its status Paired, and R's phone receives no RESULT paired
/// until B's own promotion, then one. Kills mutant 28 (a save keeps an
/// earlier RESULT paired owed).
#[test]
fn a_result_paired_owed_when_a_pairing_saves_is_dropped() {
    let skip = Rc::new(Cell::new(None));
    let mut a = provisioned(71, 400_000);
    let (mut r, mut r_phone) = flaky_r(&skip);
    let log = pair_without_hello(&mut a, &mut r, &mut r_phone, false);
    assert_eq!(results(&log), vec![PairResult::Pending]);
    let hello = carrier_frames(&a.log).pop().expect("A's hello");
    // The receipt commit succeeds, the table commit of the promotion does not.
    skip.set(Some(1));
    let out = r.on_carrier(&hello);
    assert!(statuses(&out).contains(&Status::StoreError), "{out:?}");
    skip.set(None);
    let a_fp = a.fp();
    let mut b = provisioned(73, 600_000);
    let log = pair_without_hello_then(&mut b, &mut r, &mut r_phone, false, &mut |r| {
        // During B's pairing: A's promotion commits, the send is refused.
        assert_eq!(r.send(&a_fp, b""), Err(CoreError::BodyEmpty));
        Vec::new()
    });
    assert_eq!(results(&log), vec![PairResult::Pending], "{log:?}");
    let rows = rows_of(&r);
    assert_eq!(rows.len(), 2, "premise: two rows: {rows:?}");
    assert!(rows.contains(&(a.fp(), SessionStatus::Paired)), "{rows:?}");
    assert!(rows.contains(&(b.fp(), SessionStatus::Pending)), "{rows:?}");
    let mut seen = Vec::new();
    for now in 1..=3 {
        seen.extend(r.tick(now));
    }
    let a_paired = seen.iter().any(
        |o| matches!(o, Output::Status { peer: Some(p), status: Status::Paired } if *p == a.fp()),
    );
    assert!(a_paired, "premise: A's kept promotion is shown: {seen:?}");
    assert_eq!(
        results(&seen),
        vec![],
        "no RESULT paired of A after B's save: {seen:?}"
    );
    let hello = carrier_frames(&b.log).pop().expect("B's hello");
    let out = r.on_carrier(&hello);
    assert_eq!(results(&out), vec![PairResult::Paired], "{out:?}");
    assert_eq!(results(&r.tick(4)), vec![]);
}

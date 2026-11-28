//! Replacing pairings that overlap (S1 review B1, N3, N5): at most one older
//! row per peer, an older Pending row never wins, DELETE_SESSION with two
//! rows (controller's ruling of 2026-11-22), and the hello sent on the
//! pairing link and by carrier as one sealed frame (controller's ruling of
//! 2026-11-22, §6.4 "over the pairing link while it is still connected and
//! otherwise over the carrier").
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::RefCell;
use std::rc::Rc;

use cairn_core::controller::{Mode, PairResult};
use cairn_core::node::{InstallStatus, Output};
use cairn_core::{Audit, AuditEvent, Fingerprint, FullSeed, Role};
use cairn_primitives::hash::sha256;
use cairn_primitives::SecretBytes;
use cairn_store::SessionStatus;
use wiring_support::*;

/// A pairing-link chunk for R that is neither flight 1 nor flight 3: I's
/// hello, a §12 fast link record.
fn is_hello_to_r(to: Who, bytes: &[u8]) -> bool {
    to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes)
}

/// Pair with I's hello on the pairing link withheld; returns the §12 records
/// withheld.
fn pair_losing_hello(i: &mut Side, r: &mut Side) -> Vec<Vec<u8>> {
    let mut hello = Vec::new();
    let mut hook = |to: Who, bytes: &[u8], _: &mut N| {
        if is_hello_to_r(to, bytes) {
            hello.push(bytes.to_vec());
            return false;
        }
        true
    };
    pair(i, r, Mode::Optical, &mut hook);
    hello
}

fn feed(node: &mut N, frames: &[Vec<u8>]) -> Vec<Output> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend(node.on_carrier(frame));
    }
    out
}

fn status_of(node: &N) -> Vec<SessionStatus> {
    rows(node).into_iter().map(|(_, s)| s).collect()
}

/// B1, the reported scenario. Run 1 reaches Done on I and its hello is lost,
/// so R is Pending(run 1); a run-1 message from I is delayed in the mesh.
/// The users re-pair with "accept and replace" (run 2) and its hello is lost
/// too. The delayed run-1 frame then reaches R: it must not be delivered and
/// must not promote run 1 over run 2, so that both devices stay on run 2.
#[test]
fn a_delayed_frame_of_an_older_pending_session_does_not_win_on_r() {
    let (mut i, mut r) = (provisioned(41, 110_000), provisioned(42, 120_000));
    let (i_fp, r_fp) = (i.fp(), r.fp());
    let hello1 = pair_losing_hello(&mut i, &mut r);
    assert_eq!(hello1.len(), 1);
    assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Pending)]);
    // R7-C8: before the exchange the only frame I's run 1 can send after its
    // lost hello is its capability statement, released by a tick.
    let delayed = carrier_frames(&i.node.tick(0));
    assert_eq!(delayed.len(), 1, "run 1's statement");

    i.replace = true;
    r.replace = true;
    let hello2 = pair_losing_hello(&mut i, &mut r);
    assert_eq!(hello2.len(), 1);
    assert_eq!(rows(&i.node), vec![(r_fp, SessionStatus::Paired)]);
    assert_eq!(
        rows(&r.node),
        vec![(i_fp, SessionStatus::Pending)],
        "run 2 erased the Pending run 1 at R's Done (§6.4 Session status)"
    );

    let out = feed(&mut r.node, &delayed);
    assert!(
        delivered(&out).is_empty(),
        "nothing of run 1 is delivered after run 2 replaced it"
    );
    assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Pending)]);

    // Run 2's hello, late, promotes run 2; both sides then talk.
    let out = r.node.on_carrier(&hello2[0][2..]);
    assert_eq!(results(&out), vec![PairResult::Paired]);
    assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Paired)]);
    exchange(&mut i, &mut r, 3, "run 2 i to r");
    exchange(&mut r, &mut i, 3, "run 2 r to i");
    let r_node = reboot(r.node, 130_000);
    assert_eq!(rows(&r_node), vec![(i_fp, SessionStatus::Paired)]);
}

/// A seed for a session with a made-up peer, installed only to occupy row 0.
fn filler_seed(me: Fingerprint) -> FullSeed {
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([0x31; 32]),
        th: [0x11; 32],
        fp_i: me,
        fp_r: [0x77; 32],
        x0_public: [0x09; 32],
        x0_secret: None,
        b_init: SecretBytes::new([0x32; 32]),
    }
}

/// Device D holds a Paired row (run X) and a Pending row (run Z) for peer A:
/// D was R in a replacing pairing whose hello was lost, and A replaced X by Z
/// at its Done. A's run-Z message is delayed in the mesh. With
/// `pending_first` the Pending row comes before the Paired one in D's table:
/// a filler session holds row 0 while run X takes row 1, and is deleted
/// before run Z takes row 0.
fn d_rows(pending_first: bool) -> (Side, Side, Vec<Vec<u8>>) {
    let (mut a, mut d) = if pending_first {
        (provisioned(45, 160_000), provisioned(46, 170_000))
    } else {
        (provisioned(43, 140_000), provisioned(44, 150_000))
    };
    let d_fp = d.fp();
    let filler = filler_seed(d_fp).fp_r;
    if pending_first {
        d.node
            .install_session(filler_seed(d_fp), InstallStatus::Paired)
            .expect("filler");
    }
    pair(&mut a, &mut d, Mode::Optical, &mut pass);
    if pending_first {
        d.node.delete_session(&filler).expect("delete the filler");
    }
    a.replace = true;
    d.replace = true;
    let hello = pair_losing_hello(&mut a, &mut d);
    assert_eq!(hello.len(), 1);
    assert_eq!(rows(&a.node), vec![(d_fp, SessionStatus::Paired)]);
    // R7-C8: before the exchange the only frame A's run Z can send after its
    // lost hello is its capability statement, released by a tick.
    let delayed = carrier_frames(&a.node.tick(0));
    assert_eq!(delayed.len(), 1, "run Z's statement");
    (a, d, delayed)
}

/// B1 on I: D, holding a Paired and a Pending row for A, pairs again as I
/// with "accept and replace" (run W). D's save removes every row of A in the
/// same commit, so the save succeeds and a delayed run-Z frame from A finds
/// nothing to promote.
fn i_replacement_removes_every_row(pending_first: bool) {
    let (mut a, mut d, delayed) = d_rows(pending_first);
    let (a_fp, d_fp) = (a.fp(), d.fp());
    let expected = if pending_first {
        vec![SessionStatus::Pending, SessionStatus::Paired]
    } else {
        vec![SessionStatus::Paired, SessionStatus::Pending]
    };
    assert_eq!(status_of(&d.node), expected, "D's rows before run W");
    d.log.clear();
    a.log.clear();
    // Run W: D is I, A is R.
    pair(&mut d, &mut a, Mode::Optical, &mut pass);
    assert_eq!(d.results(), vec![PairResult::Paired], "D's save succeeded");
    assert_eq!(rows(&d.node), vec![(a_fp, SessionStatus::Paired)]);
    assert_eq!(rows(&a.node), vec![(d_fp, SessionStatus::Paired)]);
    let out = feed(&mut d.node, &delayed);
    assert!(delivered(&out).is_empty(), "run Z is gone on D");
    assert_eq!(rows(&d.node), vec![(a_fp, SessionStatus::Paired)]);
    exchange(&mut d, &mut a, 3, "run W d to a");
    exchange(&mut a, &mut d, 3, "run W a to d");
    let d_node = reboot(d.node, 180_000);
    assert_eq!(rows(&d_node), vec![(a_fp, SessionStatus::Paired)]);
}

#[test]
fn i_replacement_removes_a_paired_and_a_pending_row_paired_first() {
    i_replacement_removes_every_row(false);
}

#[test]
fn i_replacement_removes_a_paired_and_a_pending_row_pending_first() {
    i_replacement_removes_every_row(true);
}

/// N3 (controller's ruling of 2026-11-22): with two rows for one peer,
/// DELETE_SESSION deletes the Pending one only and the working Paired session
/// keeps carrying messages; a second DELETE_SESSION deletes the remaining row.
#[test]
fn delete_session_with_two_rows_deletes_the_pending_row_first() {
    let (mut i, mut r) = (provisioned(47, 190_000), provisioned(48, 200_000));
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    i.replace = true;
    r.replace = true;
    let mut drop_f4 = |to: Who, bytes: &[u8], _: &mut N| !(to == Who::I && is_flight4(bytes));
    pair(&mut i, &mut r, Mode::Optical, &mut drop_f4);
    let cancel = i.phone.user_verdict(0x02);
    assert_eq!(
        results(&i.node.on_controller(&cancel)),
        vec![PairResult::Failed]
    );
    let i_fp = i.fp();
    assert_eq!(
        status_of(&r.node),
        vec![SessionStatus::Paired, SessionStatus::Pending]
    );
    let out = r.node.on_controller(&r.phone.delete_session(&i_fp));
    assert!(results(&out).is_empty(), "a deletion that succeeded");
    assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Paired)]);
    exchange(&mut i, &mut r, 3, "old i to r");
    exchange(&mut r, &mut i, 3, "old r to i");
    let mut node = reboot(r.node, 210_000);
    assert_eq!(rows(&node), vec![(i_fp, SessionStatus::Paired)]);
    let msg = r.phone.delete_session(&i_fp);
    assert!(results(&node.on_controller(&msg)).is_empty());
    assert!(rows(&node).is_empty());
}

/// N3 with the Pending row first in the table: the Pending row is the one
/// deleted, whatever its position.
#[test]
fn delete_session_with_two_rows_deletes_the_pending_row_in_either_order() {
    for pending_first in [false, true] {
        let (a, mut d, _) = d_rows(pending_first);
        let a_fp = a.fp();
        let out = d.node.on_controller(&d.phone.delete_session(&a_fp));
        assert!(results(&out).is_empty());
        assert_eq!(
            rows(&d.node),
            vec![(a_fp, SessionStatus::Paired)],
            "pending_first {pending_first}"
        );
    }
}

/// R holds a working session and the Pending one that replaces it (the hello
/// was lost, I runs the new one). The first accepted frame, a message,
/// promotes the new session and removes the old one (§6.4, §7.4 step 7, Q-5),
/// with power lost at every write of that call: the message is delivered at
/// most once, the new session ends Paired and alone, and the two sessions
/// talk and step the ratchet from epoch 0. R7-C8: the first frame is now I's
/// capability statement (no user message goes before the exchange), which
/// is never delivered; the first user message follows the exchange.
#[test]
fn a_first_message_promotes_the_replacing_session_across_power_loss() {
    let start = || {
        let (mut i, mut r) = (provisioned(51, 240_000), provisioned(52, 250_000));
        pair(&mut i, &mut r, Mode::Optical, &mut pass);
        exchange(&mut i, &mut r, 2, "old");
        i.replace = true;
        r.replace = true;
        let hello = pair_losing_hello(&mut i, &mut r);
        assert_eq!(hello.len(), 1);
        assert_eq!(
            status_of(&r.node),
            vec![SessionStatus::Paired, SessionStatus::Pending]
        );
        // R7-C8: I's first frame of the new session is its capability
        // statement (no user message before the exchange), released by a tick.
        let sent = carrier_frames(&i.node.tick(0));
        assert_eq!(sent.len(), 1, "I's statement");
        (i, r, sent)
    };
    let writes = {
        let (_i, mut r, sent) = start();
        let before = r.node.medium().mutations();
        let out = feed(&mut r.node, &sent);
        assert!(delivered(&out).is_empty(), "a statement is never delivered");
        assert_eq!(results(&out), vec![PairResult::Paired]);
        r.node.medium().mutations() - before
    };
    for k in 0..writes {
        let (mut i, mut r, sent) = start();
        let (i_fp, r_fp) = (i.fp(), r.fp());
        let at = r.node.medium().mutations() + k;
        r.node.medium_mut().fail_at(at, k % 2 == 1);
        let mut bodies = delivered(&feed(&mut r.node, &sent));
        r.node = reboot(r.node, 260_000);
        bodies.extend(delivered(&feed(&mut r.node, &sent)));
        assert!(bodies.is_empty(), "k {k}: {bodies:?}");
        // R7-C8: the rest of the exchange, then the first user message. A
        // write lost after R took the statement loses the answer R owed (it
        // is held in RAM), so the exchange runs after I's resend interval.
        complete_exchange_at(&mut i, &mut r, 400_000);
        let next = i.node.send(&r_fp, b"second");
        let next = carrier_frames(&next.unwrap_or_else(|e| panic!("k {k}: send {e:?}")));
        let got = delivered(&feed(&mut r.node, &next));
        assert_eq!(got, vec![b"second".to_vec()], "k {k}");
        assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Paired)], "k {k}");
        for n in 0..3 {
            exchange(&mut i, &mut r, 20, &format!("k {k} {n} i to r"));
            exchange(&mut r, &mut i, 20, &format!("k {k} {n} r to i"));
        }
        let view = r.node.sessions()[0].view.expect("served");
        assert!(view.cs >= 1, "k {k}: the new session steps");
    }
}

#[derive(Default)]
struct Seals(Vec<AuditEvent>);

struct Tap(Rc<RefCell<Seals>>);

impl Audit for Tap {
    fn event(&mut self, event: AuditEvent) {
        if matches!(event, AuditEvent::Sealed { .. }) {
            self.0.borrow_mut().0.push(event);
        }
    }
}

/// N5 (controller's ruling of 2026-11-22) and N1: I's hello goes on the
/// pairing link and also as a carrier frame, byte-identical and sealed once
/// (one `Sealed` event for the resync entry of block 1). Either copy promotes
/// R; the other is then a duplicate that changes nothing.
#[test]
fn the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame() {
    let (mut i, mut r) = (provisioned(49, 220_000), provisioned(50, 230_000));
    let seals = Rc::new(RefCell::new(Seals::default()));
    i.node.set_audit(Box::new(Tap(seals.clone())));
    let link = pair_losing_hello(&mut i, &mut r);
    assert_eq!(link.len(), 1, "one §12 record on the pairing link");
    let by_carrier: Vec<(Fingerprint, Vec<u8>)> = i
        .log
        .iter()
        .filter_map(|o| match o {
            Output::Carrier { peer, frame } => Some((*peer, frame.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(by_carrier.len(), 1, "one carrier frame");
    let (peer, frame) = &by_carrier[0];
    assert_eq!(*peer, r.fp());
    assert_eq!(&link[0][2..], &frame[..], "byte-identical");
    let sealed: Vec<AuditEvent> = seals.borrow().0.clone();
    assert_eq!(sealed.len(), 1, "sealed once: {sealed:?}");
    let AuditEvent::Sealed {
        resync,
        counter,
        epoch,
        frame_digest,
        ..
    } = sealed[0]
    else {
        unreachable!()
    };
    assert!(resync);
    assert_eq!((epoch, counter), (0, 1), "the hello announces block 1");
    assert_eq!(frame_digest, sha256(&[frame]));

    assert_eq!(status_of(&r.node), vec![SessionStatus::Pending]);
    let out = r.node.on_carrier(frame);
    assert_eq!(results(&out), vec![PairResult::Paired]);
    let out = r.node.on_pairing_link(&link[0]);
    assert!(results(&out).is_empty() && delivered(&out).is_empty());
    assert_eq!(status_of(&r.node), vec![SessionStatus::Paired]);
    exchange(&mut i, &mut r, 2, "i to r");
    exchange(&mut r, &mut i, 2, "r to i");
}

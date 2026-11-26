//! Pairing through `Node` (§6.1 to §6.4, §8 session creation and deletion,
//! §12 fast link record on the pairing link after Done): two provisioned
//! nodes, two test phones, an in-memory pairing link and carrier.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::{Mode, PairResult};
use cairn_core::node::{InstallStatus, Status};
use cairn_core::{CoreError, FailureId, FullSeed, Role};
use cairn_primitives::{x25519, SecretBytes};
use cairn_store::SessionStatus;
use wiring_support::*;

fn two() -> (Side, Side) {
    (provisioned(21, 10_000), provisioned(22, 20_000))
}

fn paired(mode: Mode) -> (Side, Side) {
    let (mut i, mut r) = two();
    pair(&mut i, &mut r, mode, &mut pass);
    (i, r)
}

fn both_modes_end_to_end(mode: Mode) {
    let (mut i, mut r) = paired(mode);
    assert_eq!(i.results(), vec![PairResult::Paired], "I: RESULT paired");
    // R: RESULT pending at flight 4, then paired when the hello over the
    // pairing link promoted it (§6.4 Session status, §6.2 revision 6).
    assert_eq!(r.results(), vec![PairResult::Pending, PairResult::Paired]);
    assert_eq!(rows(&i.node), vec![(r.fp(), SessionStatus::Paired)]);
    assert_eq!(rows(&r.node), vec![(i.fp(), SessionStatus::Paired)]);
    if mode == Mode::Sas {
        assert!(
            i.sas.is_some() && i.sas == r.sas,
            "both phones showed the SAS"
        );
    }
    for _ in 0..50 {
        exchange(&mut i, &mut r, 1, "i to r");
        exchange(&mut r, &mut i, 1, "r to i");
    }
}

#[test]
fn optical_pairing_then_fifty_messages_each_way() {
    both_modes_end_to_end(Mode::Optical);
}

#[test]
fn sas_pairing_then_fifty_messages_each_way() {
    both_modes_end_to_end(Mode::Sas);
}

/// The hello is I's first §7 frame, sent as a §12 record on the pairing
/// link; before it arrives R is Pending and sends nothing.
#[test]
fn r_is_pending_until_the_hello_promotes_it() {
    let (mut i, mut r) = two();
    let mut hello = Vec::new();
    let mut hook = |to: Who, bytes: &[u8], _: &mut N| {
        if to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes) {
            hello.push(bytes.to_vec());
            return false;
        }
        true
    };
    pair(&mut i, &mut r, Mode::Optical, &mut hook);
    assert_eq!(hello.len(), 1, "one §12 record after Done");
    let record = &hello[0];
    let len = usize::from(u16::from_be_bytes([record[0], record[1]]));
    assert_eq!(record.len(), 2 + len);
    assert_eq!(record[2], 0x05, "a RESYNC frame (§7.1 type 0x05)");
    assert_eq!(rows(&r.node), vec![(i.fp(), SessionStatus::Pending)]);
    assert_eq!(
        r.node.send(&i.fp(), b"early").err(),
        Some(CoreError::Pending)
    );
    // Delivered in two pieces: the §12 reader is split-tolerant.
    let (a, b) = record.split_at(3);
    let mut out = r.node.on_pairing_link(a);
    out.extend(r.node.on_pairing_link(b));
    assert!(statuses(&out).contains(&Status::Paired));
    assert_eq!(results(&out), vec![PairResult::Paired]);
    assert_eq!(rows(&r.node), vec![(i.fp(), SessionStatus::Paired)]);
}

/// Flight 4 lost (§6.4): I fails at its phone's timer (CANCEL), R stays
/// Pending and never sends, also after a reboot.
#[test]
fn flight_4_lost_leaves_i_failed_and_r_pending_and_silent() {
    let (mut i, mut r) = two();
    let mut drop_f4 = |to: Who, bytes: &[u8], _: &mut N| !(to == Who::I && is_flight4(bytes));
    pair(&mut i, &mut r, Mode::Optical, &mut drop_f4);
    assert!(i.results().is_empty(), "I waits for flight 4");
    let cancel = i.phone.user_verdict(0x02);
    let out = i.node.on_controller(&cancel);
    assert_eq!(results(&out), vec![PairResult::Failed]);
    assert!(rows(&i.node).is_empty(), "I saved nothing");
    assert_eq!(r.results(), vec![PairResult::Pending]);
    assert_eq!(rows(&r.node), vec![(i.fp(), SessionStatus::Pending)]);
    let i_fp = i.fp();
    assert_eq!(r.node.send(&i_fp, b"x").err(), Some(CoreError::Pending));
    assert!(carrier_frames(&r.log).is_empty());
    assert!(carrier_frames(&r.node.tick(10_000)).is_empty());
    let mut node = reboot(r.node, 30_000);
    assert_eq!(rows(&node), vec![(i_fp, SessionStatus::Pending)]);
    assert!(carrier_frames(&node.tick(20_000)).is_empty());
    assert_eq!(node.send(&i_fp, b"x").err(), Some(CoreError::Pending));
}

/// P-15: R's commit of the Pending session fails, so no flight 4 leaves, the
/// pairing fails, and nothing of the session is left after a reboot.
#[test]
fn a_failed_pending_commit_sends_no_flight_4_and_leaves_nothing() {
    let (mut i, mut r) = two();
    let mut sent_f4 = false;
    let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
        if to == Who::R && is_flight3(bytes) {
            let at = node.medium().mutations();
            node.medium_mut().fail_at(at, false);
        }
        if to == Who::I && is_flight4(bytes) {
            sent_f4 = true;
        }
        true
    };
    pair(&mut i, &mut r, Mode::Optical, &mut hook);
    assert!(!sent_f4, "no flight 4 after a failed commit");
    assert_eq!(r.results(), vec![PairResult::Failed]);
    assert!(r
        .statuses()
        .contains(&Status::PairingFailed(FailureId::P15)));
    let node = reboot(r.node, 40_000);
    assert!(rows(&node).is_empty(), "nothing left after reboot");
}

/// A power loss at every mutation of R's pairing commit (optical mode) and of
/// I's: after the reboot either no session or a complete one, never a half;
/// R sends no flight 4 unless its commit returned.
#[test]
fn power_loss_at_every_mutation_of_either_pairing_commit() {
    for who in [Who::R, Who::I] {
        let probe = {
            let (mut i, mut r) = two();
            let mut before = None;
            let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
                let trigger = match who {
                    Who::R => to == Who::R && is_flight3(bytes),
                    Who::I => to == Who::I && is_flight4(bytes),
                };
                if trigger {
                    before = Some(node.medium().mutations());
                }
                true
            };
            pair(&mut i, &mut r, Mode::Optical, &mut hook);
            let node = match who {
                Who::R => &r.node,
                Who::I => &i.node,
            };
            node.medium().mutations() - before.unwrap()
        };
        assert!(probe >= 5, "{who:?}: {probe}");
        for k in 0..probe {
            for torn in [false, true] {
                let (mut i, mut r) = two();
                let mut sent_f4 = false;
                let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
                    let trigger = match who {
                        Who::R => to == Who::R && is_flight3(bytes),
                        Who::I => to == Who::I && is_flight4(bytes),
                    };
                    if trigger {
                        let at = node.medium().mutations() + k;
                        node.medium_mut().fail_at(at, torn);
                    }
                    if to == Who::I && is_flight4(bytes) {
                        sent_f4 = true;
                    }
                    true
                };
                pair(&mut i, &mut r, Mode::Optical, &mut hook);
                let context = format!("{who:?} k {k} torn {torn}");
                if who == Who::R && r.results().contains(&PairResult::Failed) {
                    assert!(!sent_f4, "{context}: flight 4 after a failed commit");
                }
                let (i_fp, r_fp) = (i.fp(), r.fp());
                // R's mutations after flight 3 include the hello's receipt and
                // the promotion, so R may come back Pending or Paired.
                let (node, peer, saved) = match who {
                    Who::R => (
                        r.node,
                        i_fp,
                        &[SessionStatus::Pending, SessionStatus::Paired][..],
                    ),
                    Who::I => (i.node, r_fp, &[SessionStatus::Paired][..]),
                };
                let node = reboot(node, 50_000);
                let rows = rows(&node);
                let whole = match rows.as_slice() {
                    [] => true,
                    [(p, status)] => *p == peer && saved.contains(status),
                    _ => false,
                };
                assert!(whole, "{context}: {rows:?}");
            }
        }
    }
}

/// Re-keying in person with "accept and replace" (§6.4): the old session
/// stays until Done on I and until promotion on R, then only the new one is
/// left and messages flow under it.
#[test]
fn rekeying_with_replace_swaps_only_at_done_and_at_promotion() {
    let (mut i, mut r) = paired(Mode::Optical);
    exchange(&mut i, &mut r, 3, "old i to r");
    exchange(&mut r, &mut i, 3, "old r to i");
    i.replace = true;
    r.replace = true;
    let (i_fp, r_fp) = (i.fp(), r.fp());
    let mut seen_before_f4 = None;
    let mut seen_before_hello = None;
    let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
        if to == Who::I && is_flight4(bytes) {
            seen_before_f4 = Some(rows(node));
        }
        if to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes) {
            seen_before_hello = Some(rows(node));
        }
        true
    };
    pair(&mut i, &mut r, Mode::Optical, &mut hook);
    assert_eq!(
        seen_before_f4.unwrap(),
        vec![(r_fp, SessionStatus::Paired)],
        "I keeps the old session until Done"
    );
    assert_eq!(
        seen_before_hello.unwrap(),
        vec![
            (i_fp, SessionStatus::Paired),
            (i_fp, SessionStatus::Pending)
        ],
        "R keeps the old session beside the Pending one until promotion"
    );
    assert_eq!(rows(&i.node), vec![(r_fp, SessionStatus::Paired)]);
    assert_eq!(rows(&r.node), vec![(i_fp, SessionStatus::Paired)]);
    exchange(&mut i, &mut r, 5, "new i to r");
    exchange(&mut r, &mut i, 5, "new r to i");
    let i_node = reboot(i.node, 60_000);
    let r_node = reboot(r.node, 70_000);
    assert_eq!(rows(&i_node), vec![(r_fp, SessionStatus::Paired)]);
    assert_eq!(rows(&r_node), vec![(i_fp, SessionStatus::Paired)]);
}

/// A replacement whose flight 4 is lost: I keeps its old session, R holds the
/// old one and the Pending one, and the old one still carries messages.
#[test]
fn a_replacement_that_loses_flight_4_keeps_the_old_session_working() {
    let (mut i, mut r) = paired(Mode::Optical);
    i.replace = true;
    r.replace = true;
    let mut drop_f4 = |to: Who, bytes: &[u8], _: &mut N| !(to == Who::I && is_flight4(bytes));
    pair(&mut i, &mut r, Mode::Optical, &mut drop_f4);
    let cancel = i.phone.user_verdict(0x02);
    assert_eq!(
        results(&i.node.on_controller(&cancel)),
        vec![PairResult::Failed]
    );
    assert_eq!(rows(&i.node), vec![(r.fp(), SessionStatus::Paired)]);
    assert_eq!(
        rows(&r.node),
        vec![
            (i.fp(), SessionStatus::Paired),
            (i.fp(), SessionStatus::Pending)
        ]
    );
    exchange(&mut i, &mut r, 3, "old i to r");
    exchange(&mut r, &mut i, 3, "old r to i");
}

/// P-12: a known peer with verdict 0x01 (accept, no replace) fails, and the
/// old session is kept on both nodes.
#[test]
fn verdict_accept_for_a_known_peer_fails_p12() {
    let (mut i, mut r) = paired(Mode::Optical);
    let before_i = rows(&i.node);
    let before_r = rows(&r.node);
    i.log.clear();
    r.log.clear();
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    let failed = |s: &Side| {
        s.statuses()
            .contains(&Status::PairingFailed(FailureId::P12))
    };
    assert!(failed(&i) || failed(&r), "P-12 on a node");
    assert!(r.results().contains(&PairResult::Failed));
    assert_eq!(rows(&i.node), before_i);
    assert_eq!(rows(&r.node), before_r);
    exchange(&mut i, &mut r, 2, "old i to r");
}

fn fake_seed(n: u8, me: [u8; 32]) -> FullSeed {
    let mut peer = [0x77; 32];
    peer[0] = n;
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([n; 32]),
        th: [0x11; 32],
        fp_i: me,
        fp_r: peer,
        x0_public: [0x09; 32],
        x0_secret: None,
        b_init: SecretBytes::new([0x32; 32]),
    }
}

/// The contact limit (§2, §6.4 replace guard, Pending sessions counted): with
/// 64 sessions held a new peer is refused as P-12.
#[test]
fn sixty_four_sessions_held_refuse_a_new_peer() {
    let (mut i, mut r) = two();
    let me = r.fp();
    for n in 0..63u8 {
        r.node
            .install_session(fake_seed(n, me), InstallStatus::Paired)
            .expect("install");
    }
    let mut seed = fake_seed(63, me);
    seed.role = Role::R;
    seed.x0_public = x25519::public_key(&SecretBytes::new([0x33; 32]));
    seed.x0_secret = Some(SecretBytes::new([0x33; 32]));
    std::mem::swap(&mut seed.fp_i, &mut seed.fp_r);
    r.node
        .install_session(seed, InstallStatus::Pending)
        .expect("a Pending one counts too");
    assert_eq!(rows(&r.node).len(), 64);
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    assert!(r
        .statuses()
        .contains(&Status::PairingFailed(FailureId::P12)));
    assert!(r.results().contains(&PairResult::Failed));
    assert_eq!(rows(&r.node).len(), 64);
    assert!(rows(&i.node).is_empty());
}

#[test]
fn delete_session_for_an_unknown_peer_sends_result_failed() {
    let mut side = provisioned(23, 80_000);
    let msg = side.phone.delete_session(&[0x99; 32]);
    let out = side.node.on_controller(&msg);
    assert_eq!(results(&out), vec![PairResult::Failed]);
    assert!(statuses(&out).contains(&Status::Refused(FailureId::P14)));
}

#[test]
fn delete_session_erases_a_paired_session() {
    let (mut i, r) = paired(Mode::Optical);
    let msg = i.phone.delete_session(&r.fp());
    let out = i.node.on_controller(&msg);
    assert!(!results(&out).contains(&PairResult::Failed));
    assert!(rows(&i.node).is_empty());
    let node = reboot(i.node, 90_000);
    assert!(rows(&node).is_empty());
}

/// A PAIR_START with no role chosen starts nothing.
#[test]
fn pair_start_without_a_role_is_refused() {
    let mut side = provisioned(24, 95_000);
    let (start, _) = side.phone.pair_start(0x01, &OS);
    let out = side.node.on_controller(&start);
    assert_eq!(results(&out), vec![PairResult::Failed]);
    assert!(link_bytes(&out).is_empty());
}

/// Controller messages that travel node to phone are refused from the phone
/// (P-11); during a pairing they fail it.
#[test]
fn a_wrong_direction_message_fails_a_running_pairing() {
    let mut side = provisioned(25, 96_000);
    let out = side.node.on_controller(&[0x08, 0x02]);
    assert_eq!(statuses(&out), vec![Status::Refused(FailureId::P11)]);
    side.node.set_pairing_role(Role::I);
    let (start, _) = side.phone.pair_start(0x01, &OS);
    let out = side.node.on_controller(&start);
    assert_eq!(link_bytes(&out).len(), 1, "flight 1");
    let out = side.node.on_controller(&[0x06, 0, 0, 0, 1]);
    assert_eq!(results(&out), vec![PairResult::Failed]);
    assert!(statuses(&out).contains(&Status::PairingFailed(FailureId::P11)));
}

/// Bytes on the pairing link with no pairing instance change nothing (§6.2
/// revision 6).
#[test]
fn link_bytes_with_no_instance_are_ignored() {
    let mut side = provisioned(26, 97_000);
    assert!(side.node.on_pairing_link(&[0, 0, 0, 33, 0x14]).is_empty());
    assert!(rows(&side.node).is_empty());
}

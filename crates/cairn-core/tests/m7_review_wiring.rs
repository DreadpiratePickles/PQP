//! Independent review of the M7 slice "node on the ratcheting session"
//! (`stages/03_verify/output/m7_node_review.md`): pairing, replacement and
//! failed saves.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use cairn_core::controller::{ControllerMsg, Mode, PairResult};
use cairn_core::node::{InstallStatus, Node, Output, Status};
use cairn_core::{FullSeed, Role};
use cairn_primitives::{Entropy, PrimError, SecretBytes};
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::SessionStatus;
use wiring_support::*;

/// §6.4 "Re-keying in person", §8 Session deletion: the session a replacing
/// pairing removed is gone from RAM with its row, on I (removed at Done) and
/// on R (at promotion). Delayed frames of the old session are not delivered,
/// answered or written for.
#[test]
fn a_replaced_session_accepts_nothing() {
    for on_i in [true, false] {
        let (mut i, mut r) = (provisioned(31, 30_000), provisioned(32, 40_000));
        pair(&mut i, &mut r, Mode::Optical, &mut pass);
        exchange(&mut i, &mut r, 3, "old");
        exchange(&mut r, &mut i, 3, "old back");
        let (i_fp, r_fp) = (i.fp(), r.fp());
        let mut late = Vec::new();
        for n in 0..3u8 {
            let out = if on_i {
                r.node.send(&i_fp, &[n]).unwrap()
            } else {
                i.node.send(&r_fp, &[n]).unwrap()
            };
            late.extend(carrier_frames(&out));
        }
        i.replace = true;
        r.replace = true;
        pair(&mut i, &mut r, Mode::Optical, &mut pass);
        exchange(&mut i, &mut r, 1, "new");
        exchange(&mut r, &mut i, 1, "new back");
        let old = if on_i { &mut i.node } else { &mut r.node };
        let writes = old.medium().mutations();
        for frame in &late {
            let out = old.on_carrier(frame);
            assert!(out.is_empty(), "the replaced session answered: {out:?}");
        }
        assert_eq!(old.medium().mutations(), writes);
        exchange(&mut r, &mut i, 1, "still");
        exchange(&mut i, &mut r, 1, "still back");
    }
}

/// §6.4, P-15: I whose save failed shows `failed` and nothing after it: no
/// `paired`, no hello, no row.
#[test]
fn i_reports_only_failed_after_a_failed_save() {
    for k in 0..3 {
        let (mut i, mut r) = (provisioned(33, 50_000), provisioned(34, 60_000));
        let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
            if to == Who::I && is_flight4(bytes) {
                let at = node.medium().mutations() + k;
                node.medium_mut().fail_at(at, false);
            }
            true
        };
        pair(&mut i, &mut r, Mode::Optical, &mut hook);
        assert_eq!(i.results(), vec![PairResult::Failed], "k {k}");
        assert!(carrier_frames(&i.log).is_empty(), "k {k}");
        assert!(!i.statuses().contains(&Status::Paired), "k {k}");
        assert!(rows(&i.node).is_empty(), "k {k}");
    }
}

/// §6.4 replace guard: without "accept and replace" a session that appeared
/// after the guard ran is not replaced; the save is refused (P-12).
#[test]
fn a_session_that_appeared_during_a_pairing_is_not_replaced() {
    let (mut i, mut r) = (provisioned(35, 70_000), provisioned(36, 80_000));
    let (i_fp, r_fp) = (i.fp(), r.fp());
    let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
        if to == Who::I && is_flight4(bytes) {
            let seed = FullSeed {
                role: Role::I,
                s0: SecretBytes::new([0x71; 32]),
                th: [0x72; 32],
                fp_i: i_fp,
                fp_r: r_fp,
                x0_public: [9; 32],
                x0_secret: None,
                b_init: SecretBytes::new([0x73; 32]),
            };
            node.install_session(seed, InstallStatus::Paired).unwrap();
        }
        true
    };
    pair(&mut i, &mut r, Mode::Optical, &mut hook);
    assert_eq!(i.results(), vec![PairResult::Failed]);
    assert_eq!(rows(&i.node), vec![(r_fp, SessionStatus::Paired)]);
    assert_eq!(i.node.session_th(&r_fp), Some([0x72; 32]));
}

/// §6.4: while a replacement waits for its promotion, R sends under the old
/// session, also when the Pending row has the lower index.
#[test]
fn r_sends_under_the_old_session_whatever_the_row_order() {
    let (mut x, mut i, mut r) = (
        provisioned(37, 90_000),
        provisioned(38, 100_000),
        provisioned(39, 110_000),
    );
    pair(&mut x, &mut r, Mode::Optical, &mut pass);
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    exchange(&mut i, &mut r, 1, "old");
    r.node.delete_session(&x.fp()).unwrap();
    i.replace = true;
    r.replace = true;
    let mut drop_f4 = |to: Who, bytes: &[u8], _: &mut N| !(to == Who::I && is_flight4(bytes));
    pair(&mut i, &mut r, Mode::Optical, &mut drop_f4);
    let i_fp = i.fp();
    assert_eq!(
        rows(&r.node),
        vec![
            (i_fp, SessionStatus::Pending),
            (i_fp, SessionStatus::Paired)
        ]
    );
    let out = r.node.send(&i_fp, b"under the old one").unwrap();
    let mut got = Vec::new();
    for frame in carrier_frames(&out) {
        got.extend(delivered(&i.node.on_carrier(&frame)));
    }
    assert_eq!(got, vec![b"under the old one".to_vec()]);
}

struct Switched {
    inner: SeqEntropy,
    broken: Rc<Cell<bool>>,
}

impl Entropy for Switched {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        if self.broken.get() {
            return Err(PrimError::Entropy);
        }
        self.inner.fill(out)
    }
}

/// §6.5, P-10, P-15: a draw refused during R's Pending save is shown as an RNG
/// error, RESULT failed is sent, flight 4 is not, and nothing is listed.
#[test]
fn a_refused_draw_at_the_save_is_an_rng_error() {
    let broken = Rc::new(Cell::new(false));
    let entropy = Switched {
        inner: SeqEntropy { next: 120_000 },
        broken: broken.clone(),
    };
    let (mut r, _) = Node::<MemMedium, Switched>::boot(medium(), entropy, config()).unwrap();
    let mut r_phone = Phone::from_seed(40);
    let report = controller_msgs(&r.key_report().unwrap());
    let install = r_phone
        .on_key_report(&report[0], ISSUED_AT, NOT_AFTER)
        .unwrap();
    r.on_controller(&install);
    let mut i = provisioned(41, 130_000);
    i.node.set_pairing_role(Role::I);
    r.set_pairing_role(Role::R);
    let mut queue: VecDeque<(bool, Vec<u8>)> = VecDeque::new();
    let mut log = Vec::new();
    let (start_r, _) = r_phone.pair_start(Mode::Optical.byte(), &OS);
    let (start_i, _) = i.phone.pair_start(Mode::Optical.byte(), &OS);
    let out = r.on_controller(&start_r);
    assert!(statuses(&out).is_empty());
    let mut sent = vec![i.node.on_controller(&start_i)];
    let mut to_r = true;
    while !sent.is_empty() || !queue.is_empty() {
        for out in std::mem::take(&mut sent) {
            for o in &out {
                match o {
                    Output::PairingLink(bytes) => queue.push_back((to_r, bytes.clone())),
                    Output::Controller(msg) => {
                        if let Ok(ControllerMsg::PeerCert(cert)) =
                            ControllerMsg::parse_from_node(msg)
                        {
                            if to_r {
                                let verdict = i.phone.peer_verdict(&cert[..], NOW, false);
                                sent.push(i.node.on_controller(&verdict));
                            } else {
                                let verdict = r_phone.peer_verdict(&cert[..], NOW, false);
                                sent.push(r.on_controller(&verdict));
                            }
                        }
                    }
                    _ => {}
                }
            }
            if !to_r {
                log.extend(out);
            }
        }
        if !sent.is_empty() {
            continue;
        }
        let Some((for_r, bytes)) = queue.pop_front() else {
            break;
        };
        if for_r && is_flight3(&bytes) {
            broken.set(true);
        }
        sent.push(if for_r {
            r.on_pairing_link(&bytes)
        } else {
            i.node.on_pairing_link(&bytes)
        });
        // What is in `sent` came from R exactly when the chunk went to R.
        to_r = !for_r;
    }
    assert!(broken.get(), "flight 3 reached R");
    assert_eq!(results(&log), vec![PairResult::Failed]);
    assert!(statuses(&log).contains(&Status::RngError), "{log:?}");
    assert!(!statuses(&log).contains(&Status::StoreError));
    assert!(!log
        .iter()
        .any(|o| matches!(o, Output::PairingLink(b) if is_flight4(b))));
    assert!(r.sessions().is_empty());
}

//! A failed RNG or store under the ratcheting node (M7; specification §6.5,
//! §9.2, §13 P-10, P-15, R-04): at a proposal and at the creation of a session.
#![forbid(unsafe_code)]

mod node_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, Status};
use cairn_core::{CoreError, FailureId, RatchetState, Role};
use cairn_primitives::{Entropy, PrimError};
use cairn_store::mem::MemMedium;
use node_support::*;

const DATA: u8 = 0x01;

/// An RNG that fails, or sticks, when told to.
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

type SN = Node<MemMedium, Switched>;

fn switched(start: u128) -> (SN, Rc<Cell<bool>>) {
    let broken = Rc::new(Cell::new(false));
    let entropy = Switched {
        inner: SeqEntropy { next: start },
        broken: broken.clone(),
    };
    (SN::boot(medium(), entropy, config()).unwrap().0, broken)
}

/// R-04: the RNG fails when the proposal is due. The message goes out as DATA
/// under the old epoch, `RngError` is shown for the peer, the ratchet does
/// not move, and later sends ask no more of the RNG (§6.5).
#[test]
fn a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data() {
    let (mut i, broken) = switched(1);
    let (mut r, _) = boot(medium(), 1_000);
    let hello = i
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    feed(&mut r, &frames(&hello));
    // R7-C8: the capability exchange before the first user message; I's two
    // statements are frames of the epoch, so 30 user sends bring the next to
    // the 33rd frame, the proposal.
    complete_exchange(&mut i, &mut r, 0);
    for n in 0..30u8 {
        let out = i.send(&fp(2), &[n]).unwrap();
        assert_eq!(delivered(&feed(&mut r, &frames(&out))).len(), 1);
    }
    broken.set(true);
    let out = i.send(&fp(2), b"due").unwrap();
    assert_eq!(statuses(&out), vec![(Some(fp(2)), Status::RngError)]);
    assert_eq!(frames(&out).last().unwrap()[0], DATA);
    assert_eq!(delivered(&feed(&mut r, &frames(&out))).len(), 1);
    assert!(!i.rng_ok());
    let level = i.sessions()[0].view.unwrap();
    assert_eq!((level.cs, level.ratchet), (0, Some(RatchetState::Turn)));
    // Blocked until the next boot's test, also when the source works again.
    broken.set(false);
    let out = i.send(&fp(2), b"still blocked").unwrap();
    assert_eq!(frames(&out).last().unwrap()[0], DATA);
    assert_eq!(
        i.install_session(seed(Role::I, 1, 3), InstallStatus::Paired)
            .err(),
        Some(CoreError::Reject(FailureId::P10))
    );
}

/// P-15, R10: a session whose creation the store or the RNG refuses leaves no
/// row, no session and no record of its secrets: power lost at every write
/// of the creation, and a refused draw.
#[test]
fn a_failed_install_leaves_no_session_and_no_secret() {
    let writes = {
        let (mut node, _) = boot(medium(), 1);
        let before = node.medium().mutations();
        node.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
            .unwrap();
        node.medium().mutations() - before
    };
    for k in 0..writes {
        for torn in [false, true] {
            let (mut node, _) = boot(medium(), 1);
            let at = node.medium().mutations() + k;
            node.medium_mut().fail_at(at, torn);
            let result = node.install_session(seed(Role::R, 1, 2), InstallStatus::Pending);
            if result.is_ok() {
                continue;
            }
            assert!(
                node.sessions().iter().all(|row| row.view.is_none()),
                "k {k}: no session in RAM"
            );
            let (node, out) = reboot(node, 63);
            // The commit point may have been reached; then the whole session
            // is there. It is never there in part.
            let listed = rows(&node);
            assert!(listed.len() <= 1, "k {k}");
            assert!(
                listed.is_empty() || view(&node, fp(1)).ratchet == Some(RatchetState::Wait),
                "k {k} torn {torn}: {listed:?} {out:?}"
            );
            if listed.is_empty() {
                let dump = node.medium().dump();
                for secret in [[0x7c; 32].as_slice(), &x0(1, 2), &s0(1, 2)] {
                    assert!(
                        !dump.windows(32).any(|window| window == secret),
                        "k {k}: a secret in the clear"
                    );
                }
            }
        }
    }

    let (mut node, broken) = switched(5);
    broken.set(true);
    assert_eq!(
        node.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
            .err(),
        Some(CoreError::Store(cairn_store::StoreError::Entropy))
    );
    assert!(node.sessions().is_empty());
    assert!(!node.rng_ok());
    broken.set(false);
    assert_eq!(
        node.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
            .err(),
        Some(CoreError::Reject(FailureId::P10)),
        "blocked until the next boot"
    );
    let (node, _) = boot(node.into_medium().reboot(), 64);
    assert!(rows(&node).is_empty());
}

fn x0(i: u8, r: u8) -> Vec<u8> {
    seed(Role::R, i, r).x0_secret.unwrap().expose().to_vec()
}

fn s0(i: u8, r: u8) -> Vec<u8> {
    seed(Role::R, i, r).s0.expose().to_vec()
}

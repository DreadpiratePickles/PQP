//! Classical ratchet: cadence, absorption bound, and the §9.2 rows.
#![forbid(unsafe_code)]

use cairn_core::{
    epoch_keys, step, AbsorbQueue, Ratchet, RatchetEffect, RatchetEvent, RatchetState, Role,
};
use cairn_primitives::{x25519, CheckedEntropy, Entropy, PrimError, SecretBytes};

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16] ^ (i as u8);
        }
        Ok(())
    }
}

fn pair() -> (Ratchet, Ratchet, [u8; 32]) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (secret, public) = x25519::keygen(&mut rng).unwrap();
    let fp_i = [1u8; 32];
    let fp_r = [2u8; 32];
    let th = [3u8; 32];
    let s0 = [9u8; 32];
    let initiator =
        Ratchet::start(Role::I, SecretBytes::new(s0), None, public, fp_i, fp_r, th).unwrap();
    let responder = Ratchet::start(
        Role::R,
        SecretBytes::new(s0),
        Some(secret),
        public,
        fp_i,
        fp_r,
        th,
    )
    .unwrap();
    (initiator, responder, public)
}

fn send_until_proposal(
    ratchet: &mut Ratchet,
    queue: &mut AbsorbQueue,
    rng: &mut CheckedEntropy<SeqEntropy>,
) -> (u32, [u8; 32], bool) {
    let mut proposal = None;
    for _ in 0..40 {
        let effects = ratchet
            .on_event::<SeqEntropy>(RatchetEvent::Send, queue, Some(rng))
            .unwrap();
        for effect in effects {
            if let RatchetEffect::SendProposal { epoch, x, absorb } = effect {
                proposal = Some((epoch, x, absorb));
            }
        }
        if proposal.is_some() {
            break;
        }
    }
    proposal.expect("cadence proposes")
}

#[test]
fn m4_queue_holds_two_and_refuses_a_third() {
    let mut queue = AbsorbQueue::new();
    assert!(queue.push(1, SecretBytes::new([1; 32]), true).is_ok());
    assert!(queue.push(2, SecretBytes::new([2; 32]), false).is_ok());
    assert_eq!(queue.len(), 2);
    assert!(queue.push(3, SecretBytes::new([3; 32]), true).is_err());
    assert_eq!(queue.len(), 2);
    assert!(queue.oldest_confirmed());
    let (epoch, _) = queue.pop().unwrap();
    assert_eq!(epoch, 1);
}

#[test]
fn m4_cadence_and_rng_failure_sends_data() {
    let (mut initiator, _, _) = pair();
    let mut queue = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 9 });
    for _ in 0..31 {
        let effects = initiator
            .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, Some(&mut rng))
            .unwrap();
        assert!(matches!(effects[0], RatchetEffect::SendData { epoch: 0 }));
        assert_eq!(initiator.state(), RatchetState::Turn);
    }
    let effects = initiator
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, None)
        .unwrap();
    assert!(matches!(effects[0], RatchetEffect::SendData { epoch: 0 }));
    assert_eq!(initiator.state(), RatchetState::Turn);
}

#[test]
fn m4_proposal_round_trip_and_zero_dh_halts() {
    let (mut initiator, mut responder, _) = pair();
    let mut iq = AbsorbQueue::new();
    let mut rq = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 11 });
    let (epoch, x, absorb) = send_until_proposal(&mut initiator, &mut iq, &mut rng);
    assert_eq!(epoch, 0);
    assert!(!absorb);
    assert_eq!(initiator.state(), RatchetState::Proposing);
    let effects = responder
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &x,
                absorb,
            },
            &mut rq,
            None,
        )
        .unwrap();
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, RatchetEffect::Deliver)));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, RatchetEffect::NewEpoch(_, 1))));
    assert_eq!(responder.state(), RatchetState::Turn);
    assert_eq!(responder.sending_epoch(), 1);
    let (_, mut fresh, _) = pair();
    let zero = fresh
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &[0u8; 32],
                absorb: false,
            },
            &mut AbsorbQueue::new(),
            None,
        )
        .unwrap();
    assert!(matches!(
        zero[0],
        RatchetEffect::Halt(cairn_core::FailureId::R03)
    ));
}

#[test]
fn m4_absorb_one_with_empty_queue_is_r02_and_c0_has_no_previous_epoch() {
    let (_, mut responder, _) = pair();
    let mut queue = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 4 });
    let (_, public) = x25519::keygen(&mut rng).unwrap();
    let effects = responder
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &public,
                absorb: true,
            },
            &mut queue,
            None,
        )
        .unwrap();
    assert!(matches!(
        effects[0],
        RatchetEffect::Halt(cairn_core::FailureId::R02)
    ));
    assert_eq!(responder.state(), RatchetState::Halted);
    let (mut initiator, _, _) = pair();
    let early = initiator
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &public,
                absorb: false,
            },
            &mut AbsorbQueue::new(),
            None,
        )
        .unwrap();
    assert!(matches!(early[0], RatchetEffect::Halt(_)));
}

#[test]
fn m4_step_matches_combine_and_five_derivations() {
    let rk = SecretBytes::new([4u8; 32]);
    let dh = SecretBytes::new([5u8; 32]);
    let x_next = [6u8; 32];
    let x_c = [7u8; 32];
    let fp_i = [1u8; 32];
    let fp_r = [2u8; 32];
    let th = [3u8; 32];
    let secret = step(rk, &dh, &x_next, &x_c, None, &fp_i, &fp_r, &th, 1).unwrap();
    let keys = epoch_keys(secret).unwrap();
    assert_eq!(keys.rk.expose().len(), 32);
    assert_ne!(keys.ck_i2r.expose(), keys.ck_r2i.expose());
}

#[test]
fn m4_confirmed_key_proposes_before_thirty_two_frames() {
    let (mut initiator, _, _) = pair();
    let mut queue = AbsorbQueue::new();
    queue.push(1, SecretBytes::new([8; 32]), true).unwrap();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 20 });
    let effects = initiator
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, Some(&mut rng))
        .unwrap();
    assert!(matches!(
        effects[1],
        RatchetEffect::SendProposal { absorb: true, .. }
    ));
    assert!(queue.is_empty());
}

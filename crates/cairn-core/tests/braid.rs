//! One lossless Braid epoch: both sides derive the same output key.
#![forbid(unsafe_code)]

use cairn_core::braid_machine::{Braid, BraidEffect};
use cairn_core::ratchet::AbsorbQueue;
use cairn_core::{kdf_ok, lossless_epoch, Authenticator};
use cairn_primitives::{Entropy, PrimError, SecretBytes};

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16].wrapping_add(i as u8);
        }
        Ok(())
    }
}

#[test]
fn m5_lossless_epoch_keys_match_and_a_bad_header_mac_is_b02() {
    let b_init = SecretBytes::new([0x11; 32]);
    let mut alice = SeqEntropy { next: 1 };
    let mut bob = SeqEntropy { next: 80 };
    let (key_a, key_b) = lossless_epoch(&b_init, 1, &mut alice, &mut bob).unwrap();
    assert_eq!(key_a.expose(), key_b.expose());
    let other = kdf_ok(&SecretBytes::new([9; 32]), 2).unwrap();
    assert_ne!(key_a.expose(), other.expose());
    let auth = Authenticator::init(1, &b_init).unwrap();
    let err = auth.verify_hdr(1, &[0u8; 64], &[1u8; 32]).unwrap_err();
    assert!(matches!(
        err,
        cairn_core::CoreError::Reject(cairn_core::FailureId::B02)
    ));
}

fn pump(
    from: &mut Braid,
    to: &mut Braid,
    from_queue: &mut AbsorbQueue,
    to_queue: &mut AbsorbQueue,
    rng: &mut SeqEntropy,
) {
    loop {
        let effects = from.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for effect in effects {
            if let BraidEffect::SendChunk(chunk) = effect {
                let back = to.chunk(&chunk, to_queue, Some(rng)).unwrap();
                for reply in back {
                    match reply {
                        BraidEffect::SendAck { object_id } => {
                            let _ = from.ack::<SeqEntropy>(object_id, from_queue, None);
                        }
                        BraidEffect::SendChunk(_) => panic!("unexpected chunk"),
                        BraidEffect::Halt(_) => panic!("halt"),
                    }
                }
            }
        }
    }
}

#[test]
fn m5_chunked_epoch_confirms_the_same_key_on_both_queues() {
    let b_init = SecretBytes::new([0x22; 32]);
    let mut alice_rng = SeqEntropy { next: 3 };
    let mut bob_rng = SeqEntropy { next: 90 };
    let mut alice = Braid::ek_sender(1, &b_init, 206).unwrap();
    let mut bob = Braid::ek_receiver(1, &b_init, 206).unwrap();
    let mut aq = AbsorbQueue::new();
    let mut bq = AbsorbQueue::new();
    alice.due(Some(&mut alice_rng), &mut aq).unwrap();
    pump(&mut alice, &mut bob, &mut aq, &mut bq, &mut bob_rng);
    pump(&mut bob, &mut alice, &mut bq, &mut aq, &mut alice_rng);
    pump(&mut alice, &mut bob, &mut aq, &mut bq, &mut bob_rng);
    pump(&mut bob, &mut alice, &mut bq, &mut aq, &mut alice_rng);
    assert!(aq.oldest_confirmed(), "alice queue {:?}", aq.len());
    assert!(bq.oldest_confirmed(), "bob queue {}", bq.len());
    let (_, key_a) = aq.pop().unwrap();
    let (_, key_b) = bq.pop().unwrap();
    assert_eq!(key_a.expose(), key_b.expose());
}

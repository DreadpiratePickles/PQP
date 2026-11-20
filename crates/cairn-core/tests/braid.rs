//! One lossless Braid epoch: both sides derive the same output key.
#![forbid(unsafe_code)]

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

//! Decoder fuzz for the state store. Same idea as `cairn-core`'s `decode_fuzz`.
#![forbid(unsafe_code)]

use cairn_primitives::SecretBytes;
use cairn_store::keyring::decode_slot;
use cairn_store::record::{open_record, seal_record};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        (self.0 >> 33) as u8
    }

    fn fill(&mut self, out: &mut [u8]) {
        for byte in out {
            *byte = self.next();
        }
    }
}

#[test]
fn random_slots_and_records_do_not_panic() {
    let mut g = Lcg(0xA11CE);
    let key = SecretBytes::new([7u8; 32]);
    for n in 0..64usize {
        let mut buf = vec![0u8; n];
        g.fill(&mut buf);
        let _ = decode_slot(&buf);
        let _ = open_record(&buf, &key);
    }
    let sealed = seal_record(3, 1, &key, b"body").expect("seal");
    assert!(open_record(&sealed, &key).is_some());
    let mut flipped = sealed.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 0x01;
    assert!(open_record(&flipped, &key).is_none());
    let mut slot = vec![0u8; 50];
    g.fill(&mut slot);
    assert!(decode_slot(&slot).is_none());
}

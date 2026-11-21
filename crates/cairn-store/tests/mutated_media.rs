//! No panic on hostile medium contents (R9). This is the one experiment of the
//! first M1 review that asserted correct behaviour rather than a defect (`e7`
//! in `stages/03_verify/output/experiments/m1_review_m1.rs`). It was carried
//! over when the experiment targets were removed from this crate, with frames
//! of other `version` bytes (R7-20) and `format` after a failed boot (R7-21)
//! added to what is mutated and called.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{aead, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot, DecodedSlot};
use cairn_store::mem::MemMedium;
use cairn_store::record::seal_record;
use cairn_store::{Medium, RecordSlot, SessionStatus, Store, KEY_SLOT_LEN};

use common::{entropy, fp, SeqEntropy};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        self.0 >> 24
    }
}

/// A frame laid out as §8 says (line 641 for the associated data), with any
/// `version` byte.
fn frame(
    version: u8,
    record_id: u16,
    generation: u64,
    key: &SecretBytes<32>,
    plain: &[u8],
) -> Vec<u8> {
    let mut header = vec![version];
    header.extend_from_slice(&record_id.to_be_bytes());
    header.extend_from_slice(&generation.to_be_bytes());
    let mut aad = b"cairn/v1/store/record".to_vec();
    aad.extend_from_slice(&header);
    let sealed = aead::try_seal(key, &[0u8; 12], &aad, plain).expect("seal");
    header.extend_from_slice(&sealed);
    header
}

fn mutate(medium: &mut MemMedium, slots: &[DecodedSlot], g: &mut Lcg) {
    let id = [0u16, 1, 2, 127, 128, 129, 200, 65535][(g.next() % 8) as usize];
    let which = if g.next().is_multiple_of(2) {
        RecordSlot::A
    } else {
        RecordSlot::B
    };
    match g.next() % 8 {
        0 => {
            let len = (g.next() % 80) as usize;
            let bytes: Vec<u8> = (0..len).map(|_| g.next() as u8).collect();
            let _ = medium.write_record(id, which, &bytes);
        }
        1 => {
            // A record that opens under a real key but holds arbitrary plaintext.
            let slot = &slots[(g.next() as usize) % slots.len()];
            let len = [0usize, 1, 45, 46, 47, 2114, 2115, 2116, 2200][(g.next() % 9) as usize];
            let mut plain: Vec<u8> = (0..len).map(|_| g.next() as u8).collect();
            if !plain.is_empty() && g.next().is_multiple_of(2) {
                plain[0] = 1;
            }
            if plain.len() > 1 && g.next().is_multiple_of(2) {
                plain[1] = (g.next() % 3) as u8;
            }
            let frame = seal_record(slot.record_id, slot.generation, &slot.key, &plain).unwrap();
            let _ = medium.write_record(slot.record_id, which, &frame);
        }
        2 => {
            if let Some(mut bytes) = medium.read_record(id, which).expect("record") {
                if !bytes.is_empty() {
                    let at = (g.next() as usize) % bytes.len();
                    bytes[at] ^= 1 << (g.next() % 8);
                    let cut = (g.next() as usize) % (bytes.len() + 1);
                    if g.next().is_multiple_of(3) {
                        bytes.truncate(cut);
                    }
                    let _ = medium.write_record(id, which, &bytes);
                }
            }
        }
        3 => {
            let mut raw = [0u8; KEY_SLOT_LEN];
            for byte in &mut raw {
                *byte = g.next() as u8;
            }
            raw[0] = 0;
            raw[1] = (g.next() % 4) as u8;
            let _ = medium.write_key_slot(&raw, None);
        }
        4 => {
            let generation = [0u64, 1, 2, u64::MAX - 1, u64::MAX][(g.next() % 5) as usize];
            let id = [0u16, 1, 2, 127, 128, 129, 65535][(g.next() % 7) as usize];
            let key = SecretBytes::new([g.next() as u8; 32]);
            let _ = medium.write_key_slot(&encode_slot(id, generation, &key), None);
            if g.next().is_multiple_of(2) {
                let frame = seal_record(id, generation, &key, &[1u8; 50]).unwrap();
                let _ = medium.write_record(id, which, &frame);
            }
        }
        5 => {
            // A record of another version that opens under a real key (R7-20).
            let slot = &slots[(g.next() as usize) % slots.len()];
            let version = [0u8, 2, 0x7f, 0xff][(g.next() % 4) as usize];
            let frame = frame(
                version,
                slot.record_id,
                slot.generation,
                &slot.key,
                b"later",
            );
            let _ = medium.write_record(slot.record_id, which, &frame);
        }
        6 => {
            let _ = medium.destroy_record(id, which);
        }
        _ => {
            let all = medium.key_slots().expect("ring");
            if !all.is_empty() {
                let addr = all[(g.next() as usize) % all.len()].0;
                let _ = medium.destroy_key_slot(addr);
            }
        }
    }
}

#[test]
fn boot_and_format_do_not_panic_on_mutated_media() {
    let mut g = Lcg(0xC0FFEE);
    for round in 0..2000u32 {
        let mut rng = entropy(u128::from(round) + 10);
        let mut store = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
        store
            .create_session(0, fp(1), SessionStatus::Paired, b"hot0", b"cold0", &mut rng)
            .unwrap();
        store
            .create_session(
                63,
                fp(2),
                SessionStatus::Pending,
                b"hot63",
                b"cold63",
                &mut rng,
            )
            .unwrap();
        store
            .commit_session::<SeqEntropy>(0, b"x", Some(b"y"), None)
            .unwrap();
        let slots: Vec<DecodedSlot> = store
            .medium()
            .key_slots()
            .expect("ring")
            .iter()
            .filter_map(|(_, bytes)| decode_slot(bytes))
            .collect();
        for _ in 0..(1 + g.next() % 4) {
            mutate(store.medium_mut(), &slots, &mut g);
        }
        let mut brng = entropy(u128::from(round) + 5000);
        match Store::boot_keeping(store.into_medium().reboot(), &mut brng) {
            Ok((mut store, _)) => {
                for s in 0..=255u8 {
                    let _ = store.load_session(s);
                    let _ = store.commit_session::<SeqEntropy>(s, b"z", None, None);
                }
            }
            Err(kept) => {
                let _ = Store::format_keeping(kept.medium.reboot(), &mut brng);
            }
        }
    }
}

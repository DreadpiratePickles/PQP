//! Store behaviour fixed by the rulings of part 1 of
//! `stages/00_design/output/revision7_rulings.md` that the conformance units
//! (`conformance/tests/m1_rulings/`) do not reach: a cold record of a later
//! version, bytes that only look like a later version, and the invalid slots
//! of a lost session.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{aead, hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, RecordSlot, SessionStatus, Store, StoreError, KEY_SLOT_LEN};

use common::{entropy, fp, SeqEntropy};

/// §8 line 641: `AAD = "cairn/v1/store/record" || version || record_id || generation`.
const LABEL_RECORD: &[u8] = b"cairn/v1/store/record";
/// §8 key ratchet: cold key = `Expand(wk_(g+1), "cairn/v1/store/cold", 32)`.
const LABEL_COLD: &[u8] = b"cairn/v1/store/cold";

fn fresh() -> Store<MemMedium> {
    Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format")
}

fn boot(medium: MemMedium, seed: u128) -> (Store<MemMedium>, cairn_store::BootReport) {
    match Store::boot_keeping(medium.reboot(), &mut entropy(seed)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

/// A state-record frame as §8 lays it out, with any `version` byte.
fn frame(version: u8, record_id: u16, generation: u64, key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let mut header = vec![version];
    header.extend_from_slice(&record_id.to_be_bytes());
    header.extend_from_slice(&generation.to_be_bytes());
    let mut aad = LABEL_RECORD.to_vec();
    aad.extend_from_slice(&header);
    let sealed = aead::try_seal(&SecretBytes::new(*key), &[0u8; 12], &aad, plain).expect("seal");
    header.extend_from_slice(&sealed);
    header
}

/// Session 0 at generation 0 (its first key still on the medium) and session
/// 1 with one commit. Returns session 0's `wk_0`.
fn two_sessions() -> (MemMedium, [u8; 32]) {
    let mut rng = entropy(2);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"h1", b"c1", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(1, b"h1-1", None, None)
        .unwrap();
    let wk0 = store
        .medium()
        .key_slots()
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .find(|slot| slot.record_id == 1)
        .map(|slot| *slot.key.expose())
        .expect("session 0's key");
    (store.into_medium(), wk0)
}

/// Every non-destroyed key slot claiming record 1 or 2, and the four record
/// slots of session 0.
fn session_0_material(medium: &MemMedium) -> (Vec<[u8; KEY_SLOT_LEN]>, Vec<Option<Vec<u8>>>) {
    let mut slots: Vec<[u8; KEY_SLOT_LEN]> = medium
        .key_slots()
        .iter()
        .filter(|(_, bytes)| {
            bytes.iter().any(|byte| *byte != 0)
                && matches!(u16::from_be_bytes([bytes[0], bytes[1]]), 1 | 2)
        })
        .map(|(_, bytes)| *bytes)
        .collect();
    slots.sort_unstable();
    let mut records = Vec::new();
    for id in [1u16, 2] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            records.push(medium.read_record(id, slot));
        }
    }
    (slots, records)
}

/// R7-20: a cold record that opens under its cold key with a `version` byte
/// this build does not know makes the session unavailable, not lost. Nothing
/// of it is written or destroyed, at this boot or the next, and the other
/// session is in service.
#[test]
fn a_cold_record_of_a_later_version_is_unavailable_and_kept() {
    let (mut medium, wk0) = two_sessions();
    let mut cold_key = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(wk0), LABEL_COLD, &mut cold_key).expect("expand");
    medium
        .write_record(2, RecordSlot::A, &frame(0x02, 2, 0, &cold_key, b"later"))
        .unwrap();
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (mut store, report) = boot(medium, 10 + round);
        assert!(report.lost_sessions.is_empty(), "{report:?}");
        assert_eq!(report.unavailable_sessions, vec![0], "{report:?}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        let mutations = store.medium().mutations();
        assert_eq!(
            store.commit_session::<SeqEntropy>(0, b"x", None, None),
            Err(StoreError::Unavailable)
        );
        assert_eq!(store.medium().mutations(), mutations);
        assert_eq!(
            store.table().entries[0],
            Some((fp(1), SessionStatus::Paired))
        );
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"h1-1");
        store
            .commit_session::<SeqEntropy>(1, b"h1-1", None, None)
            .unwrap();
        medium = store.into_medium();
    }
}

/// Only a frame that opens counts as a later version. Bytes whose first byte
/// is another version but that do not open under the record's key (noise, a
/// frame under another key, or a frame naming another record id) are a record
/// that does not open: the session is lost (S-01), and still nothing of it is
/// destroyed.
#[test]
fn a_version_byte_alone_does_not_make_a_record_unavailable() {
    let (_, wk0) = two_sessions();
    let mut noise = vec![0x02u8];
    noise.extend((0..90u8).map(|i| i.wrapping_mul(37) ^ 0x5a));
    let cases: [(&str, Vec<u8>); 3] = [
        ("noise", noise),
        ("another key", frame(0x02, 1, 0, &[0x33; 32], b"later")),
        ("another record id", frame(0x02, 3, 0, &wk0, b"later")),
    ];
    for (what, bytes) in cases {
        let (mut medium, _) = two_sessions();
        medium.write_record(1, RecordSlot::A, &bytes).unwrap();
        let before = session_0_material(&medium);
        let (store, report) = boot(medium, 20);
        assert_eq!(report.lost_sessions, vec![0], "{what}: {report:?}");
        assert!(report.unavailable_sessions.is_empty(), "{what}");
        assert_eq!(store.load_session(0), Err(StoreError::Lost), "{what}");
        assert_eq!(session_0_material(store.medium()), before, "{what}");
    }
}

/// S-03 destroys an invalid slot after the boot commit of its record. A lost
/// session has no boot commit, so an invalid slot that claims its hot id is
/// its material and stays (R7-20); a delete removes it with the rest.
#[test]
fn an_invalid_slot_of_a_lost_session_stays_until_the_session_is_deleted() {
    let (mut medium, _) = two_sessions();
    medium.destroy_record(1, RecordSlot::A).unwrap();
    let mut torn = encode_slot(1, 7, &SecretBytes::new([0x6b; 32]));
    torn[KEY_SLOT_LEN - 1] ^= 1;
    medium.write_key_slot(&torn, None).unwrap();
    let in_dump = |medium: &MemMedium| medium.dump().windows(KEY_SLOT_LEN).any(|w| w == torn);
    let before = session_0_material(&medium);
    let (store, report) = boot(medium, 30);
    assert_eq!(report.lost_sessions, vec![0]);
    assert!(in_dump(store.medium()), "the invalid slot was destroyed");
    assert_eq!(session_0_material(store.medium()), before);

    let mut store = store;
    store.delete_session(0, &mut entropy(31)).unwrap();
    assert!(!in_dump(store.medium()), "a delete left the invalid slot");
    // The delete destroyed every slot claiming the hot id; boot step 3 finds
    // the cold record (the hot one was destroyed above).
    let (store, report) = boot(store.into_medium(), 32);
    assert_eq!(report.destroyed_unlisted, vec![2]);
    assert!(!in_dump(store.medium()));
    assert_eq!(store.load_session(1).unwrap().0, b"h1-1");
}

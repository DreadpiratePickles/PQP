//! Tests for the findings of the M1 review (`stages/03_verify/output/m1_store_review.md`).
//!
//! Each test states the behaviour §8 asks for and fails while the finding is
//! open. The reviewer's own experiments (`review_m1*.rs`) assert the opposite:
//! that the defect is present.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot, DecodedSlot};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError};

use common::{entropy, fp, SeqEntropy};

const LABEL_NEXT: &[u8] = b"cairn/v1/store/next";

fn fresh() -> Store<MemMedium> {
    let mut rng = entropy(1);
    Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format")
}

fn boot(medium: MemMedium, seed: u128) -> (Store<MemMedium>, cairn_store::BootReport) {
    let mut rng = entropy(seed);
    match Store::boot_keeping(medium.reboot(), &mut rng) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

fn valid_slots(medium: &MemMedium, record_id: u16) -> Vec<DecodedSlot> {
    medium
        .key_slots()
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .collect()
}

/// Key slots, valid or not, whose first two bytes claim `record_id` and that
/// are not already destroyed (all zero).
fn claiming_slots(medium: &MemMedium, record_id: u16) -> usize {
    medium
        .key_slots()
        .iter()
        .filter(|(_, bytes)| {
            bytes.iter().any(|byte| *byte != 0)
                && u16::from_be_bytes([bytes[0], bytes[1]]) == record_id
        })
        .count()
}

fn in_dump(medium: &MemMedium, key: &[u8; 32]) -> bool {
    medium.dump().windows(32).any(|window| window == key)
}

fn expand_next(key: &SecretBytes<32>) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(key, LABEL_NEXT, &mut out).expect("expand");
    out
}

// ---------------------------------------------------------------- M1-F1

/// §8 boot step 3 and S-03: a key slot of a record the global record does not
/// list is destroyed at boot even when no record slot of that record exists.
/// One power loss, right after `create_session` programmed the new hot key.
#[test]
fn f1_boot_destroys_an_unlisted_key_slot_that_has_no_record() {
    let mut rng = entropy(2);
    let mut store = fresh();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let orphan = *valid_slots(store.medium(), 1)[0].key.expose();
    let (store, report) = boot(store.into_medium(), 100);
    assert!(store.table().entries[0].is_none());
    assert_eq!(claiming_slots(store.medium(), 1), 0, "{report:?}");
    assert!(!in_dump(store.medium(), &orphan));
    assert_eq!(report.destroyed_unlisted, vec![1]);
}

/// §8 Session deletion: "A power loss in between is finished by boot step 3",
/// for every pair of power-loss points (one in the delete, one in the boot
/// that follows). After one further clean boot the deleted session's wrapping
/// key is not in the dump (R10).
#[test]
fn f1_deleted_session_key_is_gone_after_any_two_power_losses() {
    for first in 0..8u64 {
        for second in 0..16u64 {
            for torn in [false, true] {
                let mut rng = entropy(3);
                let mut store = fresh();
                store
                    .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
                    .unwrap();
                for i in 0..5u8 {
                    store
                        .commit_session::<SeqEntropy>(0, &[i], Some(&[i]), None)
                        .unwrap();
                }
                let key = *valid_slots(store.medium(), 1)[0].key.expose();
                let n = store.medium().mutations();
                store.medium_mut().fail_at(n + first, torn);
                let deleted = store.delete_session(0, &mut rng);
                let mut medium = store.into_medium().reboot();
                let start = medium.mutations();
                medium.fail_at(start + second, torn);
                let mut brng = entropy(200);
                let medium = match Store::boot_keeping(medium, &mut brng) {
                    Ok((store, _)) => store.into_medium(),
                    Err(kept) => {
                        assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
                        kept.medium
                    }
                };
                let (store, _) = boot(medium, 201);
                let label = format!("delete fault +{first}, boot fault +{second}, torn {torn}");
                if store.table().entries[0].is_some() {
                    // The global commit of the delete never became durable.
                    assert!(deleted.is_err(), "{label}");
                    assert!(store.load_session(0).is_ok(), "{label}");
                    continue;
                }
                assert!(!in_dump(store.medium(), &key), "{label}");
                assert_eq!(claiming_slots(store.medium(), 1), 0, "{label}");
                assert!(store.medium().read_record(1, RecordSlot::A).is_none());
                assert!(store.medium().read_record(1, RecordSlot::B).is_none());
                assert!(store.medium().read_record(2, RecordSlot::A).is_none());
                assert!(store.medium().read_record(2, RecordSlot::B).is_none());
            }
        }
    }
}

/// S-03: valid and invalid key slots for record ids the table does not list
/// (a free session, a cold id, an id past the last session) are destroyed, and
/// their record slots too, whichever of the two exists.
#[test]
fn f1_boot_step_3_covers_keys_without_records_and_records_without_keys() {
    let mut rng = entropy(4);
    let mut store = fresh();
    store
        .create_session(2, fp(1), SessionStatus::Paired, b"keep", b"c", &mut rng)
        .unwrap();
    let medium = store.medium_mut();
    let planted = [
        encode_slot(1, 9, &SecretBytes::new([0x61; 32])),
        encode_slot(6, 0, &SecretBytes::new([0x62; 32])), // the cold id of session 2
        encode_slot(129, 3, &SecretBytes::new([0x63; 32])),
        encode_slot(65535, 3, &SecretBytes::new([0x64; 32])),
    ];
    for slot in &planted {
        medium.write_key_slot(slot, None).unwrap();
    }
    let mut torn = encode_slot(3, 1, &SecretBytes::new([0x65; 32]));
    torn[49] ^= 1;
    medium.write_key_slot(&torn, None).unwrap();
    medium.write_record(9, RecordSlot::B, b"leftover").unwrap();
    let (store, report) = boot(store.into_medium(), 300);
    for key in [[0x61u8; 32], [0x62; 32], [0x63; 32], [0x64; 32], [0x65; 32]] {
        assert!(!in_dump(store.medium(), &key), "{key:02x?}");
    }
    assert_eq!(report.destroyed_unlisted, vec![1, 3, 6, 9, 129, 65535]);
    assert_eq!(store.medium().record_ids(), vec![0, 5, 6]);
    assert_eq!(store.load_session(2).unwrap().0, b"keep");
    assert_eq!(valid_slots(store.medium(), 5).len(), 1);
}

/// Boot step 3 destroys the keys of an unlisted record before its record
/// slots, so a power loss inside step 3 never leaves a key without the record
/// slot that the next boot would find it by.
#[test]
fn f1_unlisted_keys_are_destroyed_before_unlisted_records() {
    use cairn_store::mem::MemOp;
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 3, false);
    assert!(store.delete_session(0, &mut rng).is_err());
    let medium = store.into_medium();
    let mark = medium.op_log().len();
    let (store, _) = boot(medium, 400);
    let ops = &store.medium().op_log()[mark..];
    let last_key = ops
        .iter()
        .rposition(|op| matches!(op, MemOp::DestroyKeySlot { .. }))
        .expect("a key destroy");
    let first_record = ops
        .iter()
        .position(|op| matches!(op, MemOp::DestroyRecord { .. }))
        .expect("a record destroy");
    assert!(last_key < first_record, "{last_key} {first_record}");
}

// ---------------------------------------------------------------- M1-F4

/// A session with two valid hot keys (a commit lost power on its record
/// write) whose cold record is then damaged. Returns the store before boot
/// and the two hot keys.
fn about_to_be_lost() -> (MemMedium, Vec<[u8; 32]>) {
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"secret-hot",
            b"c",
            &mut rng,
        )
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"other", b"oc", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"secret-hot-1", None, None)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"secret-hot-2", None, None)
        .is_err());
    let mut medium = store.into_medium().reboot();
    medium.write_record(2, RecordSlot::A, b"garbage").unwrap();
    let keys: Vec<[u8; 32]> = valid_slots(&medium, 1)
        .iter()
        .map(|slot| *slot.key.expose())
        .collect();
    assert_eq!(keys.len(), 2);
    (medium, keys)
}

fn assert_session_0_is_purged(store: &Store<MemMedium>, keys: &[[u8; 32]], label: &str) {
    assert_eq!(
        store.table().entries[0],
        Some((fp(1), SessionStatus::Lost)),
        "{label}"
    );
    assert_eq!(store.load_session(0), Err(StoreError::Lost), "{label}");
    assert_eq!(claiming_slots(store.medium(), 1), 0, "{label}");
    for key in keys {
        assert!(!in_dump(store.medium(), key), "{label}");
    }
    for id in [1u16, 2] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            assert!(store.medium().read_record(id, slot).is_none(), "{label}");
        }
    }
    assert_eq!(store.load_session(1).unwrap().0, b"other", "{label}");
}

/// §8 boot step 2 and the r2 decision "no older key survives a boot" (R10):
/// a session marked lost keeps no key slot and no record slot. The user is
/// told to re-pair, so nothing of the session is worth keeping.
#[test]
fn f4_a_lost_session_keeps_no_key_and_no_record() {
    let (medium, keys) = about_to_be_lost();
    let (store, report) = boot(medium, 300);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_session_0_is_purged(&store, &keys, "first boot");
    let (store, report) = boot(store.into_medium(), 301);
    assert_eq!(report.lost_sessions, vec![0]);
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
    assert_session_0_is_purged(&store, &keys, "second boot");
}

/// The purge is finished by a later boot wherever power fails in it, and a
/// session once found lost never loads again at an older generation: the Lost
/// status is durable before the first of its keys is destroyed.
#[test]
fn f4_power_loss_while_marking_lost_never_resurrects_the_session() {
    let (clean, _) = about_to_be_lost();
    let before = clean.mutations();
    let (store, _) = boot(clean, 300);
    let total = store.medium().mutations() - before;
    assert!(total > 6);
    for offset in 0..total {
        for torn in [false, true] {
            let (mut medium, keys) = about_to_be_lost();
            let start = medium.mutations();
            medium.fail_at(start + offset, torn);
            let mut rng = entropy(300);
            let kept = Store::boot_keeping(medium, &mut rng).expect_err("armed");
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            let (store, report) = boot(kept.medium, 302);
            assert_eq!(report.lost_sessions, vec![0], "offset {offset} torn {torn}");
            assert_session_0_is_purged(&store, &keys, &format!("offset {offset} torn {torn}"));
        }
    }
}

// ---------------------------------------------------------------- M1-F3, M1-F2

/// §8 key ratchet: `wk_0` is 32 fresh bytes drawn when the record is created.
/// A key slot left under the new session's record id (by an earlier session at
/// that index, or planted) is destroyed before generation 0 is programmed, so
/// the next boot cannot root the new session's ratchet on it.
#[test]
fn f3_create_clears_stale_keys_and_records_of_its_record_ids() {
    let mut rng = entropy(6);
    let mut store = fresh();
    let stale = SecretBytes::new([0x5e; 32]);
    let medium = store.medium_mut();
    medium
        .write_key_slot(&encode_slot(1, 5, &stale), None)
        .unwrap();
    medium.write_record(1, RecordSlot::B, b"old-hot").unwrap();
    medium.write_record(2, RecordSlot::B, b"old-cold").unwrap();
    store
        .create_session(0, fp(9), SessionStatus::Paired, b"new-h", b"new-c", &mut rng)
        .unwrap();
    assert!(!in_dump(store.medium(), stale.expose()));
    assert!(store.medium().read_record(1, RecordSlot::B).is_none());
    assert!(store.medium().read_record(2, RecordSlot::B).is_none());
    let wk0 = SecretBytes::new(*valid_slots(store.medium(), 1)[0].key.expose());
    store
        .commit_session::<SeqEntropy>(0, b"new-1", None, None)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"new-2", None, None)
        .unwrap();
    let (store, report) = boot(store.into_medium(), 500);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"new-2");
    let now = valid_slots(store.medium(), 1);
    assert_eq!(now.len(), 1);
    // Generations 0, 1 and 2 by the session, 3 by the boot commit: the chain
    // starts at this session's own wk_0 and nowhere else.
    assert_eq!(now[0].generation, 3);
    let wk1 = SecretBytes::new(expand_next(&wk0));
    let wk2 = SecretBytes::new(expand_next(&wk1));
    assert_eq!(now[0].key.expose(), &expand_next(&wk2));
    assert_ne!(now[0].key.expose(), &expand_next(&stale));
}

/// §8 boot step 1: load the highest generation whose record opens under its
/// own valid slot. A second valid slot of the same generation with another key
/// does not make the session lost; the slot that opens the record is the key.
#[test]
fn f2_a_foreign_key_of_the_same_generation_does_not_lose_the_session() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let own = SecretBytes::new(*valid_slots(store.medium(), 1)[0].key.expose());
    let foreign = SecretBytes::new([0x4f; 32]);
    store
        .medium_mut()
        .write_key_slot(&encode_slot(1, 0, &foreign), None)
        .unwrap();
    let (store, report) = boot(store.into_medium(), 600);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h".to_vec(), b"c".to_vec())
    );
    let now = valid_slots(store.medium(), 1);
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].generation, 1);
    assert_eq!(now[0].key.expose(), &expand_next(&own));
    assert!(!in_dump(store.medium(), foreign.expose()));
    assert!(!in_dump(store.medium(), own.expose()));
}

/// The reviewer's E1 sequence end to end: a create interrupted after its key
/// slot, a boot, a second create at the same index, a boot. The session loads.
#[test]
fn f2_recreate_after_an_interrupted_create_survives_the_next_boot() {
    let mut rng = entropy(2);
    let mut store = fresh();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .is_err());
    let (mut store, _) = boot(store.into_medium(), 100);
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let (store, report) = boot(store.into_medium(), 101);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h".to_vec(), b"c".to_vec())
    );
}

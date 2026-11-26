//! Tests for the findings of the M1 review (`stages/03_verify/output/m1_store_review.md`).
//!
//! Each test states the behaviour §8 asks for and fails while the finding is
//! open. The reviewer's own experiments, kept as records under
//! `stages/03_verify/output/experiments/`, assert the opposite: that the
//! defect is present.
//!
//! The M1-F2 and M1-F4 tests and the M1-F5 wipe test follow the rulings of
//! `stages/00_design/output/revision7_rulings.md` (R7-19 iii, R7-20, R7-21),
//! which replaced the reading this file first pinned: a lost session is now
//! kept, not purged, and `format` no longer wipes a medium that holds sessions.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot, DecodedSlot};
use cairn_store::mem::MemMedium;
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError, KEY_SLOT_LEN,
};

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
        .expect("ring")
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
        .expect("ring")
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
                assert!(store
                    .medium()
                    .read_record(1, RecordSlot::A)
                    .expect("record")
                    .is_none());
                assert!(store
                    .medium()
                    .read_record(1, RecordSlot::B)
                    .expect("record")
                    .is_none());
                assert!(store
                    .medium()
                    .read_record(2, RecordSlot::A)
                    .expect("record")
                    .is_none());
                assert!(store
                    .medium()
                    .read_record(2, RecordSlot::B)
                    .expect("record")
                    .is_none());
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
    assert_eq!(
        store.medium().record_ids().expect("record ids"),
        vec![0, 5, 6]
    );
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

/// Everything the medium holds for session 0: every key slot that claims its
/// hot or cold id and is not destroyed, and its four record slots. Two equal
/// values mean nothing of session 0 was written or destroyed.
type Material = (Vec<[u8; KEY_SLOT_LEN]>, Vec<Option<Vec<u8>>>);

fn session_0_material(medium: &MemMedium) -> Material {
    let mut slots: Vec<[u8; KEY_SLOT_LEN]> = medium
        .key_slots()
        .expect("ring")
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
            records.push(medium.read_record(id, slot).expect("record"));
        }
    }
    (slots, records)
}

/// R7-20 default: the session is shown lost, sends and accepts nothing, and
/// every key and record of it is still on the medium.
fn assert_session_0_is_lost_and_kept(
    store: &mut Store<MemMedium>,
    keys: &[[u8; 32]],
    before: &Material,
    label: &str,
) {
    assert_eq!(
        store.table().entries[0],
        Some((fp(1), SessionStatus::Lost)),
        "{label}"
    );
    assert_eq!(store.load_session(0), Err(StoreError::Lost), "{label}");
    let mutations = store.medium().mutations();
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"x", None, None),
        Err(StoreError::Lost),
        "{label}"
    );
    assert_eq!(store.medium().mutations(), mutations, "{label}");
    assert_eq!(&session_0_material(store.medium()), before, "{label}");
    for key in keys {
        assert!(in_dump(store.medium(), key), "{label}");
    }
    assert_eq!(store.load_session(1).unwrap().0, b"other", "{label}");
}

/// R7-20 (default until the owner decides): a lost session's row stays, it is
/// shown lost at every boot that finds it so, and nothing of it is destroyed
/// until DELETE_SESSION, which then destroys everything (§8 Session deletion).
/// Replaces `f4_a_lost_session_keeps_no_key_and_no_record`.
#[test]
fn f4_a_lost_session_keeps_its_material_until_it_is_deleted() {
    let (medium, keys) = about_to_be_lost();
    let before = session_0_material(&medium);
    let (mut store, report) = boot(medium, 300);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_session_0_is_lost_and_kept(&mut store, &keys, &before, "first boot");
    let (mut store, report) = boot(store.into_medium(), 301);
    assert_eq!(report.lost_sessions, vec![0]);
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
    assert_session_0_is_lost_and_kept(&mut store, &keys, &before, "second boot");

    store.delete_session(0, &mut entropy(302)).unwrap();
    for key in &keys {
        assert!(!in_dump(store.medium(), key), "delete left a key");
    }
    let (store, report) = boot(store.into_medium(), 303);
    assert!(store.table().entries[0].is_none());
    assert_eq!(report.destroyed_unlisted, vec![1, 2]);
    assert_eq!(claiming_slots(store.medium(), 1), 0);
    for id in [1u16, 2] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            assert!(store
                .medium()
                .read_record(id, slot)
                .expect("record")
                .is_none());
        }
    }
    assert_eq!(store.load_session(1).unwrap().0, b"other");
}

/// Lost is not written anywhere (R7-20), so a power loss at any mutation of
/// the boot that finds the session lost changes nothing of it, and the next
/// boot finds it lost again. Replaces
/// `f4_power_loss_while_marking_lost_never_resurrects_the_session`.
#[test]
fn f4_power_loss_in_a_boot_that_finds_a_session_lost_changes_nothing_of_it() {
    let (clean, _) = about_to_be_lost();
    let before = clean.mutations();
    let (store, _) = boot(clean, 300);
    let total = store.medium().mutations() - before;
    assert!(total > 0);
    for offset in 0..total {
        for torn in [false, true] {
            let label = format!("offset {offset} torn {torn}");
            let (mut medium, keys) = about_to_be_lost();
            let material = session_0_material(&medium);
            let start = medium.mutations();
            medium.fail_at(start + offset, torn);
            let mut rng = entropy(300);
            let kept = Store::boot_keeping(medium, &mut rng).expect_err("armed");
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            assert_eq!(session_0_material(&kept.medium), material, "{label}");
            let (mut store, report) = boot(kept.medium, 302);
            assert_eq!(report.lost_sessions, vec![0], "{label}");
            assert_session_0_is_lost_and_kept(&mut store, &keys, &material, &label);
        }
    }
}

/// A session that is lost at its highest generation while an older one could
/// still load: a commit stopped before step 4 (both keys valid, both hot
/// records open), and the cold record of the newer one is then damaged. The
/// newer generation opens and its cold record does not, so the session is
/// lost (S-01); the older generation, its key and its cold record are intact.
fn lost_with_an_older_loadable_generation() -> MemMedium {
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v0", b"c0", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"v1", Some(b"c1"), None)
        .unwrap();
    let n = store.medium().mutations();
    // Key, cold record and hot record land; the destroy of the old key does not.
    store.medium_mut().fail_at(n + 3, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"v2", Some(b"c2"), None)
        .is_err());
    let mut medium = store.into_medium().reboot();
    assert_eq!(valid_slots(&medium, 1).len(), 2);
    // Cold writes alternate A (create), B, A: the newest is in slot A.
    medium.write_record(2, RecordSlot::A, b"garbage").unwrap();
    medium
}

/// The medium above after a boot that lost power at mutation `first` of it.
fn lost_and_interrupted(first: u64, torn: bool) -> MemMedium {
    let mut medium = lost_with_an_older_loadable_generation();
    let start = medium.mutations();
    medium.fail_at(start + first, torn);
    let kept = Store::boot_keeping(medium, &mut entropy(300)).expect_err("armed");
    assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
    kept.medium.reboot()
}

/// A session must never come back at an older generation (R5: that would
/// reuse message keys and counters). Boot step 1 loads the highest generation
/// that opens, and its cold record does not, so the session is lost; it never
/// falls back to the older generation that would open. Wherever power fails in
/// the boot that finds the session lost, and then in the boot after that, the
/// session stays lost and is reported, and nothing of it is written or
/// destroyed (R7-20: lost is determined again at every boot, not recorded).
/// The old version of this test also required the row to be stored `Lost`
/// and the material to be destroyed.
#[test]
fn f4_a_lost_session_never_comes_back_at_an_older_generation() {
    let clean = lost_with_an_older_loadable_generation();
    let material = session_0_material(&clean);
    let before = clean.mutations();
    let (store, report) = boot(clean, 300);
    assert_eq!(report.lost_sessions, vec![0]);
    let total = store.medium().mutations() - before;
    for first in 0..total {
        for torn in [false, true] {
            let medium = lost_and_interrupted(first, torn);
            let before = medium.mutations();
            let (store, _) = boot(medium, 301);
            let next_boot = store.medium().mutations() - before;
            // `next_boot` itself is past the end: that run has no second fault.
            for second in 0..=next_boot {
                let label = format!("first fault +{first} torn {torn}, second +{second}");
                let mut medium = lost_and_interrupted(first, torn);
                let start = medium.mutations();
                medium.fail_at(start + second, false);
                let medium = match Store::boot_keeping(medium, &mut entropy(301)) {
                    Ok((store, _)) => store.into_medium(),
                    Err(kept) => kept.medium,
                };
                let (store, report) = boot(medium, 302);
                assert_eq!(report.lost_sessions, vec![0], "{label}");
                assert_eq!(
                    store.table().entries[0],
                    Some((fp(1), SessionStatus::Lost)),
                    "{label}"
                );
                assert_eq!(store.load_session(0), Err(StoreError::Lost), "{label}");
                assert_eq!(session_0_material(store.medium()), material, "{label}");
            }
        }
    }
}

// ---------------------------------------------------------------- M1-F5

fn format(medium: MemMedium, seed: u128) -> Result<Store<MemMedium>, (StoreError, MemMedium)> {
    let mut rng = entropy(seed);
    Store::format_keeping(medium.reboot(), &mut rng).map_err(|kept| (kept.error, kept.medium))
}

fn boot_error(medium: MemMedium, seed: u128) -> (StoreError, MemMedium) {
    let mut rng = entropy(seed);
    match Store::boot_keeping(medium.reboot(), &mut rng) {
        Ok(_) => panic!("boot succeeded"),
        Err(kept) => (kept.error, kept.medium),
    }
}

fn assert_usable(mut store: Store<MemMedium>, label: &str) {
    let mut rng = entropy(77);
    assert!(store.table().entries.iter().all(Option::is_none), "{label}");
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap_or_else(|error| panic!("{label}: create {error:?}"));
    let (store, report) = boot(store.into_medium(), 78);
    assert!(report.lost_sessions.is_empty(), "{label}");
    assert!(report.destroyed_unlisted.is_empty(), "{label} {report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h", "{label}");
}

/// A power loss at any point of `format` leaves a medium that `boot` refuses
/// as S-01 and that `format` accepts again. Before the fix it could do neither.
#[test]
fn f5_format_recovers_from_a_power_loss_during_format() {
    for index in 0..2u64 {
        for torn in [false, true] {
            let mut medium = MemMedium::new(8, 32);
            medium.fail_at(index, torn);
            let mut rng = entropy(4);
            let kept = Store::format_keeping(medium, &mut rng).unwrap_err();
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            let (error, medium) = boot_error(kept.medium, 5);
            assert_eq!(error, StoreError::Lost);
            let store = format(medium, 6)
                .unwrap_or_else(|(error, _)| panic!("format {index} {torn}: {error:?}"));
            assert_usable(store, &format!("fault {index} torn {torn}"));
        }
    }
}

/// S-01 or S-02 of the global record while a session's records and wrapping
/// key are still on the medium. That is not an interrupted first format, so
/// neither `boot` nor `format` destroys or writes anything, at this start-up
/// or the next (R7-21, default until the owner decides). Replaces
/// `f5_format_wipes_a_medium_whose_global_record_cannot_be_loaded`.
#[test]
fn f5_format_destroys_nothing_while_session_records_remain() {
    let build = |parse_failure: bool| {
        let mut rng = entropy(8);
        let mut store = fresh();
        store
            .create_session(3, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
            .unwrap();
        store
            .commit_session::<SeqEntropy>(3, b"h2", Some(b"c2"), None)
            .unwrap();
        let session_key = *valid_slots(store.medium(), 7)[0].key.expose();
        let global = valid_slots(store.medium(), 0).remove(0);
        let mut medium = store.into_medium();
        for slot in [RecordSlot::A, RecordSlot::B] {
            if parse_failure {
                // The table's version byte 0x01, then contents that do not
                // parse (S-02). Until ruling U7-S1 of 2026-11-26 this was
                // `b"x"`, whose first byte is now an unknown inner version
                // (`Unavailable`; `u7_fixes.rs`
                // `u7_s1_a_global_record_of_an_unknown_inner_version_is_unavailable_and_not_formatted`).
                let frame = cairn_store::record::seal_record(
                    0,
                    global.generation,
                    &global.key,
                    &[0x01, b'x'],
                )
                .unwrap();
                medium.write_record(0, slot, &frame).unwrap();
            } else {
                medium.destroy_record(0, slot).unwrap();
            }
        }
        (medium, session_key)
    };
    for parse_failure in [false, true] {
        let expected = if parse_failure {
            StoreError::Parse
        } else {
            StoreError::Lost
        };
        let (mut medium, session_key) = build(parse_failure);
        for round in 0..2u128 {
            let label = format!("parse {parse_failure} round {round}");
            let dump = medium.dump();
            let mutations = medium.mutations();
            let (error, kept) = boot_error(medium, 9 + round);
            assert_eq!(error, expected, "{label}");
            let Err((error, kept)) = format(kept, 10 + round) else {
                panic!("{label}: format accepted a medium that holds a session");
            };
            assert_eq!(error, StoreError::Unavailable, "{label}");
            assert_eq!(kept.dump(), dump, "{label}");
            assert_eq!(kept.mutations(), mutations, "{label}");
            assert!(in_dump(&kept, &session_key), "{label}");
            assert_eq!(valid_slots(&kept, 7).len(), 1, "{label}");
            medium = kept;
        }
    }
}

/// `format` still refuses a medium that boots, and changes nothing on it.
#[test]
fn f5_format_refuses_a_medium_that_boots_and_writes_nothing() {
    let mut rng = entropy(12);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let medium = store.into_medium();
    let dump = medium.dump();
    let mutations = medium.mutations();
    let Err((error, medium)) = format(medium, 13) else {
        panic!("format accepted a medium that boots");
    };
    assert_eq!(error, StoreError::Parse);
    assert_eq!(medium.dump(), dump);
    assert_eq!(medium.mutations(), mutations);
    let (store, _) = boot(medium, 14);
    assert_eq!(store.load_session(0).unwrap().0, b"h");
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
        .create_session(
            0,
            fp(9),
            SessionStatus::Paired,
            b"new-h",
            b"new-c",
            &mut rng,
        )
        .unwrap();
    assert!(!in_dump(store.medium(), stale.expose()));
    assert!(store
        .medium()
        .read_record(1, RecordSlot::B)
        .expect("record")
        .is_none());
    assert!(store
        .medium()
        .read_record(2, RecordSlot::B)
        .expect("record")
        .is_none());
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

/// R7-19 (iii): two valid slots of one record and generation with different
/// keys are a corrupted key ring, and the record is lost (S-01), even though
/// one of them opens the record. By R7-20 nothing of it is destroyed and lost
/// is not recorded: once the foreign slot is gone, the next boot loads the
/// session from its own key. Replaces
/// `f2_a_foreign_key_of_the_same_generation_does_not_lose_the_session`.
#[test]
fn f2_a_foreign_key_of_the_same_generation_loses_the_session_and_destroys_nothing() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let own = SecretBytes::new(*valid_slots(store.medium(), 1)[0].key.expose());
    let foreign = SecretBytes::new([0x4f; 32]);
    let planted = encode_slot(1, 0, &foreign);
    store.medium_mut().write_key_slot(&planted, None).unwrap();
    let before = session_0_material(store.medium());
    let (mut store, report) = boot(store.into_medium(), 600);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"x", None, None),
        Err(StoreError::Lost)
    );
    assert_eq!(session_0_material(store.medium()), before);
    assert!(in_dump(store.medium(), own.expose()));
    assert!(in_dump(store.medium(), foreign.expose()));

    let mut medium = store.into_medium();
    let at = medium
        .key_slots()
        .expect("ring")
        .iter()
        .find(|(_, bytes)| *bytes == planted)
        .map(|(addr, _)| *addr)
        .expect("the planted slot is still there");
    medium.destroy_key_slot(at).unwrap();
    let (store, report) = boot(medium, 601);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h".to_vec(), b"c".to_vec())
    );
    let now = valid_slots(store.medium(), 1);
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].generation, 1);
    assert_eq!(now[0].key.expose(), &expand_next(&own));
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

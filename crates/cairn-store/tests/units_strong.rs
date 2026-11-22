//! Stronger versions of the unit tests the M1 review found vacuous or blind
//! to a mutation (M1-F6, and the review's mutation table and coverage table).
//! The first versions stay where they are; each test here names the unit of
//! plan Task 9 it covers and the mutation it is there to catch.
#![forbid(unsafe_code)]

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use cairn_primitives::{
    hkdf_expand_sha256, hkdf_extract_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes,
};
use cairn_store::keyring::{decode_slot, DecodedSlot};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::{open_record, seal_record};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SessionTable, Store, StoreError,
};

use common::{entropy, fp, FailEntropy, SeqEntropy};

const LABEL_NEXT: &[u8] = b"cairn/v1/store/next";

fn fresh() -> Store<MemMedium> {
    let mut rng = entropy(1);
    Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format")
}

fn with_session() -> (Store<MemMedium>, CheckedEntropy<SeqEntropy>) {
    let mut rng = entropy(2);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v0", b"c0", &mut rng)
        .unwrap();
    (store, rng)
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

fn only_key(medium: &MemMedium, record_id: u16) -> DecodedSlot {
    let mut slots = valid_slots(medium, record_id);
    assert_eq!(slots.len(), 1, "record {record_id}");
    slots.remove(0)
}

fn expand_next(key: &SecretBytes<32>) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(key, LABEL_NEXT, &mut out).expect("expand");
    out
}

fn in_dump(medium: &MemMedium, key: &[u8; 32]) -> bool {
    medium.dump().windows(32).any(|window| window == key)
}

/// The record slot of `record_id` that opens under `slot`, and its plaintext.
fn opening_slot(medium: &MemMedium, record_id: u16, slot: &DecodedSlot) -> (RecordSlot, Vec<u8>) {
    let mut found = Vec::new();
    for which in [RecordSlot::A, RecordSlot::B] {
        if let Some(bytes) = medium.read_record(record_id, which).expect("record") {
            if let Some(opened) = open_record(&bytes, &slot.key) {
                assert_eq!(opened.generation, slot.generation);
                found.push((which, opened.plaintext.clone()));
            }
        }
    }
    assert_eq!(
        found.len(),
        1,
        "record {record_id} opens in {} slots",
        found.len()
    );
    found.remove(0)
}

/// Every draw the store made, in order.
type Draws = Rc<RefCell<Vec<Vec<u8>>>>;

struct Recording {
    inner: SeqEntropy,
    log: Draws,
}

impl Entropy for Recording {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.inner.fill(out)?;
        self.log.borrow_mut().push(out.to_vec());
        Ok(())
    }
}

fn recording(seed: u128) -> (CheckedEntropy<Recording>, Draws) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let rng = CheckedEntropy::new(Recording {
        inner: SeqEntropy::new(seed),
        log: Rc::clone(&log),
    });
    (rng, log)
}

fn reseeded(old: &SecretBytes<32>, ikm: &[u8]) -> [u8; 32] {
    let prk = hkdf_extract_sha256(old.expose(), ikm);
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&prk, LABEL_NEXT, &mut out).expect("expand");
    out
}

/// `m1-loaded-record-never-overwritten` (mutation M07). The first version
/// compared both slots before and after with `^`, which also holds when the
/// loaded slot is the one overwritten and the other is absent. Here, for
/// every commit of a run: the slot that held the loaded generation is byte
/// for byte what it was, and the other slot now holds the new generation.
#[test]
fn the_slot_holding_the_loaded_generation_is_never_written() {
    let (mut store, mut rng) = with_session();
    for step in 0..9u8 {
        for record_id in [0u16, 1] {
            let key = only_key(store.medium(), record_id);
            let (loaded_slot, _) = opening_slot(store.medium(), record_id, &key);
            let loaded_bytes = store
                .medium()
                .read_record(record_id, loaded_slot)
                .expect("record")
                .unwrap();
            if record_id == 0 {
                let mut table = store.table().clone();
                table.settings = vec![step];
                store.commit_table(&table, &mut rng).unwrap();
            } else {
                let cold = [step];
                store
                    .commit_session::<SeqEntropy>(
                        0,
                        &[0xaa, step],
                        (step % 2 == 0).then_some(&cold[..]),
                        None,
                    )
                    .unwrap();
            }
            assert_eq!(
                store
                    .medium()
                    .read_record(record_id, loaded_slot)
                    .expect("record"),
                Some(loaded_bytes),
                "record {record_id} step {step}: the loaded slot was overwritten"
            );
            let new_key = only_key(store.medium(), record_id);
            assert_eq!(new_key.generation, key.generation + 1);
            let (new_slot, _) = opening_slot(store.medium(), record_id, &new_key);
            assert_ne!(new_slot, loaded_slot, "record {record_id} step {step}");
        }
    }
    // The same at a boot commit.
    let key = only_key(store.medium(), 1);
    let (loaded_slot, _) = opening_slot(store.medium(), 1, &key);
    let loaded_bytes = store
        .medium()
        .read_record(1, loaded_slot)
        .expect("record")
        .unwrap();
    let (store, _) = boot(store.into_medium(), 30);
    assert_eq!(
        store.medium().read_record(1, loaded_slot).expect("record"),
        Some(loaded_bytes)
    );
    let new_key = only_key(store.medium(), 1);
    assert_ne!(opening_slot(store.medium(), 1, &new_key).0, loaded_slot);
}

/// `m1-cold-key` and the cold slot rule of commit step 2 (mutation M08): the
/// cold record is written into the cold slot the loaded hot record does not
/// name, and the named one is untouched until the hot record is durable.
#[test]
fn a_cold_change_never_writes_the_cold_slot_the_loaded_hot_record_names() {
    let (mut store, _) = with_session();
    for step in 0..6u8 {
        let key = only_key(store.medium(), 1);
        let (_, envelope) = opening_slot(store.medium(), 1, &key);
        let named = if envelope[1] == 0 {
            RecordSlot::A
        } else {
            RecordSlot::B
        };
        let named_bytes = store
            .medium()
            .read_record(2, named)
            .expect("record")
            .unwrap();
        let old_generation = u64::from_be_bytes(envelope[2..10].try_into().unwrap());
        store
            .commit_session::<SeqEntropy>(0, &[step], Some(&[0xc0, step]), None)
            .unwrap();
        assert_eq!(
            store.medium().read_record(2, named).expect("record"),
            Some(named_bytes)
        );
        let key = only_key(store.medium(), 1);
        let (_, envelope) = opening_slot(store.medium(), 1, &key);
        let now = if envelope[1] == 0 {
            RecordSlot::A
        } else {
            RecordSlot::B
        };
        assert_ne!(now, named, "step {step}");
        // The counter increases by 1 on every write (mutation M13).
        let new_generation = u64::from_be_bytes(envelope[2..10].try_into().unwrap());
        assert_eq!(new_generation, old_generation + 1, "step {step}");
        let stored = store.medium().read_record(2, now).expect("record").unwrap();
        assert_eq!(&stored[3..11], &new_generation.to_be_bytes());
    }
}

/// `m1-boot-loads-highest-loadable` (mutation M14). The first version only
/// covers a higher slot that has no record. Here two generations both have a
/// valid key and a record that opens (a commit that lost power before step 4)
/// and boot must load the higher one.
#[test]
fn boot_loads_the_higher_of_two_generations_that_both_open() {
    let (mut store, _) = with_session();
    store
        .commit_session::<SeqEntropy>(0, b"v1", Some(b"c1"), None)
        .unwrap();
    let n = store.medium().mutations();
    // Key, cold record, hot record land; the destroy of the old key does not.
    store.medium_mut().fail_at(n + 3, false);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"v2", Some(b"c2"), None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let medium = store.into_medium().reboot();
    let before = valid_slots(&medium, 1);
    assert_eq!(before.len(), 2);
    for slot in &before {
        opening_slot(&medium, 1, slot);
    }
    let highest = before.iter().map(|slot| slot.generation).max().unwrap();
    let (store, report) = boot(medium, 40);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"v2".to_vec(), b"c2".to_vec())
    );
    assert_eq!(only_key(store.medium(), 1).generation, highest + 1);
}

/// Boot step 2 (mutations M03 and M04): the boot commit is generation H+1
/// derived from `wk_H`, the highest valid slot, not from the key of the
/// generation that loaded; and afterwards no lower slot of the record is
/// valid and no lower key is in the dump.
#[test]
fn boot_commits_from_the_highest_key_and_destroys_every_lower_one() {
    let (mut store, _) = with_session();
    store
        .commit_session::<SeqEntropy>(0, b"v1", None, None)
        .unwrap();
    let n = store.medium().mutations();
    // The key of the next generation lands, its record does not.
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"v2", None, None)
        .is_err());
    let medium = store.into_medium().reboot();
    let before = valid_slots(&medium, 1);
    assert_eq!(before.len(), 2);
    let highest = before
        .iter()
        .max_by_key(|slot| slot.generation)
        .expect("two slots");
    let lower = before
        .iter()
        .min_by_key(|slot| slot.generation)
        .expect("two slots");
    let (highest_generation, highest_key) =
        (highest.generation, SecretBytes::new(*highest.key.expose()));
    let lower_key = *lower.key.expose();
    let (store, report) = boot(medium, 50);
    assert!(report.lost_sessions.is_empty());
    // Generation H-1 is what loads; the key is one step past H.
    assert_eq!(store.load_session(0).unwrap().0, b"v1");
    let now = only_key(store.medium(), 1);
    assert_eq!(now.generation, highest_generation + 1);
    assert_eq!(now.key.expose(), &expand_next(&highest_key));
    assert!(!in_dump(store.medium(), &lower_key));
    assert!(!in_dump(store.medium(), highest_key.expose()));
}

/// `m1-torn-slot-is-invalid` (mutation M15). The first version only shows
/// that the old state loads, which it also does when the check is not
/// verified. Here a torn slot of generation g+1 must not count as a key: the
/// boot commit is generation g+1 derived from `wk_g`. Were the torn slot
/// taken for valid, the boot commit would be g+2 derived from its bytes.
#[test]
fn a_torn_key_slot_is_not_a_key() {
    let (mut store, _) = with_session();
    let before = only_key(store.medium(), 1);
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n, true);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"new", None, None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let medium = store.into_medium().reboot();
    let torn = medium
        .key_slots()
        .expect("ring")
        .into_iter()
        .filter(|(_, bytes)| decode_slot(bytes).is_none() && bytes.iter().any(|byte| *byte != 0))
        .count();
    assert_eq!(torn, 1, "the torn slot is on the medium before the boot");
    let (store, report) = boot(medium, 60);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap().0, b"v0");
    let now = only_key(store.medium(), 1);
    assert_eq!(now.generation, before.generation + 1);
    assert_eq!(now.key.expose(), &expand_next(&before.key));
    // And the torn slot is destroyed after the boot commit (S-03).
    assert!(store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .all(|(_, bytes)| decode_slot(bytes).is_some() || bytes.iter().all(|byte| *byte == 0)));
}

/// `m1-delete-order` (mutation M16). The first version passes when delete
/// never destroys the session's keys, because the global commit also ends in
/// a key destroy. Here: the global record without the session is durable
/// first, the session's key is destroyed after it, and with no boot in
/// between the key is in no valid slot and not in the dump.
#[test]
fn delete_destroys_the_session_key_after_the_global_commit() {
    let (mut store, mut rng) = with_session();
    store
        .commit_session::<SeqEntropy>(0, b"v1", Some(b"c1"), None)
        .unwrap();
    let session_key = only_key(store.medium(), 1);
    let mark = store.medium().op_log().len();
    store.delete_session(0, &mut rng).unwrap();
    assert!(valid_slots(store.medium(), 1).is_empty());
    assert!(!in_dump(store.medium(), session_key.key.expose()));
    let ops = &store.medium().op_log()[mark..];
    let global_record = ops
        .iter()
        .position(|op| matches!(op, MemOp::WriteRecord { record_id: 0, .. }))
        .expect("global record write");
    let destroys: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| matches!(op, MemOp::DestroyKeySlot { .. }))
        .map(|(position, _)| position)
        .collect();
    // One destroy for the superseded global key, one for the session's key.
    assert_eq!(destroys.len(), 2, "{ops:?}");
    assert!(destroys.iter().all(|position| *position > global_record));
    // Its records no longer open under anything on the medium.
    let keys = valid_slots(store.medium(), 0);
    for id in [1u16, 2] {
        for which in [RecordSlot::A, RecordSlot::B] {
            if let Some(bytes) = store.medium().read_record(id, which).expect("record") {
                assert!(keys
                    .iter()
                    .all(|key| open_record(&bytes, &key.key).is_none()));
            }
        }
    }
    // The next boot removes the record slots too (boot step 3).
    let (store, report) = boot(store.into_medium(), 70);
    assert_eq!(report.destroyed_unlisted, vec![1, 2]);
    assert_eq!(store.medium().record_ids().expect("record ids"), vec![0]);
}

/// `m1-global-commit-always-reseeds` (mutation M12). The first version checks
/// `commit_table` only. Every commit of the global record reseeds: the ones
/// made by boot, by create and by delete too.
#[test]
fn the_global_commits_of_boot_create_and_delete_reseed() {
    let (store, _) = with_session();

    let old = only_key(store.medium(), 0);
    let (mut rng, log) = recording(100);
    let (mut store, _) = Store::boot_keeping(store.into_medium(), &mut rng)
        .unwrap_or_else(|kept| panic!("boot: {:?}", kept.error));
    let ikm = log.borrow().last().expect("boot drew").clone();
    let now = only_key(store.medium(), 0);
    assert_eq!(now.key.expose(), &reseeded(&old.key, &ikm), "boot");
    assert_ne!(now.key.expose(), &expand_next(&old.key), "boot");

    let old = now;
    store
        .create_session(1, fp(2), SessionStatus::Pending, b"h", b"c", &mut rng)
        .unwrap();
    let ikm = log.borrow().last().expect("create drew").clone();
    let now = only_key(store.medium(), 0);
    assert_eq!(now.key.expose(), &reseeded(&old.key, &ikm), "create");
    assert_ne!(now.key.expose(), &expand_next(&old.key), "create");

    let old = now;
    store.delete_session(1, &mut rng).unwrap();
    let ikm = log.borrow().last().expect("delete drew").clone();
    let now = only_key(store.medium(), 0);
    assert_eq!(now.key.expose(), &reseeded(&old.key, &ikm), "delete");
    assert_ne!(now.key.expose(), &expand_next(&old.key), "delete");

    // With a source that fails its draw the global commit still happens, by
    // the ordinary step (§8 key ratchet).
    let old = now;
    let mut failing = CheckedEntropy::new(FailEntropy);
    let mut table = store.table().clone();
    table.settings = b"x".to_vec();
    store.commit_table(&table, &mut failing).unwrap();
    assert_eq!(
        only_key(store.medium(), 0).key.expose(),
        &expand_next(&old.key)
    );
}

/// `refusals_write_nothing` in `store.rs` performs a successful create in the
/// middle and then asserts that the mutation count grew. Here every refusal
/// is checked on its own: the mutation count, the dump and the table are what
/// they were, and the store is not poisoned.
#[test]
fn each_refusal_writes_nothing() {
    let (mut store, mut rng) = with_session();
    let mut failing = CheckedEntropy::new(FailEntropy);
    let mut huge = store.table().clone();
    huge.settings = vec![1; usize::from(u16::MAX) + 1];
    let mut unlisted = store.table().clone();
    unlisted.entries[0] = None;

    type Refusal = (
        &'static str,
        StoreError,
        Box<
            dyn Fn(
                &mut Store<MemMedium>,
                &mut CheckedEntropy<SeqEntropy>,
            ) -> Result<(), StoreError>,
        >,
    );
    let refusals: Vec<Refusal> = vec![
        (
            "create past the last index",
            StoreError::NoSuchSession,
            Box::new(|store, rng| {
                store.create_session(64, fp(9), SessionStatus::Paired, b"h", b"c", rng)
            }),
        ),
        (
            "create with status Lost",
            StoreError::Parse,
            Box::new(|store, rng| {
                store.create_session(5, fp(9), SessionStatus::Lost, b"h", b"c", rng)
            }),
        ),
        (
            "create at a taken index",
            StoreError::SessionExists,
            Box::new(|store, rng| {
                store.create_session(0, fp(9), SessionStatus::Paired, b"h", b"c", rng)
            }),
        ),
        (
            "create with a fingerprint already listed",
            StoreError::SessionExists,
            Box::new(|store, rng| {
                store.create_session(5, fp(1), SessionStatus::Paired, b"h", b"c", rng)
            }),
        ),
        (
            "delete of an empty row",
            StoreError::NoSuchSession,
            Box::new(|store, rng| store.delete_session(2, rng)),
        ),
        (
            "delete past the last index",
            StoreError::NoSuchSession,
            Box::new(|store, rng| store.delete_session(200, rng)),
        ),
        (
            "commit to an empty row",
            StoreError::NoSuchSession,
            Box::new(|store, _| store.commit_session::<SeqEntropy>(2, b"x", Some(b"y"), None)),
        ),
        (
            "commit past the last index",
            StoreError::NoSuchSession,
            Box::new(|store, _| store.commit_session::<SeqEntropy>(64, b"x", None, None)),
        ),
        (
            "load of an empty row",
            StoreError::NoSuchSession,
            Box::new(|store, _| store.load_session(2).map(|_| ())),
        ),
        (
            "table with settings that do not fit",
            StoreError::Parse,
            Box::new(move |store, rng| store.commit_table(&huge, rng)),
        ),
        (
            "table that drops a row",
            StoreError::Parse,
            Box::new(move |store, rng| store.commit_table(&unlisted, rng)),
        ),
    ];
    for (name, expected, refusal) in &refusals {
        let mutations = store.medium().mutations();
        let dump = store.medium().dump();
        let table = store.table().clone();
        assert_eq!(refusal(&mut store, &mut rng), Err(*expected), "{name}");
        assert_eq!(store.medium().mutations(), mutations, "{name}");
        assert_eq!(store.medium().dump(), dump, "{name}");
        assert_eq!(store.table(), &table, "{name}");
        assert_eq!(store.poisoned(), None, "{name}");
    }
    // A create whose first wrapping key cannot be drawn writes nothing either.
    let mutations = store.medium().mutations();
    assert_eq!(
        store.create_session(5, fp(9), SessionStatus::Paired, b"h", b"c", &mut failing),
        Err(StoreError::Entropy)
    );
    assert_eq!(store.medium().mutations(), mutations);
    assert_eq!(store.poisoned(), None);
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"v0".to_vec(), b"c0".to_vec())
    );
    assert_eq!(store.table(), &{
        let mut table = SessionTable::empty();
        table.entries[0] = Some((fp(1), SessionStatus::Paired));
        table
    });
}

/// `load_session` returns nothing unless the cold record it opens is the one
/// the hot record names: this record id and this generation (mutation M24).
/// A frame sealed under the right cold key with another header opens, and is
/// refused.
#[test]
fn load_refuses_a_cold_record_with_another_id_or_generation() {
    for forge_id in [false, true] {
        let (mut store, _) = with_session();
        store
            .commit_session::<SeqEntropy>(0, b"v1", Some(b"c1"), None)
            .unwrap();
        let key = only_key(store.medium(), 1);
        let (_, envelope) = opening_slot(store.medium(), 1, &key);
        let named = if envelope[1] == 0 {
            RecordSlot::A
        } else {
            RecordSlot::B
        };
        let generation = u64::from_be_bytes(envelope[2..10].try_into().unwrap());
        let mut cold_key = [0u8; 32];
        cold_key.copy_from_slice(&envelope[10..42]);
        let cold_key = SecretBytes::new(cold_key);
        let forged = if forge_id {
            seal_record(4, generation, &cold_key, b"forged").unwrap()
        } else {
            seal_record(2, generation + 1, &cold_key, b"forged").unwrap()
        };
        assert!(open_record(&forged, &cold_key).is_some());
        store.medium_mut().write_record(2, named, &forged).unwrap();
        assert_eq!(store.load_session(0), Err(StoreError::Lost), "{forge_id}");
        // Boot does not accept it either: the session is lost (mutation M17).
        let (store, report) = boot(store.into_medium(), 80);
        assert_eq!(report.lost_sessions, vec![0], "{forge_id}");
        assert_eq!(store.load_session(0), Err(StoreError::Lost));
    }
}

/// S-01 and S-02 are shown, not stored (R7-20): the table the store returns
/// shows the row as `Lost`, the global record on the medium keeps the row's
/// own status (also through a `commit_table` of the shown table), and the
/// next boot determines it again from the session's slots. The other session
/// is untouched. This replaces `a_lost_row_is_durable_in_the_global_record`,
/// which asserted the opposite (mutation M25 of the first review).
#[test]
fn a_lost_row_is_shown_and_not_written_to_the_global_record() {
    // Table encoding (crate README): version, then status and fingerprint per
    // row; Paired is 2 and Pending is 1. Read from the medium, not from RAM.
    fn stored_statuses(medium: &MemMedium) -> (u8, u8) {
        let global = only_key(medium, 0);
        let (_, plain) = opening_slot(medium, 0, &global);
        (plain[1], plain[1 + 33])
    }
    let (mut store, mut rng) = with_session();
    store
        .create_session(1, fp(2), SessionStatus::Pending, b"stay", b"c", &mut rng)
        .unwrap();
    let mut medium = store.into_medium();
    medium.destroy_record(1, RecordSlot::A).unwrap();
    medium.destroy_record(1, RecordSlot::B).unwrap();
    let (mut store, report) = boot(medium, 90);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.table().entries[0], Some((fp(1), SessionStatus::Lost)));
    assert_eq!(stored_statuses(store.medium()), (2, 1));

    // The caller cannot clear the shown status, and committing the shown
    // table writes the stored one.
    let mut cleared = store.table().clone();
    cleared.entries[0] = Some((fp(1), SessionStatus::Paired));
    assert_eq!(
        store.commit_table(&cleared, &mut rng),
        Err(StoreError::Parse)
    );
    let mut shown = store.table().clone();
    shown.settings = b"s".to_vec();
    store.commit_table(&shown, &mut rng).unwrap();
    assert_eq!(stored_statuses(store.medium()), (2, 1));
    assert_eq!(store.table().entries[0], Some((fp(1), SessionStatus::Lost)));

    let (store, report) = boot(store.into_medium(), 91);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.table().entries[0], Some((fp(1), SessionStatus::Lost)));
    assert_eq!(store.table().settings, b"s");
    assert_eq!(stored_statuses(store.medium()), (2, 1));
    assert_eq!(store.load_session(1).unwrap().0, b"stay");
}

/// A session index at the edge: the last row (63) round-trips, 64 sessions
/// fit, and each has its own key and records.
#[test]
fn all_sixty_four_sessions_fit_and_survive_a_boot() {
    let mut rng = entropy(3);
    let mut store = Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format");
    for s in 0..64u8 {
        store
            .create_session(s, fp(s + 1), SessionStatus::Paired, &[s], &[s, s], &mut rng)
            .unwrap_or_else(|error| panic!("create {s}: {error:?}"));
    }
    assert_eq!(
        store.create_session(64, fp(200), SessionStatus::Paired, b"h", b"c", &mut rng),
        Err(StoreError::NoSuchSession)
    );
    store
        .commit_session::<SeqEntropy>(63, b"last", Some(b"cold"), None)
        .unwrap();
    let (store, report) = boot(store.into_medium(), 95);
    assert!(report.lost_sessions.is_empty());
    assert!(report.destroyed_unlisted.is_empty());
    for s in 0..63u8 {
        assert_eq!(store.load_session(s).unwrap(), (vec![s], vec![s, s]));
    }
    assert_eq!(
        store.load_session(63).unwrap(),
        (b"last".to_vec(), b"cold".to_vec())
    );
    assert_eq!(
        store.medium().record_ids().expect("record ids").len(),
        1 + 2 * 64
    );
    assert_eq!(
        store.medium().record_ids().expect("record ids").last(),
        Some(&128)
    );
}

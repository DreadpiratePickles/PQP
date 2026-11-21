//! Tests for findings M1-F8 to M1-F14 of the M1 review
//! (`stages/03_verify/output/m1_store_review.md`). See `fix_m1.rs`.
#![forbid(unsafe_code)]

mod common;

use cairn_store::keyring::{decode_slot, DecodedSlot};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, RecordSlot, SessionStatus, SessionTable, Store, StoreError};

use common::{entropy, fp};

fn fresh() -> Store<MemMedium> {
    let mut rng = entropy(1);
    Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format")
}

fn boot<M: Medium>(medium: M, seed: u128) -> (Store<M>, cairn_store::BootReport) {
    let mut rng = entropy(seed);
    match Store::boot_keeping(medium, &mut rng) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

fn valid_slots<M: Medium>(medium: &M, record_id: u16) -> Vec<DecodedSlot> {
    medium
        .key_slots()
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .collect()
}

// ---------------------------------------------------------------- M1-F10

/// §8 Session deletion: a session's keys are destroyed when it leaves the
/// table. `commit_table` therefore cannot remove a row, add one, change whose
/// row it is, or move a row into or out of `Lost`: rows change only through
/// `create_session`, `delete_session` and boot. A refusal writes nothing.
#[test]
fn f10_commit_table_cannot_add_remove_or_reassign_a_row() {
    let mut rng = entropy(6);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Pending, b"hot", b"c", &mut rng)
        .unwrap();
    let before = store.medium().mutations();
    let dump = store.medium().dump();
    let current = store.table().clone();

    let removed = SessionTable::empty();
    let mut added = current.clone();
    added.entries[7] = Some((fp(7), SessionStatus::Paired));
    let mut reassigned = current.clone();
    reassigned.entries[0] = Some((fp(2), SessionStatus::Pending));
    let mut moved = SessionTable::empty();
    moved.entries[1] = current.entries[0];
    let mut lost = current.clone();
    lost.entries[0] = Some((fp(1), SessionStatus::Lost));
    for (name, table) in [
        ("removed", &removed),
        ("added", &added),
        ("reassigned", &reassigned),
        ("moved", &moved),
        ("lost", &lost),
    ] {
        assert_eq!(
            store.commit_table(table, &mut rng),
            Err(StoreError::Parse),
            "{name}"
        );
        assert_eq!(store.medium().mutations(), before, "{name}");
        assert_eq!(store.medium().dump(), dump, "{name}");
        assert_eq!(store.table(), &current, "{name}");
    }
    // The refusals did not poison the store, and the session is untouched.
    assert_eq!(store.load_session(0).unwrap().0, b"hot");
    assert_eq!(valid_slots(store.medium(), 1).len(), 1);
    assert!(store.medium().read_record(1, RecordSlot::A).is_some());
}

/// What `commit_table` is for still works: a status change that is not `Lost`
/// and the node settings, both durable across a boot.
#[test]
fn f10_commit_table_still_changes_status_and_settings() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Pending, b"hot", b"c", &mut rng)
        .unwrap();
    let mut table = store.table().clone();
    table.entries[0] = Some((fp(1), SessionStatus::Paired));
    table.settings = b"node".to_vec();
    assert_eq!(store.commit_table(&table, &mut rng), Ok(()));
    let mut halted = table.clone();
    halted.entries[0] = Some((fp(1), SessionStatus::Halted));
    assert_eq!(store.commit_table(&halted, &mut rng), Ok(()));
    let (store, report) = boot(store.into_medium(), 70);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.table(), &halted);
    assert_eq!(store.load_session(0).unwrap().0, b"hot");
}

/// A row that boot marked lost cannot be brought back by `commit_table`.
#[test]
fn f10_commit_table_cannot_revive_a_lost_row() {
    let mut rng = entropy(8);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"hot", b"c", &mut rng)
        .unwrap();
    let mut medium = store.into_medium();
    medium.destroy_record(1, RecordSlot::A).unwrap();
    let (mut store, report) = boot(medium, 80);
    assert_eq!(report.lost_sessions, vec![0]);
    let mut revived = store.table().clone();
    revived.entries[0] = Some((fp(1), SessionStatus::Paired));
    let before = store.medium().mutations();
    assert_eq!(
        store.commit_table(&revived, &mut rng),
        Err(StoreError::Parse)
    );
    assert_eq!(store.medium().mutations(), before);
    // Deleting it is the way out, and frees the index.
    assert_eq!(store.delete_session(0, &mut rng), Ok(()));
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Paired, b"again", b"c", &mut rng),
        Ok(())
    );
    assert_eq!(store.load_session(0).unwrap().0, b"again");
}

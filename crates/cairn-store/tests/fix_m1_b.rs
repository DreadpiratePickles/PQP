//! Tests for findings M1-F8 to M1-F14 of the M1 review
//! (`stages/03_verify/output/m1_store_review.md`). See `fix_m1.rs`.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::SecretBytes;
use cairn_store::keyring::{decode_slot, encode_slot, DecodedSlot};
use cairn_store::mem::MemMedium;
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SessionTable, SlotAddr, Store, StoreError,
    KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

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
        .expect("ring")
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
    assert!(store
        .medium()
        .read_record(1, RecordSlot::A)
        .expect("record")
        .is_some());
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

// ---------------------------------------------------------------- M1-F11

/// Which medium call fails with `Io`, once. The count is of calls of that
/// kind from the moment it is armed, 0 being the next one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    KeyWrite(u32),
    RecordWrite(u32),
    KeyDestroy(u32),
}

/// `MemMedium` with one injected `Io` error. Nothing is written by the call
/// that fails.
struct Flaky {
    inner: MemMedium,
    fault: Option<Fault>,
}

impl Flaky {
    fn hit(&mut self, kind: fn(u32) -> Fault) -> bool {
        let Some(fault) = self.fault else {
            return false;
        };
        let remaining = match fault {
            Fault::KeyWrite(n) | Fault::RecordWrite(n) | Fault::KeyDestroy(n) => n,
        };
        if core::mem::discriminant(&fault) != core::mem::discriminant(&kind(0)) {
            return false;
        }
        if remaining == 0 {
            self.fault = None;
            return true;
        }
        self.fault = Some(kind(remaining - 1));
        false
    }
}

impl Medium for Flaky {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.hit(Fault::KeyWrite) {
            return Err(MediumError::Io);
        }
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        if self.hit(Fault::KeyDestroy) {
            return Err(MediumError::Io);
        }
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        if self.hit(Fault::RecordWrite) {
            return Err(MediumError::Io);
        }
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

fn two_sessions() -> Store<Flaky> {
    let mut rng = entropy(7);
    let medium = Flaky {
        inner: MemMedium::new(8, 32),
        fault: None,
    };
    let mut store = match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => panic!("format: {:?}", kept.error),
    };
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"a", b"ca", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"b", b"cb", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"a1", None, None)
        .unwrap();
    store
}

/// S-04: "Send and accept nothing for that session; show error; retry at next
/// boot". A boot commit of one session that fails for a reason other than a
/// power loss stops that session only. It is reported, it is not marked lost,
/// the others load, and the next boot loads it.
#[test]
fn f11_a_failed_session_boot_commit_stops_only_that_session() {
    // The global boot commit is the first key write, record write and key
    // destroy. Session 0's are the second of each.
    for fault in [
        Fault::KeyWrite(1),
        Fault::RecordWrite(1),
        Fault::KeyDestroy(1),
    ] {
        let mut medium = two_sessions().into_medium();
        medium.fault = Some(fault);
        let (mut store, report) = boot(medium, 400);
        assert_eq!(report.unavailable_sessions, vec![0], "{fault:?}");
        assert!(report.lost_sessions.is_empty(), "{fault:?}");
        assert_eq!(
            store.table().entries[0],
            Some((fp(1), SessionStatus::Paired)),
            "{fault:?}"
        );
        assert_eq!(
            store.load_session(0),
            Err(StoreError::BootCommit),
            "{fault:?}"
        );
        let before = store.medium().inner.mutations();
        assert_eq!(
            store.commit_session::<SeqEntropy>(0, b"no", None, None),
            Err(StoreError::BootCommit),
            "{fault:?}"
        );
        assert_eq!(store.medium().inner.mutations(), before, "{fault:?}");
        // The other session is in service.
        assert_eq!(store.load_session(1).unwrap().0, b"b", "{fault:?}");
        store
            .commit_session::<SeqEntropy>(1, b"b1", None, None)
            .unwrap();

        // Retry at the next boot: the session is back with its last state,
        // one loadable generation, and no older key.
        let (store, report) = boot(store.into_medium(), 401);
        assert!(report.unavailable_sessions.is_empty(), "{fault:?}");
        assert!(report.lost_sessions.is_empty(), "{fault:?}");
        assert_eq!(
            store.load_session(0).unwrap(),
            (b"a1".to_vec(), b"ca".to_vec()),
            "{fault:?}"
        );
        assert_eq!(store.load_session(1).unwrap().0, b"b1", "{fault:?}");
        assert_eq!(valid_slots(store.medium(), 1).len(), 1, "{fault:?}");
    }
}

/// A valid-looking slot at generation `u64::MAX` leaves the record no next
/// generation: the boot commit can never be made. That session is lost
/// (R7-22 iii) and the node boots with the other session in service. Its
/// material follows R7-20: nothing of it is destroyed or written, at this
/// boot or the next. The first version of this test required the session's
/// keys to be purged.
#[test]
fn f11_an_exhausted_generation_loses_that_session_not_the_node() {
    let mut store = two_sessions();
    let planted = encode_slot(1, u64::MAX, &SecretBytes::new([0x77; 32]));
    store.medium_mut().write_key_slot(&planted, None).unwrap();
    let mut medium = store.into_medium();
    let keys = |medium: &Flaky| -> Vec<(u64, [u8; 32])> {
        let mut found: Vec<(u64, [u8; 32])> = valid_slots(medium, 1)
            .iter()
            .map(|slot| (slot.generation, *slot.key.expose()))
            .collect();
        found.sort_unstable();
        found
    };
    let records = |medium: &Flaky| -> Vec<Option<Vec<u8>>> {
        [1u16, 2]
            .iter()
            .flat_map(|id| {
                [RecordSlot::A, RecordSlot::B]
                    .map(|slot| medium.read_record(*id, slot).expect("record"))
            })
            .collect()
    };
    let keys_before = keys(&medium);
    assert_eq!(
        keys_before.len(),
        2,
        "the session's key and the planted one"
    );
    let records_before = records(&medium);
    for round in 0..2u128 {
        let (store, report) = boot(medium, 410 + round);
        assert_eq!(report.lost_sessions, vec![0]);
        assert!(report.unavailable_sessions.is_empty());
        assert_eq!(store.load_session(0), Err(StoreError::Lost));
        assert_eq!(store.load_session(1).unwrap().0, b"b");
        assert_eq!(keys(store.medium()), keys_before, "round {round}");
        assert_eq!(records(store.medium()), records_before, "round {round}");
        medium = store.into_medium();
    }
}

/// A failure of the global record's boot commit is still a failed boot (S-04).
#[test]
fn f11_a_failed_global_boot_commit_fails_the_boot() {
    for fault in [
        Fault::KeyWrite(0),
        Fault::RecordWrite(0),
        Fault::KeyDestroy(0),
    ] {
        let mut medium = two_sessions().into_medium();
        medium.fault = Some(fault);
        let mut rng = entropy(420);
        let kept = Store::boot_keeping(medium, &mut rng).expect_err("global commit failed");
        assert_eq!(kept.error, StoreError::BootCommit, "{fault:?}");
        let (store, report) = boot(kept.medium, 421);
        assert!(report.lost_sessions.is_empty(), "{fault:?}");
        assert_eq!(store.load_session(0).unwrap().0, b"a1", "{fault:?}");
    }
}

// ---------------------------------------------------------------- M1-F13

/// P-15, the clean case: the global commit of a create is refused before it
/// writes. The new session's key and all its record slots are destroyed at
/// once, the store is poisoned until reboot (R7-40), and the session does not
/// exist after a reboot either.
#[test]
fn f13_a_refused_create_leaves_nothing_and_poisons() {
    let mut rng = entropy(8);
    let mut store = Store::format_keeping(MemMedium::new(2, 1), &mut rng).unwrap();
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng),
        Err(StoreError::Medium(MediumError::NoErasedLocation))
    );
    assert_eq!(
        store.poisoned(),
        Some(StoreError::Medium(MediumError::NoErasedLocation))
    );
    assert!(store.table().entries[0].is_none());
    assert_eq!(store.medium().record_ids().expect("record ids"), vec![0]);
    assert!(valid_slots(store.medium(), 1).is_empty());
    let (store, report) = boot_mem(store.into_medium());
    assert!(store.table().entries[0].is_none());
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
}

fn boot_mem(medium: MemMedium) -> (Store<MemMedium>, cairn_store::BootReport) {
    // A two-slot ring cannot take a boot commit while a stale slot is in the
    // other sector; these tests only need the ring that create left.
    boot(medium.reboot(), 90)
}

/// P-15, the other case: the medium fails on the last step of the create's
/// global commit, after the record that lists the session is durable. The
/// caller is told the create failed and the store is poisoned: every later
/// mutating call returns the same error and writes nothing. The documented
/// rule is that the caller reboots and takes the table as the truth. There
/// the session is listed and loads, and deleting it leaves no key.
#[test]
fn f13_after_a_poisoning_create_the_caller_reboots_and_reconciles() {
    let mut rng = entropy(2);
    let mut store = two_sessions();
    store.medium_mut().fault = Some(Fault::KeyDestroy(0));
    let failed = store.create_session(5, fp(5), SessionStatus::Pending, b"h5", b"c5", &mut rng);
    assert_eq!(failed, Err(StoreError::Medium(MediumError::Io)));
    assert_eq!(store.poisoned(), Some(StoreError::Medium(MediumError::Io)));
    assert!(store.table().entries[5].is_none());

    let before = store.medium().inner.mutations();
    let table = store.table().clone();
    let io = Err(StoreError::Medium(MediumError::Io));
    assert_eq!(store.commit_session::<SeqEntropy>(0, b"x", None, None), io);
    assert_eq!(
        store.commit_session(1, b"x", Some(b"y"), Some(&mut rng)),
        io
    );
    assert_eq!(
        store.create_session(6, fp(6), SessionStatus::Pending, b"h", b"c", &mut rng),
        io
    );
    assert_eq!(store.delete_session(0, &mut rng), io);
    assert_eq!(store.commit_table(&table, &mut rng), io);
    assert_eq!(store.medium().inner.mutations(), before);

    let (mut store, report) = boot(store.into_medium(), 100);
    assert_eq!(store.poisoned(), None);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.table().entries[5],
        Some((fp(5), SessionStatus::Pending))
    );
    assert_eq!(
        store.load_session(5).unwrap(),
        (b"h5".to_vec(), b"c5".to_vec())
    );
    // Pairing failed (P-15), so the caller removes the session it finds.
    let key = *valid_slots(store.medium(), 11)[0].key.expose();
    store.delete_session(5, &mut rng).unwrap();
    assert!(store
        .medium()
        .inner
        .dump()
        .windows(32)
        .all(|window| window != key));
    let (store, _) = boot(store.into_medium(), 101);
    assert!(store.table().entries[5].is_none());
    assert_eq!(
        store.medium().inner.record_ids().expect("record ids"),
        vec![0, 1, 2, 3, 4]
    );
}

/// P-15 when the medium fails before the global record lists the session:
/// whatever was written of the new session is destroyed at once, records
/// included, even though the store is poisoned.
#[test]
fn f13_a_create_that_fails_before_it_is_listed_destroys_its_parts() {
    // Key writes of a create: the hot key, then the global key. Record
    // writes: cold, hot, global.
    for fault in [
        Fault::RecordWrite(0),
        Fault::RecordWrite(1),
        Fault::KeyWrite(1),
        Fault::RecordWrite(2),
    ] {
        let mut rng = entropy(3);
        let mut store = two_sessions();
        store.medium_mut().fault = Some(fault);
        assert_eq!(
            store.create_session(5, fp(5), SessionStatus::Pending, b"h5", b"c5", &mut rng),
            Err(StoreError::Medium(MediumError::Io)),
            "{fault:?}"
        );
        assert!(store.poisoned().is_some(), "{fault:?}");
        assert!(valid_slots(store.medium(), 11).is_empty(), "{fault:?}");
        assert_eq!(
            store.medium().inner.record_ids().expect("record ids"),
            vec![0, 1, 2, 3, 4],
            "{fault:?}"
        );
        let (store, report) = boot(store.into_medium(), 110);
        assert!(store.table().entries[5].is_none(), "{fault:?}");
        assert!(report.destroyed_unlisted.is_empty(), "{fault:?} {report:?}");
        assert_eq!(store.load_session(0).unwrap().0, b"a1", "{fault:?}");
    }
}

// ---------------------------------------------------------------- M1-F14

/// A commit lost power after its key slot: generation 1 has a key and no
/// record, generation 0 is the only loadable one. Returns the medium and the
/// addresses of the two hot slots (generation 0, generation 1).
fn loaded_below_highest(sectors: u16, slots: u16) -> (MemMedium, SlotAddr, SlotAddr) {
    let mut rng = entropy(10);
    let mut store = Store::format_keeping(MemMedium::new(sectors, slots), &mut rng).unwrap();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .is_err());
    let medium = store.into_medium().reboot();
    let at = |generation: u64| {
        medium
            .key_slots()
            .expect("ring")
            .iter()
            .find_map(|(addr, bytes)| {
                decode_slot(bytes)
                    .filter(|slot| slot.record_id == 1 && slot.generation == generation)
                    .map(|_| *addr)
            })
            .expect("slot")
    };
    let (loaded, highest) = (at(0), at(1));
    assert_ne!(loaded.sector, highest.sector);
    (medium, loaded, highest)
}

fn boot_slot_of_record_1(medium: MemMedium) -> (Store<MemMedium>, SlotAddr) {
    use cairn_store::mem::MemOp;
    let mark = medium.op_log().len();
    let (store, report) = boot(medium, 600);
    assert!(report.lost_sessions.is_empty());
    let addr = store.medium().op_log()[mark..]
        .iter()
        .find_map(|op| match op {
            MemOp::WriteKeySlot { addr, bytes, .. } => decode_slot(bytes)
                .filter(|slot| slot.record_id == 1)
                .map(|_| *addr),
            _ => None,
        })
        .expect("boot wrote a hot slot");
    (store, addr)
}

/// §8 commit step 1 and "never into the sector that holds the slot they
/// supersede". At a boot that loads G below H, slot G is the only loadable
/// generation, so with a third sector to go to the new slot H+1 shares an
/// erase sector with neither H nor G.
#[test]
fn f14_boot_slot_avoids_the_sector_of_the_loaded_generation_too() {
    let (medium, loaded, highest) = loaded_below_highest(8, 32);
    let (store, new) = boot_slot_of_record_1(medium);
    assert_ne!(new.sector, highest.sector);
    assert_ne!(new.sector, loaded.sector);
    assert_eq!(store.load_session(0).unwrap().0, b"h");
}

/// With only two sectors there is nowhere else: the rule of §8 (not the
/// sector of the superseded slot H) still holds and the boot still succeeds.
#[test]
fn f14_a_two_sector_ring_still_boots() {
    let (medium, loaded, highest) = loaded_below_highest(2, 8);
    let (store, new) = boot_slot_of_record_1(medium);
    assert_ne!(new.sector, highest.sector);
    assert_eq!(new.sector, loaded.sector);
    assert_eq!(store.load_session(0).unwrap().0, b"h");
}

// ---------------------------------------------------------------- M1-F9

/// Every program of a record slot in the log, torn or not, as
/// (record id, generation, bytes). A torn cold write still carries its header.
fn record_programs(medium: &MemMedium) -> Vec<(u16, u64, Vec<u8>)> {
    use cairn_store::mem::MemOp;
    medium
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteRecord {
                record_id, bytes, ..
            } if bytes.len() >= 11 => Some((
                *record_id,
                u64::from_be_bytes(bytes[3..11].try_into().expect("8 bytes")),
                bytes.clone(),
            )),
            _ => None,
        })
        .collect()
}

/// No (record id, generation) was programmed with two different contents.
/// A torn program is a prefix of the complete one it would have been, so a
/// torn and a complete write of one generation agree on their common prefix.
fn assert_no_generation_written_twice(medium: &MemMedium, label: &str) {
    let programs = record_programs(medium);
    for (position, (id, generation, bytes)) in programs.iter().enumerate() {
        for (other_id, other_generation, other) in &programs[position + 1..] {
            if (id, generation) != (other_id, other_generation) {
                continue;
            }
            let common = bytes.len().min(other.len());
            assert_eq!(
                bytes[..common],
                other[..common],
                "{label}: record {id} generation {generation} programmed twice"
            );
        }
    }
}

/// §8: a cold record's generation is "a counter that increases by 1 on every
/// write". A cold record written by a commit that then lost power was never
/// named by a hot record, but it was a write: the next cold write after the
/// boot takes the generation above it, not the same one again.
#[test]
fn f9_cold_generation_is_never_written_twice_across_power_losses() {
    for torn in [false, true] {
        // Fault offsets inside a commit that changes the cold record: 1 is
        // the cold record write, 2 the hot record write, 3 the key destroy.
        for offset in 1..4u64 {
            let mut rng = entropy(9);
            let mut store = fresh();
            store
                .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c0", &mut rng)
                .unwrap();
            let mut expected = (b"h".to_vec(), b"c0".to_vec());
            for round in 0..4u8 {
                let n = store.medium().mutations();
                store.medium_mut().fail_at(n + offset, torn);
                let hot = vec![b'h', round];
                let cold = vec![b'c', round];
                assert!(store
                    .commit_session::<SeqEntropy>(0, &hot, Some(&cold), None)
                    .is_err());
                let label = format!("torn {torn} offset {offset} round {round}");
                let (booted, report) = boot(store.into_medium().reboot(), 500);
                assert!(report.lost_sessions.is_empty(), "{label}");
                store = booted;
                let loaded = store.load_session(0).unwrap();
                // The hot record landed whole only when the fault came after it.
                if offset == 3 {
                    expected = (hot, cold);
                }
                assert_eq!(loaded, expected, "{label}");
                assert_no_generation_written_twice(store.medium(), &label);
                // A commit that completes, then one more cold change.
                let done = vec![b'd', round];
                store
                    .commit_session::<SeqEntropy>(0, b"ok", Some(&done), None)
                    .unwrap();
                expected = (b"ok".to_vec(), done);
                assert_eq!(store.load_session(0).unwrap(), expected, "{label}");
                assert_no_generation_written_twice(store.medium(), &label);
            }
            // The cold counter still counts single steps where nothing failed.
            let cold_generations: Vec<u64> = record_programs(store.medium())
                .iter()
                .filter(|(id, _, _)| *id == 2)
                .map(|(_, generation, _)| *generation)
                .collect();
            let mut sorted = cold_generations.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), cold_generations.len(), "torn {torn} {offset}");
            assert_eq!(cold_generations, sorted, "cold generations only increase");
        }
    }
}

/// The header of the unnamed cold slot is not authenticated. A value that
/// leaves no next generation makes a cold change a clean refusal: nothing is
/// written, the store is not poisoned, and a commit without a cold change
/// still works. No panic.
///
/// Since ruling U7-S4 of 2026-11-26 a counter that has no next value at boot
/// makes the session unavailable (`u7_fixes.rs`
/// `u7_s4_a_cold_counter_with_no_next_value_is_reported_at_every_boot`), so
/// the header here claims 2^64 - 2: boot loads the session, the first cold
/// change takes the last generation, and the refusal is the second one's.
#[test]
fn f9_an_exhausted_cold_counter_is_a_refusal_not_a_poisoned_store() {
    let mut rng = entropy(11);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c0", &mut rng)
        .unwrap();
    let mut medium = store.into_medium();
    let mut frame = vec![0x01u8];
    frame.extend_from_slice(&2u16.to_be_bytes());
    frame.extend_from_slice(&(u64::MAX - 1).to_be_bytes());
    frame.extend_from_slice(&[0u8; 20]);
    medium.write_record(2, RecordSlot::B, &frame).unwrap();
    let (mut store, report) = boot(medium, 510);
    assert!(report.lost_sessions.is_empty());
    assert!(report.unavailable_sessions.is_empty());
    store
        .commit_session::<SeqEntropy>(0, b"h0", Some(b"c0"), None)
        .unwrap();
    let before = store.medium().mutations();
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"h1", Some(b"c1"), None),
        Err(StoreError::Parse)
    );
    assert_eq!(store.medium().mutations(), before);
    assert_eq!(store.poisoned(), None);
    store
        .commit_session::<SeqEntropy>(0, b"h2", None, None)
        .unwrap();
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h2".to_vec(), b"c0".to_vec())
    );
}

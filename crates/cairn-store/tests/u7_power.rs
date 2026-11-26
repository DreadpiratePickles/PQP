//! U7-S8 (`stages/03_verify/output/u7_store_review.md`, ruling 6 of
//! 2026-11-26): the power-loss boundaries the fresh review found without a
//! test. The long script's second-fault run (verdict test 11) is in
//! `power_strong.rs`, next to the run it extends.
//!
//! - verdict test 9, `u7-p15-cleanup-power-loss-at-every-mutation`;
//! - verdict test 10, `u7-replacing-calls-double-fault`;
//! - verdict test 12, `u7-oversized-record-poisons-and-reboot-loads-last`.
#![forbid(unsafe_code)]

mod common;

use core::cell::Cell;

use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{
    Medium, MediumError, RecordSlot, SecretSettings, SessionStatus, SlotAddr, Store, StoreError,
    KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

const GLOBAL: u16 = 0;

fn hot_id(s: u8) -> u16 {
    u16::from(s) * 2 + 1
}

fn cold_id(s: u8) -> u16 {
    u16::from(s) * 2 + 2
}

/// The R10 audit of `power_strong.rs`, part 1, against the store's own table:
/// every key slot on the ring is valid and belongs to the global record or to
/// the hot record of a listed session, each of those has exactly one key, and
/// no other wrapping key the operation log shows was ever programmed is in
/// the dump. No record slot of an unlisted session is left.
fn audit_r10(medium: &MemMedium, listed: &[u8], label: &str) {
    let mut ids: Vec<u16> = vec![GLOBAL];
    ids.extend(listed.iter().map(|s| hot_id(*s)));
    let ring = medium.key_slots().expect("ring");
    let mut live: Vec<[u8; 32]> = Vec::new();
    for (_, bytes) in &ring {
        if bytes.iter().all(|byte| *byte == 0) {
            continue;
        }
        let slot = decode_slot(bytes).unwrap_or_else(|| panic!("{label}: an invalid slot"));
        assert!(
            ids.contains(&slot.record_id),
            "{label}: a key of unlisted record {}",
            slot.record_id
        );
        live.push(*slot.key.expose());
    }
    for id in &ids {
        let mut keys: Vec<[u8; 32]> = ring
            .iter()
            .filter_map(|(_, bytes)| decode_slot(bytes))
            .filter(|slot| slot.record_id == *id)
            .map(|slot| *slot.key.expose())
            .collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            1,
            "{label}: record {id} has {} keys",
            keys.len()
        );
    }
    let dump = medium.dump();
    for op in medium.op_log() {
        let MemOp::WriteKeySlot { bytes, .. } = op else {
            continue;
        };
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        if live.contains(slot.key.expose()) {
            continue;
        }
        assert!(
            dump.windows(32).all(|window| window != slot.key.expose()),
            "{label}: a retired key of record {} generation {} is in the dump",
            slot.record_id,
            slot.generation
        );
    }
    for id in medium.record_ids().expect("record ids") {
        let session = id.checked_sub(1).map(|n| n / 2);
        let kept = id == GLOBAL
            || session
                .and_then(|s| u8::try_from(s).ok())
                .is_some_and(|s| listed.contains(&s));
        assert!(kept, "{label}: record slots of unlisted record {id}");
    }
}

fn listed(store: &Store<impl Medium>) -> Vec<u8> {
    store
        .table()
        .entries
        .iter()
        .enumerate()
        .filter(|(_, row)| row.is_some())
        .map(|(index, _)| u8::try_from(index).unwrap())
        .collect()
}

// ------------------------------------------------------------------ test 9

/// The in-memory medium, with the first key write for the global record
/// failed with `Io` before it reaches the medium once `armed`. The mutation
/// count of the medium at that moment is kept.
struct GlobalKeyIo {
    inner: MemMedium,
    armed: bool,
    failed_at: Cell<Option<u64>>,
}

impl Medium for GlobalKeyIo {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.write_key_slot_avoiding(bytes, not_in_sector_of, None)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        let global = u16::from_be_bytes([bytes[0], bytes[1]]) == GLOBAL;
        if self.armed && global && self.failed_at.get().is_none() {
            self.failed_at.set(Some(self.inner.mutations()));
            return Err(MediumError::Io);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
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
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// The index the failing create uses; sessions 0 and 1 exist before it.
const NEW: u8 = 2;

/// Sessions 0 and 1 listed and committed once; the global key write of the
/// next create is armed to fail with `Io`.
fn before_failed_create() -> Store<GlobalKeyIo> {
    let medium = GlobalKeyIo {
        inner: MemMedium::new(8, 32),
        armed: false,
        failed_at: Cell::new(None),
    };
    let mut rng = entropy(1);
    let mut store = Store::format_keeping(medium, &mut rng).expect("format");
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"h1", b"c1", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h0-1", Some(b"c0-1"), None)
        .unwrap();
    store.medium_mut().armed = true;
    store
}

fn create_new(store: &mut Store<GlobalKeyIo>) -> Result<(), StoreError> {
    store.create_session(
        NEW,
        fp(3),
        SessionStatus::Paired,
        b"h2",
        b"c2",
        &mut entropy(50),
    )
}

/// Verdict test 9. A create whose global commit fails with `Io` runs the
/// P-15 cleanup (R7-39) before it returns. Power is lost, plain and torn, at
/// every mutation of that cleanup. After the reboot and boot the new
/// session's key slots and record slots are gone, it is not listed, the
/// earlier sessions load, and the R10 audit holds.
#[test]
fn u7_s8_a_power_loss_at_every_mutation_of_the_p15_cleanup() {
    let (fail_mutation, cleanup) = {
        let mut store = before_failed_create();
        assert_eq!(
            create_new(&mut store),
            Err(StoreError::Medium(MediumError::Io))
        );
        assert!(store.poisoned().is_some());
        let at = store.medium().failed_at.get().expect("the Io was hit");
        (at, store.medium().inner.mutations() - at)
    };
    assert!(cleanup >= 3, "the cleanup made {cleanup} mutations");
    for offset in 0..cleanup {
        for torn in [false, true] {
            let label = format!("cleanup mutation {offset} torn {torn}");
            let mut store = before_failed_create();
            store
                .medium_mut()
                .inner
                .fail_at(fail_mutation + offset, torn);
            assert_eq!(
                create_new(&mut store),
                Err(StoreError::Medium(MediumError::Io)),
                "{label}"
            );
            let medium = store.into_medium().inner.reboot();
            let (store, report) = match Store::boot_keeping(medium, &mut entropy(60)) {
                Ok(pair) => pair,
                Err(kept) => panic!("{label}: boot failed: {:?}", kept.error),
            };
            assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
            assert!(report.unavailable_sessions.is_empty(), "{label}");
            assert!(store.table().entries[usize::from(NEW)].is_none(), "{label}");
            let medium = store.medium();
            assert!(
                medium
                    .key_slots()
                    .expect("ring")
                    .iter()
                    .all(|(_, bytes)| bytes.iter().all(|b| *b == 0)
                        || !matches!(
                            u16::from_be_bytes([bytes[0], bytes[1]]),
                            id if id == hot_id(NEW) || id == cold_id(NEW)
                        )),
                "{label}: a key slot of the new session is left"
            );
            for id in [hot_id(NEW), cold_id(NEW)] {
                for slot in [RecordSlot::A, RecordSlot::B] {
                    assert!(
                        medium.read_record(id, slot).expect("record").is_none(),
                        "{label}: record {id} {slot:?} is left"
                    );
                }
            }
            assert_eq!(
                store.load_session(0).unwrap(),
                (b"h0-1".to_vec(), b"c0-1".to_vec())
            );
            assert_eq!(store.load_session(1).unwrap().0, b"h1");
            audit_r10(medium, &listed(&store), &label);
        }
    }
}

// ------------------------------------------------------------------ test 10

fn fresh() -> Store<MemMedium> {
    Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format")
}

fn rows(store: &Store<MemMedium>) -> Vec<(usize, [u8; 32], SessionStatus)> {
    store
        .table()
        .entries
        .iter()
        .enumerate()
        .filter_map(|(index, row)| row.map(|(fp, status)| (index, fp, status)))
        .collect()
}

/// One replacing call (or a secret-settings commit) with its fixture and the
/// two outcomes a power loss may leave.
struct Case {
    name: &'static str,
    setup: fn() -> Store<MemMedium>,
    call: fn(&mut Store<MemMedium>) -> Result<(), StoreError>,
    /// True when `store` holds the state before the call or the one after,
    /// and every listed session loads with its own bytes.
    old_or_new: fn(&Store<MemMedium>) -> bool,
}

fn with_identity() -> Store<MemMedium> {
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut entropy(2))
        .unwrap();
    store
        .commit_secret_settings(SecretSettings::new(vec![1; 64]), &mut entropy(3))
        .unwrap();
    store
}

fn one_paired() -> Store<MemMedium> {
    let mut store = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"old",
            b"c",
            &mut entropy(4),
        )
        .unwrap();
    store
}

fn replacement_on_r() -> Store<MemMedium> {
    let mut store = one_paired();
    store
        .create_pending_beside(1, fp(1), b"new", b"c", &mut entropy(5))
        .unwrap();
    store
}

fn old_on_i() -> Store<MemMedium> {
    let mut store = fresh();
    store
        .create_session(
            3,
            fp(2),
            SessionStatus::Paired,
            b"old",
            b"c",
            &mut entropy(6),
        )
        .unwrap();
    store
}

fn loads(store: &Store<MemMedium>, s: u8, hot: &[u8]) -> bool {
    store.load_session(s).is_ok_and(|(h, _)| h == hot)
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "commit_secret_settings",
            setup: with_identity,
            call: |store| {
                store.commit_secret_settings(SecretSettings::new(vec![2; 64]), &mut entropy(7))
            },
            old_or_new: |store| {
                let value = store.secret_settings().expose();
                value.len() == 64
                    && (value.iter().all(|b| *b == 1) || value.iter().all(|b| *b == 2))
                    && loads(store, 0, b"h")
            },
        },
        Case {
            name: "create_pending_beside",
            setup: one_paired,
            call: |store| store.create_pending_beside(1, fp(1), b"new", b"c", &mut entropy(8)),
            old_or_new: |store| {
                let old = vec![(0, fp(1), SessionStatus::Paired)];
                let new = vec![
                    (0, fp(1), SessionStatus::Paired),
                    (1, fp(1), SessionStatus::Pending),
                ];
                let rows = rows(store);
                loads(store, 0, b"old") && (rows == old || (rows == new && loads(store, 1, b"new")))
            },
        },
        Case {
            name: "supersede",
            setup: replacement_on_r,
            call: |store| store.supersede(1, 0, SessionStatus::Paired, &mut entropy(9)),
            old_or_new: |store| {
                let old = vec![
                    (0, fp(1), SessionStatus::Paired),
                    (1, fp(1), SessionStatus::Pending),
                ];
                let new = vec![(1, fp(1), SessionStatus::Paired)];
                let rows = rows(store);
                loads(store, 1, b"new") && (rows == new || (rows == old && loads(store, 0, b"old")))
            },
        },
        Case {
            name: "create_replacing",
            setup: old_on_i,
            call: |store| {
                store.create_replacing(
                    0,
                    3,
                    fp(2),
                    SessionStatus::Paired,
                    b"new",
                    b"c",
                    &mut entropy(10),
                )
            },
            old_or_new: |store| {
                let rows = rows(store);
                (rows == vec![(3, fp(2), SessionStatus::Paired)] && loads(store, 3, b"old"))
                    || (rows == vec![(0, fp(2), SessionStatus::Paired)] && loads(store, 0, b"new"))
            },
        },
    ]
}

/// The medium after `case`'s call lost power at its mutation `first`.
fn interrupted(case: &Case, first: u64, torn: bool) -> MemMedium {
    let mut store = (case.setup)();
    let at = store.medium().mutations() + first;
    store.medium_mut().fail_at(at, torn);
    assert!(
        (case.call)(&mut store).is_err(),
        "{}: no power loss",
        case.name
    );
    store.into_medium().reboot()
}

/// Verdict test 10. For each of `commit_secret_settings`,
/// `create_pending_beside`, `supersede` and `create_replacing`: power is lost
/// at every mutation of the call, plain and torn, and then once more at every
/// mutation of the boot that recovers from it, plain and torn. The next boot
/// succeeds, holds the state before the call or the one after it, every
/// listed session loads, and the R10 audit holds.
#[test]
fn u7_s8_a_second_power_loss_in_the_recovery_boot_of_each_replacing_call() {
    let mut runs = 0u32;
    for case in cases() {
        let calls = {
            let mut store = (case.setup)();
            let before = store.medium().mutations();
            (case.call)(&mut store).unwrap_or_else(|e| panic!("{}: {e:?}", case.name));
            store.medium().mutations() - before
        };
        assert!(calls >= 3, "{}: {calls} mutations", case.name);
        for first in 0..calls {
            for torn in [false, true] {
                let clean_boot = {
                    let medium = interrupted(&case, first, torn);
                    let start = medium.mutations();
                    let (store, _) = Store::boot_keeping(medium, &mut entropy(70))
                        .unwrap_or_else(|kept| panic!("{}: {:?}", case.name, kept.error));
                    assert!((case.old_or_new)(&store), "{} {first} {torn}", case.name);
                    store.medium().mutations() - start
                };
                for second in 0..clean_boot {
                    for second_torn in [false, true] {
                        let label = format!(
                            "{} fault {first} torn {torn}, boot fault +{second} torn {second_torn}",
                            case.name
                        );
                        let mut medium = interrupted(&case, first, torn);
                        let start = medium.mutations();
                        medium.fail_at(start + second, second_torn);
                        let medium = match Store::boot_keeping(medium, &mut entropy(70)) {
                            Ok(_) => panic!("{label}: the boot did not lose power"),
                            Err(kept) => {
                                assert_eq!(
                                    kept.error,
                                    StoreError::Medium(MediumError::PowerLoss),
                                    "{label}"
                                );
                                kept.medium.reboot()
                            }
                        };
                        let (store, report) = Store::boot_keeping(medium, &mut entropy(71))
                            .unwrap_or_else(|kept| panic!("{label}: {:?}", kept.error));
                        assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
                        assert!(report.unavailable_sessions.is_empty(), "{label}");
                        assert!((case.old_or_new)(&store), "{label}: {:?}", rows(&store));
                        audit_r10(store.medium(), &listed(&store), &label);
                        runs += 1;
                    }
                }
            }
        }
    }
    assert!(runs > 100, "only {runs} double-fault runs");
}

// ------------------------------------------------------------------ test 12

/// A medium whose record slots hold at most `limit` bytes. A larger write
/// erases the target slot (as a real write does first) and fails with `Io`.
struct SmallSlots {
    inner: MemMedium,
    limit: usize,
}

impl Medium for SmallSlots {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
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
        if bytes.len() > self.limit {
            if self.inner.read_record(record_id, slot)?.is_some() {
                self.inner.destroy_record(record_id, slot)?;
            }
            return Err(MediumError::Io);
        }
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// Verdict test 12. A hot commit whose record is larger than a record slot
/// poisons the store; the record slot that did not hold the loaded
/// generation was erased. After the reboot the previous generation loads, and
/// no key is left behind: the session has one key, and the key of the failed
/// generation is not in the dump.
#[test]
fn u7_s8_an_oversized_record_poisons_and_the_reboot_loads_the_last_generation() {
    let medium = SmallSlots {
        inner: MemMedium::new(8, 32),
        limit: 4096,
    };
    let mut rng = entropy(12);
    let mut store = Store::format_keeping(medium, &mut rng).expect("format");
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .unwrap();
    // Generation 1 is in record slot B; the failed commit erases slot A.
    let big = vec![0x5a; 5000];
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, &big, None, None),
        Err(StoreError::Medium(MediumError::Io))
    );
    assert_eq!(store.poisoned(), Some(StoreError::Medium(MediumError::Io)));
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"h2", None, None),
        Err(StoreError::Medium(MediumError::Io))
    );
    let failed_key = store
        .medium()
        .inner
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteKeySlot { bytes, .. } => decode_slot(bytes),
            _ => None,
        })
        .find(|slot| slot.record_id == hot_id(0) && slot.generation == 2)
        .map(|slot| *slot.key.expose())
        .expect("the failed commit programmed generation 2's key");
    let medium = store.into_medium().inner.reboot();
    assert!(medium
        .read_record(hot_id(0), RecordSlot::A)
        .unwrap()
        .is_none());
    let (store, report) = Store::boot_keeping(medium, &mut entropy(13)).expect("boot");
    assert!(report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty());
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h1".to_vec(), b"c0".to_vec())
    );
    let generations: Vec<u64> = store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == hot_id(0))
        .map(|slot| slot.generation)
        .collect();
    assert_eq!(generations, vec![3]);
    assert!(store
        .medium()
        .dump()
        .windows(32)
        .all(|window| window != failed_key));
    audit_r10(store.medium(), &listed(&store), "oversized");
}

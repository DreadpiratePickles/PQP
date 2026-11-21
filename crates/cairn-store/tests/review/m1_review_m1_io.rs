//! Reviewer experiments, part 2: a medium that returns Io (not power loss) on chosen calls.
#![forbid(unsafe_code)]

mod common;

use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError, KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

/// Wraps MemMedium. The `fail_destroy`-th key destroy from now (0-based) returns Io
/// once, leaving the bytes as they were; everything else passes through.
struct IoMedium {
    inner: MemMedium,
    destroys_until_io: Option<u32>,
    record_writes_until_io: Option<u32>,
}

impl Medium for IoMedium {
    fn key_slots(&self) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        if let Some(n) = self.destroys_until_io {
            if n == 0 {
                self.destroys_until_io = None;
                return Err(MediumError::Io);
            }
            self.destroys_until_io = Some(n - 1);
        }
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Vec<u16> {
        self.inner.record_ids()
    }
    fn read_record(&self, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>> {
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        if let Some(n) = self.record_writes_until_io {
            if n == 0 {
                self.record_writes_until_io = None;
                return Err(MediumError::Io);
            }
            self.record_writes_until_io = Some(n - 1);
        }
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

fn fresh() -> Store<IoMedium> {
    let mut rng = entropy(1);
    let medium = IoMedium {
        inner: MemMedium::new(8, 32),
        destroys_until_io: None,
        record_writes_until_io: None,
    };
    match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => panic!("format: {:?}", kept.error),
    }
}

/// E9: create_session returns an error (Io on the last step of the global
/// commit), yet the session is durable and listed after the next boot.
#[test]
fn e9_create_reports_failure_but_session_exists_after_reboot() {
    let mut rng = entropy(2);
    let mut store = fresh();
    store.medium_mut().destroys_until_io = Some(0);
    let result = store.create_session(0, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng);
    println!("E9 create_session -> {result:?}");
    assert_eq!(result, Err(StoreError::Medium(MediumError::Io)));
    println!("E9 table row in RAM after the failed create: {:?}", store.table().entries[0].map(|e| e.1));
    assert!(store.table().entries[0].is_none());
    // The store is poisoned.
    assert_eq!(
        store.create_session(1, fp(2), SessionStatus::Pending, b"h", b"c", &mut rng),
        Err(StoreError::Medium(MediumError::Io))
    );
    let mut brng = entropy(100);
    let (store, report) = match Store::boot_keeping(store.into_medium(), &mut brng) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot: {:?}", kept.error),
    };
    println!(
        "E9 after reboot: row 0 = {:?}, load = {:?}, report {report:?}",
        store.table().entries[0].map(|e| e.1),
        store.load_session(0)
    );
    assert_eq!(store.table().entries[0].map(|e| e.1), Some(SessionStatus::Pending));
    assert!(store.load_session(0).is_ok());
}

/// E10: after an Io failure the store refuses further commits (poison holds for Io),
/// and load_session still returns the last state whose commit returned Ok.
#[test]
fn e10_io_failure_poisons_and_load_returns_previous_state() {
    let mut rng = entropy(3);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v0", b"c0", &mut rng)
        .unwrap();
    // Io on the hot record write of the next commit (the cold record write passes first).
    store.medium_mut().record_writes_until_io = Some(1);
    let result = store.commit_session::<SeqEntropy>(0, b"v1", Some(b"c1"), None);
    println!("E10 commit -> {result:?}");
    assert_eq!(result, Err(StoreError::Medium(MediumError::Io)));
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"v1-retry", None, None),
        Err(StoreError::Medium(MediumError::Io))
    );
    assert_eq!(store.load_session(0).unwrap(), (b"v0".to_vec(), b"c0".to_vec()));
    let mut brng = entropy(100);
    let (store, report) = match Store::boot_keeping(store.into_medium(), &mut brng) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot: {:?}", kept.error),
    };
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap(), (b"v0".to_vec(), b"c0".to_vec()));
    // No (record, generation) was sealed twice with different bytes, torn or not.
    let mut seen = std::collections::BTreeMap::new();
    for op in store.medium().inner.op_log() {
        if let MemOp::WriteRecord { record_id, bytes, .. } = op {
            if bytes.len() >= 11 {
                let generation = u64::from_be_bytes(bytes[3..11].try_into().unwrap());
                if let Some(previous) = seen.insert((*record_id, generation), bytes.clone()) {
                    assert_eq!(&previous, bytes, "record {record_id} gen {generation} sealed twice");
                }
            }
        }
    }
    let gens: Vec<(u16, u64)> = store
        .medium()
        .key_slots()
        .iter()
        .filter_map(|(_, b)| decode_slot(b))
        .map(|s| (s.record_id, s.generation))
        .collect();
    println!("E10 valid slots after boot: {gens:?}");
}

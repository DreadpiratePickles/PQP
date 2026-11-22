//! Ruling R7-40 (`stages/00_design/output/decisions.md`, 2026-11-22): after
//! any failed `create_session` that has made a call on the medium, the store
//! is poisoned until reboot, whatever step failed and whether or not the
//! R7-39 cleanup succeeded. A refusal decided from the arguments and the
//! in-RAM table alone, before any call on the medium, poisons nothing.
//!
//! Each test fails one call of one create, in turn, over every call the
//! create makes: an `Io` error on every call, a `NoErasedLocation` refusal on
//! every key write, and a power loss (clean and torn) on every mutation.
#![forbid(unsafe_code)]

mod common;

use core::cell::RefCell;

use cairn_primitives::CheckedEntropy;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError, KEY_SLOT_LEN,
};

use common::{entropy, fp, FailEntropy, SeqEntropy};

/// The global record's id.
const GLOBAL_ID: u16 = 0;
/// The index the failing create uses; sessions 0 and 1 exist before it.
const NEW: u8 = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Call {
    KeySlots,
    WriteKey,
    DestroyKey,
    RecordIds,
    ReadRecord,
    WriteRecord(u16),
    DestroyRecord,
}

/// The in-memory medium with every call counted, in order, and one call
/// failed with a chosen error before it reaches the medium.
struct Faulty {
    inner: MemMedium,
    calls: RefCell<Vec<Call>>,
    fail: Option<(usize, MediumError)>,
}

impl Faulty {
    fn hit(&self, call: Call) -> Result<(), MediumError> {
        let mut calls = self.calls.borrow_mut();
        let at = calls.len();
        calls.push(call);
        match self.fail {
            Some((n, error)) if n == at => Err(error),
            _ => Ok(()),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.borrow().len()
    }
}

impl Medium for Faulty {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.hit(Call::KeySlots)?;
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.hit(Call::WriteKey)?;
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.hit(Call::WriteKey)?;
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.hit(Call::DestroyKey)?;
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.hit(Call::RecordIds)?;
        self.inner.record_ids()
    }
    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.hit(Call::ReadRecord)?;
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.hit(Call::WriteRecord(record_id))?;
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.hit(Call::DestroyRecord)?;
        self.inner.destroy_record(record_id, slot)
    }
}

/// A formatted store holding sessions 0 and 1, nothing armed.
fn two_sessions() -> Store<Faulty> {
    let mut rng = entropy(1);
    let medium = Faulty {
        inner: MemMedium::new(8, 32),
        calls: RefCell::new(Vec::new()),
        fail: None,
    };
    let mut store = Store::format_keeping(medium, &mut rng).expect("format");
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .expect("create 0");
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"h1", b"c1", &mut rng)
        .expect("create 1");
    store
}

fn create_new<M: Medium>(store: &mut Store<M>) -> Result<(), StoreError> {
    let mut rng = entropy(50);
    store.create_session(NEW, fp(3), SessionStatus::Paired, b"h2", b"c2", &mut rng)
}

/// The calls a create makes when nothing fails, and the offsets (in calls and
/// in mutations) of its global record write. From that write on, the global
/// record may list the new session (M1-F13).
struct CleanRun {
    calls: Vec<Call>,
    global_write_call: usize,
    mutations: u64,
    global_write_mutation: u64,
}

fn clean_run() -> CleanRun {
    let mut store = two_sessions();
    let calls_before = store.medium().call_count();
    let mutations_before = store.medium().inner.mutations();
    let ops_before = store.medium().inner.op_log().len();
    create_new(&mut store).expect("clean create");
    let calls = store.medium().calls.borrow()[calls_before..].to_vec();
    let mutations = store.medium().inner.mutations() - mutations_before;
    let ops = &store.medium().inner.op_log()[ops_before..];
    assert_eq!(ops.len() as u64, mutations, "one op per mutation");
    let global_write_call = calls
        .iter()
        .position(|call| *call == Call::WriteRecord(GLOBAL_ID))
        .expect("the create writes the global record");
    let global_write_mutation = ops
        .iter()
        .position(|op| {
            matches!(
                op,
                MemOp::WriteRecord {
                    record_id: GLOBAL_ID,
                    ..
                }
            )
        })
        .expect("the create writes the global record") as u64;
    CleanRun {
        calls,
        global_write_call,
        mutations,
        global_write_mutation,
    }
}

/// The store is poisoned with `error`, and every later call that writes or
/// creates returns that error and writes nothing, with the fault disarmed so
/// that only the store can be refusing.
fn assert_refuses_every_write(store: &mut Store<Faulty>, error: StoreError, label: &str) {
    assert_eq!(store.poisoned(), Some(error), "{label}: not poisoned");
    store.medium_mut().fail = None;
    let mutations = store.medium().inner.mutations();
    let ops = store.medium().inner.op_log().len();
    let dump = store.medium().inner.dump();
    let mut rng = entropy(60);
    assert_eq!(create_new(store), Err(error), "{label}: a retried create");
    assert_eq!(
        store.create_session(3, fp(4), SessionStatus::Paired, b"h3", b"c3", &mut rng),
        Err(error),
        "{label}: another create"
    );
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"x0", Some(b"y0"), None),
        Err(error),
        "{label}: a session commit"
    );
    assert_eq!(
        store.commit_session(1, b"x1", None, Some(&mut rng)),
        Err(error),
        "{label}: a reseeding session commit"
    );
    let mut table = store.table().clone();
    table.settings = b"s".to_vec();
    assert_eq!(
        store.commit_table(&table, &mut rng),
        Err(error),
        "{label}: a table commit"
    );
    assert_eq!(
        store.delete_session(0, &mut rng),
        Err(error),
        "{label}: a delete"
    );
    assert_eq!(store.poisoned(), Some(error), "{label}");
    assert_eq!(store.medium().inner.mutations(), mutations, "{label}");
    assert_eq!(store.medium().inner.op_log().len(), ops, "{label}");
    assert!(
        store.medium().inner.dump() == dump,
        "{label}: medium changed"
    );
}

/// After a reboot the earlier sessions load as they were, and the new session
/// is absent. Only once the create's global record write had begun may the
/// global record list it (M1-F13); it then loads whole.
fn assert_after_reboot(medium: MemMedium, may_be_listed: bool, label: &str) {
    let mut rng = entropy(70);
    let (store, report) = match Store::boot_keeping(medium.reboot(), &mut rng) {
        Ok(pair) => pair,
        Err(kept) => panic!("{label}: boot failed: {:?}", kept.error),
    };
    assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
    assert_eq!(
        store.poisoned(),
        None,
        "{label}: a reboot clears the poison"
    );
    assert_eq!(
        store.load_session(0).expect("session 0"),
        (b"h0".to_vec(), b"c0".to_vec()),
        "{label}"
    );
    assert_eq!(
        store.load_session(1).expect("session 1"),
        (b"h1".to_vec(), b"c1".to_vec()),
        "{label}"
    );
    match store.table().entries[usize::from(NEW)] {
        None => {
            assert_eq!(
                store.load_session(NEW),
                Err(StoreError::NoSuchSession),
                "{label}"
            );
        }
        Some(_) => {
            assert!(may_be_listed, "{label}: the new session survived");
            assert_eq!(
                store.load_session(NEW).expect("new session"),
                (b"h2".to_vec(), b"c2".to_vec()),
                "{label}"
            );
        }
    }
}

/// An `Io` error on each call of the create in turn, and a `NoErasedLocation`
/// refusal on each of its key writes (the session's first key and the global
/// record's next key).
#[test]
fn every_failed_call_of_a_create_poisons_the_store() {
    let clean = clean_run();
    let mut refusals = 0;
    for (at, call) in clean.calls.iter().enumerate() {
        let mut faults = vec![MediumError::Io];
        if *call == Call::WriteKey {
            faults.push(MediumError::NoErasedLocation);
            refusals += 1;
        }
        for fault in faults {
            let label = format!("{fault:?} on call {at} ({call:?})");
            let mut store = two_sessions();
            let base = store.medium().call_count();
            store.medium_mut().fail = Some((base + at, fault));
            let error = create_new(&mut store).expect_err(&label);
            assert_refuses_every_write(&mut store, error, &label);
            let may_be_listed = at > clean.global_write_call;
            assert_after_reboot(store.into_medium().inner, may_be_listed, &label);
        }
    }
    assert!(refusals >= 2, "both key writes refused: {refusals}");
}

/// A power loss on each mutation of the create in turn, clean and torn.
#[test]
fn a_power_loss_anywhere_in_a_create_poisons_the_store() {
    let clean = clean_run();
    for nth in 0..clean.mutations {
        for torn in [false, true] {
            let label = format!("power loss on mutation {nth}, torn {torn}");
            let mut store = two_sessions();
            let base = store.medium().inner.mutations();
            store.medium_mut().inner.fail_at(base + nth, torn);
            let error = create_new(&mut store).expect_err(&label);
            assert_refuses_every_write(&mut store, error, &label);
            let may_be_listed = nth >= clean.global_write_mutation;
            assert_after_reboot(store.into_medium().inner, may_be_listed, &label);
        }
    }
}

/// The global commit of a create refused for want of room on a ring that has
/// none: the R7-39 cleanup succeeds and the store is still poisoned.
#[test]
fn a_create_refused_for_room_poisons_the_store() {
    let mut rng = entropy(8);
    let mut store = Store::format_keeping(MemMedium::new(2, 1), &mut rng).expect("format");
    let error = store
        .create_session(0, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng)
        .expect_err("no room for the global key");
    assert_eq!(error, StoreError::Medium(MediumError::NoErasedLocation));
    assert_eq!(store.poisoned(), Some(error));
    assert!(store.table().entries.iter().all(Option::is_none));
    let mutations = store.medium().mutations();
    let mut table = store.table().clone();
    table.settings = b"s".to_vec();
    assert_eq!(store.commit_table(&table, &mut rng), Err(error));
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng),
        Err(error)
    );
    assert_eq!(store.medium().mutations(), mutations);
}

/// Refusals decided from the arguments and the in-RAM table, and an entropy
/// refusal, make no call on the medium and poison nothing: a later create
/// succeeds.
#[test]
fn a_refusal_before_any_medium_call_does_not_poison() {
    let mut store = two_sessions();
    let calls = store.medium().call_count();
    let mut rng = entropy(80);
    let paired = SessionStatus::Paired;
    let cases = [
        (64, fp(3), paired, StoreError::NoSuchSession),
        (0, fp(3), paired, StoreError::SessionExists),
        (NEW, fp(1), paired, StoreError::SessionExists),
        (NEW, fp(3), SessionStatus::Lost, StoreError::Parse),
    ];
    for (s, fingerprint, status, expected) in cases {
        assert_eq!(
            store.create_session(s, fingerprint, status, b"h2", b"c2", &mut rng),
            Err(expected),
            "{s} {status:?}"
        );
        assert_eq!(store.poisoned(), None, "{s} {status:?}");
    }
    let mut failing = CheckedEntropy::new(FailEntropy);
    assert_eq!(
        store.create_session(NEW, fp(3), paired, b"h2", b"c2", &mut failing),
        Err(StoreError::Entropy)
    );
    assert_eq!(store.poisoned(), None);
    assert_eq!(store.medium().call_count(), calls, "no medium call");
    create_new(&mut store).expect("a later create succeeds");
    assert_eq!(
        store.load_session(NEW).expect("new session"),
        (b"h2".to_vec(), b"c2".to_vec())
    );
}

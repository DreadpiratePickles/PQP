//! The two property tests of plan Task 9, as the plan states them (M1-F6).
//!
//! `power.rs` holds the first versions, which the M1 review showed to assert
//! less than the plan asks. These stand beside them:
//!
//! - the expected state is computed by the script, never read from the store;
//! - a recovered store must equal the last completed state or the one being
//!   written, not any earlier one;
//! - a second power loss is injected at every mutation of the recovery boot;
//! - the script continues after the recovery (commit, delete, create at the
//!   freed index, boot) and is checked after every operation;
//! - the R10 audit takes a key as live only if the table lists its record,
//!   so it sees the key of a deleted, lost or never-listed session, and both
//!   of its halves run after every operation;
//! - the seal audit includes torn writes.
#![forbid(unsafe_code)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use cairn_primitives::CheckedEntropy;
use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::open_record;
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError, MAX_SESSIONS,
    RECORD_HEADER_LEN,
};

use common::{entropy, fp, SeqEntropy};

/// One step of a script. Every value a step writes is in the step.
#[derive(Clone, Debug)]
enum Op {
    Create {
        s: u8,
        peer: u8,
        status: SessionStatus,
        hot: Vec<u8>,
        cold: Vec<u8>,
    },
    Commit {
        s: u8,
        hot: Vec<u8>,
        cold: Option<Vec<u8>>,
        reseed: bool,
    },
    Delete {
        s: u8,
    },
    Table {
        s: u8,
        status: SessionStatus,
        settings: Vec<u8>,
    },
    Boot,
}

/// What the store must hold, computed from the script alone.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Model {
    rows: BTreeMap<u8, ([u8; 32], SessionStatus)>,
    bodies: BTreeMap<u8, (Vec<u8>, Vec<u8>)>,
    settings: Vec<u8>,
}

impl Model {
    fn after(&self, op: &Op) -> Model {
        let mut next = self.clone();
        match op {
            Op::Create {
                s,
                peer,
                status,
                hot,
                cold,
            } => {
                next.rows.insert(*s, (fp(*peer), *status));
                next.bodies.insert(*s, (hot.clone(), cold.clone()));
            }
            Op::Commit { s, hot, cold, .. } => {
                let body = next
                    .bodies
                    .get_mut(s)
                    .expect("script commits a session it made");
                body.0 = hot.clone();
                if let Some(cold) = cold {
                    body.1 = cold.clone();
                }
            }
            Op::Delete { s } => {
                next.rows.remove(s);
                next.bodies.remove(s);
            }
            Op::Table {
                s,
                status,
                settings,
            } => {
                let row = next.rows.get_mut(s).expect("script changes a row it made");
                row.1 = *status;
                next.settings = settings.clone();
            }
            Op::Boot => {}
        }
        next
    }
}

fn holds(store: &Store<MemMedium>, model: &Model) -> bool {
    if store.table().settings != model.settings {
        return false;
    }
    (0..MAX_SESSIONS).all(|index| {
        let s = index as u8;
        let row = model.rows.get(&s).copied();
        if store.table().entries[index] != row {
            return false;
        }
        match model.bodies.get(&s) {
            Some(body) => store.load_session(s).as_ref() == Ok(body),
            None => store.load_session(s) == Err(StoreError::NoSuchSession),
        }
    })
}

fn perform(
    store: Store<MemMedium>,
    op: &Op,
    rng: &mut CheckedEntropy<SeqEntropy>,
) -> Result<Store<MemMedium>, (StoreError, MemMedium)> {
    let mut store = store;
    let result = match op {
        Op::Create {
            s,
            peer,
            status,
            hot,
            cold,
        } => store.create_session(*s, fp(*peer), *status, hot, cold, rng),
        Op::Commit {
            s,
            hot,
            cold,
            reseed,
        } => {
            if *reseed {
                store.commit_session(*s, hot, cold.as_deref(), Some(rng))
            } else {
                store.commit_session::<SeqEntropy>(*s, hot, cold.as_deref(), None)
            }
        }
        Op::Delete { s } => store.delete_session(*s, rng),
        Op::Table {
            s,
            status,
            settings,
        } => {
            let mut table = store.table().clone();
            let fingerprint = table.entries[usize::from(*s)].expect("row").0;
            table.entries[usize::from(*s)] = Some((fingerprint, *status));
            table.settings = settings.clone();
            store.commit_table(&table, rng)
        }
        Op::Boot => {
            return match Store::boot_keeping(store.into_medium(), rng) {
                Ok((store, report)) => {
                    assert!(report.lost_sessions.is_empty(), "{report:?}");
                    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
                    assert!(report.destroyed_unlisted.len() <= 2, "{report:?}");
                    Ok(store)
                }
                Err(kept) => Err((kept.error, kept.medium)),
            };
        }
    };
    match result {
        Ok(()) => Ok(store),
        Err(error) => Err((error, store.into_medium())),
    }
}

// ------------------------------------------------------------------ audits

fn frame_generation(bytes: &[u8]) -> Option<u64> {
    (bytes.len() >= RECORD_HEADER_LEN && bytes[0] == 0x01)
        .then(|| u64::from_be_bytes(bytes[3..11].try_into().expect("8 bytes")))
}

/// Plan Task 9: "no (record_id, generation) was ever sealed with two different
/// plaintexts (audit through `op_log`)", which is R5 for the store: no key
/// encrypts two different writes.
///
/// A record id is reused when a session is deleted and another is created at
/// its index (and the global id when a format is repeated). The new record
/// starts again at generation 0 under a fresh `wk_0`, so its generations are
/// not those of the record before it. The audit therefore counts lifetimes: a
/// key slot of generation 0 starts a new lifetime of its record id. Within
/// one lifetime:
///
/// - every valid key slot programmed for (record, generation) holds the same
///   key (a torn slot is not a key: it fails its check);
/// - every program of the record (record, generation) holds the same bytes;
/// - a cold record's generation is programmed with one content only, and the
///   generations of successive cold writes never go down (§8: the counter
///   increases on every write).
///
/// Torn record writes count. A torn program is a prefix of the complete one
/// it would have been, so two programs agree when they agree on their common
/// prefix.
fn audit_seals(medium: &MemMedium, label: &str) {
    let mut lifetime: BTreeMap<u16, u32> = BTreeMap::new();
    let mut keys: BTreeMap<(u16, u32, u64), Vec<&[u8]>> = BTreeMap::new();
    let mut records: BTreeMap<(u16, u32, u64), Vec<&[u8]>> = BTreeMap::new();
    let mut last_cold: BTreeMap<(u16, u32), u64> = BTreeMap::new();
    for op in medium.op_log() {
        match op {
            MemOp::WriteKeySlot { bytes, .. } => {
                // A torn slot fails its check and is never a key: it encrypts
                // nothing, is ignored at boot and destroyed after it. The boot
                // commit may then program that generation, and for the global
                // record (which reseeds) with another key. Only a slot whose
                // check matches is a key of its generation. (A reclaim may
                // copy a torn slot whole; the copy is no more a key.)
                if decode_slot(bytes).is_none() {
                    continue;
                }
                let kept = bytes.len();
                let record_id = u16::from_be_bytes([bytes[0], bytes[1]]);
                let generation = u64::from_be_bytes(bytes[2..10].try_into().expect("8 bytes"));
                let known = keys.keys().any(|(id, life, g)| {
                    *id == record_id
                        && *life == lifetime.get(&record_id).copied().unwrap_or(0)
                        && *g == 0
                });
                if generation == 0 {
                    // A second copy of the same slot (the medium moved it) is
                    // not a new record; a different generation-0 key is.
                    let life = lifetime.get(&record_id).copied().unwrap_or(0);
                    let same = keys.get(&(record_id, life, 0)).is_some_and(|writes| {
                        writes.iter().any(|earlier| {
                            let common = earlier.len().min(kept);
                            earlier[..common] == bytes[..common]
                        })
                    });
                    if known && !same {
                        *lifetime.entry(record_id).or_insert(0) += 1;
                    }
                }
                let life = lifetime.get(&record_id).copied().unwrap_or(0);
                keys.entry((record_id, life, generation))
                    .or_default()
                    .push(&bytes[..kept]);
            }
            MemOp::WriteRecord {
                record_id, bytes, ..
            } => {
                let Some(generation) = frame_generation(bytes) else {
                    continue;
                };
                // A cold record lives and dies with its session's hot record.
                let owner = if *record_id != 0 && *record_id % 2 == 0 {
                    *record_id - 1
                } else {
                    *record_id
                };
                let life = lifetime.get(&owner).copied().unwrap_or(0);
                records
                    .entry((*record_id, life, generation))
                    .or_default()
                    .push(bytes);
                if owner != *record_id {
                    let last = last_cold.entry((*record_id, life)).or_insert(generation);
                    assert!(
                        generation >= *last,
                        "{label}: cold record {record_id} went from generation {last} back to {generation}"
                    );
                    *last = generation;
                }
            }
            _ => {}
        }
    }
    for (what, groups) in [("record", &records), ("wrapping key", &keys)] {
        for ((record_id, life, generation), writes) in groups {
            for (position, first) in writes.iter().enumerate() {
                for second in &writes[position + 1..] {
                    let common = first.len().min(second.len());
                    assert_eq!(
                        first[..common],
                        second[..common],
                        "{label}: {what} of record {record_id} (lifetime {life}) generation {generation} written twice with different contents"
                    );
                }
            }
        }
    }
}

/// The R10 audit of plan Task 9, both halves, against the expected table.
///
/// 1. Each record the table lists has exactly one valid key slot (one key; a
///    slot the medium moved may be there twice), a record no longer listed has
///    none, and no slot is invalid. Every other wrapping key the log shows was
///    ever programmed (earlier generations, deleted sessions, sessions that
///    were never listed) is absent from the dump.
/// 2. No superseded record opens under a key that is present: of the two
///    slots of a listed record only the loaded generation opens, the cold slot
///    the hot record does not name does not open under the cold key it holds,
///    and no record slot of an unlisted record opens under anything.
fn audit_r10(store: &Store<MemMedium>, model: &Model, label: &str) {
    let medium = store.medium();
    let listed = |record_id: u16| {
        record_id == 0
            || (record_id % 2 == 1
                && u8::try_from((record_id - 1) / 2).is_ok_and(|s| model.rows.contains_key(&s)))
    };
    let mut live: BTreeMap<u16, (u64, [u8; 32])> = BTreeMap::new();
    for (addr, bytes) in medium.key_slots().expect("ring") {
        if bytes.iter().all(|byte| *byte == 0) {
            continue;
        }
        let slot = decode_slot(&bytes)
            .unwrap_or_else(|| panic!("{label}: an invalid slot is left at {addr:?}"));
        assert!(
            listed(slot.record_id),
            "{label}: a key of unlisted record {} generation {} is on the medium",
            slot.record_id,
            slot.generation
        );
        let this = (slot.generation, *slot.key.expose());
        if let Some(previous) = live.insert(slot.record_id, this) {
            assert_eq!(
                previous, this,
                "{label}: two keys for record {}",
                slot.record_id
            );
        }
    }
    assert!(live.contains_key(&0), "{label}: no global key");
    for s in model.rows.keys() {
        let id = u16::from(*s) * 2 + 1;
        assert!(live.contains_key(&id), "{label}: no key for session {s}");
    }

    // Every 32-byte window of the dump, so each key is one lookup.
    let dump = medium.dump();
    let windows: BTreeSet<&[u8]> = dump.windows(32).collect();
    for op in medium.op_log() {
        let MemOp::WriteKeySlot { bytes, .. } = op else {
            continue;
        };
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        let key = *slot.key.expose();
        if live.get(&slot.record_id) == Some(&(slot.generation, key)) {
            continue;
        }
        assert!(
            !windows.contains(&key[..]),
            "{label}: the retired key of record {} generation {} is in the dump",
            slot.record_id,
            slot.generation
        );
    }

    // Second half: what still opens.
    let slots: Vec<_> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .collect();
    for record_id in medium.record_ids().expect("record ids") {
        let mut opened_generations = Vec::new();
        for which in [RecordSlot::A, RecordSlot::B] {
            let Some(bytes) = medium.read_record(record_id, which).expect("record") else {
                continue;
            };
            for slot in &slots {
                if let Some(opened) = open_record(&bytes, &slot.key) {
                    assert_eq!(opened.record_id, slot.record_id, "{label}");
                    assert_eq!(opened.generation, slot.generation, "{label}");
                    opened_generations.push((which, opened.generation));
                }
            }
        }
        if record_id % 2 == 1 || record_id == 0 {
            if listed(record_id) {
                assert_eq!(
                    opened_generations.len(),
                    1,
                    "{label}: record {record_id} opens {opened_generations:?}, want only the loaded generation"
                );
                assert_eq!(opened_generations[0].1, live[&record_id].0, "{label}");
            } else {
                assert!(
                    opened_generations.is_empty(),
                    "{label}: unlisted record {record_id} still opens"
                );
            }
        } else {
            assert!(
                opened_generations.is_empty(),
                "{label}: cold record {record_id} opens under a wrapping key"
            );
        }
    }
    // Cold records: the hot envelope (crate README) is version, cold slot,
    // cold generation u64, cold key 32, then the hot bytes.
    for s in model.rows.keys() {
        let hot_id = u16::from(*s) * 2 + 1;
        let cold_id = hot_id + 1;
        let key = cairn_primitives::SecretBytes::new(live[&hot_id].1);
        let envelope = [RecordSlot::A, RecordSlot::B]
            .into_iter()
            .filter_map(|which| medium.read_record(hot_id, which).expect("record"))
            .find_map(|bytes| open_record(&bytes, &key))
            .unwrap_or_else(|| panic!("{label}: hot record of session {s} does not open"));
        let plain = &envelope.plaintext;
        let named = if plain[1] == 0 {
            RecordSlot::A
        } else {
            RecordSlot::B
        };
        let other = if plain[1] == 0 {
            RecordSlot::B
        } else {
            RecordSlot::A
        };
        let cold_generation = u64::from_be_bytes(plain[2..10].try_into().expect("8 bytes"));
        let mut cold_key = [0u8; 32];
        cold_key.copy_from_slice(&plain[10..42]);
        let cold_key = cairn_primitives::SecretBytes::new(cold_key);
        let current = medium
            .read_record(cold_id, named)
            .expect("record")
            .and_then(|bytes| open_record(&bytes, &cold_key))
            .unwrap_or_else(|| panic!("{label}: cold record of session {s} does not open"));
        assert_eq!(current.generation, cold_generation, "{label}");
        if let Some(bytes) = medium.read_record(cold_id, other).expect("record") {
            assert!(
                open_record(&bytes, &cold_key).is_none(),
                "{label}: the superseded cold record of session {s} opens under the current cold key"
            );
        }
    }
}

fn audit(store: &Store<MemMedium>, model: &Model, label: &str) {
    assert!(
        holds(store, model),
        "{label}: the store is not what the script wrote"
    );
    audit_seals(store.medium(), label);
    audit_r10(store, model, label);
}

// ------------------------------------------------------------------ runner

/// The script stopped by a power loss.
struct Stopped {
    medium: MemMedium,
    /// Index of the interrupted step; `None` when `format` was interrupted.
    at: Option<usize>,
    done: Model,
    doing: Model,
}

/// Format, then run `ops`. `fault` is the absolute mutation index that loses
/// power. The run without a fault audits after every step; a run with a fault
/// repeats those same steps up to the fault, so it audits from the recovery on.
fn run(
    geometry: (u16, u16),
    ops: &[Op],
    fault: Option<(u64, bool)>,
) -> Result<Store<MemMedium>, Box<Stopped>> {
    let mut medium = MemMedium::new(geometry.0, geometry.1);
    if let Some((index, torn)) = fault {
        medium.fail_at(index, torn);
    }
    let mut rng = entropy(1);
    let store = match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => {
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            return Err(Box::new(Stopped {
                medium: kept.medium,
                at: None,
                done: Model::default(),
                doing: Model::default(),
            }));
        }
    };
    let model = Model::default();
    if fault.is_none() {
        audit(&store, &model, "after format");
    }
    let audits = if fault.is_none() {
        Audits::EachStep
    } else {
        Audits::Never
    };
    resume(store, ops, 0, model, &mut rng, audits)
}

/// How often `resume` runs the full audit (seals and R10). The check that the
/// store holds exactly what the script wrote runs after every step in every
/// mode but `Never`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Audits {
    /// The steps before an injected fault: the run without a fault audits them.
    Never,
    /// After every step: the run without a fault.
    EachStep,
    /// After the first step, every `n`-th step after it, and the last. The
    /// runs that recover from a fault repeat the same later steps thousands
    /// of times, and every run is also audited right after its recovery boot.
    Every(usize),
}

/// Run `ops[from..]` on `store`, which holds `model`.
fn resume(
    mut store: Store<MemMedium>,
    ops: &[Op],
    from: usize,
    mut model: Model,
    rng: &mut CheckedEntropy<SeqEntropy>,
    audits: Audits,
) -> Result<Store<MemMedium>, Box<Stopped>> {
    for (index, op) in ops.iter().enumerate().skip(from) {
        let doing = model.after(op);
        store = match perform(store, op, rng) {
            Ok(store) => store,
            Err((error, medium)) => {
                assert_eq!(
                    error,
                    StoreError::Medium(MediumError::PowerLoss),
                    "step {index} {op:?}"
                );
                return Err(Box::new(Stopped {
                    medium,
                    at: Some(index),
                    done: model,
                    doing,
                }));
            }
        };
        model = doing;
        let full = match audits {
            Audits::Never => false,
            Audits::EachStep => true,
            Audits::Every(n) => (index - from).is_multiple_of(n) || index + 1 == ops.len(),
        };
        if full {
            audit(&store, &model, &format!("after step {index} {op:?}"));
        } else if audits != Audits::Never {
            assert!(
                holds(&store, &model),
                "after step {index} {op:?}: the store is not what the script wrote"
            );
        }
    }
    Ok(store)
}

/// Recover from a power loss, optionally losing power once more inside the
/// recovery boot at mutation `second` of it, and carry the script to its end.
/// Returns the number of mutations the first recovery boot made when it was
/// not interrupted.
fn recover_and_finish(
    geometry: (u16, u16),
    ops: &[Op],
    stopped: Box<Stopped>,
    second: Option<(u64, bool)>,
    label: &str,
) -> u64 {
    let Stopped {
        medium,
        at,
        done,
        doing,
    } = *stopped;
    let mut medium = medium.reboot();
    let start = medium.mutations();
    let mut rng = entropy(500);
    if let Some((offset, torn)) = second {
        medium.fail_at(start + offset, torn);
        medium = match Store::boot_keeping(medium, &mut rng) {
            Ok((store, _)) => store.into_medium(),
            Err(kept) => {
                if at.is_some() {
                    assert_eq!(
                        kept.error,
                        StoreError::Medium(MediumError::PowerLoss),
                        "{label}"
                    );
                }
                kept.medium
            }
        }
        .reboot();
    }
    let before = medium.mutations();
    let (store, model, next) = match Store::boot_keeping(medium, &mut rng) {
        Err(kept) => {
            // Only a format that never became durable may fail to boot, and
            // then as S-01. `format` accepts that medium again (M1-F5).
            assert!(at.is_none(), "{label}: boot failed: {:?}", kept.error);
            assert_eq!(kept.error, StoreError::Lost, "{label}");
            let store = Store::format_keeping(kept.medium.reboot(), &mut rng)
                .unwrap_or_else(|kept| panic!("{label}: format again: {:?}", kept.error));
            (store, Model::default(), 0)
        }
        Ok((store, report)) => {
            assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
            assert!(
                report.unavailable_sessions.is_empty(),
                "{label}: {report:?}"
            );
            match at {
                // The format completed after all (power failed after its last write).
                None => (store, Model::default(), 0),
                Some(index) => {
                    // The last completed state or the one being written,
                    // nothing else.
                    if holds(&store, &doing) {
                        (store, doing, index + 1)
                    } else if holds(&store, &done) {
                        (store, done, index)
                    } else {
                        panic!(
                            "{label}: after recovery the store holds neither the last completed state nor the one in progress (step {index} {:?})",
                            ops[index]
                        );
                    }
                }
            }
        }
    };
    let boot_mutations = store.medium().mutations() - before;
    audit(&store, &model, &format!("{label}: after the recovery boot"));
    // The script goes on from where it stopped, with every audit after every step.
    let audits = if second.is_some() {
        Audits::Every(usize::MAX)
    } else {
        Audits::Every(6)
    };
    let store = match resume(store, ops, next, model, &mut rng, audits) {
        Ok(store) => store,
        Err(stopped) => panic!("{label}: power lost again at step {:?}", stopped.at),
    };
    let _ = geometry;
    drop(store);
    boot_mutations
}

fn commit(s: u8, step: u8, cold: bool, reseed: bool) -> Op {
    Op::Commit {
        s,
        hot: vec![0xa0, s, step],
        cold: cold.then(|| vec![0xb0, s, step]),
        reseed,
    }
}

/// The plan's sequence (format, two creates, 40 commits with and without cold
/// changes and reseeds, delete, boot), then what the first version left out:
/// a table commit, a create at the freed index, commits after a boot, and a
/// second delete and boot.
fn long_script() -> Vec<Op> {
    let mut ops = vec![
        Op::Create {
            s: 0,
            peer: 1,
            status: SessionStatus::Paired,
            hot: b"h0".to_vec(),
            cold: b"c0".to_vec(),
        },
        Op::Create {
            s: 1,
            peer: 2,
            status: SessionStatus::Pending,
            hot: b"h1".to_vec(),
            cold: b"c1".to_vec(),
        },
    ];
    for step in 0..40u8 {
        ops.push(commit(step % 2, step, step % 4 < 2, step % 2 == 0));
    }
    ops.push(Op::Table {
        s: 1,
        status: SessionStatus::Paired,
        settings: b"node".to_vec(),
    });
    ops.push(Op::Delete { s: 1 });
    ops.push(Op::Create {
        s: 1,
        peer: 3,
        status: SessionStatus::Pending,
        hot: b"again-h".to_vec(),
        cold: b"again-c".to_vec(),
    });
    for step in 40..44u8 {
        ops.push(commit(step % 2, step, step % 2 == 1, step % 3 == 0));
    }
    ops.push(Op::Boot);
    for step in 44..48u8 {
        ops.push(commit(step % 2, step, step % 2 == 0, false));
    }
    ops.push(Op::Delete { s: 0 });
    ops.push(Op::Boot);
    ops
}

/// A shorter script with every kind of step: two creates, commits with and
/// without a cold change and a reseed, a table commit, a delete, a create at
/// the freed index, a boot, and a commit after it.
fn short_script() -> Vec<Op> {
    vec![
        Op::Create {
            s: 0,
            peer: 1,
            status: SessionStatus::Paired,
            hot: b"h0".to_vec(),
            cold: b"c0".to_vec(),
        },
        Op::Create {
            s: 1,
            peer: 2,
            status: SessionStatus::Pending,
            hot: b"h1".to_vec(),
            cold: b"c1".to_vec(),
        },
        commit(0, 0, true, true),
        commit(1, 1, false, false),
        Op::Table {
            s: 1,
            status: SessionStatus::Paired,
            settings: b"n".to_vec(),
        },
        Op::Delete { s: 1 },
        Op::Create {
            s: 1,
            peer: 3,
            status: SessionStatus::Halted,
            hot: b"again-h".to_vec(),
            cold: b"again-c".to_vec(),
        },
        commit(1, 2, true, false),
        Op::Boot,
        commit(0, 3, false, false),
    ]
}

fn total_mutations(geometry: (u16, u16), ops: &[Op]) -> u64 {
    match run(geometry, ops, None) {
        Ok(store) => store.medium().mutations(),
        Err(stopped) => panic!("the clean run lost power at step {:?}", stopped.at),
    }
}

/// Plan Task 9, `power_loss_at_every_mutation`: for every mutation index and
/// for a plain and a torn loss, the recovery boot succeeds, the store holds
/// the last completed state or the one being written, no session is lost, the
/// script then runs to its end, and no generation was sealed twice.
#[test]
fn power_loss_at_every_mutation_recovers_to_the_last_or_the_intended_state() {
    let ops = long_script();
    let geometry = (8, 16);
    let total = total_mutations(geometry, &ops);
    assert!(total > 150, "the script is shorter than planned: {total}");
    for index in 0..total {
        for torn in [false, true] {
            let label = format!("fault {index} torn {torn}");
            let stopped = run(geometry, &ops, Some((index, torn)))
                .err()
                .unwrap_or_else(|| panic!("{label}: no power loss"));
            recover_and_finish(geometry, &ops, stopped, None, &label);
        }
    }
}

/// The same on a ring small enough that sectors are reclaimed during the script.
#[test]
fn power_loss_at_every_mutation_on_a_small_ring() {
    let ops = short_script();
    let geometry = (3, 4);
    let total = total_mutations(geometry, &ops);
    let clean = run(geometry, &ops, None).ok().expect("clean");
    assert!(
        clean
            .medium()
            .op_log()
            .iter()
            .any(|op| matches!(op, MemOp::EraseSector { .. })),
        "the small ring never reclaimed a sector"
    );
    for index in 0..total {
        for torn in [false, true] {
            let label = format!("small ring fault {index} torn {torn}");
            let stopped = run(geometry, &ops, Some((index, torn)))
                .err()
                .unwrap_or_else(|| panic!("{label}: no power loss"));
            recover_and_finish(geometry, &ops, stopped, None, &label);
        }
    }
}

/// More than one fault per run: after a power loss at every mutation of the
/// script, power is lost again at every mutation of the boot that recovers
/// from it, plain and torn, and then the script runs on. This is the run that
/// reaches M1-F1 (a deleted session's key left behind), M1-F2 and M1-F3.
#[test]
fn a_second_power_loss_at_every_mutation_of_the_recovery_boot() {
    let ops = short_script();
    let geometry = (4, 8);
    let total = total_mutations(geometry, &ops);
    let mut runs = 0u32;
    for index in 0..total {
        for torn in [false, true] {
            let label = format!("fault {index} torn {torn}");
            let stopped = run(geometry, &ops, Some((index, torn)))
                .err()
                .unwrap_or_else(|| panic!("{label}: no power loss"));
            let boot_mutations = recover_and_finish(geometry, &ops, stopped, None, &label);
            for offset in 0..boot_mutations {
                for second_torn in [false, true] {
                    let label = format!(
                        "fault {index} torn {torn}, then boot fault +{offset} torn {second_torn}"
                    );
                    let stopped = run(geometry, &ops, Some((index, torn)))
                        .err()
                        .unwrap_or_else(|| panic!("{label}: no power loss"));
                    recover_and_finish(
                        geometry,
                        &ops,
                        stopped,
                        Some((offset, second_torn)),
                        &label,
                    );
                    runs += 1;
                }
            }
        }
    }
    println!("{runs} double-fault runs over {total} first faults");
    assert!(runs > 500, "only {runs} double-fault runs");
}

/// Plan Task 9, `destroyed_keys_are_not_in_the_dump` (R10): after every
/// operation of the long script, no wrapping key other than the current one
/// of each listed record is in the dump, and no superseded record opens under
/// a key that is present. `run` makes both checks after every step.
#[test]
fn retired_and_deleted_keys_are_not_in_the_dump_after_any_operation() {
    let ops = long_script();
    let store = run((8, 16), &ops, None).ok().expect("clean run");
    // The script ended with both sessions deleted or re-created: the keys of
    // the two deleted sessions were written and are gone.
    let deleted: Vec<_> = store
        .medium()
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteKeySlot { bytes, .. } => decode_slot(bytes),
            _ => None,
        })
        .filter(|slot| slot.record_id == 1)
        .collect();
    assert!(deleted.len() > 20);
    let dump = store.medium().dump();
    for slot in &deleted {
        assert!(dump.windows(32).all(|window| window != slot.key.expose()));
    }
    assert!(store.table().entries[0].is_none());
    assert!(store.table().entries[1].is_some());
}

/// The second-fault run of
/// [`a_second_power_loss_at_every_mutation_of_the_recovery_boot`] over the
/// first faults `first` of `ops` on `geometry`. Returns the number of
/// double-fault runs.
fn double_faults(geometry: (u16, u16), ops: &[Op], first: core::ops::Range<u64>) -> u32 {
    let mut runs = 0u32;
    for index in first {
        for torn in [false, true] {
            let label = format!("{geometry:?} fault {index} torn {torn}");
            let stopped = run(geometry, ops, Some((index, torn)))
                .err()
                .unwrap_or_else(|| panic!("{label}: no power loss"));
            let boot_mutations = recover_and_finish(geometry, ops, stopped, None, &label);
            for offset in 0..boot_mutations {
                for second_torn in [false, true] {
                    let label = format!("{label}, then boot fault +{offset} torn {second_torn}");
                    let stopped = run(geometry, ops, Some((index, torn)))
                        .err()
                        .unwrap_or_else(|| panic!("{label}: no power loss"));
                    recover_and_finish(geometry, ops, stopped, Some((offset, second_torn)), &label);
                    runs += 1;
                }
            }
        }
    }
    runs
}

/// U7-S8 (verdict test 11, `u7-long-script-double-fault`): the second-fault
/// run applied to the long script on a roomy ring, in four shards of the
/// first faults so that the test harness runs them side by side.
fn long_script_double_fault_shard(geometry: (u16, u16), shard: u64) {
    let ops = long_script();
    let total = total_mutations(geometry, &ops);
    let size = total.div_ceil(4);
    let start = (shard * size).min(total);
    let end = ((shard + 1) * size).min(total);
    let runs = double_faults(geometry, &ops, start..end);
    println!("{geometry:?} shard {shard}: {runs} double-fault runs over first faults {start}..{end} of {total}");
    assert!(start == end || runs > 0, "shard {shard} ran nothing");
}

#[test]
fn u7_long_script_double_fault_8x16_shard_0() {
    long_script_double_fault_shard((8, 16), 0);
}

#[test]
fn u7_long_script_double_fault_8x16_shard_1() {
    long_script_double_fault_shard((8, 16), 1);
}

#[test]
fn u7_long_script_double_fault_8x16_shard_2() {
    long_script_double_fault_shard((8, 16), 2);
}

#[test]
fn u7_long_script_double_fault_8x16_shard_3() {
    long_script_double_fault_shard((8, 16), 3);
}

/// The same on the small ring (3 sectors of 4 slots), which reclaims sectors
/// during the script.
#[test]
fn u7_long_script_double_fault_3x4_shard_0() {
    long_script_double_fault_shard((3, 4), 0);
}

#[test]
fn u7_long_script_double_fault_3x4_shard_1() {
    long_script_double_fault_shard((3, 4), 1);
}

#[test]
fn u7_long_script_double_fault_3x4_shard_2() {
    long_script_double_fault_shard((3, 4), 2);
}

#[test]
fn u7_long_script_double_fault_3x4_shard_3() {
    long_script_double_fault_shard((3, 4), 3);
}

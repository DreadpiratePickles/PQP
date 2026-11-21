//! R7-23: (a) a cold record's generation need only be larger than in the cold
//! record the loaded hot record names, and no cold key encrypts two different
//! records; (b) once any write of a commit has begun, a failure of that commit
//! means the store performs no further operation until the next boot, so no
//! generation key ever encrypts a second record; (c) the boot commit's slot
//! goes to a sector holding neither the loaded generation's slot nor slot H
//! when the ring has one, and otherwise line 669 alone applies.

use std::collections::{BTreeMap, BTreeSet};

use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{SessionStatus, SlotAddr, Store, StoreError};

use crate::support::*;

// ------------------------------------------------------------ m1-cold-counter-unique-per-cold-key

fn cold_fixture() -> Store<MemMedium> {
    let mut store = formatted(roomy(), 300);
    populate(&mut store, 0, 1, 301);
    store
}

fn cold_change(store: &mut Store<MemMedium>, step: u8) -> Result<(), StoreError> {
    store.commit_session::<Seq>(0, &hot_bytes(0, step + 1), Some(&cold_bytes(0, step)), None)
}

/// R5 for cold records and the counter rule, from the operation log.
fn check_cold(medium: &MemMedium, named: &[u8], what: &str) {
    let cold_keys: BTreeSet<[u8; 32]> = written_keys(medium)
        .into_iter()
        .filter(|slot| slot.record_id == hot(0))
        .map(|slot| cold_key_of(&slot.key))
        .collect();
    let frames: Vec<Vec<u8>> = medium
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteRecord {
                record_id,
                bytes,
                complete: true,
                ..
            } if *record_id == cold(0) => Some(bytes.clone()),
            _ => None,
        })
        .collect();
    let mut opened: Vec<(Vec<u8>, u64, Vec<u8>)> = Vec::new();
    for frame in &frames {
        let mut openers = 0;
        for key in &cold_keys {
            if let Some(plain) = frame_open(frame, key) {
                openers += 1;
                let (_, _, generation) = frame_header(frame).expect("header");
                opened.push((key.to_vec(), generation, plain));
            }
        }
        assert!(
            openers >= 1,
            "{what}: a cold record opens under no cold key"
        );
    }
    // Line 662: no key and nonce pair repeats, and the nonce is fixed, so one
    // cold key seals one frame (two different frames under one key fail, even
    // with equal plaintexts at two generations).
    for key in &cold_keys {
        let distinct: BTreeSet<&Vec<u8>> = frames
            .iter()
            .filter(|frame| frame_open(frame, key).is_some())
            .collect();
        assert!(
            distinct.len() <= 1,
            "{what}: one cold key sealed {} different cold frames",
            distinct.len()
        );
    }
    let generation_of = |plain: &[u8]| -> u64 {
        let found: BTreeSet<u64> = opened
            .iter()
            .filter(|(_, _, p)| p[..] == plain[..])
            .map(|(_, g, _)| *g)
            .collect();
        assert_eq!(
            found.len(),
            1,
            "{what}: cold plaintext written at {found:?}"
        );
        *found.iter().next().expect("one")
    };
    assert!(
        generation_of(&cold_bytes(0, 2)) > generation_of(named),
        "{what}: the new cold generation is not above the one the loaded hot record names"
    );
    if named == cold_bytes(0, 1) {
        assert!(
            generation_of(&cold_bytes(0, 1)) > generation_of(&cold_bytes(0, 0)),
            "{what}"
        );
    }
}

pub fn m1_cold_counter_unique_per_cold_key() {
    let total = {
        let mut store = cold_fixture();
        let start = store.medium().mutations();
        cold_change(&mut store, 1).expect("clean");
        store.medium().mutations() - start
    };
    assert!(total >= 4, "key, cold record, hot record, destroy");
    for torn in [false, true] {
        for index in 0..total {
            let what = format!("fault {index} torn {torn}");
            let mut store = cold_fixture();
            let start = store.medium().mutations();
            store.medium_mut().fail_at(start + index, torn);
            assert!(cold_change(&mut store, 1).is_err(), "{what}");
            let (mut store, report) = boot(store.into_medium().reboot(), 302);
            assert!(report.lost_sessions.is_empty(), "{what}");
            let (_, named) = store.load_session(0).expect("loads");
            assert!(
                named == cold_bytes(0, 0) || named == cold_bytes(0, 1),
                "{what}: unexpected cold state"
            );
            cold_change(&mut store, 2).expect("a cold change after the boot");
            let (store, _) = boot(store.into_medium().reboot(), 303);
            assert_eq!(
                store.load_session(0),
                Ok((hot_bytes(0, 3), cold_bytes(0, 2))),
                "{what}"
            );
            check_cold(store.medium(), &named, &what);
        }
    }
}

// ------------------------------------------------------------ m1-failed-commit-stops-store-until-boot

#[derive(Clone, Copy, Debug)]
enum Op {
    Commit,
    Create,
    Delete,
    Table,
}

const SETTINGS: &[u8] = b"node settings, changed";

fn stop_fixture() -> Store<Probe> {
    let mut store = formatted(roomy(), 310);
    populate(&mut store, 0, 1, 311);
    populate(&mut store, 1, 1, 312);
    boot(Probe::new(store.into_medium().reboot()), 313).0
}

fn run(store: &mut Store<Probe>, op: Op) -> Result<(), StoreError> {
    match op {
        Op::Commit => {
            store.commit_session::<Seq>(0, &hot_bytes(0, 2), Some(&cold_bytes(0, 1)), None)
        }
        Op::Create => store.create_session(
            2,
            fp(2),
            SessionStatus::Pending,
            &hot_bytes(2, 0),
            &cold_bytes(2, 0),
            &mut rng(314),
        ),
        Op::Delete => store.delete_session(1, &mut rng(315)),
        Op::Table => {
            let mut table = store.table().clone();
            table.settings = SETTINGS.to_vec();
            store.commit_table(&table, &mut rng(316))
        }
    }
}

/// Relative index of the call that makes the operation durable: the hot
/// record write of a commit, the global record write otherwise.
fn durable_call(op: Op) -> (u64, Vec<Call>) {
    let mut store = stop_fixture();
    let start = store.medium().calls();
    run(&mut store, op).expect("clean run");
    let calls: Vec<Call> = store.medium().log()[start as usize..].to_vec();
    let target = match op {
        Op::Commit => Call::WriteRecord(hot(0)),
        _ => Call::WriteRecord(GLOBAL),
    };
    let index = calls
        .iter()
        .position(|call| *call == target)
        .expect("durable write");
    (index as u64, calls)
}

fn assert_everything_refused(store: &mut Store<Probe>, what: &str) {
    let before = snap(&store.medium().inner);
    let mut table = store.table().clone();
    table.settings = b"after the failure".to_vec();
    let attempts: [(&str, Result<(), StoreError>); 6] = [
        (
            "commit 0",
            store.commit_session::<Seq>(0, b"retry", None, None),
        ),
        (
            "commit 1",
            store.commit_session::<Seq>(1, b"other", Some(b"c"), None),
        ),
        (
            "create",
            store.create_session(3, fp(3), SessionStatus::Paired, b"h", b"c", &mut rng(317)),
        ),
        ("delete 0", store.delete_session(0, &mut rng(318))),
        ("delete 1", store.delete_session(1, &mut rng(319))),
        ("table", store.commit_table(&table, &mut rng(320))),
    ];
    for (name, result) in attempts {
        assert!(
            result.is_err(),
            "{what}: {name} ran on a store whose commit failed"
        );
    }
    assert_eq!(
        snap(&store.medium().inner),
        before,
        "{what}: the stopped store wrote"
    );
}

pub fn m1_failed_commit_stops_store_until_boot() {
    for op in [Op::Commit, Op::Create, Op::Delete, Op::Table] {
        let (durable, calls) = durable_call(op);
        for after_write in [false, true] {
            for nth in 0..calls.len() as u64 {
                let what = format!(
                    "{op:?}: Io at mutation {nth} ({:?}) after_write {after_write}",
                    calls[nth as usize]
                );
                let mut store = stop_fixture();
                let start = store.medium().calls();
                store.medium_mut().io_at(start + nth, after_write);
                assert!(
                    run(&mut store, op).is_err(),
                    "{what}: the failed commit reported success"
                );
                assert!(store.medium().failed.is_some(), "{what}: fault not hit");
                // What the failing operation itself did after its failed call.
                let after = &store.medium().log()[(start + nth + 1) as usize..];
                match op {
                    Op::Create => {
                        // R7-39: the P-15 cleanup, destroys of the new
                        // session's ids only, is the one thing allowed.
                        let ok = |call: &Call| {
                            matches!(call, Call::DestroyKey(id) if *id == hot(2))
                                || matches!(call, Call::DestroyRecord(id) if *id == hot(2) || *id == cold(2))
                        };
                        assert!(
                            after.iter().all(ok),
                            "{what}: the failed create went on with {after:?}"
                        );
                    }
                    _ => assert!(
                        after.is_empty(),
                        "{what}: the failed operation went on with {after:?}"
                    ),
                }
                assert_everything_refused(&mut store, &what);

                let done = nth > durable || (nth == durable && after_write);
                let (store, report) = boot(store.into_medium().reboot(), 321);
                assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
                match op {
                    Op::Commit => {
                        let expected = if done {
                            (hot_bytes(0, 2), cold_bytes(0, 1))
                        } else {
                            (hot_bytes(0, 1), cold_bytes(0, 0))
                        };
                        assert_eq!(store.load_session(0), Ok(expected), "{what}");
                    }
                    Op::Create => {
                        assert_eq!(store.table().entries[2].is_some(), done, "{what}");
                        if done {
                            // R7-23 (b): "the session reappears as Pending".
                            assert_eq!(
                                store.table().entries[2].map(|(_, status)| status),
                                Some(SessionStatus::Pending),
                                "{what}"
                            );
                            assert_eq!(
                                store.load_session(2),
                                Ok((hot_bytes(2, 0), cold_bytes(2, 0))),
                                "{what}"
                            );
                        } else {
                            assert!(
                                present_images(&store.medium().inner, hot(2)).is_empty(),
                                "{what}"
                            );
                            assert!(has_no_record(&store.medium().inner, hot(2)), "{what}");
                            assert!(has_no_record(&store.medium().inner, cold(2)), "{what}");
                        }
                    }
                    Op::Delete => {
                        assert_eq!(store.table().entries[1].is_none(), done, "{what}");
                        if done {
                            assert!(
                                present_images(&store.medium().inner, hot(1)).is_empty(),
                                "{what}"
                            );
                        } else {
                            assert_eq!(
                                store.load_session(1),
                                Ok((hot_bytes(1, 1), cold_bytes(1, 0))),
                                "{what}"
                            );
                        }
                    }
                    Op::Table => {
                        assert_eq!(store.table().settings == SETTINGS, done, "{what}");
                    }
                }
                assert_eq!(
                    store.load_session(0).map(|(_, c)| c.len()),
                    Ok(cold_bytes(0, 0).len()),
                    "{what}"
                );
            }
        }
    }
}

// ------------------------------------------------------------ m1-failed-create-cleanup-is-destroys-only

/// Call indices, relative to the start of a create of session 2, at which a
/// failure leaves a creation whose writes had begun and whose listing is not
/// durable: from the first program of the session up to the global record
/// write (excluded when the medium performed it).
fn failed_create_points() -> Vec<(u64, bool)> {
    let (durable, calls) = durable_call(Op::Create);
    let first_write = calls
        .iter()
        .position(|call| call.is_write() && (call.id() == hot(2) || call.id() == cold(2)))
        .expect("the create writes the session") as u64;
    let mut points = Vec::new();
    for after_write in [false, true] {
        for nth in first_write..calls.len() as u64 {
            let done = nth > durable || (nth == durable && after_write);
            if !done {
                points.push((nth, after_write));
            }
        }
    }
    points
}

/// After the failed create, and after the cleanup: nothing of session 2 on
/// the medium, and none of its wrapping keys in the flash image.
fn assert_session_two_gone(medium: &MemMedium, what: &str) {
    assert!(
        present_images(medium, hot(2)).is_empty(),
        "{what}: a key slot of the failed create is left"
    );
    assert!(
        has_no_record(medium, hot(2)),
        "{what}: a hot record is left"
    );
    assert!(
        has_no_record(medium, cold(2)),
        "{what}: a cold record is left"
    );
    let dump = medium.dump();
    for slot in written_keys(medium) {
        if slot.record_id == hot(2) {
            assert!(
                !contains(&dump, &slot.key),
                "{what}: a wrapping key of the failed create is in the flash image"
            );
        }
    }
}

fn assert_recovers_without_session_two(store: Store<Probe>, what: &str) {
    let (mut store, report) = boot(store.into_medium().reboot(), 322);
    assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
    assert!(store.table().entries[2].is_none(), "{what}");
    assert_session_two_gone(&store.medium().inner, what);
    for s in 0..2u8 {
        assert_eq!(
            store.load_session(s),
            Ok((hot_bytes(s, 1), cold_bytes(s, 0))),
            "{what}"
        );
    }
    run(&mut store, Op::Create).unwrap_or_else(|e| panic!("{what}: create again: {e:?}"));
}

pub fn m1_failed_create_cleanup_is_destroys_only() {
    // R7-39 with line 685 (P-15): a create that fails after its writes began,
    // while the listing is not durable, destroys the new session's key slots
    // and record slots at once, and does nothing else: destroys only, of
    // that session's ids. The store is then stopped until the next boot.
    let points = failed_create_points();
    assert!(!points.is_empty());
    for (nth, after_write) in points {
        let what = format!("Io at create call {nth} after_write {after_write}");
        let mut store = stop_fixture();
        let start = store.medium().calls();
        store.medium_mut().io_at(start + nth, after_write);
        assert!(run(&mut store, Op::Create).is_err(), "{what}");
        assert!(store.medium().failed.is_some(), "{what}: fault not hit");
        let after = &store.medium().log()[(start + nth + 1) as usize..];
        let destroys_only = after.iter().all(|call| {
            matches!(call, Call::DestroyKey(id) if *id == hot(2))
                || matches!(call, Call::DestroyRecord(id) if *id == hot(2) || *id == cold(2))
        });
        assert!(destroys_only, "{what}: the cleanup did {after:?}");
        assert!(
            store.table().entries[2].is_none(),
            "{what}: the failed create is listed"
        );
        assert_session_two_gone(&store.medium().inner, &what);
        assert_everything_refused(&mut store, &what);
        assert_recovers_without_session_two(store, &what);
    }
}

// ------------------------------------------------------------ m1-failed-create-cleanup-failure-stops-store

pub fn m1_failed_create_cleanup_failure_stops_store() {
    // R7-39: if the cleanup itself fails, the store is stopped until reboot;
    // the boot then finishes the cleanup (boot step 3, the backstop).
    let mut cases = 0;
    for (nth, after_write) in failed_create_points() {
        let cleanup: Vec<Call> = {
            let mut store = stop_fixture();
            let start = store.medium().calls();
            store.medium_mut().io_at(start + nth, after_write);
            assert!(run(&mut store, Op::Create).is_err());
            store.medium().log()[(start + nth + 1) as usize..].to_vec()
        };
        for (c, call) in cleanup.iter().enumerate() {
            for second_after in [false, true] {
                cases += 1;
                let what = format!(
                    "Io at create call {nth} after_write {after_write}, then at cleanup call {c} \
                     ({call:?}) after_write {second_after}"
                );
                let mut store = stop_fixture();
                let start = store.medium().calls();
                store.medium_mut().io_at(start + nth, after_write);
                store
                    .medium_mut()
                    .io_at(start + nth + 1 + c as u64, second_after);
                assert!(run(&mut store, Op::Create).is_err(), "{what}");
                assert_eq!(
                    store.medium().failed_at.len(),
                    2,
                    "{what}: the second fault was not hit"
                );
                let writes: Vec<&Call> = store.medium().log()[(start + nth + 1) as usize..]
                    .iter()
                    .filter(|call| call.is_write())
                    .collect();
                assert!(
                    writes.is_empty(),
                    "{what}: wrote after the failure: {writes:?}"
                );
                assert_everything_refused(&mut store, &what);
                assert_recovers_without_session_two(store, &what);
            }
        }
    }
    assert!(cases > 0, "fixture: no failed create had a cleanup to fail");
}

// ------------------------------------------------------------ m1-no-second-write-under-one-generation-key

/// One operation of the script, `variant` 1 being the caller's retry with
/// other contents. A retry of a failed commit is what R7-23 (b) forbids.
fn script_step(store: &mut Store<Probe>, step: u8, variant: u8) -> Result<(), StoreError> {
    let tag = [step, variant];
    match step {
        0 => store.create_session(0, fp(0), SessionStatus::Paired, b"h0", b"c0", &mut rng(330)),
        1 => store.create_session(
            1,
            fp(1),
            SessionStatus::Pending,
            b"h1",
            b"c1",
            &mut rng(331),
        ),
        2 => {
            let mut reseed = rng(332 + u128::from(variant));
            store.commit_session(0, &tag, None, Some(&mut reseed))
        }
        3 => store.commit_session::<Seq>(0, &tag, Some(&tag), None),
        4 => store.commit_session::<Seq>(1, &tag, None, None),
        5 => {
            let mut table = store.table().clone();
            table.settings = tag.to_vec();
            store.commit_table(&table, &mut rng(334 + u128::from(variant)))
        }
        6 => store.commit_session::<Seq>(0, &tag, None, None),
        _ => store.delete_session(1, &mut rng(336)),
    }
}

const STEPS: u8 = 8;

/// Format, the script, and on the first failure one retry; returns the medium.
fn run_script(probe: Probe) -> Probe {
    let mut store = match Store::format_keeping(probe, &mut rng(337)) {
        Ok(store) => store,
        Err(kept) => return kept.medium,
    };
    for step in 0..STEPS {
        if script_step(&mut store, step, 0).is_err() {
            let _ = script_step(&mut store, step, 1);
            break;
        }
    }
    store.into_medium()
}

/// Recovery and continuation: boot (with an optional power loss inside it),
/// boot again if that failed, then commit, create and boot once more.
fn recover(probe: Probe, second: Option<(u64, bool)>) -> Probe {
    let mut probe = probe.reboot();
    if let Some((nth, torn)) = second {
        let start = probe.inner.mutations();
        probe.inner.fail_at(start + nth, torn);
    }
    let mut store = match Store::boot_keeping(probe, &mut rng(338)) {
        Ok((store, _)) => store,
        Err(kept) => match Store::boot_keeping(kept.medium.reboot(), &mut rng(339)) {
            Ok((store, _)) => store,
            Err(kept) => return kept.medium,
        },
    };
    for round in 0..2u8 {
        if store.table().entries[0].is_some() {
            let _ = store.commit_session::<Seq>(0, &[9, round], Some(&[round]), None);
        }
    }
    if store.table().entries[2].is_none() {
        let _ = store.create_session(2, fp(2), SessionStatus::Paired, b"h2", b"c2", &mut rng(340));
    }
    match Store::boot_keeping(store.into_medium().reboot(), &mut rng(341)) {
        Ok((store, _)) => store.into_medium(),
        Err(kept) => kept.medium,
    }
}

/// No (record, generation) of the global or a hot record has two different
/// keys, and no two different record writes (a torn write counts as a use).
fn check_unique(medium: &MemMedium, what: &str) {
    let mut keys: BTreeMap<(u16, u64), BTreeSet<[u8; 32]>> = BTreeMap::new();
    for slot in written_keys(medium) {
        keys.entry((slot.record_id, slot.generation))
            .or_default()
            .insert(slot.key);
    }
    for (at, set) in &keys {
        assert!(
            set.len() <= 1,
            "{what}: {} different keys for record {} generation {}",
            set.len(),
            at.0,
            at.1
        );
    }
    let mut frames: BTreeMap<(u16, u64), Vec<&Vec<u8>>> = BTreeMap::new();
    for op in medium.op_log() {
        if let MemOp::WriteRecord {
            record_id, bytes, ..
        } = op
        {
            if *record_id != GLOBAL && record_id % 2 == 0 {
                continue;
            }
            if let Some((_, id, generation)) = frame_header(bytes) {
                frames.entry((id, generation)).or_default().push(bytes);
            }
        }
    }
    for (at, list) in &frames {
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                assert!(
                    a.starts_with(b) || b.starts_with(a),
                    "{what}: two different writes of record {} generation {}",
                    at.0,
                    at.1
                );
            }
        }
    }
}

fn script_medium() -> Probe {
    Probe::new(MemMedium::new(4, 32))
}

pub fn m1_no_second_write_under_one_generation_key() {
    let clean = run_script(script_medium());
    let total_mutations = clean.inner.mutations();
    let total_calls = clean.calls();
    check_unique(&recover(clean, None).inner, "clean");

    // An Io failure at every mutating call, the medium having performed it or
    // not, followed by the caller's retry.
    for after_write in [false, true] {
        for nth in 0..total_calls {
            let what = format!("Io at {nth} after_write {after_write}");
            let mut probe = script_medium();
            probe.io_at(nth, after_write);
            let probe = run_script(probe);
            check_unique(&probe.inner, &what);
            check_unique(&recover(probe, None).inner, &what);
        }
    }

    // A power loss at every mutation, then a second one at every mutation of
    // the recovery boot.
    for torn in [false, true] {
        for nth in 0..total_mutations {
            let what = format!("power loss at {nth} torn {torn}");
            let mut probe = script_medium();
            probe.inner.fail_at(nth, torn);
            let probe = run_script(probe);
            let recovery = {
                let mut again = script_medium();
                again.inner.fail_at(nth, torn);
                let again = run_script(again).reboot();
                let start = again.inner.mutations();
                match Store::boot_keeping(again, &mut rng(338)) {
                    Ok((store, _)) => store.medium().inner.mutations() - start,
                    Err(kept) => kept.medium.inner.mutations() - start,
                }
            };
            check_unique(&recover(probe, None).inner, &what);
            for second_torn in [false, true] {
                for second in 0..recovery {
                    let what = format!("{what}, then at boot mutation {second} torn {second_torn}");
                    let mut probe = script_medium();
                    probe.inner.fail_at(nth, torn);
                    let probe = run_script(probe);
                    check_unique(&recover(probe, Some((second, second_torn))).inner, &what);
                }
            }
        }
    }
}

// ------------------------------------------------------------ boot slot placement

/// `(slot G, slot H)` when a commit of `record_id` stopped after its step 1
/// (or 2): two valid slots, the lower one's record opens, the higher one's
/// does not.
fn stopped_after_step_one(
    medium: &MemMedium,
    record_id: u16,
) -> Option<(SlotAddr, Slot, SlotAddr, Slot)> {
    let slots = valid_slots_of(medium, record_id);
    if slots.len() != 2 {
        return None;
    }
    let opens = |slot: &Slot| {
        records_of(medium, record_id).iter().flatten().any(|bytes| {
            frame_header(bytes).is_some_and(|(_, _, g)| g == slot.generation)
                && frame_open(bytes, &slot.key).is_some()
        })
    };
    let (g_addr, g) = slots[0].clone();
    let (h_addr, h) = slots[1].clone();
    (opens(&g) && !opens(&h)).then_some((g_addr, g, h_addr, h))
}

fn interrupted_commit(
    ring: fn() -> MemMedium,
    record_id: u16,
    fault: Option<(u64, bool)>,
) -> (Store<MemMedium>, u64) {
    let mut store = formatted(ring(), 350);
    populate(&mut store, 0, 2, 351);
    let start = store.medium().mutations();
    if let Some((nth, torn)) = fault {
        store.medium_mut().fail_at(start + nth, torn);
    }
    let result = if record_id == GLOBAL {
        let mut table = store.table().clone();
        table.settings = SETTINGS.to_vec();
        store.commit_table(&table, &mut rng(352))
    } else {
        store.commit_session::<Seq>(0, &hot_bytes(0, 3), Some(&cold_bytes(0, 1)), None)
    };
    assert_eq!(result.is_err(), fault.is_some());
    let used = store.medium().mutations() - start;
    (store, used)
}

fn programmed_in(medium: &MemMedium, sector: u16) -> usize {
    ring(medium)
        .iter()
        .filter(|(addr, _)| addr.sector == sector)
        .count()
}

/// After the boot: the one valid slot of `record_id`, at H + 1.
fn boot_slot(medium: &MemMedium, record_id: u16, h: &Slot, what: &str) -> SlotAddr {
    let slots = valid_slots_of(medium, record_id);
    assert_eq!(slots.len(), 1, "{what}: {slots:?}");
    assert_eq!(slots[0].1.generation, h.generation + 1, "{what}");
    slots[0].0
}

/// Boot a medium on which a commit of `record_id` and possibly a boot commit
/// were interrupted. Let H be the highest valid slot and G the slot whose
/// record opens (the generation that loads). When G is below H, the new slot
/// is at H + 1, outside H's sector, and outside G's sector when a third
/// sector with room exists. The session or table loads either way.
fn check_boot_placement(medium: MemMedium, record_id: u16, sectors: u16, what: &str) {
    let slots = valid_slots_of(&medium, record_id);
    let (h_addr, h) = slots.last().cloned().expect("a valid slot");
    let opens = |slot: &Slot| {
        records_of(&medium, record_id)
            .iter()
            .flatten()
            .any(|bytes| {
                frame_header(bytes).is_some_and(|(_, _, g)| g == slot.generation)
                    && frame_open(bytes, &slot.key).is_some()
            })
    };
    let loaded = slots.iter().rev().find(|(_, slot)| opens(slot)).cloned();
    let (g_addr, g) = loaded.unwrap_or_else(|| panic!("{what}: no generation opens"));
    let third = (0..sectors)
        .any(|s| s != g_addr.sector && s != h_addr.sector && programmed_in(&medium, s) < 16);
    let (store, report) = boot(medium, 354);
    assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
    assert_state(&store, record_id, what);
    if g.generation == h.generation {
        return;
    }
    let at = boot_slot(store.medium(), record_id, &h, what);
    assert_ne!(
        at.sector, h_addr.sector,
        "{what}: new slot in slot H's sector"
    );
    if third {
        assert_ne!(
            at.sector, g_addr.sector,
            "{what}: new slot in the loaded generation's sector although a third sector has room"
        );
    }
}

// ------------------------------------------------------------ m1-boot-slot-prefers-third-sector

fn three_sectors() -> MemMedium {
    MemMedium::new(3, 16)
}

fn four_sectors() -> MemMedium {
    MemMedium::new(4, 16)
}

pub fn m1_boot_slot_prefers_third_sector() {
    for (ring, sectors) in [
        (three_sectors as fn() -> MemMedium, 3u16),
        (four_sectors, 4),
    ] {
        for record_id in [hot(0), GLOBAL] {
            let (_, total) = interrupted_commit(ring, record_id, None);
            let mut cases = 0;
            for torn in [false, true] {
                for nth in 0..total {
                    let what =
                        format!("{sectors} sectors, record {record_id}, fault {nth} torn {torn}");
                    let (store, _) = interrupted_commit(ring, record_id, Some((nth, torn)));
                    let medium = store.into_medium().reboot();
                    let Some((g_addr, _, h_addr, h)) = stopped_after_step_one(&medium, record_id)
                    else {
                        continue;
                    };
                    cases += 1;
                    assert_ne!(g_addr.sector, h_addr.sector, "{what}: line 669");
                    let third = (0..sectors).any(|s| {
                        s != g_addr.sector && s != h_addr.sector && programmed_in(&medium, s) < 16
                    });
                    assert!(third, "{what}: fixture: a third sector with room");
                    let start = medium.mutations();
                    let (store, report) = boot(medium, 353);
                    assert!(report.lost_sessions.is_empty(), "{what}");
                    let at = boot_slot(store.medium(), record_id, &h, &what);
                    assert_ne!(
                        at.sector, h_addr.sector,
                        "{what}: new slot in slot H's sector"
                    );
                    assert_ne!(
                        at.sector, g_addr.sector,
                        "{what}: new slot in the loaded generation's sector although a third sector has room"
                    );
                    let recovery = store.medium().mutations() - start;

                    // A second power loss at every mutation of that boot,
                    // then the next boot places its slot by the same rule.
                    for second_torn in [false, true] {
                        for second in 0..recovery {
                            let what = format!("{what}, boot fault {second} torn {second_torn}");
                            let (store, _) = interrupted_commit(ring, record_id, Some((nth, torn)));
                            let mut medium = store.into_medium().reboot();
                            let start = medium.mutations();
                            medium.fail_at(start + second, second_torn);
                            let kept = Store::boot_keeping(medium, &mut rng(353))
                                .map(|_| ())
                                .expect_err(&what);
                            check_boot_placement(kept.medium.reboot(), record_id, sectors, &what);
                        }
                    }
                }
            }
            assert!(
                cases > 0,
                "fixture: no fault stopped a commit of {record_id} after step 1"
            );
        }
    }
}

// ------------------------------------------------------------ m1-boot-commit-succeeds-on-two-sector-ring-after-interrupted-commit

fn two_sectors() -> MemMedium {
    MemMedium::new(2, 8)
}

fn assert_state(store: &Store<MemMedium>, record_id: u16, what: &str) {
    if record_id == GLOBAL {
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 2), cold_bytes(0, 0))),
            "{what}"
        );
        let settings = &store.table().settings;
        assert!(
            settings.is_empty() || settings == SETTINGS,
            "{what}: settings are neither the last completed nor the intended ones"
        );
    } else {
        let loaded = store.load_session(0).expect("loads");
        assert!(
            loaded == (hot_bytes(0, 2), cold_bytes(0, 0))
                || loaded == (hot_bytes(0, 3), cold_bytes(0, 1)),
            "{what}: neither the last completed nor the intended state"
        );
    }
}

pub fn m1_boot_commit_succeeds_on_two_sector_ring_after_interrupted_commit() {
    for record_id in [hot(0), GLOBAL] {
        let (_, total) = interrupted_commit(two_sectors, record_id, None);
        let mut cases = 0;
        for torn in [false, true] {
            for nth in 0..total {
                let what = format!("record {record_id}, fault {nth} torn {torn}");
                let (store, _) = interrupted_commit(two_sectors, record_id, Some((nth, torn)));
                let medium = store.into_medium().reboot();
                let stopped = stopped_after_step_one(&medium, record_id);
                let start = medium.mutations();
                let (store, report) = Store::boot_keeping(medium, &mut rng(360))
                    .unwrap_or_else(|kept| panic!("{what}: boot commit failed: {:?}", kept.error));
                assert!(
                    report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty(),
                    "{what}: {report:?}"
                );
                assert_state(&store, record_id, &what);
                if let Some((_, _, h_addr, h)) = &stopped {
                    cases += 1;
                    let at = boot_slot(store.medium(), record_id, h, &what);
                    assert_ne!(at.sector, h_addr.sector, "{what}: line 669");
                }
                let recovery = store.medium().mutations() - start;
                // The node keeps working: a second boot, a commit, a third boot.
                let (mut store, _) =
                    Store::boot_keeping(store.into_medium().reboot(), &mut rng(361))
                        .unwrap_or_else(|kept| panic!("{what}: second boot: {:?}", kept.error));
                store
                    .commit_session::<Seq>(0, b"later", None, None)
                    .unwrap_or_else(|e| panic!("{what}: commit after recovery: {e:?}"));
                Store::boot_keeping(store.into_medium().reboot(), &mut rng(362))
                    .unwrap_or_else(|kept| panic!("{what}: third boot: {:?}", kept.error));

                // A second power loss at every mutation of the recovery boot.
                for second_torn in [false, true] {
                    for second in 0..recovery {
                        let what = format!("{what}, boot fault {second} torn {second_torn}");
                        let (store, _) =
                            interrupted_commit(two_sectors, record_id, Some((nth, torn)));
                        let mut medium = store.into_medium().reboot();
                        let start = medium.mutations();
                        medium.fail_at(start + second, second_torn);
                        let kept = Store::boot_keeping(medium, &mut rng(360))
                            .map(|_| ())
                            .expect_err(&what);
                        let (store, report) =
                            Store::boot_keeping(kept.medium.reboot(), &mut rng(363))
                                .unwrap_or_else(|kept| {
                                    panic!("{what}: boot after the second loss: {:?}", kept.error)
                                });
                        assert!(report.lost_sessions.is_empty(), "{what}");
                        assert_state(&store, record_id, &what);
                    }
                }
            }
        }
        assert!(
            cases > 0,
            "fixture: no fault stopped a commit of {record_id} after step 1"
        );
    }
}

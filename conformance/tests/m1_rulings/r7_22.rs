//! R7-22: scope of a boot failure. (A) A failed boot commit of one session's
//! record stops that session only. (i) A failed boot commit of the global
//! record stops the node: nothing is sent or accepted for any session, nothing
//! is paired or deleted, the boot is retried at the next boot. (iii) A record
//! whose highest valid generation is 2^64 - 1 is lost (S-01); its material
//! follows R7-20. Part (ii), read errors, is in the `m1_rulings_reads` target.

use cairn_store::mem::MemMedium;
use cairn_store::{
    BootReport, KeptMedium, Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError,
};

use crate::support::*;

/// Sessions 0, 1 and 2, one commit each.
fn three_sessions(seed: u128) -> MemMedium {
    let mut store = formatted(roomy(), seed);
    for s in 0..3u8 {
        populate(&mut store, s, 1, seed + 1 + u128::from(s));
    }
    store.into_medium().reboot()
}

fn assert_loads(store: &Store<impl Medium>, s: u8) {
    assert_eq!(
        store.load_session(s),
        Ok((hot_bytes(s, 1), cold_bytes(s, 0))),
        "session {s}"
    );
}

// ------------------------------------------------------------ m1-s04-is-per-session

pub fn m1_s04_is_per_session() {
    let mut probe = Probe::new(three_sessions(200));
    let before = material(&probe.inner, &[hot(1), cold(1)]);
    probe.refuse_key_writes_for(Some(hot(1)));
    let (mut store, report) = Store::boot_keeping(probe, &mut rng(201)).unwrap_or_else(|kept| {
        panic!(
            "one session's boot commit failed the boot: {:?}",
            kept.error
        )
    });
    assert!(
        report.lost_sessions.is_empty(),
        "S-04 is not lost: {report:?}"
    );
    assert!(
        report.unavailable_sessions.contains(&1),
        "S-04 is shown: {report:?}"
    );
    let loaded = store.load_session(1);
    assert!(
        matches!(loaded, Err(e) if e != StoreError::Lost && e != StoreError::NoSuchSession),
        "{loaded:?}"
    );
    let snapshot = snap(&store.medium().inner);
    assert!(store
        .commit_session::<Seq>(1, b"refused", None, None)
        .is_err());
    assert_eq!(
        snap(&store.medium().inner),
        snapshot,
        "a refused commit wrote"
    );
    assert_eq!(
        material(&store.medium().inner, &[hot(1), cold(1)]),
        before,
        "the failed session's material changed"
    );
    // The others are in service: they load, commit, and the node can pair.
    for s in [0u8, 2] {
        assert_loads(&store, s);
        store
            .commit_session::<Seq>(s, &hot_bytes(s, 7), None, None)
            .unwrap_or_else(|e| panic!("session {s} after S-04 of session 1: {e:?}"));
    }
    store
        .create_session(3, fp(3), SessionStatus::Pending, b"h", b"c", &mut rng(202))
        .expect("pairing still works");
    // Retried at the next boot.
    let (store, report) = boot(store.into_medium().reboot(), 203);
    assert!(report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty());
    assert_loads(&store, 1);
    assert_eq!(store.load_session(0).map(|(h, _)| h), Ok(hot_bytes(0, 7)));
}

// ------------------------------------------------------------ m1-global-boot-commit-failure-stops-node

/// Sessions 0 to 2, then a global commit stopped after its step 1 (so the
/// global record has slots G and H and G loads), an invalid slot claiming
/// the global id, and an unlisted slot and records of session 9. Boot step 2
/// of the global record then has three slots to destroy, and step 3 has
/// unlisted material.
fn global_fixture() -> MemMedium {
    let (mut store, _) = boot(three_sessions(220), 222);
    let start = store.medium().mutations();
    store.medium_mut().fail_at(start + 1, false);
    let mut table = store.table().clone();
    table.settings = b"never durable".to_vec();
    assert!(store.commit_table(&table, &mut rng(223)).is_err());
    let mut medium = store.into_medium().reboot();
    assert_eq!(
        valid_slots_of(&medium, GLOBAL).len(),
        2,
        "fixture: global slots G and H"
    );
    medium
        .write_key_slot(&invalid_image(GLOBAL, 224), None)
        .expect("an invalid global slot");
    medium
        .write_key_slot(&slot_image(hot(9), 1, &noise32(225)), None)
        .expect("an unlisted slot");
    medium
        .write_record(hot(9), RecordSlot::A, &noise(226, 80))
        .expect("an unlisted record");
    medium
        .write_record(cold(9), RecordSlot::A, &noise(227, 80))
        .expect("an unlisted record");
    medium
}

/// The ids whose material the global boot commit's failure must leave alone.
fn others() -> Vec<u16> {
    let mut ids: Vec<u16> = (0..3u8).flat_map(|s| [hot(s), cold(s)]).collect();
    ids.extend([hot(9), cold(9)]);
    ids
}

/// Calls of a clean boot of the global fixture, in order.
fn clean_boot_calls() -> Vec<Call> {
    let (store, _) = boot(Probe::new(global_fixture()), 221);
    store.medium().log().to_vec()
}

/// Where the global boot commit failed.
#[derive(Clone, Copy)]
enum Failure {
    /// The global key write was refused (`NoErasedLocation`).
    Refused,
    /// An injected `Io` at this call index.
    At(usize),
}

impl Failure {
    /// Mutating calls the medium may have seen when boot returned: the
    /// failing call was the last one.
    fn calls(self, probe: &Probe) -> usize {
        match self {
            // The last refusal: before it, a boot that has no room destroys
            // the key slots of unlisted records and tries once more (ruling
            // U7-S5 of 2026-11-26).
            Failure::Refused => probe.last_refused_at.expect("the refusal was hit"),
            Failure::At(nth) => nth + 1,
        }
    }
}

/// A boot that failed stops the node: no mutating call after the failed
/// one, and either no store, or a store in which no session commits, nothing
/// is created or deleted, and nothing is written.
fn assert_node_stopped(
    result: Result<(Store<Probe>, BootReport), KeptMedium<Probe>>,
    failure: Failure,
    what: &str,
) -> Probe {
    let last_call = |probe: &Probe| {
        let calls = failure.calls(probe);
        assert_eq!(
            probe.log().len(),
            calls,
            "{what}: mutating calls after the failed one: {:?}",
            &probe.log()[calls.min(probe.log().len())..]
        );
    };
    match result {
        Err(kept) => {
            last_call(&kept.medium);
            kept.medium
        }
        Ok((mut store, _)) => {
            last_call(store.medium());
            let before = snap(&store.medium().inner);
            for s in 0..3u8 {
                assert!(
                    store.commit_session::<Seq>(s, b"x", None, None).is_err(),
                    "{what}: session {s} commits after the global boot commit failed"
                );
            }
            assert!(
                store
                    .create_session(5, fp(5), SessionStatus::Pending, b"h", b"c", &mut rng(1))
                    .is_err(),
                "{what}: pairing after the global boot commit failed"
            );
            assert!(
                store.delete_session(0, &mut rng(2)).is_err(),
                "{what}: delete after the global boot commit failed"
            );
            assert_eq!(snap(&store.medium().inner), before, "{what}: wrote");
            store.into_medium()
        }
    }
}

/// The next boot, with no fault, loads every session and finishes steps 2
/// and 3: one valid global slot, no invalid one, nothing of session 9.
fn assert_retry_loads_all(probe: Probe, what: &str) {
    let (store, report) = Store::boot_keeping(probe.reboot(), &mut rng(210))
        .unwrap_or_else(|kept| panic!("{what}: the retry boot failed: {:?}", kept.error));
    assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{what}: {report:?}");
    for s in 0..3u8 {
        assert_loads(&store, s);
    }
    let medium = &store.medium().inner;
    assert_eq!(valid_slots_of(medium, GLOBAL).len(), 1, "{what}");
    assert_eq!(present_images(medium, GLOBAL).len(), 1, "{what}");
    assert!(present_images(medium, hot(9)).is_empty(), "{what}");
    assert!(
        has_no_record(medium, hot(9)) && has_no_record(medium, cold(9)),
        "{what}"
    );
}

pub fn m1_global_boot_commit_failure_stops_node() {
    // A refused key write for the global record. Until ruling U7-S5 of
    // 2026-11-26 nothing was written at all. Now the boot first destroys the
    // key slots of unlisted records (session 9's) to make room and tries
    // once more: those destroys are the only mutating calls, they come
    // before the last refusal, and nothing else of the medium changes.
    let mut probe = Probe::new(global_fixture());
    probe.refuse_key_writes_for(Some(GLOBAL));
    let mut kept_ids = vec![GLOBAL];
    kept_ids.extend(others().into_iter().filter(|id| *id != hot(9)));
    let before = material(&probe.inner, &kept_ids);
    let records_9 = records_of(&probe.inner, hot(9));
    let probe = assert_node_stopped(
        Store::boot_keeping(probe, &mut rng(221)),
        Failure::Refused,
        "refused",
    );
    assert_eq!(
        probe.refused_at,
        Some(0),
        "refused: the first call is refused"
    );
    assert!(
        probe
            .log()
            .iter()
            .all(|call| *call == Call::DestroyKey(hot(9))),
        "refused: calls other than destroying unlisted key slots: {:?}",
        probe.log()
    );
    assert!(present_images(&probe.inner, hot(9)).is_empty(), "refused");
    assert_eq!(records_of(&probe.inner, hot(9)), records_9, "refused");
    assert_eq!(
        material(&probe.inner, &kept_ids),
        before,
        "a refused boot commit wrote"
    );
    assert_retry_loads_all(probe, "refused");

    // An Io failure at each call the boot makes for the global record,
    // wherever in the boot it falls, before or after the medium performed it.
    let calls = clean_boot_calls();
    let global: Vec<usize> = (0..calls.len())
        .filter(|at| calls[*at].id() == GLOBAL)
        .collect();
    let count = |want: fn(&Call) -> bool| global.iter().filter(|at| want(&calls[**at])).count();
    assert!(
        count(|c| matches!(c, Call::WriteKey(_))) >= 1
            && count(|c| matches!(c, Call::WriteRecord(_))) >= 1
            && count(|c| matches!(c, Call::DestroyKey(_))) >= 3,
        "fixture: key, record, and three destroys of the global record: {calls:?}"
    );
    for after_write in [false, true] {
        for nth in &global {
            let what = format!(
                "Io at boot call {nth} ({:?}) after_write {after_write}",
                calls[*nth]
            );
            let mut probe = Probe::new(global_fixture());
            probe.io_at(*nth as u64, after_write);
            let result = Store::boot_keeping(probe, &mut rng(221));
            let probe = assert_node_stopped(result, Failure::At(*nth), &what);
            assert_eq!(probe.failed, Some(calls[*nth]), "{what}: fault not hit");
            assert_retry_loads_all(probe, &what);
        }
    }

    // A power loss at every mutation of the boot.
    let total = {
        let medium = global_fixture();
        let start = medium.mutations();
        let (store, _) = boot(medium, 221);
        store.medium().mutations() - start
    };
    for torn in [false, true] {
        for nth in 0..total {
            let what = format!("power loss at boot mutation {nth} torn {torn}");
            let mut medium = global_fixture();
            let start = medium.mutations();
            medium.fail_at(start + nth, torn);
            let error = Store::boot_keeping(medium, &mut rng(221))
                .map(|_| ())
                .expect_err(&what);
            assert_eq!(
                error.error,
                StoreError::Medium(MediumError::PowerLoss),
                "{what}"
            );
            assert_retry_loads_all(Probe::new(error.medium), &what);
        }
    }
}

// ------------------------------------------------------------ m1-global-boot-step2-destroy-failure-stops-node

pub fn m1_global_boot_step2_destroy_failure_stops_node() {
    // Boot step 2 of the global record destroys slots G, H and the invalid
    // slot only after its commit completed (line 679). A failure of any of
    // those destroys stops the node as a failed commit does.
    let calls = clean_boot_calls();
    let first_record = calls
        .iter()
        .position(|call| *call == Call::WriteRecord(GLOBAL))
        .expect("the global boot commit writes the record");
    let destroys: Vec<usize> = (first_record..calls.len())
        .filter(|at| calls[*at] == Call::DestroyKey(GLOBAL))
        .collect();
    assert!(
        destroys.len() >= 3,
        "fixture: step 2 destroys G, H and the invalid slot: {calls:?}"
    );
    for after_write in [false, true] {
        for nth in &destroys {
            let what = format!("Io at step 2 destroy (boot call {nth}) after_write {after_write}");
            let mut probe = Probe::new(global_fixture());
            probe.io_at(*nth as u64, after_write);
            let result = Store::boot_keeping(probe, &mut rng(221));
            let probe = assert_node_stopped(result, Failure::At(*nth), &what);
            assert_eq!(probe.failed, Some(Call::DestroyKey(GLOBAL)), "{what}");
            assert_retry_loads_all(probe, &what);
        }
    }
}

// ------------------------------------------------------------ m1-failed-global-boot-commit-runs-nothing-further

pub fn m1_failed_global_boot_commit_runs_nothing_further() {
    // After the global boot commit failed, no session's boot commit and no
    // step 3 runs: the unlisted material is exactly as it was, and so is the
    // material of every session that had no call before the failure (line
    // 679 does not fix the order of the records' boot commits).
    let calls = clean_boot_calls();
    let global: Vec<usize> = (0..calls.len())
        .filter(|at| calls[*at].id() == GLOBAL)
        .collect();
    let last_global = *global.last().expect("global calls");
    assert!(
        calls[last_global + 1..]
            .iter()
            .any(|call| matches!(call, Call::WriteKey(id) if *id == hot(0)))
            && calls[last_global + 1..]
                .iter()
                .any(|call| call.id() == hot(9) || call.id() == cold(9)),
        "fixture: a clean boot commits the sessions and destroys session 9's material \
         after the global record: {calls:?}"
    );
    let mut cases: Vec<(Failure, bool, String)> = vec![(Failure::Refused, false, "refused".into())];
    for after_write in [false, true] {
        for nth in &global {
            cases.push((
                Failure::At(*nth),
                after_write,
                format!(
                    "Io at boot call {nth} ({:?}) after_write {after_write}",
                    calls[*nth]
                ),
            ));
        }
    }
    for (failure, after_write, what) in cases {
        let mut probe = Probe::new(global_fixture());
        let ids = others();
        let before: Vec<Material> = ids
            .iter()
            .map(|id| material(&probe.inner, &[*id]))
            .collect();
        match failure {
            Failure::Refused => probe.refuse_key_writes_for(Some(GLOBAL)),
            Failure::At(nth) => probe.io_at(nth as u64, after_write),
        }
        let probe = match Store::boot_keeping(probe, &mut rng(221)) {
            Err(kept) => kept.medium,
            Ok((store, _)) => store.into_medium(),
        };
        let upto = failure.calls(&probe).min(probe.log().len());
        for (id, was) in ids.iter().zip(&before) {
            let touched_before = probe.log()[..upto].iter().any(|call| call.id() == *id);
            if touched_before && *id != hot(9) && *id != cold(9) {
                continue;
            }
            if matches!(failure, Failure::Refused) && *id == hot(9) {
                // Ruling U7-S5 of 2026-11-26: a boot commit that has no room
                // destroys the key slots of unlisted records and tries once
                // more before it gives up. Their record slots stay for step 3.
                assert!(present_images(&probe.inner, *id).is_empty(), "{what}");
                assert_eq!(
                    records_of(&probe.inner, *id),
                    records_of(&global_fixture(), *id),
                    "{what}: record {id} slots changed after the global boot commit failed"
                );
                continue;
            }
            assert_eq!(
                &material(&probe.inner, &[*id]),
                was,
                "{what}: record {id} changed after the global boot commit failed"
            );
        }
        assert_retry_loads_all(probe, &what);
    }
}

// ------------------------------------------------------------ m1-boot-commit-failure-after-write-stops-that-session-only

/// No (record, generation) was ever programmed with two different keys.
fn assert_one_key_per_generation(medium: &MemMedium, what: &str) {
    let written = written_keys(medium);
    for (i, a) in written.iter().enumerate() {
        for b in &written[i + 1..] {
            assert!(
                !(a.record_id == b.record_id && a.generation == b.generation && a.key != b.key),
                "{what}: record {} generation {} programmed with two keys",
                a.record_id,
                a.generation
            );
        }
    }
}

pub fn m1_boot_commit_failure_after_write_stops_that_session_only() {
    // R7-38: at boot, a session whose boot commit fails, whether or not a
    // write had begun, is stopped for this boot only and reported
    // unavailable; the store continues for the other sessions.
    let clean: Vec<Call> = {
        let (store, _) = boot(Probe::new(three_sessions(250)), 251);
        store.medium().log().to_vec()
    };
    let own: Vec<usize> = (0..clean.len())
        .filter(|at| clean[*at].id() == hot(1) || clean[*at].id() == cold(1))
        .collect();
    assert!(
        own.iter().any(|at| matches!(clean[*at], Call::WriteKey(_)))
            && own
                .iter()
                .any(|at| matches!(clean[*at], Call::WriteRecord(_)))
            && own
                .iter()
                .any(|at| matches!(clean[*at], Call::DestroyKey(_))),
        "fixture: session 1's boot commit writes a key and a record and destroys a key: {clean:?}"
    );
    let mut after_a_write = 0;
    for after_write in [false, true] {
        for nth in &own {
            let what = format!(
                "Io at boot call {nth} ({:?}) after_write {after_write}",
                clean[*nth]
            );
            let wrote = after_write || own.iter().any(|at| at < nth && clean[*at].is_write());
            after_a_write += usize::from(wrote);
            let mut probe = Probe::new(three_sessions(250));
            probe.io_at(*nth as u64, after_write);
            let (mut store, report) =
                Store::boot_keeping(probe, &mut rng(251)).unwrap_or_else(|kept| {
                    panic!(
                        "{what}: one session's boot commit stopped the boot: {:?}",
                        kept.error
                    )
                });
            assert_eq!(
                store.medium().failed,
                Some(clean[*nth]),
                "{what}: fault not hit"
            );
            assert!(
                report.unavailable_sessions.contains(&1),
                "{what}: S-04 is shown: {report:?}"
            );
            assert!(
                !report.lost_sessions.contains(&1),
                "{what}: not lost: {report:?}"
            );
            // Nothing more for session 1 in this boot.
            let later: Vec<&Call> = store.medium().log()[*nth + 1..]
                .iter()
                .filter(|call| call.id() == hot(1) || call.id() == cold(1))
                .collect();
            assert!(
                later.is_empty(),
                "{what}: session 1 was touched after its failure: {later:?}"
            );
            let loaded = store.load_session(1);
            assert!(
                matches!(loaded, Err(e) if e != StoreError::Lost && e != StoreError::NoSuchSession),
                "{what}: {:?}",
                loaded.map(|(h, c)| (h.len(), c.len()))
            );
            let before = snap(&store.medium().inner);
            assert!(
                store
                    .commit_session::<Seq>(1, b"refused", None, None)
                    .is_err(),
                "{what}: session 1 commits"
            );
            assert_eq!(
                snap(&store.medium().inner),
                before,
                "{what}: a refused commit wrote"
            );
            // The store continues for the others.
            for s in [0u8, 2] {
                assert_loads(&store, s);
                store
                    .commit_session::<Seq>(s, &hot_bytes(s, 7), None, None)
                    .unwrap_or_else(|e| panic!("{what}: session {s}: {e:?}"));
            }
            store
                .create_session(3, fp(3), SessionStatus::Pending, b"h", b"c", &mut rng(252))
                .unwrap_or_else(|e| panic!("{what}: pairing: {e:?}"));
            // Retried at the next boot.
            let (store, report) = boot(store.into_medium().reboot(), 253);
            assert!(
                report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty(),
                "{what}: {report:?}"
            );
            assert_loads(&store, 1);
            assert_eq!(
                valid_slots_of(&store.medium().inner, hot(1)).len(),
                1,
                "{what}"
            );
            assert_one_key_per_generation(&store.medium().inner, &what);
        }
    }
    assert!(after_a_write > 0, "fixture: faults after a write began");
}

// ------------------------------------------------------------ m1-generation-limit-is-s01

pub fn m1_generation_limit_is_s01() {
    // A session record.
    let mut medium = three_sessions(230);
    let key: [u8; 32] = noise(231, 32).try_into().expect("32");
    medium
        .write_key_slot(&slot_image(hot(1), u64::MAX, &key), None)
        .expect("plant");
    let before = material(&medium, &[hot(1), cold(1)]);
    for round in 0..2 {
        let (mut store, report) = Store::boot_keeping(medium, &mut rng(232 + round))
            .unwrap_or_else(|kept| panic!("boot {round}: {:?}", kept.error));
        assert!(
            report.lost_sessions.contains(&1),
            "a record at generation 2^64 - 1 is lost: {report:?}"
        );
        assert_eq!(store.load_session(1), Err(StoreError::Lost));
        assert_eq!(
            material(store.medium(), &[hot(1), cold(1)]),
            before,
            "boot {round}: the lost session's material changed (R7-20)"
        );
        for s in [0u8, 2] {
            assert_eq!(
                store.load_session(s).map(|(_, c)| c),
                Ok(cold_bytes(s, 0)),
                "session {s}"
            );
            store
                .commit_session::<Seq>(s, &hot_bytes(s, 5 + round as u8), None, None)
                .expect("the other sessions commit");
        }
        medium = store.into_medium().reboot();
    }

    // The global record: no loadable global record, sessions present, so
    // nothing is destroyed (R7-21).
    let mut medium = three_sessions(240);
    medium
        .write_key_slot(&slot_image(GLOBAL, u64::MAX, &key), None)
        .expect("plant");
    for round in 0..2 {
        let before = snap(&medium);
        medium = match start_up(medium, 241 + round) {
            Started::Failed(kept) => kept.medium.reboot(),
            other => panic!("global at 2^64 - 1: start-up {round} {}", other.describe()),
        };
        assert_eq!(snap(&medium), before, "start-up {round} changed the medium");
    }
}

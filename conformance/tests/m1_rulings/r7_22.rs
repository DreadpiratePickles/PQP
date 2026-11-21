//! R7-22: scope of a boot failure. (A) A failed boot commit of one session's
//! record stops that session only. (i) A failed boot commit of the global
//! record stops the node: nothing is sent or accepted for any session, nothing
//! is paired or deleted, the boot is retried at the next boot. (iii) A record
//! whose highest valid generation is 2^64 - 1 is lost (S-01); its material
//! follows R7-20. Part (ii), read errors, is in `needs_api.rs`.

use cairn_store::mem::MemMedium;
use cairn_store::{BootReport, KeptMedium, Medium, MediumError, SessionStatus, Store, StoreError};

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

/// A boot that failed stops the node: either no store, or a store in which no
/// session commits, nothing is created or deleted, and nothing is written.
fn assert_node_stopped(
    result: Result<(Store<Probe>, BootReport), KeptMedium<Probe>>,
    what: &str,
) -> Probe {
    match result {
        Err(kept) => kept.medium,
        Ok((mut store, _)) => {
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

fn assert_retry_loads_all(probe: Probe, what: &str) {
    let (store, report) = Store::boot_keeping(probe.reboot(), &mut rng(210))
        .unwrap_or_else(|kept| panic!("{what}: the retry boot failed: {:?}", kept.error));
    assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{what}: {report:?}");
    for s in 0..3u8 {
        assert_loads(&store, s);
    }
}

pub fn m1_global_boot_commit_failure_stops_node() {
    // A refused key write for the global record: nothing is written at all.
    let mut probe = Probe::new(three_sessions(220));
    probe.refuse_key_writes_for(Some(GLOBAL));
    let before = snap(&probe.inner);
    let probe = assert_node_stopped(Store::boot_keeping(probe, &mut rng(221)), "refused");
    assert_eq!(snap(&probe.inner), before, "a refused boot commit wrote");
    assert_retry_loads_all(probe, "refused");

    // An Io failure at each mutation of the global boot commit, before or
    // after the medium performed it.
    let global_calls = {
        let probe = Probe::new(three_sessions(220));
        let (store, _) = boot(probe, 221);
        let log = store.medium().log().to_vec();
        log.iter()
            .position(|call| {
                !matches!(
                    call,
                    Call::WriteKey(GLOBAL) | Call::WriteRecord(GLOBAL) | Call::DestroyKey(GLOBAL)
                )
            })
            .unwrap_or(log.len()) as u64
    };
    assert!(
        global_calls >= 3,
        "fixture: key, record and destroy of the global record"
    );
    for after_write in [false, true] {
        for nth in 0..global_calls {
            let what = format!("Io at global boot mutation {nth} after_write {after_write}");
            let mut probe = Probe::new(three_sessions(220));
            probe.io_at(nth, after_write);
            let probe = assert_node_stopped(Store::boot_keeping(probe, &mut rng(221)), &what);
            assert_retry_loads_all(probe, &what);
        }
    }

    // A power loss at each of them.
    for torn in [false, true] {
        for nth in 0..global_calls {
            let what = format!("power loss at global boot mutation {nth} torn {torn}");
            let mut medium = three_sessions(220);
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

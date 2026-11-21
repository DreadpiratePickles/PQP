//! R7-20, the default built until the owner decides: a lost session sends and
//! accepts nothing; its row stays and is shown as lost; nothing of it is
//! destroyed until DELETE_SESSION or a replacing pairing; a record whose
//! `version` byte this build does not know is unavailable, not S-02; lost is
//! determined again at every boot and nothing is written because of it.
//!
//! At the store's level "sends and accepts nothing" is: no commit for the
//! session succeeds (M-08, M-09 need one before a frame is released or
//! delivered) and `load_session` returns no state. The tag table of §7.4 is
//! cairn-core's (R7-26, part 4).

use cairn_store::mem::MemMedium;
use cairn_store::{Medium, RecordSlot, SessionStatus, Store, StoreError};

use crate::support::*;

/// Every present record slot of `record_id` is overwritten with noise of the
/// same length: the record is there and does not open.
fn spoil(medium: &mut MemMedium, record_id: u16, seed: u64) {
    for slot in [RecordSlot::A, RecordSlot::B] {
        if let Some(bytes) = medium.read_record(record_id, slot) {
            medium
                .write_record(record_id, slot, &noise(seed, bytes.len()))
                .expect("spoil");
        }
    }
}

/// Session 0 (two commits) and session 1 (one commit) on a roomy medium.
fn two_sessions(seed: u128) -> MemMedium {
    let mut store = formatted(roomy(), seed);
    populate(&mut store, 0, 2, seed + 1);
    populate(&mut store, 1, 1, seed + 2);
    store.into_medium().reboot()
}

/// Session 1 loads and commits (the same state again, so the next round
/// expects the same bytes).
fn assert_session_one_works(store: &mut Store<impl Medium>) {
    assert_eq!(
        store.load_session(1),
        Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
    );
    store
        .commit_session::<Seq>(1, &hot_bytes(1, 1), None, None)
        .expect("the other session still commits");
}

// ------------------------------------------------------------ m1-lost-session-is-inert

fn assert_inert(store: &mut Store<MemMedium>, s: u8) {
    assert_eq!(store.load_session(s), Err(StoreError::Lost));
    type Attempt<'a> = (&'a [u8], Option<&'a [u8]>, bool);
    let attempts: [Attempt; 3] = [
        (b"send", None, false),
        (b"accept", Some(b"cold change"), false),
        (b"epoch", None, true),
    ];
    for (hot_state, cold_state, reseed) in attempts {
        let before = snap(store.medium());
        let mut r = rng(7);
        let result = if reseed {
            store.commit_session(s, hot_state, cold_state, Some(&mut r))
        } else {
            store.commit_session::<Seq>(s, hot_state, cold_state, None)
        };
        assert!(result.is_err(), "a commit for lost session {s} succeeded");
        assert_eq!(snap(store.medium()), before, "a refused commit wrote");
        assert_eq!(store.load_session(s), Err(StoreError::Lost));
    }
}

pub fn m1_lost_session_is_inert() {
    // S-01: no generation of session 0 opens. S-02: session 2's record opens
    // under its own key and its contents are not a hot record.
    let mut store = formatted(roomy(), 100);
    populate(&mut store, 0, 1, 101);
    populate(&mut store, 1, 1, 102);
    populate(&mut store, 2, 1, 103);
    let mut medium = store.into_medium().reboot();
    for slot in [RecordSlot::A, RecordSlot::B] {
        if medium.read_record(hot(0), slot).is_some() {
            medium.destroy_record(hot(0), slot).expect("damage");
        }
    }
    let top = top_slot(&medium, hot(2));
    let slot = [RecordSlot::A, RecordSlot::B]
        .into_iter()
        .find(|slot| {
            medium
                .read_record(hot(2), *slot)
                .and_then(|bytes| frame_header(&bytes))
                .is_some_and(|(_, _, generation)| generation == top.generation)
        })
        .expect("the record of the top generation");
    medium
        .write_record(
            hot(2),
            slot,
            &frame_seal(known_version(), hot(2), top.generation, &top.key, &[]),
        )
        .expect("unparseable contents");

    for round in 0..2 {
        let (mut store, report) = boot(medium, 104 + round);
        assert!(report.lost_sessions.contains(&0), "{report:?}");
        assert!(report.lost_sessions.contains(&2), "{report:?}");
        assert_inert(&mut store, 0);
        assert_inert(&mut store, 2);
        assert_session_one_works(&mut store);
        medium = store.into_medium().reboot();
    }
}

// ------------------------------------------------------------ m1-lost-row-stays-listed

pub fn m1_lost_row_stays_listed() {
    let mut medium = two_sessions(110);
    spoil(&mut medium, cold(0), 111);
    for round in 0..2 {
        let (mut store, report) = boot(medium, 112 + round);
        assert!(report.lost_sessions.contains(&0), "{report:?}");
        assert_eq!(
            store.table().entries[0].map(|(fingerprint, _)| fingerprint),
            Some(fp(0)),
            "the lost session's row is no longer listed"
        );
        let mut r = rng(114);
        // The index only: a session with this fingerprint at a free index is
        // what a replacing pairing creates (R7-34), so that is not asserted.
        let before = snap(store.medium());
        assert_eq!(
            store.create_session(0, fp(50), SessionStatus::Paired, b"h", b"c", &mut r),
            Err(StoreError::SessionExists),
            "the lost row's index was free again"
        );
        assert_eq!(snap(store.medium()), before);
        assert_session_one_works(&mut store);
        medium = store.into_medium().reboot();
    }
}

// ------------------------------------------------------------ m1-lost-is-determined-again-at-every-boot

pub fn m1_lost_is_determined_again_at_every_boot() {
    for (case, bad) in [("cold read", cold(0)), ("hot read", hot(0))] {
        let mut probe = Probe::new(two_sessions(120));
        let before = material(&probe.inner, &[hot(0), cold(0)]);
        // Two boots whose reads of one record return wrong bytes without an
        // error, then a boot whose reads are right.
        for round in 0..2 {
            probe.corrupt_reads_of(&[bad]);
            let (store, report) = boot(probe, 121 + round);
            assert!(report.lost_sessions.contains(&0), "{case}: {report:?}");
            assert_eq!(store.load_session(0), Err(StoreError::Lost));
            probe = store.into_medium().reboot();
            assert_eq!(
                material(&probe.inner, &[hot(0), cold(0)]),
                before,
                "{case}: boot {round} changed the lost session's records or keys"
            );
        }
        let (mut store, report) = boot(probe, 125);
        assert!(
            report.lost_sessions.is_empty(),
            "{case}: lost was recorded, not determined again: {report:?}"
        );
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 2), cold_bytes(0, 0))),
            "{case}"
        );
        store
            .commit_session::<Seq>(0, b"after recovery", None, None)
            .expect("the session works again");
        let (store, _) = boot(store.into_medium().reboot(), 126);
        assert_eq!(
            store.load_session(0).map(|(h, _)| h),
            Ok(b"after recovery".to_vec())
        );
    }
}

// ------------------------------------------------------------ m1-lost-material-destroyed-only-by-delete-or-replace

/// Session 0 lost (its cold record does not open), session 1 intact, after
/// one boot. Returns the store, session 0's hot key and its material.
fn lost_fixture(seed: u128) -> (Store<MemMedium>, [u8; 32], Material) {
    let mut medium = two_sessions(seed);
    spoil(&mut medium, cold(0), 131);
    let key = top_slot(&medium, hot(0)).key;
    let before = material(&medium, &[hot(0), cold(0)]);
    let (store, report) = boot(medium, seed + 5);
    assert!(report.lost_sessions.contains(&0), "{report:?}");
    (store, key, before)
}

fn assert_kept(medium: &MemMedium, key: &[u8; 32], before: &Material, what: &str) {
    assert_eq!(
        &material(medium, &[hot(0), cold(0)]),
        before,
        "{what}: the lost session's material changed"
    );
    assert!(
        contains(&medium.dump(), key),
        "{what}: the lost session's key is gone"
    );
}

fn assert_gone(medium: &MemMedium, key: &[u8; 32], what: &str) {
    assert!(
        present_images(medium, hot(0)).is_empty(),
        "{what}: a key slot survived"
    );
    assert!(
        present_images(medium, cold(0)).is_empty(),
        "{what}: a key slot survived"
    );
    assert_eq!(records_of(medium, hot(0)), [None, None], "{what}");
    assert_eq!(records_of(medium, cold(0)), [None, None], "{what}");
    assert!(
        !contains(&medium.dump(), key),
        "{what}: the key is in the dump"
    );
}

pub fn m1_lost_material_destroyed_only_by_delete_or_replace() {
    // Kept across boots.
    let (store, key, before) = lost_fixture(130);
    assert_kept(store.medium(), &key, &before, "first boot");
    let (store, report) = boot(store.into_medium().reboot(), 136);
    assert!(report.lost_sessions.contains(&0));
    assert_kept(store.medium(), &key, &before, "second boot");

    // DELETE_SESSION destroys the keys at once and the records by boot step 3.
    let (mut store, key, _) = lost_fixture(130);
    store
        .delete_session(0, &mut rng(137))
        .expect("delete a lost session");
    assert!(present_images(store.medium(), hot(0)).is_empty());
    assert!(
        !contains(&store.medium().dump(), &key),
        "delete left the key"
    );
    let (mut store, _) = boot(store.into_medium().reboot(), 138);
    assert!(store.table().entries[0].is_none());
    assert_gone(store.medium(), &key, "after delete and boot");
    assert_session_one_works(&mut store);

    // A power loss at every mutation of the delete.
    let total = {
        let (mut store, _, _) = lost_fixture(130);
        let start = store.medium().mutations();
        store.delete_session(0, &mut rng(137)).expect("delete");
        store.medium().mutations() - start
    };
    for torn in [false, true] {
        for index in 0..total {
            let (mut store, key, before) = lost_fixture(130);
            let start = store.medium().mutations();
            store.medium_mut().fail_at(start + index, torn);
            assert!(store.delete_session(0, &mut rng(137)).is_err());
            let what = format!("fault {index} torn {torn}");
            let (mut store, report) = boot(store.into_medium().reboot(), 139);
            if store.table().entries[0].is_some() {
                assert!(report.lost_sessions.contains(&0), "{what}");
                assert_kept(store.medium(), &key, &before, &what);
                store
                    .delete_session(0, &mut rng(140))
                    .expect("delete again");
                let (next, _) = boot(store.into_medium().reboot(), 141);
                store = next;
            }
            assert_gone(store.medium(), &key, &what);
            assert_session_one_works(&mut store);
        }
    }
}

// ------------------------------------------------------------ m1-unknown-record-version-is-unavailable

pub fn m1_unknown_record_version_is_unavailable() {
    hot_record_of_a_later_version();
    global_record_of_a_later_version();
}

fn replace_top_record(medium: &mut MemMedium, record_id: u16, version: u8, plaintext: &[u8]) {
    let top = top_slot(medium, record_id);
    let slot = [RecordSlot::A, RecordSlot::B]
        .into_iter()
        .find(|slot| {
            medium
                .read_record(record_id, *slot)
                .is_some_and(|bytes| frame_open(&bytes, &top.key).is_some())
        })
        .expect("the record of the top generation opens");
    let frame = frame_seal(version, record_id, top.generation, &top.key, plaintext);
    assert!(frame_open(&frame, &top.key).is_some());
    medium
        .write_record(record_id, slot, &frame)
        .expect("a later build's record");
}

fn hot_record_of_a_later_version() {
    let later = known_version().wrapping_add(1);
    let mut medium = two_sessions(150);
    replace_top_record(
        &mut medium,
        hot(0),
        later,
        b"state written by a later build",
    );
    let before = material(&medium, &[hot(0), cold(0)]);
    for round in 0..2 {
        let (mut store, report) = boot(medium, 151 + round);
        assert!(
            !report.lost_sessions.contains(&0),
            "an unknown record version is unavailable, not S-02: {report:?}"
        );
        let loaded = store.load_session(0);
        assert!(
            matches!(loaded, Err(e) if e != StoreError::Lost && e != StoreError::NoSuchSession),
            "load of an unavailable session: {loaded:?}"
        );
        let snapshot = snap(store.medium());
        assert!(store.commit_session::<Seq>(0, b"x", None, None).is_err());
        assert_eq!(snap(store.medium()), snapshot);
        assert_eq!(
            store.table().entries[0].map(|(f, _)| f),
            Some(fp(0)),
            "the row is listed"
        );
        assert_eq!(
            material(store.medium(), &[hot(0), cold(0)]),
            before,
            "boot {round} destroyed or wrote the unavailable session's material"
        );
        assert_session_one_works(&mut store);
        medium = store.into_medium().reboot();
    }
}

fn global_record_of_a_later_version() {
    let later = known_version().wrapping_add(1);
    let mut medium = two_sessions(160);
    replace_top_record(&mut medium, GLOBAL, later, b"a later build's session table");
    for round in 0..2 {
        let before = snap(&medium);
        medium = match start_up(medium, 161 + round) {
            Started::Failed(kept) => kept.medium.reboot(),
            other => panic!("unknown global version: start-up {}", other.describe()),
        };
        assert_eq!(snap(&medium), before, "start-up {round} destroyed or wrote");
    }
}

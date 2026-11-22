//! R7-22 (ii): a medium read error is not a lost record and not an invalid
//! slot. While loading one session's records it makes that session
//! unavailable for this boot; while scanning the key ring or loading the
//! global record it makes the whole node unavailable for this boot. Nothing
//! is destroyed in either case, boot step 3 included. With R7-21: the wipe of
//! an interrupted first format needs "every read succeeded", so a failed
//! read, a failed listing of record ids included, is never taken for an
//! erased slot.
//!
//! Every start-up goes through `start_up` (boot, then first-boot formatting
//! on S-01 or S-02), so the format path is exercised under each read fault.
//! A start-up may fail, or return a store that does nothing; either way the
//! medium must be exactly as it was.

use cairn_store::mem::{MemMedium, ReadFault};
use cairn_store::{Medium, MediumError, SessionStatus, Store, StoreError};

use crate::support::*;

/// A start-up under a read fault changed nothing and released no working
/// store: it failed, or every commit, create and delete of the store it
/// returned was refused without writing. Returns the medium, rebooted (which
/// clears the fault).
fn assert_unavailable(medium: MemMedium, sessions: &[u8], seed: u128, what: &str) -> MemMedium {
    let before = snap(&medium);
    let medium = match start_up(medium, seed) {
        Started::Failed(kept) => kept.medium,
        Started::Booted(mut store, _) | Started::Formatted(mut store) => {
            for s in sessions {
                assert!(
                    store.commit_session::<Seq>(*s, b"x", None, None).is_err(),
                    "{what}: session {s} commits under a read error"
                );
            }
            assert!(
                store
                    .create_session(60, fp(60), SessionStatus::Pending, b"h", b"c", &mut rng(1))
                    .is_err(),
                "{what}: pairing under a read error"
            );
            store.into_medium()
        }
    };
    assert_eq!(
        snap(&medium),
        before,
        "{what}: a read error destroyed or wrote"
    );
    medium.reboot()
}

fn two_sessions(seed: u128) -> MemMedium {
    let mut store = formatted(roomy(), seed);
    populate(&mut store, 0, 2, seed + 1);
    populate(&mut store, 1, 1, seed + 2);
    store.into_medium().reboot()
}

// ------------------------------------------------------------ m1-read-error-is-not-s01

pub fn m1_read_error_is_not_s01() {
    // A session record: that session is unavailable, the others work, and
    // nothing of it is destroyed or written; the next boot loads it.
    for bad in [hot(0), cold(0)] {
        let what = format!("read error on record {bad}");
        let mut medium = two_sessions(400);
        let before = material(&medium, &[hot(0), cold(0)]);
        medium.fail_reads(ReadFault::Record(bad));
        let (mut store, report) =
            Store::boot_keeping(medium, &mut rng(403)).unwrap_or_else(|kept| {
                panic!(
                    "{what}: one session's read error stopped the boot: {:?}",
                    kept.error
                )
            });
        assert!(
            !report.lost_sessions.contains(&0),
            "{what}: a read error is not S-01: {report:?}"
        );
        let loaded = store.load_session(0);
        assert!(
            matches!(loaded, Err(e) if e != StoreError::Lost && e != StoreError::NoSuchSession),
            "{what}: {:?}",
            loaded.map(|(h, c)| (h.len(), c.len()))
        );
        let snapshot = snap(store.medium());
        assert!(store.commit_session::<Seq>(0, b"x", None, None).is_err());
        assert_eq!(
            snap(store.medium()),
            snapshot,
            "{what}: a refused commit wrote"
        );
        assert_eq!(
            store.load_session(1),
            Ok((hot_bytes(1, 1), cold_bytes(1, 0))),
            "{what}"
        );
        store
            .commit_session::<Seq>(1, &hot_bytes(1, 1), None, None)
            .expect("the other session works");
        let medium = store.into_medium().reboot();
        assert_eq!(
            material(&medium, &[hot(0), cold(0)]),
            before,
            "{what}: material changed"
        );
        let (store, report) = boot(medium, 404);
        assert!(report.lost_sessions.is_empty(), "{what}");
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 2), cold_bytes(0, 0))),
            "{what}"
        );
    }

    // The global record, sessions present: the whole node is unavailable
    // and nothing is destroyed; the next boot loads everything.
    let mut medium = two_sessions(410);
    medium.fail_reads(ReadFault::Record(GLOBAL));
    let medium = assert_unavailable(medium, &[0, 1], 412, "global read error");
    let (store, _) = boot(medium, 413);
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );

    // The global record of a node with no session, every session record slot
    // blank: a store that took the read error for "erased" would see R7-21's
    // condition and wipe. Nothing is destroyed, and the next start-up boots
    // the same global record: the same settings, one generation above.
    let mut store = formatted(roomy(), 414);
    let mut table = store.table().clone();
    table.settings = b"settings of a node with no session".to_vec();
    store.commit_table(&table, &mut rng(415)).expect("settings");
    let mut medium = store.into_medium().reboot();
    let generation = top_slot(&medium, GLOBAL).generation;
    assert_eq!(
        record_list(&medium),
        vec![GLOBAL],
        "fixture: no session record"
    );
    medium.fail_reads(ReadFault::Record(GLOBAL));
    let medium = assert_unavailable(medium, &[], 416, "global read error, no session");
    let store = match start_up(medium, 417) {
        Started::Booted(store, _) => store,
        other => panic!("the next start-up: {}", other.describe()),
    };
    assert_eq!(store.table().settings, table.settings);
    assert_eq!(top_slot(store.medium(), GLOBAL).generation, generation + 1);
}

// ------------------------------------------------------------ m1-key-ring-read-error-stops-node-destroys-nothing

/// Sessions 0 and 1, a commit of session 0 stopped after its step 1 (a lower
/// hot slot that boot step 2 would destroy), an invalid slot that step 2
/// would destroy and an unlisted slot that step 3 would destroy.
fn ring_fixture() -> MemMedium {
    let mut store = formatted(roomy(), 420);
    populate(&mut store, 0, 1, 421);
    populate(&mut store, 1, 1, 422);
    let start = store.medium().mutations();
    store.medium_mut().fail_at(start + 1, false);
    assert!(store
        .commit_session::<Seq>(0, &hot_bytes(0, 2), None, None)
        .is_err());
    let mut medium = store.into_medium().reboot();
    assert_eq!(valid_slots_of(&medium, hot(0)).len(), 2, "fixture: G and H");
    medium
        .write_key_slot(&invalid_image(hot(1), 423), None)
        .expect("an invalid slot");
    medium
        .write_key_slot(&slot_image(hot(9), 3, &noise32(424)), None)
        .expect("an unlisted slot");
    medium
}

pub fn m1_key_ring_read_error_stops_node_destroys_nothing() {
    // The unreadable slot is in turn every programmed slot: the global
    // key, the sessions' keys, the lower slot and the invalid slot boot step 2
    // would destroy, and the unlisted slot boot step 3 would destroy.
    let targets: Vec<cairn_store::SlotAddr> = present_slots(&ring_fixture())
        .into_iter()
        .map(|(addr, _)| addr)
        .collect();
    assert!(targets.len() >= 6, "fixture: {} slots", targets.len());
    for at in targets {
        let what = format!("unreadable key slot {at:?}");
        let mut medium = ring_fixture();
        medium.fail_reads(ReadFault::KeySlot(at));
        let medium = assert_unavailable(medium, &[0, 1], 425, &what);
        let (store, report) = boot(medium, 426);
        assert!(report.lost_sessions.is_empty(), "{what}");
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 1), cold_bytes(0, 0))),
            "{what}"
        );
        assert_eq!(
            store.load_session(1),
            Ok((hot_bytes(1, 1), cold_bytes(1, 0))),
            "{what}"
        );
    }
}

// ------------------------------------------------------------ m1-unreadable-slot-is-not-invalid

pub fn m1_unreadable_slot_is_not_invalid() {
    // Session 0's only valid key slot cannot be read at one start-up.
    // Destroying it as invalid would lose the session; it must still be
    // there, and the session must load, at the next boot.
    let mut store = formatted(roomy(), 430);
    populate(&mut store, 0, 2, 431);
    let mut medium = store.into_medium().reboot();
    let (at, top) = valid_slots_of(&medium, hot(0))
        .pop()
        .expect("the session's key");
    let image = slot_image(hot(0), top.generation, &top.key);
    medium.fail_reads(ReadFault::KeySlot(at));
    let medium = assert_unavailable(medium, &[0], 432, "unreadable session key");
    assert!(
        contains(&medium.dump(), &image),
        "an unreadable slot was destroyed as invalid"
    );
    let (store, report) = boot(medium, 433);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );
}

// ------------------------------------------------------------ m1-read-error-blocks-format-recovery

fn format_ring() -> MemMedium {
    MemMedium::new(4, 8)
}

/// A format of a blank medium that loses power at mutation `index`.
fn interrupted_format(index: u64) -> MemMedium {
    let mut medium = format_ring();
    medium.fail_at(index, false);
    match Store::format_keeping(medium, &mut rng(1)) {
        Ok(_) => panic!("format survived a fault at {index}"),
        Err(kept) => {
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            kept.medium.reboot()
        }
    }
}

pub fn m1_read_error_blocks_format_recovery() {
    // A first format interrupted after its key slot: every record slot is
    // blank, so with honest reads R7-21 recovers it (m1_interrupted_format_recovers).
    // Under any failed read the condition "every read succeeded" is false:
    // nothing is destroyed and no new global record is created.
    let fixture = interrupted_format(1);
    assert_eq!(
        valid_slots(&fixture).len(),
        1,
        "fixture: the format's key slot"
    );
    assert!(record_list(&fixture).is_empty(), "fixture: no record slot");
    let key_at = valid_slots(&fixture)[0].0;
    drop(fixture);
    let last = u8::try_from(contact_limit() - 1).expect("u8");
    let faults = [
        ReadFault::Record(GLOBAL),
        ReadFault::Record(hot(0)),
        ReadFault::Record(cold(0)),
        ReadFault::Record(hot(last)),
        ReadFault::Record(cold(last)),
        ReadFault::RecordIds,
        ReadFault::KeySlot(key_at),
    ];
    for fault in faults {
        let what = format!("interrupted format, {fault:?}");
        let mut medium = interrupted_format(1);
        medium.fail_reads(fault);
        let medium = assert_unavailable(medium, &[], 440, &what);
        // Honest reads: the recovery happens now.
        let store = match start_up(medium, 441) {
            Started::Booted(store, _) | Started::Formatted(store) => store,
            Started::Failed(kept) => panic!("{what}: honest start-up: {:?}", kept.error),
        };
        assert_eq!(valid_slots(store.medium()).len(), 1, "{what}");
        assert_eq!(present_slots(store.medium()).len(), 1, "{what}");
        assert_eq!(record_list(store.medium()), vec![GLOBAL], "{what}");
    }

    // A node with no session whose global record cannot be read.
    let mut medium = formatted(roomy(), 442).into_medium().reboot();
    medium.fail_reads(ReadFault::Record(GLOBAL));
    let medium = assert_unavailable(medium, &[], 443, "no session, unreadable global record");
    let (store, _) = boot(medium, 444);
    assert!(store.table().entries.iter().all(Option::is_none));
}

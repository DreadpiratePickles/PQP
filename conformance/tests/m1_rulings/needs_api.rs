//! R7-22 (ii): a medium read error is not a lost record and not an invalid
//! slot. While loading one session's records it makes that session
//! unavailable for this boot; while scanning the key ring or loading the
//! global record it makes the whole node unavailable for this boot. Nothing
//! is destroyed in either case, boot step 3 included.
//!
//! The store's `Medium` trait cannot report a read error today:
//! `read_record` returns `Option<Vec<u8>>`, where `None` means erased or
//! destroyed, and `key_slots` returns a plain `Vec`. A read that failed can
//! only be shown as "erased" or as wrong bytes, and R7-21 makes "erased" the
//! condition for wiping, so a test cannot inject one without inventing
//! production code. The smallest addition that makes these units observable:
//!
//! 1. `Medium::read_record(&self, record_id: u16, slot: RecordSlot)
//!    -> Result<Option<Vec<u8>>, MediumError>` and
//!    `Medium::key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError>`:
//!    a read that could not be finished is `Err(MediumError::Io)`, never
//!    `Ok(None)`.
//! 2. `MemMedium::fail_reads(&mut self, fault: ReadFault)`, with
//!    `ReadFault::Record(u16)` (every read of that record id's two slots
//!    fails) and `ReadFault::KeySlot(SlotAddr)` (the slot at that address
//!    cannot be read, so a read of the ring fails), each cleared by
//!    `MemMedium::reboot`.
//!
//! The bodies below are written against that addition and are compiled out
//! with `#[cfg(any())]` (always false) until it exists; the stubs that are
//! compiled panic, and the root wrappers are `#[ignore]`d. To enable a unit:
//! delete its stub and the `#[cfg(any())]` line above its body.

const NEEDS: &str = "needs API: Medium::read_record and Medium::key_slots returning Result \
                     with MediumError::Io for a failed read, and MemMedium::fail_reads(ReadFault)";

// ------------------------------------------------------------ m1-read-error-is-not-s01

#[cfg(not(any()))]
pub fn m1_read_error_is_not_s01() {
    panic!("{NEEDS}");
}

#[cfg(any())]
pub fn m1_read_error_is_not_s01() {
    use crate::support::*;
    use cairn_store::mem::ReadFault;
    use cairn_store::{Store, StoreError};

    // A session record: that session is unavailable, the others work, and
    // nothing of it is destroyed or written; the next boot loads it.
    for bad in [hot(0), cold(0)] {
        let mut store = formatted(roomy(), 400);
        populate(&mut store, 0, 2, 401);
        populate(&mut store, 1, 1, 402);
        let mut medium = store.into_medium().reboot();
        let before = material(&medium, &[hot(0), cold(0)]);
        medium.fail_reads(ReadFault::Record(bad));
        let (mut store, report) = boot(medium, 403);
        assert!(
            !report.lost_sessions.contains(&0),
            "a read error is not S-01: {report:?}"
        );
        let loaded = store.load_session(0);
        assert!(
            matches!(loaded, Err(e) if e != StoreError::Lost),
            "{loaded:?}"
        );
        let snapshot = snap(store.medium());
        assert!(store.commit_session::<Seq>(0, b"x", None, None).is_err());
        assert_eq!(snap(store.medium()), snapshot);
        assert_eq!(
            store.load_session(1),
            Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
        );
        store
            .commit_session::<Seq>(1, b"other", None, None)
            .expect("the other session works");
        let medium = store.into_medium().reboot();
        assert_eq!(
            material(&medium, &[hot(0), cold(0)]),
            before,
            "material changed"
        );
        let (store, report) = boot(medium, 404);
        assert!(report.lost_sessions.is_empty());
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
        );
    }

    // The global record: the whole node is unavailable and nothing is
    // destroyed; the next boot loads everything.
    let mut store = formatted(roomy(), 410);
    populate(&mut store, 0, 1, 411);
    let mut medium = store.into_medium().reboot();
    let before = snap(&medium);
    medium.fail_reads(ReadFault::Record(GLOBAL));
    let medium = match start_up(medium, 412) {
        Started::Failed(kept) => kept.medium.reboot(),
        other => panic!("global read error: start-up {}", other.describe()),
    };
    assert_eq!(snap(&medium), before);
    let (store, _) = boot(medium, 413);
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 1), cold_bytes(0, 0)))
    );
}

// ------------------------------------------------------------ m1-key-ring-read-error-stops-node-destroys-nothing

#[cfg(not(any()))]
pub fn m1_key_ring_read_error_stops_node_destroys_nothing() {
    panic!("{NEEDS}");
}

#[cfg(any())]
pub fn m1_key_ring_read_error_stops_node_destroys_nothing() {
    use crate::support::*;
    use cairn_store::mem::ReadFault;
    use cairn_store::Store;

    // The unreadable slot is in turn: the global key, a session's key, a
    // lower slot boot step 2 would destroy, an invalid slot boot step 2
    // would destroy, and an unlisted slot boot step 3 would destroy.
    let mut store = formatted(roomy(), 420);
    populate(&mut store, 0, 1, 421);
    populate(&mut store, 1, 1, 422);
    let mut medium = store.into_medium().reboot();
    medium
        .write_key_slot(&[0x42; cairn_store::KEY_SLOT_LEN], None)
        .expect("an invalid slot");
    medium
        .write_key_slot(&slot_image(hot(9), 3, &[0x24; 32]), None)
        .expect("an unlisted slot");
    let targets: Vec<cairn_store::SlotAddr> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .map(|(addr, _)| *addr)
        .collect();
    let fixture_dump = medium.dump();
    drop(medium);
    for at in targets {
        let mut store = formatted(roomy(), 420);
        populate(&mut store, 0, 1, 421);
        populate(&mut store, 1, 1, 422);
        let mut medium = store.into_medium().reboot();
        medium
            .write_key_slot(&[0x42; cairn_store::KEY_SLOT_LEN], None)
            .expect("invalid");
        medium
            .write_key_slot(&slot_image(hot(9), 3, &[0x24; 32]), None)
            .expect("unlisted");
        assert_eq!(medium.dump(), fixture_dump);
        let before = snap(&medium);
        medium.fail_reads(ReadFault::KeySlot(at));
        let medium = match Store::boot_keeping(medium, &mut rng(423)) {
            Err(kept) => kept.medium.reboot(),
            Ok((mut store, _)) => {
                // A store may be returned only if it does nothing.
                for s in 0..2u8 {
                    assert!(store.commit_session::<Seq>(s, b"x", None, None).is_err());
                }
                store.into_medium().reboot()
            }
        };
        assert_eq!(
            snap(&medium),
            before,
            "a key ring read error destroyed or wrote ({at:?})"
        );
        let (store, report) = boot(medium, 424);
        assert!(report.lost_sessions.is_empty());
        assert_eq!(
            store.load_session(0),
            Ok((hot_bytes(0, 1), cold_bytes(0, 0)))
        );
        assert_eq!(
            store.load_session(1),
            Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
        );
    }
}

// ------------------------------------------------------------ m1-unreadable-slot-is-not-invalid

#[cfg(not(any()))]
pub fn m1_unreadable_slot_is_not_invalid() {
    panic!("{NEEDS}");
}

#[cfg(any())]
pub fn m1_unreadable_slot_is_not_invalid() {
    use crate::support::*;
    use cairn_store::mem::ReadFault;
    use cairn_store::Store;

    // Session 0's only valid key slot cannot be read at one boot. Destroying
    // it as invalid would lose the session; it must still be there, and the
    // session must load, at the next boot.
    let mut store = formatted(roomy(), 430);
    populate(&mut store, 0, 2, 431);
    let mut medium = store.into_medium().reboot();
    let (at, top) = valid_slots_of(&medium, hot(0))
        .pop()
        .expect("the session's key");
    let image = slot_image(hot(0), top.generation, &top.key);
    medium.fail_reads(ReadFault::KeySlot(at));
    let medium = match Store::boot_keeping(medium, &mut rng(432)) {
        Err(kept) => kept.medium.reboot(),
        Ok((store, report)) => {
            assert!(!report.lost_sessions.contains(&0), "{report:?}");
            store.into_medium().reboot()
        }
    };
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

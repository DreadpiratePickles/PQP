//! R7-21: no loadable global record. Ruled now: if the global record has no
//! loadable generation, every read succeeded, and every record slot of every
//! hot and cold record id reads as erased or destroyed, every key slot and
//! record slot is destroyed and a new global record is created as at first
//! boot. In every other case the node sends and accepts nothing, shows the
//! error, destroys nothing and tries again at the next boot.
//!
//! The node's start-up is `support::start_up`: boot, then first-boot
//! formatting when boot reports S-01 or S-02. The ruling binds the pair,
//! whichever of the two calls carries the recovery.

use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError};

use crate::support::*;

fn format_ring() -> MemMedium {
    MemMedium::new(4, 8)
}

/// Keys of every complete key-slot program so far.
fn keys_in_log(medium: &MemMedium) -> Vec<[u8; 32]> {
    medium
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteKeySlot {
                bytes,
                complete: true,
                ..
            } => parse_slot(bytes).map(|slot| slot.key),
            _ => None,
        })
        .collect()
}

/// The state of a first boot: an empty table, one valid key slot (the
/// global record's), no record but the global one, none of `old_keys` in the
/// flash image, and a store that works.
fn assert_fresh(store: Store<MemMedium>, old_keys: &[[u8; 32]], what: &str) {
    assert!(
        store.table().entries.iter().all(Option::is_none),
        "{what}: table not empty"
    );
    let valid = valid_slots(store.medium());
    assert_eq!(valid.len(), 1, "{what}: valid slots {valid:?}");
    assert_eq!(valid[0].1.record_id, GLOBAL, "{what}");
    assert_eq!(store.medium().record_ids(), vec![GLOBAL], "{what}");
    let dump = store.medium().dump();
    for key in old_keys {
        assert!(
            !contains(&dump, key),
            "{what}: a key of the interrupted format survived"
        );
    }
    let mut store = store;
    store
        .create_session(0, fp(0), SessionStatus::Paired, b"h", b"c", &mut rng(9))
        .unwrap_or_else(|e| panic!("{what}: create after recovery: {e:?}"));
    let (store, report) = boot(store.into_medium().reboot(), 10);
    assert!(report.lost_sessions.is_empty(), "{what}");
    assert_eq!(
        store.load_session(0),
        Ok((b"h".to_vec(), b"c".to_vec())),
        "{what}"
    );
}

fn store_of(started: Started<MemMedium>, what: &str) -> Store<MemMedium> {
    match started {
        Started::Booted(store, _) | Started::Formatted(store) => store,
        Started::Failed(kept) => panic!("{what}: start-up failed with {:?}", kept.error),
    }
}

/// A format of a blank medium that loses power at mutation `index`.
fn interrupted_format(index: u64, torn: bool) -> MemMedium {
    let mut medium = format_ring();
    medium.fail_at(index, torn);
    match Store::format_keeping(medium, &mut rng(1)) {
        Ok(_) => panic!("format survived a fault at {index}"),
        Err(kept) => {
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            kept.medium.reboot()
        }
    }
}

// ------------------------------------------------------------ m1-interrupted-format-recovers

pub fn m1_interrupted_format_recovers() {
    let total = formatted(format_ring(), 1).medium().mutations();
    assert!(total >= 2, "a format programs a key slot and a record");
    for torn in [false, true] {
        for index in 0..total {
            let what = format!("format fault {index} torn {torn}");
            let medium = interrupted_format(index, torn);
            let old = keys_in_log(&medium);
            assert_fresh(store_of(start_up(medium, 2), &what), &old, &what);

            // A second power loss at every mutation of the recovery itself.
            let recovery = {
                let medium = interrupted_format(index, torn);
                let start = medium.mutations();
                let store = store_of(start_up(medium, 2), &what);
                store.medium().mutations() - start
            };
            for second_torn in [false, true] {
                for second in 0..recovery {
                    let what = format!("{what}, recovery fault {second} torn {second_torn}");
                    let mut medium = interrupted_format(index, torn);
                    let start = medium.mutations();
                    medium.fail_at(start + second, second_torn);
                    let medium = match start_up(medium, 2) {
                        Started::Failed(kept) => kept.medium.reboot(),
                        other => panic!("{what}: the fault was not hit ({})", other.describe()),
                    };
                    let old = keys_in_log(&medium);
                    assert_fresh(store_of(start_up(medium, 3), &what), &old, &what);
                }
            }
        }
    }
}

// ------------------------------------------------------------ m1-global-s01-with-session-keys-destroys-nothing

fn sessions_medium(seed: u128) -> MemMedium {
    let mut store = formatted(roomy(), seed);
    populate(&mut store, 0, 2, seed + 1);
    populate(&mut store, 1, 1, seed + 2);
    store.into_medium().reboot()
}

/// Two start-ups in a row each fail and leave the medium exactly as it was.
fn assert_destroys_nothing(mut medium: MemMedium, what: &str) -> MemMedium {
    for round in 0..2 {
        let before = snap(&medium);
        medium = match start_up(medium, 20 + round) {
            Started::Failed(kept) => kept.medium.reboot(),
            other => panic!("{what}: start-up {round} {}", other.describe()),
        };
        assert_eq!(
            snap(&medium),
            before,
            "{what}: start-up {round} changed the medium"
        );
    }
    medium
}

pub fn m1_global_s01_with_session_keys_destroys_nothing() {
    // No record of the global id.
    let mut medium = sessions_medium(30);
    for slot in [RecordSlot::A, RecordSlot::B] {
        if medium.read_record(GLOBAL, slot).is_some() {
            medium.destroy_record(GLOBAL, slot).expect("damage");
        }
    }
    assert_destroys_nothing(medium, "no global record");

    // No valid key slot of the global id.
    let mut medium = sessions_medium(31);
    while let Some((addr, _)) = valid_slots_of(&medium, GLOBAL).pop() {
        medium.destroy_key_slot(addr).expect("damage");
    }
    assert_destroys_nothing(medium, "no global key");

    // The global record opens and is not a session table (read but not
    // understood: the same default).
    let mut medium = sessions_medium(32);
    let top = top_slot(&medium, GLOBAL);
    for slot in [RecordSlot::A, RecordSlot::B] {
        let opens = medium
            .read_record(GLOBAL, slot)
            .is_some_and(|bytes| frame_open(&bytes, &top.key).is_some());
        if opens {
            let frame = frame_seal(known_version(), GLOBAL, top.generation, &top.key, &[7]);
            medium.write_record(GLOBAL, slot, &frame).expect("garble");
        }
    }
    assert_destroys_nothing(medium, "global S-02");

    // One start-up whose reads of the global record return wrong bytes
    // without an error: nothing is destroyed and the next start-up loads all.
    let mut probe = Probe::new(sessions_medium(33));
    probe.corrupt_reads_of(&[GLOBAL]);
    let before = snap(&probe.inner);
    let probe = match start_up(probe, 34) {
        Started::Failed(kept) => kept.medium.reboot(),
        other => panic!("wrong global reads: start-up {}", other.describe()),
    };
    assert_eq!(snap(&probe.inner), before, "wrong reads destroyed or wrote");
    let (store, report) = match start_up(probe, 35) {
        Started::Booted(store, report) => (store, report),
        other => panic!("honest reads: start-up {}", other.describe()),
    };
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );
    assert_eq!(
        store.load_session(1),
        Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
    );
}

// ------------------------------------------------------------ m1-unreadable-noise-does-not-wipe

fn fill_key_ring(medium: &mut MemMedium, seed: u64) -> usize {
    let mut written = 0;
    loop {
        let mut image: [u8; cairn_store::KEY_SLOT_LEN] =
            noise(seed + written as u64, cairn_store::KEY_SLOT_LEN)
                .try_into()
                .expect("slot");
        image[0] |= 0x01;
        match medium.write_key_slot(&image, None) {
            Ok(_) => written += 1,
            Err(MediumError::NoErasedLocation) => return written,
            Err(other) => panic!("filling the ring: {other:?}"),
        }
    }
}

pub fn m1_unreadable_noise_does_not_wipe() {
    // Every key slot and every record slot holds random bytes.
    let mut medium = format_ring();
    let slots = fill_key_ring(&mut medium, 1000);
    assert_eq!(slots, 4 * 8, "fixture: every key location is programmed");
    let ids = 2 * contact_limit() as u16;
    for id in 0..=ids {
        for (n, slot) in [RecordSlot::A, RecordSlot::B].into_iter().enumerate() {
            let seed = 5000 + 2 * u64::from(id) + n as u64;
            medium
                .write_record(id, slot, &noise(seed, 120))
                .expect("fill");
        }
    }
    assert!(valid_slots(&medium).is_empty());
    assert_destroys_nothing(medium, "noise everywhere");

    // The condition is about every hot and cold record slot: a medium left by
    // an interrupted format plus one non-blank record slot of one session id
    // (first and last session, hot and cold) is not wiped.
    let last = u8::try_from(contact_limit() - 1).expect("u8");
    for id in [hot(0), cold(0), hot(last), cold(last)] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            let mut medium = interrupted_format(1, false);
            assert_eq!(
                valid_slots(&medium).len(),
                1,
                "fixture: the format's key slot"
            );
            medium
                .write_record(id, slot, &noise(u64::from(id), 140))
                .expect("one slot of noise");
            assert_destroys_nothing(medium, &format!("noise in {id}/{slot:?} only"));
        }
    }
}

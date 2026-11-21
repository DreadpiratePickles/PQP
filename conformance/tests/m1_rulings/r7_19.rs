//! R7-19: leftover slots when a session is created.
//!
//! (i) A session is created only at an index the loaded global record does
//! not list; before generation 0 is written, every key slot of its hot id and
//! every record slot of its hot and cold ids is destroyed; if a destroy fails,
//! creation fails and nothing of the new session is written. (ii) Two valid
//! slots of one record and generation with equal keys are one slot. (iii) With
//! different keys the record is lost (S-01), its material following R7-20.

use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, RecordSlot, SessionStatus, Store, StoreError};

use crate::support::*;

// ------------------------------------------------------------ m1-create-only-at-unlisted-index

pub fn m1_create_only_at_unlisted_index() {
    let mut store = formatted(roomy(), 1);
    populate(&mut store, 0, 2, 2);
    let mut r = rng(3);
    store
        .create_session(
            1,
            fp(1),
            SessionStatus::Pending,
            &hot_bytes(1, 0),
            &cold_bytes(1, 0),
            &mut r,
        )
        .expect("create pending");
    store
        .create_session(
            2,
            fp(2),
            SessionStatus::Halted,
            &hot_bytes(2, 0),
            &cold_bytes(2, 0),
            &mut r,
        )
        .expect("create halted");
    populate(&mut store, 3, 1, 4);
    // Session 3 becomes lost: no record of its hot id opens (S-01).
    for slot in [RecordSlot::A, RecordSlot::B] {
        if store.medium().read_record(hot(3), slot).is_some() {
            store
                .medium_mut()
                .destroy_record(hot(3), slot)
                .expect("damage");
        }
    }
    let (mut store, report) = boot(store.into_medium().reboot(), 5);
    assert_eq!(report.lost_sessions, vec![3], "fixture: session 3 is lost");
    let table_before = store.table().clone();

    // Every listed index refuses, whatever the row's status, with a fresh
    // fingerprint and with the row's own one. Nothing reaches the medium.
    let mut r = rng(6);
    for s in 0..4u8 {
        for fingerprint in [fp(100 + s), fp(s)] {
            let before = snap(store.medium());
            let refused = store.create_session(
                s,
                fingerprint,
                SessionStatus::Pending,
                b"replacement hot",
                b"replacement cold",
                &mut r,
            );
            assert_eq!(
                refused,
                Err(StoreError::SessionExists),
                "create at listed index {s}"
            );
            assert_eq!(snap(store.medium()), before, "refusal at {s} wrote");
            assert_eq!(store.table(), &table_before);
        }
    }
    // Control: an unlisted index is accepted.
    store
        .create_session(
            4,
            fp(4),
            SessionStatus::Paired,
            &hot_bytes(4, 0),
            &cold_bytes(4, 0),
            &mut r,
        )
        .expect("create at an unlisted index");

    let (store, report) = boot(store.into_medium().reboot(), 7);
    assert_eq!(report.lost_sessions, vec![3]);
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );
    assert_eq!(
        store.load_session(1),
        Ok((hot_bytes(1, 0), cold_bytes(1, 0)))
    );
    assert_eq!(
        store.load_session(2),
        Ok((hot_bytes(2, 0), cold_bytes(2, 0)))
    );
    assert_eq!(
        store.load_session(4),
        Ok((hot_bytes(4, 0), cold_bytes(4, 0)))
    );
    for s in 0..4usize {
        assert_eq!(
            store.table().entries[s].map(|(f, _)| f),
            table_before.entries[s].map(|(f, _)| f)
        );
    }
}

// ------------------------------------------------------------ m1-create-destroys-stale-slots-first

fn new_hot() -> Vec<u8> {
    b"the re-created session".to_vec()
}

fn new_cold() -> Vec<u8> {
    b"the re-created session's cold state".to_vec()
}

pub fn m1_create_destroys_stale_slots_first() {
    e1_continued();
    stale_material_planted_while_running();
    a_failed_destroy_fails_the_create();
}

/// E1 continued: a create interrupted at each of its mutations, a boot, and a
/// create at the same index: the re-created session loads after a reboot.
fn e1_continued() {
    let clean_len = {
        let mut store = formatted(roomy(), 10);
        let start = store.medium().mutations();
        store
            .create_session(0, fp(0), SessionStatus::Paired, b"h", b"c", &mut rng(11))
            .expect("clean create");
        store.medium().mutations() - start
    };
    assert!(
        clean_len >= 4,
        "a create programs key, cold, hot and the global record"
    );
    for torn in [false, true] {
        for index in 0..clean_len {
            let mut store = formatted(roomy(), 10);
            let start = store.medium().mutations();
            store.medium_mut().fail_at(start + index, torn);
            let failed =
                store.create_session(0, fp(0), SessionStatus::Paired, b"h", b"c", &mut rng(11));
            assert!(failed.is_err(), "fault {index} torn {torn}");
            let (mut store, report) = boot(store.into_medium().reboot(), 12);
            assert!(report.lost_sessions.is_empty(), "{report:?}");
            if store.table().entries[0].is_some() {
                // The listing was durable: the session is the one written.
                assert_eq!(store.load_session(0), Ok((b"h".to_vec(), b"c".to_vec())));
                continue;
            }
            store
                .create_session(
                    0,
                    fp(9),
                    SessionStatus::Paired,
                    &new_hot(),
                    &new_cold(),
                    &mut rng(13),
                )
                .unwrap_or_else(|e| panic!("re-create after fault {index} torn {torn}: {e:?}"));
            let (store, report) = boot(store.into_medium().reboot(), 14);
            assert!(
                report.lost_sessions.is_empty(),
                "re-created session lost after fault {index} torn {torn}: {report:?}"
            );
            assert_eq!(store.load_session(0), Ok((new_hot(), new_cold())));
            assert_eq!(present_images(store.medium(), hot(0)).len(), 1);
        }
    }
}

struct Planted {
    images: Vec<[u8; cairn_store::KEY_SLOT_LEN]>,
    keys: Vec<[u8; 32]>,
    records: Vec<(u16, RecordSlot, Vec<u8>)>,
}

/// Slots and records under session 0's ids that no boot has seen: what a
/// destroy that failed while the node kept running leaves behind.
fn plant<M: Medium>(medium: &mut M) -> Planted {
    let key_a: [u8; 32] = noise(1, 32).try_into().expect("32");
    let key_b: [u8; 32] = noise(2, 32).try_into().expect("32");
    let mut invalid: [u8; cairn_store::KEY_SLOT_LEN] = noise(3, cairn_store::KEY_SLOT_LEN)
        .try_into()
        .expect("slot");
    invalid[..2].copy_from_slice(&hot(0).to_be_bytes());
    assert!(parse_slot(&invalid).is_none());
    let images = vec![
        slot_image(hot(0), 0, &key_a),
        slot_image(hot(0), 7, &key_b),
        invalid,
    ];
    for image in &images {
        medium.write_key_slot(image, None).expect("plant slot");
    }
    let records = vec![
        (
            hot(0),
            RecordSlot::A,
            frame_seal(known_version(), hot(0), 7, &key_b, b"an earlier session"),
        ),
        (hot(0), RecordSlot::B, noise(4, 90)),
        (
            cold(0),
            RecordSlot::A,
            frame_seal(
                known_version(),
                cold(0),
                3,
                &cold_key_of(&key_b),
                b"old cold",
            ),
        ),
    ];
    for (id, slot, bytes) in &records {
        medium
            .write_record(*id, *slot, bytes)
            .expect("plant record");
    }
    Planted {
        images,
        keys: vec![key_a, key_b],
        records,
    }
}

fn stale_material_planted_while_running() {
    let (mut store, _) = boot(formatted(roomy(), 20).into_medium().reboot(), 21);
    let planted = plant(store.medium_mut());
    let addrs: Vec<cairn_store::SlotAddr> = store
        .medium()
        .key_slots()
        .iter()
        .filter(|(_, bytes)| planted.images.contains(bytes))
        .map(|(addr, _)| *addr)
        .collect();
    assert_eq!(addrs.len(), planted.images.len());
    let mark = store.medium().op_log().len();
    store
        .create_session(
            0,
            fp(0),
            SessionStatus::Paired,
            &new_hot(),
            &new_cold(),
            &mut rng(22),
        )
        .expect("create over stale material");

    // Nothing planted is left, before any boot could have cleaned it.
    let dump = store.medium().dump();
    for image in &planted.images {
        assert!(
            !contains(&dump, image),
            "a stale key slot survived the create"
        );
    }
    for key in &planted.keys {
        assert!(!contains(&dump, key), "a stale key survived the create");
    }
    for (_, _, bytes) in &planted.records {
        assert!(
            !contains(&dump, bytes),
            "a stale record survived the create"
        );
    }

    // Order: every planted slot and record slot is destroyed before the first
    // program of the new session.
    let ops = &store.medium().op_log()[mark..];
    let first_write = ops
        .iter()
        .position(|op| match op {
            MemOp::WriteKeySlot { bytes, .. } => claimed_id(bytes) == hot(0),
            MemOp::WriteRecord { record_id, .. } => *record_id == hot(0) || *record_id == cold(0),
            _ => false,
        })
        .expect("the create programs the session");
    for addr in &addrs {
        let destroyed = ops[..first_write].iter().any(
            |op| matches!(op, MemOp::DestroyKeySlot { addr: at, complete: true } if at == addr),
        );
        assert!(
            destroyed,
            "stale slot at {addr:?} not destroyed before generation 0"
        );
    }
    for (id, slot, _) in &planted.records {
        let destroyed = ops[..first_write].iter().any(|op| {
            matches!(op, MemOp::DestroyRecord { record_id, slot: s, complete: true }
                if record_id == id && s == slot)
        });
        assert!(
            destroyed,
            "stale record {id}/{slot:?} not destroyed before generation 0"
        );
    }

    let (store, report) = boot(store.into_medium().reboot(), 23);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0), Ok((new_hot(), new_cold())));
}

fn a_failed_destroy_fails_the_create() {
    for after_write in [false, true] {
        let mut store = formatted(roomy(), 30);
        populate(&mut store, 1, 1, 31);
        let (mut store, _) = boot(Probe::new(store.into_medium().reboot()), 32);
        plant(&mut store.medium_mut().inner);
        let calls = store.medium().calls();
        let mark = store.medium().inner.op_log().len();
        store.medium_mut().io_at(calls, after_write);
        let failed = store.create_session(
            0,
            fp(0),
            SessionStatus::Paired,
            &new_hot(),
            &new_cold(),
            &mut rng(33),
        );
        assert!(
            matches!(
                store.medium().failed,
                Some(Call::DestroyKey(_) | Call::DestroyRecord(_))
            ),
            "fixture: the first mutation of the create is a destroy, got {:?}",
            store.medium().failed
        );
        assert!(failed.is_err(), "a create whose destroy failed succeeded");
        assert!(store.table().entries[0].is_none());
        let wrote_session = store.medium().inner.op_log()[mark..]
            .iter()
            .any(|op| match op {
                MemOp::WriteKeySlot { bytes, .. } => claimed_id(bytes) == hot(0),
                MemOp::WriteRecord { record_id, .. } => {
                    *record_id == hot(0) || *record_id == cold(0)
                }
                _ => false,
            });
        assert!(!wrote_session, "something of the new session was written");
        let (store, report) = boot(store.into_medium().reboot(), 34);
        assert!(store.table().entries[0].is_none());
        assert!(report.lost_sessions.is_empty());
        assert_eq!(
            store.load_session(1),
            Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
        );
    }
}

// ------------------------------------------------------------ m1-new-session-ratchet-rooted-on-fresh-key

fn only_32_byte_draw(log: &DrawLog) -> Vec<u8> {
    let draws: Vec<Vec<u8>> = log
        .borrow()
        .iter()
        .filter(|d| d.len() == key_width())
        .cloned()
        .collect();
    assert_eq!(draws.len(), 1, "a reseeding commit draws 32 bytes once");
    draws[0].clone()
}

pub fn m1_new_session_ratchet_rooted_on_fresh_key() {
    // E2b: a deleted session's wrapping key survives in the ring.
    let mut store = formatted(roomy(), 40);
    populate(&mut store, 0, 5, 41);
    let stale = top_slot(store.medium(), hot(0));
    assert_eq!(stale.generation, 5);
    store.delete_session(0, &mut rng(42)).expect("delete");
    let (mut store, _) = boot(store.into_medium().reboot(), 43);
    store
        .medium_mut()
        .write_key_slot(&slot_image(hot(0), stale.generation, &stale.key), None)
        .expect("the stale key slot is back");

    let (mut create_rng, create_log) = recording(44);
    let mark = store.medium().op_log().len();
    store
        .create_session(
            0,
            fp(9),
            SessionStatus::Paired,
            &new_hot(),
            &new_cold(),
            &mut create_rng,
        )
        .expect("create");
    let wk0 = store.medium().op_log()[mark..]
        .iter()
        .find_map(|op| match op {
            MemOp::WriteKeySlot {
                bytes,
                complete: true,
                ..
            } => parse_slot(bytes).filter(|s| s.record_id == hot(0) && s.generation == 0),
            _ => None,
        })
        .expect("the create programs generation 0")
        .key;
    assert!(
        create_log.borrow().iter().any(|draw| draw[..] == wk0[..]),
        "wk_0 is not a value the RNG drew at creation"
    );
    assert_ne!(wk0, stale.key);
    // The cold record written with generation 0 is under Expand(wk_0, cold).
    let cold_opens = records_of(store.medium(), cold(0))
        .iter()
        .flatten()
        .any(|frame| frame_open(frame, &cold_key_of(&wk0)) == Some(new_cold()));
    assert!(cold_opens, "no cold record opens under Expand(wk_0, cold)");

    let mut expected = wk0;
    for step in 1..=2u8 {
        let (mut reseed, log) = recording(50 + u128::from(step));
        store
            .commit_session(0, &hot_bytes(0, step), None, Some(&mut reseed))
            .expect("reseeding commit");
        expected = next_reseeded(&expected, &only_32_byte_draw(&log));
        let slots = valid_slots_of(store.medium(), hot(0));
        assert_eq!(
            slots.iter().map(|(_, s)| s.clone()).collect::<Vec<_>>(),
            vec![Slot {
                record_id: hot(0),
                generation: u64::from(step),
                key: expected
            }],
            "after reseeding commit {step}"
        );
    }
    let (store, report) = boot(store.into_medium().reboot(), 55);
    assert!(report.lost_sessions.is_empty());
    let after: Vec<Slot> = valid_slots_of(store.medium(), hot(0))
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    assert_eq!(
        after,
        vec![Slot {
            record_id: hot(0),
            generation: 3,
            key: next_ordinary(&expected)
        }],
        "the boot commit is not rooted on the session's own ratchet"
    );
    assert_eq!(store.load_session(0), Ok((hot_bytes(0, 2), new_cold())));
    assert!(!contains(&store.medium().dump(), &stale.key));
}

// ------------------------------------------------------------ m1-identical-duplicate-slot-is-one

pub fn m1_identical_duplicate_slot_is_one() {
    planted_duplicates();
    duplicates_left_by_reclaim();
}

fn planted_duplicates() {
    let mut store = formatted(roomy(), 60);
    populate(&mut store, 0, 2, 61);
    populate(&mut store, 1, 1, 62);
    let mut medium = store.into_medium().reboot();
    for record_id in [hot(0), GLOBAL] {
        let (addr, top) = valid_slots_of(&medium, record_id).pop().expect("top");
        medium
            .write_key_slot(&slot_image(record_id, top.generation, &top.key), Some(addr))
            .expect("copy in another sector");
        assert_eq!(valid_slots_of(&medium, record_id).len(), 2);
    }
    let hot_top = top_slot(&medium, hot(0));
    let global_top = top_slot(&medium, GLOBAL);
    let (store, report) = boot(medium, 63);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );
    let hot_after: Vec<Slot> = valid_slots_of(store.medium(), hot(0))
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    assert_eq!(
        hot_after,
        vec![Slot {
            record_id: hot(0),
            generation: hot_top.generation + 1,
            key: next_ordinary(&hot_top.key)
        }]
    );
    let global_after = valid_slots_of(store.medium(), GLOBAL);
    assert_eq!(global_after.len(), 1);
    assert_eq!(global_after[0].1.generation, global_top.generation + 1);
    let dump = store.medium().dump();
    assert!(
        !contains(&dump, &hot_top.key),
        "a copy of the superseded hot key survived"
    );
    assert!(
        !contains(&dump, &global_top.key),
        "a copy of the superseded global key survived"
    );
    let (store, report) = boot(store.into_medium().reboot(), 64);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.load_session(1),
        Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
    );
}

/// The script of the reclaim run on a small ring: sessions 0 and 1 created
/// (round 0), then committed in turn for eight rounds. Returns where it
/// stopped, `(round, session)`, if a fault stopped it.
fn reclaim_script(medium: MemMedium, fault: Option<(u64, bool)>) -> (Option<(u8, u8)>, MemMedium) {
    let mut store = Store::format_keeping(medium, &mut rng(70)).expect("format");
    if let Some((index, torn)) = fault {
        let start = store.medium().mutations();
        store.medium_mut().fail_at(start + index, torn);
    }
    for s in 0..2u8 {
        let created = store.create_session(
            s,
            fp(s),
            SessionStatus::Paired,
            &hot_bytes(s, 0),
            &cold_bytes(s, 0),
            &mut rng(71 + u128::from(s)),
        );
        if created.is_err() {
            return (Some((0, s)), store.into_medium());
        }
    }
    for round in 1..=8u8 {
        for s in 0..2u8 {
            if store
                .commit_session::<Seq>(s, &hot_bytes(s, round), None, None)
                .is_err()
            {
                return (Some((round, s)), store.into_medium());
            }
        }
    }
    (None, store.into_medium())
}

/// A ring where an interrupted reclaim (§8 case b: copy, then erase) leaves
/// two valid copies of one slot, and the ring never runs out of room.
fn small_ring() -> MemMedium {
    MemMedium::new(3, 3)
}

fn duplicates_left_by_reclaim() {
    let (none, clean) = reclaim_script(small_ring(), None);
    assert!(none.is_none(), "the clean script runs");
    let reclaims = clean
        .op_log()
        .iter()
        .filter(|op| matches!(op, MemOp::EraseSector { .. }))
        .count();
    assert!(reclaims > 0, "fixture: the script reclaims sectors");
    let total = clean.mutations() - {
        let store = Store::format_keeping(small_ring(), &mut rng(70)).expect("format");
        store.medium().mutations()
    };
    let mut duplicates_seen = 0;
    for torn in [false, true] {
        for index in 0..total {
            let what = format!("fault {index} torn {torn}");
            let (stop, medium) = reclaim_script(small_ring(), Some((index, torn)));
            let (round, failing) = stop.expect("the fault stops the script");
            let medium = medium.reboot();
            let slots = valid_slots(&medium);
            let has_duplicate = slots
                .iter()
                .enumerate()
                .any(|(i, (_, a))| slots.iter().skip(i + 1).any(|(_, b)| a == b));
            duplicates_seen += usize::from(has_duplicate);
            let (store, report) = Store::boot_keeping(medium, &mut rng(72))
                .unwrap_or_else(|kept| panic!("{what}: boot: {:?}", kept.error));
            assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
            for s in 0..2u8 {
                let done = if s < failing {
                    round
                } else {
                    round.wrapping_sub(1)
                };
                if store.table().entries[usize::from(s)].is_none() {
                    assert!(round == 0 && s >= failing, "{what}: session {s} vanished");
                    continue;
                }
                let (hot_now, _) = store.load_session(s).expect("loads");
                let intended = s == failing && hot_now == hot_bytes(s, round);
                assert!(
                    hot_now == hot_bytes(s, done) || intended,
                    "{what}: session {s} is neither its last completed nor its intended state"
                );
            }
        }
    }
    assert!(
        duplicates_seen > 0,
        "fixture: no fault point left two identical valid slots"
    );
}

// ------------------------------------------------------------ m1-conflicting-keys-same-generation-is-s01

pub fn m1_conflicting_keys_same_generation_is_s01() {
    hot_record_with_two_keys();
    global_record_with_two_keys();
}

fn hot_record_with_two_keys() {
    let mut store = formatted(roomy(), 80);
    populate(&mut store, 0, 2, 81);
    populate(&mut store, 1, 1, 82);
    let mut medium = store.into_medium().reboot();
    let top = top_slot(&medium, hot(0));
    let other: [u8; 32] = noise(83, 32).try_into().expect("32");
    let image = slot_image(hot(0), top.generation, &other);
    medium.write_key_slot(&image, None).expect("plant");
    let before = material(&medium, &[hot(0), cold(0)]);

    let (store, report) = boot(medium, 84);
    assert!(
        report.lost_sessions.contains(&0),
        "two different keys for one generation must be S-01: {report:?}"
    );
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(
        store.load_session(1),
        Ok((hot_bytes(1, 1), cold_bytes(1, 0)))
    );
    // R7-20: nothing of the lost session is destroyed or written.
    assert_eq!(material(store.medium(), &[hot(0), cold(0)]), before);

    // Nothing was recorded either: once the conflict is gone (a corrected
    // build, a repaired ring), the next boot opens the session again.
    let mut medium = store.into_medium().reboot();
    let at = medium
        .key_slots()
        .iter()
        .find(|(_, bytes)| *bytes == image)
        .map(|(addr, _)| *addr)
        .expect("the planted slot is still there");
    medium.destroy_key_slot(at).expect("remove the conflict");
    let (store, report) = boot(medium, 85);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 2), cold_bytes(0, 0)))
    );
}

fn global_record_with_two_keys() {
    let mut store = formatted(roomy(), 90);
    populate(&mut store, 0, 1, 91);
    let mut medium = store.into_medium().reboot();
    let top = top_slot(&medium, GLOBAL);
    let other: [u8; 32] = noise(92, 32).try_into().expect("32");
    let image = slot_image(GLOBAL, top.generation, &other);
    medium.write_key_slot(&image, None).expect("plant");
    for attempt in 0..2 {
        let before = snap(&medium);
        medium = match start_up(medium, 93 + attempt) {
            Started::Failed(kept) => kept.medium.reboot(),
            other => panic!(
                "a global record with two keys for one generation is S-01, start-up {}",
                other.describe()
            ),
        };
        assert_eq!(
            snap(&medium),
            before,
            "start-up destroyed or wrote something"
        );
    }
    let at = medium
        .key_slots()
        .iter()
        .find(|(_, bytes)| *bytes == image)
        .map(|(addr, _)| *addr)
        .expect("planted slot");
    medium.destroy_key_slot(at).expect("remove the conflict");
    let (store, report) = boot(medium, 96);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.load_session(0),
        Ok((hot_bytes(0, 1), cold_bytes(0, 0)))
    );
}

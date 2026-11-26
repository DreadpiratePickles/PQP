//! Probes of the U7 store review (`stages/03_verify/output/u7_store_review.md`).
//!
//! Written by the reviewing AI session, which did not write the store. Each
//! probe passes on the code as reviewed: it pins down today's behaviour so the
//! verdict does not depend on reading alone. A probe that records a gap says
//! so; it is not a statement that the behaviour is wanted. A fix that changes
//! the behaviour replaces the probe with the test named in the verdict.
#![cfg(feature = "test-util")]
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::MemMedium;
use cairn_store::record::open_record;
use cairn_store::{BootReport, Medium, RecordSlot, SessionStatus, Store, StoreError, KEY_SLOT_LEN};

use common::{entropy, fp, SeqEntropy};

/// §8 key ratchet, ordinary step: `Expand(wk_g, "cairn/v1/store/next", 32)`.
const LABEL_NEXT: &[u8] = b"cairn/v1/store/next";
/// Session 0's hot record id (2s+1).
const HOT0: u16 = 1;

fn fresh() -> Store<MemMedium> {
    Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format")
}

fn boot(medium: MemMedium, seed: u128) -> (Store<MemMedium>, BootReport) {
    match Store::boot_keeping(medium.reboot(), &mut entropy(seed)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

/// The programmed bytes of the valid slot of `record_id` at `generation`.
fn slot_bytes<M: Medium>(
    medium: &M,
    record_id: u16,
    generation: u64,
) -> Option<[u8; KEY_SLOT_LEN]> {
    medium
        .key_slots()
        .expect("ring")
        .iter()
        .find(|(_, bytes)| {
            decode_slot(bytes)
                .is_some_and(|slot| slot.record_id == record_id && slot.generation == generation)
        })
        .map(|(_, bytes)| *bytes)
}

/// Generations of the valid key slots of `record_id`, highest first.
fn valid_generations<M: Medium>(medium: &M, record_id: u16) -> Vec<u64> {
    let mut out: Vec<u64> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .map(|slot| slot.generation)
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

// Probe `u7_p1` (another version below the loaded generation blocked the
// session) is replaced by `u7_fixes.rs`
// `u7_s1_another_version_below_the_loaded_generation_does_not_block_it`
// (ruling U7-S1 a of 2026-11-26).

// Probe `u7_p2` (one misread boot destroyed a listed session's only key) is
// replaced by `u7_fixes.rs`
// `u7_s3_a_misread_only_key_survives_boot_step_3_and_loads_at_the_next_boot`
// (ruling U7-S3 of 2026-11-26).

/// Session 0 at generation 3 with no cold change since creation. Returns the
/// medium, the frame of generation 1 and the key slot of generation 1, both
/// saved while they were live (what a partial dump taken then holds).
fn three_commits() -> (MemMedium, Vec<u8>, [u8; KEY_SLOT_LEN]) {
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .unwrap();
    let old_frame = store
        .medium()
        .read_record(HOT0, RecordSlot::B)
        .unwrap()
        .expect("generation 1 is in slot B");
    let old_slot = slot_bytes(store.medium(), HOT0, 1).expect("slot 1");
    store
        .commit_session::<SeqEntropy>(0, b"h2", None, None)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h3", None, None)
        .unwrap();
    let medium = store.into_medium();
    assert_eq!(valid_generations(&medium, HOT0), vec![3]);
    (medium, old_frame, old_slot)
}

/// Question 5, same-slot rollback without the key. An older frame written
/// back opens under no key: in the slot that does not hold the loaded
/// generation it is ignored; over the loaded generation the session is lost
/// and nothing of it is delivered.
#[test]
fn u7_p3_an_old_record_without_its_key_is_ignored_or_loses_the_session() {
    let (mut medium, old_frame, _) = three_commits();
    medium
        .write_record(HOT0, RecordSlot::A, &old_frame)
        .unwrap();
    let (store, report) = boot(medium, 40);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap().0, b"h3");

    let (mut medium, old_frame, _) = three_commits();
    medium
        .write_record(HOT0, RecordSlot::B, &old_frame)
        .unwrap();
    let (store, report) = boot(medium, 41);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
}

/// Question 5, partial rollback (P7). Writing back one 50-byte key slot and
/// one record frame, both saved earlier, over the current record rolls the
/// session back to generation 1. Boot reports nothing; it moves the ratchet
/// past the highest key (generation 4), so no generation is sealed twice,
/// but the state the caller loads is the old one. No whole-image copy is
/// needed. Generation numbers alone cannot tell this apart from a double
/// power loss, which also leaves the loaded generation two below the highest
/// valid key.
#[test]
fn u7_p4_an_old_key_slot_and_record_written_back_roll_the_session_back() {
    let (mut medium, old_frame, old_slot) = three_commits();
    medium.write_key_slot(&old_slot, None).unwrap();
    medium
        .write_record(HOT0, RecordSlot::B, &old_frame)
        .unwrap();
    let (store, report) = boot(medium, 50);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"h1".to_vec(), b"c0".to_vec())
    );
    assert_eq!(valid_generations(store.medium(), HOT0), vec![4]);
}

/// Question 5 (authenticated rejection, F9). The slot check is a plain
/// SHA-256 prefix, so anyone who can program the ring can write a valid slot.
/// A slot of a higher generation under a chosen key becomes `wk_H`, and the
/// hot record's boot commit (ordinary step, no reseed) is sealed under
/// `Expand(chosen key, "cairn/v1/store/next")`. On raw flash this gives a
/// writer nothing a reader of the ring does not already have; it shows that
/// slot validity is not evidence of who wrote a slot, so no rollback check can
/// rest on it.
#[test]
fn u7_p5_a_written_slot_of_a_higher_generation_chooses_the_next_hot_key() {
    let mut rng = entropy(6);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .unwrap();
    let mut medium = store.into_medium();
    let chosen = [0x42u8; 32];
    medium
        .write_key_slot(&encode_slot(HOT0, 9, &SecretBytes::new(chosen)), None)
        .unwrap();
    let (store, report) = boot(medium, 60);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap().0, b"h1");
    let mut next = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(chosen), LABEL_NEXT, &mut next).expect("expand");
    // Generation 1 loaded from slot B, so the boot commit wrote slot A.
    let written = store
        .medium()
        .read_record(HOT0, RecordSlot::A)
        .unwrap()
        .expect("boot commit");
    let opened =
        open_record(&written, &SecretBytes::new(next)).expect("opens under the chosen key");
    assert_eq!((opened.record_id, opened.generation), (HOT0, 10));
}

/// Question 3 (corrupted counter). The unauthenticated header of the cold slot
/// the loaded hot record does not name is read at boot to continue the cold
/// counter (M1-F9). A header claiming generation 2^64 - 1 makes every later
/// cold change a refusal, at this boot and every later one, while the session
/// is reported neither lost nor unavailable. Fail-closed, and a silent stall:
/// no write can repair the slot, because only a cold write would.
#[test]
fn u7_p6_a_forged_cold_header_refuses_cold_changes_at_every_boot() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    let mut medium = store.into_medium();
    let mut forged = vec![0x01u8];
    forged.extend_from_slice(&2u16.to_be_bytes());
    forged.extend_from_slice(&u64::MAX.to_be_bytes());
    forged.extend_from_slice(&[0u8; 20]);
    medium.write_record(2, RecordSlot::B, &forged).unwrap();
    for round in 0..3u128 {
        let (mut store, report) = boot(medium, 70 + round);
        assert!(report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty());
        assert_eq!(
            store.commit_session::<SeqEntropy>(0, b"h", Some(b"c-new"), None),
            Err(StoreError::Parse),
            "round {round}"
        );
        assert_eq!(store.poisoned(), None);
        store
            .commit_session::<SeqEntropy>(0, b"h", None, None)
            .unwrap();
        medium = store.into_medium();
    }
}

/// Question 3 (full storage). A ring filled by a slot that only boot step 3
/// would remove (one unlisted slot on a ring of two sectors of one slot)
/// fails the global record's boot commit (S-04 for the whole node, R7-22 i)
/// at every boot, and changes nothing. Boot step 3 runs after the boot
/// commits, so it never frees the room: the refusal lasts until the medium
/// is changed from outside. `store.rs`
/// `boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged`
/// shows one boot; this shows the next ones.
#[test]
fn u7_p7_a_ring_full_of_unlisted_slots_fails_every_boot() {
    let store = Store::format_keeping(MemMedium::new(2, 1), &mut entropy(9)).expect("format");
    let mut medium = store.into_medium();
    medium
        .write_key_slot(&encode_slot(99, 1, &SecretBytes::new([0x44; 32])), None)
        .unwrap();
    let before = medium.dump();
    for round in 0..3u128 {
        let kept = match Store::boot_keeping(medium.reboot(), &mut entropy(90 + round)) {
            Ok(_) => panic!("round {round}: boot succeeded"),
            Err(kept) => kept,
        };
        assert_eq!(kept.error, StoreError::BootCommit, "round {round}");
        assert_eq!(kept.medium.dump(), before, "round {round}");
        medium = kept.medium;
    }
}

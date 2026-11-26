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

use cairn_primitives::{aead, hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::MemMedium;
use cairn_store::record::open_record;
use cairn_store::{
    BootReport, Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError,
    KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

/// §8: `AAD = "cairn/v1/store/record" || version || record_id || generation`.
const LABEL_RECORD: &[u8] = b"cairn/v1/store/record";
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

/// A state-record frame laid out as §8 gives it, with any `version` byte.
fn frame(version: u8, record_id: u16, generation: u64, key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let mut header = vec![version];
    header.extend_from_slice(&record_id.to_be_bytes());
    header.extend_from_slice(&generation.to_be_bytes());
    let mut aad = LABEL_RECORD.to_vec();
    aad.extend_from_slice(&header);
    let sealed = aead::try_seal(&SecretBytes::new(*key), &[0u8; 12], &aad, plain).expect("seal");
    header.extend_from_slice(&sealed);
    header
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

fn key_of(bytes: &[u8; KEY_SLOT_LEN]) -> [u8; 32] {
    *decode_slot(bytes).expect("valid slot").key.expose()
}

/// Session 0 committed to generation 2 with power lost on step 4 (the destroy
/// of generation 1): slots 1 and 2 are both valid, record slot A holds
/// generation 2 and record slot B generation 1. Session 1 is in service.
fn interrupted_destroy() -> MemMedium {
    let mut rng = entropy(3);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .unwrap();
    let n = store.medium().mutations();
    // Key program (n), hot record (n + 1), destroy of generation 1 (n + 2).
    store.medium_mut().fail_at(n + 2, false);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"h2", None, None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let medium = store.into_medium().reboot();
    assert_eq!(valid_generations(&medium, HOT0), vec![2, 1]);
    medium
}

/// Question 4 (versioning). A frame of another `version` byte that opens
/// under a still-valid lower key makes the session unavailable, although its
/// highest generation opens as version 1 and loads in the control run. A
/// lower (older) version byte is treated exactly like a later one. This is the
/// shape a format migration interrupted before step 4 leaves if the next build
/// keeps the same rule: the session stays out of service at every boot.
#[test]
fn u7_p1_a_lower_generation_of_another_version_blocks_a_loadable_session() {
    // Control: the same medium untouched boots and loads generation 2.
    let (store, report) = boot(interrupted_destroy(), 10);
    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h2");

    let mut medium = interrupted_destroy();
    let wk1 = key_of(&slot_bytes(&medium, HOT0, 1).expect("slot 1"));
    medium
        .write_record(
            HOT0,
            RecordSlot::B,
            &frame(0x00, HOT0, 1, &wk1, b"older layout"),
        )
        .unwrap();
    for round in 0..2u128 {
        let (store, report) = boot(medium, 20 + round);
        assert_eq!(
            report.unavailable_sessions,
            vec![0],
            "round {round}: {report:?}"
        );
        assert!(report.lost_sessions.is_empty());
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        medium = store.into_medium();
    }
}

/// The in-memory medium with one silent misread: every read of the key ring
/// returns byte 1 of each slot that claims record 1 with 0x40 set, so the
/// slot claims record 65 (the hot id of session 32, unlisted) and fails its
/// check. Every other call is passed through unchanged. The R7-21 re-review
/// names reads that return wrong bytes without an error as a real case.
struct Misread {
    inner: MemMedium,
}

impl Medium for Misread {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        let mut slots = self.inner.key_slots()?;
        for (_, bytes) in &mut slots {
            if bytes[0] == 0 && bytes[1] == 1 {
                bytes[1] |= 0x40;
            }
        }
        Ok(slots)
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// Questions 3 and 6 (R7-20 reversibility). One boot whose ring reads return
/// two wrong bytes in session 0's only key slot finds session 0 lost (right)
/// and then destroys that slot in boot step 3, because the slot's claimed
/// record id, which nothing authenticates, names an unlisted record. The next
/// clean boot cannot load session 0 again: the material R7-20 keeps "so that
/// the next start-up can still open the conversation" is gone after one bad
/// read.
#[test]
fn u7_p2_one_misread_boot_destroys_a_listed_sessions_only_key() {
    let medium = interrupted_destroy();
    let (store, report) = boot(medium, 30);
    assert!(report.lost_sessions.is_empty());
    let medium = store.into_medium().reboot();
    assert_eq!(valid_generations(&medium, HOT0), vec![3]);

    let misread = Misread { inner: medium };
    let (store, report) = match Store::boot_keeping(misread, &mut entropy(31)) {
        Ok(pair) => pair,
        Err(kept) => panic!("misread boot failed: {:?}", kept.error),
    };
    assert_eq!(report.lost_sessions, vec![0], "{report:?}");
    assert!(report.destroyed_unlisted.contains(&65), "{report:?}");
    let medium = store.into_medium().inner;
    assert!(valid_generations(&medium, HOT0).is_empty());

    let (store, report) = boot(medium, 32);
    assert_eq!(report.lost_sessions, vec![0], "{report:?}");
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(store.load_session(1).unwrap().0, b"s1");
}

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

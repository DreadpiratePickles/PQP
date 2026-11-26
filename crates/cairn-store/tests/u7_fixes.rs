//! Tests of the fixes for the U7 store review
//! (`stages/03_verify/output/u7_store_review.md`) under the rulings of
//! 2026-11-26 in `stages/00_design/output/decisions.md` ("Rulings on the
//! fresh store review (U7)"). Each test names the finding it covers; where a
//! test replaces a probe of `u7_review_probes.rs`, it says which.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{aead, SecretBytes};
use cairn_store::keyring::decode_slot;
use cairn_store::mem::MemMedium;
use cairn_store::record::seal_record;
use cairn_store::{
    BootReport, Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError,
    KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

/// §8: `AAD = "cairn/v1/store/record" || version || record_id || generation`.
const LABEL_RECORD: &[u8] = b"cairn/v1/store/record";
/// The global record's id.
const GLOBAL: u16 = 0;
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

/// Every non-destroyed key slot and every record slot of session 0.
fn session_0_material(medium: &MemMedium) -> (Vec<[u8; KEY_SLOT_LEN]>, Vec<Option<Vec<u8>>>) {
    let mut slots: Vec<[u8; KEY_SLOT_LEN]> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter(|(_, bytes)| {
            bytes.iter().any(|byte| *byte != 0)
                && matches!(u16::from_be_bytes([bytes[0], bytes[1]]), 1 | 2)
        })
        .map(|(_, bytes)| *bytes)
        .collect();
    slots.sort_unstable();
    let mut records = Vec::new();
    for id in [1u16, 2] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            records.push(medium.read_record(id, slot).expect("record"));
        }
    }
    (slots, records)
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

// ------------------------------------------------------------------ U7-S1

/// U7-S1 (ruling 1 a), replaces probe `u7_p1`. A record slot that does not
/// hold the generation boot loads, and that opens under a still-valid lower
/// key as another `version` (here an older one, 0x00), does not stall the
/// session: its highest valid generation opens, so it loads, at this boot and
/// the next. This is what a migration interrupted before its step 4 leaves.
#[test]
fn u7_s1_another_version_below_the_loaded_generation_does_not_block_it() {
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
        let (mut store, report) = boot(medium, 20 + round);
        assert!(
            report.unavailable_sessions.is_empty(),
            "round {round}: {report:?}"
        );
        assert!(report.lost_sessions.is_empty(), "round {round}");
        assert_eq!(store.load_session(0).unwrap().0, b"h2", "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        store
            .commit_session::<SeqEntropy>(1, b"s1", None, None)
            .unwrap();
        medium = store.into_medium();
    }
}

/// U7-S1 (ruling 1 a). The highest valid generation opens only as another
/// `version`, while a lower generation still opens as this build's: the
/// session is unavailable, nothing of it is written or destroyed, the same at
/// the next boot. Loading the lower generation would roll the later build's
/// record back and commit over it (R7-20).
#[test]
fn u7_s1_another_version_at_the_highest_generation_is_unavailable_and_kept() {
    let mut medium = interrupted_destroy();
    let wk2 = key_of(&slot_bytes(&medium, HOT0, 2).expect("slot 2"));
    medium
        .write_record(
            HOT0,
            RecordSlot::A,
            &frame(0x02, HOT0, 2, &wk2, b"later layout"),
        )
        .unwrap();
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (store, report) = boot(medium, 30 + round);
        assert_eq!(report.unavailable_sessions, vec![0], "round {round}");
        assert!(report.lost_sessions.is_empty(), "round {round}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        medium = store.into_medium();
    }
}

/// The hot envelope of session 0's only generation, sealed as this build's
/// frame (`version` 0x01) but with an inner version byte of 0x02.
fn hot_of_an_unknown_inner_version() -> MemMedium {
    let mut rng = entropy(4);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    let mut medium = store.into_medium().reboot();
    let wk0 = SecretBytes::new(key_of(&slot_bytes(&medium, HOT0, 0).expect("slot 0")));
    // Crate README, hot record: version, cold slot, cold generation, cold
    // key, hot length, hot bytes. Only the version byte is unknown.
    let mut plain = vec![0x02u8, 0];
    plain.extend_from_slice(&0u64.to_be_bytes());
    plain.extend_from_slice(&[0x5c; 32]);
    plain.extend_from_slice(&2u32.to_be_bytes());
    plain.extend_from_slice(b"h0");
    let sealed = seal_record(HOT0, 0, &wk0, &plain).expect("seal");
    medium.write_record(HOT0, RecordSlot::A, &sealed).unwrap();
    medium
}

/// U7-S1 (ruling 1 a; verdict test 2, `u7-inner-version-unknown-is-unavailable`).
/// A hot record that opens but whose inner version byte this build does not
/// know makes the session unavailable, not lost (S-02): nothing destroyed,
/// the same at the next boot, the other session in service.
#[test]
fn u7_s1_a_hot_record_of_an_unknown_inner_version_is_unavailable() {
    let mut medium = hot_of_an_unknown_inner_version();
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (mut store, report) = boot(medium, 40 + round);
        assert!(report.lost_sessions.is_empty(), "round {round}: {report:?}");
        assert_eq!(report.unavailable_sessions, vec![0], "round {round}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        let mutations = store.medium().mutations();
        assert_eq!(
            store.commit_session::<SeqEntropy>(0, b"x", None, None),
            Err(StoreError::Unavailable)
        );
        assert_eq!(store.medium().mutations(), mutations);
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        medium = store.into_medium();
    }
}

/// U7-S1 (ruling 1 a; verdict test 2). A global record that opens but whose
/// inner (table) version byte this build does not know: boot returns
/// `Unavailable`, not `Parse`, and writes nothing; `format` keeps the medium
/// (`Unavailable`, nothing written), although no session record is on it.
#[test]
fn u7_s1_a_global_record_of_an_unknown_inner_version_is_unavailable_and_not_formatted() {
    let mut medium = fresh().into_medium().reboot();
    let gk = SecretBytes::new(key_of(&slot_bytes(&medium, GLOBAL, 0).expect("global key")));
    // Crate README, global record: version, then 64 rows, then the lengths.
    let mut plain = vec![0x02u8];
    plain.extend_from_slice(&[0u8; 64 * 33]);
    plain.extend_from_slice(&[0u8; 4]);
    let sealed = seal_record(GLOBAL, 0, &gk, &plain).expect("seal");
    medium.write_record(GLOBAL, RecordSlot::A, &sealed).unwrap();
    for round in 0..2u128 {
        let before = medium.dump();
        let mutations = medium.mutations();
        let kept = match Store::boot_keeping(medium.reboot(), &mut entropy(50 + round)) {
            Ok(_) => panic!("round {round}: booted over an unknown table version"),
            Err(kept) => kept,
        };
        assert_eq!(kept.error, StoreError::Unavailable, "round {round}");
        assert_eq!(kept.medium.mutations(), mutations);
        assert_eq!(kept.medium.dump(), before);
        let kept = match Store::format_keeping(kept.medium.reboot(), &mut entropy(60 + round)) {
            Ok(_) => panic!("round {round}: format wiped an unknown table version"),
            Err(kept) => kept,
        };
        assert_eq!(kept.error, StoreError::Unavailable, "round {round}");
        assert_eq!(kept.medium.mutations(), mutations);
        assert_eq!(kept.medium.dump(), before);
        medium = kept.medium;
    }
}

// ------------------------------------------------------------------ U7-S3

/// The in-memory medium with one silent misread: every read of the key ring
/// returns byte 1 of each slot that claims record 1 with 0x40 set, so the
/// slot claims record 65 (the hot id of session 32, unlisted) and fails its
/// check. Every other call is passed through unchanged. (The reviewer's
/// `Misread` of `u7_review_probes.rs`.)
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

/// U7-S3 (ruling 3; verdict test 5,
/// `u7-misread-slot-of-lost-session-survives-boot-step-3`), replaces probe
/// `u7_p2`. One boot whose ring reads alter the record-id bytes of session
/// 0's only key slot finds no valid key for session 0 while the ring holds a
/// slot that fails its check: the session is reported unavailable, not lost,
/// and boot step 3 leaves that slot on the medium. The next clean boot loads
/// session 0.
#[test]
fn u7_s3_a_misread_only_key_survives_boot_step_3_and_loads_at_the_next_boot() {
    let (store, report) = boot(interrupted_destroy(), 30);
    assert!(report.lost_sessions.is_empty());
    let medium = store.into_medium().reboot();
    assert_eq!(valid_generations(&medium, HOT0), vec![3]);
    let only_key = slot_bytes(&medium, HOT0, 3).expect("slot 3");

    let misread = Misread { inner: medium };
    let (store, report) = match Store::boot_keeping(misread, &mut entropy(31)) {
        Ok(pair) => pair,
        Err(kept) => panic!("misread boot failed: {:?}", kept.error),
    };
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(report.unavailable_sessions, vec![0], "{report:?}");
    assert!(!report.destroyed_unlisted.contains(&65), "{report:?}");
    assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
    assert_eq!(store.load_session(1).unwrap().0, b"s1");
    let medium = store.into_medium().inner;
    assert_eq!(valid_generations(&medium, HOT0), vec![3]);
    assert_eq!(slot_bytes(&medium, HOT0, 3), Some(only_key));

    let (store, report) = boot(medium, 32);
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h2");
    assert_eq!(store.load_session(1).unwrap().0, b"s1");
}

/// U7-S3 (ruling 3), the other side of the rule. A listed session with no
/// valid key slot while no slot on the ring fails its check has lost its key:
/// it is lost (S-01), as before, and nothing of it is written or destroyed.
#[test]
fn u7_s3_a_session_whose_key_is_gone_and_no_slot_is_invalid_is_lost() {
    let mut medium = interrupted_destroy();
    for generation in [1u64, 2] {
        let at = medium
            .key_slots()
            .expect("ring")
            .iter()
            .find(|(_, bytes)| {
                decode_slot(bytes)
                    .is_some_and(|slot| slot.record_id == HOT0 && slot.generation == generation)
            })
            .map(|(at, _)| *at)
            .expect("slot");
        medium.destroy_key_slot(at).unwrap();
    }
    let before = session_0_material(&medium);
    let (store, report) = boot(medium, 33);
    assert_eq!(report.lost_sessions, vec![0], "{report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(session_0_material(store.medium()), before);
}

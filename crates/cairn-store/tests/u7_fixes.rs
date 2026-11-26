//! Tests of the fixes for the U7 store review
//! (`stages/03_verify/output/u7_store_review.md`) under the rulings of
//! 2026-11-26 in `stages/00_design/output/decisions.md` ("Rulings on the
//! fresh store review (U7)"). Each test names the finding it covers; where a
//! test replaces a probe of `u7_review_probes.rs`, it says which.
#![forbid(unsafe_code)]

mod common;

use core::cell::Cell;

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

/// When [`Remap`] misreads the key ring.
#[derive(Clone, Copy)]
enum Bad {
    /// Only the read with this number (counted from 0) of this medium.
    At(u64),
    /// Every read.
    Always,
}

/// The in-memory medium with silent misreads of the key ring: in each read
/// that `bad` names, every slot that claims record `from` is returned
/// claiming record `to`, so it fails its check (the reviewer's `Remap` of
/// probes A and B, `u7_fix_review.md`). Every other call is passed through.
struct Remap<M> {
    inner: M,
    from: u16,
    to: u16,
    bad: Option<Bad>,
    reads: Cell<u64>,
    /// The ring read with this number fails with `Io`.
    fails_at: Option<u64>,
    /// While true, the next key write for the global record fails with `Io`
    /// before it reaches the medium (and clears this).
    global_write_io: Cell<bool>,
}

impl<M> Remap<M> {
    fn new(inner: M, from: u16, to: u16, bad: Option<Bad>) -> Self {
        Self {
            inner,
            from,
            to,
            bad,
            reads: Cell::new(0),
            fails_at: None,
            global_write_io: Cell::new(false),
        }
    }
}

impl<M: Medium> Medium for Remap<M> {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        let n = self.reads.get();
        self.reads.set(n + 1);
        if self.fails_at == Some(n) {
            return Err(MediumError::Io);
        }
        let mut slots = self.inner.key_slots()?;
        let misread = match self.bad {
            Some(Bad::At(at)) => at == n,
            Some(Bad::Always) => true,
            None => false,
        };
        if misread {
            for (_, bytes) in &mut slots {
                if bytes.iter().any(|byte| *byte != 0)
                    && u16::from_be_bytes([bytes[0], bytes[1]]) == self.from
                {
                    bytes[..2].copy_from_slice(&self.to.to_be_bytes());
                }
            }
        }
        Ok(slots)
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.write_key_slot_avoiding(bytes, not_in_sector_of, None)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.global_write_io.get() && u16::from_be_bytes([bytes[0], bytes[1]]) == GLOBAL {
            self.global_write_io.set(false);
            return Err(MediumError::Io);
        }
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

/// Sessions 0 and 1 created, each with one key slot (generation 0).
fn two_sessions() -> MemMedium {
    let mut rng = entropy(12);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    store.into_medium().reboot()
}

/// The ids a misread of session 0's hot id (1) turns it into: an unlisted
/// id (65, session 32's hot id), the global record's id (0, one bit: probe
/// A) and session 1's hot id (3, one bit: probe B).
const MISREAD_TO: [u16; 3] = [65, GLOBAL, 3];

/// Ring reads of a boot of `medium` through [`Remap`] with no misread.
fn ring_reads_of_a_clean_boot(medium: MemMedium) -> u64 {
    let remap = Remap::new(medium, HOT0, HOT0, None);
    let (store, _) = Store::boot_keeping(remap, &mut entropy(13)).expect("clean boot");
    store.medium().reads.get()
}

/// The replacement of ruling 3 (decision of 2026-11-26, "Ruling 3 of the store
/// review replaced"), probes A and B of `u7_fix_review.md` as tests. One
/// silent misread, at each ring read of the boot in turn, turns session 0's
/// only key slot into a slot that claims the global record, session 1 or an
/// unlisted record and fails its check; the read that follows is good. Boot
/// reads the slot again before it acts on it: session 0 loads at that boot
/// and at the next, nothing is reported lost or unavailable, and no key of a
/// listed record is destroyed.
#[test]
fn u7_s3_a_transient_misread_of_a_sessions_only_key_keeps_the_session() {
    let reads = ring_reads_of_a_clean_boot(two_sessions());
    assert!(reads >= 4, "a boot reads the ring {reads} times");
    for to in MISREAD_TO {
        for at in 0..reads {
            let label = format!("misread to {to} at ring read {at}");
            let remap = Remap::new(two_sessions(), HOT0, to, Some(Bad::At(at)));
            let (store, report) = match Store::boot_keeping(remap, &mut entropy(14)) {
                Ok(pair) => pair,
                Err(kept) => panic!("{label}: boot failed: {:?}", kept.error),
            };
            assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
            assert!(report.unavailable_sessions.is_empty(), "{label}");
            assert!(report.destroyed_unlisted.is_empty(), "{label}: {report:?}");
            assert_eq!(store.load_session(0).unwrap().0, b"h0", "{label}");
            assert_eq!(store.load_session(1).unwrap().0, b"s1", "{label}");
            let (store, report) = boot(store.into_medium().inner, 15);
            assert!(report.lost_sessions.is_empty(), "{label}, next boot");
            assert_eq!(store.load_session(0).unwrap().0, b"h0", "{label}");
            assert_eq!(valid_generations(store.medium(), HOT0), vec![2], "{label}");
        }
    }
}

/// The replacement of ruling 3, the other side. A misread that persists
/// (the slot reads wrong at every read, the second read included) is a slot
/// that fails its check, and boot destroys it at the first boot as before
/// the U7 fixes (erasure wins, R10). Session 0 is reported lost at that boot
/// and the next, its key bytes are gone from the medium, and session 1 is in
/// service.
#[test]
fn u7_s3_a_persistent_misread_destroys_the_slot_and_the_session_is_lost() {
    for to in MISREAD_TO {
        let medium = two_sessions();
        let key = key_of(&slot_bytes(&medium, HOT0, 0).expect("slot 0"));
        let remap = Remap::new(medium, HOT0, to, Some(Bad::Always));
        let (store, report) = match Store::boot_keeping(remap, &mut entropy(16)) {
            Ok(pair) => pair,
            Err(kept) => panic!("to {to}: boot failed: {:?}", kept.error),
        };
        assert_eq!(report.lost_sessions, vec![0], "to {to}: {report:?}");
        assert!(
            report.unavailable_sessions.is_empty(),
            "to {to}: {report:?}"
        );
        assert_eq!(store.load_session(0), Err(StoreError::Lost), "to {to}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1", "to {to}");
        let medium = store.into_medium().inner;
        assert!(
            medium.dump().windows(32).all(|window| window != key),
            "to {to}: session 0's key is still on the medium"
        );
        let (store, report) = boot(medium, 17);
        assert_eq!(report.lost_sessions, vec![0], "to {to}, next boot");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
    }
}

/// `bytes` with one byte of its check changed: the slot fails its check, its
/// claimed record id and all 32 key bytes are intact.
fn with_a_bad_check(bytes: &[u8; KEY_SLOT_LEN]) -> [u8; KEY_SLOT_LEN] {
    let mut damaged = *bytes;
    damaged[KEY_SLOT_LEN - 1] ^= 0x01;
    damaged
}

fn addr_of<M: Medium>(medium: &M, bytes: &[u8; KEY_SLOT_LEN]) -> SlotAddr {
    medium
        .key_slots()
        .expect("ring")
        .iter()
        .find(|(_, held)| held == bytes)
        .map(|(at, _)| *at)
        .expect("slot on the ring")
}

/// Probe C of `u7_fix_review.md` (U7F-2) as a test. Session 2 is deleted and
/// its key slot comes back with one check byte wrong and its 32 key bytes
/// intact; session 0's only slot is damaged the same way, for good. The
/// first boot destroys session 2's remnant: its key bytes are gone from the
/// medium (R10). Session 0 has no valid key and is reported lost (§8 "No
/// restore and no rollback"), at every boot; session 1 is in service.
#[test]
fn u7_s3_a_deleted_sessions_damaged_slot_is_destroyed_at_the_first_boot() {
    let mut rng = entropy(18);
    let mut store = fresh();
    for (s, peer) in [(0u8, 1u8), (1, 2), (2, 3)] {
        store
            .create_session(s, fp(peer), SessionStatus::Paired, b"h", b"c", &mut rng)
            .unwrap();
    }
    let medium = store.into_medium().reboot();
    let session_2 = slot_bytes(&medium, 5, 0).expect("session 2's slot");
    let (mut store, _) = boot(medium, 19);
    store.delete_session(2, &mut rng).unwrap();
    let mut medium = store.into_medium();
    medium
        .write_key_slot(&with_a_bad_check(&session_2), None)
        .unwrap();
    let session_0 = slot_bytes(&medium, HOT0, 1).expect("session 0's slot");
    medium
        .destroy_key_slot(addr_of(&medium, &session_0))
        .unwrap();
    medium
        .write_key_slot(&with_a_bad_check(&session_0), None)
        .unwrap();
    assert!(valid_generations(&medium, HOT0).is_empty());
    let deleted_key = key_of(&session_2);
    for round in 0..2u128 {
        let (store, report) = boot(medium, 20 + round);
        assert_eq!(report.lost_sessions, vec![0], "round {round}: {report:?}");
        assert!(report.unavailable_sessions.is_empty(), "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"h");
        assert!(
            store
                .medium()
                .dump()
                .windows(32)
                .all(|window| window != deleted_key),
            "round {round}: the deleted session's key bytes are on the medium"
        );
        medium = store.into_medium();
    }
}

/// U7-S3, control. A listed session with no key slot left at all has lost
/// its key: it is lost (S-01), as before the U7 fixes, and nothing of it is
/// written or destroyed.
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

// ------------------------------------------------------------------ U7-S4

/// U7-S4 (ruling 4; verdict test 6, `u7-exhausted-cold-counter-is-reported`),
/// replaces probe `u7_p6`. The unauthenticated header of the cold slot the
/// loaded hot record does not name claims generation 2^64 - 1, so the cold
/// counter has no next value. Boot reports session 0 unavailable at every
/// boot instead of refusing its first cold change silently; nothing of it is
/// written or destroyed, and session 1 is in service.
#[test]
fn u7_s4_a_cold_counter_with_no_next_value_is_reported_at_every_boot() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    let mut medium = store.into_medium();
    let mut forged = vec![0x01u8];
    forged.extend_from_slice(&2u16.to_be_bytes());
    forged.extend_from_slice(&u64::MAX.to_be_bytes());
    forged.extend_from_slice(&[0u8; 20]);
    medium.write_record(2, RecordSlot::B, &forged).unwrap();
    let before = session_0_material(&medium);
    for round in 0..3u128 {
        let (mut store, report) = boot(medium, 70 + round);
        assert!(report.lost_sessions.is_empty(), "round {round}: {report:?}");
        assert_eq!(report.unavailable_sessions, vec![0], "round {round}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        let mutations = store.medium().mutations();
        for cold in [None, Some(&b"c-new"[..])] {
            assert_eq!(
                store.commit_session::<SeqEntropy>(0, b"h", cold, None),
                Err(StoreError::Unavailable),
                "round {round}"
            );
        }
        assert_eq!(store.medium().mutations(), mutations);
        assert_eq!(store.poisoned(), None);
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        store
            .commit_session::<SeqEntropy>(1, b"s1", Some(b"c1-new"), None)
            .unwrap();
        medium = store.into_medium();
    }
}

// ------------------------------------------------------------------ U7-S5

/// Non-blank key slots of the ring, as (record id claimed, valid).
fn ring_contents<M: Medium>(medium: &M) -> Vec<(u16, bool)> {
    let mut out: Vec<(u16, bool)> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter(|(_, bytes)| bytes.iter().any(|byte| *byte != 0))
        .map(|(_, bytes)| {
            (
                u16::from_be_bytes([bytes[0], bytes[1]]),
                decode_slot(bytes).is_some(),
            )
        })
        .collect();
    out.sort_unstable();
    out
}

/// U7-S5 (ruling 4; verdict test 7,
/// `u7-unlisted-slots-do-not-block-the-boot-commit`), replaces probe `u7_p7`.
/// On a ring of two sectors of one slot holding the global key and one
/// unlisted valid slot, the global record's boot commit has no room. Boot
/// destroys the unlisted slot first and then commits: the first boot
/// succeeds, reports the unlisted id, and leaves only the global record's
/// key; the next boot is ordinary.
#[test]
fn u7_s5_an_unlisted_slot_does_not_block_the_global_boot_commit() {
    let store = Store::format_keeping(MemMedium::new(2, 1), &mut entropy(9)).expect("format");
    let mut medium = store.into_medium();
    let blocker = cairn_store::keyring::encode_slot(99, 1, &SecretBytes::new([0x44; 32]));
    medium.write_key_slot(&blocker, None).unwrap();
    let (store, report) = boot(medium, 90);
    assert_eq!(report.destroyed_unlisted, vec![99], "{report:?}");
    assert!(report.lost_sessions.is_empty() && report.unavailable_sessions.is_empty());
    assert!(!store.medium().dump().windows(32).any(|w| w == [0x44; 32]));
    assert_eq!(ring_contents(store.medium()), vec![(GLOBAL, true)]);
    assert_eq!(valid_generations(store.medium(), GLOBAL), vec![1]);
    let (store, report) = boot(store.into_medium(), 91);
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
    assert_eq!(valid_generations(store.medium(), GLOBAL), vec![2]);
}

/// A medium with no room for a key slot of `record_id` while the ring holds
/// `blocker` (always, when `blocker` is `None`): every such write is refused
/// (`NoErasedLocation`, nothing written), as on a ring whose only free sector
/// for that record is the one `blocker` sits in. Every read of a record slot
/// of `unreadable` fails with `Io`. Everything else is the in-memory medium.
struct FullWhile {
    inner: MemMedium,
    record_id: u16,
    blocker: Option<[u8; KEY_SLOT_LEN]>,
    unreadable: Option<u16>,
}

impl FullWhile {
    fn blocked(&self, bytes: &[u8; KEY_SLOT_LEN]) -> bool {
        if u16::from_be_bytes([bytes[0], bytes[1]]) != self.record_id {
            return false;
        }
        let Some(blocker) = self.blocker else {
            return true;
        };
        self.inner
            .key_slots()
            .is_ok_and(|ring| ring.iter().any(|(_, held)| *held == blocker))
    }
}

impl Medium for FullWhile {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.write_key_slot_avoiding(bytes, not_in_sector_of, None)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.blocked(bytes) {
            return Err(MediumError::NoErasedLocation);
        }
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
        if self.unreadable == Some(record_id) {
            return Err(MediumError::Io);
        }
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

/// U7-S5 (ruling 4), a session's boot commit. Session 0's boot commit has no
/// room while an unlisted valid slot is on the ring; the global record's has.
/// Boot destroys the unlisted slot before session 0's boot commit, which then
/// succeeds: session 0 loads and nothing is reported unavailable.
#[test]
fn u7_s5_an_unlisted_slot_does_not_block_a_session_boot_commit() {
    let mut rng = entropy(10);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    let mut medium = store.into_medium().reboot();
    let blocker = cairn_store::keyring::encode_slot(129, 4, &SecretBytes::new([0x45; 32]));
    medium.write_key_slot(&blocker, None).unwrap();
    let full = FullWhile {
        inner: medium,
        record_id: HOT0,
        blocker: Some(blocker),
        unreadable: None,
    };
    let (store, report) = match Store::boot_keeping(full, &mut entropy(92)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    };
    assert!(report.unavailable_sessions.is_empty(), "{report:?}");
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(report.destroyed_unlisted, vec![129], "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h0");
    assert_eq!(store.load_session(1).unwrap().0, b"s1");
    assert_eq!(valid_generations(&store.medium().inner, HOT0), vec![1]);
    assert!(!store
        .medium()
        .inner
        .dump()
        .windows(32)
        .any(|w| w == [0x45; 32]));
}

/// U7-S5 (ruling 4), what stays refused. A ring that has no room for the
/// global record's boot commit even after every unlisted slot is gone still
/// fails the boot with `BootCommit` (S-04, R7-22 i); nothing but the unlisted
/// slot was destroyed, and nothing was written.
#[test]
fn u7_s5_a_ring_still_full_after_the_unlisted_slots_fails_the_boot() {
    let mut medium = fresh().into_medium().reboot();
    let blocker = cairn_store::keyring::encode_slot(99, 1, &SecretBytes::new([0x46; 32]));
    medium.write_key_slot(&blocker, None).unwrap();
    let records: Vec<_> = [RecordSlot::A, RecordSlot::B]
        .iter()
        .map(|slot| medium.read_record(GLOBAL, *slot).expect("record"))
        .collect();
    let full = FullWhile {
        inner: medium,
        record_id: GLOBAL,
        // No room whatever is destroyed: the refusal outlasts the clean-up.
        blocker: None,
        unreadable: None,
    };
    let kept = match Store::boot_keeping(full, &mut entropy(93)) {
        Ok(_) => panic!("booted without room"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::BootCommit);
    let medium = kept.medium.inner;
    assert_eq!(ring_contents(&medium), vec![(GLOBAL, true)]);
    let after: Vec<_> = [RecordSlot::A, RecordSlot::B]
        .iter()
        .map(|slot| medium.read_record(GLOBAL, *slot).expect("record"))
        .collect();
    assert_eq!(after, records);
}

// ------------------------------------------------------------------ U7F-6

/// Sessions 0, 1 and 2 created, then session 2 deleted when `delete` is
/// true, booted through a [`Remap`] that misreads session 0's hot id (1) as
/// session 2's (5) when told to.
fn three_sessions_on_remap(delete: bool) -> Store<Remap<MemMedium>> {
    let mut rng = entropy(30);
    let mut store = fresh();
    for (s, peer) in [(0u8, 1u8), (1, 2), (2, 3)] {
        store
            .create_session(s, fp(peer), SessionStatus::Paired, b"h", b"c", &mut rng)
            .unwrap();
    }
    if delete {
        store.delete_session(2, &mut rng).unwrap();
    }
    let remap = Remap::new(store.into_medium().reboot(), HOT0, 5, None);
    Store::boot_keeping(remap, &mut entropy(31))
        .map(|(store, _)| store)
        .unwrap_or_else(|kept| panic!("boot failed: {:?}", kept.error))
}

/// Ring reads `call` makes on a store of `setup`, with no misread.
fn ring_reads_of(
    setup: fn() -> Store<Remap<MemMedium>>,
    call: fn(&mut Store<Remap<MemMedium>>),
) -> (u64, u64) {
    let mut store = setup();
    let start = store.medium().reads.get();
    call(&mut store);
    (start, store.medium().reads.get() - start)
}

/// After a run-time call made with one misread: the medium rebooted and
/// booted cleanly loads session 0 (the decision of 2026-11-26 applied to
/// every destroy, review finding U7F-6).
fn session_0_survives(store: Store<Remap<MemMedium>>, label: &str) {
    let (store, report) = boot(store.into_medium().inner, 32);
    assert!(!report.lost_sessions.contains(&0), "{label}: {report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h", "{label}");
    assert_eq!(store.load_session(1).unwrap().0, b"h", "{label}");
}

/// U7F-6, probe E of the re-review. Session 2 was deleted; a create at the
/// freed index first destroys every slot that claims session 2's ids (R7-19
/// i). One misread, at each ring read of the create in turn, shows session
/// 0's only key slot as claiming session 2's hot id. The destroy reads the
/// ring again before it acts on a failing slot, so session 0's key stays:
/// the create succeeds and session 0 loads after a reboot.
#[test]
fn u7f6_probe_e_a_misread_during_a_create_at_a_freed_index_keeps_session_0() {
    let setup = || three_sessions_on_remap(true);
    let call = |store: &mut Store<Remap<MemMedium>>| {
        store
            .create_session(
                2,
                fp(4),
                SessionStatus::Paired,
                b"new",
                b"c",
                &mut entropy(33),
            )
            .expect("create");
    };
    let (start, reads) = ring_reads_of(setup, call);
    assert!(reads >= 2, "a create reads the ring {reads} times");
    for k in 0..reads {
        let mut store = setup();
        store.medium_mut().bad = Some(Bad::At(start + k));
        call(&mut store);
        session_0_survives(store, &format!("create, misread at read {k}"));
    }
}

/// U7F-6, delete. One misread, at each ring read of a delete of session 2
/// in turn, shows session 0's only key slot as claiming session 2's hot id.
/// The delete destroys session 2's key and nothing of session 0's.
#[test]
fn u7f6_a_misread_during_a_delete_keeps_session_0() {
    let setup = || three_sessions_on_remap(false);
    let call = |store: &mut Store<Remap<MemMedium>>| {
        store.delete_session(2, &mut entropy(34)).expect("delete");
    };
    let (start, reads) = ring_reads_of(setup, call);
    assert!(reads >= 2, "a delete reads the ring {reads} times");
    for k in 0..reads {
        let mut store = setup();
        let deleted = slot_bytes(&store.medium().inner, 5, 1).expect("session 2's key");
        store.medium_mut().bad = Some(Bad::At(start + k));
        call(&mut store);
        let label = format!("delete, misread at read {k}");
        assert!(
            store
                .medium()
                .inner
                .dump()
                .windows(32)
                .all(|window| window != key_of(&deleted)),
            "{label}: session 2's key is on the medium"
        );
        session_0_survives(store, &label);
    }
}

/// U7F-6, P-15 cleanup. A create at index 2 whose global commit fails with
/// `Io` destroys what it wrote (R7-39). One misread, at each ring read of
/// the create and its cleanup in turn, shows session 0's only key slot as
/// claiming the new session's hot id. The cleanup destroys nothing of
/// session 0's, and session 0 loads after the reboot.
#[test]
fn u7f6_a_misread_during_the_p15_cleanup_keeps_session_0() {
    let setup = || {
        let store = three_sessions_on_remap(true);
        store.medium().global_write_io.set(true);
        store
    };
    let call = |store: &mut Store<Remap<MemMedium>>| {
        assert_eq!(
            store.create_session(
                2,
                fp(4),
                SessionStatus::Paired,
                b"new",
                b"c",
                &mut entropy(35)
            ),
            Err(StoreError::Medium(MediumError::Io))
        );
    };
    let (start, reads) = ring_reads_of(setup, call);
    assert!(
        reads >= 3,
        "the create and cleanup read the ring {reads} times"
    );
    for k in 0..reads {
        let mut store = setup();
        store.medium_mut().bad = Some(Bad::At(start + k));
        call(&mut store);
        session_0_survives(store, &format!("P-15, misread at read {k}"));
    }
}

// ------------------------------------------------------------------ U7F-3

/// The replacement of ruling 3 with R7-22 ii (found by this branch's mutant
/// R4: a failed second read ignored). Session 0's only key slot fails its
/// check for good, so every ring read of the boot is followed by a second
/// one. A ring read that fails, the second read included, at each position
/// in turn, stops the node with `Medium(Io)`; when it is the first read's
/// second read, nothing is written at all.
#[test]
fn u7f3_a_failed_second_read_of_the_ring_stops_the_node() {
    let setup = || {
        let mut medium = two_sessions();
        let only = slot_bytes(&medium, HOT0, 0).expect("slot 0");
        medium.destroy_key_slot(addr_of(&medium, &only)).unwrap();
        medium
            .write_key_slot(&with_a_bad_check(&only), None)
            .unwrap();
        medium
    };
    let reads = {
        let remap = Remap::new(setup(), HOT0, HOT0, None);
        let (store, report) = Store::boot_keeping(remap, &mut entropy(27)).expect("clean boot");
        assert_eq!(report.lost_sessions, vec![0], "{report:?}");
        store.medium().reads.get()
    };
    assert!(reads >= 2, "{reads} ring reads");
    for at in 0..reads {
        let mut remap = Remap::new(setup(), HOT0, HOT0, None);
        remap.fails_at = Some(at);
        let before = remap.inner.dump();
        let kept = match Store::boot_keeping(remap, &mut entropy(27)) {
            Ok(_) => panic!("ring read {at} failed and the boot went on"),
            Err(kept) => kept,
        };
        assert_eq!(kept.error, StoreError::Medium(MediumError::Io), "read {at}");
        if at == 1 {
            assert_eq!(kept.medium.inner.dump(), before, "read {at}");
        }
    }
}

/// U7F-3, mutant S1h of `u7_fix_review.md` (ruling 1 a). Power was lost after
/// step 1 of a commit: the highest key (generation 1) has no record, and the
/// record of generation 0 below it opens only as another `version`. The
/// highest generation that opens at all is another build's: the session is
/// unavailable, not lost, and nothing of it is written or destroyed, at this
/// boot and the next.
#[test]
fn u7f3_another_version_below_a_highest_key_without_a_record_is_unavailable() {
    let mut rng = entropy(21);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    let mut medium = store.into_medium().reboot();
    let (mut store, _) = boot(medium, 22);
    // Key program (n), hot record (n + 1): power is lost before the record.
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"h2", None, None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    medium = store.into_medium().reboot();
    assert_eq!(valid_generations(&medium, HOT0), vec![2, 1]);
    let wk1 = key_of(&slot_bytes(&medium, HOT0, 1).expect("slot 1"));
    let loaded = [RecordSlot::A, RecordSlot::B]
        .into_iter()
        .find(|slot| medium.read_record(HOT0, *slot).unwrap().is_some())
        .expect("generation 1's record");
    medium
        .write_record(HOT0, loaded, &frame(0x02, HOT0, 1, &wk1, b"later layout"))
        .unwrap();
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (store, report) = boot(medium, 23 + round);
        assert_eq!(
            report.unavailable_sessions,
            vec![0],
            "round {round}: {report:?}"
        );
        assert!(report.lost_sessions.is_empty(), "round {round}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        medium = store.into_medium();
    }
}

/// U7F-3, mutant S5b (ruling 4, U7-S5 with R7-22 ii). Session 0's record
/// slots cannot be read, and then session 1's boot commit has no room while
/// an unlisted valid slot is on the ring. A boot that has seen a read error
/// before that commit destroys nothing to make room: the unlisted slot stays,
/// session 1 is out of service (`BootCommit`), session 0 too (`Medium(Io)`),
/// and nothing is reported destroyed. The next boot with good reads and room
/// loads both and removes the unlisted slot.
#[test]
fn u7f3_no_room_after_a_read_error_destroys_nothing_to_make_room() {
    let mut medium = two_sessions();
    let blocker = cairn_store::keyring::encode_slot(129, 4, &SecretBytes::new([0x47; 32]));
    medium.write_key_slot(&blocker, None).unwrap();
    let full = FullWhile {
        inner: medium,
        record_id: 3,
        blocker: Some(blocker),
        unreadable: Some(HOT0),
    };
    let (store, report) = match Store::boot_keeping(full, &mut entropy(24)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    };
    assert_eq!(report.unavailable_sessions, vec![0, 1], "{report:?}");
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
    assert_eq!(
        store.load_session(0),
        Err(StoreError::Medium(MediumError::Io))
    );
    assert_eq!(store.load_session(1), Err(StoreError::BootCommit));
    let medium = store.into_medium().inner;
    assert!(
        medium
            .key_slots()
            .expect("ring")
            .iter()
            .any(|(_, held)| *held == blocker),
        "the unlisted slot was destroyed after a read error"
    );
    let (store, report) = boot(medium, 25);
    assert_eq!(report.destroyed_unlisted, vec![129], "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"h0");
    assert_eq!(store.load_session(1).unwrap().0, b"s1");
}

/// Probe D of `u7_fix_review.md` under the replacement of ruling 3. The
/// global record's boot commit has no room while an unlisted valid slot is
/// on the ring, so boot destroys unlisted key slots to make room (U7-S5).
/// One transient misread, at each ring read of the boot in turn, turns
/// session 0's only key slot into one that claims an unlisted record and
/// fails its check. The make-room step, like every other step, acts on the
/// second read: it destroys only the unlisted slot, and session 0 loads.
/// (Mutants S5c and S5d of the review are gone with the keep rule they
/// mutated.)
#[test]
fn u7f3_probe_d_a_transient_misread_survives_the_make_room_step() {
    let setup = || {
        let mut medium = two_sessions();
        let blocker = cairn_store::keyring::encode_slot(99, 1, &SecretBytes::new([0x48; 32]));
        medium.write_key_slot(&blocker, None).unwrap();
        FullWhile {
            inner: medium,
            record_id: GLOBAL,
            blocker: Some(blocker),
            unreadable: None,
        }
    };
    let reads = {
        let remap = Remap::new(setup(), HOT0, HOT0, None);
        let (store, report) = Store::boot_keeping(remap, &mut entropy(26)).expect("clean boot");
        assert_eq!(report.destroyed_unlisted, vec![99], "{report:?}");
        store.medium().reads.get()
    };
    for at in 0..reads {
        let remap = Remap::new(setup(), HOT0, 65, Some(Bad::At(at)));
        let (store, report) = match Store::boot_keeping(remap, &mut entropy(26)) {
            Ok(pair) => pair,
            Err(kept) => panic!("misread at {at}: boot failed: {:?}", kept.error),
        };
        assert_eq!(report.destroyed_unlisted, vec![99], "at {at}: {report:?}");
        assert!(report.lost_sessions.is_empty(), "at {at}: {report:?}");
        assert!(report.unavailable_sessions.is_empty(), "at {at}");
        assert_eq!(store.load_session(0).unwrap().0, b"h0", "at {at}");
        let medium = &store.medium().inner.inner;
        assert!(!medium.dump().windows(32).any(|w| w == [0x48; 32]));
        assert_eq!(valid_generations(medium, HOT0), vec![1], "at {at}");
    }
}

// ------------------------------------------------------------------ U7-S7

/// U7-S7 (ruling 6; verdict test 8, `u7-two-openings-under-one-key-is-lost`,
/// kills mutant F4). Both record slots of session 0 hold frames of its one
/// generation that open under its one valid key to different plaintexts: a
/// key encrypted two different writes, so boot cannot know which is the
/// state. The session is lost, `load_session` returns `Lost`, nothing of it
/// is written or destroyed, the same at the next boot, and session 1 loads.
#[test]
fn u7_s7_two_openings_under_one_key_lose_the_session_and_destroy_nothing() {
    let mut rng = entropy(11);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"s1", b"c1", &mut rng)
        .unwrap();
    let mut medium = store.into_medium().reboot();
    assert_eq!(valid_generations(&medium, HOT0), vec![0]);
    let wk0 = SecretBytes::new(key_of(&slot_bytes(&medium, HOT0, 0).expect("slot 0")));
    let other = seal_record(HOT0, 0, &wk0, b"\x01another state").expect("seal");
    medium.write_record(HOT0, RecordSlot::B, &other).unwrap();
    // Slot A still holds the record create wrote, which loads on its own.
    assert!(medium.read_record(HOT0, RecordSlot::A).unwrap().is_some());
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (store, report) = boot(medium, 110 + round);
        assert_eq!(report.lost_sessions, vec![0], "round {round}: {report:?}");
        assert!(report.unavailable_sessions.is_empty(), "round {round}");
        assert_eq!(store.load_session(0), Err(StoreError::Lost));
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"s1");
        medium = store.into_medium();
    }
}

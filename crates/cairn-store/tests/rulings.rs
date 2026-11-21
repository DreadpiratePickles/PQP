//! Store behaviour fixed by the rulings of part 1 of
//! `stages/00_design/output/revision7_rulings.md` that the conformance units
//! (`conformance/tests/m1_rulings/`) do not reach: a cold record of a later
//! version, bytes that only look like a later version, the invalid slots of a
//! lost session, destroy failures inside a create (R7-19 i, R7-39), and the key
//! ring left by a recovered first format (R7-21).
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{aead, hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::{open_record, seal_record};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError, KEY_SLOT_LEN,
};

use common::{entropy, fp, SeqEntropy};

/// §8 line 641: `AAD = "cairn/v1/store/record" || version || record_id || generation`.
const LABEL_RECORD: &[u8] = b"cairn/v1/store/record";
/// §8 key ratchet: cold key = `Expand(wk_(g+1), "cairn/v1/store/cold", 32)`.
const LABEL_COLD: &[u8] = b"cairn/v1/store/cold";

fn fresh() -> Store<MemMedium> {
    Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format")
}

fn boot(medium: MemMedium, seed: u128) -> (Store<MemMedium>, cairn_store::BootReport) {
    match Store::boot_keeping(medium.reboot(), &mut entropy(seed)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

/// A state-record frame as §8 lays it out, with any `version` byte.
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

/// Session 0 at generation 0 (its first key still on the medium) and session
/// 1 with one commit. Returns session 0's `wk_0`.
fn two_sessions() -> (MemMedium, [u8; 32]) {
    let mut rng = entropy(2);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"h1", b"c1", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(1, b"h1-1", None, None)
        .unwrap();
    let wk0 = store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .find(|slot| slot.record_id == 1)
        .map(|slot| *slot.key.expose())
        .expect("session 0's key");
    (store.into_medium(), wk0)
}

/// Every non-destroyed key slot claiming record 1 or 2, and the four record
/// slots of session 0.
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

/// R7-20: a cold record that opens under its cold key with a `version` byte
/// this build does not know makes the session unavailable, not lost. Nothing
/// of it is written or destroyed, at this boot or the next, and the other
/// session is in service.
#[test]
fn a_cold_record_of_a_later_version_is_unavailable_and_kept() {
    let (mut medium, wk0) = two_sessions();
    let mut cold_key = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(wk0), LABEL_COLD, &mut cold_key).expect("expand");
    medium
        .write_record(2, RecordSlot::A, &frame(0x02, 2, 0, &cold_key, b"later"))
        .unwrap();
    let before = session_0_material(&medium);
    for round in 0..2u128 {
        let (mut store, report) = boot(medium, 10 + round);
        assert!(report.lost_sessions.is_empty(), "{report:?}");
        assert_eq!(report.unavailable_sessions, vec![0], "{report:?}");
        assert_eq!(store.load_session(0), Err(StoreError::Unavailable));
        let mutations = store.medium().mutations();
        assert_eq!(
            store.commit_session::<SeqEntropy>(0, b"x", None, None),
            Err(StoreError::Unavailable)
        );
        assert_eq!(store.medium().mutations(), mutations);
        assert_eq!(
            store.table().entries[0],
            Some((fp(1), SessionStatus::Paired))
        );
        assert_eq!(session_0_material(store.medium()), before, "round {round}");
        assert_eq!(store.load_session(1).unwrap().0, b"h1-1");
        store
            .commit_session::<SeqEntropy>(1, b"h1-1", None, None)
            .unwrap();
        medium = store.into_medium();
    }
}

/// Only a frame that opens counts as a later version. Bytes whose first byte
/// is another version but that do not open under the record's key (noise, a
/// frame under another key, or a frame naming another record id) are a record
/// that does not open: the session is lost (S-01), and still nothing of it is
/// destroyed.
#[test]
fn a_version_byte_alone_does_not_make_a_record_unavailable() {
    let (_, wk0) = two_sessions();
    let mut noise = vec![0x02u8];
    noise.extend((0..90u8).map(|i| i.wrapping_mul(37) ^ 0x5a));
    let cases: [(&str, Vec<u8>); 3] = [
        ("noise", noise),
        ("another key", frame(0x02, 1, 0, &[0x33; 32], b"later")),
        ("another record id", frame(0x02, 3, 0, &wk0, b"later")),
    ];
    for (what, bytes) in cases {
        let (mut medium, _) = two_sessions();
        medium.write_record(1, RecordSlot::A, &bytes).unwrap();
        let before = session_0_material(&medium);
        let (store, report) = boot(medium, 20);
        assert_eq!(report.lost_sessions, vec![0], "{what}: {report:?}");
        assert!(report.unavailable_sessions.is_empty(), "{what}");
        assert_eq!(store.load_session(0), Err(StoreError::Lost), "{what}");
        assert_eq!(session_0_material(store.medium()), before, "{what}");
    }
}

/// S-03 destroys an invalid slot after the boot commit of its record. A lost
/// session has no boot commit, so an invalid slot that claims its hot id is
/// its material and stays (R7-20); a delete removes it with the rest.
#[test]
fn an_invalid_slot_of_a_lost_session_stays_until_the_session_is_deleted() {
    let (mut medium, _) = two_sessions();
    medium.destroy_record(1, RecordSlot::A).unwrap();
    let mut torn = encode_slot(1, 7, &SecretBytes::new([0x6b; 32]));
    torn[KEY_SLOT_LEN - 1] ^= 1;
    medium.write_key_slot(&torn, None).unwrap();
    let in_dump = |medium: &MemMedium| medium.dump().windows(KEY_SLOT_LEN).any(|w| w == torn);
    let before = session_0_material(&medium);
    let (store, report) = boot(medium, 30);
    assert_eq!(report.lost_sessions, vec![0]);
    assert!(in_dump(store.medium()), "the invalid slot was destroyed");
    assert_eq!(session_0_material(store.medium()), before);

    let mut store = store;
    store.delete_session(0, &mut entropy(31)).unwrap();
    assert!(!in_dump(store.medium()), "a delete left the invalid slot");
    // The delete destroyed every slot claiming the hot id; boot step 3 finds
    // the cold record (the hot one was destroyed above).
    let (store, report) = boot(store.into_medium(), 32);
    assert_eq!(report.destroyed_unlisted, vec![2]);
    assert!(!in_dump(store.medium()));
    assert_eq!(store.load_session(1).unwrap().0, b"h1-1");
}

/// `MemMedium` whose key destroy number `fail_destroy` (from 0, counted from
/// when it is armed) and whose key writes for `refuse_key_for` are refused
/// with `NoErasedLocation`: an error that is neither a power loss nor `Io`,
/// and that changes nothing.
struct Refusing {
    inner: MemMedium,
    fail_destroy: Option<u32>,
    refuse_key_for: Option<u16>,
}

impl Medium for Refusing {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refuse_key_for == Some(u16::from_be_bytes([bytes[0], bytes[1]])) {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        match self.fail_destroy {
            Some(0) => {
                self.fail_destroy = None;
                return Err(MediumError::NoErasedLocation);
            }
            Some(n) => self.fail_destroy = Some(n - 1),
            None => {}
        }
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

fn refusing_store() -> Store<Refusing> {
    let medium = Refusing {
        inner: MemMedium::new(8, 32),
        fail_destroy: None,
        refuse_key_for: None,
    };
    match Store::format_keeping(medium, &mut entropy(40)) {
        Ok(store) => store,
        Err(kept) => panic!("format: {:?}", kept.error),
    }
}

/// R7-19 (i): before generation 0 is written, creation destroys every slot
/// left under the session's record ids; if any one of those destroys fails,
/// the first or a later one, creation fails and nothing of the new session is
/// written. The store is then stopped until the next boot.
#[test]
fn create_fails_when_any_stale_slot_cannot_be_destroyed() {
    for failing in 0..3u32 {
        let mut store = refusing_store();
        for generation in [5u64, 6, 7] {
            let stale = encode_slot(1, generation, &SecretBytes::new([generation as u8; 32]));
            store
                .medium_mut()
                .inner
                .write_key_slot(&stale, None)
                .unwrap();
        }
        let mark = store.medium().inner.op_log().len();
        store.medium_mut().fail_destroy = Some(failing);
        let result = store.create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"h",
            b"c",
            &mut entropy(41),
        );
        assert_eq!(
            result,
            Err(StoreError::Medium(MediumError::NoErasedLocation)),
            "destroy {failing}"
        );
        assert!(store.poisoned().is_some(), "destroy {failing}");
        let written = store.medium().inner.op_log()[mark..]
            .iter()
            .any(|op| matches!(op, MemOp::WriteKeySlot { .. } | MemOp::WriteRecord { .. }));
        assert!(!written, "destroy {failing}: the new session was written");
        assert!(store.table().entries[0].is_none());
        let (store, _) = boot(store.into_medium().inner, 42);
        assert!(store.table().entries[0].is_none(), "destroy {failing}");
    }
}

/// R7-39: after a create fails, its cleanup destroys the unlisted parts it
/// wrote (P-15). If that cleanup fails in any way, the store is stopped until
/// the next boot, and boot step 3 finishes the cleanup.
#[test]
fn a_failed_p15_cleanup_stops_the_store_until_boot() {
    let mut store = refusing_store();
    // The global commit is refused: the hot key, the cold and the hot record
    // are on the medium, unlisted. The cleanup's first destroy then fails.
    store.medium_mut().refuse_key_for = Some(0);
    store.medium_mut().fail_destroy = Some(0);
    let result = store.create_session(
        0,
        fp(1),
        SessionStatus::Paired,
        b"h",
        b"c",
        &mut entropy(43),
    );
    assert_eq!(
        result,
        Err(StoreError::Medium(MediumError::NoErasedLocation))
    );
    assert!(
        store.poisoned().is_some(),
        "a failed cleanup left the store in use"
    );
    assert!(store
        .create_session(
            1,
            fp(2),
            SessionStatus::Paired,
            b"h",
            b"c",
            &mut entropy(44)
        )
        .is_err());
    let (store, report) = boot(store.into_medium().inner, 45);
    assert!(store.table().entries[0].is_none());
    assert_eq!(report.destroyed_unlisted, vec![1, 2]);
}

/// R7-21: recovering a first format that lost power at any mutation, plain or
/// torn, leaves exactly one key slot on the medium (the new global record's),
/// with every other location erased or destroyed.
#[test]
fn a_recovered_first_format_leaves_exactly_one_key_slot() {
    let total = fresh().medium().mutations();
    for torn in [false, true] {
        for index in 0..total {
            let mut medium = MemMedium::new(8, 32);
            medium.fail_at(index, torn);
            let kept = Store::format_keeping(medium, &mut entropy(46)).unwrap_err();
            let medium = kept.medium.reboot();
            let kept = Store::boot_keeping(medium, &mut entropy(47)).unwrap_err();
            assert_eq!(kept.error, StoreError::Lost);
            let store = Store::format_keeping(kept.medium, &mut entropy(48))
                .unwrap_or_else(|kept| panic!("{index} {torn}: {:?}", kept.error));
            let present: Vec<[u8; KEY_SLOT_LEN]> = store
                .medium()
                .key_slots()
                .expect("ring")
                .iter()
                .filter(|(_, bytes)| bytes.iter().any(|byte| *byte != 0))
                .map(|(_, bytes)| *bytes)
                .collect();
            assert_eq!(present.len(), 1, "fault {index} torn {torn}");
            assert_eq!(decode_slot(&present[0]).map(|slot| slot.record_id), Some(0));
        }
    }
}

/// R7-19 (iii) holds at any generation: a second, different key for a
/// generation below the highest also makes the record lost, and nothing of it
/// is destroyed.
#[test]
fn a_key_conflict_below_the_highest_generation_is_lost() {
    let mut store = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"v0",
            b"c0",
            &mut entropy(50),
        )
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"v1", None, None)
        .unwrap();
    let n = store.medium().mutations();
    // Key and record of generation 2 land; the destroy of key 1 does not.
    store.medium_mut().fail_at(n + 2, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"v2", None, None)
        .is_err());
    let mut medium = store.into_medium().reboot();
    let generations: Vec<u64> = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == 1)
        .map(|slot| slot.generation)
        .collect();
    assert_eq!(
        generations.len(),
        2,
        "fixture: generations 1 and 2 are valid"
    );
    let lower = *generations.iter().min().unwrap();
    medium
        .write_key_slot(&encode_slot(1, lower, &SecretBytes::new([0x2c; 32])), None)
        .unwrap();
    let before = session_0_material(&medium);
    let (store, report) = boot(medium, 51);
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(session_0_material(store.medium()), before);
}

/// R7-22 (i): when the global record's boot commit fails, after it began to
/// write, the boot ends there: no session is boot-committed and boot step 3
/// does not run.
#[test]
fn a_failed_global_boot_commit_runs_nothing_further() {
    let mut store = refusing_store();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"h",
            b"c",
            &mut entropy(52),
        )
        .unwrap();
    let mut medium = store.into_medium();
    medium.inner = medium.inner.reboot();
    medium
        .inner
        .write_key_slot(&encode_slot(9, 1, &SecretBytes::new([0x5d; 32])), None)
        .unwrap();
    let mark = medium.inner.op_log().len();
    // The first destroy of the boot is step 4 of the global record's commit.
    medium.fail_destroy = Some(0);
    let kept = match Store::boot_keeping(medium, &mut entropy(53)) {
        Ok(_) => panic!("boot survived a failed global boot commit"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::BootCommit);
    let after: Vec<&MemOp> = kept.medium.inner.op_log()[mark..].iter().collect();
    let touches_other = after.iter().any(|op| match op {
        MemOp::WriteKeySlot { bytes, .. } => u16::from_be_bytes([bytes[0], bytes[1]]) != 0,
        MemOp::WriteRecord { record_id, .. } | MemOp::DestroyRecord { record_id, .. } => {
            *record_id != 0
        }
        MemOp::DestroyKeySlot { .. } | MemOp::EraseSector { .. } => true,
    });
    assert!(
        !touches_other,
        "the boot went on after the global commit failed: {after:?}"
    );
    let (store, report) = boot(kept.medium.inner, 54);
    assert_eq!(store.load_session(0).unwrap().0, b"h");
    assert_eq!(report.destroyed_unlisted, vec![9]);
}

/// R7-20: no global commit made while a session is lost writes `Lost` into
/// its row: not a create or a delete of another session, not `commit_table`.
/// Once the cause is gone, the next boot loads the session with its own status.
#[test]
fn no_later_global_commit_writes_lost_into_the_row() {
    let mut store = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Halted,
            b"h",
            b"c",
            &mut entropy(60),
        )
        .unwrap();
    let mut medium = store.into_medium().reboot();
    let generation = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .find(|slot| slot.record_id == 1)
        .map(|slot| slot.generation)
        .expect("hot key");
    let foreign = encode_slot(1, generation, &SecretBytes::new([0x6e; 32]));
    medium.write_key_slot(&foreign, None).unwrap();
    let (mut store, report) = boot(medium, 61);
    assert_eq!(report.lost_sessions, vec![0]);
    store
        .create_session(
            1,
            fp(2),
            SessionStatus::Paired,
            b"h1",
            b"c1",
            &mut entropy(62),
        )
        .unwrap();
    store.delete_session(1, &mut entropy(64)).unwrap();
    let mut table = store.table().clone();
    table.settings = b"s".to_vec();
    store.commit_table(&table, &mut entropy(65)).unwrap();
    let mut medium = store.into_medium().reboot();
    let at = medium
        .key_slots()
        .expect("ring")
        .iter()
        .find(|(_, bytes)| *bytes == foreign)
        .map(|(addr, _)| *addr)
        .expect("the foreign slot is kept");
    medium.destroy_key_slot(at).unwrap();
    let (store, report) = boot(medium, 63);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.table().entries[0],
        Some((fp(1), SessionStatus::Halted))
    );
    assert_eq!(store.table().settings, b"s".to_vec());
    assert_eq!(store.load_session(0).unwrap().0, b"h");
}

/// R7-22 (iii): a global record whose highest valid generation is `u64::MAX`
/// has no generation H+1, so it is lost (S-01), not a parse failure, and the
/// boot writes and destroys nothing.
#[test]
fn a_global_record_at_the_last_generation_is_lost_and_untouched() {
    let mut medium = fresh().into_medium().reboot();
    let global = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .find(|slot| slot.record_id == 0)
        .expect("global key");
    let opened = [RecordSlot::A, RecordSlot::B]
        .into_iter()
        .filter_map(|slot| medium.read_record(0, slot).expect("record"))
        .find_map(|bytes| open_record(&bytes, &global.key))
        .expect("global record");
    let key = SecretBytes::new([0x7a; 32]);
    medium
        .write_key_slot(&encode_slot(0, u64::MAX, &key), None)
        .unwrap();
    let frame = seal_record(0, u64::MAX, &key, &opened.plaintext).unwrap();
    let slot = if medium
        .read_record(0, RecordSlot::A)
        .expect("record")
        .is_some()
    {
        RecordSlot::B
    } else {
        RecordSlot::A
    };
    medium.write_record(0, slot, &frame).unwrap();
    let before = medium.dump();
    let mutations = medium.mutations();
    let kept = match Store::boot_keeping(medium, &mut entropy(70)) {
        Ok(_) => panic!("a global record at u64::MAX booted"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::Lost);
    assert_eq!(kept.medium.mutations(), mutations);
    assert_eq!(kept.medium.dump(), before);
}

/// R7-20 and R7-21: a global record of a later version that opens under its
/// own key is unavailable, and `format` does not wipe it, even on a medium that
/// holds no session record.
#[test]
fn format_keeps_a_global_record_of_a_later_version() {
    let mut medium = fresh().into_medium().reboot();
    let global = medium
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .find(|slot| slot.record_id == 0)
        .expect("global key");
    let mut raw = [0u8; 32];
    raw.copy_from_slice(global.key.expose());
    let later = frame(0x02, 0, global.generation, &raw, b"a later layout");
    let slot = if medium
        .read_record(0, RecordSlot::A)
        .expect("record")
        .is_some()
    {
        RecordSlot::B
    } else {
        RecordSlot::A
    };
    medium.write_record(0, slot, &later).unwrap();
    let kept = match Store::boot_keeping(medium, &mut entropy(71)) {
        Ok(_) => panic!("booted over a later version"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::Unavailable);
    let medium = kept.medium.reboot();
    let before = medium.dump();
    let mutations = medium.mutations();
    let kept = match Store::format_keeping(medium, &mut entropy(72)) {
        Ok(_) => panic!("format wiped a global record of a later version"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::Unavailable);
    assert_eq!(kept.medium.mutations(), mutations);
    assert_eq!(kept.medium.dump(), before);
}

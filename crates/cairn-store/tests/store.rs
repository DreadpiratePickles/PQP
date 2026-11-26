//! Behaviour of the §8 store: codecs, commit order, boot and failure rows.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{
    aead, hash::sha256, hkdf_expand_sha256, hkdf_extract_sha256, CheckedEntropy, SecretBytes,
};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::MemMedium;
use cairn_store::mem::MemOp;
use cairn_store::record::{open_record, seal_record};
use cairn_store::{
    BootReport, KeptMedium, Medium, MediumError, RecordSlot, SessionStatus, SessionTable, Store,
    StoreError, KEY_SLOT_LEN, MAX_SESSIONS, RECORD_HEADER_LEN,
};

use common::{entropy, fp, FailEntropy, SeqEntropy};

const LABEL_RECORD: &[u8] = b"cairn/v1/store/record";
const LABEL_NEXT: &[u8] = b"cairn/v1/store/next";
const LABEL_COLD: &[u8] = b"cairn/v1/store/cold";
const LABEL_SLOT: &[u8] = b"cairn/v1/store/slot";

fn roomy() -> MemMedium {
    MemMedium::new(8, 32)
}

fn boot<M: Medium>(medium: M) -> (Store<M>, BootReport) {
    let mut source = entropy(900);
    match Store::boot_keeping(medium, &mut source) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

fn fresh() -> Store<MemMedium> {
    let mut source = entropy(1);
    match Store::format_keeping(roomy(), &mut source) {
        Ok(store) => store,
        Err(kept) => panic!("format failed: {:?}", kept.error),
    }
}

fn highest_key(
    store: &Store<MemMedium>,
    record_id: u16,
) -> (cairn_store::SlotAddr, cairn_store::keyring::DecodedSlot) {
    let mut best: Option<(cairn_store::SlotAddr, cairn_store::keyring::DecodedSlot)> = None;
    for (addr, bytes) in store.medium().key_slots().expect("ring") {
        if let Some(slot) = decode_slot(&bytes) {
            if slot.record_id == record_id {
                let replace = match &best {
                    None => true,
                    Some((_, existing)) => slot.generation > existing.generation,
                };
                if replace {
                    best = Some((addr, slot));
                }
            }
        }
    }
    best.unwrap_or_else(|| panic!("no key for record {record_id}"))
}

fn expand(key: &SecretBytes<32>, info: &[u8]) -> SecretBytes<32> {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(key, info, &mut out).unwrap();
    let secret = SecretBytes::new(out);
    out.fill(0);
    secret
}

#[test]
fn constants_match_the_frames() {
    assert_eq!(KEY_SLOT_LEN, 50);
    assert_eq!(RECORD_HEADER_LEN, 11);
    assert_eq!(MAX_SESSIONS, 64);
}

#[test]
fn slot_check_is_sha256_prefix_and_a_flipped_byte_is_rejected() {
    let key = SecretBytes::new([0x5a; 32]);
    let slot = encode_slot(3, 7, &key);
    assert_eq!(&slot[..2], &3u16.to_be_bytes());
    assert_eq!(&slot[2..10], &7u64.to_be_bytes());
    assert_eq!(&slot[10..42], key.expose());
    let hash = sha256(&[
        LABEL_SLOT,
        &3u16.to_be_bytes(),
        &7u64.to_be_bytes(),
        key.expose(),
    ]);
    assert_eq!(&slot[42..50], &hash[..8]);
    let mut bad = slot;
    bad[KEY_SLOT_LEN - 1] ^= 1;
    assert!(decode_slot(&bad).is_none());
    assert!(decode_slot(&slot[..49]).is_none());
    let decoded = decode_slot(&slot).unwrap();
    assert_eq!(decoded.record_id, 3);
    assert_eq!(decoded.generation, 7);
    assert_eq!(decoded.key.expose(), key.expose());
}

#[test]
fn record_uses_zero_nonce_and_rejects_a_bit_flip() {
    let key = SecretBytes::new([0x3c; 32]);
    let frame = seal_record(4, 9, &key, b"state").unwrap();
    assert_eq!(frame.len(), RECORD_HEADER_LEN + b"state".len() + 16);
    assert_eq!(frame[0], 0x01);
    assert_eq!(&frame[1..3], &4u16.to_be_bytes());
    assert_eq!(&frame[3..11], &9u64.to_be_bytes());
    let aad = aad(4, 9);
    assert!(aead::open(&key, &[0u8; 12], &aad, &frame[RECORD_HEADER_LEN..]).is_ok());
    assert!(aead::open(&key, &[1u8; 12], &aad, &frame[RECORD_HEADER_LEN..]).is_err());
    let mut flipped = frame.clone();
    flipped[RECORD_HEADER_LEN] ^= 1;
    assert!(open_record(&flipped, &key).is_none());
    let mut version = frame.clone();
    version[0] = 0x02;
    assert!(open_record(&version, &key).is_none());
    assert!(open_record(&frame[..frame.len() - 1], &key).is_none());
    let opened = open_record(&frame, &key).unwrap();
    assert_eq!(opened.plaintext, b"state");
}

fn aad(record_id: u16, generation: u64) -> Vec<u8> {
    let mut out = Vec::from(LABEL_RECORD);
    out.push(0x01);
    out.extend_from_slice(&record_id.to_be_bytes());
    out.extend_from_slice(&generation.to_be_bytes());
    out
}

#[test]
fn roundtrip_survives_reboot() {
    let mut rng = entropy(2);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"hot", b"cold", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"hot-2", None, None)
        .unwrap();
    store
        .commit_table(
            &{
                let mut table = store.table().clone();
                table.settings = b"node".to_vec();
                table
            },
            &mut rng,
        )
        .unwrap();
    let (store, report) = boot(store.into_medium());
    assert!(report.lost_sessions.is_empty());
    assert!(report.destroyed_unlisted.is_empty());
    assert_eq!(
        store.load_session(0).unwrap(),
        (b"hot-2".to_vec(), b"cold".to_vec())
    );
    assert_eq!(store.table().settings, b"node");
    assert_eq!(
        store.table().entries[0],
        Some((fp(1), SessionStatus::Paired))
    );
}

#[test]
fn ordinary_and_reseed_match_hkdf_and_fallback_is_ordinary() {
    let mut rng = entropy(3);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let (_, before) = highest_key(&store, 1);
    store
        .commit_session::<SeqEntropy>(0, b"h2", None, None)
        .unwrap();
    let (_, after) = highest_key(&store, 1);
    assert_eq!(after.key.expose(), expand(&before.key, LABEL_NEXT).expose());
    assert_eq!(after.generation, before.generation + 1);

    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
    let recording = Recording {
        seq: common::SeqEntropy::new(50),
        log: std::rc::Rc::clone(&log),
    };
    let mut reseed = CheckedEntropy::new(recording);
    let (_, old) = highest_key(&store, 1);
    let mark = log.borrow().len();
    store
        .commit_session(0, b"h3", None, Some(&mut reseed))
        .unwrap();
    let ikm = log.borrow()[mark].clone();
    assert_eq!(ikm.len(), 32);
    let prk = hkdf_extract_sha256(old.key.expose(), &ikm);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&prk, LABEL_NEXT, &mut expect).unwrap();
    let (_, now) = highest_key(&store, 1);
    assert_eq!(now.key.expose(), &expect);
    assert_ne!(now.key.expose(), expand(&old.key, LABEL_NEXT).expose());

    let mut failing = CheckedEntropy::new(FailEntropy);
    let (_, old) = highest_key(&store, 1);
    store
        .commit_session(0, b"h4", None, Some(&mut failing))
        .unwrap();
    let (_, fallen) = highest_key(&store, 1);
    assert_eq!(fallen.key.expose(), expand(&old.key, LABEL_NEXT).expose());
}

struct Recording {
    seq: common::SeqEntropy,
    log: std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>,
}

impl cairn_primitives::Entropy for Recording {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), cairn_primitives::PrimError> {
        self.seq.fill(out)?;
        self.log.borrow_mut().push(out.to_vec());
        Ok(())
    }
}

#[test]
fn cold_key_is_expand_of_the_new_wrapping_key() {
    let mut rng = entropy(4);
    let mut store = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Pending,
            b"h",
            b"cold-body",
            &mut rng,
        )
        .unwrap();
    let (_, hot) = highest_key(&store, 1);
    let cold_key = expand(&hot.key, LABEL_COLD);
    let stored = store
        .medium()
        .read_record(2, RecordSlot::A)
        .expect("record")
        .unwrap();
    let opened = open_record(&stored, &cold_key).unwrap();
    assert_eq!(opened.plaintext, b"cold-body");
    assert_eq!(opened.generation, 0);

    let (_, before) = highest_key(&store, 1);
    store
        .commit_session::<SeqEntropy>(0, b"h2", Some(b"cold-2"), None)
        .unwrap();
    let (_, after) = highest_key(&store, 1);
    let cold_key = expand(&after.key, LABEL_COLD);
    let stored = store
        .medium()
        .read_record(2, RecordSlot::B)
        .expect("record")
        .unwrap();
    let opened = open_record(&stored, &cold_key).unwrap();
    assert_eq!(opened.plaintext, b"cold-2");
    assert!(open_record(&stored, &expand(&before.key, LABEL_COLD)).is_none());
    assert_eq!(store.load_session(0).unwrap().1, b"cold-2");
}

#[test]
fn commit_order_keeps_the_loaded_slot_and_changes_sector() {
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let mark = store.medium().op_log().len();
    let (addr, slot) = highest_key(&store, 1);
    let loaded_a = store
        .medium()
        .read_record(1, RecordSlot::A)
        .expect("record");
    let loaded_b = store
        .medium()
        .read_record(1, RecordSlot::B)
        .expect("record");
    store
        .commit_session::<SeqEntropy>(0, b"next", Some(b"c2"), None)
        .unwrap();
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { complete: true, .. }));
    assert!(matches!(
        ops[1],
        MemOp::WriteRecord {
            record_id: 2,
            slot: RecordSlot::B,
            complete: true,
            ..
        }
    ));
    assert!(matches!(
        ops[2],
        MemOp::WriteRecord {
            record_id: 1,
            complete: true,
            ..
        }
    ));
    assert!(matches!(
        ops[3],
        MemOp::DestroyKeySlot { complete: true, .. }
    ));
    assert_eq!(ops.len(), 4);
    let (new_addr, new_slot) = highest_key(&store, 1);
    assert_ne!(addr.sector, new_addr.sector);
    assert_eq!(new_slot.generation, slot.generation + 1);
    let same_a = store
        .medium()
        .read_record(1, RecordSlot::A)
        .expect("record")
        == loaded_a;
    let same_b = store
        .medium()
        .read_record(1, RecordSlot::B)
        .expect("record")
        == loaded_b;
    assert!(same_a ^ same_b, "the loaded record slot was overwritten");
}

#[test]
fn global_commit_reseeds() {
    let mut store = fresh();
    let (_, old) = highest_key(&store, 0);
    let mut table = SessionTable::empty();
    table.settings = b"s".to_vec();
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
    let mut reseed = CheckedEntropy::new(Recording {
        seq: common::SeqEntropy::new(70),
        log: std::rc::Rc::clone(&log),
    });
    store.commit_table(&table, &mut reseed).unwrap();
    let ikm = log.borrow().last().unwrap().clone();
    let prk = hkdf_extract_sha256(old.key.expose(), &ikm);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&prk, LABEL_NEXT, &mut expect).unwrap();
    let (_, now) = highest_key(&store, 0);
    assert_eq!(now.key.expose(), &expect);
    assert_ne!(now.key.expose(), expand(&old.key, LABEL_NEXT).expose());
}

#[test]
fn create_and_delete_follow_the_specified_order() {
    let mut rng = entropy(7);
    let mut store = fresh();
    let mark = store.medium().op_log().len();
    store
        .create_session(3, fp(3), SessionStatus::Halted, b"h", b"c", &mut rng)
        .unwrap();
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { complete: true, .. }));
    assert!(matches!(
        ops[1],
        MemOp::WriteRecord {
            record_id: 8,
            slot: RecordSlot::A,
            ..
        }
    )); // cold 2*3+2
    assert!(matches!(
        ops[2],
        MemOp::WriteRecord {
            record_id: 7,
            slot: RecordSlot::A,
            ..
        }
    )); // hot 2*3+1
    assert!(matches!(ops[3], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[4], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[5], MemOp::DestroyKeySlot { .. }));

    let mark = store.medium().op_log().len();
    store.delete_session(3, &mut rng).unwrap();
    let ops = &store.medium().op_log()[mark..];
    assert!(ops.len() >= 4);
    assert!(matches!(ops[0], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[1], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[2], MemOp::DestroyKeySlot { .. }));
    assert!(matches!(ops.last(), Some(MemOp::DestroyKeySlot { .. })));
    assert!(matches!(
        store.load_session(3),
        Err(StoreError::NoSuchSession)
    ));
    assert!(store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .all(|(_, bytes)| { decode_slot(bytes).map(|slot| slot.record_id) != Some(7) }));
}

#[test]
fn create_cleans_up_when_the_global_commit_cannot_allocate() {
    let mut rng = entropy(8);
    let mut store = Store::format_keeping(MemMedium::new(2, 1), &mut rng).unwrap();
    let error = store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap_err();
    assert_eq!(error, StoreError::Medium(MediumError::NoErasedLocation));
    assert!(store.table().entries.iter().all(Option::is_none));
    assert!(store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .all(|(_, bytes)| { decode_slot(bytes).is_none_or(|slot| slot.record_id == 0) }));
    // R7-40: the failed create poisoned the store until reboot, so a later
    // commit is refused and writes nothing.
    let mutations = store.medium().mutations();
    let mut table = SessionTable::empty();
    table.settings = b"ok".to_vec();
    assert_eq!(
        store.commit_table(&table, &mut rng),
        Err(StoreError::Medium(MediumError::NoErasedLocation))
    );
    assert_eq!(store.medium().mutations(), mutations);
    assert!(store.table().settings.is_empty());
}

#[test]
fn refusals_write_nothing() {
    let mut rng = entropy(9);
    let mut store = fresh();
    let before = store.medium().mutations();
    assert_eq!(
        store.create_session(64, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng),
        Err(StoreError::NoSuchSession)
    );
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Lost, b"h", b"c", &mut rng),
        Err(StoreError::Parse)
    );
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    assert_eq!(
        store.create_session(0, fp(2), SessionStatus::Paired, b"h", b"c", &mut rng),
        Err(StoreError::SessionExists)
    );
    assert_eq!(
        store.create_session(1, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng),
        Err(StoreError::SessionExists)
    );
    assert_eq!(
        store.delete_session(2, &mut rng),
        Err(StoreError::NoSuchSession)
    );
    assert_eq!(
        store.commit_session::<SeqEntropy>(2, b"x", None, None),
        Err(StoreError::NoSuchSession)
    );
    assert_eq!(store.load_session(2), Err(StoreError::NoSuchSession));
    assert!(store.medium().mutations() > before);
    let mut huge = SessionTable::empty();
    huge.settings = vec![1; u16::MAX as usize + 1];
    assert_eq!(store.commit_table(&huge, &mut rng), Err(StoreError::Parse));
    assert!(store.table().settings.is_empty());
}

#[test]
fn format_refuses_a_used_medium_and_an_empty_medium_is_lost() {
    let mut rng = entropy(10);
    let store = fresh();
    let medium = store.into_medium();
    let error = Store::format_keeping(medium, &mut rng).unwrap_err().error;
    assert_eq!(error, StoreError::Parse);
    let error = Store::boot_keeping(MemMedium::new(4, 4), &mut rng)
        .unwrap_err()
        .error;
    assert_eq!(error, StoreError::Lost);
}

#[test]
fn torn_destroy_does_not_leave_the_old_key() {
    let mut rng = entropy(31);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v", b"c", &mut rng)
        .unwrap();
    let old = highest_key(&store, 1).1;
    let old_key = *old.key.expose();
    let n = store.medium().mutations();
    // Key write, record write, then a torn destroy of the key just superseded.
    store.medium_mut().fail_at(n + 2, true);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"v2", None, None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let (store, report) = boot(store.into_medium().reboot());
    assert!(report.lost_sessions.is_empty());
    // The record write finished before the torn destroy, so boot loads v2 and
    // the superseded key must still be gone, including the half a torn destroy leaves.
    assert_eq!(store.load_session(0).unwrap().0, b"v2");
    let dump = store.medium().dump();
    assert!(dump.windows(old_key.len()).all(|window| window != old_key));
}

#[test]
fn torn_key_is_invalid_and_boot_keeps_the_previous_plaintext() {
    let mut rng = entropy(11);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"kept", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n, true);
    let error = store
        .commit_session::<SeqEntropy>(0, b"new", None, None)
        .unwrap_err();
    assert_eq!(error, StoreError::Medium(MediumError::PowerLoss));
    let (store, report) = boot(store.into_medium().reboot());
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap().0, b"kept");
}

#[test]
fn double_power_loss_still_loads_the_older_generation() {
    let mut rng = entropy(12);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v0", b"c", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"v1", None, None)
        .unwrap();
    // Fail the next commit on its record write: the new key slot exists, v1 remains.
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert_eq!(
        store
            .commit_session::<SeqEntropy>(0, b"v2", None, None)
            .unwrap_err(),
        StoreError::Medium(MediumError::PowerLoss)
    );
    let medium = store.into_medium().reboot();
    let start = medium.mutations();
    // Global boot is three mutations (key, record, destroy). The session key
    // write is the fourth; fail the session record write, the fifth.
    let mut armed = medium;
    armed.fail_at(start + 4, false);
    let mut boot_rng = entropy(13);
    let failed = Store::boot_keeping(armed, &mut boot_rng).unwrap_err();
    assert_eq!(failed.error, StoreError::Medium(MediumError::PowerLoss));
    let (store, report) = boot(failed.medium.reboot());
    assert!(report.lost_sessions.is_empty(), "{report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"v1");
}

#[test]
fn boot_commits_the_global_record_before_destroying_lower_and_invalid_slots() {
    let mut rng = entropy(14);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let mut junk = [0xab; KEY_SLOT_LEN];
    junk[0..2].copy_from_slice(&0u16.to_be_bytes());
    junk[2..10].copy_from_slice(&99u64.to_be_bytes());
    store.medium_mut().write_key_slot(&junk, None).unwrap();
    let mark = store.medium().op_log().len();
    let (store, _) = boot(store.into_medium());
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[1], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[2], MemOp::DestroyKeySlot { .. }));
    assert!(store
        .medium()
        .dump()
        .windows(KEY_SLOT_LEN)
        .all(|window| window != junk));
    assert!(store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .all(|(_, bytes)| *bytes != junk));
}

#[test]
fn boot_destroys_records_a_failed_delete_left_behind() {
    let mut rng = entropy(15);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    // Delete's global commit is key, record, destroy. Let the record land, then lose power
    // before the old global key is destroyed. The session is unlisted; its key remains.
    store.medium_mut().fail_at(n + 2, false);
    assert_eq!(
        store.delete_session(0, &mut rng).unwrap_err(),
        StoreError::Medium(MediumError::PowerLoss)
    );
    let (store, report) = boot(store.into_medium().reboot());
    assert!(
        report.destroyed_unlisted.contains(&1) || report.destroyed_unlisted.contains(&2),
        "{report:?}"
    );
    assert!(matches!(
        store.load_session(0),
        Err(StoreError::NoSuchSession)
    ));
    assert!(store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .all(|(_, bytes)| { decode_slot(bytes).is_none_or(|slot| slot.record_id != 1) }));
}

#[test]
fn lost_session_does_not_take_the_other_down() {
    let mut rng = entropy(16);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"gone", b"c", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Pending, b"stay", b"c2", &mut rng)
        .unwrap();
    store.medium_mut().destroy_record(1, RecordSlot::A).unwrap();
    store.medium_mut().destroy_record(1, RecordSlot::B).unwrap();
    let (store, report) = boot(store.into_medium());
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.table().entries[0], Some((fp(1), SessionStatus::Lost)));
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(store.load_session(1).unwrap().0, b"stay");
}

#[test]
fn global_record_that_opens_but_does_not_parse_is_s02() {
    let mut rng = entropy(17);
    let store = fresh();
    let (_, slot) = highest_key(&store, 0);
    // The table's version byte 0x01, then bytes that are not a table (S-02).
    // Until ruling U7-S1 of 2026-11-26 the plaintext was `b"not-a-table"`,
    // whose first byte is now an unknown inner version (`Unavailable`).
    let frame = seal_record(0, slot.generation, &slot.key, b"\x01not-a-table").unwrap();
    let mut medium = store.into_medium();
    medium.write_record(0, RecordSlot::A, &frame).unwrap();
    let error = Store::boot_keeping(medium, &mut rng).unwrap_err().error;
    assert_eq!(error, StoreError::Parse);
}

#[test]
fn hot_record_that_opens_but_does_not_parse_marks_the_session_lost() {
    let mut rng = entropy(18);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let (_, slot) = highest_key(&store, 1);
    // The envelope's version byte 0x01, then bytes that are not an envelope
    // (S-02). Until ruling U7-S1 of 2026-11-26 the plaintext was
    // `b"bad-envelope"`, whose first byte is now an unknown inner version.
    let frame = seal_record(1, slot.generation, &slot.key, b"\x01bad-envelope").unwrap();
    store
        .medium_mut()
        .write_record(1, RecordSlot::A, &frame)
        .unwrap();
    let (store, report) = boot(store.into_medium());
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
}

#[test]
fn boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged() {
    let mut rng = entropy(19);
    let store = Store::format_keeping(MemMedium::new(2, 1), &mut rng).unwrap();
    let mut medium = store.into_medium();
    // A valid global slot of a higher generation that opens no record: boot
    // loads generation 0, and its commit may use neither sector. Until
    // ruling U7-S5 of 2026-11-26 the blocker was an unlisted slot (record
    // 99), which boot now destroys to make room (`u7_fixes.rs`
    // `u7_s5_an_unlisted_slot_does_not_block_the_global_boot_commit`).
    let blocker = encode_slot(0, 5, &SecretBytes::new([0x44; 32]));
    medium.write_key_slot(&blocker, None).unwrap();
    let before = medium.dump();
    let kept: KeptMedium<MemMedium> = Store::boot_keeping(medium, &mut rng).unwrap_err();
    assert_eq!(kept.error, StoreError::BootCommit);
    assert_eq!(kept.medium.dump(), before);
}

#[test]
fn reclaim_lets_a_two_sector_ring_keep_committing() {
    let mut rng = entropy(20);
    let mut store = Store::format_keeping(MemMedium::new(2, 2), &mut rng).unwrap();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    for i in 0..12u8 {
        store
            .commit_session::<SeqEntropy>(0, &[i], None, None)
            .unwrap_or_else(|error| {
                panic!(
                    "commit {i} failed: {error:?}; slots {}",
                    store.medium().key_slots().expect("ring").len()
                );
            });
    }
    let (store, report) = boot(store.into_medium());
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap().0, vec![11]);
}

#[test]
fn power_loss_poisons_the_store_until_reboot() {
    let mut rng = entropy(21);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n, false);
    assert_eq!(
        store
            .commit_session::<SeqEntropy>(0, b"x", None, None)
            .unwrap_err(),
        StoreError::Medium(MediumError::PowerLoss)
    );
    assert_eq!(
        store
            .commit_session::<SeqEntropy>(0, b"y", None, None)
            .unwrap_err(),
        StoreError::Medium(MediumError::PowerLoss)
    );
    let (mut store, _) = boot(store.into_medium().reboot());
    let mut rng = entropy(22);
    store
        .commit_session(0, b"after", None, Some(&mut rng))
        .unwrap();
    assert_eq!(store.load_session(0).unwrap().0, b"after");
}

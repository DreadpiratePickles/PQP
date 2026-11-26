//! Milestone M1, read against the frozen specification.
#![allow(dead_code)]

use cairn_conformance::spec;
use cairn_primitives::{
    aead, hash::sha256, hkdf_expand_sha256, hkdf_extract_sha256, CheckedEntropy, Entropy,
    PrimError, SecretBytes,
};
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::{open_record, seal_record};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SessionTable, Store, StoreError, KEY_SLOT_LEN,
    MAX_SESSIONS, RECORD_HEADER_LEN,
};

struct SeqEntropy {
    next: u128,
}

impl SeqEntropy {
    fn new(start: u128) -> Self {
        Self { next: start }
    }
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            let bytes = state.to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
            state = state
                .wrapping_mul(0x6C62_272E_EB0B_7A5D)
                .wrapping_add(0x9E37);
        }
        Ok(())
    }
}

struct FailEntropy;

impl Entropy for FailEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        out.fill(0);
        Err(PrimError::Entropy)
    }
}

fn entropy(start: u128) -> CheckedEntropy<SeqEntropy> {
    CheckedEntropy::new(SeqEntropy::new(start))
}

fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x22; 32];
    out[0] = n;
    out[31] = n.wrapping_add(4);
    out
}

fn roomy() -> MemMedium {
    MemMedium::new(8, 16)
}

fn fresh() -> (Store<MemMedium>, CheckedEntropy<SeqEntropy>) {
    let mut rng = entropy(3);
    let store = Store::format_keeping(roomy(), &mut rng).expect("format");
    (store, rng)
}

fn reboot(store: Store<MemMedium>) -> Store<MemMedium> {
    let mut rng = entropy(800);
    Store::boot_keeping(store.into_medium().reboot(), &mut rng)
        .expect("boot")
        .0
}

fn label(tail: &str) -> Vec<u8> {
    spec::labels()
        .into_iter()
        .find(|item| item.ends_with(tail))
        .unwrap_or_else(|| panic!("registry has no label ending in {tail}"))
        .into_bytes()
}

fn failure(id: &str) -> Vec<String> {
    spec::table_after("§13")
        .into_iter()
        .find(|row| row.cells[0] == id)
        .unwrap_or_else(|| panic!("§13 has no {id}"))
        .cells
}

fn contact_limit() -> usize {
    let value = spec::suite_constant("Contact limit");
    let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse()
        .expect("contact limit starts with an integer")
}

fn highest<'a>(
    slots: impl Iterator<Item = &'a (cairn_store::SlotAddr, [u8; KEY_SLOT_LEN])>,
    record_id: u16,
) -> cairn_store::keyring::DecodedSlot {
    slots
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .max_by_key(|slot| slot.generation)
        .unwrap_or_else(|| panic!("no key for {record_id}"))
}

fn expand(key: &SecretBytes<32>, info: &[u8]) -> SecretBytes<32> {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(key, info, &mut out).expect("expand");
    SecretBytes::new(out)
}

pub fn m1_slot_codec_and_check() {
    assert_eq!(KEY_SLOT_LEN, spec::frame_total("wrap key slot"));
    let fields = spec::frame_fields("wrap key slot");
    assert_eq!(fields[0].0, "record_id");
    let key = SecretBytes::new([0x5a; 32]);
    let slot = encode_slot(3, 7, &key);
    assert_eq!(&slot[..fields[0].1], &3u16.to_be_bytes());
    let mut offset = 0;
    for (name, len) in &fields {
        let end = offset + len;
        match name.as_str() {
            "record_id" => assert_eq!(&slot[offset..end], &3u16.to_be_bytes()),
            "generation" => assert_eq!(&slot[offset..end], &7u64.to_be_bytes()),
            "wrap_key" => assert_eq!(&slot[offset..end], key.expose()),
            "check" => {
                let hash = sha256(&[
                    label("/store/slot").as_slice(),
                    &3u16.to_be_bytes(),
                    &7u64.to_be_bytes(),
                    key.expose(),
                ]);
                assert_eq!(&slot[offset..end], &hash[..*len]);
            }
            other => panic!("unexpected slot field {other}"),
        }
        offset = end;
    }
    assert_eq!(offset, KEY_SLOT_LEN);
    let mut bad = slot;
    bad[KEY_SLOT_LEN - 1] ^= 1;
    assert!(decode_slot(&bad).is_none());
}

pub fn m1_record_codec() {
    let fields = spec::frame_fields("state record");
    let total = spec::frame_total("state record");
    let tag = fields
        .iter()
        .find(|(name, _)| name == "aead_tag")
        .expect("aead_tag")
        .1;
    assert_eq!(RECORD_HEADER_LEN, total - tag);
    let key = SecretBytes::new([0x3c; 32]);
    let frame = seal_record(4, 9, &key, b"state").expect("seal");
    assert_eq!(frame.len(), total + b"state".len());
    let mut aad = label("/store/record");
    aad.push(0x01);
    aad.extend_from_slice(&4u16.to_be_bytes());
    aad.extend_from_slice(&9u64.to_be_bytes());
    assert!(aead::open(&key, &[0u8; 12], &aad, &frame[RECORD_HEADER_LEN..]).is_ok());
    assert!(aead::open(&key, &[1u8; 12], &aad, &frame[RECORD_HEADER_LEN..]).is_err());
    let mut bad = frame.clone();
    bad[RECORD_HEADER_LEN] ^= 1;
    assert!(open_record(&bad, &key).is_none());
}

pub fn m1_torn_slot_is_invalid() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"kept", b"c", &mut rng)
        .expect("create");
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n, true);
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"new", None, None),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let store = reboot(store);
    assert_eq!(store.load_session(0).expect("load").0, b"kept");
}

pub fn m1_ratchet_ordinary() {
    let info = label("/store/next");
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let before = highest(store.medium().key_slots().expect("ring").iter(), 1);
    store
        .commit_session::<SeqEntropy>(0, b"h2", None, None)
        .expect("commit");
    let after = highest(store.medium().key_slots().expect("ring").iter(), 1);
    assert_eq!(after.key.expose(), expand(&before.key, &info).expose());
    assert_eq!(after.generation, before.generation + 1);
}

pub fn m1_ratchet_reseed() {
    let info = label("/store/next");
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let before = highest(store.medium().key_slots().expect("ring").iter(), 1);
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
    let mut reseed = CheckedEntropy::new(Recording {
        inner: SeqEntropy::new(40),
        log: std::rc::Rc::clone(&log),
    });
    store
        .commit_session(0, b"h2", None, Some(&mut reseed))
        .expect("reseed");
    let ikm = log.borrow().last().expect("draw").clone();
    let prk = hkdf_extract_sha256(before.key.expose(), &ikm);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&prk, &info, &mut expect).expect("expand");
    let after = highest(store.medium().key_slots().expect("ring").iter(), 1);
    assert_eq!(after.key.expose(), &expect);
    assert_ne!(after.key.expose(), expand(&before.key, &info).expose());
}

struct Recording {
    inner: SeqEntropy,
    log: std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>,
}

impl Entropy for Recording {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.inner.fill(out)?;
        self.log.borrow_mut().push(out.to_vec());
        Ok(())
    }
}

pub fn m1_reseed_falls_back_when_entropy_fails() {
    let info = label("/store/next");
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let before = highest(store.medium().key_slots().expect("ring").iter(), 1);
    let mut failing = CheckedEntropy::new(FailEntropy);
    store
        .commit_session(0, b"h2", None, Some(&mut failing))
        .expect("fallback");
    let after = highest(store.medium().key_slots().expect("ring").iter(), 1);
    assert_eq!(after.key.expose(), expand(&before.key, &info).expose());
}

pub fn m1_cold_key() {
    let info = label("/store/cold");
    let (mut store, mut rng) = fresh();
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Pending,
            b"h",
            b"cold-body",
            &mut rng,
        )
        .expect("create");
    let hot = highest(store.medium().key_slots().expect("ring").iter(), 1);
    let stored = store
        .medium()
        .read_record(2, RecordSlot::A)
        .expect("record")
        .expect("cold record");
    let opened = open_record(&stored, &expand(&hot.key, &info)).expect("cold key opens the record");
    assert_eq!(opened.plaintext, b"cold-body");
}

pub fn m1_commit_order() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let mark = store.medium().op_log().len();
    store
        .commit_session::<SeqEntropy>(0, b"n", Some(b"c2"), None)
        .expect("commit");
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { complete: true, .. }));
    assert!(matches!(
        ops[1],
        MemOp::WriteRecord {
            record_id: 2,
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
}

pub fn m1_new_slot_in_other_sector() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let before = store.medium().key_slots().expect("ring");
    let old = before.iter().find_map(|(addr, bytes)| {
        decode_slot(bytes)
            .filter(|slot| slot.record_id == 1)
            .map(|_| *addr)
    });
    store
        .commit_session::<SeqEntropy>(0, b"n", None, None)
        .expect("commit");
    let after = store.medium().key_slots().expect("ring");
    let new = after.iter().find_map(|(addr, bytes)| {
        let slot = decode_slot(bytes)?;
        (slot.record_id == 1 && slot.generation > 0).then_some(*addr)
    });
    assert_ne!(old.expect("old").sector, new.expect("new").sector);
}

pub fn m1_loaded_record_never_overwritten() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let a = store
        .medium()
        .read_record(1, RecordSlot::A)
        .expect("record");
    let b = store
        .medium()
        .read_record(1, RecordSlot::B)
        .expect("record");
    store
        .commit_session::<SeqEntropy>(0, b"n", None, None)
        .expect("commit");
    let same_a = store
        .medium()
        .read_record(1, RecordSlot::A)
        .expect("record")
        == a;
    let same_b = store
        .medium()
        .read_record(1, RecordSlot::B)
        .expect("record")
        == b;
    assert!(same_a ^ same_b);
}

pub fn m1_boot_loads_highest_loadable() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"v0", b"c", &mut rng)
        .expect("create");
    store
        .commit_session::<SeqEntropy>(0, b"v1", None, None)
        .expect("commit");
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"v2", None, None)
        .is_err());
    let medium = store.into_medium().reboot();
    let start = medium.mutations();
    let mut armed = medium;
    armed.fail_at(start + 4, false);
    let mut boot_rng = entropy(90);
    let failed = Store::boot_keeping(armed, &mut boot_rng).expect_err("injected loss");
    assert_eq!(failed.error, StoreError::Medium(MediumError::PowerLoss));
    let mut again = entropy(91);
    let (store, report) =
        Store::boot_keeping(failed.medium.reboot(), &mut again).expect("recovery");
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).expect("load").0, b"v1");
}

pub fn m1_boot_commits_before_anything_else() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let mark = store.medium().op_log().len();
    let store = reboot(store);
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[1], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[2], MemOp::DestroyKeySlot { .. }));
    assert!(ops
        .iter()
        .skip(3)
        .any(|op| matches!(op, MemOp::WriteRecord { record_id: 1, .. })));
}

pub fn m1_boot_destroys_lower_and_invalid_slots() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let mut junk = [0xab; KEY_SLOT_LEN];
    junk[..2].copy_from_slice(&0u16.to_be_bytes());
    store
        .medium_mut()
        .write_key_slot(&junk, None)
        .expect("plant");
    let store = reboot(store);
    assert!(store
        .medium()
        .dump()
        .windows(KEY_SLOT_LEN)
        .all(|window| window != junk));
    let generations: Vec<u64> = store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == 0)
        .map(|slot| slot.generation)
        .collect();
    assert_eq!(generations.len(), 1, "lower global keys survive boot");
}

pub fn m1_boot_destroys_unlisted_records() {
    let row = failure("S-03");
    assert!(row[3].to_lowercase().contains("destroy") || row[4].to_lowercase().contains("none"));
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 2, false);
    assert!(store.delete_session(0, &mut rng).is_err());
    let mut boot_rng = entropy(70);
    let (store, report) =
        Store::boot_keeping(store.into_medium().reboot(), &mut boot_rng).expect("boot");
    assert!(
        report.destroyed_unlisted.contains(&1) || report.destroyed_unlisted.contains(&2),
        "{report:?}"
    );
    assert!(matches!(
        store.load_session(0),
        Err(StoreError::NoSuchSession)
    ));
}

pub fn m1_create_order_and_cleanup() {
    let row = failure("P-15");
    assert!(row.iter().any(|cell| cell.contains("destroy")
        || cell.contains("flight 4")
        || cell.contains("Pending")));
    let (mut store, mut rng) = fresh();
    let mark = store.medium().op_log().len();
    store
        .create_session(0, fp(1), SessionStatus::Halted, b"h", b"c", &mut rng)
        .expect("create");
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[1], MemOp::WriteRecord { record_id: 2, .. }));
    assert!(matches!(ops[2], MemOp::WriteRecord { record_id: 1, .. }));
    assert!(matches!(ops[3], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[4], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[5], MemOp::DestroyKeySlot { .. }));

    let mut tiny = entropy(11);
    let mut store = Store::format_keeping(MemMedium::new(2, 1), &mut tiny).expect("format");
    let error = store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut tiny)
        .expect_err("full");
    assert_eq!(error, StoreError::Medium(MediumError::NoErasedLocation));
    assert!(store.table().entries.iter().all(Option::is_none));
}

pub fn m1_delete_order() {
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    let mark = store.medium().op_log().len();
    store.delete_session(0, &mut rng).expect("delete");
    let ops = &store.medium().op_log()[mark..];
    assert!(matches!(ops[0], MemOp::WriteKeySlot { .. }));
    assert!(matches!(ops[1], MemOp::WriteRecord { record_id: 0, .. }));
    assert!(matches!(ops[2], MemOp::DestroyKeySlot { .. }));
    assert!(matches!(ops.last(), Some(MemOp::DestroyKeySlot { .. })));
    assert!(matches!(
        store.load_session(0),
        Err(StoreError::NoSuchSession)
    ));
}

pub fn m1_global_commit_always_reseeds() {
    let info = label("/store/next");
    let (mut store, _rng) = fresh();
    let old = highest(store.medium().key_slots().expect("ring").iter(), 0);
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
    let mut reseed = CheckedEntropy::new(Recording {
        inner: SeqEntropy::new(15),
        log: std::rc::Rc::clone(&log),
    });
    let mut table = SessionTable::empty();
    table.settings = b"s".to_vec();
    store.commit_table(&table, &mut reseed).expect("commit");
    let ikm = log.borrow().last().expect("draw").clone();
    let prk = hkdf_extract_sha256(old.key.expose(), &ikm);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&prk, &info, &mut expect).expect("expand");
    let now = highest(store.medium().key_slots().expect("ring").iter(), 0);
    assert_eq!(now.key.expose(), &expect);
    assert_ne!(now.key.expose(), expand(&old.key, &info).expose());
}

pub fn m1_s13_s_01() {
    let row = failure("S-01");
    assert!(row[4].to_lowercase().contains("lost") || row[3].to_lowercase().contains("lost"));
    let mut rng = entropy(20);
    assert_eq!(
        Store::boot_keeping(MemMedium::new(4, 4), &mut rng)
            .expect_err("empty")
            .error,
        StoreError::Lost
    );
    let (mut store, mut rng) = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"gone", b"c", &mut rng)
        .expect("create");
    store
        .create_session(1, fp(2), SessionStatus::Pending, b"stay", b"c2", &mut rng)
        .expect("create");
    store
        .medium_mut()
        .destroy_record(1, RecordSlot::A)
        .expect("destroy");
    store
        .medium_mut()
        .destroy_record(1, RecordSlot::B)
        .expect("destroy");
    let mut boot_rng = entropy(21);
    let (store, report) = Store::boot_keeping(store.into_medium(), &mut boot_rng).expect("boot");
    assert_eq!(report.lost_sessions, vec![0]);
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
    assert_eq!(store.load_session(1).expect("peer").0, b"stay");
    assert_eq!(MAX_SESSIONS, contact_limit());
}

pub fn m1_s13_s_02() {
    let row = failure("S-02");
    assert!(row[3].to_lowercase().contains("lost") || row[2].to_lowercase().contains("parse"));
    let (store, _rng) = fresh();
    let slot = highest(store.medium().key_slots().expect("ring").iter(), 0);
    // The table's version byte 0x01, then bytes that are not a table (S-02).
    // Until ruling U7-S1 of 2026-11-26 the plaintext was `b"not-a-table"`,
    // whose first byte is now an unknown inner version (`Unavailable`).
    let frame = seal_record(0, slot.generation, &slot.key, b"\x01not-a-table").expect("seal");
    let mut medium = store.into_medium();
    medium
        .write_record(0, RecordSlot::A, &frame)
        .expect("overwrite");
    let mut rng = entropy(22);
    assert_eq!(
        Store::boot_keeping(medium, &mut rng)
            .expect_err("parse")
            .error,
        StoreError::Parse
    );
}

pub fn m1_s13_s_03() {
    let _ = failure("S-03");
    m1_boot_destroys_lower_and_invalid_slots();
}

pub fn m1_s13_s_04() {
    let row = failure("S-04");
    assert!(row[3].to_lowercase().contains("nothing") || row[4].to_lowercase().contains("none"));
    let mut rng = entropy(23);
    let store = Store::format_keeping(MemMedium::new(2, 1), &mut rng).expect("format");
    let mut medium = store.into_medium();
    // A valid global slot of a higher generation that opens no record: boot
    // loads generation 0, and its commit may use neither sector. Until
    // ruling U7-S5 of 2026-11-26 the blocker was an unlisted slot (record
    // 99), which boot now destroys to make room.
    let blocker = encode_slot(0, 5, &SecretBytes::new([0x44; 32]));
    medium.write_key_slot(&blocker, None).expect("block");
    let before = medium.dump();
    let kept = Store::boot_keeping(medium, &mut rng).expect_err("no slot");
    assert_eq!(kept.error, StoreError::BootCommit);
    assert_eq!(kept.medium.dump(), before);
}

pub fn power_loss_at_every_mutation() {
    // The 40-commit run is `cairn-store`'s test of the same name, which `make verify`
    // runs. This oracle runs every mutation of a shorter script that still creates,
    // reseeds, changes a cold record, deletes and boots.
    let total = script(None).expect("clean").medium().mutations();
    for torn in [false, true] {
        for index in 0..total {
            let failure = script(Some((index, torn))).expect_err("fault");
            assert_eq!(failure.error, StoreError::Medium(MediumError::PowerLoss));
            let mut rng = entropy(600);
            let booted = Store::boot_keeping(failure.medium.reboot(), &mut rng);
            match booted {
                Err(kept) => assert_eq!(kept.error, StoreError::Lost),
                Ok((_store, report)) => assert!(report.lost_sessions.is_empty(), "{report:?}"),
            }
        }
    }
}

pub fn destroyed_keys_are_not_in_the_dump() {
    let store = script(None).expect("clean");
    let dump = store.medium().dump();
    let mut current = std::collections::BTreeMap::<u16, u64>::new();
    for (_, bytes) in store.medium().key_slots().expect("ring") {
        if let Some(slot) = decode_slot(&bytes) {
            current
                .entry(slot.record_id)
                .and_modify(|g| *g = (*g).max(slot.generation))
                .or_insert(slot.generation);
        }
    }
    for op in store.medium().op_log() {
        let MemOp::WriteKeySlot {
            bytes,
            complete: true,
            ..
        } = op
        else {
            continue;
        };
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        if current.get(&slot.record_id) == Some(&slot.generation) {
            continue;
        }
        let key = slot.key.expose();
        assert!(dump.windows(key.len()).all(|window| window != key));
    }
}

struct Kept {
    error: StoreError,
    medium: MemMedium,
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kept")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

fn script(fault: Option<(u64, bool)>) -> Result<Store<MemMedium>, Kept> {
    let mut medium = MemMedium::new(4, 8);
    if let Some((index, torn)) = fault {
        medium.fail_at(index, torn);
    }
    let mut rng = entropy(4);
    let mut store = match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => {
            return Err(Kept {
                error: kept.error,
                medium: kept.medium,
            })
        }
    };
    if let Err(error) = store.create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
    {
        return Err(Kept {
            error,
            medium: store.into_medium(),
        });
    }
    for step in 0..4u8 {
        let hot = vec![step];
        let result = if step % 2 == 0 {
            store.commit_session(0, &hot, Some(&vec![step]), Some(&mut rng))
        } else {
            store.commit_session::<SeqEntropy>(0, &hot, None, None)
        };
        if let Err(error) = result {
            return Err(Kept {
                error,
                medium: store.into_medium(),
            });
        }
    }
    if let Err(error) = store.delete_session(0, &mut rng) {
        return Err(Kept {
            error,
            medium: store.into_medium(),
        });
    }
    match Store::boot_keeping(store.into_medium(), &mut rng) {
        Ok((store, _)) => Ok(store),
        Err(kept) => Err(Kept {
            error: kept.error,
            medium: kept.medium,
        }),
    }
}

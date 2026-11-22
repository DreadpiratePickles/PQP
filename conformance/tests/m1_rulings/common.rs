//! Instruments shared by the two M1 rulings targets (`m1_rulings` and
//! `m1_rulings_reads`).
//!
//! Everything a test expects is computed here from the specification (sizes,
//! labels, the slot check, the record frame, the key ratchet) or from literal
//! inputs the test chose. Nothing asks the store what it did: the store's
//! output is only ever the thing compared against these values.
//!
//! This file never calls a read method of the `Medium` trait itself. It reads
//! the medium through three adapters each target's `support` module defines
//! (`ring`, `read_slot`, `record_list`), so the same views serve the present
//! trait and the fallible one proposed in `stages/02_build/loop/m1_rulings/API.md`.
//!
//! Failing assertions never print key material or a flash image: `Slot`,
//! `Material` and `Snap` print lengths and a short SHA-256 digest only.
#![allow(dead_code)]

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use cairn_conformance::spec;
use cairn_primitives::{
    aead, hash::sha256, hkdf_expand_sha256, hkdf_extract_sha256, CheckedEntropy, Entropy,
    PrimError, SecretBytes,
};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{
    BootReport, KeptMedium, Medium, RecordSlot, SessionStatus, SlotAddr, Store, StoreError,
    KEY_SLOT_LEN,
};

use crate::support::{read_slot, ring};

// ---------------------------------------------------------------- entropy

/// Deterministic test entropy: never the same 32 bytes twice for one seed.
pub struct Seq {
    next: u128,
}

impl Entropy for Seq {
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

pub fn rng(seed: u128) -> CheckedEntropy<Seq> {
    CheckedEntropy::new(Seq { next: seed << 32 })
}

/// Entropy that keeps a copy of every draw, so a test knows what the RNG gave.
pub struct Recording {
    inner: Seq,
    pub log: DrawLog,
}

/// Every draw a [`Recording`] source made, in order.
pub type DrawLog = Rc<RefCell<Vec<Vec<u8>>>>;

pub fn recording(seed: u128) -> (CheckedEntropy<Recording>, DrawLog) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let source = Recording {
        inner: Seq { next: seed << 32 },
        log: Rc::clone(&log),
    };
    (CheckedEntropy::new(source), log)
}

impl Entropy for Recording {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.inner.fill(out)?;
        self.log.borrow_mut().push(out.to_vec());
        Ok(())
    }
}

/// Every byte the RNG gave, in draw order, as one stream. How the store split
/// its requests into `fill` calls is not the specification's concern.
pub fn joined(log: &DrawLog) -> Vec<u8> {
    log.borrow().concat()
}

/// Deterministic noise for filling a medium ("random bytes").
pub fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

pub fn noise32(seed: u64) -> [u8; 32] {
    noise(seed, 32).try_into().expect("32 bytes")
}

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x5c; 32];
    out[0] = n;
    out[31] = n ^ 0xa5;
    out
}

// ---------------------------------------------------------------- redacted output

/// Prints a byte string as its length and the first four bytes of its
/// SHA-256, never the bytes.
pub struct Digest<'a>(pub &'a [u8]);

impl fmt::Debug for Digest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hash = sha256(&[self.0]);
        write!(
            f,
            "<{} bytes, sha256 {:02x}{:02x}{:02x}{:02x}..>",
            self.0.len(),
            hash[0],
            hash[1],
            hash[2],
            hash[3]
        )
    }
}

// ---------------------------------------------------------------- specification

pub fn label(tail: &str) -> Vec<u8> {
    let found: Vec<String> = spec::labels()
        .into_iter()
        .filter(|item| item.ends_with(tail))
        .collect();
    assert_eq!(found.len(), 1, "registry: one label ending in {tail}");
    found[0].clone().into_bytes()
}

/// Byte widths of the four fields of "Frame: wrap key slot", in table order.
pub fn slot_fields() -> [usize; 4] {
    let fields = spec::frame_fields("wrap key slot");
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["record_id", "generation", "wrap_key", "check"]);
    assert_eq!(KEY_SLOT_LEN, spec::frame_total("wrap key slot"));
    [fields[0].1, fields[1].1, fields[2].1, fields[3].1]
}

/// Byte widths of version, record_id, generation and aead_tag of "Frame: state record".
fn record_fields() -> (usize, usize, usize, usize) {
    let fields = spec::frame_fields("state record");
    let width = |name: &str| {
        fields
            .iter()
            .find(|(field, _)| field == name)
            .unwrap_or_else(|| panic!("state record has no {name}"))
            .1
    };
    (
        width("version"),
        width("record_id"),
        width("generation"),
        width("aead_tag"),
    )
}

/// Length of the record frame's header (version, record_id, generation).
pub fn header_len() -> usize {
    let (v, r, g, _) = record_fields();
    v + r + g
}

/// The record `version` value of this specification: the Description cell of
/// the `version` row of "Frame: state record" (`0x01`).
pub fn known_version() -> u8 {
    let row = spec::table_after("Frame: state record")
        .into_iter()
        .find(|row| row.cells[0] == "version")
        .expect("state record has a version row");
    let text = row.cells[2].trim();
    let hex = text.strip_prefix("0x").expect("version is written as 0x..");
    u8::from_str_radix(hex, 16).expect("version is a hex byte")
}

pub fn key_width() -> usize {
    slot_fields()[2]
}

/// §8: "nonce = 12 zero bytes". The length is the nonce entry of the §2 row
/// "AES-256-GCM-SIV key, nonce, tag".
fn record_nonce() -> Vec<u8> {
    let sizes = spec::suite_sizes("AES-256-GCM-SIV key, nonce, tag");
    assert_eq!(sizes.len(), 3, "key, nonce and tag sizes");
    vec![0u8; sizes[1]]
}

// ---------------------------------------------------------------- slot codec (§8)

#[derive(Clone, PartialEq, Eq)]
pub struct Slot {
    pub record_id: u16,
    pub generation: u64,
    pub key: [u8; 32],
}

impl fmt::Debug for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Slot")
            .field("record_id", &self.record_id)
            .field("generation", &self.generation)
            .field("key", &Digest(&self.key))
            .finish()
    }
}

fn check_of(record_id: u16, generation: u64, key: &[u8]) -> Vec<u8> {
    let width = slot_fields()[3];
    let hash = sha256(&[
        label("/store/slot").as_slice(),
        &record_id.to_be_bytes(),
        &generation.to_be_bytes(),
        key,
    ]);
    hash[..width].to_vec()
}

/// A valid slot image, built from §8 alone.
pub fn slot_image(record_id: u16, generation: u64, key: &[u8; 32]) -> [u8; KEY_SLOT_LEN] {
    let [r, g, k, _] = slot_fields();
    assert_eq!(k, 32);
    let mut out = [0u8; KEY_SLOT_LEN];
    out[..r].copy_from_slice(&record_id.to_be_bytes());
    out[r..r + g].copy_from_slice(&generation.to_be_bytes());
    out[r + g..r + g + k].copy_from_slice(key);
    out[r + g + k..].copy_from_slice(&check_of(record_id, generation, key));
    out
}

/// An image that claims `record_id` and whose check does not match.
pub fn invalid_image(record_id: u16, seed: u64) -> [u8; KEY_SLOT_LEN] {
    let mut image: [u8; KEY_SLOT_LEN] = noise(seed, KEY_SLOT_LEN).try_into().expect("slot");
    image[..2].copy_from_slice(&record_id.to_be_bytes());
    assert!(parse_slot(&image).is_none(), "fixture: an invalid slot");
    image
}

/// The slot if its check matches (a valid slot), else `None`.
pub fn parse_slot(bytes: &[u8; KEY_SLOT_LEN]) -> Option<Slot> {
    let [r, g, k, _] = slot_fields();
    let record_id = u16::from_be_bytes(bytes[..r].try_into().ok()?);
    let generation = u64::from_be_bytes(bytes[r..r + g].try_into().ok()?);
    let key: [u8; 32] = bytes[r + g..r + g + k].try_into().ok()?;
    (bytes[r + g + k..] == check_of(record_id, generation, &key)[..]).then_some(Slot {
        record_id,
        generation,
        key,
    })
}

/// The `wrap_key` field of an image, valid or not.
pub fn key_field(bytes: &[u8; KEY_SLOT_LEN]) -> &[u8] {
    let [r, g, k, _] = slot_fields();
    &bytes[r + g..r + g + k]
}

/// The record id a slot image names in its first field, valid or not.
pub fn claimed_id(bytes: &[u8; KEY_SLOT_LEN]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

/// A programmed slot that has not been destroyed. The in-memory medium shows a
/// destroyed slot as all zero (case a of "Destroying a key slot").
pub fn is_present(bytes: &[u8; KEY_SLOT_LEN]) -> bool {
    bytes.iter().any(|byte| *byte != 0) && bytes.iter().any(|byte| *byte != 0xff)
}

// ---------------------------------------------------------------- record frame (§8)

fn record_aad(version: u8, record_id: u16, generation: u64) -> Vec<u8> {
    let mut aad = label("/store/record");
    aad.push(version);
    aad.extend_from_slice(&record_id.to_be_bytes());
    aad.extend_from_slice(&generation.to_be_bytes());
    aad
}

/// A state-record frame with any version byte, sealed as §8 says.
pub fn frame_seal(
    version: u8,
    record_id: u16,
    generation: u64,
    key: &[u8; 32],
    plaintext: &[u8],
) -> Vec<u8> {
    let aad = record_aad(version, record_id, generation);
    let nonce = record_nonce();
    let nonce = nonce
        .as_slice()
        .try_into()
        .expect("the AEAD's nonce length is the specification's");
    let sealed = aead::try_seal(&SecretBytes::new(*key), nonce, &aad, plaintext)
        .expect("seal a test record");
    let mut out = vec![version];
    out.extend_from_slice(&record_id.to_be_bytes());
    out.extend_from_slice(&generation.to_be_bytes());
    out.extend_from_slice(&sealed);
    out
}

/// (version, record_id, generation) of a frame, read without opening it.
pub fn frame_header(bytes: &[u8]) -> Option<(u8, u16, u64)> {
    if bytes.len() < header_len() {
        return None;
    }
    let (v, r, _, _) = record_fields();
    let record_id = u16::from_be_bytes(bytes[v..v + r].try_into().ok()?);
    let generation = u64::from_be_bytes(bytes[v + r..header_len()].try_into().ok()?);
    Some((bytes[0], record_id, generation))
}

/// The plaintext if the frame opens under `key` with its own header as AAD.
pub fn frame_open(bytes: &[u8], key: &[u8; 32]) -> Option<Vec<u8>> {
    let (version, record_id, generation) = frame_header(bytes)?;
    let (_, _, _, tag) = record_fields();
    if bytes.len() < header_len() + tag {
        return None;
    }
    let aad = record_aad(version, record_id, generation);
    let nonce = record_nonce();
    let nonce = nonce
        .as_slice()
        .try_into()
        .expect("the AEAD's nonce length is the specification's");
    aead::open(&SecretBytes::new(*key), nonce, &aad, &bytes[header_len()..]).ok()
}

// ---------------------------------------------------------------- key ratchet (§8)

fn expand(key: &[u8; 32], info: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).expect("expand");
    out
}

/// `wk_(g+1) = Expand(wk_g, "cairn/v1/store/next", 32)`.
pub fn next_ordinary(key: &[u8; 32]) -> [u8; 32] {
    expand(key, &label("/store/next"))
}

/// `wk_(g+1) = Expand(HKDF-Extract(salt = wk_g, IKM), "cairn/v1/store/next", 32)`.
pub fn next_reseeded(key: &[u8; 32], ikm: &[u8]) -> [u8; 32] {
    let prk = hkdf_extract_sha256(key, ikm);
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&prk, &label("/store/next"), &mut out).expect("expand");
    out
}

/// `Expand(wk_(g+1), "cairn/v1/store/cold", 32)`.
pub fn cold_key_of(key: &[u8; 32]) -> [u8; 32] {
    expand(key, &label("/store/cold"))
}

// ---------------------------------------------------------------- record ids (§8)

pub const GLOBAL: u16 = 0;

pub fn hot(s: u8) -> u16 {
    2 * u16::from(s) + 1
}

pub fn cold(s: u8) -> u16 {
    2 * u16::from(s) + 2
}

/// Sessions per node, from §2.
pub fn contact_limit() -> usize {
    let value = spec::suite_constant("Contact limit");
    let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().expect("contact limit is an integer")
}

// ---------------------------------------------------------------- medium views

/// Valid slots on the medium, by the specification's check.
pub fn valid_slots<M: Medium>(medium: &M) -> Vec<(SlotAddr, Slot)> {
    ring(medium)
        .iter()
        .filter_map(|(addr, bytes)| parse_slot(bytes).map(|slot| (*addr, slot)))
        .collect()
}

pub fn valid_slots_of<M: Medium>(medium: &M, record_id: u16) -> Vec<(SlotAddr, Slot)> {
    let mut found: Vec<(SlotAddr, Slot)> = valid_slots(medium)
        .into_iter()
        .filter(|(_, slot)| slot.record_id == record_id)
        .collect();
    found.sort_by_key(|(_, slot)| slot.generation);
    found
}

/// The one valid slot of `record_id` at the highest generation.
pub fn top_slot<M: Medium>(medium: &M, record_id: u16) -> Slot {
    valid_slots_of(medium, record_id)
        .pop()
        .unwrap_or_else(|| panic!("no valid slot of record {record_id}"))
        .1
}

/// Every present (programmed, not destroyed) slot image, valid or not.
pub fn present_slots<M: Medium>(medium: &M) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])> {
    ring(medium)
        .into_iter()
        .filter(|(_, bytes)| is_present(bytes))
        .collect()
}

/// Every present slot image that names `record_id`.
pub fn present_images<M: Medium>(medium: &M, record_id: u16) -> Vec<[u8; KEY_SLOT_LEN]> {
    let mut found: Vec<[u8; KEY_SLOT_LEN]> = present_slots(medium)
        .into_iter()
        .filter(|(_, bytes)| claimed_id(bytes) == record_id)
        .map(|(_, bytes)| bytes)
        .collect();
    found.sort_unstable();
    found
}

/// Where the present slot with exactly these bytes is now.
pub fn address_of<M: Medium>(medium: &M, image: &[u8; KEY_SLOT_LEN]) -> SlotAddr {
    ring(medium)
        .into_iter()
        .find(|(_, bytes)| bytes == image)
        .map(|(addr, _)| addr)
        .expect("the slot is on the medium")
}

pub fn records_of<M: Medium>(medium: &M, record_id: u16) -> [Option<Vec<u8>>; 2] {
    [
        read_slot(medium, record_id, RecordSlot::A),
        read_slot(medium, record_id, RecordSlot::B),
    ]
}

pub fn has_no_record<M: Medium>(medium: &M, record_id: u16) -> bool {
    records_of(medium, record_id).iter().all(Option::is_none)
}

/// What the medium holds for some record ids: present slot images and record
/// slots. Two equal values mean nothing of those ids was written or destroyed.
#[derive(Clone, PartialEq, Eq)]
pub struct Material {
    slots: Vec<(u16, Vec<[u8; KEY_SLOT_LEN]>)>,
    records: Vec<(u16, [Option<Vec<u8>>; 2])>,
}

impl fmt::Debug for Material {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = f.debug_list();
        for (id, images) in &self.slots {
            let flat: Vec<u8> = images.concat();
            list.entry(&format_args!(
                "id {id}: {} key slots {:?}",
                images.len(),
                Digest(&flat)
            ));
        }
        for (id, slots) in &self.records {
            for (name, bytes) in ["A", "B"].iter().zip(slots.iter()) {
                match bytes {
                    Some(bytes) => list.entry(&format_args!("id {id} {name}: {:?}", Digest(bytes))),
                    None => list.entry(&format_args!("id {id} {name}: none")),
                };
            }
        }
        list.finish()
    }
}

pub fn material<M: Medium>(medium: &M, ids: &[u16]) -> Material {
    Material {
        slots: ids
            .iter()
            .map(|id| (*id, present_images(medium, *id)))
            .collect(),
        records: ids
            .iter()
            .map(|id| (*id, records_of(medium, *id)))
            .collect(),
    }
}

/// True when `needle` occurs anywhere in `hay`.
pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|window| window == needle)
}

/// The flash image and its mutation count: equal snapshots mean nothing changed.
#[derive(PartialEq, Eq)]
pub struct Snap {
    pub dump: Vec<u8>,
    pub mutations: u64,
    pub ops: usize,
}

impl fmt::Debug for Snap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snap")
            .field("dump", &Digest(&self.dump))
            .field("mutations", &self.mutations)
            .field("ops", &self.ops)
            .finish()
    }
}

pub fn snap(medium: &MemMedium) -> Snap {
    Snap {
        dump: medium.dump(),
        mutations: medium.mutations(),
        ops: medium.op_log().len(),
    }
}

/// Keys of every complete key-slot program in the log, by (record id, generation).
pub fn written_keys(medium: &MemMedium) -> Vec<Slot> {
    medium
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteKeySlot {
                bytes,
                complete: true,
                ..
            } => parse_slot(bytes),
            _ => None,
        })
        .collect()
}

/// The programmed part of the key field of every torn key-slot program in
/// the log (a torn program leaves its first bytes and erased bytes after).
pub fn torn_key_parts(medium: &MemMedium) -> Vec<Vec<u8>> {
    medium
        .op_log()
        .iter()
        .filter_map(|op| match op {
            MemOp::WriteKeySlot {
                bytes,
                complete: false,
                ..
            } => {
                let key = key_field(bytes);
                let programmed: Vec<u8> = key.iter().copied().take_while(|b| *b != 0xff).collect();
                // Too short a fragment would match by chance.
                (programmed.len() >= 8).then_some(programmed)
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------- calls

/// Which mutating call of the medium a fault hit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    WriteKey(u16),
    DestroyKey(u16),
    WriteRecord(u16),
    DestroyRecord(u16),
}

impl Call {
    pub fn id(self) -> u16 {
        match self {
            Call::WriteKey(id)
            | Call::DestroyKey(id)
            | Call::WriteRecord(id)
            | Call::DestroyRecord(id) => id,
        }
    }

    pub fn is_write(self) -> bool {
        matches!(self, Call::WriteKey(_) | Call::WriteRecord(_))
    }
}

// ---------------------------------------------------------------- store fixtures

/// A store on a roomy medium (no sector reclaim in the tests' short scripts).
pub fn roomy() -> MemMedium {
    MemMedium::new(6, 24)
}

pub fn formatted(medium: MemMedium, seed: u128) -> Store<MemMedium> {
    Store::format_keeping(medium, &mut rng(seed)).expect("format a blank medium")
}

/// Boot that must succeed.
pub fn boot<M: Medium>(medium: M, seed: u128) -> (Store<M>, BootReport) {
    Store::boot_keeping(medium, &mut rng(seed))
        .unwrap_or_else(|kept| panic!("boot: {:?}", kept.error))
}

/// Create session `s` with literal state and commit it `commits` times.
pub fn populate<M: Medium>(store: &mut Store<M>, s: u8, commits: u8, seed: u128) {
    let mut r = rng(seed);
    store
        .create_session(
            s,
            fp(s),
            SessionStatus::Paired,
            &hot_bytes(s, 0),
            &cold_bytes(s, 0),
            &mut r,
        )
        .expect("create");
    for step in 1..=commits {
        store
            .commit_session::<Seq>(s, &hot_bytes(s, step), None, None)
            .expect("commit");
    }
}

/// The literal hot state a test writes for session `s` at step `step`.
pub fn hot_bytes(s: u8, step: u8) -> Vec<u8> {
    let mut out = b"hot-state-".to_vec();
    out.extend_from_slice(&[s, step]);
    out.extend_from_slice(&[0x33; 40]);
    out
}

pub fn cold_bytes(s: u8, step: u8) -> Vec<u8> {
    let mut out = b"cold-state-".to_vec();
    out.extend_from_slice(&[s, step]);
    out.extend_from_slice(&[0x77; 60]);
    out
}

/// What the node's start-up does: boot; when the global record cannot be
/// used (S-01, S-02), first-boot formatting, which is the only other entry
/// point the store offers. R7-21 rules what that pair may destroy, whichever
/// of the two calls does the work.
pub enum Started<M: Medium> {
    Booted(Store<M>, BootReport),
    Formatted(Store<M>),
    Failed(KeptMedium<M>),
}

pub fn start_up<M: Medium>(medium: M, seed: u128) -> Started<M> {
    let mut r = rng(seed);
    match Store::boot_keeping(medium, &mut r) {
        Ok((store, report)) => Started::Booted(store, report),
        Err(kept) if matches!(kept.error, StoreError::Lost | StoreError::Parse) => {
            match Store::format_keeping(kept.medium, &mut r) {
                Ok(store) => Started::Formatted(store),
                Err(kept) => Started::Failed(kept),
            }
        }
        Err(kept) => Started::Failed(kept),
    }
}

impl<M: Medium> Started<M> {
    pub fn describe(&self) -> &'static str {
        match self {
            Started::Booted(..) => "booted",
            Started::Formatted(..) => "formatted",
            Started::Failed(..) => "failed",
        }
    }
}

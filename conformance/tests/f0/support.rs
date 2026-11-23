//! Shared fixtures of the F0 units. Values are derived here from the
//! specification text (§7.2, §9.1) through `cairn_conformance::spec`, never
//! read back from the code under test. Inputs (secrets, fingerprints, bodies)
//! are arbitrary test values, not vectors.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use cairn_conformance::spec;
use cairn_core::{
    seal_frame, Audit, AuditEvent, CoreError, Entry, FullSeed, NoAudit, Plain, Profile, Released,
    Role, Session, SessionSeed, MESHTASTIC,
};
use cairn_primitives::{
    hkdf_expand_sha256, x25519, CheckedEntropy, Entropy, PrimError, SecretBytes,
};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, Store, KEY_SLOT_LEN};

pub use cairn_core::NoAudit as NoAuditSink;

/// A deterministic entropy source (not a vector: any bytes do).
pub struct Seq {
    pub next: u128,
}

impl Entropy for Seq {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

pub type Rng = CheckedEntropy<Seq>;
pub type St = Store<MemMedium>;

pub fn rng(seed: u128) -> Rng {
    CheckedEntropy::new(Seq { next: seed })
}

/// The epoch-0 secret both sides start from (an arbitrary input).
pub const S0: [u8; 32] = [0x5a; 32];
/// `B_init` of the test pairing (an arbitrary input).
pub const B_INIT: [u8; 32] = [0xb1; 32];
pub const TH: [u8; 32] = [0x11; 32];

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

/// The registry label whose text after `cairn/v1/` is `tail`, read from §3.
pub fn label(tail: &str) -> Vec<u8> {
    let want = format!("cairn/v1/{tail}");
    let found: Vec<String> = spec::labels().into_iter().filter(|l| *l == want).collect();
    assert_eq!(found.len(), 1, "label {want} must be in the registry once");
    found[0].clone().into_bytes()
}

pub fn expand<const N: usize>(key: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
    out
}

/// Bytes of a message entry (§7.2 "Frame: message entry").
pub fn entry_len() -> usize {
    spec::frame_total("message entry")
}

/// Frame overhead (§7.1 "Frame: message").
pub fn overhead() -> usize {
    spec::frame_total("message")
}

/// `BK_j` of the epoch-0 chain of `dir` ("i2r" or "r2i"), §7.2 and §9.1.
pub fn block_key(dir: &str, j: u32) -> [u8; 32] {
    let mut bk: [u8; 32] = expand(&S0, &label(&format!("chain/{dir}")));
    for _ in 0..j {
        bk = expand(&bk, &label("chain/next"));
    }
    bk
}

/// `entry(j, i)` of the epoch-0 chain of `dir`: key, nonce, tag (§7.2).
pub fn spec_entry(dir: &str, j: u32, i: u8) -> [u8; 48] {
    assert_eq!(entry_len(), 48, "the entry array below is 48 bytes");
    let mut info = label("msg");
    info.push(i);
    expand(&block_key(dir, j), &info)
}

/// Bytes `[at, at + len)` of the field `name` of the `Frame: <title>` table.
pub fn field_at(title: &str, name: &str) -> (usize, usize) {
    let mut at = 0;
    for (field, bytes) in spec::frame_fields(title) {
        if field == name {
            return (at, bytes);
        }
        at += bytes;
    }
    panic!("{title} has no field {name}");
}

pub fn tag_of(dir: &str, j: u32, i: u8) -> [u8; 4] {
    let (at, len) = field_at("message entry", "tag");
    spec_entry(dir, j, i)[at..at + len].try_into().unwrap()
}

/// "each block key gives 32 message entries" (§7.2), read from the text.
pub fn entries_per_block() -> usize {
    const TEXT: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");
    let anchor = "each block key gives ";
    let hits: Vec<usize> = TEXT.match_indices(anchor).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1, "one \"{anchor}\" in the specification");
    let rest = &TEXT[hits[0] + anchor.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    assert!(rest[digits.len()..].starts_with(" message entries"));
    digits.parse().unwrap()
}

/// A DATA frame sealed by this test under the given entry bytes.
pub fn data_under(entry: &[u8; 48], body: &[u8]) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(entry, false),
        &Plain::Data {
            body: body.to_vec(),
        },
    )
    .unwrap()
}

pub fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(S0),
        th: TH,
        fp_i: fp(1),
        fp_r: fp(2),
    }
}

/// R's `x_0` and `X_0` (§9.1 epoch 0), drawn from a fixed source.
pub fn x0() -> (SecretBytes<32>, [u8; 32]) {
    x25519::keygen(&mut rng(0x7700)).unwrap()
}

pub fn full_seed(role: Role) -> FullSeed {
    let (x0_secret, x0_public) = x0();
    FullSeed {
        role,
        s0: SecretBytes::new(S0),
        th: TH,
        fp_i: fp(1),
        fp_r: fp(2),
        x0_public,
        x0_secret: (role == Role::R).then_some(x0_secret),
        b_init: SecretBytes::new(B_INIT),
    }
}

pub fn new_store(r: &mut Rng) -> St {
    Store::format_keeping(MemMedium::new(8, 16), r).unwrap()
}

/// `Err(e)` panics with `e`'s `Debug`, which names `NotImplemented` for a
/// skeleton body (`scripts/conformance_done.py` classifies on that word).
pub fn must<T>(result: Result<T, CoreError>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error:?}"),
    }
}

/// Two nodes, each with its own store, session index 0 on both.
pub struct Pair {
    pub rng: Rng,
    pub si: St,
    pub i: Session,
    pub sr: St,
    pub r: Session,
}

/// Sessions from the legacy `establish` (no ratchet, no Braid; plan 1.9).
pub fn legacy_pair(profile: Profile) -> Pair {
    let mut r = rng(1);
    let mut si = new_store(&mut r);
    let mut sr = new_store(&mut r);
    let i = Session::establish(&mut si, 0, fp(2), seed(Role::I), profile, &mut r).unwrap();
    let rs = Session::establish(&mut sr, 0, fp(1), seed(Role::R), profile, &mut r).unwrap();
    Pair {
        rng: r,
        si,
        i,
        sr,
        r: rs,
    }
}

/// Sessions from the legacy `establish_ratcheted` (M2's ratchet, no Braid).
pub fn ratcheted_pair() -> Pair {
    let mut r = rng(1);
    let mut si = new_store(&mut r);
    let mut sr = new_store(&mut r);
    let (x0_secret, x0_public) = x0();
    let i = Session::establish_ratcheted(
        &mut si,
        0,
        fp(2),
        seed(Role::I),
        MESHTASTIC,
        &mut r,
        x0_public,
        None,
    )
    .unwrap();
    let rs = Session::establish_ratcheted(
        &mut sr,
        0,
        fp(1),
        seed(Role::R),
        MESHTASTIC,
        &mut r,
        x0_public,
        Some(x0_secret),
    )
    .unwrap();
    Pair {
        rng: r,
        si,
        i,
        sr,
        r: rs,
    }
}

/// Sessions from `establish_full` (plan 1.6.4).
pub fn full_pair() -> Pair {
    let mut r = rng(1);
    let mut si = new_store(&mut r);
    let mut sr = new_store(&mut r);
    let i = must(
        Session::establish_full(
            &mut si,
            0,
            fp(2),
            full_seed(Role::I),
            MESHTASTIC,
            false,
            &mut r,
        ),
        "establish_full (I)",
    );
    let rs = must(
        Session::establish_full(
            &mut sr,
            0,
            fp(1),
            full_seed(Role::R),
            MESHTASTIC,
            false,
            &mut r,
        ),
        "establish_full (R)",
    );
    Pair {
        rng: r,
        si,
        i,
        sr,
        r: rs,
    }
}

pub fn reboot(store: St, r: &mut Rng) -> St {
    let medium = store.into_medium().reboot();
    Store::boot(medium, r).unwrap().0
}

pub fn load(store: &mut St, index: u8, profile: Profile) -> Result<(Session, Released), CoreError> {
    Session::load::<_, Seq>(store, index, profile, false, &mut NoAudit, None)
}

pub fn send_msg(s: &mut Session, store: &mut St, body: &[u8]) -> Result<Released, CoreError> {
    s.send_message::<_, Seq>(store, body, 0, &mut NoAudit, None)
}

pub fn on_frame(s: &mut Session, store: &mut St, frame: &[u8]) -> Result<Released, CoreError> {
    s.on_frame::<_, Seq>(store, frame, 0, &mut NoAudit, None)
}

/// The one frame a plain message send released.
pub fn one_frame(released: &Released) -> Vec<u8> {
    assert_eq!(released.frames.len(), 1, "one message frame: {released:?}");
    released.frames[0].clone()
}

/// The code of the frame type `name` in the §7.1 "Frame types" table.
pub fn type_code(name: &str) -> u8 {
    let rows = spec::table_after("Frame types");
    let found: Vec<&spec::Row> = rows.iter().filter(|r| r.cells[1] == name).collect();
    assert_eq!(found.len(), 1, "frame type {name} in the table once");
    u8::from_str_radix(found[0].cells[0].trim_start_matches("0x"), 16).unwrap()
}

/// The `type` byte of a frame (§7.1 "Frame: message").
pub fn frame_type(frame: &[u8]) -> u8 {
    let (at, len) = field_at("message", "type");
    assert_eq!(len, 1, "the type field is one byte");
    frame[at]
}

pub fn is_resync(frame: &[u8]) -> bool {
    frame_type(frame) == type_code("RESYNC")
}

/// The frames a message send released, in sealing order: the message last,
/// and every frame before it a RESYNC (§7.6 rules (b) and (d), ruling G8).
pub fn message_frames(released: &Released) -> Vec<Vec<u8>> {
    let Some((last, before)) = released.frames.split_last() else {
        panic!("a message send released no frame: {released:?}");
    };
    for frame in before {
        assert!(
            is_resync(frame),
            "a frame before the message is a RESYNC: {released:?}"
        );
    }
    assert!(
        !is_resync(last),
        "the last frame is the message: {released:?}"
    );
    released.frames.clone()
}

/// Delivers `frames` of one message send in order through `recv`: each
/// RESYNC delivers no body, and the last frame, the message, delivers `body`
/// when `body` is given. Returns what the message's receipt released.
pub fn forward(
    frames: &[Vec<u8>],
    body: Option<&[u8]>,
    what: &str,
    mut recv: impl FnMut(&[u8]) -> Result<Released, CoreError>,
) -> Released {
    let (last, before) = frames.split_last().expect("frames of a send");
    for frame in before {
        let got = must(recv(frame), &format!("{what}: RESYNC receipt"));
        assert_eq!(delivered(&got), None, "{what}: a RESYNC delivers no body");
    }
    let got = must(recv(last), &format!("{what}: message receipt"));
    if let Some(body) = body {
        assert_eq!(
            delivered(&got).as_deref(),
            Some(body),
            "{what}: the body is delivered"
        );
    }
    got
}

pub fn delivered(released: &Released) -> Option<Vec<u8>> {
    released
        .deliver
        .as_ref()
        .map(|body| body.as_bytes().to_vec())
}

/// The hot and cold plaintexts the store holds for `index`.
pub fn records<M: Medium>(store: &Store<M>, index: u8) -> (Vec<u8>, Vec<u8>) {
    store.load_session(index).unwrap()
}

/// `Session::encode_state()` as plain vectors.
pub fn encoded(s: &Session) -> (Vec<u8>, Vec<u8>) {
    let (hot, cold) = must(s.encode_state(), "encode_state");
    (hot.to_vec(), cold.to_vec())
}

/// Hot record id of session `s` (§8: 2s+1).
pub fn hot_id(s: u8) -> u16 {
    2 * u16::from(s) + 1
}

/// Cold record id of session `s` (§8: 2s+2).
pub fn cold_id(s: u8) -> u16 {
    2 * u16::from(s) + 2
}

/// Whether the hot record of the commit logged in `ops` was completely
/// written (§8 commit step 3), i.e. a complete `WriteRecord` of `hot`.
pub fn hot_written(ops: &[MemOp], hot: u16) -> bool {
    ops.iter().any(|op| {
        matches!(op, MemOp::WriteRecord { record_id, complete: true, .. } if *record_id == hot)
    })
}

/// Index of the only occurrence of `needle`; panics naming `what` otherwise.
pub fn find_once(haystack: &[u8], needle: &[u8], what: &str) -> usize {
    let hits: Vec<usize> = haystack
        .windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "{what}: marker found {} times (layout of plan 1.1)",
        hits.len()
    );
    hits[0]
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Keeps every audit event; shared so that a test can read it after a call.
#[derive(Default, Clone)]
pub struct Events {
    pub all: Rc<RefCell<Vec<AuditEvent>>>,
}

impl Events {
    pub fn take(&self) -> Vec<AuditEvent> {
        std::mem::take(&mut *self.all.borrow_mut())
    }
}

impl Audit for Events {
    fn event(&mut self, event: AuditEvent) {
        self.all.borrow_mut().push(event);
    }
}

/// The events `commit_and_release` emits after a commit (plan 1.5, N6).
pub fn is_post_commit(event: &AuditEvent) -> bool {
    matches!(
        event,
        AuditEvent::Sealed { .. }
            | AuditEvent::Opened { .. }
            | AuditEvent::BlockEntered { .. }
            | AuditEvent::RecordSealed { .. }
    )
}

/// The in-memory medium with one extra fault: every program of the record
/// `io_on_record` returns `MediumError::Io` without writing (a failed write
/// that is not a power loss, which is how a boot commit fails with S-04).
pub struct Faulty {
    pub inner: MemMedium,
    pub io_on_record: Option<u16>,
}

impl Faulty {
    pub fn new(inner: MemMedium) -> Self {
        Self {
            inner,
            io_on_record: None,
        }
    }
}

impl Medium for Faulty {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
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
        if self.io_on_record == Some(record_id) {
            return Err(MediumError::Io);
        }
        self.inner.write_record(record_id, slot, bytes)
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// Every non-empty record slot of `record_id`, edited in place by `edit`.
pub fn edit_record_slots(medium: &mut MemMedium, record_id: u16, edit: impl Fn(&mut Vec<u8>)) {
    for slot in [RecordSlot::A, RecordSlot::B] {
        if let Some(mut bytes) = medium.read_record(record_id, slot).unwrap() {
            edit(&mut bytes);
            medium.write_record(record_id, slot, &bytes).unwrap();
        }
    }
}

/// Every key slot that holds the current (highest-generation) wrapping key
/// of `record_id`: the slot the next commit of that record locates (§8).
pub fn current_key_slots(medium: &MemMedium, record_id: u16) -> Vec<SlotAddr> {
    let decoded: Vec<(SlotAddr, u64)> = medium
        .key_slots()
        .unwrap()
        .iter()
        .filter_map(|(addr, bytes)| {
            cairn_store::keyring::decode_slot(bytes)
                .filter(|slot| slot.record_id == record_id)
                .map(|slot| (*addr, slot.generation))
        })
        .collect();
    let highest = decoded.iter().map(|(_, g)| *g).max();
    let out: Vec<SlotAddr> = decoded
        .iter()
        .filter(|(_, g)| Some(*g) == highest)
        .map(|(addr, _)| *addr)
        .collect();
    assert!(!out.is_empty(), "record {record_id} has a key slot");
    out
}

/// Rewrite each slot of `record_id` as the record a later build would write:
/// the same record id, generation and plaintext, sealed under the same key at
/// the next frame `version`, with that header as associated data
/// (`AAD = "cairn/v1/store/record" || version || record_id || generation`,
/// 12 zero nonce bytes; §8 "Frame: state record", label from §3). The record
/// is genuinely written at a later version, not edited (R7-20).
pub fn reseal_at_later_version(medium: &mut MemMedium, record_id: u16) {
    let label = label("store/record");
    let keys: Vec<cairn_store::keyring::DecodedSlot> = medium
        .key_slots()
        .unwrap()
        .iter()
        .filter_map(|(_, bytes)| cairn_store::keyring::decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .collect();
    let header_len = cairn_store::RECORD_HEADER_LEN;
    let mut resealed = 0;
    for slot in [RecordSlot::A, RecordSlot::B] {
        let Some(bytes) = medium.read_record(record_id, slot).unwrap() else {
            continue;
        };
        let Some((key, opened)) = keys.iter().find_map(|k| {
            cairn_store::record::open_record(&bytes, &k.key).map(|opened| (&k.key, opened))
        }) else {
            continue;
        };
        let mut header = bytes[..header_len].to_vec();
        header[0] = header[0].checked_add(1).expect("a later version exists");
        let aad = [label.as_slice(), &header].concat();
        let sealed =
            cairn_primitives::aead::try_seal(key, &[0u8; 12], &aad, &opened.plaintext).unwrap();
        medium
            .write_record(record_id, slot, &[header, sealed].concat())
            .unwrap();
        resealed += 1;
    }
    assert!(resealed > 0, "record {record_id}: no slot opened to reseal");
}

/// Plain sends and receipts through the new API for an epoch-0 exchange:
/// every frame of the send is forwarded in order (a RESYNC first under rules
/// (b) and (d)), and the last one delivers the body.
pub fn deliver(pair_from: (&mut Session, &mut St), pair_to: (&mut Session, &mut St), body: &[u8]) {
    let frames = message_frames(&must(
        send_msg(pair_from.0, pair_from.1, body),
        "send_message",
    ));
    forward(&frames, Some(body), "deliver", |f| {
        on_frame(pair_to.0, pair_to.1, f)
    });
}

pub fn no_audit() -> NoAudit {
    NoAudit
}

//! Shared fixtures of the M3 units (plan 2026-11-21, 4.2). Every constant is
//! read from the frozen specification text here (`cairn_conformance::spec` or
//! a unique anchor in `docs/spec/cairn-wire-v0.3.md`), never from the code
//! under test. Keys and entries are derived from §7.2, §7.6 line 595 and §9.1
//! with the registry labels of §3. Inputs (secrets, fingerprints, bodies) are
//! arbitrary test values, not vectors.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use cairn_conformance::spec;
use cairn_core::chain::{RecvChain, SendChain};
use cairn_core::codec::{decode_state, encode_state};
use cairn_core::resync::{
    LastResync, Report, ResyncParams, ResyncRule, RuleSet, SendResync, SendResyncRam, SendView,
    RESYNC_FRAME_LEN,
};
use cairn_core::session::SessionState;
use cairn_core::{
    open_frame, seal_frame, Audit, AuditEvent, CoreError, Entry, FrameType, Plain, Profile,
    Released, ResyncFields, Role, Session, SessionSeed, MESHTASTIC,
};
use cairn_primitives::{aead, hkdf_expand_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

// ---------------------------------------------------------------------------
// Constants read from the specification text.
// ---------------------------------------------------------------------------

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

/// The digits (commas allowed, as in "1,860") right after the only
/// occurrence of `anchor` in the specification.
pub fn number_after(anchor: &str) -> u64 {
    let hits: Vec<usize> = SPEC.match_indices(anchor).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1, "one \"{anchor}\" in the specification");
    let rest = &SPEC[hits[0] + anchor.len()..];
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    assert!(!digits.is_empty(), "a number after \"{anchor}\"");
    digits.parse().unwrap()
}

fn n32(anchor: &str) -> u32 {
    u32::try_from(number_after(anchor)).unwrap()
}

/// Line 53 / §7.2: "each block key gives 32 message entries".
pub fn entries_per_block() -> u32 {
    let n = n32("each block key gives ");
    assert!(SPEC.contains(&format!("each block key gives {n} message entries")));
    n
}

/// Line 603: "MUST NOT enter a block j >= A + 240".
pub fn cap() -> u32 {
    n32("MUST NOT enter a block j >= A + ")
}

/// Line 603: "may use blocks up to j = A + 255 and no further".
pub fn headroom_top() -> u32 {
    n32("may use blocks up to j = A + ")
}

/// Line 604: "for j from w to b + 256".
pub fn window() -> u32 {
    n32("for j from w to b + ")
}

/// Line 602 rule (c): "advanced 64 or more blocks beyond L".
pub fn stale() -> u32 {
    n32("has advanced ")
}

/// Line 602 rule (g): "satisfies j >= A + 2".
pub fn behind() -> u32 {
    n32("satisfies j >= A + ")
}

/// Line 560: "(block index `j < 2^19`)".
pub fn max_block() -> u32 {
    1u32 << n32("(block index `j < 2^")
}

/// The constants of `ResyncParams` as the specification states them.
pub fn spec_params() -> ResyncParams {
    ResyncParams {
        entries_per_block: entries_per_block(),
        cap: cap(),
        headroom_top: headroom_top(),
        window: window(),
        stale: stale(),
        behind: behind(),
        max_block: max_block(),
    }
}

/// `ResyncParams::spec()`, after checking it against the specification
/// (plan 1.6.1: "the conformance package checks them against lines 53, 560,
/// 602 to 604").
pub fn p() -> ResyncParams {
    let got = ResyncParams::spec();
    assert_eq!(
        got,
        spec_params(),
        "ResyncParams::spec() equals lines 53, 560, 602 to 604"
    );
    got
}

/// Line 606: "at most one reply per 60 seconds".
pub fn limiter_first_s() -> u64 {
    number_after("at most one reply per ")
}

/// Line 606: the grant times "(at 0, 60, 180, 420, 900 and 1,860 seconds)".
pub fn limiter_times_s() -> Vec<u64> {
    let anchor = "in its first hour (at ";
    let hits: Vec<usize> = SPEC.match_indices(anchor).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1);
    let rest = &SPEC[hits[0] + anchor.len()..];
    let end = rest.find(" seconds)").unwrap();
    let list = rest[..end].replace(" and ", ", ");
    list.split(", ")
        .map(|s| s.replace(',', "").trim().parse::<u64>().unwrap())
        .collect()
}

/// Line 606 "up to one hour" in seconds; an hour is 3,600 seconds by definition.
pub const HOUR_S: u64 = 3_600;

/// The type code of `name` in the "Frame types" table of §7.1.
pub fn type_code(name: &str) -> u8 {
    let rows = spec::table_after("Frame types");
    let row = rows
        .iter()
        .find(|r| r.cells[1] == name)
        .unwrap_or_else(|| panic!("frame type {name}"));
    u8::from_str_radix(row.cells[0].trim_start_matches("0x"), 16).unwrap()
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

/// Frame overhead (§7.1 "Frame: message").
pub fn overhead() -> usize {
    spec::frame_total("message")
}

/// Bytes of a RESYNC frame: overhead plus the RESYNC plaintext (§7.1).
pub fn resync_frame_len() -> usize {
    let len = overhead() + spec::frame_total("RESYNC plaintext");
    assert_eq!(len, RESYNC_FRAME_LEN, "RESYNC_FRAME_LEN equals §7.1");
    len
}

// ---------------------------------------------------------------------------
// Rule sets (plan 1.6.1 `RuleSet`: one bit per `ResyncRule`).
// Oracle assumption (progress.md): bit n is the n-th variant in declaration
// order, `1 << (rule as u8)`.
// ---------------------------------------------------------------------------

pub fn bit(rule: ResyncRule) -> u8 {
    1u8 << (rule as u8)
}

pub fn rules(list: &[ResyncRule]) -> RuleSet {
    RuleSet(list.iter().fold(0, |acc, r| acc | bit(*r)))
}

pub fn has(set: RuleSet, rule: ResyncRule) -> bool {
    set.0 & bit(rule) != 0
}

pub const NONE: RuleSet = RuleSet(0);

// ---------------------------------------------------------------------------
// Machine-level builders (positions only, no keys).
// ---------------------------------------------------------------------------

/// Next entry `(block, 0)` of a block not entered (fresh chain, after a
/// reboot or a skip); `lease` is `block` (the first block not yet entered).
pub fn at_start(block: u32) -> SendView {
    SendView {
        epoch: 0,
        block,
        index: 0,
        entered: false,
        lease: block,
    }
}

/// Mid-block: `used` entries of the entered block `block` used.
pub fn mid(block: u32, used: u32) -> SendView {
    SendView {
        epoch: 0,
        block,
        index: used,
        entered: true,
        lease: block + 1,
    }
}

/// All entries of the entered block `block` used: the next entry is
/// `(block + 1, 0)`, a block start (S1 finding, `origin/s1/rule-b` 1bacee9).
pub fn full(block: u32) -> SendView {
    mid(block, entries_per_block())
}

/// The two ways a chain can stand at `(a, 0)` right after RESYNC(a) was
/// sealed (G3: `send_lease = a + 1`): block `a` not entered, or entered with
/// no entry used. Expected answers are the same for both (oracle assumption).
pub fn announced_start(a: u32) -> [SendView; 2] {
    [
        SendView {
            epoch: 0,
            block: a,
            index: 0,
            entered: false,
            lease: a + 1,
        },
        SendView {
            epoch: 0,
            block: a,
            index: 0,
            entered: true,
            lease: a + 1,
        },
    ]
}

/// An F whose frame bytes encode its fields (the machine never reads them).
pub fn last(block: u32, ack_epoch: u32, ack_block: u32, capped: bool) -> LastResync {
    let mut frame = [0u8; RESYNC_FRAME_LEN];
    frame[..4].copy_from_slice(&block.to_be_bytes());
    frame[4..8].copy_from_slice(&ack_epoch.to_be_bytes());
    frame[8..12].copy_from_slice(&ack_block.to_be_bytes());
    frame[12] = u8::from(capped);
    LastResync {
        frame,
        ack_epoch,
        ack_block,
        capped,
    }
}

/// G1 stored sender state.
pub fn st(announced: u32, last: Option<LastResync>, sealed_since: bool, acked: u32) -> SendResync {
    SendResync {
        announced,
        last,
        sealed_since,
        acked,
    }
}

/// A chain that has sealed nothing (A = 0, no a, no F, m = 0).
pub fn st0() -> SendResync {
    st(0, None, false, 0)
}

/// A chain whose last RESYNC was at `a` (unflagged unless `a >= acked + cap`)
/// reporting `(0, ack_block)`, with m as given.
pub fn st_after(a: u32, ack_block: u32, m: bool, acked: u32) -> SendResync {
    let flag = a >= acked + cap();
    st(a, Some(last(a, 0, ack_block, flag)), m, acked)
}

pub fn report(ack_block: u32) -> Report {
    Report {
        ack_epoch: 0,
        ack_block,
    }
}

/// RAM with everything clear and `heard` as given.
pub fn ram(heard: bool) -> SendResyncRam {
    SendResyncRam {
        heard,
        ..SendResyncRam::default()
    }
}

/// RAM whose fields match the owed `rules` (oracle assumption, progress.md:
/// `decide` gets each owed rule both as a bit of `owed` and in the matching
/// RAM field, so either reading of the interface sees it).
pub fn ram_for(set: RuleSet, heard: bool) -> SendResyncRam {
    SendResyncRam {
        boot_due: has(set, ResyncRule::Boot),
        heard,
        rule_g_block: None,
        rule_g_owed: u32::from(has(set, ResyncRule::PeerBehind)),
        reply_owed: u32::from(has(set, ResyncRule::Reply)),
    }
}

// ---------------------------------------------------------------------------
// Keys and entries from the specification (§7.2, §7.6 line 595, §9.1).
// ---------------------------------------------------------------------------

/// The epoch-0 secret both sides start from (an arbitrary input; F0 uses the same).
pub const S0: [u8; 32] = [0x5a; 32];
pub const TH: [u8; 32] = [0x11; 32];

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

/// The registry label whose text after `cairn/v1/` is `tail`, read from §3.
pub fn label(tail: &str) -> Vec<u8> {
    static LABELS: OnceLock<Vec<String>> = OnceLock::new();
    let want = format!("cairn/v1/{tail}");
    let found: Vec<&String> = LABELS
        .get_or_init(spec::labels)
        .iter()
        .filter(|l| **l == want)
        .collect();
    assert_eq!(found.len(), 1, "label {want} must be in the registry once");
    found[0].clone().into_bytes()
}

pub fn expand<const N: usize>(key: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
    out
}

/// The direction a role sends in.
pub fn dir_of(role: Role) -> &'static str {
    match role {
        Role::I => "i2r",
        Role::R => "r2i",
    }
}

static BLOCK_KEYS: OnceLock<Mutex<HashMap<&'static str, Vec<[u8; 32]>>>> = OnceLock::new();

/// `BK_j` of the epoch-0 chain of `dir` (§7.2, §9.1), cached.
pub fn block_key(dir: &'static str, j: u32) -> [u8; 32] {
    let map = BLOCK_KEYS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map.lock().unwrap();
    let keys = map.entry(dir).or_insert_with(|| {
        let ck: [u8; 32] = expand(&S0, &label(&format!("chain/{dir}")));
        vec![ck]
    });
    let next = label("chain/next");
    while keys.len() <= j as usize {
        let k = expand(keys.last().unwrap(), &next);
        keys.push(k);
    }
    keys[j as usize]
}

/// `entry(j, i)` of the epoch-0 chain of `dir` (§7.2).
pub fn msg_entry(dir: &'static str, j: u32, i: u8) -> [u8; 48] {
    let mut info = label("msg");
    info.push(i);
    expand(&block_key(dir, j), &info)
}

pub fn msg_tag(dir: &'static str, j: u32, i: u8) -> [u8; 4] {
    tag_of(&msg_entry(dir, j, i))
}

/// `RSK_dir` of epoch 0 (§9.1: `Expand(S_0, "cairn/v1/resync/<dir>", 32)`).
pub fn rsk(dir: &str) -> [u8; 32] {
    static RSK: OnceLock<Mutex<HashMap<String, [u8; 32]>>> = OnceLock::new();
    let map = RSK.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map.lock().unwrap();
    *map.entry(dir.to_string())
        .or_insert_with(|| expand(&S0, &label(&format!("resync/{dir}"))))
}

/// `resync_entry(j) = Expand(RSK, "cairn/v1/resync/msg" || u32(j), 48)`, line 595.
pub fn resync_entry_bytes(dir: &str, j: u32) -> [u8; 48] {
    let mut info = label("resync/msg");
    info.extend_from_slice(&j.to_be_bytes());
    expand(&rsk(dir), &info)
}

pub fn tag_of(entry: &[u8; 48]) -> [u8; 4] {
    let (at, len) = field_at("message entry", "tag");
    entry[at..at + len].try_into().unwrap()
}

pub fn resync_tag(dir: &str, j: u32) -> [u8; 4] {
    tag_of(&resync_entry_bytes(dir, j))
}

/// RESYNC plaintext fields; flag false.
pub fn fields(block: u32, ack_block: u32, capped: bool) -> ResyncFields {
    ResyncFields {
        epoch: 0,
        block,
        ack_epoch: 0,
        ack_block,
        capped,
    }
}

/// A RESYNC frame the peer of direction `dir` could send: sealed under
/// `resync_entry(entry_block)` of `dir` with plaintext `f`.
pub fn resync_under(dir: &str, entry_block: u32, f: ResyncFields) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(&resync_entry_bytes(dir, entry_block), true),
        &Plain::Resync(f),
    )
    .unwrap()
}

/// A RESYNC sealed under its own block's entry.
pub fn resync(dir: &str, f: ResyncFields) -> Vec<u8> {
    resync_under(dir, f.block, f)
}

/// A frame of type code `ty` with raw `plaintext`, sealed under the 48-byte
/// `entry` as §7.1 says: `type || tag || AEAD-Seal(key, nonce, type || tag, plaintext)`.
pub fn raw_frame(entry: &[u8; 48], ty: u8, plaintext: &[u8]) -> Vec<u8> {
    let (kat, klen) = field_at("message entry", "key");
    let (nat, nlen) = field_at("message entry", "nonce");
    let key: [u8; 32] = entry[kat..kat + klen].try_into().unwrap();
    let nonce: [u8; 12] = entry[nat..nat + nlen].try_into().unwrap();
    let mut aad = vec![ty];
    aad.extend_from_slice(&tag_of(entry));
    let mut frame = aad.clone();
    let sealed = aead::try_seal(&SecretBytes::new(key), &nonce, &aad, plaintext).unwrap();
    frame.extend_from_slice(&sealed);
    frame
}

/// RESYNC plaintext bytes in the field order of §7.1 with a raw flags byte.
pub fn resync_plaintext(f: ResyncFields, flags: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, len) in spec::frame_fields("RESYNC plaintext") {
        let before = out.len();
        match name.as_str() {
            "epoch" => out.extend_from_slice(&f.epoch.to_be_bytes()),
            "block" => out.extend_from_slice(&f.block.to_be_bytes()),
            "ack_epoch" => out.extend_from_slice(&f.ack_epoch.to_be_bytes()),
            "ack_block" => out.extend_from_slice(&f.ack_block.to_be_bytes()),
            "flags" => out.push(flags),
            other => panic!("RESYNC plaintext field {other}"),
        }
        assert_eq!(out.len() - before, len, "RESYNC plaintext field {name}");
    }
    out
}

/// A DATA frame under message entry `(j, i)` of `dir`.
pub fn data(dir: &'static str, j: u32, i: u8, body: &[u8]) -> Vec<u8> {
    raw_frame(&msg_entry(dir, j, i), type_code("DATA"), body)
}

// ---------------------------------------------------------------------------
// Reading released frames.
// ---------------------------------------------------------------------------

/// Highest block the frame reader searches (enough for every M3 session unit).
pub const READ_UPTO: u32 = 1_100;

static RESYNC_TAGS: OnceLock<Mutex<HashMap<String, HashMap<[u8; 4], Vec<u32>>>>> = OnceLock::new();
static MSG_TAGS: OnceLock<Mutex<HashMap<&'static str, HashMap<[u8; 4], Vec<(u32, u8)>>>>> =
    OnceLock::new();

fn resync_candidates(dir: &str, tag: [u8; 4]) -> Vec<u32> {
    let map = RESYNC_TAGS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = map.lock().unwrap();
    let tags = map.entry(dir.to_string()).or_insert_with(|| {
        let mut m: HashMap<[u8; 4], Vec<u32>> = HashMap::new();
        for j in 0..=READ_UPTO {
            m.entry(resync_tag(dir, j)).or_default().push(j);
        }
        m
    });
    tags.get(&tag).cloned().unwrap_or_default()
}

fn msg_candidates(dir: &'static str, tag: [u8; 4]) -> Vec<(u32, u8)> {
    let map = MSG_TAGS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap();
    if !guard.contains_key(dir) {
        let mut m: HashMap<[u8; 4], Vec<(u32, u8)>> = HashMap::new();
        for j in 0..=READ_UPTO {
            for i in 0..entries_per_block() as u8 {
                m.entry(msg_tag(dir, j, i)).or_default().push((j, i));
            }
        }
        guard.insert(dir, m);
    }
    guard[dir].get(&tag).cloned().unwrap_or_default()
}

/// What a released frame is, read with the test's own entries of `dir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Resync { j: u32, f: ResyncFields },
    Message { ty: FrameType, j: u32, i: u8 },
    Unknown,
}

pub fn seen(dir: &'static str, frame: &[u8]) -> Seen {
    if frame.len() < 5 {
        return Seen::Unknown;
    }
    let tag: [u8; 4] = frame[1..5].try_into().unwrap();
    for j in resync_candidates(dir, tag) {
        let entry = Entry::from_bytes(&resync_entry_bytes(dir, j), true);
        if let Ok((_, FrameType::Resync, bytes)) = open_frame(&[&entry], frame) {
            if let Ok(Plain::Resync(f)) = Plain::parse(FrameType::Resync, &bytes) {
                return Seen::Resync { j, f };
            }
        }
    }
    for (j, i) in msg_candidates(dir, tag) {
        let entry = Entry::from_bytes(&msg_entry(dir, j, i), false);
        if let Ok((_, ty, _)) = open_frame(&[&entry], frame) {
            return Seen::Message { ty, j, i };
        }
    }
    Seen::Unknown
}

/// Every released frame, read.
pub fn seen_all(dir: &'static str, released: &Released) -> Vec<Seen> {
    released.frames.iter().map(|f| seen(dir, f)).collect()
}

/// The RESYNC fields of a frame, or a panic naming `what`.
pub fn as_resync(dir: &'static str, frame: &[u8], what: &str) -> (u32, ResyncFields) {
    match seen(dir, frame) {
        Seen::Resync { j, f } => (j, f),
        other => panic!("{what}: expected a RESYNC, read {other:?}"),
    }
}

/// The message position `(j, i)` of a frame, or a panic naming `what`.
pub fn as_message(dir: &'static str, frame: &[u8], what: &str) -> (FrameType, u32, u8) {
    match seen(dir, frame) {
        Seen::Message { ty, j, i } => (ty, j, i),
        other => panic!("{what}: expected a message frame, read {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Sessions.
// ---------------------------------------------------------------------------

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

pub fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(S0),
        th: TH,
        fp_i: fp(1),
        fp_r: fp(2),
    }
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

    /// Store commits seen (one `RecordSealed` per record written).
    pub fn commits(&self) -> usize {
        self.all
            .borrow()
            .iter()
            .filter(|e| matches!(e, AuditEvent::RecordSealed { .. }))
            .count()
    }
}

impl Audit for Events {
    fn event(&mut self, event: AuditEvent) {
        self.all.borrow_mut().push(event);
    }
}

/// One node: its store, its session (index 0) and the direction it sends in.
pub struct Side {
    pub role: Role,
    pub store: St,
    pub s: Session,
    pub audit: Events,
    pub rng: Rng,
}

impl Side {
    /// The direction this side seals in.
    pub fn dir(&self) -> &'static str {
        dir_of(self.role)
    }

    /// The direction this side opens.
    pub fn peer_dir(&self) -> &'static str {
        match self.role {
            Role::I => "r2i",
            Role::R => "i2r",
        }
    }

    pub fn send(&mut self, body: &[u8]) -> Result<Released, CoreError> {
        self.send_at(body, 0)
    }

    pub fn send_at(&mut self, body: &[u8], ms: u64) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s
            .send_message::<_, Seq>(&mut self.store, body, ms, &mut audit, None)
    }

    pub fn recv(&mut self, frame: &[u8]) -> Result<Released, CoreError> {
        self.recv_at(frame, 0)
    }

    pub fn recv_at(&mut self, frame: &[u8], ms: u64) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s
            .on_frame::<_, Seq>(&mut self.store, frame, ms, &mut audit, None)
    }

    pub fn poll(&mut self) -> Result<Released, CoreError> {
        self.poll_at(0)
    }

    pub fn poll_at(&mut self, ms: u64) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s.poll::<_, Seq>(&mut self.store, ms, &mut audit, None)
    }

    /// The records the store holds for session 0.
    pub fn records(&self) -> (Vec<u8>, Vec<u8>) {
        self.store.load_session(0).unwrap()
    }

    /// The stored state, decoded with the version-2 codec.
    pub fn stored(&self) -> SessionState {
        let (hot, cold) = self.records();
        must(
            decode_state(&hot, &cold),
            "decode_state of the stored records",
        )
    }

    /// `Session::encode_state()` as plain vectors.
    pub fn encoded(&self) -> (Vec<u8>, Vec<u8>) {
        let (hot, cold) = must(self.s.encode_state(), "encode_state");
        (hot.to_vec(), cold.to_vec())
    }

    /// Medium mutations so far.
    pub fn mutations(&self) -> u64 {
        self.store.medium().mutations()
    }

    /// Power loss and boot (`into_medium`, `reboot`, `Store::boot`), then
    /// `Session::load`; returns what `load` released.
    pub fn reboot(&mut self) -> Result<Released, CoreError> {
        let placeholder = new_store(&mut rng(0xdead));
        let store = std::mem::replace(&mut self.store, placeholder);
        let medium = store.into_medium().reboot();
        self.store = Store::boot(medium, &mut self.rng).unwrap().0;
        let mut audit = self.audit.clone();
        let (s, released) =
            Session::load::<_, Seq>(&mut self.store, 0, MESHTASTIC, false, &mut audit, None)?;
        self.s = s;
        Ok(released)
    }

    /// Rewrite the stored state through the codec (`decode_state`, `edit`,
    /// `encode_state`, `Store::commit_session`). The session in RAM is then
    /// stale: call `reboot` next.
    pub fn edit_stored(&mut self, edit: impl FnOnce(&mut SessionState)) {
        let mut state = self.stored();
        edit(&mut state);
        let (hot, cold) = must(encode_state(&state), "encode_state of the edited state");
        self.store
            .commit_session::<Seq>(0, &hot, Some(&cold), None)
            .unwrap();
    }
}

/// Two nodes from the legacy `establish` (epoch 0, no ratchet; plan 4.2
/// "session-level tests use two Sessions from establish").
pub struct Pair {
    pub i: Side,
    pub r: Side,
}

pub fn pair() -> Pair {
    pair_with(MESHTASTIC)
}

pub fn pair_with(profile: Profile) -> Pair {
    let mut r = rng(1);
    let mut si = new_store(&mut r);
    let mut sr = new_store(&mut r);
    let i = Session::establish(&mut si, 0, fp(2), seed(Role::I), profile, &mut r).unwrap();
    let rs = Session::establish(&mut sr, 0, fp(1), seed(Role::R), profile, &mut r).unwrap();
    Pair {
        i: Side {
            role: Role::I,
            store: si,
            s: i,
            audit: Events::default(),
            rng: rng(2),
        },
        r: Side {
            role: Role::R,
            store: sr,
            s: rs,
            audit: Events::default(),
            rng: rng(3),
        },
    }
}

/// A sending chain of `dir`, epoch 0, from the specification's keys: block
/// `block` not entered with `send_lease = lease` (`used` = None), or entered
/// with `used` entries used (`send_lease = block + 1`).
pub fn send_chain(dir: &'static str, block: u32, used: Option<u8>, lease: u32) -> SendChain {
    match used {
        None => SendChain::restored(
            0,
            block,
            0,
            vec![],
            SecretBytes::new(block_key(dir, block)),
            false,
            lease,
        ),
        Some(n) => {
            let entries = (n..entries_per_block() as u8)
                .map(|i| Entry::from_bytes(&msg_entry(dir, block, i), false))
                .collect();
            SendChain::restored(
                0,
                block,
                n,
                entries,
                SecretBytes::new(block_key(dir, block + 1)),
                true,
                block + 1,
            )
        }
    }
}

/// A receive chain of `dir`, epoch 0, at `b` with every entry of block `b`
/// unused and `BK_(b+1)` held (§7.5 "Stored versus derived").
pub fn recv_chain(dir: &'static str, b: u32) -> RecvChain {
    let n = entries_per_block() as u8;
    RecvChain::restored(
        0,
        b,
        (0..n)
            .map(|i| Entry::from_bytes(&msg_entry(dir, b, i), false))
            .collect(),
        (0..n).collect(),
        SecretBytes::new(block_key(dir, b + 1)),
    )
    .unwrap()
}

/// Edit `x`'s stored sending chain to stand at block `lease`, not entered,
/// with `send_lease = lease`, A = `acked`, no a, no F, m = 0; then reboot it.
/// Returns what `load` released (G8 or G7 item 1 may seal there).
pub fn boot_at(x: &mut Side, lease: u32, acked: u32) -> Result<Released, CoreError> {
    let dir = x.dir();
    x.edit_stored(|state| {
        state.hot.send = send_chain(dir, lease, None, lease);
        state.hot.send_resync = SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked,
        };
    });
    x.reboot()
}

/// Edit `y`'s stored receive chain to stand at `b` (every entry of block b
/// unused), r = k = 0; then reboot it.
pub fn recv_at(y: &mut Side, b: u32) -> Result<Released, CoreError> {
    let dir = y.peer_dir();
    y.edit_stored(|state| {
        state.hot.recv = recv_chain(dir, b);
        state.hot.recv_resync = Default::default();
    });
    y.reboot()
}

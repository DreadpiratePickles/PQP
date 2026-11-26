//! M4b units moved from M3 because they need a classical step (plan
//! 2026-11-21, 4.2 "Moved to M4" and 4.3 "Moved from M3", Q-14; they keep
//! their ids). They pin rulings Part 3 G10 to G14, R7-05, R7-06, R7-30, R7-31
//! and the walked execution W4 on two `Session`s from `establish_full`
//! (`f0s::full_pair`), driven only through the public API (`send_message`,
//! `on_frame`, `poll`, `load`) and the codec (`Side::edit_stored`).
//!
//! Keys are the test's own (plan Section 2 Stage A): epoch 0 from `S_0` of
//! the F0 fixture; epoch 1 from the test's `S_1`, computed with
//! `m4as::own_step` (lines 706 to 711) from `RK_0`, R's `x_0` (`f0s::x0`, the
//! same fixed source `full_seed` uses) and the `X_1` the test reads from I's
//! proposal; each epoch's chain and resync keys are the five Expand outputs of
//! lines 714 to 718 (`m4as::five`). Entries follow §7.2 (lines 545 to 547) and
//! line 595. Frames a peer would send are sealed by the test under those
//! entries (the M3 convention, `m3/session.rs`); released frames are read back
//! with them (`read`). Every constant is read from the frozen text
//! (`m3s::cap`, `stale`, `window`, `entries_per_block`, `m4as::cadence_frames`).
//!
//! Every released frame is forwarded in order (rule (d) hello, G8 boot
//! RESYNC at `load`, rule (b) at block starts): no unit assumes one frame per
//! send unless the unit itself asserts it.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use cairn_core::resync::{LastResync, SendResync, RESYNC_FRAME_LEN};
use cairn_core::session::ChainRole;
use cairn_core::{
    open_frame, seal_frame, AuditEvent, CoreError, Entry, FailureId, FrameType, Notice, Plain,
    RatchetState, Released, ResyncFields, Role,
};
use cairn_primitives::x25519;

use crate::f0s;
use crate::m3s::{self, must, Side};
use crate::m4as;

// ---------------------------------------------------------------------------
// The keys of one classical epoch (§9.1 lines 714 to 718, §7.2, line 595).
// ---------------------------------------------------------------------------

/// The five values of an epoch secret, in the order of lines 714 to 718
/// (`RK_c`, `CK_i2r,c`, `CK_r2i,c`, `RSK_i2r,c`, `RSK_r2i,c`).
#[derive(Clone, Copy)]
pub struct Ep {
    pub c: u32,
    k: [[u8; 32]; 5],
}

impl Ep {
    pub fn of(c: u32, s: &[u8; 32]) -> Ep {
        Ep {
            c,
            k: m4as::five(s),
        }
    }

    pub fn ck(&self, dir: &str) -> [u8; 32] {
        match dir {
            "i2r" => self.k[1],
            "r2i" => self.k[2],
            other => panic!("direction {other}"),
        }
    }

    pub fn rsk(&self, dir: &str) -> [u8; 32] {
        match dir {
            "i2r" => self.k[3],
            "r2i" => self.k[4],
            other => panic!("direction {other}"),
        }
    }
}

/// Highest block of a message chain the reader searches (every unit stays far
/// below it, except the control of `m3-no-boot-resync-after-chain-replaced`,
/// which reads block 241 with `read_at_block`).
const MSG_UPTO: u32 = 16;
/// Highest resync block the reader searches (window tops of 256 plus margin).
const RS_UPTO: u32 = 320;

type TagMap<T> = HashMap<[u8; 4], Vec<T>>;
/// A cache keyed by a chain or resync key.
type Cache<T> = OnceLock<Mutex<HashMap<[u8; 32], T>>>;

fn lock<T>(
    m: &'static OnceLock<Mutex<T>>,
    init: impl FnOnce() -> T,
) -> std::sync::MutexGuard<'static, T> {
    m.get_or_init(|| Mutex::new(init()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// `BK_0 = CK` and `BK_(j+1) = Expand(BK_j, "cairn/v1/chain/next", 32)` (§7.2).
fn block_key(ck: &[u8; 32], j: u32) -> [u8; 32] {
    static KEYS: Cache<Vec<[u8; 32]>> = OnceLock::new();
    let mut map = lock(&KEYS, HashMap::new);
    let keys = map.entry(*ck).or_insert_with(|| vec![*ck]);
    let next = m3s::label("chain/next");
    while keys.len() <= j as usize {
        let k = m3s::expand(keys.last().unwrap(), &next);
        keys.push(k);
    }
    keys[j as usize]
}

/// `entry(j, i) = Expand(BK_j, "cairn/v1/msg" || u8(i), 48)` (§7.2).
fn msg_entry(ck: &[u8; 32], j: u32, i: u8) -> [u8; 48] {
    let mut info = m3s::label("msg");
    info.push(i);
    m3s::expand(&block_key(ck, j), &info)
}

/// `resync_entry(j) = Expand(RSK, "cairn/v1/resync/msg" || u32(j), 48)`, line 595.
fn rs_entry(rsk: &[u8; 32], j: u32) -> [u8; 48] {
    let mut info = m3s::label("resync/msg");
    info.extend_from_slice(&j.to_be_bytes());
    m3s::expand(rsk, &info)
}

pub fn rs_tag(e: &Ep, dir: &str, j: u32) -> [u8; 4] {
    m3s::tag_of(&rs_entry(&e.rsk(dir), j))
}

fn msg_lookup(ck: &[u8; 32], tag: [u8; 4]) -> Vec<(u32, u8)> {
    static MAPS: Cache<TagMap<(u32, u8)>> = OnceLock::new();
    let mut maps = lock(&MAPS, HashMap::new);
    let map = maps.entry(*ck).or_insert_with(|| {
        let mut m: TagMap<(u32, u8)> = HashMap::new();
        for j in 0..=MSG_UPTO {
            for i in 0..m3s::entries_per_block() as u8 {
                m.entry(m3s::tag_of(&msg_entry(ck, j, i)))
                    .or_default()
                    .push((j, i));
            }
        }
        m
    });
    map.get(&tag).cloned().unwrap_or_default()
}

fn rs_lookup(rsk: &[u8; 32], tag: [u8; 4]) -> Vec<u32> {
    static MAPS: Cache<TagMap<u32>> = OnceLock::new();
    let mut maps = lock(&MAPS, HashMap::new);
    let map = maps.entry(*rsk).or_insert_with(|| {
        let mut m: TagMap<u32> = HashMap::new();
        for j in 0..=RS_UPTO {
            m.entry(m3s::tag_of(&rs_entry(rsk, j))).or_default().push(j);
        }
        m
    });
    map.get(&tag).cloned().unwrap_or_default()
}

/// What a released frame is, read with the test's own entries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read {
    Resync {
        c: u32,
        j: u32,
        f: ResyncFields,
    },
    Msg {
        c: u32,
        ty: FrameType,
        j: u32,
        i: u8,
    },
    Unknown,
}

/// The frame read under the keys of `eps` in direction `dir`, with its plaintext.
fn read_plain(dir: &str, eps: &[Ep], frame: &[u8]) -> (Read, Vec<u8>) {
    if frame.len() < 5 {
        return (Read::Unknown, Vec::new());
    }
    let tag: [u8; 4] = frame[1..5].try_into().unwrap();
    for e in eps {
        let rsk = e.rsk(dir);
        for j in rs_lookup(&rsk, tag) {
            let entry = Entry::from_bytes(&rs_entry(&rsk, j), true);
            if let Ok((_, FrameType::Resync, bytes)) = open_frame(&[&entry], frame) {
                if let Ok(Plain::Resync(f)) = Plain::parse(FrameType::Resync, &bytes) {
                    return (Read::Resync { c: e.c, j, f }, bytes);
                }
            }
        }
        let ck = e.ck(dir);
        for (j, i) in msg_lookup(&ck, tag) {
            let entry = Entry::from_bytes(&msg_entry(&ck, j, i), false);
            if let Ok((_, ty, bytes)) = open_frame(&[&entry], frame) {
                return (Read::Msg { c: e.c, ty, j, i }, bytes);
            }
        }
    }
    (Read::Unknown, Vec::new())
}

/// `read`, and for a frame it does not know, a message of block `j` of epoch
/// `e` (a block above `MSG_UPTO`).
fn read_at_block(dir: &str, e: &Ep, j: u32, frame: &[u8]) -> Read {
    let known = read(dir, &[*e], frame);
    if known != Read::Unknown {
        return known;
    }
    for i in 0..m3s::entries_per_block() as u8 {
        let entry = Entry::from_bytes(&msg_entry(&e.ck(dir), j, i), false);
        if let Ok((_, ty, _)) = open_frame(&[&entry], frame) {
            return Read::Msg { c: e.c, ty, j, i };
        }
    }
    Read::Unknown
}

pub fn read(dir: &str, eps: &[Ep], frame: &[u8]) -> Read {
    read_plain(dir, eps, frame).0
}

pub fn reads(dir: &str, eps: &[Ep], released: &Released) -> Vec<Read> {
    released.frames.iter().map(|f| read(dir, eps, f)).collect()
}

/// The one frame released, a RESYNC: (epoch of its key, block, fields, bytes).
pub fn only_resync(
    dir: &str,
    eps: &[Ep],
    released: &Released,
    what: &str,
) -> (u32, u32, ResyncFields, Vec<u8>) {
    let all = reads(dir, eps, released);
    assert_eq!(all.len(), 1, "{what}: exactly one frame released: {all:?}");
    match &all[0] {
        Read::Resync { c, j, f } => (*c, *j, *f, released.frames[0].clone()),
        other => panic!("{what}: expected a RESYNC, read {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Frames a peer would send, sealed by the test.
// ---------------------------------------------------------------------------

pub fn rf(epoch: u32, block: u32, ack_epoch: u32, ack_block: u32, capped: bool) -> ResyncFields {
    ResyncFields {
        epoch,
        block,
        ack_epoch,
        ack_block,
        capped,
    }
}

/// A RESYNC of direction `dir` sealed under `resync_entry(f.block)` of epoch `e`.
pub fn resync_frame(e: &Ep, dir: &str, f: ResyncFields) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(&rs_entry(&e.rsk(dir), f.block), true),
        &Plain::Resync(f),
    )
    .unwrap()
}

/// A DATA frame of direction `dir` under message entry `(j, i)` of epoch `e`,
/// carrying the user message `body` (R7-C8: `0x00 || body`).
pub fn data_frame(e: &Ep, dir: &str, j: u32, i: u8, body: &[u8]) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(&msg_entry(&e.ck(dir), j, i), false),
        &Plain::Data {
            body: crate::limit::user_body(body),
        },
    )
    .unwrap()
}

// ---------------------------------------------------------------------------
// Session calls. Every call passes the node's entropy source (a proposal draws
// `x_(c+1)` from it, line 742); `m3s::Side::send` passes none.
// ---------------------------------------------------------------------------

pub fn send(x: &mut Side, body: &[u8]) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.send_message(&mut x.store, body, 0, &mut audit, Some(&mut x.rng))
}

pub fn recv(x: &mut Side, frame: &[u8]) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.on_frame(&mut x.store, frame, 0, &mut audit, Some(&mut x.rng))
}

pub fn poll(x: &mut Side) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.poll(&mut x.store, 0, &mut audit, Some(&mut x.rng))
}

/// Delivers `frames` to `x` in order; every receipt must succeed.
pub fn forward(x: &mut Side, frames: &[Vec<u8>], what: &str) -> Vec<Released> {
    frames
        .iter()
        .enumerate()
        .map(|(n, f)| must(recv(x, f), &format!("{what}: frame {n}")))
        .collect()
}

/// The body the last receipt delivered.
fn last_delivered(got: &[Released]) -> Option<Vec<u8>> {
    got.last().and_then(f0s::delivered)
}

/// `Err(Reject(M03))` with no AEAD trial and nothing changed (§7.4 step 3).
pub fn expect_m03_no_trial(x: &mut Side, frame: &[u8], what: &str) {
    let before = (x.encoded(), x.records(), x.mutations());
    x.audit.take();
    match recv(x, frame) {
        Err(CoreError::Reject(FailureId::M03)) => {}
        other => panic!("{what}: expected Err(Reject(M03)), got {other:?}"),
    }
    let trials = x
        .audit
        .take()
        .iter()
        .filter(|e| matches!(e, AuditEvent::AeadTrial))
        .count();
    assert_eq!(trials, 0, "{what}: no AEAD trial (no tag is held)");
    assert!(
        (x.encoded(), x.records(), x.mutations()) == before,
        "{what}: a reject changes nothing"
    );
}

/// The receive window floor w of the current chain: one more than the larger
/// of b and r (G12).
fn floor(x: &Side) -> u32 {
    let st = x.stored();
    st.hot.recv.current_block().max(st.hot.recv_resync.opened) + 1
}

/// Sends until the message frame of a send lies at `(j, i)`.
fn send_until(x: &mut Side, eps: &[Ep], j: u32, i: u8, what: &str) -> Vec<Released> {
    let dir = x.dir();
    let mut out = Vec::new();
    for _ in 0..(4 * (m3s::entries_per_block() + 1)) {
        let rel = must(send(x, b"fill"), what);
        let last = rel.frames.last().expect("a send releases its message");
        let at = match read(dir, eps, last) {
            Read::Msg { j, i, .. } => (j, i),
            other => panic!("{what}: the message read {other:?}"),
        };
        out.push(rel);
        if at == (j, i) {
            return out;
        }
        assert!(at < (j, i), "{what}: passed ({j}, {i}) at {at:?}");
    }
    panic!("{what}: never reached ({j}, {i})");
}

// ---------------------------------------------------------------------------
// Two parties and one ratchet step (§9.2 lines 737, 742, 749).
// ---------------------------------------------------------------------------

pub struct Duo {
    pub i: Side,
    pub r: Side,
    pub e0: Ep,
    e1: Option<Ep>,
}

impl Duo {
    pub fn e1(&self) -> Ep {
        self.e1
            .expect("epoch 1 keys: the test has read I's proposal")
    }
}

/// Two fresh sessions from `establish_full`: I in Turn and R in Wait at
/// cs = 0, empty absorb queues (the Braid is idle).
pub fn duo() -> Duo {
    // R7-C8: the capability exchange completed at setup.
    let f0s::Pair { si, i, sr, r, .. } = crate::limit::full_pair();
    let side = |role, store, s, seed| Side {
        role,
        store,
        s,
        audit: m3s::Events::default(),
        rng: m3s::rng(seed),
    };
    let d = Duo {
        i: side(Role::I, si, i, 2),
        r: side(Role::R, sr, r, 3),
        e0: Ep::of(0, &f0s::S0),
        e1: None,
    };
    for (x, want) in [(&d.i, RatchetState::Turn), (&d.r, RatchetState::Wait)] {
        let v = x.s.view();
        assert_eq!(
            (v.ratchet, v.cs, v.queue_len),
            (Some(want), 0, 0),
            "premise: {:?} at cs 0 with an empty queue",
            x.role
        );
    }
    d
}

/// I's sends up to its proposal. Every send before it is forwarded to R.
pub struct Proposal {
    /// Every `Released` of I's sends, the proposal's last.
    pub i_sends: Vec<Released>,
    /// What R released on the forwarded frames.
    pub r_got: Vec<Released>,
    /// The frames of the proposing send (not forwarded): RESYNCs, then the DATA_RK.
    pub frames: Vec<Vec<u8>>,
    pub body: Vec<u8>,
}

/// I sends until its message frame is a DATA_RK (cadence (a), line 725: at
/// most 32 frames before it). The test reads `X_1` from it, checks absorb 0,
/// and derives `S_1` from R's `x_0` (lines 706 to 711): `d.e1` is set.
pub fn to_proposal(d: &mut Duo) -> Proposal {
    let most = u32::from(m4as::cadence_frames()) + 1;
    let mut i_sends = Vec::new();
    let mut r_got = Vec::new();
    for n in 0..most {
        let body = format!("i{n}").into_bytes();
        let rel = must(send(&mut d.i, &body), "I's send before its proposal");
        let last = rel
            .frames
            .last()
            .expect("a send releases its message")
            .clone();
        let (seen, plain) = read_plain("i2r", &[d.e0], &last);
        match seen {
            Read::Msg {
                ty: FrameType::DataRk,
                ..
            } => {
                let parsed = Plain::parse(FrameType::DataRk, &plain);
                let (x1, absorb) = match &parsed {
                    Ok(Plain::DataRk {
                        ratchet_pk, absorb, ..
                    }) => (*ratchet_pk, *absorb),
                    _ => panic!("I's DATA_RK plaintext parses (§7.1)"),
                };
                assert!(!absorb, "premise: absorb 0 (empty queues)");
                let (x0, x0_pub) = f0s::x0();
                let dh = x25519::dh(&x0, &x1).expect("X_1 gives a non-zero dh (R-03)");
                let rk0 = m4as::rk_of(&f0s::S0);
                let s1 = m4as::own_step(&rk0, dh.expose(), &x1, &x0_pub, None, 1);
                d.e1 = Some(Ep::of(1, &s1));
                let frames = rel.frames.clone();
                i_sends.push(rel);
                return Proposal {
                    i_sends,
                    r_got,
                    frames,
                    body,
                };
            }
            Read::Msg {
                ty: FrameType::Data,
                ..
            } => {
                let got = forward(&mut d.r, &rel.frames, "R accepts I's epoch-0 frames");
                assert_eq!(last_delivered(&got), Some(body), "R delivers I's DATA");
                i_sends.push(rel);
                r_got.extend(got);
            }
            other => panic!("I's message frame {n} read {other:?}"),
        }
    }
    panic!("no proposal within {most} sends (cadence (a), line 725)");
}

/// I has proposed epoch 1 and R has accepted it (line 737): R in Turn at
/// cs = 1 sending under c + 1 (block 0, A = 0, no F); I in Proposing at cs =
/// 0 sending under c, holding the ahead receive chain r2i 1. R has sent
/// nothing.
pub fn stepped() -> Duo {
    let mut d = duo();
    let p = to_proposal(&mut d);
    let got = forward(&mut d.r, &p.frames, "R accepts I's proposal");
    assert_eq!(
        last_delivered(&got),
        Some(p.body),
        "R delivers the DATA_RK body"
    );
    let (vi, vr) = (d.i.s.view(), d.r.s.view());
    assert_eq!(
        (vr.ratchet, vr.cs),
        (Some(RatchetState::Turn), 1),
        "R accepted: Turn at cs = c + 1 (line 737)"
    );
    assert_eq!(
        (vi.ratchet, vi.cs),
        (Some(RatchetState::Proposing), 0),
        "I proposed: Proposing at cs = c (line 742)"
    );
    d
}

/// Every frame a party released, keyed by the entry that sealed it.
#[derive(Default)]
struct Ledger {
    resync: HashMap<(&'static str, u32, u32), Vec<u8>>,
    message: HashMap<(&'static str, u32, u32, u8), Vec<u8>>,
}

impl Ledger {
    /// Reads every frame of `rel` under the epochs `eps` only: a frame under
    /// another epoch's key reads as unknown and fails here.
    fn note(&mut self, dir: &'static str, eps: &[Ep], rel: &Released, what: &str) -> Vec<Read> {
        let mut out = Vec::new();
        for frame in &rel.frames {
            let r = read(dir, eps, frame);
            match &r {
                Read::Unknown => panic!(
                    "{what}: a {dir} frame is under no key of epochs {:?}",
                    eps.iter().map(|e| e.c).collect::<Vec<_>>()
                ),
                Read::Resync { c, j, f } => {
                    assert_eq!(
                        f.epoch, *c,
                        "{what}: a RESYNC is sealed under the RSK of the epoch it names (G14)"
                    );
                    if let Some(prev) = self.resync.get(&(dir, *c, *j)) {
                        assert_eq!(
                            prev, frame,
                            "{what}: resync entry ({dir}, epoch {c}, block {j}) sealed two plaintexts (I3, line 600)"
                        );
                    } else {
                        self.resync.insert((dir, *c, *j), frame.clone());
                    }
                }
                Read::Msg { c, j, i, .. } => {
                    assert!(
                        self.message
                            .insert((dir, *c, *j, *i), frame.clone())
                            .is_none(),
                        "{what}: message entry ({dir}, epoch {c}, ({j}, {i})) used twice"
                    );
                }
            }
            out.push(r);
        }
        out
    }
}

fn is_resync(r: &Read) -> bool {
    matches!(r, Read::Resync { .. })
}

// ---------------------------------------------------------------------------
// The units.
// ---------------------------------------------------------------------------

/// Unit `m3-reply-fresh-when-last-report-is-another-epoch` (plan 4.3 line
/// 1177; G9, G1 "L", R7-03; line 601, line 606). R's F, sealed in its new
/// chain c + 1, reports epoch c; R then accepts a frame under c + 1 so its
/// report names c + 1 with the same `ack_block`. A flagged RESYNC under c + 1
/// gets a fresh reply at a + 1 (G5), never F.
pub fn m3_reply_fresh_when_last_report_is_another_epoch() {
    let mut d = stepped();
    let (e0, e1) = (d.e0, d.e1());
    // A test input: above R's b + 1 in chain c, so b moves to it (line 605).
    let j = 5;
    let st = d.r.stored();
    assert_eq!(
        st.hot.recv.epoch(),
        0,
        "premise: R's current receive chain is c"
    );
    assert!(
        j > st.hot.recv.current_block() + 1,
        "premise: b moves to {j}"
    );
    let first = must(
        recv(&mut d.r, &resync_frame(&e0, "i2r", rf(0, j, 0, 0, true))),
        "R accepts a flagged RESYNC under c",
    );
    let (c, a, f, f_bytes) = only_resync("r2i", &[e0, e1], &first, "R's reply (no F yet)");
    assert_eq!(
        c, 1,
        "sealed under RSK_r2i of R's sending epoch c + 1 (G14)"
    );
    assert_eq!(
        (f.epoch, f.ack_epoch, f.ack_block, f.capped),
        (1, 0, j, false),
        "premise: F reports epoch c at b = {j}"
    );
    let got = must(
        recv(&mut d.r, &data_frame(&e1, "i2r", 0, 0, b"under c+1")),
        "R accepts I's first frame under c + 1",
    );
    assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"under c+1"[..]));
    assert!(
        got.frames.is_empty(),
        "no rule calls for a RESYNC here: {:?}",
        reads("r2i", &[e0, e1], &got)
    );
    assert_eq!(
        d.r.stored().hot.recv.epoch(),
        1,
        "the report now names c + 1 (R7-07 item 1, line 601)"
    );
    let second = must(
        recv(&mut d.r, &resync_frame(&e1, "i2r", rf(1, j, 1, 0, true))),
        "R accepts a flagged RESYNC under c + 1",
    );
    let (c2, a2, f2, bytes2) = only_resync("r2i", &[e0, e1], &second, "R's second reply");
    assert_ne!(
        bytes2, f_bytes,
        "not F: F.ack = (c, {j}) differs from the report (c + 1, {j}) (G9)"
    );
    assert_eq!(c2, 1, "sealed under RSK_r2i of epoch c + 1");
    assert_eq!(
        (f2.epoch, f2.ack_epoch, f2.ack_block, f2.capped),
        (1, 1, j, false),
        "the fresh reply reports (c + 1, b) (line 601)"
    );
    assert_eq!(a2, a + 1, "fresh, at a + 1: at (a, 0) with F current (G5)");
}

/// Unit `m3-resync-sealed-under-named-epoch` (plan 4.3 line 1178; G14, R7-05,
/// G8, G3, I3; line 595, line 600, line 727; experiments f21, f22 of
/// `m3_review.rs`, e8, e8b of `m4_review.rs`). R seals an epoch-0 boot
/// RESYNC(1); after the step, the proposer I seals its rule (f) reply under
/// `RSK_i2r,0` while it still sends under c; after the switch every RESYNC of
/// either party is under the epoch-1 key, boot RESYNCs included (R's lands on
/// block 1 again, under the other key), and the peer accepts each (e8). Over
/// the whole run no resync entry of either epoch seals two plaintexts.
pub fn m3_resync_sealed_under_named_epoch() {
    let mut d = duo();
    let e0 = d.e0;
    let mut led = Ledger::default();
    let r0 = must(send(&mut d.r, b"r0"), "R's first send, under epoch 0");
    led.note("r2i", &[e0], &r0, "R in epoch 0");
    forward(&mut d.i, &r0.frames, "I accepts R's epoch-0 frame");
    let boot0 = must(d.r.reboot(), "R's load in epoch 0");
    let first = led.note("r2i", &[e0], &boot0, "R's epoch-0 boot");
    assert!(
        first.iter().any(is_resync),
        "premise: R's boot RESYNC in epoch 0 (G8): {first:?}"
    );
    forward(&mut d.i, &boot0.frames, "I accepts R's epoch-0 boot RESYNC");
    let p = to_proposal(&mut d);
    for rel in &p.i_sends {
        led.note("i2r", &[e0], rel, "I before its switch");
    }
    for rel in &p.r_got {
        led.note("r2i", &[e0], rel, "R before the step");
    }
    let e1 = d.e1();
    let got = forward(&mut d.r, &p.frames, "R accepts the proposal");
    for rel in &got {
        led.note("r2i", &[e0, e1], rel, "R at the step");
    }
    // f22: the proposer's reply is under epoch c while it sends under c.
    let w = floor(&d.i);
    let reply = must(
        recv(&mut d.i, &resync_frame(&e0, "r2i", rf(0, w, 0, 2, true))),
        "I (Proposing) accepts a flagged RESYNC under c",
    );
    let read_reply = led.note("i2r", &[e0, e1], &reply, "I's reply in Proposing");
    assert!(
        read_reply.iter().any(is_resync),
        "rule (f) reply: {read_reply:?}"
    );
    for r in &read_reply {
        assert!(
            matches!(r, Read::Resync { c: 0, .. }),
            "a proposer seals under RSK of epoch c until it switches (G14, line 727; f22): {r:?}"
        );
    }
    assert_eq!(d.i.s.view().cs, 0, "I still sends under c");
    // R's first frame under c + 1 switches I (line 749).
    let r1 = must(send(&mut d.r, b"r1"), "R's first send under c + 1");
    led.note("r2i", &[e1], &r1, "R after the step");
    let got = forward(&mut d.i, &r1.frames, "I accepts R's frame under c + 1");
    assert_eq!(last_delivered(&got).as_deref(), Some(&b"r1"[..]));
    assert_eq!(d.i.s.view().cs, 1, "I switched (line 749)");
    for rel in &got {
        led.note("i2r", &[e1], rel, "I at its switch");
    }
    let i1 = must(send(&mut d.i, b"i1"), "I's first send under c + 1");
    led.note("i2r", &[e1], &i1, "I after its switch");
    for rel in forward(&mut d.r, &i1.frames, "R accepts I's frame under c + 1") {
        led.note("r2i", &[e1], &rel, "R after the step");
    }
    for round in 0..4 {
        let (x, y) = if round % 2 == 0 {
            (&mut d.i, &mut d.r)
        } else {
            (&mut d.r, &mut d.i)
        };
        {
            let what = format!("{:?}'s load {} after the step", x.role, round / 2);
            let boot = must(x.reboot(), &what);
            let seen = led.note(x.dir(), &[e1], &boot, &what);
            assert!(
                seen.iter().any(is_resync),
                "{what}: the boot RESYNC of the chain sealed in (G8): {seen:?}"
            );
            for frame in &boot.frames {
                assert_eq!(
                    read(x.dir(), &[e0], frame),
                    Read::Unknown,
                    "{what}: nothing under the epoch-0 resync key after the step (f21, e8b)"
                );
            }
            for rel in forward(
                y,
                &boot.frames,
                &format!("{what}: the peer accepts it (e8)"),
            ) {
                led.note(y.dir(), &[e1], &rel, &what);
            }
        }
    }
}

/// Unit `m3-window-per-live-chain` (plan 4.3 line 1179; G12, R7-05, R7-07
/// item 1; line 604, line 749; experiment f09). The proposer holds a window
/// for its current chain c and for its ahead chain c + 1 at once, each from
/// w to b + 256; a RESYNC in the current window keeps it Proposing; one past
/// the ahead window's top is M-03; one at its top opens and switches; R's
/// real reply under c + 1 opens at I (f09).
pub fn m3_window_per_live_chain() {
    let wnd = m3s::window();
    let mut d = stepped();
    let (e0, e1) = (d.e0, d.e1());
    let st = d.i.stored();
    assert_eq!(
        (
            st.hot.recv.epoch(),
            st.hot.recv.current_block(),
            st.hot.recv_resync.opened
        ),
        (0, 0, 0),
        "premise: I's current chain c at b = 0, r = 0 (R sent nothing)"
    );
    let ahead: Vec<_> = st
        .hot
        .others
        .iter()
        .filter(|o| o.role == ChainRole::Ahead)
        .collect();
    assert_eq!(ahead.len(), 1, "one ahead chain (R7-07 item 1)");
    assert_eq!(
        (ahead[0].chain.epoch(), ahead[0].chain.current_block()),
        (1, 0)
    );
    let (rr, rsk) = ahead[0]
        .resync
        .as_ref()
        .expect("an ahead chain is live and has its resync part (G1, G12)");
    assert_eq!((rr.opened, rr.kept), (0, 0));
    assert_eq!(rsk.expose(), &e1.rsk("r2i"), "its RSK is RSK_r2i,c+1 (G1)");
    let tags = d.i.s.tags();
    for j in 1..=wnd {
        assert!(
            tags.contains(&rs_tag(&e0, "r2i", j)),
            "current chain c: resync tag {j} held (G12)"
        );
        assert!(
            tags.contains(&rs_tag(&e1, "r2i", j)),
            "ahead chain c + 1: resync tag {j} held (G12)"
        );
    }
    assert!(
        !tags.contains(&rs_tag(&e1, "r2i", wnd + 1)),
        "the ahead window ends at b + {wnd}"
    );
    let got = must(
        recv(&mut d.i, &resync_frame(&e0, "r2i", rf(0, 2, 0, 2, false))),
        "a RESYNC in the current window",
    );
    assert!(got.deliver.is_none());
    assert_eq!(
        (d.i.s.view().ratchet, d.i.s.view().cs),
        (Some(RatchetState::Proposing), 0),
        "a frame under c keeps I Proposing (line 751)"
    );
    expect_m03_no_trial(
        &mut d.i,
        &resync_frame(&e1, "r2i", rf(1, wnd + 1, 0, 0, false)),
        "a RESYNC above the ahead window",
    );
    let got = must(
        recv(&mut d.i, &resync_frame(&e1, "r2i", rf(1, wnd, 0, 0, false))),
        "a RESYNC at the top of the ahead window",
    );
    assert_eq!(
        (d.i.s.view().ratchet, d.i.s.view().cs),
        (Some(RatchetState::Wait), 1),
        "a frame under c + 1 switches I (line 749)"
    );
    let st = d.i.stored();
    assert_eq!(
        (st.hot.recv.epoch(), st.hot.recv.current_block()),
        (1, wnd),
        "chain c + 1 is current at b = {wnd} (line 605)"
    );
    for r in reads("i2r", &[e0, e1], &got) {
        assert!(
            matches!(r, Read::Resync { c: 1, .. }),
            "after the switch I seals only under c + 1: {r:?}"
        );
    }
    // f09: R's real reply under c + 1 opens at I through the ahead window.
    let mut d = stepped();
    let w = floor(&d.r);
    let got = must(
        recv(&mut d.r, &resync_frame(&e0, "i2r", rf(0, w, 0, 0, true))),
        "R accepts a flagged RESYNC under c",
    );
    let (c, _, f, reply) = only_resync("r2i", &[e0, e1], &got, "R's reply");
    assert_eq!(
        (c, f.epoch),
        (1, 1),
        "R seals under its sending epoch c + 1"
    );
    must(
        recv(&mut d.i, &reply),
        "I opens R's RESYNC under c + 1 (f09)",
    );
    assert_eq!(d.i.s.view().cs, 1, "and switches (line 749)");
}

/// Unit `m3-retained-chain-has-no-resync-window` (plan 4.3 line 1180; G12,
/// G14, R7-05, R7-07 item 2; §7.4 step 3). After each party's receive chain c
/// becomes retained, a RESYNC under `RSK` of epoch c finds no tag: M-03, no
/// AEAD trial, nothing changed; the retained chain holds no resync part and
/// no resync tag. Control: the same frame opens before the switch.
pub fn m3_retained_chain_has_no_resync_window() {
    let wnd = m3s::window();
    let mut d = stepped();
    let e0 = d.e0;
    let probe = resync_frame(&e0, "r2i", rf(0, 1, 0, 0, false));
    must(
        recv(&mut d.i, &probe),
        "control: the RESYNC opens while chain c is current",
    );
    let mut d = stepped();
    let r_floor = floor(&d.r);
    let r1 = must(send(&mut d.r, b"r1"), "R's first send under c + 1");
    forward(
        &mut d.i,
        &r1.frames,
        "I accepts it: chain r2i c is retained",
    );
    assert_eq!(d.i.s.view().cs, 1, "premise: I switched (line 749)");
    let st = d.i.stored();
    assert_eq!(st.hot.recv.epoch(), 1, "premise: chain c + 1 is current");
    let retained: Vec<_> = st
        .hot
        .others
        .iter()
        .filter(|o| o.role == ChainRole::Retained)
        .collect();
    assert_eq!(
        retained.len(),
        1,
        "premise: one retained chain (R7-07 item 2)"
    );
    assert_eq!(retained[0].chain.epoch(), 0);
    assert!(
        retained[0].resync.is_none(),
        "the retained chain has no RSK, r or k (G14)"
    );
    let tags = d.i.s.tags();
    for j in 1..=wnd {
        assert!(
            !tags.contains(&rs_tag(&e0, "r2i", j)),
            "no resync tag {j} of the retained epoch (G12)"
        );
    }
    for j in [1, 2, wnd / 2, wnd] {
        expect_m03_no_trial(
            &mut d.i,
            &resync_frame(&e0, "r2i", rf(0, j, 0, 0, false)),
            &format!("I: RESYNC({j}) under the retained epoch"),
        );
    }
    let i1 = must(send(&mut d.i, b"i1"), "I's first send under c + 1");
    forward(
        &mut d.r,
        &i1.frames,
        "R accepts it: chain i2r c is retained",
    );
    assert_eq!(
        d.r.stored().hot.recv.epoch(),
        1,
        "premise: R's chain c + 1 is current"
    );
    for j in [r_floor, r_floor + wnd - 1] {
        expect_m03_no_trial(
            &mut d.r,
            &resync_frame(&e0, "i2r", rf(0, j, 0, 0, false)),
            &format!("R: RESYNC({j}) under the retained epoch"),
        );
    }
}

/// R stored capped with a capped announcement F = RESYNC(240) of chain c and
/// lease 241, after I's frames up to its proposal; then a power loss and
/// `load` (G2, G7 item 3, G8: nothing fresh, the boot RESYNC stays due).
fn capped_r_at_load() -> (Duo, Proposal, Vec<u8>) {
    let mut d = duo();
    let p = to_proposal(&mut d);
    let cap = m3s::cap();
    let b = d.r.stored().hot.recv.current_block();
    let f_bytes = resync_frame(&d.e0, "r2i", rf(0, cap, 0, b, true));
    assert_eq!(m3s::resync_frame_len(), RESYNC_FRAME_LEN);
    let frame: [u8; RESYNC_FRAME_LEN] = f_bytes.as_slice().try_into().unwrap();
    d.r.edit_stored(|st| {
        st.hot.send = m3s::send_chain("r2i", cap + 1, None, cap + 1);
        st.hot.send_resync = SendResync {
            announced: cap,
            last: Some(LastResync {
                frame,
                ack_epoch: 0,
                ack_block: b,
                capped: true,
            }),
            sealed_since: false,
            acked: 0,
        };
    });
    let load = must(d.r.reboot(), "R's load, capped with a capped announcement");
    assert!(
        load.notices.contains(&Notice::CappedAtLoad),
        "premise: capped at load (send_lease >= A + 240)"
    );
    assert!(
        load.frames.iter().all(|f| *f == f_bytes),
        "premise: load seals nothing fresh, at most F (G7 item 3, G8)"
    );
    assert!(d.r.s.view().capped, "premise: capped");
    (d, p, f_bytes)
}

/// Unit `m3-no-boot-resync-after-chain-replaced` (plan 4.3 line 1181; G8,
/// R7-05 hole 1; line 602 rule (a), line 737). R is capped at load with its
/// boot RESYNC deferred; it accepts I's DATA_RK under c, which replaces its
/// sending chain: no RESYNC is released by that call, by `poll`, or before
/// the first message of the new chain, which is entry (0, 0). Control (the
/// premise that a boot RESYNC was owed): released instead by A rising, R
/// seals the deferred boot RESYNC at block `send_lease` before any message.
pub fn m3_no_boot_resync_after_chain_replaced() {
    let lease = m3s::cap() + 1;
    let (mut d, _, _) = capped_r_at_load();
    let w = floor(&d.r);
    let mut seen = Vec::new();
    let got = must(
        recv(
            &mut d.r,
            &resync_frame(&d.e0, "i2r", rf(0, w, 0, m3s::cap(), false)),
        ),
        "control: a RESYNC raising A to 240",
    );
    assert!(!d.r.s.view().capped, "control: released by A rising");
    seen.extend(reads("r2i", &[d.e0], &got));
    seen.extend(reads(
        "r2i",
        &[d.e0],
        &must(poll(&mut d.r), "control: poll"),
    ));
    // R's chain stands at block `lease`, above the reader's table (erratum of
    // 2026-11-24).
    let sent = must(send(&mut d.r, b"after"), "control: send");
    seen.extend(
        sent.frames
            .iter()
            .map(|f| read_at_block("r2i", &d.e0, lease, f)),
    );
    let first_msg = seen
        .iter()
        .position(|r| matches!(r, Read::Msg { .. }))
        .expect("control: the send's message");
    assert!(
        seen[..first_msg]
            .iter()
            .any(|r| matches!(r, Read::Resync { c: 0, j, .. } if *j == lease)),
        "control: the deferred boot RESYNC({lease}) before any message (G8): {seen:?}"
    );
    let (mut d, p, _) = capped_r_at_load();
    let (e0, e1) = (d.e0, d.e1());
    let rk = p.frames.last().unwrap();
    let got = must(
        recv(&mut d.r, rk),
        "R accepts I's DATA_RK under c (line 737)",
    );
    assert_eq!(f0s::delivered(&got), Some(p.body));
    let v = d.r.s.view();
    assert_eq!(
        (v.cs, v.capped),
        (1, false),
        "premise: the sending chain is replaced"
    );
    assert!(
        got.frames.is_empty(),
        "no boot RESYNC for the new chain: {:?}",
        reads("r2i", &[e0, e1], &got)
    );
    let polled = must(poll(&mut d.r), "R's poll");
    assert!(
        polled.frames.is_empty(),
        "poll owes nothing: {:?}",
        reads("r2i", &[e0, e1], &polled)
    );
    let sent = must(send(&mut d.r, b"after"), "R's first send in the new chain");
    let got = reads("r2i", &[e0, e1], &sent);
    assert!(
        matches!(
            got.as_slice(),
            [Read::Msg {
                c: 1,
                j: 0,
                i: 0,
                ..
            }]
        ),
        "the new chain's first frame is its message (0, 0), no boot RESYNC (G8): {got:?}"
    );
}

/// The stored sending chain is epoch `e`'s, as computed: position (0, 0) not
/// entered, lease 0, `BK_0 = CK`, its own RSK, and A = 0, a = 0, no F, m = 0.
fn assert_new_chain(x: &Side, e: &Ep, what: &str) {
    let st = x.stored();
    assert_eq!(st.hot.send.position(), (e.c, 0, 0), "{what}: position");
    assert!(!st.hot.send.entered(), "{what}: block 0 not entered");
    assert_eq!(st.hot.send.send_lease(), 0, "{what}: send_lease 0 (G1)");
    assert!(
        st.hot.send.holds_block_key(&e.ck(x.dir())),
        "{what}: holds CK of epoch {} as BK_0 (§7.2)",
        e.c
    );
    assert_eq!(
        st.hot.send_rsk.expose(),
        &e.rsk(x.dir()),
        "{what}: the RSK of epoch {} (G1)",
        e.c
    );
    assert_eq!(
        st.hot.send_resync,
        SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: 0,
        },
        "{what}: A = 0, a = 0, no F, m = 0 in the commit of the switch (G14, R7-06, line 603)"
    );
    assert!(st.hot.proposed.is_none(), "{what}: no proposed chain");
}

/// Unit `m3-a-resets-with-sending-epoch` (plan 4.3 line 1182; G1, G14, R7-06;
/// line 603 "A = 0 when an epoch begins"; experiment f17). For the acceptor
/// (line 737) and for the proposer (line 749), chain c holds A > 0, a > 0,
/// F and m = 1 before the switch; the record the switch commits holds the
/// chain c + 1 with A = 0, a = 0, no F, m = 0.
pub fn m3_a_resets_with_sending_epoch() {
    let epb = m3s::entries_per_block();
    let mut d = duo();
    let e0 = d.e0;
    // R fills block 0 and enters block 1 (rule (b)); I accepts all of it, so
    // I's hello reports R's b = 1 and raises R's A.
    for n in 0..=epb {
        let out = must(
            send(&mut d.r, format!("r{n}").as_bytes()),
            "R's epoch-0 send",
        );
        forward(&mut d.i, &out.frames, "I accepts R's epoch-0 frames");
    }
    let p = to_proposal(&mut d);
    let e1 = d.e1();
    let before = d.r.stored().hot.send_resync;
    assert!(
        before.acked > 0 && before.announced > 0 && before.last.is_some() && before.sealed_since,
        "premise: R's chain c has A, a, F and m = 1: {before:?}"
    );
    forward(&mut d.r, &p.frames, "R accepts the proposal (line 737)");
    assert_new_chain(&d.r, &e1, "R, the acceptor");
    // I: A of its chain c raised by a RESYNC of R's chain c (sealed by the
    // test: R's own chain c is erased), reporting I's current block.
    let ack = d.i.stored().hot.send.position().1;
    let w = floor(&d.i);
    must(
        recv(&mut d.i, &resync_frame(&e0, "r2i", rf(0, w, 0, ack, false))),
        "I accepts R's RESYNC under c",
    );
    let before = d.i.stored().hot.send_resync;
    assert!(
        before.acked == ack
            && ack > 0
            && before.announced > 0
            && before.last.is_some()
            && before.sealed_since,
        "premise: I's chain c has A = {ack}, a, F and m = 1: {before:?}"
    );
    let r1 = must(send(&mut d.r, b"r1"), "R's first send under c + 1");
    forward(&mut d.i, &r1.frames, "I accepts it (line 749)");
    assert_eq!(d.i.s.view().cs, 1, "premise: I switched");
    assert_new_chain(&d.i, &e1, "I, the proposer");
}

/// Unit `m3-epoch-change-before-ack-fields` (plan 4.3 line 1183; G13, R7-06;
/// line 605, line 749; W4 step 4). The proposer accepts a RESYNC under c + 1:
/// (i) reporting `ack_epoch` c + 1, it switches first and then raises A of the
/// new chain to the report, in the one receipt commit; (ii) reporting epoch c,
/// it switches and A of the new chain stays 0.
pub fn m3_epoch_change_before_ack_fields() {
    let ack = 3; // a test input
    for (ack_epoch, want) in [(1u32, ack), (0, 0)] {
        let mut d = stepped();
        let e1 = d.e1();
        must(
            recv(
                &mut d.i,
                &resync_frame(&e1, "r2i", rf(1, 1, ack_epoch, ack, false)),
            ),
            "I accepts R's RESYNC under c + 1",
        );
        let v = d.i.s.view();
        assert_eq!(
            (v.ratchet, v.cs),
            (Some(RatchetState::Wait), 1),
            "the frame under c + 1 switches I (line 749)"
        );
        let st = d.i.stored();
        assert_eq!(
            st.cold.ratchet.as_ref().map(|r| r.cs),
            Some(1),
            "stored cs = c + 1"
        );
        assert_eq!(st.hot.send.position().0, 1, "stored sending chain is c + 1");
        assert_eq!(
            st.hot.send_resync.acked, want,
            "ack_epoch {ack_epoch}: A of the new chain after the switch-first order of G13"
        );
    }
}

/// Unit `m3-rule-c-watches-acknowledged-chain` (plan 4.3 line 1184; G10, G1
/// "L", R7-30; line 601, line 602 rule (c)). R's F reports (c, j0) with j0 >=
/// 64; after R hears I under c + 1 the report names chain c + 1 at b = 0 and
/// L = 0 (F reports another epoch). Rule (c) stays silent at b = 0 and at b =
/// 62 of that chain, although chain c stands at j0, and fires at b = 64.
pub fn m3_rule_c_watches_acknowledged_chain() {
    let stale = m3s::stale();
    let mut d = stepped();
    let (e0, e1) = (d.e0, d.e1());
    let j0 = stale + stale / 2;
    let got = must(
        recv(&mut d.r, &resync_frame(&e0, "i2r", rf(0, j0, 0, 0, true))),
        "R accepts a flagged RESYNC under c",
    );
    let (c, _, f, _) = only_resync("r2i", &[e0, e1], &got, "R's reply");
    assert_eq!(
        (c, f.ack_epoch, f.ack_block),
        (1, 0, j0),
        "premise: R's F reports (c, {j0})"
    );
    let got = must(
        recv(&mut d.r, &data_frame(&e1, "i2r", 0, 0, b"under c+1")),
        "R accepts I's first frame under c + 1",
    );
    assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"under c+1"[..]));
    let st = d.r.stored();
    assert_eq!(
        (st.hot.recv.epoch(), st.hot.recv.current_block()),
        (1, 0),
        "premise: the report names chain c + 1 at b = 0"
    );
    assert!(
        got.frames.is_empty(),
        "rule (c) watches the chain the report names (b = 0), not chain c (b = {j0}) (G10): {:?}",
        reads("r2i", &[e0, e1], &got)
    );
    let got = must(
        recv(
            &mut d.r,
            &resync_frame(&e1, "i2r", rf(1, stale - 2, 1, 0, false)),
        ),
        "b moves to 62 in chain c + 1",
    );
    assert!(
        got.frames.is_empty(),
        "b = {} < L + {stale}, L = 0 (G1: F reports another epoch): {:?}",
        stale - 2,
        reads("r2i", &[e0, e1], &got)
    );
    let got = must(
        recv(
            &mut d.r,
            &resync_frame(&e1, "i2r", rf(1, stale, 1, 0, false)),
        ),
        "b moves to 64 in chain c + 1",
    );
    let (c, _, f, _) = only_resync("r2i", &[e0, e1], &got, "rule (c)");
    assert_eq!(
        (c, f.epoch, f.ack_epoch, f.ack_block, f.capped),
        (1, 1, 1, stale, false),
        "rule (c) fires at b = L + {stale} of the chain the report names (G10)"
    );
}

/// Unit `m3-rule-c-with-ahead-chain-held` (plan 4.3 line 1185; G10, R7-30;
/// line 602 rule (c), line 601 Decision r3). With an ahead chain c + 1 at
/// b = 0, rule (c) fires on the current chain c: at the proposer (which seals
/// under c) and at the acceptor (which seals under c + 1, reporting c).
pub fn m3_rule_c_with_ahead_chain_held() {
    let stale = m3s::stale();
    for proposer in [true, false] {
        let mut d = stepped();
        let (e0, e1) = (d.e0, d.e1());
        let x = if proposer { &mut d.i } else { &mut d.r };
        let peer_dir = x.peer_dir();
        let st = x.stored();
        assert_eq!(st.hot.recv.epoch(), 0, "premise: current chain c");
        assert!(
            st.hot.others.iter().any(|o| o.role == ChainRole::Ahead
                && o.chain.epoch() == 1
                && o.chain.current_block() == 0),
            "premise: an ahead chain c + 1 at b = 0"
        );
        let l = match &st.hot.send_resync.last {
            Some(f) if f.ack_epoch == 0 => f.ack_block,
            _ => 0,
        };
        let b = st.hot.recv.current_block();
        assert!(l + stale - 2 > b + 1, "premise: the first RESYNC moves b");
        // ack_block = the sending block keeps rule (g) quiet (line 602).
        let ack = st.hot.send.position().1;
        let ack_epoch = st.hot.send.position().0;
        let ack = if ack_epoch == 0 { ack } else { 0 };
        let got = must(
            recv(
                x,
                &resync_frame(&e0, peer_dir, rf(0, l + stale - 2, 0, ack, false)),
            ),
            "b moves to L + 62 in chain c",
        );
        assert!(
            got.frames.is_empty(),
            "proposer {proposer}: b < L + {stale}: {:?}",
            reads(x.dir(), &[e0, e1], &got)
        );
        let got = must(
            recv(
                x,
                &resync_frame(&e0, peer_dir, rf(0, l + stale, 0, ack, false)),
            ),
            "b moves to L + 64 in chain c",
        );
        let (c, _, f, _) = only_resync(x.dir(), &[e0, e1], &got, "rule (c)");
        let sending = if proposer { 0 } else { 1 };
        assert_eq!(
            (c, f.epoch, f.ack_epoch, f.ack_block, f.capped),
            (sending, sending, 0, l + stale, false),
            "proposer {proposer}: rule (c) fires on the current chain c, not the ahead chain (G10)"
        );
    }
}

/// Unit `m3-rule-g-fires-on-older-ack-epoch` (plan 4.3 line 1186; G11, R7-31,
/// G6 item 2; line 602 rule (g); W4 step 6). R sends under c + 1, unheard. A
/// fresh RESYNC of I reporting `ack_epoch` c, accepted at R's sending block
/// 1, does nothing; one accepted at block 2, with an `ack_block` far above
/// R's block, acts as rule (g) with `ack_block` 0: R's next block start
/// seals RESYNC(3) under c + 1 before its message (rule (b) is not due: R
/// heard I in block 2). I opens it, switches (line 749) and reads R again.
pub fn m3_rule_g_fires_on_older_ack_epoch() {
    let epb = m3s::entries_per_block() as u8;
    let mut d = stepped();
    let (e0, e1) = (d.e0, d.e1());
    // R's frames under c + 1 are lost from here on, until the end.
    send_until(&mut d.r, &[e1], 1, 0, "R enters block 1");
    let w = floor(&d.r);
    let got = must(
        recv(&mut d.r, &resync_frame(&e0, "i2r", rf(0, w, 0, 0, false))),
        "R accepts I's RESYNC reporting epoch c, at R's block 1",
    );
    assert!(got.frames.is_empty(), "mid-block: nothing now");
    for rel in send_until(&mut d.r, &[e1], 1, epb - 1, "R fills block 1") {
        assert_eq!(rel.frames.len(), 1, "mid-block sends release one frame");
    }
    let start2 = must(send(&mut d.r, b"block 2"), "R enters block 2");
    let got = reads("r2i", &[e1], &start2);
    assert!(
        matches!(
            got.as_slice(),
            [Read::Msg {
                c: 1,
                j: 2,
                i: 0,
                ..
            }]
        ),
        "block 1 < 2: G11 does not act; R heard I in block 1, so no rule (b): {got:?}"
    );
    let far = m3s::cap(); // an ack_block far above R's block (a test input)
    let w = floor(&d.r);
    let got = must(
        recv(&mut d.r, &resync_frame(&e0, "i2r", rf(0, w, 0, far, false))),
        "R accepts I's RESYNC reporting epoch c, at R's block 2",
    );
    assert!(
        got.frames.is_empty(),
        "mid-block: owed at the next block start (G6 item 2)"
    );
    for rel in send_until(&mut d.r, &[e1], 2, epb - 1, "R fills block 2") {
        assert_eq!(rel.frames.len(), 1, "mid-block sends release one frame");
    }
    let report = d.r.stored().hot.recv.current_block();
    let start3 = must(send(&mut d.r, b"block 3"), "R enters block 3");
    let got = reads("r2i", &[e0, e1], &start3);
    assert_eq!(got.len(), 2, "a RESYNC then the message: {got:?}");
    match &got[0] {
        Read::Resync { c: 1, j: 3, f } => assert_eq!(
            (f.epoch, f.ack_epoch, f.ack_block, f.capped),
            (1, 0, report, false),
            "R's RESYNC(3) reports (c, b)"
        ),
        other => panic!("G11: RESYNC(3) under c + 1 at the block start, got {other:?}"),
    }
    assert!(
        matches!(
            got[1],
            Read::Msg {
                c: 1,
                j: 3,
                i: 0,
                ..
            }
        ),
        "then the message (3, 0): {:?}",
        got[1]
    );
    must(
        recv(&mut d.i, &start3.frames[0]),
        "I opens R's RESYNC(3) (W4 step 6)",
    );
    assert_eq!(d.i.s.view().cs, 1, "I switches (line 749)");
    let got = must(
        recv(&mut d.i, &start3.frames[1]),
        "I accepts R's message (3, 0)",
    );
    assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"block 3"[..]));
}

/// Unit `m3-new-epoch-loss-is-bounded` (plan 4.3 line 1187; R7-31, G11; line
/// 602 rules (b) and (g), line 607 claim (2); W4 step 6). After the step,
/// every frame of R's first 64 sends under c + 1 is lost; from then on both
/// directions deliver and the parties alternate one send each. The first
/// message of R delivered to I lies within 4 blocks of R's first kept frame
/// (the plan's reading of "a few blocks"), not at block 240; every later R
/// message is delivered, once.
pub fn m3_new_epoch_loss_is_bounded() {
    const LOST: u32 = 64; // plan 4.3 line 1187: "the acceptor's first 64 frames"
    const BOUND: u32 = 4; // plan 4.3 line 1187: the plan's reading of R7-31's "a few blocks"
    let epb = m3s::entries_per_block();
    assert_eq!(
        LOST,
        2 * epb,
        "premise: the lost frames are blocks 0 and 1 (line 53)"
    );
    let mut d = stepped();
    let e1 = d.e1();
    let mut kept_from: Option<u32> = None;
    let mut resumed: Option<u32> = None;
    let mut after = 0;
    for n in 1..=(LOST + (BOUND + 2) * epb) {
        let body = format!("r{n}").into_bytes();
        let out = must(send(&mut d.r, &body), "R's send");
        let (msg, before) = out
            .frames
            .split_last()
            .expect("a send releases its message");
        let at = match read("r2i", &[e1], msg) {
            Read::Msg { j, .. } => Some(j),
            _ => None,
        };
        if n > LOST {
            if kept_from.is_none() {
                kept_from = Some(at.expect("R's first kept frame is under c + 1"));
            }
            for f in before {
                match recv(&mut d.i, f) {
                    Ok(got) => assert!(got.deliver.is_none(), "a RESYNC delivers no body"),
                    Err(CoreError::Reject(FailureId::M03)) if resumed.is_none() => {}
                    Err(e) => panic!("R's RESYNC of send {n} refused: {e:?}"),
                }
            }
            match recv(&mut d.i, msg) {
                Ok(got) => {
                    assert_eq!(
                        f0s::delivered(&got),
                        Some(body),
                        "send {n}: R's body, delivered once"
                    );
                    if resumed.is_none() {
                        resumed = Some(at.expect("the first delivered frame is under c + 1"));
                    }
                }
                Err(CoreError::Reject(FailureId::M03)) if resumed.is_none() => {}
                Err(e) => panic!("after delivery resumed, R's send {n} is refused: {e:?}"),
            }
            if resumed.is_some() {
                after += 1;
                if after > 4 {
                    break;
                }
            }
        }
        let body = format!("i{n}").into_bytes();
        let out = must(send(&mut d.i, &body), "I's send");
        let got = forward(&mut d.r, &out.frames, "R accepts I's frames");
        assert_eq!(last_delivered(&got), Some(body), "the link I to R works");
    }
    let from = kept_from.expect("frames after the loss");
    let at = resumed.unwrap_or_else(|| {
        panic!("delivery under c + 1 did not resume within {BOUND} blocks of block {from} (R7-31)")
    });
    assert!(
        at <= from + BOUND,
        "delivery resumed at block {at}, more than {BOUND} blocks after block {from} (R7-31)"
    );
}

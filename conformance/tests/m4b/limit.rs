//! M4b units of LIMIT, the uniform body limit and the release of the cap by
//! chain replacement (plan 2026-11-21, 4.3; spec §7.2 line 560, §7.3, §7.5
//! line 589, §7.6 line 603, §9.1 lines 725 to 727, §9.2 lines 731 to 755;
//! rulings R7-11, R7-33, R7-37 as reviewed; plan 1.5 "The cap and LIMIT as
//! levels", 1.6.4 `SessionView`, 1.7 send steps 1 to 7).
//!
//! Session level: two `Session`s from `establish_full`, real in-memory
//! stores, power loss with `into_medium().reboot()`, `Store::boot` and
//! `Session::load` (`m3s::Side::reboot`). Far positions (block 2^19 - 1, a
//! capped sender) are reached by editing the stored state through the codec
//! and rebooting (`m3s::Side::edit_stored`), never by millions of sends.
//! Every number is read from the frozen text: 2^19 from line 560
//! (`m3s::max_block`), the cap 240 from line 603 (`m3s::cap`), 32 entries
//! per block from §7.2, the cadence 32 from line 725 (`m4as::cadence_frames`),
//! the frame overhead and the DATA_RK plaintext from §7.1, the largest frames
//! from the §12 table. Entries are derived by the test (§7.2, §7.6 line 595,
//! §9.1) with the §3 labels, never read back from the code under test.
//!
//! Every frame a call releases is forwarded in order (rule (d) hello, G8
//! boot RESYNC, rule (b)); no unit assumes one frame per send.

use cairn_conformance::spec;
use cairn_core::{
    open_frame, CoreError, Entry, FailureId, FrameType, Notice, Plain, Profile, RatchetState,
    Released, ResyncFields, Role, Session, SessionView, ShowError, Skipped, FAST_LINK, MESHCORE,
    MESHTASTIC, RETICULUM,
};
use cairn_primitives::CheckedEntropy;

use crate::f0s;
use crate::m3s::{self, must, Events, Seq, Side};
use crate::m4as;

// ---------------------------------------------------------------------------
// Values read from the specification text.
// ---------------------------------------------------------------------------

/// Block 2^19 - 1, the last block of a chain (line 560: "block index
/// `j < 2^19`"); LIMIT holds while the next message entry is in it (R7-33).
pub(crate) fn last_block() -> u32 {
    m3s::max_block() - 1
}

/// Entries per block (§7.2), as a `u8` index bound.
pub(crate) fn epb() -> u8 {
    u8::try_from(m3s::entries_per_block()).unwrap()
}

/// A value of A at which no block up to 2^19 is capped (line 603: a sender
/// may not enter j >= A + 240, so 2^19 < A + 240). Block 2^19 is included
/// so that a spent chain, whose next entry is (2^19, 0), is not also capped:
/// its refusal is then M-10 alone (R7-33 "when no entry remains, every send
/// is refused"), not the cap's `Capped`.
pub(crate) fn uncapped_acked() -> u32 {
    let a = m3s::max_block() - m3s::cap() + 1;
    assert!(m3s::max_block() < a + m3s::cap(), "2^19 is below A + cap");
    assert!(a < m3s::max_block(), "A is a block number (line 560)");
    a
}

/// §7.1 "Frame: DATA_RK plaintext", "Total: 33": the bytes before the body.
pub(crate) fn rk_fixed() -> usize {
    spec::frame_total("DATA_RK plaintext")
}

/// The §7.1 type code of `name`.
pub(crate) fn code(name: &str) -> u8 {
    m3s::type_code(name)
}

/// The largest Cairn frame of `profile` in the §12 table, checked against
/// the profile's constant (which `m2_every_profile_equals_the_tables` pins).
pub(crate) fn largest_frame(profile: &Profile) -> usize {
    let rows = spec::table_after("§12");
    let row = rows
        .iter()
        .find(|r| r.cells[0].starts_with(profile.name))
        .unwrap_or_else(|| panic!("no §12 row for {}", profile.name));
    let digits: String = row.cells[1]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let largest: usize = digits.parse().unwrap();
    assert_eq!(
        profile.max_frame, largest,
        "{}: the profile's frame limit is §12's",
        profile.name
    );
    largest
}

/// The largest body field a side states for `profile` (draft §7.8.2 "What a
/// side states"): its largest frame minus the overhead (21) minus the
/// DATA_RK prefix (33), so that every body fits DATA_RK (R7-11).
pub(crate) fn stated_max_body(profile: &Profile) -> usize {
    largest_frame(profile) - m3s::overhead() - rk_fixed()
}

/// The largest user body a full session's sender accepts once the exchange
/// is done, in every state: R7-11 as amended by R7-C8 (draft §7.8.4), with
/// `F = min(own.max_frame, peer.max_frame)` and `B = min(F - 21 - 33,
/// peer.max_body)`, the content limit is `B - 1` (one byte for the
/// application type). In these units both sides state `profile` (the
/// exchanged statement is the peer's own stored one, `exchange`).
pub(crate) fn body_limit(profile: &Profile) -> usize {
    let (own_frame, peer_frame) = (largest_frame(profile), largest_frame(profile));
    let peer_body = stated_max_body(profile);
    let f = own_frame.min(peer_frame);
    (f - m3s::overhead() - rk_fixed()).min(peer_body) - 1
}

// ---------------------------------------------------------------------------
// Sessions.
// ---------------------------------------------------------------------------

/// Two nodes with sessions from `establish_full` (plan 1.6.4), as
/// `m3s::Side`s. The pairing inputs are `f0s::full_seed`'s; the test's own
/// entries (`m3s::msg_entry`, `m3s::resync_entry_bytes`) use the same `S_0`.
/// The R7-C8 capability exchange is completed at setup (`exchange`).
pub(crate) fn pair_with(profile: Profile) -> (Side, Side) {
    assert_eq!(f0s::S0, m3s::S0, "the entries the test derives use S_0");
    assert_eq!(f0s::TH, m3s::TH);
    assert_eq!((f0s::fp(1), f0s::fp(2)), (m3s::fp(1), m3s::fp(2)));
    let mut r = m3s::rng(1);
    let mut si = m3s::new_store(&mut r);
    let mut sr = m3s::new_store(&mut r);
    let i = must(
        Session::establish_full(
            &mut si,
            0,
            m3s::fp(2),
            f0s::full_seed(Role::I),
            profile,
            false,
            &mut r,
        ),
        "establish_full (I)",
    );
    let rs = must(
        Session::establish_full(
            &mut sr,
            0,
            m3s::fp(1),
            f0s::full_seed(Role::R),
            profile,
            false,
            &mut r,
        ),
        "establish_full (R)",
    );
    drop((i, rs));
    let (i, rs) = exchange(&mut si, &mut sr, profile);
    (
        Side {
            role: Role::I,
            store: si,
            s: i,
            audit: Events::default(),
            rng: m3s::rng(2),
        },
        Side {
            role: Role::R,
            store: sr,
            s: rs,
            audit: Events::default(),
            rng: m3s::rng(3),
        },
    )
}

/// `pair_with(MESHTASTIC)`: the profile `m3s::Side::reboot` loads with.
pub(crate) fn pair() -> (Side, Side) {
    pair_with(MESHTASTIC)
}

// ---------------------------------------------------------------------------
// The capability exchange of proposed ruling R7-C8, completed at setup.
// ---------------------------------------------------------------------------

/// R7-C8 (proposed ruling, `stages/00_design/output/u5_capabilities_design.md`;
/// draft `docs/spec-drafts/v0.4/capabilities.md` §7.8.7): the core codec
/// version that holds the capability state.
pub(crate) const CAPS_CODEC_VERSION: u8 = 3;
/// The 28 capability bytes of the hot record (draft §7.8.7): own generation
/// (4), own capability fields (8), the peer's accepted generation (4) and
/// capability fields (8), `acked` (4). They follow the counters row, before
/// the skipped section (as `f0/codec.rs` pins).
pub(crate) const CAPS_HOT: usize = 4 + 8 + 4 + 8 + 4;
const OWN_GEN: usize = 0;
const OWN_CAPS: usize = 4;
const PEER_GEN: usize = 12;
const PEER_CAPS: usize = 16;
const ACKED: usize = 24;

/// Offset of the capability state in the hot record of a session with no
/// skipped key (its last byte is the skipped count 0).
fn caps_at(hot: &[u8], what: &str) -> usize {
    assert_eq!(
        hot[0], CAPS_CODEC_VERSION,
        "{what}: the hot record is core codec version 3 (R7-C8), which holds the capability state"
    );
    assert_eq!(hot.last(), Some(&0), "{what}: no skipped key yet");
    hot.len() - 1 - CAPS_HOT
}

fn be32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// The capability state a fresh full session stores (§7.8.5 "Creation"):
/// own generation 1, no peer statement, nothing acknowledged. Returns the
/// offset and the own capability fields as stored.
fn fresh_caps(hot: &[u8], what: &str) -> (usize, [u8; 8]) {
    let at = caps_at(hot, what);
    assert_eq!(be32_at(hot, at + OWN_GEN), 1, "{what}: own generation 1");
    assert_eq!(be32_at(hot, at + PEER_GEN), 0, "{what}: no peer statement");
    assert_eq!(be32_at(hot, at + ACKED), 0, "{what}: nothing acknowledged");
    let own: [u8; 8] = hot[at + OWN_CAPS..at + OWN_CAPS + 8].try_into().unwrap();
    (at, own)
}

/// Write into `store`'s fresh session 0 the state a completed exchange
/// leaves (§7.8.5): the peer's statement, generation 1 with `peer_caps`, is
/// accepted, and the peer has acknowledged generation 1 of this side. Then
/// `Session::load` with `profile` (whose statement is the stored own one, so
/// nothing is restated) and check that the load released nothing.
pub(crate) fn exchanged_store(
    store: &mut m3s::St,
    peer_caps: [u8; 8],
    profile: Profile,
    what: &str,
) -> Session {
    let (mut hot, cold) = store.load_session(0).unwrap();
    let (at, _) = fresh_caps(&hot, what);
    hot[at + PEER_GEN..at + PEER_GEN + 4].copy_from_slice(&1u32.to_be_bytes());
    hot[at + PEER_CAPS..at + PEER_CAPS + 8].copy_from_slice(&peer_caps);
    hot[at + ACKED..at + ACKED + 4].copy_from_slice(&1u32.to_be_bytes());
    store
        .commit_session::<Seq>(0, &hot, Some(&cold), None)
        .unwrap();
    let mut audit = Events::default();
    let (s, released) = must(
        Session::load::<_, Seq>(store, 0, profile, false, &mut audit, None),
        &format!("{what}: load after the exchange"),
    );
    assert!(
        released.frames.is_empty() && released.deliver.is_none(),
        "{what}: a fresh session's load releases nothing: {released:?}"
    );
    s
}

/// Complete the R7-C8 capability exchange of a fresh pair (I's statement,
/// R's answer, I's answer: draft §7.8.5 "Exchange gate") as the state it
/// leaves, without frames: each side holds the other's generation-1
/// statement (its own capability fields, read from the other's store) and
/// `acked` = 1. At the session level no call releases a statement
/// (statements leave only at `Node::tick`), and a statement the test sealed
/// under the peer's entries would take an entry the real peer then uses, so
/// the exchange is written into the stored state, as the far positions of
/// this suite are (`m3s::Side::edit_stored`). No message entry is used, so
/// every position, count and cadence of the units is as before R7-C8.
pub(crate) fn exchange(si: &mut m3s::St, sr: &mut m3s::St, profile: Profile) -> (Session, Session) {
    let (_, i_caps) = fresh_caps(&si.load_session(0).unwrap().0, "I");
    let (_, r_caps) = fresh_caps(&sr.load_session(0).unwrap().0, "R");
    (
        exchanged_store(si, r_caps, profile, "I"),
        exchanged_store(sr, i_caps, profile, "R"),
    )
}

/// `f0s::full_pair()` with the exchange completed (`exchange`).
pub(crate) fn full_pair() -> f0s::Pair {
    let mut p = f0s::full_pair();
    let (i, r) = exchange(&mut p.si, &mut p.sr, MESHTASTIC);
    p.i = i;
    p.r = r;
    p
}

/// How a send gets its entropy (M4a ruling 6: the RNG test has failed with
/// no source or with a source the checked wrapper refuses).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Mode {
    Rng,
    NoRng,
    Stuck,
}

pub(crate) const MODES: [Mode; 3] = [Mode::Rng, Mode::NoRng, Mode::Stuck];

pub(crate) fn send_mode(x: &mut Side, body: &[u8], mode: Mode) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    match mode {
        Mode::Rng => {
            x.s.send_message::<_, Seq>(&mut x.store, body, 0, &mut audit, Some(&mut x.rng))
        }
        Mode::NoRng => {
            x.s.send_message::<_, Seq>(&mut x.store, body, 0, &mut audit, None)
        }
        Mode::Stuck => {
            let mut stuck = CheckedEntropy::new(m4as::Stuck);
            x.s.send_message(&mut x.store, body, 0, &mut audit, Some(&mut stuck))
        }
    }
}

/// A send with a working entropy source.
pub(crate) fn send(x: &mut Side, body: &[u8]) -> Result<Released, CoreError> {
    send_mode(x, body, Mode::Rng)
}

pub(crate) fn recv(x: &mut Side, frame: &[u8]) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.on_frame::<_, Seq>(&mut x.store, frame, 0, &mut audit, Some(&mut x.rng))
}

/// The message frame of a send: the last frame, every frame before it a
/// RESYNC (line 567 "send it first").
pub(crate) fn message_of<'a>(released: &'a Released, what: &str) -> &'a [u8] {
    let Some((last, before)) = released.frames.split_last() else {
        panic!("{what}: the send released no frame: {released:?}");
    };
    for frame in before {
        assert_eq!(
            f0s::frame_type(frame),
            code("RESYNC"),
            "{what}: a frame before the message is a RESYNC"
        );
    }
    assert_ne!(
        f0s::frame_type(last),
        code("RESYNC"),
        "{what}: the last frame is the message"
    );
    last
}

/// Every frame of `frames`, in order, accepted by `to`.
pub(crate) fn pass(frames: &[Vec<u8>], to: &mut Side, what: &str) -> Vec<Released> {
    frames
        .iter()
        .enumerate()
        .map(|(n, f)| must(recv(to, f), &format!("{what}: frame {n} at the peer")))
        .collect()
}

/// The bodies delivered by `results`, in order.
pub(crate) fn delivered_by(results: &[Released]) -> Vec<Vec<u8>> {
    results.iter().filter_map(f0s::delivered).collect()
}

/// One send of `body` by `from`, every frame forwarded to `to`, which
/// delivers exactly `body`. Returns what the send released.
pub(crate) fn deliver(from: &mut Side, to: &mut Side, body: &[u8], what: &str) -> Released {
    let sent = must(send(from, body), &format!("{what}: send"));
    message_of(&sent, what);
    let got = pass(&sent.frames, to, what);
    assert_eq!(
        delivered_by(&got),
        vec![body.to_vec()],
        "{what}: the peer delivers the body once"
    );
    sent
}

/// How many times `notice` is in `released`.
pub(crate) fn count(released: &Released, notice: Notice) -> usize {
    released.notices.iter().filter(|n| **n == notice).count()
}

/// Everything about a session the public API shows, and the medium's count.
#[derive(Debug, PartialEq)]
pub(crate) struct Snap {
    pub encoded: (Vec<u8>, Vec<u8>),
    pub records: (Vec<u8>, Vec<u8>),
    pub view: SessionView,
    pub tags: Vec<[u8; 4]>,
    pub mutations: u64,
}

pub(crate) fn snap(x: &Side) -> Snap {
    Snap {
        encoded: x.encoded(),
        records: x.records(),
        view: x.s.view(),
        tags: x.s.tags(),
        mutations: x.mutations(),
    }
}

// ---------------------------------------------------------------------------
// Far positions and reading frames there.
// ---------------------------------------------------------------------------

/// Edit `x`'s stored sending chain (epoch 0, `cs` = 0) to stand at `block`,
/// not entered, with `send_lease = block` and A = `acked` (the other G1
/// fields as stored), then power loss and `load` (W3). Returns what `load`
/// released (G8 seals the boot RESYNC at `send_lease`; M3 ruling 6 for a
/// capped boot).
pub(crate) fn boot_sending_at(x: &mut Side, block: u32, acked: u32) -> Released {
    let dir = x.dir();
    x.edit_stored(|st| {
        st.hot.send = m3s::send_chain(dir, block, None, block);
        st.hot.send_resync.acked = acked;
    });
    must(x.reboot(), "power loss and load at the edited position")
}

/// I's first send: rule (d) releases the hello RESYNC(1) and then DATA
/// (decisions 2026-11-23, M3 item 5), so I's epoch-0 chain has sealed
/// before any edit (G8 then applies at the next boot).
pub(crate) fn hello(i: &mut Side) -> Released {
    let sent = must(send(i, b"hello"), "I's first send (the hello)");
    let msg = message_of(&sent, "the hello");
    assert_eq!(f0s::frame_type(msg), code("DATA"), "c = 0: DATA");
    sent
}

/// `frame` opened with the test's entries of block `j` of `dir`'s epoch-0
/// chain (§7.2): its type, entry index and plaintext.
pub(crate) fn open_in_block(
    dir: &'static str,
    j: u32,
    frame: &[u8],
) -> Option<(FrameType, u8, Vec<u8>)> {
    (0..epb()).find_map(|i| {
        let entry = Entry::from_bytes(&m3s::msg_entry(dir, j, i), false);
        open_frame(&[&entry], frame)
            .ok()
            .map(|(_, ty, plain)| (ty, i, plain))
    })
}

/// The position of a message frame in block `j`, or a panic naming `what`.
pub(crate) fn at_block(
    dir: &'static str,
    j: u32,
    frame: &[u8],
    what: &str,
) -> (FrameType, u8, Vec<u8>) {
    open_in_block(dir, j, frame)
        .unwrap_or_else(|| panic!("{what}: the frame opens under no entry of block {j}"))
}

/// `(X, absorb)` of a DATA_RK plaintext, at the §7.1 field offsets.
pub(crate) fn proposal_of(plain: &[u8]) -> ([u8; 32], u8) {
    let (xa, xl) = m3s::field_at("DATA_RK plaintext", "ratchet_pk");
    let (aa, al) = m3s::field_at("DATA_RK plaintext", "absorb");
    assert_eq!((xl, al), (32, 1), "§7.1 field sizes");
    (plain[xa..xa + xl].try_into().unwrap(), plain[aa])
}

/// The RESYNC fields of `frame` if it opens under `resync_entry(j)` of `dir`
/// (line 595).
pub(crate) fn resync_at(dir: &str, j: u32, frame: &[u8]) -> Option<ResyncFields> {
    let entry = Entry::from_bytes(&m3s::resync_entry_bytes(dir, j), true);
    let (_, ty, plain) = open_frame(&[&entry], frame).ok()?;
    match Plain::parse(ty, &plain) {
        Ok(Plain::Resync(f)) => Some(f),
        _ => None,
    }
}

/// R7-C8 (draft `docs/spec-drafts/v0.4/capabilities.md` §7.8.1, table
/// "Application types"): the application type of a user message.
pub(crate) const APP_USER: u8 = 0x00;

/// `body` as a full session carries it (draft §7.8.1): every DATA body and
/// every non-empty DATA_RK body is `app_type || content`, a user message is
/// type 0x00 and is delivered as its content. An empty body stays empty (a
/// DATA_RK may carry none, §7.1 line 514).
pub(crate) fn user_body(body: &[u8]) -> Vec<u8> {
    if body.is_empty() {
        return Vec::new();
    }
    [&[APP_USER][..], body].concat()
}

/// A DATA frame the test seals under `entry`, carrying the user message
/// `body` (R7-C8: `0x00 || body`).
pub(crate) fn data_under(entry: &[u8; 48], body: &[u8]) -> Vec<u8> {
    f0s::data_under(entry, &user_body(body))
}

/// A DATA frame under message entry `(j, i)` of `dir`'s epoch-0 chain,
/// carrying the user message `body` (`m3s::data` with the R7-C8 type byte).
pub(crate) fn data(dir: &'static str, j: u32, i: u8, body: &[u8]) -> Vec<u8> {
    m3s::data(dir, j, i, &user_body(body))
}

/// A DATA_RK the test seals under `entry`, plaintext in the §7.1 field order
/// with a raw absorb byte; the body is the user message `body` (R7-C8: its
/// type byte first, `user_body`).
pub(crate) fn data_rk_under(entry: &[u8; 48], x: [u8; 32], absorb: u8, body: &[u8]) -> Vec<u8> {
    let body = &user_body(body)[..];
    let mut plain = Vec::new();
    for (name, len) in spec::frame_fields("DATA_RK plaintext") {
        match name.as_str() {
            "ratchet_pk" => {
                assert_eq!(len, 32);
                plain.extend_from_slice(&x);
            }
            "absorb" => {
                assert_eq!(len, 1);
                plain.push(absorb);
            }
            "body" => plain.extend_from_slice(body),
            other => panic!("DATA_RK plaintext field {other}"),
        }
    }
    m3s::raw_frame(entry, code("DATA_RK"), &plain)
}

/// No released frame is a DATA frame (R7-33: at LIMIT an entry is used only
/// for this party's DATA_RK).
fn assert_no_data(released: &Released, what: &str) {
    for frame in &released.frames {
        assert_ne!(
            f0s::frame_type(frame),
            code("DATA"),
            "{what}: a DATA frame was sealed at LIMIT (R7-33): {released:?}"
        );
    }
}

/// Every send is `Err(Reject(M10))` with nothing changed, whatever the
/// entropy source (R7-33, 1.7 step 3 `Spent` or the Wait row, D-15).
pub(crate) fn assert_refused_m10(x: &mut Side, what: &str) {
    for mode in MODES {
        let before = snap(x);
        assert!(before.view.limit, "{what}: view().limit before the send");
        match send_mode(x, b"held by the caller", mode) {
            Err(CoreError::Reject(FailureId::M10)) => {}
            other => panic!("{what} ({mode:?}): expected Err(Reject(M10)), got {other:?}"),
        }
        assert_eq!(
            snap(x),
            before,
            "{what} ({mode:?}): M-10 \"None\": nothing changed"
        );
    }
}

// ---------------------------------------------------------------------------
// Units.
// ---------------------------------------------------------------------------

/// Unit `m4-limit-holds-from-stored-position` (plan 4.3; line 560, line 589,
/// lines 740, 747, 754; R7-33 re-review "a condition on the stored
/// position"; 1.6.4 `SessionView.limit`; M3 ruling 1 (`load` resumes at
/// `(send_lease, 0)`)).
///
/// W: R in Wait reaches (2^19 - 1, 0) by its own sends from block 2^19 - 2:
/// `view().limit` turns true exactly then; the next send is M-10; after two
/// power losses `view().limit` is true right after `load`, before any call.
/// T: I in Turn at (2^19 - 1, 0) after a boot that sealed RESYNC(2^19 - 1)
/// (G8; 2^19 - 1 < 2^19, G3) and stored `send_lease = 2^19`: `limit` false
/// (the SEND is the proposal); after one more power loss the next entry is
/// (2^19, 0), no entry remains, `limit` true and every send M-10.
/// P (the plan's named case): I proposes at (2^19 - 1, 0); a reboot in
/// Proposing skips the rest of the block (line 589), the next entry is
/// (2^19, 0), `load` seals nothing fresh (no RESYNC at 2^19, G3; at most F
/// byte-identical), `limit` is true and every send is refused, after each of
/// two reboots.
pub fn m4_limit_holds_from_stored_position() {
    let top = last_block();
    let a = uncapped_acked();
    let n = epb();

    // W.
    let (_i, mut r) = pair();
    boot_sending_at(&mut r, top - 1, a);
    let v = r.s.view();
    assert_eq!(v.ratchet, Some(RatchetState::Wait), "W: R waits at c = 0");
    assert!(
        !v.limit && !v.capped,
        "W: next entry (2^19 - 2, 0): neither level: {v:?}"
    );
    for k in 0..n {
        let sent = must(send(&mut r, &[0x57, k]), "W: a send in block 2^19 - 2");
        let (ty, at, _) = at_block("r2i", top - 1, message_of(&sent, "W"), "W");
        assert_eq!(
            (ty, at),
            (FrameType::Data, k),
            "W: Wait/SEND seals DATA at (2^19 - 2, {k})"
        );
        assert_eq!(
            r.s.view().limit,
            k + 1 == n,
            "W: after entry {k}: LIMIT holds iff the next entry is (2^19 - 1, 0)"
        );
    }
    assert_refused_m10(&mut r, "W: Wait at (2^19 - 1, 0)");
    for b in 0..2 {
        must(r.reboot(), "W: power loss and load");
        assert!(
            r.s.view().limit,
            "W, boot {b}: view().limit from the stored position, before any call"
        );
        assert!(
            r.stored().hot.send.send_lease() >= top,
            "W, boot {b}: the stored lease is at or past block 2^19 - 1"
        );
        assert_refused_m10(&mut r, &format!("W, boot {b}"));
    }

    // T.
    let (mut i, _r) = pair();
    hello(&mut i);
    let booted = boot_sending_at(&mut i, top, a);
    let boot: Vec<ResyncFields> = booted
        .frames
        .iter()
        .filter_map(|f| resync_at("i2r", top, f))
        .collect();
    assert_eq!(
        boot.len(),
        1,
        "T: G8 seals the boot RESYNC at send_lease = 2^19 - 1: {booted:?}"
    );
    assert_eq!(boot[0].block, top, "T: it announces 2^19 - 1");
    assert_eq!(
        i.stored().hot.send.send_lease(),
        m3s::max_block(),
        "T: that commit stores send_lease = 2^19 (§7.3 step 2, G3)"
    );
    let v = i.s.view();
    assert_eq!(v.ratchet, Some(RatchetState::Turn), "T: I holds the turn");
    assert!(
        !v.limit,
        "T: Turn at (2^19 - 1, 0) with entries left: the SEND is the proposal, limit false"
    );
    must(i.reboot(), "T: a second power loss");
    let v = i.s.view();
    assert_eq!(v.ratchet, Some(RatchetState::Turn));
    assert!(
        v.limit,
        "T: the next entry is (send_lease, 0) = (2^19, 0) (line 589): no entry remains"
    );
    assert_refused_m10(&mut i, "T: Turn with no entry left");

    // P.
    let (mut i, _r) = pair();
    hello(&mut i);
    boot_sending_at(&mut i, top, a);
    let sent = must(send(&mut i, b"the proposal at LIMIT"), "P: Turn/SEND");
    let (ty, at, _) = at_block("i2r", top, message_of(&sent, "P"), "P");
    assert_eq!(
        (ty, at),
        (FrameType::DataRk, 0),
        "P: the SEND that finds LIMIT holding is the proposal (R7-33)"
    );
    let v = i.s.view();
    assert_eq!(v.ratchet, Some(RatchetState::Proposing));
    assert!(!v.limit, "P: Proposing with 31 entries left: limit false");
    for b in 0..2 {
        let f = i
            .stored()
            .hot
            .send_resync
            .last
            .map(|last| last.frame.to_vec());
        let released = must(i.reboot(), "P: power loss in Proposing at LIMIT");
        for frame in &released.frames {
            assert_eq!(
                Some(frame),
                f.as_ref(),
                "P, boot {b}: load seals nothing fresh at 2^19 (G3); at most F byte-identical"
            );
        }
        let v = i.s.view();
        assert_eq!(v.ratchet, Some(RatchetState::Proposing), "P, boot {b}");
        assert!(
            v.limit,
            "P, boot {b}: the lease skip of line 589 makes the next entry (2^19, 0): view().limit true"
        );
        assert_refused_m10(&mut i, &format!("P, boot {b}"));
    }
}

/// Unit `m4-limit-refuses-data-chunk-ack`, DATA half (plan 4.3; R7-33 "every
/// other frame that needs a message entry is refused (M-10), in every state;
/// so is a SEND in Turn when the RNG test has failed (R-04 is shown and
/// nothing is sent)"; lines 740, 747, 754; R7-14; D-15). The CHUNK and ACK
/// half is `m5-limit-refuses-chunk-and-ack`.
///
/// At LIMIT no DATA frame is ever sealed: Wait refuses every send with
/// `Err(Reject(M10))` whatever the entropy source; Turn with the RNG test
/// failed (no source, a stuck source) seals nothing and returns
/// `Ok(Released { frames: [], notices: [ShowError(RatchetRngFailed)] })` with
/// nothing changed (open-point ruling), and with the RNG passing its SEND is
/// the DATA_RK at (2^19 - 1, 0); Proposing seals only DATA_RK repeats at
/// (2^19 - 1, k), whatever the source; with no entry left every send is M-10.
pub fn m4_limit_refuses_data_chunk_ack() {
    let top = last_block();
    let a = uncapped_acked();
    let n = epb();

    // Wait.
    let (_i, mut r) = pair();
    boot_sending_at(&mut r, top, a);
    assert!(r.s.view().limit, "Wait at (2^19 - 1, 0): view().limit");
    assert_refused_m10(&mut r, "Wait at LIMIT");

    // Turn.
    let (mut i, _r) = pair();
    hello(&mut i);
    boot_sending_at(&mut i, top, a);
    assert!(!i.s.view().limit, "Turn at LIMIT with entries: limit false");
    for mode in [Mode::NoRng, Mode::Stuck] {
        let before = snap(&i);
        let got = must(
            send_mode(&mut i, b"no DATA at LIMIT", mode),
            &format!("Turn at LIMIT, RNG failed ({mode:?})"),
        );
        assert!(
            got.frames.is_empty() && got.deliver.is_none(),
            "Turn at LIMIT, RNG failed ({mode:?}): nothing is sent (R7-33): {got:?}"
        );
        assert_eq!(
            got.notices,
            vec![Notice::ShowError(ShowError::RatchetRngFailed)],
            "Turn at LIMIT, RNG failed ({mode:?}): R-04 is shown (R7-14)"
        );
        assert_eq!(
            snap(&i),
            before,
            "Turn at LIMIT, RNG failed: nothing changed"
        );
    }
    let sent = must(send(&mut i, b"the proposal"), "Turn at LIMIT, RNG passing");
    assert_no_data(&sent, "Turn at LIMIT");
    let (ty, at, _) = at_block("i2r", top, message_of(&sent, "Turn"), "Turn");
    assert_eq!(
        (ty, at),
        (FrameType::DataRk, 0),
        "Turn at LIMIT: the proposal"
    );

    // Proposing.
    for k in 1..n {
        let mode = MODES[usize::from(k) % MODES.len()];
        let what = format!("Proposing at LIMIT, entry {k} ({mode:?})");
        let sent = must(send_mode(&mut i, &[0x50, k], mode), &what);
        assert_no_data(&sent, &what);
        let (ty, at, _) = at_block("i2r", top, message_of(&sent, &what), &what);
        assert_eq!((ty, at), (FrameType::DataRk, k), "{what}: the repeat");
    }
    assert!(i.s.view().limit, "Proposing with no entry left: limit true");
    assert_refused_m10(&mut i, "Proposing at LIMIT, no entry left");
}

/// One state of `m4_body_limit_is_uniform`: `from` in `state` refuses a body
/// of `limit + 1` bytes, sends one of `limit` bytes as a `ty` frame of the
/// exact length, at most the largest frame, and `to` delivers it.
fn largest_body_step(
    from: &mut Side,
    to: &mut Side,
    profile: &Profile,
    state: RatchetState,
    ty: &str,
    what: &str,
) {
    let limit = body_limit(profile);
    let what = format!("{}: {what}", profile.name);
    assert_eq!(from.s.view().ratchet, Some(state), "{what}: the state");
    match send(from, &vec![0x2b; limit + 1]) {
        Err(CoreError::BodyTooLong) => {}
        other => panic!("{what}: a body of limit + 1 bytes: expected BodyTooLong, got {other:?}"),
    }
    let tag = u8::try_from(what.len() % 251).unwrap();
    let body: Vec<u8> = (0..limit).map(|k| (k as u8) ^ tag).collect();
    let sent = must(send(from, &body), &format!("{what}: the largest body"));
    let msg = message_of(&sent, &what);
    assert_eq!(f0s::frame_type(msg), code(ty), "{what}: a {ty} frame");
    let prefix = if ty == "DATA_RK" { rk_fixed() } else { 0 };
    assert_eq!(
        msg.len(),
        m3s::overhead() + prefix + 1 + limit,
        "{what}: the frame carries the whole body after its type byte (R7-C8)"
    );
    assert!(
        msg.len() <= largest_frame(profile),
        "{what}: within the largest frame"
    );
    if ty == "DATA_RK" {
        assert_eq!(
            msg.len(),
            largest_frame(profile),
            "{what}: the largest DATA_RK fills the frame exactly"
        );
    }
    let got = pass(&sent.frames, to, &what);
    assert_eq!(
        delivered_by(&got),
        vec![body],
        "{what}: the peer delivers the largest body"
    );
}

/// Unit `m4-body-limit-is-uniform` (plan 4.3; R7-11 option 1; §7.1 lines
/// 504, 512 to 516; §12 lines 992 to 995; line 727; plan 1.7 send step 2,
/// D-16). For each §12 profile the largest body a sender accepts is the
/// frame limit minus 21 minus 33 in every state: R in Wait (DATA), I in Turn
/// with the cadence not met (DATA), I's proposal (DATA_RK, which then fills
/// the frame exactly), I in Proposing (the DATA_RK repeat), R in Turn at
/// c = 1 (DATA), I in Wait at c = 1 (DATA); one byte more is `BodyTooLong`
/// in each, and the peer delivers each largest body.
pub fn m4_body_limit_is_uniform() {
    for profile in [MESHTASTIC, MESHCORE, RETICULUM, FAST_LINK] {
        let (mut i, mut r) = pair_with(profile);
        largest_body_step(
            &mut r,
            &mut i,
            &profile,
            RatchetState::Wait,
            "DATA",
            "R, Wait at c = 0",
        );
        for k in 0..m4as::cadence_frames() {
            largest_body_step(
                &mut i,
                &mut r,
                &profile,
                RatchetState::Turn,
                "DATA",
                &format!("I, Turn, frame {k}: the cadence not met"),
            );
        }
        largest_body_step(
            &mut i,
            &mut r,
            &profile,
            RatchetState::Turn,
            "DATA_RK",
            "I, Turn with the cadence met: the proposal",
        );
        largest_body_step(
            &mut i,
            &mut r,
            &profile,
            RatchetState::Proposing,
            "DATA_RK",
            "I, Proposing: the repeat",
        );
        assert_eq!(r.s.view().cs, 1, "R accepted the proposal");
        largest_body_step(
            &mut r,
            &mut i,
            &profile,
            RatchetState::Turn,
            "DATA",
            "R, Turn at c = 1",
        );
        assert_eq!(i.s.view().cs, 1, "I switched on R's frame under c + 1");
        largest_body_step(
            &mut i,
            &mut r,
            &profile,
            RatchetState::Wait,
            "DATA",
            "I, Wait at c = 1",
        );
    }
}

/// A body of `len` bytes is refused with `want`, with the store, RAM and
/// levels unchanged and no entropy drawn (R7-11 "refused by the sending
/// interface before any state changes"; 1.7 steps 1 and 2 before 3 and 4).
fn assert_body_refused(x: &mut Side, len: usize, want: CoreError, what: &str) {
    let body = vec![0x6c; len];
    let before = snap(x);
    let (mut counted, draws) = m4as::counted(0x0b0d);
    let mut audit = x.audit.clone();
    let got =
        x.s.send_message(&mut x.store, &body, 0, &mut audit, Some(&mut counted));
    match got {
        Err(e) if e == want => {}
        other => panic!("{what}: expected Err({want:?}), got {other:?}"),
    }
    assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
    assert_eq!(snap(x), before, "{what}: nothing changed");
    match send_mode(x, &body, Mode::NoRng) {
        Err(e) if e == want => {}
        other => panic!("{what} (no source): expected Err({want:?}), got {other:?}"),
    }
    assert_eq!(snap(x), before, "{what} (no source): nothing changed");
}

/// Unit `m4-long-body-refused-without-state-change` (plan 4.3; R7-11; plan
/// 1.7 send steps 1 to 4; D-16). A body one byte over the uniform limit is
/// `BodyTooLong` with nothing changed and nothing drawn in every state:
/// R in Wait; I in Turn with the hello due (the next valid send is still the
/// hello, RESYNC(1) then DATA); I in Turn with the cadence met (no proposal
/// is made: the next valid send is the proposal and draws); I in Proposing;
/// R in Turn at c = 1; I in Wait at c = 1; Wait at LIMIT and Proposing with
/// no entry left (the body check comes before the gate's M-10). A halted
/// session reports `Halted` first (1.7 step 1).
pub fn m4_long_body_refused_without_state_change() {
    let over = body_limit(&MESHTASTIC) + 1;
    let too_long = || CoreError::BodyTooLong;
    let (mut i, mut r) = pair();
    assert_body_refused(&mut r, over, too_long(), "R, Wait at c = 0");
    assert_body_refused(&mut i, over, too_long(), "I, Turn, the hello due");
    let sent = hello(&mut i);
    assert!(
        sent.frames.len() == 2 && resync_at("i2r", 1, &sent.frames[0]).is_some(),
        "the refused send did not consume the hello (rule (d)): {sent:?}"
    );
    pass(&sent.frames, &mut r, "the hello");
    for k in 1..m4as::cadence_frames() {
        let sent = deliver(&mut i, &mut r, &[0x31, k as u8], "I, Turn");
        assert_eq!(f0s::frame_type(message_of(&sent, "I, Turn")), code("DATA"));
    }
    assert_body_refused(&mut i, over, too_long(), "I, Turn with the cadence met");
    let (mut counted, draws) = m4as::counted(0x0c0e);
    let mut audit = i.audit.clone();
    let sent = must(
        i.s.send_message(&mut i.store, b"proposal", 0, &mut audit, Some(&mut counted)),
        "the next valid send",
    );
    assert_eq!(
        f0s::frame_type(message_of(&sent, "proposal")),
        code("DATA_RK"),
        "the refusal left the cadence met: the next valid send is the proposal"
    );
    assert!(draws.get() > 0, "control: the proposal draws x_(c+1)");
    pass(&sent.frames, &mut r, "the proposal");
    assert_body_refused(&mut i, over, too_long(), "I, Proposing");
    deliver(&mut i, &mut r, b"repeat", "I, Proposing");
    assert_body_refused(&mut r, over, too_long(), "R, Turn at c = 1");
    deliver(&mut r, &mut i, b"under c + 1", "R, Turn at c = 1");
    assert_eq!(i.s.view().ratchet, Some(RatchetState::Wait));
    assert_body_refused(&mut i, over, too_long(), "I, Wait at c = 1");

    let top = last_block();
    let a = uncapped_acked();
    let (_i, mut r) = pair();
    boot_sending_at(&mut r, top, a);
    assert!(r.s.view().limit);
    assert_body_refused(&mut r, over, too_long(), "Wait at LIMIT");
    let (mut i, _r) = pair();
    hello(&mut i);
    boot_sending_at(&mut i, top, a);
    must(send(&mut i, b"proposal at LIMIT"), "the proposal at LIMIT");
    must(i.reboot(), "a reboot in Proposing at LIMIT");
    assert!(i.s.view().limit, "no entry left");
    assert_body_refused(&mut i, over, too_long(), "Proposing, no entry left");

    let (_i, mut r) = pair();
    let (_, x) = m4as::keypair(0x51);
    let halting = data_rk_under(&m3s::msg_entry("i2r", 0, 0), x, 1, b"R-02");
    match recv(&mut r, &halting) {
        Err(CoreError::HaltedBy(_)) => {}
        other => panic!("the R-02 DATA_RK halts R: {other:?}"),
    }
    assert_body_refused(&mut r, over, CoreError::Halted, "halted");
}

/// Unit `m4-limit-ends-only-by-chain-replacement-read-from-view` (plan 4.3;
/// plan 1.5 item 5; R7-33; R7-37 as reviewed (`CapReleased` is the cap
/// only); lines 737, 740; D-15). R waits at (2^19 - 1, 0), not capped:
/// `view().limit` is true right after `load` (no RAM flag set at a
/// refusal), a send is `Err(Reject(M10))`; I's 32 DATA frames and its rule
/// (b) RESYNC do not replace R's sending chain: each receipt carries no
/// notice and leaves `limit` true; I's proposal accepted (Wait/RX_P) makes
/// `limit` false with no `CapReleased` and no notice, R is in Turn at
/// c = 1, and the held body is then sent and delivered under epoch 1.
pub fn m4_limit_ends_only_by_chain_replacement_read_from_view() {
    let (mut i, mut r) = pair();
    boot_sending_at(&mut r, last_block(), uncapped_acked());
    let v = r.s.view();
    assert!(
        v.limit && !v.capped,
        "Wait at (2^19 - 1, 0): limit true right after load, not capped: {v:?}"
    );
    let held = b"held while waiting for peer".to_vec();
    let before = snap(&r);
    match send(&mut r, &held) {
        Err(CoreError::Reject(FailureId::M10)) => {}
        other => panic!("Wait at LIMIT: expected Err(Reject(M10)), got {other:?}"),
    }
    assert_eq!(snap(&r), before, "the refusal changed nothing");
    let cadence = m4as::cadence_frames();
    for k in 0..cadence {
        let what = format!("I's DATA {k}");
        let sent = must(send(&mut i, &[0x44, k as u8]), &what);
        assert_eq!(f0s::frame_type(message_of(&sent, &what)), code("DATA"));
        for got in pass(&sent.frames, &mut r, &what) {
            assert!(
                got.notices.is_empty(),
                "{what}: a frame that does not replace the sending chain carries no notice: {got:?}"
            );
            let v = r.s.view();
            assert!(v.limit, "{what}: view().limit stays true");
            assert_eq!((v.ratchet, v.cs), (Some(RatchetState::Wait), 0));
        }
        if k == cadence / 2 {
            assert_refused_m10(&mut r, "between I's frames");
        }
    }
    let proposal = b"I proposes epoch 1".to_vec();
    let sent = must(send(&mut i, &proposal), "I's proposal");
    assert_eq!(
        f0s::frame_type(message_of(&sent, "I's proposal")),
        code("DATA_RK"),
        "cadence (a): the next message frame is the proposal"
    );
    let results = pass(&sent.frames, &mut r, "I's proposal");
    assert_eq!(delivered_by(&results), vec![proposal]);
    for got in &results {
        assert_eq!(
            count(got, Notice::CapReleased),
            0,
            "CapReleased is not widened to LIMIT (1.5 item 5)"
        );
        assert!(
            got.notices.is_empty(),
            "no notice marks LIMIT's end: {got:?}"
        );
    }
    let v = r.s.view();
    assert!(
        !v.limit && !v.capped,
        "the sending chain is replaced: both levels false: {v:?}"
    );
    assert_eq!((v.ratchet, v.cs), (Some(RatchetState::Turn), 1), "line 737");
    let sent = must(send(&mut r, &held), "the held body offered again");
    assert_eq!(
        f0s::frame_type(message_of(&sent, "the held body")),
        code("DATA")
    );
    let got = pass(&sent.frames, &mut i, "the held body");
    assert_eq!(delivered_by(&got), vec![held], "I delivers the held body");
    let v = i.s.view();
    assert_eq!(
        (v.ratchet, v.cs),
        (Some(RatchetState::Wait), 1),
        "I switched on R's frame under c + 1 (line 749)"
    );
}

/// Unit `m4-limit-level-allows-proposal-sends` (plan 4.3; plan 1.5 items 2
/// and 5; R7-33; R7-37 as reviewed; G2, G13; lines 603, 605, 727, 747,
/// 754). I is capped at the first entry of block 2^19 - 1 in Turn (A =
/// 2^19 - 1 - 240, loaded with `send_lease` = A + 240): `capped` true,
/// `limit` false (1.6.4), a body is `Err(Capped)` with nothing changed. R
/// (its receive chain edited to b = A, so the flagged RESYNC is inside its
/// window, line 604) replies under rule (f); I's receipt of the reply carries
/// `CapReleased` once and raises A to 2^19 - 1; both levels are false; the
/// held body is sent as the DATA_RK proposal at (2^19 - 1, 0) and R delivers
/// it; while entries remain `limit` stays false and each send repeats the
/// same X and absorb (R delivers each, the echo row); after the last entry
/// `limit` is true and the next send is `Err(Reject(M10))` with nothing
/// changed.
pub fn m4_limit_level_allows_proposal_sends() {
    let top = last_block();
    let acked = top - m3s::cap();
    let n = epb();
    let (mut i, mut r) = pair();
    hello(&mut i);
    r.edit_stored(|st| {
        st.hot.recv = m3s::recv_chain("i2r", acked);
        st.hot.recv_resync = Default::default();
        st.hot.skipped = Skipped::new();
    });
    must(r.reboot(), "R boots with b = A");
    let booted = boot_sending_at(&mut i, top, acked);
    let v = i.s.view();
    assert!(
        v.capped,
        "I capped at (2^19 - 1, 0) = (A + cap, 0) (G2): {v:?}"
    );
    assert!(
        !v.limit,
        "Turn at LIMIT with entries: limit false even while capped (1.6.4)"
    );
    let flagged: Vec<(Vec<u8>, ResyncFields)> = booted
        .frames
        .iter()
        .filter_map(|f| resync_at("i2r", top, f).map(|fields| (f.clone(), fields)))
        .collect();
    assert_eq!(
        flagged.len(),
        1,
        "load seals one flagged RESYNC at send_lease (rule (e), M3 ruling 6): {booted:?}"
    );
    assert!(flagged[0].1.capped, "G4: flagged");
    let held = b"held at the cap".to_vec();
    let before = snap(&i);
    match send(&mut i, &held) {
        Err(CoreError::Capped) => {}
        other => panic!("capped: expected Err(Capped), got {other:?}"),
    }
    assert_eq!(snap(&i), before, "M-10 \"None\": nothing changed");
    let reply = must(recv(&mut r, &flagged[0].0), "R opens the flagged RESYNC");
    assert!(!reply.frames.is_empty(), "rule (f): R replies: {reply:?}");
    let mut releases = 0;
    for frame in &reply.frames {
        let got = must(recv(&mut i, frame), "I opens R's reply");
        releases += count(&got, Notice::CapReleased);
    }
    assert_eq!(releases, 1, "the reply raising A carries CapReleased once");
    assert_eq!(
        i.stored().hot.send_resync.acked,
        top,
        "line 605: A raised to R's b = 2^19 - 1"
    );
    let v = i.s.view();
    assert!(!v.capped && !v.limit, "both levels false: {v:?}");
    let sent = must(send(&mut i, &held), "the held body offered again");
    let (ty, at, plain) = at_block("i2r", top, message_of(&sent, "proposal"), "proposal");
    assert_eq!(
        (ty, at),
        (FrameType::DataRk, 0),
        "the held body is sent as the DATA_RK proposal (R7-33)"
    );
    assert_eq!(
        &plain[rk_fixed()..],
        user_body(&held).as_slice(),
        "with the held body, a user message (R7-C8: 0x00 || body)"
    );
    let proposal = proposal_of(&plain);
    assert_eq!(i.s.view().ratchet, Some(RatchetState::Proposing));
    let got = pass(&sent.frames, &mut r, "R receives the proposal");
    assert_eq!(delivered_by(&got), vec![held.clone()]);
    for k in 1..n {
        let what = format!("Proposing at LIMIT, entry {k}");
        let v = i.s.view();
        assert!(!v.limit && !v.capped, "{what}: entries remain, limit false");
        let body = vec![0x70, k];
        let sent = must(send(&mut i, &body), &what);
        let (ty, at, plain) = at_block("i2r", top, message_of(&sent, &what), &what);
        assert_eq!((ty, at), (FrameType::DataRk, k), "{what}: the repeat");
        assert_eq!(
            proposal_of(&plain),
            proposal,
            "{what}: the same X and absorb (line 727)"
        );
        let got = pass(&sent.frames, &mut r, &what);
        assert_eq!(delivered_by(&got), vec![body], "{what}: R delivers");
    }
    assert!(
        i.s.view().limit,
        "the last entry of block 2^19 - 1 is used: limit true"
    );
    let before = snap(&i);
    match send(&mut i, &held) {
        Err(CoreError::Reject(FailureId::M10)) => {}
        other => panic!("no entry left: expected Err(Reject(M10)), got {other:?}"),
    }
    assert_eq!(snap(&i), before, "the refusal changed nothing");
}

/// Unit `m4-release-by-chain-replacement-is-reported` (plan 4.3; R7-37 as
/// reviewed, release R2; plan 1.5 item 2; G14; lines 737, 749, 750; W4 step
/// 4). (i) R capped in chain 0 (loaded with `send_lease` = A + 240, A = 0)
/// is the acceptor: I's 32 DATA frames and RESYNCs carry no `CapReleased`
/// and leave R capped; the receipt of I's DATA_RK under 0 (Wait/RX_P, which
/// replaces R's sending chain) carries `CapReleased` exactly once, delivers
/// the body, and `view().capped` is false; R then sends and I delivers.
/// (ii) I, in Proposing, capped in chain 0 after a reboot: the receipt of
/// R's DATA under 1 (Proposing/RX_D(c+1), which makes the proposed chain the
/// sending chain) carries `CapReleased` exactly once, `view().capped` is
/// false, I is in Wait at c = 1 and sends again. The capped sender's own
/// flagged RESYNCs are never forwarded, so A never rises (release R1 is not
/// what releases it).
pub fn m4_release_by_chain_replacement_is_reported() {
    let cadence = m4as::cadence_frames();

    // (i)
    let (mut i, mut r) = pair();
    boot_sending_at(&mut r, m3s::cap(), 0);
    assert!(r.s.view().capped, "(i): R capped (G2)");
    let before = snap(&r);
    match send(&mut r, b"held") {
        Err(CoreError::Capped) => {}
        other => panic!("(i): expected Err(Capped), got {other:?}"),
    }
    assert_eq!(snap(&r), before);
    for k in 0..cadence {
        let what = format!("(i): I's DATA {k}");
        let sent = must(send(&mut i, &[0x49, k as u8]), &what);
        for got in pass(&sent.frames, &mut r, &what) {
            assert_eq!(count(&got, Notice::CapReleased), 0, "{what}");
            assert!(r.s.view().capped, "{what}: R still capped");
        }
    }
    let body = b"I's proposal".to_vec();
    let sent = must(send(&mut i, &body), "(i): I's proposal");
    assert_eq!(f0s::frame_type(message_of(&sent, "(i)")), code("DATA_RK"));
    let results = pass(&sent.frames, &mut r, "(i): I's proposal");
    let (last, before) = results.split_last().unwrap();
    for got in before {
        assert_eq!(count(got, Notice::CapReleased), 0, "(i): a RESYNC first");
    }
    assert_eq!(
        count(last, Notice::CapReleased),
        1,
        "(i): the receipt that replaces the sending chain carries CapReleased once"
    );
    assert_eq!(f0s::delivered(last), Some(body), "(i): the body");
    let v = r.s.view();
    assert!(!v.capped, "(i): view().capped false after it");
    assert_eq!((v.ratchet, v.cs), (Some(RatchetState::Turn), 1));
    deliver(&mut r, &mut i, b"R released", "(i): R sends");

    // (ii)
    let (mut i, mut r) = pair();
    for k in 0..cadence {
        let sent = deliver(&mut i, &mut r, &[0x4a, k as u8], "(ii): I's DATA");
        assert_eq!(f0s::frame_type(message_of(&sent, "(ii)")), code("DATA"));
    }
    let sent = deliver(&mut i, &mut r, b"proposal", "(ii): I's proposal");
    assert_eq!(f0s::frame_type(message_of(&sent, "(ii)")), code("DATA_RK"));
    boot_sending_at(&mut i, m3s::cap(), 0);
    let v = i.s.view();
    assert!(v.capped, "(ii): I capped after the reboot: {v:?}");
    assert_eq!(v.ratchet, Some(RatchetState::Proposing));
    let before = snap(&i);
    match send(&mut i, b"held") {
        Err(CoreError::Capped) => {}
        other => panic!("(ii): expected Err(Capped), got {other:?}"),
    }
    assert_eq!(snap(&i), before);
    let body = b"R under epoch 1".to_vec();
    let sent = must(send(&mut r, &body), "(ii): R, Turn at c = 1");
    assert_eq!(f0s::frame_type(message_of(&sent, "(ii)")), code("DATA"));
    let results = pass(&sent.frames, &mut i, "(ii): R's frame under c + 1");
    let (last, before) = results.split_last().unwrap();
    for got in before {
        assert_eq!(count(got, Notice::CapReleased), 0);
    }
    assert_eq!(
        count(last, Notice::CapReleased),
        1,
        "(ii): the receipt that switches the sending chain carries CapReleased once"
    );
    assert_eq!(f0s::delivered(last), Some(body), "(ii): the body");
    let v = i.s.view();
    assert!(!v.capped, "(ii): view().capped false after it");
    assert_eq!((v.ratchet, v.cs), (Some(RatchetState::Wait), 1));
    deliver(&mut i, &mut r, b"I released", "(ii): I sends");
}

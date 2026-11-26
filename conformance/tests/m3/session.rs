//! M3 session-level units (plan 2026-11-21, 4.2 "Table" and "Session
//! behaviour"): two `Session`s from the legacy `establish` (epoch 0, no
//! ratchet), driven through the new API (`send_message`, `on_frame`, `poll`,
//! `load`). Frames the peer would send are sealed by the test under entries it
//! derives itself from §7.2 and line 595 (`support.rs`); released frames are
//! read back with the same entries. X, the sender under test, is R where I's
//! hello (rule (d)) would get in the way; Y is then I.
//!
//! Conventions (plan Section 2 Stage A, Section 4 conventions): a reject leaves
//! `encode_state()`, the stored records and the medium's mutation count
//! unchanged; a drop of a frame opened by a resync entry leaves exactly the
//! consumed state, the floor r raised to the entry's block (R7-08 (ii)); after
//! a failed commit records are compared only after a power cycle (B6).

use cairn_conformance::spec;
use cairn_core::codec::{decode_state, encode_state};
use cairn_core::resync::{
    chain_replaced, decide, fresh_block, gate, is_capped, message_sealed, on_message_frame,
    on_peer_ack, on_resync, on_resync_entry_dropped, sealed, DecisionPoint, MessageGate,
    RecvResync, Report, ResyncDecision, ResyncParams, ResyncReceipt, ResyncRule, SendResyncRam,
    SendView, WindowHit, WindowTags,
};
use cairn_core::session::SessionState;
use cairn_core::ReplyLimiter;
use cairn_core::{
    AuditEvent, CoreError, FailureId, FrameType, Notice, Released, ResyncFields, Session,
    ShowError, MESHTASTIC,
};
use cairn_primitives::SecretBytes;
use cairn_store::Store;

use crate::support::*;

type Recs = (Vec<u8>, Vec<u8>);

/// What "store unchanged" compares.
struct Snap {
    enc: Recs,
    rec: Recs,
    mutations: u64,
}

fn snap(x: &Side) -> Snap {
    Snap {
        enc: x.encoded(),
        rec: x.records(),
        mutations: x.mutations(),
    }
}

fn assert_unchanged(x: &Side, before: &Snap, what: &str) {
    assert_eq!(x.encoded(), before.enc, "{what}: encode_state() unchanged");
    assert_eq!(x.records(), before.rec, "{what}: stored records unchanged");
    assert_eq!(x.mutations(), before.mutations, "{what}: nothing written");
}

/// `Err(want)`, nothing released.
fn expect_err(result: Result<Released, CoreError>, want: CoreError, what: &str) {
    match result {
        Err(e) => assert_eq!(e, want, "{what}"),
        Ok(released) => panic!("{what}: expected Err({want:?}), released {released:?}"),
    }
}

/// The stored state before, edited, re-encoded: the expected "consumed" state.
fn consumed(before: &Recs, edit: impl FnOnce(&mut SessionState)) -> Recs {
    let mut state = must(decode_state(&before.0, &before.1), "decode_state");
    edit(&mut state);
    let (hot, cold) = must(encode_state(&state), "encode_state");
    (hot.to_vec(), cold.to_vec())
}

/// Records normalised through the codec (decode, encode).
fn normal(rec: &Recs) -> Recs {
    consumed(rec, |_| {})
}

/// Every RESYNC released, read with the test's entries of `dir`.
fn resyncs(dir: &'static str, released: &Released) -> Vec<(u32, ResyncFields, Vec<u8>)> {
    released
        .frames
        .iter()
        .filter_map(|frame| match seen(dir, frame) {
            Seen::Resync { j, f } => Some((j, f, frame.clone())),
            _ => None,
        })
        .collect()
}

/// Exactly one frame, a RESYNC.
fn only_resync(dir: &'static str, released: &Released, what: &str) -> (u32, ResyncFields, Vec<u8>) {
    assert_eq!(released.frames.len(), 1, "{what}: one frame: {released:?}");
    let (j, f) = as_resync(dir, &released.frames[0], what);
    (j, f, released.frames[0].clone())
}

/// Exactly one frame, a message frame at `(j, i)`.
fn only_message(dir: &'static str, released: &Released, j: u32, i: u8, what: &str) -> Vec<u8> {
    assert_eq!(released.frames.len(), 1, "{what}: one frame: {released:?}");
    let (ty, fj, fi) = as_message(dir, &released.frames[0], what);
    assert_eq!(ty, FrameType::Data, "{what}: DATA");
    assert_eq!((fj, fi), (j, i), "{what}: message entry");
    released.frames[0].clone()
}

fn delivered(released: &Released) -> Option<Vec<u8>> {
    released.deliver.as_ref().map(|b| b.as_bytes().to_vec())
}

fn trials(events: &[AuditEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, AuditEvent::AeadTrial))
        .count()
}

/// `frame` is M-03 at `y` with no AEAD trial and no state change.
fn assert_m03_no_trial(y: &mut Side, frame: &[u8], what: &str) {
    let before = snap(y);
    y.audit.take();
    expect_err(y.recv(frame), CoreError::Reject(FailureId::M03), what);
    assert_eq!(trials(&y.audit.take()), 0, "{what}: no AEAD trial");
    assert_unchanged(y, &before, what);
}

/// Power loss and boot of the store only (no `Session::load`).
fn power_cycle(x: &mut Side) {
    let store = std::mem::replace(&mut x.store, new_store(&mut rng(0xdead)));
    x.store = Store::boot(store.into_medium().reboot(), &mut x.rng)
        .unwrap()
        .0;
}

/// `Session::load` of session 0 on the current store.
fn load(x: &mut Side) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    let (s, released) =
        Session::load::<_, Seq>(&mut x.store, 0, MESHTASTIC, false, &mut audit, None)?;
    x.s = s;
    Ok(released)
}

/// The next `n` sends of `x` each release one message frame, `(j, from..)`.
fn fill(x: &mut Side, j: u32, from: u8, n: u32, what: &str) {
    for k in 0..n {
        let i = from + k as u8;
        let released = must(x.send(&[0x31, i]), what);
        only_message(
            x.dir(),
            &released,
            j,
            i,
            &format!("{what}: send ({j}, {i})"),
        );
    }
}

/// R boots at lease `cap()` with A = 0 and no F: capped at load, it seals its
/// capped announcement RESYNC(cap) there (G7 item 1). Returns its bytes.
fn capped_r(p: &mut Pair) -> Vec<u8> {
    let released = must(boot_at(&mut p.r, cap(), 0), "load of the capped R");
    let (j, f, bytes) = only_resync("r2i", &released, "capped R's load");
    assert_eq!(j, cap(), "the capped announcement is at A + 240 (I5)");
    assert!(f.capped, "flagged (G4)");
    bytes
}

fn epb() -> u32 {
    entries_per_block()
}

/// Line 54: "Skipped-key window | 64 stored keys per contact".
fn skipped_cap() -> usize {
    number_after("| Skipped-key window | ") as usize
}

/// Table unit `m3-s13-m-07` (§13 M-07, line 1032; line 605; R7-08 (i), (ii)).
/// A RESYNC opened by a resync entry whose plaintext names an epoch that is
/// not live, an epoch or block other than the opening entry's, or a block at
/// or beyond 2^19 is dropped with `Reject(M07)`, consumed (r rises to the
/// entry's block, so w rises past it) and changes nothing else; a second copy
/// then finds no tag.
pub fn m3_s13_m_07() {
    assert!(spec::failure_ids().iter().any(|id| id == "M-07"));
    let entry = 5u32;
    let base = fields(entry, 0, false);
    let cases = [
        ("epoch not live", ResyncFields { epoch: 3, ..base }),
        (
            "epoch other than the entry's chain",
            ResyncFields { epoch: 1, ..base },
        ),
        (
            "block other than the entry's",
            ResyncFields {
                block: entry + 1,
                ..base
            },
        ),
        (
            "block below the entry's",
            ResyncFields {
                block: entry - 1,
                ..base
            },
        ),
        (
            "block at 2^19",
            ResyncFields {
                block: max_block(),
                ..base
            },
        ),
    ];
    for (what, f) in cases {
        let mut p = pair();
        let before = snap(&p.i);
        let frame = resync_under("r2i", entry, f);
        expect_err(p.i.recv(&frame), CoreError::Reject(FailureId::M07), what);
        let want = consumed(&before.rec, |s| {
            s.hot.recv_resync = RecvResync {
                opened: entry,
                kept: 0,
            }
        });
        assert_eq!(p.i.encoded(), want, "{what}: consumed and nothing else");
        assert_eq!(p.i.records(), want, "{what}: committed");
        assert_m03_no_trial(&mut p.i, &frame, &format!("{what}: second copy"));
    }
}

/// Unit `m3-rule-a-boot` (line 602 rule (a); G8; R7-01 re-review). A session
/// reloaded with a sealed frame before the reboot and not capped releases from
/// `load` one RESYNC at block `send_lease`, before any other frame.
pub fn m3_rule_a_boot() {
    let mut p = pair();
    let first = must(p.r.send(b"a"), "R's first send");
    only_message("r2i", &first, 0, 0, "R's first frame (no hello for R)");
    let lease = p.r.stored().hot.send.send_lease();
    assert_eq!(
        lease, 1,
        "entering block 0 stored send_lease 1 (§7.3 step 2)"
    );
    let released = must(p.r.reboot(), "load");
    let (j, f, _) = only_resync("r2i", &released, "load");
    assert_eq!((j, f.block), (lease, lease), "at the leased block");
    assert!(!f.capped, "not capped");
    assert_eq!((f.epoch, f.ack_epoch, f.ack_block), (0, 0, 0), "report");
    let next = must(p.r.send(b"b"), "send after load");
    only_message("r2i", &next, lease, 0, "the message follows at (lease, 0)");
}

/// Unit `m3-rule-b-quiet-block` (line 602 rule (b); G1 "heard"; G6 item 1;
/// f06, f07; S1 finding: a block start is also the position after all 32
/// entries of a block are used). `send_message` at the start of block j >= 1
/// with no authenticated frame accepted since block j - 1 began releases
/// `[RESYNC(j), message at (j, 0)]`; sending alone never counts as heard; a
/// frame heard during block j - 1 suppresses it.
pub fn m3_rule_b_quiet_block() {
    let mut p = pair();
    fill(&mut p.r, 0, 0, epb(), "block 0 (rule (b) not at block 0)");
    for j in 1..=2u32 {
        let released = must(p.r.send(b"start"), "block start");
        assert_eq!(released.frames.len(), 2, "block {j}: RESYNC then message");
        let (rj, f) = as_resync("r2i", &released.frames[0], "first frame");
        assert_eq!((rj, f.block), (j, j), "RESYNC({j})");
        assert!(!f.capped);
        let (ty, mj, mi) = as_message("r2i", &released.frames[1], "second frame");
        assert_eq!((ty, mj, mi), (FrameType::Data, j, 0), "message at ({j}, 0)");
        if j == 2 {
            // Heard during block 2: one DATA frame of I (its hello's message).
            let hello = must(p.i.send(b"hi"), "I's hello");
            assert_eq!(hello.frames.len(), 2);
            let got = must(p.r.recv(&hello.frames[1]), "R accepts I's DATA (1, 0)");
            assert_eq!(delivered(&got).as_deref(), Some(&b"hi"[..]));
        }
        fill(&mut p.r, j, 1, epb() - 1, "rest of the block");
    }
    let released = must(p.r.send(b"three"), "start of block 3");
    only_message(
        "r2i",
        &released,
        3,
        0,
        "heard during block 2: no rule (b) RESYNC",
    );
}

/// Unit `m3-rule-c-report-stale` (line 602 rule (c); G10; R7-30). When b of
/// the acknowledged chain reaches L + 64, the receipt owes rule (c) and the
/// emission commit seals a RESYNC with `ack_block = b`; at L + 63 nothing.
pub fn m3_rule_c_report_stale() {
    let s = stale();
    let mut p = pair();
    // R's boot RESYNC at block 64 moves I's b to 64 = L (0) + 64.
    let boot = must(boot_at(&mut p.r, s, 0), "R's load at lease 64");
    let (_, _, frame) = only_resync("r2i", &boot, "R's boot RESYNC");
    let got = must(p.i.recv(&frame), "I accepts RESYNC(64)");
    assert_eq!(p.i.stored().hot.recv.current_block(), s, "b = 64");
    let (_, f, _) = only_resync("i2r", &got, "rule (c) by a RESYNC receipt");
    assert_eq!((f.ack_epoch, f.ack_block), (0, s), "ack_block = b");
    // By a message frame: b moves to 2s - 1 (L + 63: nothing), then 2s.
    let boot = must(boot_at(&mut p.r, 2 * s - 1, 0), "R's load at 127");
    let (_, _, frame) = only_resync("r2i", &boot, "R's boot RESYNC(127)");
    let got = must(p.i.recv(&frame), "I accepts RESYNC(127)");
    assert!(got.frames.is_empty(), "b = L + 63: no rule (c): {got:?}");
    for i in 0..epb() as u8 {
        let sent = must(p.r.send(&[i + 1]), "R fills block 127");
        let m = only_message("r2i", &sent, 2 * s - 1, i, "block 127");
        let got = must(p.i.recv(&m), "I accepts");
        assert!(got.frames.is_empty(), "b = L + 63: nothing owed");
    }
    let sent = must(p.r.send(b"x"), "R enters block 128");
    let m = sent.frames.last().unwrap().clone();
    assert_eq!(as_message("r2i", &m, "last frame").1, 2 * s);
    let got = must(p.i.recv(&m), "I accepts DATA (128, 0)");
    assert_eq!(delivered(&got).as_deref(), Some(&b"x"[..]));
    let (_, f, _) = only_resync("i2r", &got, "rule (c) by a message frame");
    assert_eq!(
        (f.ack_epoch, f.ack_block),
        (0, 2 * s),
        "ack_block = b = L + 64"
    );
}

/// Unit `m3-rule-d-hello` (line 602 rule (d); §6.4; G5 "At (0, 0): block 1").
/// I's first frame of a new session is RESYNC(1) followed by the message at
/// (1, 0); R's first frame is a message at (0, 0).
pub fn m3_rule_d_hello() {
    let mut p = pair();
    let hello = must(p.i.send(b"hello"), "I's first send");
    assert_eq!(hello.frames.len(), 2, "RESYNC then message");
    let (j, f) = as_resync("i2r", &hello.frames[0], "I's first frame");
    assert_eq!((j, f.block, f.epoch), (1, 1, 0), "RESYNC(1), never block 0");
    assert_eq!((f.ack_epoch, f.ack_block, f.capped), (0, 0, false));
    let (ty, mj, mi) = as_message("i2r", &hello.frames[1], "I's second frame");
    assert_eq!((ty, mj, mi), (FrameType::Data, 1, 0));
    let again = must(p.i.send(b"two"), "I's second send");
    only_message("i2r", &again, 1, 1, "the hello is sent once");
    let first = must(p.r.send(b"r"), "R's first send");
    only_message("r2i", &first, 0, 0, "R's first frame");
    // G1 ("rule (d) is due while the chain of epoch 0 on I has sealed
    // nothing") and §6.4 (the hello is sent at Done, before any user frame):
    // a fresh I's `poll` seals the hello alone, and I's first message then
    // follows at (1, 0) with no second RESYNC. A fresh R's `poll` seals
    // nothing (no hello, no rule (b) at block 0).
    let mut q = pair();
    let polled = must(q.i.poll(), "a fresh I's poll");
    let (j, f, _) = only_resync("i2r", &polled, "the hello by poll");
    assert_eq!((j, f.block, f.capped), (1, 1, false), "RESYNC(1)");
    // Stage C review fix 4: not capped and nothing owed, 100 polls after the
    // hello release nothing and write nothing.
    let quiet = snap(&q.i);
    for n in 0..100 {
        let r = must(q.i.poll(), &format!("poll {n} after the hello"));
        assert!(r.frames.is_empty(), "poll {n}: nothing owed: {r:?}");
    }
    assert_unchanged(&q.i, &quiet, "100 polls after the hello");
    let first = must(q.i.send(b"after the hello"), "I's first send");
    only_message("i2r", &first, 1, 0, "no second hello");
    let r_quiet = snap(&q.r);
    let r_poll = must(q.r.poll(), "a fresh R's poll");
    assert!(r_poll.frames.is_empty(), "R: nothing: {r_poll:?}");
    assert_unchanged(&q.r, &r_quiet, "a fresh R's poll");
}

/// Unit `m3-rule-e-capped` (line 602 rule (e), line 603; G7 item 1; G4; I5).
/// On becoming capped (filling block A + 239) without a capped announcement,
/// exactly one fresh flagged RESYNC is sealed, at block A + 240; further
/// `poll` calls return it byte-identical and commit nothing.
pub fn m3_rule_e_capped() {
    let c = cap();
    let mut p = pair();
    let boot = must(boot_at(&mut p.r, c - 1, 0), "R's load at lease 239");
    let (j, f, _) = only_resync("r2i", &boot, "boot RESYNC(239)");
    assert_eq!(j, c - 1);
    assert!(!f.capped, "239 < A + 240: unflagged");
    fill(&mut p.r, c - 1, 0, epb(), "block 239");
    let first = must(p.r.poll(), "poll once capped");
    let (j, f, bytes) = only_resync("r2i", &first, "rule (e)");
    assert_eq!(j, c, "at A + 240");
    assert!(f.capped, "flagged");
    let stored = p.r.stored().hot.send_resync;
    assert_eq!(stored.announced, c);
    assert_eq!(stored.last.map(|l| l.frame.to_vec()), Some(bytes.clone()));
    for n in 0..3 {
        let m = p.r.mutations();
        let again = must(p.r.poll(), "poll while capped");
        assert_eq!(
            again.frames,
            vec![bytes.clone()],
            "poll {n}: F byte-identical"
        );
        assert_eq!(p.r.mutations(), m, "poll {n}: commits nothing");
    }
    assert_eq!(
        p.r.stored().hot.send_resync.announced,
        c,
        "one rule (e) RESYNC"
    );
}

/// Unit `m3-rule-f-reply` (line 606; G9; R7-03). Each accepted flagged RESYNC
/// owes one reply; two accepted flagged frames give two replies; an unflagged
/// one gives none. The second flagged frame names block c + 2, not c + 1:
/// line 605 moves b only when j' > b + 1 ("otherwise change no position"),
/// so after RESYNC(c) a RESYNC(c + 1) leaves the report unchanged (rulings
/// Part 3: "a test must not assert b = 241 for both orders"; M3 erratum of
/// 2026-11-23).
pub fn m3_rule_f_reply() {
    let c = cap();
    let mut p = pair();
    let one = must(
        p.i.recv(&resync("r2i", fields(c, 0, true))),
        "flagged RESYNC(240)",
    );
    let (_, f1, _) = only_resync("i2r", &one, "reply to the first");
    assert_eq!((f1.ack_epoch, f1.ack_block, f1.capped), (0, c, false));
    let two = must(
        p.i.recv(&resync("r2i", fields(c + 2, 0, true))),
        "flagged RESYNC(242)",
    );
    let (_, f2, _) = only_resync("i2r", &two, "reply to the second");
    assert_eq!(
        (f2.ack_block, f2.capped),
        (c + 2, false),
        "fresh: the report changed"
    );
    let i_block = p.i.stored().hot.send_resync.announced;
    let three = must(
        p.i.recv(&resync("r2i", fields(c + 3, i_block, false))),
        "unflagged RESYNC(243)",
    );
    assert!(
        three.frames.is_empty(),
        "no reply to an unflagged RESYNC: {three:?}"
    );
}

/// Unit `m3-rule-g-peer-behind` (line 602 rule (g); G6 item 2; f08). An
/// accepted fresh RESYNC with `ack_epoch` = the sending epoch and j >= A + 2
/// makes the next block start seal a RESYNC, at most once per block.
pub fn m3_rule_g_peer_behind() {
    let mut p = pair();
    fill(&mut p.r, 0, 0, epb(), "block 0");
    for j in 1..=2u32 {
        let released = must(p.r.send(b"b"), "rule (b) start");
        assert_eq!(released.frames.len(), 2, "block {j}: rule (b)");
        if j == 1 {
            fill(&mut p.r, 1, 1, epb() - 1, "block 1");
        }
    }
    // R stands at (2, 1): j = 2 >= A (0) + 2. Two qualifying peer RESYNCs.
    for k in 1..=2u32 {
        let got = must(p.i_free_resync(k), "peer RESYNC");
        assert!(
            got.frames.is_empty(),
            "mid-block: nothing sealed now: {got:?}"
        );
    }
    fill(&mut p.r, 2, 1, epb() - 1, "rest of block 2");
    let released = must(p.r.send(b"three"), "start of block 3");
    assert_eq!(released.frames.len(), 2, "one RESYNC then the message");
    let (j, f) = as_resync("r2i", &released.frames[0], "rule (g) RESYNC");
    assert_eq!(j, 3, "at the next block start, costing no block");
    assert_eq!((f.ack_epoch, f.ack_block), (0, 2), "report");
    assert_eq!(as_message("r2i", &released.frames[1], "message").1, 3);
}

/// Peer RESYNCs crafted for R: i2r RESYNC(k) reporting `ack_block` 0, unflagged.
trait PeerResync {
    fn i_free_resync(&mut self, k: u32) -> Result<Released, CoreError>;
}

impl PeerResync for Pair {
    fn i_free_resync(&mut self, k: u32) -> Result<Released, CoreError> {
        self.r.recv(&resync("i2r", fields(k, 0, false)))
    }
}

/// R after its boot RESYNC(5): at (a, 0) with F current. Returns F's bytes.
fn r_at_announced(p: &mut Pair) -> Vec<u8> {
    let boot = must(boot_at(&mut p.r, 5, 0), "R's load at lease 5");
    let (j, _, bytes) = only_resync("r2i", &boot, "boot RESYNC(5)");
    assert_eq!(j, 5);
    bytes
}

/// Unit `m3-rule-g-at-announced-block-retransmits` (G6 item 2; R7-01). At
/// (a, 0) with F current, rule (g) retransmits F byte-identically and seals
/// nothing.
pub fn m3_rule_g_at_announced_block_retransmits() {
    let mut p = pair();
    let f = r_at_announced(&mut p);
    let before = p.r.stored();
    let got = must(p.i_free_resync(1), "peer RESYNC, j = 5 >= A + 2");
    assert_eq!(got.frames, vec![f], "F retransmitted byte-identically");
    let after = p.r.stored();
    assert_eq!(
        after.hot.send_resync, before.hot.send_resync,
        "nothing sealed"
    );
    assert_eq!(after.hot.send.send_lease(), before.hot.send.send_lease());
}

/// Unit `m3-rule-g-retransmits-once-per-peer-resync` (G6 item 2; R7-01
/// re-review). Three qualifying peer RESYNCs at (a, 0) give three
/// retransmissions of F.
pub fn m3_rule_g_retransmits_once_per_peer_resync() {
    let mut p = pair();
    let f = r_at_announced(&mut p);
    let before = p.r.stored().hot.send_resync;
    for k in 1..=3u32 {
        let got = must(p.i_free_resync(k), "peer RESYNC");
        assert_eq!(
            got.frames,
            vec![f.clone()],
            "peer RESYNC {k}: one retransmission"
        );
    }
    assert_eq!(p.r.stored().hot.send_resync, before, "nothing sealed");
}

/// Unit `m3-rule-g-acts-once-in-its-block` (line 602 rule (g), "at most once
/// per block"; G1 "the block for which rule (g) has already acted"; G5 last
/// item; decisions.md 2026-11-23, M3 Stage D item 2: the marker is set "when a
/// fresh RESYNC is sealed with rule (g) among its rules"). One peer frame
/// calls for (c), (f) and (g); the one RESYNC sealed for it, at block 3,
/// serves them all, so rule (g) has acted for block 3. Once a message is
/// sealed at (3, 0) (F is no longer current, so G6 item 2's retransmission at
/// (a, 0) does not apply), a second fresh RESYNC that satisfies rule (g) in
/// block 3 does not act again: the start of block 4 seals nothing. In block 4
/// rule (g) has not acted yet, so the next one acts at the start of block 5.
/// Stage E mutation P14 (finding M3R-2, 2026-11-24).
pub fn m3_rule_g_acts_once_in_its_block() {
    let c = cap();
    let mut p = pair();
    fill(&mut p.r, 0, 0, epb(), "block 0");
    for j in 1..=2u32 {
        let released = must(p.r.send(b"b"), "rule (b) start");
        assert_eq!(released.frames.len(), 2, "block {j}: rule (b)");
        if j == 1 {
            fill(&mut p.r, 1, 1, epb() - 1, "block 1");
        }
    }
    // R stands at (2, 1). A flagged RESYNC(240) reporting 0: rules (c)
    // (240 >= L + 64), (f) (flagged) and (g) (2 >= 0 + 2).
    let got = must(
        p.r.recv(&resync("i2r", fields(c, 0, true))),
        "flagged peer RESYNC, peer behind",
    );
    let (j, f, _) = only_resync("r2i", &got, "one RESYNC serves every rule (G5)");
    assert_eq!((j, f.ack_block), (3, c), "mid-block 2: block 3");
    fill(&mut p.r, 3, 0, 1, "entry (3, 0)");
    // Rule (g)'s condition holds again (3 >= 0 + 2), nothing else is owed
    // (unflagged; b = 242 is below L + 64 = 304).
    let got = must(
        p.r.recv(&resync("i2r", fields(c + 2, 0, false))),
        "second peer RESYNC in block 3, peer behind",
    );
    assert!(got.frames.is_empty(), "mid-block: {got:?}");
    fill(&mut p.r, 3, 1, epb() - 1, "rest of block 3");
    // That RESYNC was heard in block 3, so rule (b) is not owed either.
    let released = must(p.r.send(b"four"), "start of block 4");
    only_message(
        "r2i",
        &released,
        4,
        0,
        "rule (g) has already acted for block 3",
    );
    // Block 4: rule (g) has not acted for it.
    let got = must(
        p.r.recv(&resync("i2r", fields(c + 4, 0, false))),
        "peer RESYNC in block 4, peer behind",
    );
    assert!(got.frames.is_empty(), "mid-block: {got:?}");
    fill(&mut p.r, 4, 1, epb() - 1, "rest of block 4");
    let released = must(p.r.send(b"five"), "start of block 5");
    assert_eq!(released.frames.len(), 2, "rule (g), then the message");
    let (j, f) = as_resync("r2i", &released.frames[0], "rule (g) RESYNC");
    assert_eq!((j, f.ack_block), (5, c + 4), "at the next block start");
}

/// Unit `m3-kept-entry-reopens-and-changes-nothing` (line 605; §7.4 step 7
/// exception; G13 last sentence). A retransmission of the kept RESYNC opens,
/// writes nothing to the medium, and owes only a rule (f) reply (here F, G9).
pub fn m3_kept_entry_reopens_and_changes_nothing() {
    let c = cap();
    let mut p = pair();
    let kept = resync("r2i", fields(c, 0, true));
    let first = must(p.i.recv(&kept), "fresh acceptance");
    let (_, _, reply) = only_resync("i2r", &first, "reply");
    assert_eq!(p.i.stored().hot.recv_resync.kept, c, "k = 240");
    let before = snap(&p.i);
    let again = must(p.i.recv(&kept), "reopen of the kept entry");
    assert_unchanged(&p.i, &before, "reopened kept RESYNC");
    assert!(again.deliver.is_none());
    assert_eq!(
        again.frames,
        vec![reply],
        "only the rule (f) reply, F byte-identical"
    );
}

/// Unit `m3-on-receipt-jump-and-skipped` (line 605; §7.5 skipped keys, line
/// 54 cap; f15). A RESYNC at j' > b + 1 sets b = j', the unused entries of the
/// old b and b + 1 become skipped keys (cap respected), and a late frame under
/// one of them opens.
pub fn m3_on_receipt_jump_and_skipped() {
    // The machine (plan 1.6.1): a fresh RESYNC(10) at b = 0 is accepted with a
    // jump to 10, and r and k move to 10 (G12).
    let none = RecvResync { opened: 0, kept: 0 };
    assert_eq!(
        on_resync(
            &p(),
            &none,
            0,
            0,
            WindowHit::Fresh(10),
            &fields(10, 0, false)
        ),
        Ok((
            RecvResync {
                opened: 10,
                kept: 10
            },
            ResyncReceipt::Accepted { jump_to: Some(10) }
        )),
        "on_resync: RESYNC(10) at b = 0 jumps"
    );
    let mut p = pair();
    let got = must(p.i.recv(&resync("r2i", fields(10, 0, false))), "RESYNC(10)");
    assert!(got.frames.is_empty());
    let st = p.i.stored();
    assert_eq!(st.hot.recv.current_block(), 10, "b = 10");
    assert_eq!(
        st.hot.skipped.len(),
        2 * epb() as usize,
        "blocks 0 and 1 skipped"
    );
    assert!(st.hot.skipped.len() <= skipped_cap());
    for (j, i) in [(0u32, 5u8), (1, 7), (10, 0)] {
        let got = must(p.i.recv(&data("r2i", j, i, b"late")), "late frame");
        assert_eq!(
            delivered(&got).as_deref(),
            Some(&b"late"[..]),
            "({j}, {i}) opens"
        );
    }
    // A second jump: 62 + 63 unused entries, the cap keeps the newest 64.
    must(p.i.recv(&resync("r2i", fields(20, 0, false))), "RESYNC(20)");
    assert_eq!(
        p.i.stored().hot.skipped.len(),
        skipped_cap(),
        "cap respected"
    );
    for (j, i) in [(11u32, 3u8), (10, 1)] {
        let got = must(p.i.recv(&data("r2i", j, i, b"kept")), "newer skipped key");
        assert_eq!(
            delivered(&got).as_deref(),
            Some(&b"kept"[..]),
            "({j}, {i}) opens"
        );
    }
    for (j, i) in [(0u32, 6u8), (1, 8)] {
        assert_m03_no_trial(&mut p.i, &data("r2i", j, i, b"old"), "evicted oldest-first");
    }
}

/// Unit `m3-older-resync-finds-no-tag` (line 605 "Any older RESYNC finds no
/// tag"; G12). After RESYNC(j) is accepted, a RESYNC at any block <= j other
/// than k is M-03 with no AEAD trial.
pub fn m3_older_resync_finds_no_tag() {
    // The machine: after RESYNC(10) is accepted (b = r = k = 10) the window
    // holds no tag of a block <= 10 except the kept block 10 (G12).
    let after = RecvResync {
        opened: 10,
        kept: 10,
    };
    let w = must(
        WindowTags::build(&p(), &SecretBytes::new(rsk("r2i")), 10, &after),
        "WindowTags::build",
    );
    for j in 1..=10u32 {
        let hits: Vec<WindowHit> = w.lookup(resync_tag("r2i", j)).collect();
        let want = if j == 10 {
            vec![WindowHit::Kept(10)]
        } else {
            vec![]
        };
        assert_eq!(hits, want, "window after RESYNC(10): block {j}");
    }
    let mut p = pair();
    must(p.i.recv(&resync("r2i", fields(10, 0, false))), "RESYNC(10)");
    for j in 1..10u32 {
        assert_m03_no_trial(
            &mut p.i,
            &resync("r2i", fields(j, 0, false)),
            "older RESYNC",
        );
    }
    let before = snap(&p.i);
    must(p.i.recv(&resync("r2i", fields(10, 0, false))), "k reopens");
    assert_unchanged(&p.i, &before, "the kept block reopens");
}

/// Unit `m3-reply-fresh-or-retransmit` (G9; R7-03; f11: `[1, 2, 2, ...]`).
/// Replies to flagged RESYNCs after one user frame are one fresh RESYNC then
/// retransmissions of it, never of the earlier F.
pub fn m3_reply_fresh_or_retransmit() {
    let c = cap();
    let times = limiter_times_s();
    let mut p = pair();
    let kept = resync("r2i", fields(c, 0, true));
    let first = must(p.i.recv_at(&kept, 0), "fresh flagged RESYNC");
    let (j1, _, f1) = only_resync("i2r", &first, "first reply");
    assert_eq!(j1, 1);
    let sent = must(p.i.send(b"user"), "one user frame");
    only_message("i2r", &sent, 1, 0, "the user frame");
    let mut blocks = vec![j1];
    let mut later = Vec::new();
    for t in &times[..3] {
        let got = must(
            p.i.recv_at(&kept, t * 1000),
            "reopened kept, at a grant time",
        );
        let (j, f, bytes) = only_resync("i2r", &got, "reply");
        assert_eq!(f.ack_block, c);
        assert_ne!(bytes, f1, "never the earlier F");
        blocks.push(j);
        later.push(bytes);
    }
    assert_eq!(
        blocks,
        vec![1, 2, 2, 2],
        "fresh after the user frame, then F"
    );
    assert!(
        later.iter().all(|b| *b == later[0]),
        "retransmissions are byte-identical"
    );
}

/// Unit `m3-reply-after-message-frame-is-fresh` (G9; R7-03; W5 second case).
/// First reply lost, the replier sends a user frame, the next reply is fresh
/// and its delivery releases the capped peer. Adjusted 2026-11-26 for ruling
/// R7-C7 (owner's grant of 2026-11-22): the first reply is lost and never
/// delivered; the line that asserted it finds no tag after DATA (1, 0) is
/// removed, because under R7-C7 a reply overtaken by a message of its own
/// block is accepted (`c7-capped-sender-recovers-under-swap`).
pub fn m3_reply_after_message_frame_is_fresh() {
    let c = cap();
    let mut p = pair();
    let f_x = capped_r(&mut p);
    let lost = must(p.i.recv(&f_x), "Y opens F_X");
    let (_, _, lost) = only_resync("i2r", &lost, "first reply (lost)");
    let sent = must(p.i.send(b"user"), "Y's user frame");
    let data_frame = only_message("i2r", &sent, 1, 0, "Y's user frame");
    let got = must(p.r.recv(&data_frame), "X accepts Y's DATA (1, 0)");
    assert_eq!(delivered(&got).as_deref(), Some(&b"user"[..]));
    assert!(p.r.s.view().capped, "a message frame does not release X");
    let _ = lost;
    let again = must(p.r.poll(), "X retransmits");
    assert_eq!(again.frames, vec![f_x.clone()]);
    let reply = must(p.i.recv(&f_x), "Y reopens the kept entry");
    let (j, f, reply) = only_resync("i2r", &reply, "second reply");
    assert_eq!(j, 2, "fresh, at the next block (G9: F not current)");
    assert_eq!(f.ack_block, c);
    let released = must(p.r.recv(&reply), "X accepts the fresh reply");
    assert!(!p.r.s.view().capped, "X released");
    assert_eq!(
        released
            .notices
            .iter()
            .filter(|n| **n == Notice::CapReleased)
            .count(),
        1,
        "CapReleased once"
    );
}

/// Unit `m3-reply-fresh-when-flag-state-changed` (G9 "F.flags equals the
/// party's present state"; G7 item 2; R7-03). The reply is never an F whose
/// flag differs from the replier's present state.
pub fn m3_reply_fresh_when_flag_state_changed() {
    let c = cap();
    // (1) F sealed while not capped (RESYNC(239)), the replier now capped.
    let mut p = pair();
    let boot = must(boot_at(&mut p.r, c - 1, 0), "R's load at 239");
    let (_, _, f239) = only_resync("r2i", &boot, "unflagged F");
    fill(&mut p.r, c - 1, 0, epb(), "block 239");
    let got = must(
        p.r.recv(&resync("i2r", fields(5, 0, true))),
        "flagged peer RESYNC",
    );
    // The peer's frame also meets rule (g) (ack_block 0), which a capped
    // sender meets by retransmitting F (G7 item 3); so every frame released is
    // checked, not their number.
    let all = resyncs("r2i", &got);
    assert_eq!(all.len(), got.frames.len(), "only RESYNCs: {got:?}");
    assert!(
        all.iter().all(|(_, f, b)| f.capped && *b != f239),
        "flag = present state (capped), never the unflagged F"
    );
    let fresh: Vec<_> = all.iter().filter(|(j, _, _)| *j == c).collect();
    assert!(!fresh.is_empty(), "a fresh RESYNC(240) (G7 item 1)");
    assert!(
        fresh
            .iter()
            .all(|(_, f, b)| f.ack_block == 5 && *b == fresh[0].2),
        "one RESYNC(240), reporting b = 5"
    );
    let bytes = fresh[0].2.clone();
    let got = must(p.r.recv(&resync("i2r", fields(6, 0, true))), "no news");
    assert!(!got.frames.is_empty(), "the rule (f) reply");
    assert!(
        got.frames.iter().all(|b| *b == bytes),
        "G7 item 2 forbids a fresh one: F, whose flag matches"
    );
    // (2) F flagged, the replier released by the same frame: fresh, unflagged.
    let mut p = pair();
    let f_x = capped_r(&mut p);
    let got = must(
        p.r.recv(&resync("i2r", fields(1, c, true))),
        "flagged, A -> 240",
    );
    assert!(!p.r.s.view().capped, "released");
    let (j, f, bytes) = only_resync("r2i", &got, "reply after release");
    assert_ne!(bytes, f_x, "not the flagged F");
    assert!(!f.capped, "flag = present state (not capped)");
    assert_eq!((j, f.ack_block), (c + 1, 0), "fresh at a + 1, same report");
}

/// Unit `m3-resync-seal-commits-lease-announced-and-frame` (G3; R7-01; c1,
/// f19). The commit that seals RESYNC(j) stores `send_lease = j + 1`, a = j,
/// F = the released bytes, m = 0 (m = 1 when the same commit also seals the
/// message), read back by decoding the stored hot record.
pub fn m3_resync_seal_commits_lease_announced_and_frame() {
    fn check(x: &Side, j: u32, f: &ResyncFields, bytes: &[u8], m: bool, what: &str) {
        let st = x.stored();
        assert_eq!(
            st.hot.send.send_lease(),
            j + 1,
            "{what}: send_lease = j + 1"
        );
        let r = &st.hot.send_resync;
        assert_eq!(r.announced, j, "{what}: a = j");
        let last = r.last.unwrap_or_else(|| panic!("{what}: F stored"));
        assert_eq!(&last.frame[..], bytes, "{what}: F = the released bytes");
        assert_eq!(
            (last.ack_epoch, last.ack_block, last.capped),
            (f.ack_epoch, f.ack_block, f.capped),
            "{what}: F's report and flag"
        );
        assert_eq!(r.sealed_since, m, "{what}: m");
    }
    let mut p = pair();
    // Boot RESYNC alone (load).
    let boot = must(boot_at(&mut p.r, 7, 0), "R's load at 7");
    let (j, f, bytes) = only_resync("r2i", &boot, "boot RESYNC");
    check(&p.r, j, &f, &bytes, false, "boot RESYNC");
    // Reply alone (emission commit).
    let got = must(p.i.recv(&resync("r2i", fields(cap(), 0, true))), "flagged");
    let (j, f, bytes) = only_resync("i2r", &got, "reply");
    check(&p.i, j, &f, &bytes, false, "reply");
    // A RESYNC with a message in one commit (rule (b) at R's block 8).
    fill(&mut p.r, 7, 0, epb(), "block 7");
    let sent = must(p.r.send(b"m"), "block 8");
    let (j, f) = as_resync("r2i", &sent.frames[0], "rule (b) RESYNC");
    check(&p.r, j, &f, &sent.frames[0], true, "RESYNC with a message");
}

/// Unit `m3-identical-retransmission-is-same-bytes` (line 600 last sentence;
/// G7 item 3; G6 item 2). Every retransmission equals F as stored, byte for
/// byte.
pub fn m3_identical_retransmission_is_same_bytes() {
    let mut p = pair();
    capped_r(&mut p);
    let stored = p.r.stored().hot.send_resync.last.expect("F").frame.to_vec();
    for n in 0..5 {
        let got = must(p.r.poll(), "capped poll");
        assert_eq!(got.frames, vec![stored.clone()], "poll {n}: F as stored");
    }
    let mut p = pair();
    r_at_announced(&mut p);
    let stored = p.r.stored().hot.send_resync.last.expect("F").frame.to_vec();
    let got = must(p.i_free_resync(1), "rule (g) at (a, 0)");
    assert_eq!(
        got.frames,
        vec![stored],
        "rule (g) retransmission: F as stored"
    );
}

/// Unit `m3-dropped-resync-consumes-its-entry` (R7-08 (ii); §13 M-05, M-06,
/// M-07; f14). An M-05, M-06 or M-07 frame under a resync entry raises w past
/// it; a second copy is M-03 with no AEAD trial.
pub fn m3_dropped_resync_consumes_its_entry() {
    let j = 7u32;
    let entry = resync_entry_bytes("r2i", j);
    let resync_code = type_code("RESYNC");
    let cases = [
        (
            "M-05: DATA under a resync entry",
            raw_frame(&entry, type_code("DATA"), b"body"),
            FailureId::M05,
        ),
        (
            "M-06: flags 0x02",
            raw_frame(
                &entry,
                resync_code,
                &resync_plaintext(fields(j, 0, false), 2),
            ),
            FailureId::M06,
        ),
        (
            "M-07: epoch not live",
            resync_under(
                "r2i",
                j,
                ResyncFields {
                    epoch: 9,
                    ..fields(j, 0, false)
                },
            ),
            FailureId::M07,
        ),
    ];
    for (what, frame, id) in cases {
        let mut p = pair();
        let before = snap(&p.i);
        expect_err(p.i.recv(&frame), CoreError::Reject(id), what);
        let want = consumed(&before.rec, |s| {
            s.hot.recv_resync = RecvResync { opened: j, kept: 0 }
        });
        assert_eq!(p.i.records(), want, "{what}: r = 7 committed, nothing else");
        assert_eq!(p.i.encoded(), want, "{what}: RAM equals store");
        assert_m03_no_trial(&mut p.i, &frame, &format!("{what}: second copy"));
    }
}

/// Runs `act` with a power loss at each of its mutations and checks B6.
/// `setup` builds the same position each time; `act` returns the call's result.
fn every_mutation(
    what: &str,
    setup: &dyn Fn() -> Pair,
    side: fn(&mut Pair) -> &mut Side,
    act: &dyn Fn(&mut Pair) -> Result<Released, CoreError>,
    has_session: bool,
) {
    let mut reference = setup();
    let before = normal(&side(&mut reference).records());
    let m0 = side(&mut reference).mutations();
    must(act(&mut reference), "reference run");
    let count = side(&mut reference).mutations() - m0;
    let after = normal(&side(&mut reference).records());
    assert!(count > 0, "{what}: the seal commits");
    let mut middle: Option<Recs> = None;
    let mut runs = Vec::new();
    for k in 0..count {
        let mut p = setup();
        let x = side(&mut p);
        let enc_before = has_session.then(|| x.encoded());
        let at = x.mutations() + k;
        x.store.medium_mut().fail_at(at, false);
        let result = act(&mut p);
        let x = side(&mut p);
        let ok = match result {
            Err(_) => {
                if let Some(enc) = &enc_before {
                    assert_eq!(&x.encoded(), enc, "{what} k={k}: encode_state unchanged");
                }
                false
            }
            Ok(released) => {
                assert!(
                    released.frames.is_empty(),
                    "{what} k={k}: no frame released"
                );
                assert!(
                    released
                        .notices
                        .contains(&Notice::ShowError(ShowError::CommitFailed)),
                    "{what} k={k}: Ok only for a failed emission commit (B1)"
                );
                middle.get_or_insert_with(|| normal(&x.encoded()));
                true
            }
        };
        power_cycle(x);
        runs.push((k, ok, normal(&x.records())));
    }
    for (k, ok, rec) in runs {
        let allowed: Vec<&Recs> = match (&middle, ok) {
            (Some(m), true) => vec![m, &after],
            (Some(m), false) => vec![&before, m],
            (None, _) => vec![&before, &after],
        };
        assert!(
            allowed.contains(&&rec),
            "{what} k={k}: after the reboot the store holds one of the two states (B6)"
        );
    }
}

/// Unit `m3-resync-released-only-after-commit` (§7.3 step 4; G3; plan 1.5;
/// B6; c2). With `fail_at` on each mutation of a RESYNC seal (boot, rule (b)
/// with a message, emission commit of a reply, and the `poll` paths: rule (e),
/// the hello, the deferred boot RESYNC after a release), no frame is released,
/// `encode_state()` is unchanged by the call, and after a reboot the loaded
/// state is one of the two states of B6.
pub fn m3_resync_released_only_after_commit() {
    let boot_setup = || {
        let mut p = pair();
        must(p.r.send(b"a"), "R's first send");
        power_cycle(&mut p.r);
        p
    };
    every_mutation(
        "boot RESYNC",
        &boot_setup,
        |p| &mut p.r,
        &|p| load(&mut p.r),
        false,
    );
    let rule_b_setup = || {
        let mut p = pair();
        fill(&mut p.r, 0, 0, epb(), "block 0");
        p
    };
    every_mutation(
        "rule (b) with a message",
        &rule_b_setup,
        |p| &mut p.r,
        &|p| p.r.send(b"x"),
        true,
    );
    every_mutation(
        "reply",
        &pair,
        |p| &mut p.i,
        &|p| p.i.recv(&resync("r2i", fields(cap(), 0, true))),
        true,
    );
    // The `poll` paths (Stage C review fix 3).
    every_mutation(
        "rule (e) at poll",
        &|| crate::cap::filled_r(0),
        |p| &mut p.r,
        &|p| p.r.poll(),
        true,
    );
    every_mutation(
        "the hello at poll",
        &pair,
        |p| &mut p.i,
        &|p| p.i.poll(),
        true,
    );
    // The deferred boot RESYNC (G8): X = R capped with a capped announcement,
    // rebooted (the boot RESYNC stays due); Y opens F and replies; X opens the
    // reply and is released. The boot RESYNC at `send_lease` is sealed by that
    // call or by the next `poll`; each is run with `fail_at` on every mutation.
    let deferred = || {
        let (mut p, _) = crate::cap::capped_r(0);
        must(p.r.reboot(), "X reboots while capped");
        assert!(p.r.s.view().capped, "capped after the reboot");
        p
    };
    let release = |p: &mut Pair| {
        let f = crate::cap::stored_f(&p.r).expect("X's F");
        let reply = must(p.i.recv(&f), "Y opens F");
        let reply = reply.frames.first().cloned().expect("Y's rule (f) reply");
        p.r.recv(&reply)
    };
    let lease = deferred().r.stored().hot.send.send_lease();
    let mut probe = deferred();
    let at_release = must(release(&mut probe), "X opens Y's reply");
    let sealed_at_release = crate::cap::resyncs("r2i", &at_release)
        .iter()
        .any(|(j, _, _)| *j == lease);
    every_mutation(
        "the release that ends the capped period",
        &deferred,
        |p| &mut p.r,
        &release,
        true,
    );
    if !sealed_at_release {
        let released = || {
            let mut p = deferred();
            must(release(&mut p), "X opens Y's reply");
            p
        };
        every_mutation(
            "the deferred boot RESYNC at poll",
            &released,
            |p| &mut p.r,
            &|p| p.r.poll(),
            true,
        );
        let mut p = released();
        let polled = must(p.r.poll(), "the deferred boot RESYNC");
        assert!(
            crate::cap::resyncs("r2i", &polled)
                .iter()
                .any(|(j, _, _)| *j == lease),
            "G8: the boot RESYNC at send_lease = {lease} is sealed by the poll after the release: {polled:?}"
        );
    }
}

/// Unit `m3-failed-legacy-capped-resync-is-never-retransmitted` (§7.3 step 4
/// "Only after the commit succeeds, hand the frame to the carrier"; G3 "in
/// one commit and before the frame is handed to the carrier"; plan 1.9, Q-17:
/// `take_resync` commits before it returns; decisions.md 2026-11-23, M3 Stage D
/// item 6: a failed commit of it "puts the state back"). The capped path of
/// `f0-failed-resync-commit-is-never-retransmitted`, which F0 could not reach.
/// R is capped with no capped announcement, so `take_resync` seals RESYNC(cap)
/// (rule (e)). If that commit fails at any mutation, refused or torn, the call
/// returns an error, RAM is as before, and no later call hands the frame out
/// as F (G7 item 3): the store may not hold it, and the next boot would seal
/// another RESYNC under the same entry (R5). Stage E mutation X20 (finding
/// M3R-5, 2026-11-24).
pub fn m3_failed_legacy_capped_resync_is_never_retransmitted() {
    let take = |x: &mut Side| {
        let mut audit = x.audit.clone();
        x.s.take_resync::<_, Seq>(&mut x.store, &mut audit)
    };
    let count = {
        let mut p = crate::cap::filled_r(0);
        let m0 = p.r.mutations();
        let frame = must(take(&mut p.r), "reference").expect("rule (e)");
        let (j, f) = as_resync("r2i", &frame, "reference");
        assert_eq!((j, f.capped), (cap(), true), "the capped announcement");
        p.r.mutations() - m0
    };
    assert!(count > 0, "the seal commits");
    for k in 0..count {
        for torn in [false, true] {
            let what = format!("mutation {k}, torn {torn}");
            let mut p = crate::cap::filled_r(0);
            let before = p.r.encoded();
            let at = p.r.mutations() + k;
            p.r.store.medium_mut().fail_at(at, torn);
            let result = take(&mut p.r);
            assert!(result.is_err(), "{what}: {result:?} from a failed commit");
            assert_eq!(p.r.encoded(), before, "{what}: RAM as before the call");
            for attempt in 0..3 {
                let again = take(&mut p.r);
                assert!(
                    !matches!(again, Ok(Some(_))),
                    "{what}: take_resync {attempt} handed out an uncommitted frame"
                );
                if let Ok(polled) = p.r.poll() {
                    assert!(polled.frames.is_empty(), "{what}: poll {attempt}");
                }
            }
        }
    }
}

/// Unit `m3-failed-emission-commit-still-delivers-body` (plan 1.5 B1; R7-23
/// (b); Q-16; N10). A DATA frame whose receipt leaves a rule (c) RESYNC owed,
/// with `fail_at` on each mutation of the emission commit: `Ok` with the body
/// and `ShowError(CommitFailed)` and no frame; the store is stopped; after a
/// reboot the body has been delivered once in total, the rule (c) RESYNC is
/// owed again from stored state, and no entry was sealed twice.
pub fn m3_failed_emission_commit_still_delivers_body() {
    let s = stale();
    let setup = || {
        let mut p = pair();
        recv_at(&mut p.i, s - 1)
            .map(drop)
            .unwrap_or_else(|e| panic!("I at 63: {e:?}"));
        must(boot_at(&mut p.r, s, 0), "R at 64");
        let sent = must(p.r.send(b"body"), "R's DATA (64, 0)");
        let frame = only_message("r2i", &sent, s, 0, "R's DATA");
        (p, frame)
    };
    let (mut reference, frame) = setup();
    let m0 = reference.i.mutations();
    let got = must(reference.i.recv(&frame), "reference receipt");
    let (_, f, _) = only_resync("i2r", &got, "rule (c)");
    assert_eq!(f.ack_block, s);
    let count = reference.i.mutations() - m0;
    let mut emission_failures = 0;
    for k in 0..count {
        let (mut p, frame) = setup();
        let at = p.i.mutations() + k;
        p.i.store.medium_mut().fail_at(at, false);
        let Ok(released) = p.i.recv(&frame) else {
            continue; // the receipt commit failed: not this unit's subject
        };
        emission_failures += 1;
        assert_eq!(
            delivered(&released).as_deref(),
            Some(&b"body"[..]),
            "k={k}: body"
        );
        assert!(released.frames.is_empty(), "k={k}: no frame");
        assert!(
            released
                .notices
                .contains(&Notice::ShowError(ShowError::CommitFailed)),
            "k={k}: ShowError(CommitFailed)"
        );
        assert!(
            p.i.store.poisoned().is_some(),
            "k={k}: the store is stopped"
        );
        let loaded = must(p.i.reboot(), "load after the reboot");
        let mut owed = resyncs("i2r", &loaded);
        if owed.is_empty() {
            owed = resyncs("i2r", &must(p.i.poll(), "first poll"));
        }
        assert_eq!(
            owed.len(),
            1,
            "k={k}: rule (c) owed again from stored state"
        );
        let (j, f, _) = &owed[0];
        assert_eq!(f.ack_block, s, "k={k}: ack_block = b");
        assert!(*j >= 1, "k={k}: never block 0");
        assert_eq!(
            p.i.stored().hot.send.send_lease(),
            j + 1,
            "k={k}: lease past it"
        );
        assert_m03_no_trial(&mut p.i, &frame, &format!("k={k}: body delivered once"));
    }
    assert!(
        emission_failures > 0,
        "some mutation belongs to the emission commit"
    );
}

fn resync_seals(events: &[AuditEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, AuditEvent::Sealed { resync: true, .. }))
        .count()
}

fn resync_opens(events: &[AuditEvent], kept: bool) -> usize {
    events
        .iter()
        .filter(|e| {
            matches!(e, AuditEvent::Opened { resync: true, reopen_of_kept, .. } if *reopen_of_kept == kept)
        })
        .count()
}

/// Unit `m3-resync-seal-and-open-audited` (plan 1.5 N6; M3-F20). Every RESYNC
/// sealed or opened emits its `Sealed` or `Opened` event with `resync: true`
/// after its commit (none for a failed commit); a reopened kept entry's
/// `Opened` has `reopen_of_kept` set and no commit.
pub fn m3_resync_seal_and_open_audited() {
    let flagged = resync("r2i", fields(cap(), 0, true));
    let mut p = pair();
    p.i.audit.take();
    must(p.i.recv(&flagged), "fresh flagged RESYNC");
    let events = p.i.audit.take();
    assert_eq!(resync_opens(&events, false), 1, "Opened, resync, not kept");
    assert_eq!(resync_seals(&events), 1, "Sealed, resync: the reply");
    let m = p.i.mutations();
    must(p.i.recv(&flagged), "reopened kept");
    let events = p.i.audit.take();
    assert_eq!(resync_opens(&events, true), 1, "Opened with reopen_of_kept");
    assert_eq!(resync_seals(&events), 0, "the reply is F: nothing sealed");
    assert_eq!(p.i.mutations(), m, "no commit");
    // The boot RESYNC at load.
    must(p.r.send(b"a"), "R's first send");
    p.r.audit.take();
    must(p.r.reboot(), "load");
    assert_eq!(
        resync_seals(&p.r.audit.take()),
        1,
        "boot RESYNC sealed and audited"
    );
    // A failed receipt commit emits neither event.
    let mut p = pair();
    let at = p.i.mutations();
    p.i.store.medium_mut().fail_at(at, false);
    p.i.audit.take();
    assert!(p.i.recv(&flagged).is_err(), "the receipt commit fails");
    let events = p.i.audit.take();
    assert_eq!(
        resync_opens(&events, false) + resync_seals(&events),
        0,
        "no event"
    );
}

/// Unit `m3-junk-resync-frame-derives-nothing` (§7.5 jump cap; line 604 tags
/// in RAM; M3-F10, M2R-2). 2,000 RESYNC-type frames with random tags cause no
/// `Expand` call and no AEAD trial, and change no state.
pub fn m3_junk_resync_frame_derives_nothing() {
    let mut p = pair();
    let mut held: Vec<[u8; 4]> = (1..=window()).map(|j| resync_tag("r2i", j)).collect();
    for j in 0..2u32 {
        for i in 0..epb() as u8 {
            held.push(msg_tag("r2i", j, i));
        }
    }
    let len = resync_frame_len();
    let code = type_code("RESYNC");
    let mut state: u64 = 0x1234_5678_9abc_def1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    // The machine: the window at b = 0 is built with at most window + 1
    // derivations and holds none of the junk tags below.
    let w = must(
        WindowTags::build(
            &crate::support::p(),
            &SecretBytes::new(rsk("r2i")),
            0,
            &RecvResync { opened: 0, kept: 0 },
        ),
        "WindowTags::build",
    );
    assert!(
        w.expands() <= u64::from(window()) + 1,
        "build cost {}",
        w.expands()
    );
    assert_eq!(
        w.len(),
        window() as usize,
        "G12: blocks 1 ..= 256 at b = r = 0, no kept entry"
    );
    let before = snap(&p.i);
    let expands = p.i.s.expands();
    p.i.audit.take();
    let mut sent = 0;
    while sent < 2_000 {
        let mut frame = vec![code];
        while frame.len() < len {
            frame.extend_from_slice(&next().to_le_bytes());
        }
        frame.truncate(len);
        let tag: [u8; 4] = frame[1..5].try_into().unwrap();
        if held.contains(&tag) {
            continue;
        }
        assert_eq!(w.lookup(tag).count(), 0, "junk tag in the window");
        expect_err(p.i.recv(&frame), CoreError::Reject(FailureId::M03), "junk");
        sent += 1;
    }
    assert_eq!(p.i.s.expands(), expands, "no Expand call");
    assert_eq!(trials(&p.i.audit.take()), 0, "no AEAD trial");
    assert_unchanged(&p.i, &before, "2,000 junk frames");
}

/// Unit `m3-unknown-frame-does-not-rebuild-the-window` (§7.5 "Jump cap": "An
/// unauthenticated frame can therefore cost at most 4 AEAD trials and no
/// hashing"; G1 "rebuilt at load and whenever b or r changes"; plan 1.1 "only
/// when b or r of that chain changes"). A `Session` shows no count of window
/// derivations (`Session::expands` counts the chains' only), so the rule is
/// stated by time, against the cost of the thing that must not happen: a round
/// of unknown frames, RESYNC-type or DATA-type, takes less than a quarter of
/// as many window builds. A lookup costs about a hundredth of a build and one
/// rebuild per frame costs more than a whole one. The least of five rounds is
/// taken on each side, so a busy machine slows both. The two core tests that
/// compare RESYNC-type with DATA-type frames do not see a rebuild that every
/// frame type pays. Stage E mutation P09 (finding M3R-4, 2026-11-24).
pub fn m3_unknown_frame_does_not_rebuild_the_window() {
    const FRAMES: u32 = 100;
    let least = |round: &mut dyn FnMut()| {
        (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                round();
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let params = crate::support::p();
    let key = SecretBytes::new(rsk("r2i"));
    let none = RecvResync { opened: 0, kept: 0 };
    let build = least(&mut || {
        for _ in 0..FRAMES {
            let w = must(WindowTags::build(&params, &key, 0, &none), "build");
            assert_eq!(std::hint::black_box(w).len(), window() as usize);
        }
    });
    let mut p = pair();
    for name in ["RESYNC", "DATA"] {
        let mut frame = vec![0xee; resync_frame_len()];
        frame[0] = type_code(name);
        let cost = least(&mut || {
            for n in 0..FRAMES {
                frame[5..9].copy_from_slice(&n.to_be_bytes());
                expect_err(p.i.recv(&frame), CoreError::Reject(FailureId::M03), name);
            }
        });
        assert!(
            cost * 4 < build,
            "{FRAMES} unknown {name} frames took {cost:?}; {FRAMES} window builds {build:?}"
        );
    }
}

/// Unit `m3-kept-block-stored-as-number` (G1 "Storing the block number is
/// storing the kept entry"; line 604; R7-06). The hot record holds k as a block
/// number and no 48-byte resync entry; k survives a reboot.
pub fn m3_kept_block_stored_as_number() {
    let k = 77u32;
    let mut p = pair();
    let frame = resync("r2i", fields(k, 0, false));
    must(p.i.recv(&frame), "RESYNC(77)");
    assert_eq!(p.i.stored().hot.recv_resync.kept, k, "k = 77");
    let (hot, _) = p.i.records();
    let (kat, klen) = field_at("message entry", "key");
    let (nat, nlen) = field_at("message entry", "nonce");
    // Line 595, computed here once per entry (the label and RSK read once).
    let rsk_r2i = rsk("r2i");
    let resync_label = label("resync/msg");
    for j in 1..=k + window() {
        let mut info = resync_label.clone();
        info.extend_from_slice(&j.to_be_bytes());
        let entry: [u8; 48] = expand(&rsk_r2i, &info);
        let found = hot.windows(klen).any(|w| w == &entry[kat..kat + klen])
            || hot.windows(nlen).any(|w| w == &entry[nat..nat + nlen]);
        assert!(
            !found,
            "no key or nonce of resync_entry({j}) in the hot record"
        );
    }
    must(p.i.reboot(), "reboot");
    assert_eq!(p.i.stored().hot.recv_resync.kept, k, "k survives a reboot");
    let before = snap(&p.i);
    must(p.i.recv(&frame), "the kept entry reopens after the reboot");
    assert_unchanged(&p.i, &before, "reopen after the reboot");
}

/// Run `f`, turning a panic into a test failure that names `what` (R9: no
/// panic on any input).
fn no_panic<T>(what: &str, f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => panic!("{what}: panicked (R9: no panic on any input)"),
    }
}

/// Unit `m3-extreme-values-never-panic` (R9; line 560 "j < 2^19"; G2, G3;
/// line 605; the controller's ruling of 2026-11-23 on the Stage C review: an
/// out-of-range `ack_block` is M-07 and fails closed). Every `resync::*`
/// function is called with extreme inputs (`ack_block` = u32::MAX, A near
/// u32::MAX, b = 2^19, block and lease at and past the counter limit) and
/// must not panic. The arithmetic is exact, never wrapping: `is_capped` is
/// `n >= A + cap` over the integers, so `n >= A.wrapping_add(cap)` fails here.
/// An out-of-range report never raises A (`on_peer_ack`); a RESYNC whose
/// `ack_block` is 2^19 or more is M-07 at `on_resync`; and at session level an
/// authenticated RESYNC with such an `ack_block` is M-07: the entry is
/// consumed (r raised to its block, R7-08 (ii)), nothing else changes, A
/// stays, and the session still sends.
pub fn m3_extreme_values_never_panic() {
    let p = p();
    let mb = max_block();
    let c = cap();
    let epb = entries_per_block();
    let raw = |block: u32, index: u32, entered: bool, lease: u32| SendView {
        epoch: 0,
        block,
        index,
        entered,
        lease,
    };
    let views = [
        at_start(0),
        at_start(200),
        at_start(1000),
        at_start(mb - 1),
        raw(mb - 1, 5, true, mb),
        raw(mb - 1, epb, true, mb),
        raw(mb, 0, false, mb),
        raw(mb, epb, true, u32::MAX),
        raw(u32::MAX, u32::MAX, true, u32::MAX),
        raw(7, epb + 9, true, 8),
        SendView {
            epoch: u32::MAX,
            ..at_start(3)
        },
    ];
    let acks = [
        0u32,
        1,
        mb - 1,
        mb,
        u32::MAX - c,
        u32::MAX - 100,
        u32::MAX - 1,
        u32::MAX,
    ];
    let lasts = [
        None,
        Some(last(mb - 1, 0, mb - 1, true)),
        Some(last(u32::MAX, u32::MAX, u32::MAX, false)),
    ];
    let reports = [
        report(0),
        report(mb - 1),
        report(mb),
        report(u32::MAX),
        Report {
            ack_epoch: u32::MAX,
            ack_block: u32::MAX,
        },
    ];
    let points = [
        DecisionPoint::Load,
        DecisionPoint::BlockStart,
        DecisionPoint::Reply,
        DecisionPoint::Poll,
    ];
    let all_rules = rules(&[
        ResyncRule::Boot,
        ResyncRule::QuietBlock,
        ResyncRule::ReportStale,
        ResyncRule::Hello,
        ResyncRule::Capped,
        ResyncRule::Reply,
        ResyncRule::PeerBehind,
    ]);
    let ram_max = SendResyncRam {
        boot_due: true,
        heard: false,
        rule_g_block: Some(u32::MAX),
        rule_g_owed: u32::MAX,
        reply_owed: u32::MAX,
    };
    for v in &views {
        for &acked in &acks {
            for l in &lasts {
                for announced in [0u32, mb - 1, u32::MAX] {
                    let st = st(announced, *l, true, acked);
                    let what = format!("{v:?}, {st:?}");
                    let capped = no_panic(&format!("is_capped {what}"), || is_capped(&p, v, &st));
                    let g = no_panic(&format!("gate {what}"), || gate(&p, v, &st));
                    let fb = no_panic(&format!("fresh_block {what}"), || fresh_block(&p, v, &st));
                    if let Some(j) = fb {
                        assert!((1..mb).contains(&j), "fresh_block {what}: {j} (G3)");
                    }
                    for rep in &reports {
                        for at in points {
                            for owed in [NONE, all_rules] {
                                for ram in [SendResyncRam::default(), ram_max] {
                                    let d = no_panic(&format!("decide {what} {at:?}"), || {
                                        decide(&p, v, &st, &ram, *rep, owed, at)
                                    });
                                    if let ResyncDecision::Fresh { block, .. } = d {
                                        assert!(
                                            (1..mb).contains(&block),
                                            "decide {what} {at:?}: Fresh({block}) (G3)"
                                        );
                                    }
                                }
                            }
                        }
                        let after =
                            no_panic(&format!("on_peer_ack {what}"), || on_peer_ack(&st, *rep, 0));
                        if rep.ack_block >= mb {
                            assert_eq!(
                                after, st,
                                "on_peer_ack {what} {rep:?}: an out-of-range report never raises A"
                            );
                        }
                    }
                    no_panic(&format!("sealed {what}"), || {
                        sealed(&st, u32::MAX, last(u32::MAX, u32::MAX, u32::MAX, true))
                    });
                    no_panic(&format!("message_sealed {what}"), || message_sealed(&st));
                    // Exact arithmetic at the positions a real chain can hold
                    // (block < 2^19, next entry a block start): capped iff
                    // n >= A + cap over the integers (G2).
                    if v.block < mb && v.index == 0 && v.epoch == 0 {
                        let n = u64::from(v.block);
                        let want = n >= u64::from(acked) + u64::from(c);
                        assert_eq!(
                            capped, want,
                            "is_capped {what}: n >= A + cap, never wrapping"
                        );
                        if !want {
                            assert_ne!(g, MessageGate::Capped, "gate {what}: not capped (G2)");
                        }
                    }
                }
            }
        }
    }
    // The counter limit: the last entry of block 2^19 - 1 used is Spent (M-10).
    let spent = st(0, None, true, mb - 1 - 100);
    assert_eq!(
        gate(&p, &raw(mb - 1, epb, true, mb), &spent),
        MessageGate::Spent,
        "no entry remains at 2^19 (M-10)"
    );
    assert_eq!(
        fresh_block(&p, &raw(mb - 1, epb, true, mb), &spent),
        None,
        "no RESYNC at 2^19 (G3)"
    );
    // A report inside the range raises A; one at or past 2^19 does not (above).
    assert_eq!(
        on_peer_ack(&st0(), report(mb - 1), 0).acked,
        mb - 1,
        "line 605"
    );
    no_panic("chain_replaced", chain_replaced);

    // The receiver.
    let rsk = SecretBytes::new(rsk("r2i"));
    for b in [0u32, mb - 1, mb, u32::MAX] {
        for (opened, kept) in [(0u32, 0u32), (mb - 1, mb - 1), (u32::MAX, u32::MAX), (5, 3)] {
            let st = RecvResync { opened, kept };
            let what = format!("b = {b}, {st:?}");
            if let Ok(w) = no_panic(&format!("WindowTags::build {what}"), || {
                WindowTags::build(&p, &rsk, b, &st)
            }) {
                assert!(
                    w.len() <= window() as usize + 1,
                    "WindowTags::build {what}: {} tags",
                    w.len()
                );
            }
            for hit in [
                WindowHit::Fresh(1),
                WindowHit::Fresh(mb - 1),
                WindowHit::Fresh(mb),
                WindowHit::Fresh(u32::MAX),
                WindowHit::Kept(u32::MAX),
            ] {
                let j = match hit {
                    WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
                };
                for f in [
                    fields(j, u32::MAX, true),
                    fields(j, mb, false),
                    ResyncFields {
                        epoch: u32::MAX,
                        ack_epoch: u32::MAX,
                        ..fields(j, u32::MAX, false)
                    },
                ] {
                    let got = no_panic(&format!("on_resync {what} {hit:?} {f:?}"), || {
                        on_resync(&p, &st, 0, b, hit, &f)
                    });
                    assert_eq!(
                        got.map(drop),
                        Err(FailureId::M07),
                        "on_resync {what} {hit:?} {f:?}: ack_block >= 2^19 is M-07"
                    );
                }
            }
            no_panic(&format!("on_resync_entry_dropped {what}"), || {
                on_resync_entry_dropped(&st, u32::MAX)
            });
            no_panic(&format!("on_message_frame {what}"), || {
                on_message_frame(&st, u32::MAX)
            });
        }
    }
    // A RESYNC whose only fault is its ack_block is M-07; 2^19 - 1 is in range.
    let none = RecvResync { opened: 0, kept: 0 };
    for ack in [mb, mb + 1, u32::MAX] {
        assert_eq!(
            on_resync(&p, &none, 0, 0, WindowHit::Fresh(5), &fields(5, ack, false)).map(drop),
            Err(FailureId::M07),
            "ack_block {ack}: M-07"
        );
    }
    assert!(
        on_resync(
            &p,
            &none,
            0,
            0,
            WindowHit::Fresh(5),
            &fields(5, mb - 1, false)
        )
        .is_ok(),
        "ack_block 2^19 - 1 is in range"
    );
    let mut limiter = ReplyLimiter::new();
    for t in [u64::MAX, 0, u64::MAX - 1, u64::MAX] {
        no_panic(&format!("ReplyLimiter::allow({t})"), || limiter.allow(t));
    }
    no_panic("ResyncParams::scaled at the extremes", || {
        let _ = ResyncParams::scaled(u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX, u32::MAX);
        let _ = ResyncParams::scaled(0, 0, 0, 0, 0, 0);
    });

    // Session level: authenticated RESYNCs of R (sealed by the test under R's
    // resync entries) with an out-of-range ack_block, received by I.
    for (n, ack) in [u32::MAX, mb].into_iter().enumerate() {
        for flagged in [false, true] {
            let what = format!("ack_block {ack}, flagged {flagged}");
            let mut q = pair();
            let entry = 5 + n as u32;
            let before = snap(&q.i);
            let frame = resync("r2i", fields(entry, ack, flagged));
            expect_err(q.i.recv(&frame), CoreError::Reject(FailureId::M07), &what);
            let want = consumed(&before.rec, |s| {
                s.hot.recv_resync = RecvResync {
                    opened: entry,
                    kept: 0,
                }
            });
            assert_eq!(q.i.encoded(), want, "{what}: consumed and nothing else");
            assert_eq!(q.i.records(), want, "{what}: committed");
            assert_eq!(q.i.stored().hot.send_resync.acked, 0, "{what}: A unchanged");
            assert_m03_no_trial(&mut q.i, &frame, &format!("{what}: second copy"));
            assert!(!q.i.s.view().capped, "{what}: not capped");
            let sent = must(q.i.send(b"still sends"), &what);
            assert!(!sent.frames.is_empty(), "{what}: I still sends");
        }
    }
}

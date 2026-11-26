//! The nine units of ruling R7-C7 (`stages/00_design/output/revision7_rulings.md`,
//! section "R7-C7"). Line 604 of `docs/spec/cairn-wire-v0.3.md` is read with
//! w = max(b, r + 1): b is the receive block of the chain, r the last RESYNC
//! block accepted from the peer in that chain (r = 0 when none). Nothing else
//! in §7.6 changes.
//!
//! Machine-level halves call `WindowTags::build` and `resync::on_resync` with
//! `ResyncParams::spec()` (checked against the specification by
//! `support::p()`). Session-level halves use two `Session`s from the legacy
//! `establish` (epoch 0), as the M3 units do: Y, the receiver under test, is R
//! and opens I's chain `i2r`; I's frames are the frames I's session releases,
//! read back with the test's own entries (`support::seen`). Frames I never sent
//! are sealed by the test under entries it derives itself from §7.2 and line
//! 595. Constants come from the specification through `support`, never from
//! the code under test.
//!
//! "Overtaken" below means: the RESYNC that announces block j reaches Y after
//! a message frame of block j that Y accepts, so Y's b is already j (§7.5
//! look-ahead moves b to j on a frame of block b + 1).

use std::collections::{BTreeMap, HashSet};

use cairn_core::codec::{decode_state, encode_state};
use cairn_core::resync::{on_resync, RecvResync, ResyncReceipt, WindowHit, WindowTags};
use cairn_core::session::SessionState;
use cairn_core::{AuditEvent, CoreError, FailureId, FrameType, Notice, Released};
use cairn_primitives::SecretBytes;

use crate::support::*;

/// The chain Y (= R) opens.
const I2R: &str = "i2r";

type Recs = (Vec<u8>, Vec<u8>);

fn rr(opened: u32, kept: u32) -> RecvResync {
    RecvResync { opened, kept }
}

fn window_at(b: u32, opened: u32, kept: u32) -> WindowTags {
    must(
        WindowTags::build(&p(), &SecretBytes::new(rsk(I2R)), b, &rr(opened, kept)),
        "WindowTags::build",
    )
}

fn holds(w: &WindowTags, hit: WindowHit) -> bool {
    let j = match hit {
        WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
    };
    w.lookup(resync_tag(I2R, j)).any(|h| h == hit)
}

/// R7-C7: the window holds `resync_entry(j)` for j from w = max(b, r + 1) to
/// min(b + 256, 2^19 - 1) (G12 and R7-36 for the top, unchanged), plus k
/// while k is set and below w (G12, unchanged), and nothing else.
fn assert_c7_window(b: u32, opened: u32, kept: u32, what: &str) {
    let w = window_at(b, opened, kept);
    let from = b.max(opened + 1);
    let to = (b + window()).min(max_block() - 1);
    let k_extra = usize::from(kept != 0 && kept < from);
    assert_eq!(
        w.len(),
        (to - from + 1) as usize + k_extra,
        "{what}: size of the window at b {b}, r {opened}, k {kept} (w = {from})"
    );
    for j in from..=to {
        assert!(
            holds(&w, WindowHit::Fresh(j)),
            "{what}: fresh {j} at b {b}, r {opened} (w = max(b, r + 1) = {from})"
        );
    }
    for j in [from - 1, to + 1] {
        if j != 0 {
            assert!(
                !holds(&w, WindowHit::Fresh(j)),
                "{what}: no fresh {j} at b {b}, r {opened} (w = {from})"
            );
        }
    }
    if kept != 0 {
        assert_eq!(
            holds(&w, WindowHit::Kept(kept)),
            kept < from,
            "{what}: kept {kept} held exactly while it is below w = {from}"
        );
    }
}

/// The stored state before, edited, re-encoded: the expected state after.
fn consumed(before: &Recs, edit: impl FnOnce(&mut SessionState)) -> Recs {
    let mut state = must(decode_state(&before.0, &before.1), "decode_state");
    edit(&mut state);
    let (hot, cold) = must(encode_state(&state), "encode_state");
    (hot.to_vec(), cold.to_vec())
}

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

/// The state after a receipt is exactly `want`, in RAM and in the store.
fn assert_state(x: &Side, want: &Recs, what: &str) {
    assert_eq!(&x.encoded(), want, "{what}: encode_state()");
    assert_eq!(&x.records(), want, "{what}: stored records");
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

/// `Opened` events of RESYNC frames for block `block`, fresh or reopened kept.
fn opens(events: &[AuditEvent], block: u32, reopen: bool) -> usize {
    events
        .iter()
        .filter(|e| {
            matches!(e, AuditEvent::Opened { resync: true, reopen_of_kept, counter, .. }
                if *reopen_of_kept == reopen && *counter == block)
        })
        .count()
}

fn notices(released: &Released, n: Notice) -> usize {
    released.notices.iter().filter(|x| **x == n).count()
}

/// `frame` is M-03 at `y`: no AEAD trial, no state change, nothing delivered.
fn assert_m03_no_trial(y: &mut Side, frame: &[u8], what: &str) {
    let before = snap(y);
    y.audit.take();
    match y.recv(frame) {
        Err(e) => assert_eq!(e, CoreError::Reject(FailureId::M03), "{what}"),
        Ok(released) => panic!("{what}: expected Err(Reject(M03)), released {released:?}"),
    }
    assert_eq!(trials(&y.audit.take()), 0, "{what}: no AEAD trial");
    assert_unchanged(y, &before, what);
}

/// A copy of the kept RESYNC reopens: `Ok`, nothing delivered, nothing
/// released (it is unflagged), nothing written, one `Opened` with
/// `reopen_of_kept` and no fresh one (line 605, §7.4 step 7 exception).
fn assert_reopens_kept(y: &mut Side, frame: &[u8], block: u32, what: &str) {
    let before = snap(y);
    y.audit.take();
    let got = must(y.recv(frame), what);
    let events = y.audit.take();
    assert!(got.deliver.is_none(), "{what}: nothing delivered");
    assert!(got.frames.is_empty(), "{what}: nothing released: {got:?}");
    assert_unchanged(y, &before, what);
    assert_eq!(opens(&events, block, true), 1, "{what}: reopened as kept");
    assert_eq!(
        opens(&events, block, false),
        0,
        "{what}: not accepted fresh"
    );
}

/// I's frames, in release order, for `n` user messages with bodies `m0`,
/// `m1`, ...; and the body of each message position.
struct Run {
    frames: Vec<Vec<u8>>,
    bodies: BTreeMap<(u32, u8), Vec<u8>>,
}

impl Run {
    fn resync(&self, j: u32) -> Vec<u8> {
        let hits: Vec<&Vec<u8>> = self
            .frames
            .iter()
            .filter(|f| matches!(seen(I2R, f), Seen::Resync { j: got, .. } if got == j))
            .collect();
        assert_eq!(hits.len(), 1, "I released one RESYNC({j})");
        hits[0].clone()
    }

    fn msg(&self, j: u32, i: u8) -> Vec<u8> {
        let hits: Vec<&Vec<u8>> = self
            .frames
            .iter()
            .filter(|f| {
                matches!(seen(I2R, f), Seen::Message { ty: FrameType::Data, j: gj, i: gi }
                    if (gj, gi) == (j, i))
            })
            .collect();
        assert_eq!(hits.len(), 1, "I released one DATA ({j}, {i})");
        hits[0].clone()
    }

    fn body(&self, j: u32, i: u8) -> Vec<u8> {
        self.bodies[&(j, i)].clone()
    }
}

/// I sends `n` user messages and hears nothing, so (§7.6 rules (d) and (b))
/// its frames are RESYNC(1), DATA (1, 0) .. (1, 31), RESYNC(2), DATA (2, 0)
/// .. and so on. The test checks that layout before it relies on it.
fn i_run(p: &mut Pair, n: u32) -> Run {
    let mut run = Run {
        frames: Vec::new(),
        bodies: BTreeMap::new(),
    };
    for k in 0..n {
        let body = format!("m{k}").into_bytes();
        let got = must(p.i.send(&body), "I sends");
        let j = 1 + k / entries_per_block();
        let i = (k % entries_per_block()) as u8;
        let last = got.frames.last().expect("a send releases its message");
        assert_eq!(
            as_message(I2R, last, "I's message"),
            (FrameType::Data, j, i),
            "message {k} at ({j}, {i})"
        );
        if i == 0 {
            assert_eq!(got.frames.len(), 2, "block {j} starts with a RESYNC");
            let (rj, f) = as_resync(I2R, &got.frames[0], "I's block-start RESYNC");
            assert_eq!((rj, f.block, f.capped), (j, j, false), "RESYNC({j})");
        } else {
            assert_eq!(got.frames.len(), 1, "mid-block: the message only");
        }
        run.frames.extend(got.frames);
        run.bodies.insert((j, i), body);
    }
    run
}

/// R accepts DATA `(j, i)` of `run` and delivers its body.
fn r_accepts(p: &mut Pair, run: &Run, j: u32, i: u8) {
    let got = must(
        p.r.recv(&run.msg(j, i)),
        &format!("R accepts I's DATA ({j}, {i})"),
    );
    assert_eq!(
        delivered(&got),
        Some(run.body(j, i)),
        "DATA ({j}, {i}) delivered"
    );
}

// ---------------------------------------------------------------------------
// Units.
// ---------------------------------------------------------------------------

/// Unit `c7-resync-after-data-of-its-block-is-accepted` (R7-C7 "Ruling": w =
/// max(b, r + 1); "the tag of `resync_entry(b)` is therefore held until a
/// RESYNC at block b is accepted"). Machine: the window starts at max(b, r +
/// 1) (unchanged where r >= b, and never at block 0), and `on_resync` accepts
/// RESYNC(b) at b with r < b, without a jump, setting r = k = b; a hit below w
/// is still M-07 (fail closed). Session: I's hello RESYNC(1) overtaken by DATA
/// (1, 0), and I's rule (b) RESYNC(2) overtaken by DATA (2, 0), are accepted.
pub fn c7_resync_after_data_of_its_block_is_accepted() {
    let pp = p();
    // The new case, r < b: the window starts at b.
    for (b, r, k) in [
        (1u32, 0u32, 0u32),
        (2, 1, 1),
        (2, 1, 0),
        (5, 0, 0),
        (5, 3, 3),
        (300, 299, 0),
    ] {
        let what = format!("r < b (b {b}, r {r}, k {k})");
        assert_c7_window(b, r, k, &what);
        assert!(
            holds(&window_at(b, r, k), WindowHit::Fresh(b)),
            "{what}: the tag of resync_entry(b) is held"
        );
        assert_eq!(
            on_resync(
                &pp,
                &rr(r, k),
                0,
                b,
                WindowHit::Fresh(b),
                &fields(b, 0, false)
            ),
            Ok((rr(b, b), ResyncReceipt::Accepted { jump_to: None })),
            "{what}: RESYNC(b) is accepted, moves no position, r = k = b"
        );
    }
    // Unchanged: r >= b, and b = 0 (w = 1, a RESYNC never announces block 0).
    for (b, r, k) in [
        (0u32, 0u32, 0u32),
        (5, 5, 5),
        (5, 7, 7),
        (5, 7, 0),
        (5, 7, 4),
    ] {
        assert_c7_window(b, r, k, &format!("r >= b (b {b}, r {r}, k {k})"));
    }
    // Below w is still refused: RESYNC(b - 1) with r < b - 1, and RESYNC(b)
    // once r = b.
    assert_eq!(
        on_resync(
            &pp,
            &rr(3, 3),
            0,
            5,
            WindowHit::Fresh(4),
            &fields(4, 0, false)
        ),
        Err(FailureId::M07),
        "a fresh hit below w = 5"
    );
    assert_eq!(
        on_resync(
            &pp,
            &rr(5, 5),
            0,
            5,
            WindowHit::Fresh(5),
            &fields(5, 0, false)
        ),
        Err(FailureId::M07),
        "a fresh hit at b once r = b (w = b + 1)"
    );

    // Session: the hello, overtaken by its own block's first message.
    let mut q = pair();
    let hello = must(q.i.send(b"m0"), "I's first send");
    assert_eq!(hello.frames.len(), 2, "the hello RESYNC then the message");
    let (j, f) = as_resync(I2R, &hello.frames[0], "I's hello");
    assert_eq!((j, f.block, f.capped), (1, 1, false), "RESYNC(1)");
    assert_eq!(
        as_message(I2R, &hello.frames[1], "I's first message"),
        (FrameType::Data, 1, 0)
    );
    let got = must(q.r.recv(&hello.frames[1]), "R accepts DATA (1, 0) first");
    assert_eq!(delivered(&got).as_deref(), Some(&b"m0"[..]));
    assert_eq!(q.r.stored().hot.recv.current_block(), 1, "b = 1");
    assert!(
        q.r.s.tags().contains(&resync_tag(I2R, 1)),
        "R holds the tag of resync_entry(1) at b = 1, r = 0"
    );
    q.r.audit.take();
    let got = must(
        q.r.recv(&hello.frames[0]),
        "R accepts the overtaken RESYNC(1)",
    );
    assert!(got.deliver.is_none(), "a RESYNC delivers no body");
    assert!(got.frames.is_empty(), "nothing owed: {got:?}");
    assert_eq!(opens(&q.r.audit.take(), 1, false), 1, "accepted fresh");
    let st = q.r.stored();
    assert_eq!(st.hot.recv_resync, rr(1, 1), "r = k = 1");
    assert_eq!(st.hot.recv.current_block(), 1, "b unchanged");

    // Session: a rule (b) RESYNC(2), overtaken by DATA (2, 0).
    let mut q = pair();
    let run = i_run(&mut q, entries_per_block() + 1);
    must(q.r.recv(&run.resync(1)), "R accepts RESYNC(1) in order");
    for i in 0..entries_per_block() as u8 {
        r_accepts(&mut q, &run, 1, i);
    }
    r_accepts(&mut q, &run, 2, 0);
    assert_eq!(q.r.stored().hot.recv.current_block(), 2, "b = 2");
    assert_eq!(q.r.stored().hot.recv_resync, rr(1, 0), "r = 1, k cleared");
    q.r.audit.take();
    let got = must(
        q.r.recv(&run.resync(2)),
        "R accepts the overtaken RESYNC(2)",
    );
    assert!(got.deliver.is_none());
    assert!(got.frames.is_empty(), "nothing owed: {got:?}");
    assert_eq!(opens(&q.r.audit.take(), 2, false), 1, "accepted fresh");
    let st = q.r.stored();
    assert_eq!(st.hot.recv_resync, rr(2, 2), "r = k = 2");
    assert_eq!(st.hot.recv.current_block(), 2, "b unchanged");
}

/// Unit `c7-late-resync-moves-no-position` (R7-C7 item 1). Accepting the
/// overtaken RESYNC(b) changes b, the unused entries of block b, the
/// look-ahead and the skipped keys not at all: the stored state after it is
/// the state before with only r and k set to b. No erased message key is
/// derived again: every used entry still finds no tag. The unused entries of
/// block b, the look-ahead block b + 1 and the skipped keys still open.
pub fn c7_late_resync_moves_no_position() {
    let epb = entries_per_block();
    let mut q = pair();
    let run = i_run(&mut q, epb + 4);
    // R hears (1, 0), (1, 5), (2, 0), (2, 3): b = 2, block 0 and the rest of
    // block 1 are skipped keys, block 3 is the look-ahead. RESYNC(1) and
    // RESYNC(2) are still in flight.
    for (j, i) in [(1u32, 0u8), (1, 5), (2, 0), (2, 3)] {
        r_accepts(&mut q, &run, j, i);
    }
    let before = q.r.stored();
    assert_eq!(before.hot.recv.current_block(), 2, "b = 2");
    assert_eq!(before.hot.recv_resync, rr(0, 0), "no RESYNC accepted yet");
    let skipped_before = before.hot.skipped.len();
    assert!(skipped_before > 0, "skipped keys are held");
    let rec = q.r.records();

    let got = must(q.r.recv(&run.resync(2)), "the overtaken RESYNC(2)");
    assert!(got.deliver.is_none());
    assert!(got.frames.is_empty(), "nothing owed: {got:?}");
    let want = consumed(&rec, |s| s.hot.recv_resync = rr(2, 2));
    assert_state(&q.r, &want, "only r and k move");
    let after = q.r.stored();
    assert_eq!(after.hot.recv.current_block(), 2, "b unchanged");
    assert_eq!(
        after.hot.skipped.len(),
        skipped_before,
        "skipped keys unchanged"
    );

    // No erased key is derived again.
    for (j, i) in [(1u32, 0u8), (1, 5), (2, 0), (2, 3)] {
        assert_m03_no_trial(&mut q.r, &run.msg(j, i), &format!("used entry ({j}, {i})"));
    }
    // Skipped keys (block 0, never sent by I but derivable, and block 1),
    // the rest of block b, and the look-ahead block b + 1 still open.
    let got = must(q.r.recv(&data(I2R, 0, 7, b"old")), "skipped key (0, 7)");
    assert_eq!(
        delivered(&got).as_deref(),
        Some(&b"old"[..]),
        "(0, 7) opens"
    );
    r_accepts(&mut q, &run, 1, 9);
    r_accepts(&mut q, &run, 2, 1);
    let got = must(q.r.recv(&data(I2R, 3, 0, b"ahead")), "look-ahead (3, 0)");
    assert_eq!(
        delivered(&got).as_deref(),
        Some(&b"ahead"[..]),
        "(3, 0) opens"
    );
    assert_eq!(
        q.r.stored().hot.recv.current_block(),
        3,
        "b = 3 by the frame"
    );
}

/// Unit `c7-older-report-changes-nothing` (R7-C7 item 2; line 605 "raise A to
/// `ack_block` if ... larger"). A defensive unit: R holds A = 7, set through
/// the codec, because no frame sequence is known to reach a late RESYNC whose
/// report is older than A (oracle review C7O-7: within one chain a late
/// RESYNC(b) carries the newest report, and a retained chain has no window).
/// I's hello reports 6 and is overtaken by DATA (1, 0). It is accepted as a
/// frame (r = k = 1) and changes nothing else: A stays 7, nothing is released
/// or delivered. Its copy reopens as the kept entry and changes nothing; after
/// a later frame of its block the copy finds no tag (entry used once). The
/// same frame at A = 6 (equal) changes nothing either, and at A = 5 (behind
/// the report) raises A to 6. R's sending block is 7, below 6 + 2, so rule (g)
/// is not owed under any reading of items 2 and 3; item 3 has its own unit,
/// `c7-rule-g-ignores-older-report`.
pub fn c7_older_report_changes_nothing() {
    let report_b = 6u32;
    let r_block = 7u32;
    for held in [7u32, 6, 5] {
        let what = format!("A = {held}, report {report_b}");
        let mut q = pair();
        must(recv_at(&mut q.i, report_b), "I's receive chain at b = 6");
        must(boot_at(&mut q.r, r_block, held), "R at block 7 with A held");
        assert_eq!(q.r.stored().hot.send_resync.acked, held);
        let hello = must(q.i.send(b"m0"), "I's first send");
        assert_eq!(hello.frames.len(), 2);
        let (j, f) = as_resync(I2R, &hello.frames[0], "I's hello");
        assert_eq!(
            (j, f.ack_epoch, f.ack_block),
            (1, 0, report_b),
            "{what}: I reports b = 6"
        );
        let got = must(q.r.recv(&hello.frames[1]), "DATA (1, 0) first");
        assert_eq!(delivered(&got).as_deref(), Some(&b"m0"[..]));
        let rec = q.r.records();
        q.r.audit.take();
        let got = must(
            q.r.recv(&hello.frames[0]),
            &format!("{what}: the overtaken RESYNC(1)"),
        );
        assert!(got.deliver.is_none(), "{what}: nothing delivered");
        assert!(got.frames.is_empty(), "{what}: nothing released: {got:?}");
        assert_eq!(
            opens(&q.r.audit.take(), 1, false),
            1,
            "{what}: accepted as a frame"
        );
        let want = consumed(&rec, |s| {
            s.hot.recv_resync = rr(1, 1);
            s.hot.send_resync.acked = held.max(report_b);
        });
        assert_state(&q.r, &want, &what);
        assert_eq!(
            q.r.stored().hot.send_resync.acked,
            held.max(report_b),
            "{what}: A only rises"
        );
        assert_reopens_kept(&mut q.r, &hello.frames[0], 1, &format!("{what}: copy"));
        let next = must(q.i.send(b"m1"), "I's second send");
        assert_eq!(next.frames.len(), 1);
        let got = must(q.r.recv(&next.frames[0]), "DATA (1, 1)");
        assert_eq!(delivered(&got).as_deref(), Some(&b"m1"[..]));
        assert_m03_no_trial(
            &mut q.r,
            &hello.frames[0],
            &format!("{what}: copy after a frame of block 1"),
        );
    }
}

/// Unit `c7-rule-g-ignores-older-report` (R7-C7 item 3 as amended on
/// 2026-11-26: rule (g) acts on a late RESYNC's acknowledgement fields only
/// where they are ahead of the report already acted on; oracle review C7O-1).
/// R stands at block 8 and the late hello of I reports 6, so 8 >= 6 + 2: rule
/// (g) would be owed on the report alone (line 602 (g)). With A = 7 held (set
/// through the codec, as in `c7-older-report-changes-nothing`) the report is
/// older and rule (g) does not act, now or at R's next block start. Control,
/// A = 5: the report is ahead, A rises to 6 and rule (g) acts, which shows the
/// unit sees rule (g). Two positions of R:
/// - at its announced block 8 with F current: rule (g), when owed, is served
///   at once by F byte-identical (G6 item 2) in the receipt's release;
/// - in the middle of block 8: rule (g), when owed, seals RESYNC(9) at the
///   next block start before DATA (9, 0) (line 602 (g), G6 item 2). R heard
///   I's frames in block 8, so rule (b) is not owed there.
pub fn c7_rule_g_ignores_older_report() {
    let report_b = 6u32;
    let r_block = 8u32;
    assert!(
        report_b + behind() <= r_block,
        "premise: the report alone owes rule (g)"
    );
    for mid in [false, true] {
        for (held, g_acts) in [(7u32, false), (5, true)] {
            let what = format!(
                "A = {held}, report {report_b}, R {} block {r_block}",
                if mid { "mid" } else { "at the start of" }
            );
            let mut q = pair();
            must(recv_at(&mut q.i, report_b), "I's receive chain at b = 6");
            let boot = must(boot_at(&mut q.r, r_block, held), "R at block 8");
            assert_eq!(boot.frames.len(), 1, "{what}: R's boot RESYNC");
            let f_r = boot.frames[0].clone();
            let (bj, _) = as_resync("r2i", &f_r, "R's boot RESYNC");
            assert_eq!(bj, r_block, "{what}: announced block 8");
            assert!(r_block < held + cap(), "{what}: premise: R is not capped");
            if mid {
                let first = must(q.r.send(b"r0"), "R's first message");
                assert_eq!(
                    as_message("r2i", first.frames.last().unwrap(), "R's message"),
                    (FrameType::Data, r_block, 0),
                    "{what}: R enters block 8"
                );
            }
            let hello = must(q.i.send(b"m0"), "I's first send");
            assert_eq!(hello.frames.len(), 2);
            let (j, f) = as_resync(I2R, &hello.frames[0], "I's hello");
            assert_eq!((j, f.ack_block), (1, report_b), "{what}: I reports 6");
            let got = must(q.r.recv(&hello.frames[1]), "DATA (1, 0) first");
            assert!(got.frames.is_empty(), "{what}: DATA owes nothing: {got:?}");
            let got = must(q.r.recv(&hello.frames[0]), "the overtaken RESYNC(1)");
            assert!(got.deliver.is_none());
            assert_eq!(q.r.stored().hot.recv_resync, rr(1, 1), "{what}: accepted");
            assert_eq!(
                q.r.stored().hot.send_resync.acked,
                held.max(report_b),
                "{what}: A only rises"
            );
            if !mid {
                if g_acts {
                    assert_eq!(
                        got.frames,
                        vec![f_r.clone()],
                        "{what}: control: rule (g) served by F at (a, 0)"
                    );
                } else {
                    assert!(
                        got.frames.is_empty(),
                        "{what}: item 3: rule (g) does not act on an older report: {got:?}"
                    );
                }
                let sent = must(q.r.send(b"r0"), "R's next send");
                assert_eq!(
                    sent.frames.len(),
                    1,
                    "{what}: R's next send is its message only: {sent:?}"
                );
                continue;
            }
            assert!(
                got.frames.is_empty(),
                "{what}: mid-block: nothing sealed now: {got:?}"
            );
            for i in 1..entries_per_block() as u8 {
                let sent = must(q.r.send(&[i]), "R fills block 8");
                assert_eq!(sent.frames.len(), 1, "{what}: mid-block send");
            }
            let sent = must(q.r.send(b"next"), "R's send at the start of block 9");
            let last = sent.frames.last().expect("a message").clone();
            assert_eq!(
                as_message("r2i", &last, "R's message"),
                (FrameType::Data, r_block + 1, 0)
            );
            if g_acts {
                assert_eq!(sent.frames.len(), 2, "{what}: control: rule (g): {sent:?}");
                let (gj, gf) = as_resync("r2i", &sent.frames[0], "rule (g) RESYNC");
                assert_eq!(gj, r_block + 1, "{what}: control: at the next block start");
                assert_eq!(gf.ack_block, 1, "{what}: control: R reports b = 1");
            } else {
                assert_eq!(
                    sent.frames.len(),
                    1,
                    "{what}: item 3: no rule (g) RESYNC at the next block start: {sent:?}"
                );
            }
        }
    }
}

/// Y's receive block b in I's chain.
fn r_block(p: &Pair) -> u32 {
    p.r.stored().hot.recv.current_block()
}

/// A used entry is gone: a second copy of DATA `(j, i)` is M-03.
fn assert_used(p: &mut Pair, run: &Run, j: u32, i: u8) {
    assert_m03_no_trial(
        &mut p.r,
        &run.msg(j, i),
        &format!("DATA ({j}, {i}) again: its entry was used once"),
    );
}

/// Unit `c7-lookahead-kept-when-entry-0-overtaken` (§7.5 look-ahead and
/// skipped keys; R7-C7 item 1; the coordinator's ruling of 2026-11-26 that
/// the C7 milestone owns planted fault A16 of
/// `stages/03_verify/output/m7_fix_review.md`). After a frame is overtaken by
/// data of its own block, the receiver still recognises the message frames of
/// blocks b and b + 1, and the unused entries of the block it left are skipped
/// keys, each used once.
///
/// Part 1, unchanged by R7-C7 (message frames only): DATA (2, 3) reaches Y
/// before DATA (2, 0), so entry 0 of block 2 is overtaken. Y moves to b = 2
/// (look-ahead); (2, 0) and (2, 1) of block b are recognised; block 1's unused
/// entries are skipped keys; the new look-ahead block 3 is recognised, again
/// with its entry 0 overtaken by (3, 1).
///
/// Part 2, R7-C7: RESYNC(4) overtaken by DATA (4, 0), and RESYNC(5) overtaken
/// by DATA (5, 2) with entry 0 of block 5 overtaken too. Each late RESYNC is
/// accepted and moves no position (item 1), and the look-ahead and the
/// skipped keys are as in part 1 afterwards.
pub fn c7_lookahead_kept_when_entry_0_overtaken() {
    let n = entries_per_block();
    let last = (n - 1) as u8;
    let mut q = pair();
    let run = i_run(&mut q, 6 * n);
    // Part 1.
    r_accepts(&mut q, &run, 1, 0);
    r_accepts(&mut q, &run, 1, 1);
    assert_eq!(r_block(&q), 1);
    r_accepts(&mut q, &run, 2, 3);
    assert_eq!(r_block(&q), 2, "(2, 3) moves b to 2 (look-ahead)");
    r_accepts(&mut q, &run, 2, 0);
    r_accepts(&mut q, &run, 2, 1);
    r_accepts(&mut q, &run, 1, 2);
    r_accepts(&mut q, &run, 1, last);
    r_accepts(&mut q, &run, 3, 1);
    assert_eq!(
        r_block(&q),
        3,
        "block 3 was held as the look-ahead after entry 0 of block 2 was overtaken"
    );
    r_accepts(&mut q, &run, 3, 0);
    r_accepts(&mut q, &run, 2, 2);
    r_accepts(&mut q, &run, 2, last);
    for (j, i) in [(1u32, 2u8), (1, last), (2, 0), (2, 3), (2, 2), (3, 1)] {
        assert_used(&mut q, &run, j, i);
    }
    // Part 2: RESYNC(4) overtaken by DATA (4, 0).
    r_accepts(&mut q, &run, 4, 0);
    assert_eq!(r_block(&q), 4);
    let got = must(q.r.recv(&run.resync(4)), "RESYNC(4) after DATA (4, 0)");
    assert!(got.deliver.is_none(), "RESYNC(4): nothing delivered");
    assert_eq!(q.r.stored().hot.recv_resync, rr(4, 4), "RESYNC(4) accepted");
    assert_eq!(r_block(&q), 4, "RESYNC(4) moves no position");
    r_accepts(&mut q, &run, 4, 1);
    r_accepts(&mut q, &run, 3, 2);
    // RESYNC(5) and entry 0 of block 5 both overtaken by DATA (5, 2).
    r_accepts(&mut q, &run, 5, 2);
    assert_eq!(r_block(&q), 5, "(5, 2) moves b to 5 (look-ahead)");
    let got = must(q.r.recv(&run.resync(5)), "RESYNC(5) after DATA (5, 2)");
    assert!(got.deliver.is_none(), "RESYNC(5): nothing delivered");
    assert_eq!(q.r.stored().hot.recv_resync, rr(5, 5), "RESYNC(5) accepted");
    assert_eq!(r_block(&q), 5, "RESYNC(5) moves no position");
    r_accepts(&mut q, &run, 5, 0);
    r_accepts(&mut q, &run, 5, 1);
    r_accepts(&mut q, &run, 4, 2);
    r_accepts(&mut q, &run, 4, last);
    r_accepts(&mut q, &run, 6, 1);
    assert_eq!(
        r_block(&q),
        6,
        "block 6 was held as the look-ahead after RESYNC(5) and entry 0 were overtaken"
    );
    r_accepts(&mut q, &run, 6, 0);
    r_accepts(&mut q, &run, 5, 3);
    for (j, i) in [(4u32, 0u8), (4, 2), (5, 0), (5, 2), (5, 3), (6, 1)] {
        assert_used(&mut q, &run, j, i);
    }
}

/// Unit `c7-late-resync-plaintext-delivered-once` (R7-C7 item 2 "its entry is
/// used once and its plaintext is not delivered twice", item 4). DATA (1, 0)
/// and (1, 1) are accepted, then the overtaken RESYNC(1): no body, and none of
/// the bodies already delivered is delivered again. It is accepted fresh
/// exactly once; its copy reopens as the kept entry (k = b = 1, w = b + 1 = 2,
/// item 4); after DATA (1, 2) clears k (a frame of block k, R7-29) the copy
/// finds no tag. Every body is delivered exactly once.
pub fn c7_late_resync_plaintext_delivered_once() {
    let mut q = pair();
    let run = i_run(&mut q, 3);
    let mut bodies: Vec<Vec<u8>> = Vec::new();
    for i in 0..2u8 {
        let got = must(q.r.recv(&run.msg(1, i)), "R accepts I's DATA");
        bodies.extend(delivered(&got));
    }
    let late = run.resync(1);
    q.r.audit.take();
    let got = must(q.r.recv(&late), "the overtaken RESYNC(1)");
    assert!(got.deliver.is_none(), "a RESYNC delivers no body");
    assert!(got.frames.is_empty(), "nothing owed: {got:?}");
    assert_eq!(opens(&q.r.audit.take(), 1, false), 1, "accepted fresh once");
    assert_eq!(
        q.r.stored().hot.recv_resync,
        rr(1, 1),
        "item 4: r = b = 1, k = 1"
    );
    assert_c7_window(1, 1, 1, "item 4: w = b + 1 after it");
    assert_reopens_kept(&mut q.r, &late, 1, "copy while k = 1");
    for i in 0..2u8 {
        assert_m03_no_trial(
            &mut q.r,
            &run.msg(1, i),
            &format!("replay of DATA (1, {i})"),
        );
    }
    let got = must(q.r.recv(&run.msg(1, 2)), "DATA (1, 2)");
    bodies.extend(delivered(&got));
    assert_eq!(
        q.r.stored().hot.recv_resync,
        rr(1, 0),
        "k cleared by a frame of block 1"
    );
    assert_m03_no_trial(&mut q.r, &late, "copy after k is cleared");
    assert_eq!(
        bodies,
        vec![run.body(1, 0), run.body(1, 1), run.body(1, 2)],
        "every body delivered exactly once, in order"
    );
}

/// Unit `c7-resync-before-its-block-is-recognised-once` (R7-C7 item 4; line 604
/// kept entry; G12, R7-29; unchanged behaviour). A RESYNC that arrives before
/// its block's messages is accepted once: its copy reopens as the kept entry
/// and changes nothing, and once a message frame of its block is accepted
/// (k cleared, w past it) the copy finds no tag. With b = j - 1 (no jump) and
/// with a jump (RESYNC(10) at b = 1).
pub fn c7_resync_before_its_block_is_recognised_once() {
    // Machine: after RESYNC(j) with no jump (b = j - 1) or a jump (b = j),
    // w = j + 1 and j is held only as k.
    assert_c7_window(0, 1, 1, "RESYNC(1) at b = 0");
    assert_c7_window(10, 10, 10, "RESYNC(10) by a jump");
    assert!(!holds(&window_at(10, 10, 10), WindowHit::Fresh(10)));
    assert!(holds(&window_at(10, 10, 10), WindowHit::Kept(10)));
    // After a frame of block j clears k: j is not held at all.
    assert_c7_window(1, 1, 0, "RESYNC(1), then DATA (1, 0)");
    assert!(!holds(&window_at(1, 1, 0), WindowHit::Fresh(1)));
    assert!(!holds(&window_at(1, 1, 0), WindowHit::Kept(1)));

    let mut q = pair();
    let run = i_run(&mut q, 2);
    let first = run.resync(1);
    q.r.audit.take();
    let got = must(q.r.recv(&first), "RESYNC(1) before its block");
    assert!(got.deliver.is_none());
    assert_eq!(opens(&q.r.audit.take(), 1, false), 1, "accepted fresh");
    assert_eq!(q.r.stored().hot.recv_resync, rr(1, 1));
    assert_eq!(
        q.r.stored().hot.recv.current_block(),
        0,
        "b = j - 1: no jump"
    );
    assert_reopens_kept(&mut q.r, &first, 1, "copy before any frame of block 1");
    r_accepts(&mut q, &run, 1, 0);
    assert_eq!(q.r.stored().hot.recv_resync, rr(1, 0), "k cleared");
    assert_m03_no_trial(&mut q.r, &first, "copy after DATA (1, 0)");
    r_accepts(&mut q, &run, 1, 1);
    assert_m03_no_trial(&mut q.r, &first, "copy after DATA (1, 1)");

    // A jump: RESYNC(10) at b = 1 moves b to 10; it is recognised once too.
    let ten = resync(I2R, fields(10, 0, false));
    q.r.audit.take();
    let got = must(q.r.recv(&ten), "RESYNC(10)");
    assert!(got.deliver.is_none());
    assert_eq!(opens(&q.r.audit.take(), 10, false), 1, "accepted fresh");
    assert_eq!(q.r.stored().hot.recv.current_block(), 10, "b = 10");
    assert_eq!(q.r.stored().hot.recv_resync, rr(10, 10));
    assert_reopens_kept(&mut q.r, &ten, 10, "copy of RESYNC(10)");
    let got = must(q.r.recv(&data(I2R, 10, 0, b"x")), "DATA (10, 0)");
    assert_eq!(delivered(&got).as_deref(), Some(&b"x"[..]));
    assert_m03_no_trial(&mut q.r, &ten, "copy of RESYNC(10) after DATA (10, 0)");
}

/// Unit `c7-resync-later-than-its-block-is-not-recognised` (R7-C7 item 5;
/// unchanged behaviour). With b = 2 and r = 0, RESYNC(1), delayed beyond its
/// own block, finds no tag (M-03, no AEAD trial, no state change), before and
/// after a reboot; the window holds no block below b.
pub fn c7_resync_later_than_its_block_is_not_recognised() {
    for (b, r, k) in [(2u32, 0u32, 0u32), (5, 3, 0), (5, 0, 0)] {
        let w = window_at(b, r, k);
        for j in 1..b {
            assert!(
                !holds(&w, WindowHit::Fresh(j)),
                "no fresh {j} below b = {b} (r = {r})"
            );
        }
    }
    let epb = entries_per_block();
    let mut q = pair();
    let run = i_run(&mut q, epb + 2);
    r_accepts(&mut q, &run, 1, 0);
    r_accepts(&mut q, &run, 2, 0);
    assert_eq!(q.r.stored().hot.recv.current_block(), 2, "b = 2");
    assert_eq!(q.r.stored().hot.recv_resync, rr(0, 0), "r = 0");
    assert_m03_no_trial(&mut q.r, &run.resync(1), "RESYNC(1) at b = 2");
    must(q.r.reboot(), "R's load");
    assert_m03_no_trial(
        &mut q.r,
        &run.resync(1),
        "RESYNC(1) at b = 2 after a reboot",
    );
    r_accepts(&mut q, &run, 2, 1);
    assert_m03_no_trial(&mut q.r, &run.resync(1), "RESYNC(1) after more of block 2");
}

/// Unit `c7-late-resync-after-reboot` (R7-C7; §7.5 "Stored versus derived",
/// line 604 "rebuild after a boot"). R accepts DATA (1, 0), reboots
/// (`Store::boot`, `Session::load` from the stored record), and then accepts
/// the overtaken RESYNC(1): the window rebuilt at load starts at max(b, r + 1).
/// The receipt raises A to I's report (3), sets r = k = 1 and moves nothing
/// else. After a second reboot the copy reopens as the stored kept entry;
/// after DATA (1, 1) and a third reboot it finds no tag.
pub fn c7_late_resync_after_reboot() {
    let report_b = 3u32;
    let mut q = pair();
    must(recv_at(&mut q.i, report_b), "I's receive chain at b = 3");
    let run = i_run(&mut q, 2);
    let (_, f) = as_resync(I2R, &run.resync(1), "I's hello");
    assert_eq!(f.ack_block, report_b, "I reports b = 3");
    r_accepts(&mut q, &run, 1, 0);
    let boot = must(q.r.reboot(), "R's load after DATA (1, 0)");
    assert!(boot.frames.is_empty(), "R has sealed nothing: {boot:?}");
    assert!(
        q.r.s.tags().contains(&resync_tag(I2R, 1)),
        "the window rebuilt at load holds resync_entry(b)"
    );
    let rec = q.r.records();
    let got = must(
        q.r.recv(&run.resync(1)),
        "the overtaken RESYNC(1) after a reboot",
    );
    assert!(got.deliver.is_none());
    assert!(got.frames.is_empty(), "nothing owed: {got:?}");
    let want = consumed(&rec, |s| {
        s.hot.recv_resync = rr(1, 1);
        s.hot.send_resync.acked = report_b;
    });
    assert_state(&q.r, &want, "r = k = 1, A = 3, nothing else");
    must(q.r.reboot(), "R's second load");
    assert_eq!(q.r.stored().hot.recv_resync, rr(1, 1), "stored");
    assert_reopens_kept(&mut q.r, &run.resync(1), 1, "copy after the second reboot");
    r_accepts(&mut q, &run, 1, 1);
    must(q.r.reboot(), "R's third load");
    assert_m03_no_trial(
        &mut q.r,
        &run.resync(1),
        "copy after DATA (1, 1) and a reboot",
    );
}

// ---------------------------------------------------------------------------
// Two carriers.
// ---------------------------------------------------------------------------

fn side(p: &mut Pair, x: usize) -> &mut Side {
    if x == 0 {
        &mut p.i
    } else {
        &mut p.r
    }
}

fn dir_x(x: usize) -> &'static str {
    if x == 0 {
        "i2r"
    } else {
        "r2i"
    }
}

fn is_resync(dir: &'static str, frame: &[u8]) -> bool {
    matches!(seen(dir, frame), Seen::Resync { .. })
}

/// The second carrier's order: each RESYNC moved after the frame that follows
/// it, when that frame is a message frame.
fn overtaken(dir: &'static str, frames: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut out = frames.to_vec();
    let mut k = 0;
    while k + 1 < out.len() {
        if is_resync(dir, &out[k]) && !is_resync(dir, &out[k + 1]) {
            out.swap(k, k + 1);
            k += 2;
        } else {
            k += 1;
        }
    }
    out
}

/// Two carriers that both carry every frame: carrier 1 in release order,
/// carrier 2 with each RESYNC overtaken by the next message frame, carrier 2
/// one frame ahead. Tracks what each side delivered and which frames it saw.
struct Carriers {
    pending: [Vec<Vec<u8>>; 2],
    sent: [Vec<Vec<u8>>; 2],
    got: [Vec<Vec<u8>>; 2],
    first: [HashSet<Vec<u8>>; 2],
    resyncs: [BTreeMap<u32, Vec<u8>>; 2],
    overtaken: usize,
}

impl Carriers {
    fn new() -> Self {
        Carriers {
            pending: [Vec::new(), Vec::new()],
            sent: [Vec::new(), Vec::new()],
            got: [Vec::new(), Vec::new()],
            first: [HashSet::new(), HashSet::new()],
            resyncs: [BTreeMap::new(), BTreeMap::new()],
            overtaken: 0,
        }
    }

    fn put(&mut self, x: usize, released: Released) {
        for f in released.frames {
            if let Seen::Resync { j, .. } = seen(dir_x(x), &f) {
                if let Some(old) = self.resyncs[x].insert(j, f.clone()) {
                    assert_eq!(old, f, "party {x}: one RESYNC({j})");
                }
            }
            self.pending[x].push(f);
        }
    }

    fn send(&mut self, p: &mut Pair, x: usize, body: &[u8]) {
        let got = must(side(p, x).send(body), "send");
        self.sent[x].push(body.to_vec());
        self.put(x, got);
    }

    fn reboot(&mut self, p: &mut Pair, x: usize) {
        let got = must(side(p, x).reboot(), "reboot");
        self.put(x, got);
    }

    /// Deliver everything in flight, and what the deliveries release, until
    /// nothing is left.
    fn drain(&mut self, p: &mut Pair) {
        for _ in 0..16 {
            if self.pending.iter().all(Vec::is_empty) {
                return;
            }
            for x in 0..2 {
                let c1 = std::mem::take(&mut self.pending[x]);
                let c2 = overtaken(dir_x(x), &c1);
                for k in 0..c1.len() {
                    if is_resync(dir_x(x), &c1[k]) && c2[k] != c1[k] {
                        self.overtaken += 1;
                    }
                    for frame in [c2[k].clone(), c1[k].clone()] {
                        self.arrive(p, x, &frame);
                    }
                }
            }
        }
        panic!("frames still in flight after 16 rounds");
    }

    fn arrive(&mut self, p: &mut Pair, x: usize, frame: &[u8]) {
        let y = 1 - x;
        let fresh = self.first[y].insert(frame.to_vec());
        let what = format!("party {y} receives {:?}", seen(dir_x(x), frame));
        let before = snap(side(p, y));
        let got = side(p, y).recv(frame);
        if fresh {
            let got = must(got, &format!("{what}: first copy"));
            self.got[y].extend(delivered(&got));
            self.put(y, got);
        } else {
            match got {
                Err(e) => assert_eq!(e, CoreError::Reject(FailureId::M03), "{what}: copy"),
                Ok(r) => {
                    assert!(r.deliver.is_none(), "{what}: a copy delivers nothing");
                    assert!(
                        is_resync(dir_x(x), frame),
                        "{what}: only a kept RESYNC reopens"
                    );
                    assert_unchanged(side(p, y), &before, &format!("{what}: copy"));
                    self.put(y, r);
                }
            }
        }
    }
}

/// Unit `c7-two-carriers-interleaved-deliver` (R7-C7 "Why": a channel that only
/// reorders; proposal C7 "two carriers"). Both parties' frames travel on two
/// carriers, each carrying every frame; on the second, which arrives first,
/// every RESYNC is overtaken by the message frame after it. Phases: both send;
/// both reboot (boot RESYNCs, rule (a)) and send; both send. Everything is
/// delivered: every body exactly once at the peer, every RESYNC accepted
/// fresh exactly once (`Opened`, and r at its block), copies deliver nothing
/// and change nothing, and the reports raised A (I's A = R's report 1).
pub fn c7_two_carriers_interleaved_deliver() {
    let mut p = pair();
    let mut c = Carriers::new();
    p.i.audit.take();
    p.r.audit.take();
    // Phase 1: I's hello and two messages; two messages of R (block 0).
    c.send(&mut p, 0, b"i-1");
    c.send(&mut p, 0, b"i-2");
    c.send(&mut p, 1, b"r-1");
    c.send(&mut p, 1, b"r-2");
    c.drain(&mut p);
    // Phase 2: boot RESYNCs (R at its lease 1 reporting b = 1, I at its
    // lease 2), each followed by a message of its block.
    c.reboot(&mut p, 1);
    c.send(&mut p, 1, b"r-3");
    c.reboot(&mut p, 0);
    c.send(&mut p, 0, b"i-3");
    c.drain(&mut p);
    // Phase 3: more messages of those blocks.
    c.send(&mut p, 0, b"i-4");
    c.send(&mut p, 1, b"r-4");
    c.drain(&mut p);

    assert!(
        c.overtaken >= 3,
        "the carriers overtook the RESYNCs: {}",
        c.overtaken
    );
    assert_eq!(
        c.resyncs[0].keys().copied().collect::<Vec<_>>(),
        vec![1, 2],
        "I sealed its hello RESYNC(1) and its boot RESYNC(2)"
    );
    assert_eq!(
        c.resyncs[1].keys().copied().collect::<Vec<_>>(),
        vec![1],
        "R sealed its boot RESYNC(1)"
    );
    let (_, f) = as_resync("r2i", &c.resyncs[1][&1], "R's boot RESYNC");
    assert_eq!(f.ack_block, 1, "R reports b = 1");
    for x in 0..2 {
        let y = 1 - x;
        let mut sent = c.sent[x].clone();
        let mut got = c.got[y].clone();
        sent.sort();
        got.sort();
        assert_eq!(
            got, sent,
            "party {y} delivered every body of {x} exactly once"
        );
        let events = side(&mut p, y).audit.take();
        for &j in c.resyncs[x].keys() {
            assert_eq!(
                opens(&events, j, false),
                1,
                "party {y} accepted party {x}'s RESYNC({j}) fresh exactly once"
            );
        }
        let last = *c.resyncs[x].keys().last().unwrap();
        assert_eq!(
            side(&mut p, y).stored().hot.recv_resync.opened,
            last,
            "party {y}: r is party {x}'s last RESYNC block"
        );
    }
    assert_eq!(p.i.stored().hot.send_resync.acked, 1, "I's A = R's report");
}

// ---------------------------------------------------------------------------
// A capped sender.
// ---------------------------------------------------------------------------

/// Unit `c7-capped-sender-recovers-under-swap` (R7-C7 "Why": a reordering
/// channel can hold a sender at its cap; claim (3) of line 607). R is capped
/// at A + 240 and announces it (flagged RESYNC(240)). I accepts it and replies
/// with a fresh RESYNC reporting 240 (rule (f)), then sends a user message,
/// the first entry of the reply's block; the relay delivers the message first.
/// R accepts the message, then the overtaken reply: A = 240, `CapReleased`
/// once, `view().capped` false, and R's next send is accepted by I. Twice:
/// with I fresh (the reply at block 1), and with I in the middle of block 3
/// and R's b = 3 (the reply at block 4).
pub fn c7_capped_sender_recovers_under_swap() {
    let c = cap();
    let epb = entries_per_block();
    for mid in [false, true] {
        let what = if mid { "I mid-block 3" } else { "I fresh" };
        let mut q = pair();
        let mut r_b = 0u32;
        if mid {
            // I: RESYNC(1), block 1, RESYNC(2), block 2, RESYNC(3), (3, 0..5),
            // all delivered to R in order.
            let run = i_run(&mut q, 2 * epb + 6);
            for f in &run.frames {
                must(q.r.recv(f), "R accepts I's frames in order");
            }
            r_b = 3;
            assert_eq!(q.r.stored().hot.recv.current_block(), r_b);
        }
        let boot = must(boot_at(&mut q.r, c, 0), "R's load at A + 240");
        assert_eq!(boot.frames.len(), 1, "{what}: R's capped announcement");
        let (j, f) = as_resync("r2i", &boot.frames[0], "R's capped RESYNC");
        assert_eq!(
            (j, f.capped, f.ack_block),
            (c, true, r_b),
            "{what}: RESYNC(240), flagged"
        );
        assert!(q.r.s.view().capped, "{what}: R capped");
        match q.r.send(b"no") {
            Err(CoreError::Capped) => {}
            other => panic!("{what}: a capped R refuses a send, got {other:?}"),
        }

        let reply = must(q.i.recv(&boot.frames[0]), "I accepts R's flagged RESYNC");
        assert_eq!(reply.frames.len(), 1, "{what}: I's one reply: {reply:?}");
        let (rj, rf) = as_resync(I2R, &reply.frames[0], "I's reply");
        let reply_block = if mid { 4 } else { 1 };
        assert_eq!(
            (rj, rf.ack_block, rf.capped),
            (reply_block, c, false),
            "{what}: a fresh reply at block {reply_block} reporting 240"
        );
        let next = must(q.i.send(b"u"), "I's next user message");
        assert_eq!(next.frames.len(), 1, "{what}: the message only: {next:?}");
        assert_eq!(
            as_message(I2R, &next.frames[0], "I's message"),
            (FrameType::Data, reply_block, 0),
            "{what}: the first entry of the reply's block"
        );

        // The relay swaps: the message overtakes the reply.
        let got = must(q.r.recv(&next.frames[0]), "R accepts the message first");
        assert_eq!(delivered(&got).as_deref(), Some(&b"u"[..]), "{what}");
        assert_eq!(
            notices(&got, Notice::CapReleased),
            0,
            "{what}: not released yet"
        );
        assert!(q.r.s.view().capped, "{what}: still capped");
        assert_eq!(
            q.r.stored().hot.recv.current_block(),
            reply_block,
            "{what}: b = reply block"
        );
        let got = must(q.r.recv(&reply.frames[0]), "R accepts the overtaken reply");
        assert!(got.deliver.is_none());
        assert_eq!(
            notices(&got, Notice::CapReleased),
            1,
            "{what}: CapReleased once"
        );
        assert!(!q.r.s.view().capped, "{what}: R released");
        let st = q.r.stored();
        assert_eq!(st.hot.send_resync.acked, c, "{what}: A = 240");
        assert_eq!(
            st.hot.recv_resync,
            rr(reply_block, reply_block),
            "{what}: r = k"
        );
        let sent = must(q.r.send(b"back"), "R's next send");
        let m = sent.frames.last().expect("a message").clone();
        assert_eq!(
            as_message("r2i", &m, "R's message"),
            (FrameType::Data, c, 0)
        );
        let got = must(q.i.recv(&m), "I accepts R's message");
        assert_eq!(delivered(&got).as_deref(), Some(&b"back"[..]), "{what}");
    }
}

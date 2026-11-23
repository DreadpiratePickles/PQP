//! M3 liveness units (plan 2026-11-21, 4.2 "Liveness and properties"; R7-02
//! "Specification of `m3-cap-liveness-exhaustive-small` and its companion
//! units"). The harness and the reference model are in `model.rs`.

use std::collections::{HashSet, VecDeque};
use std::time::Instant;

use cairn_core::resync::ResyncParams;
use cairn_core::{CoreError, FailureId, FrameType, Released};

use crate::model::{Control, Frame, Impl, Machine, Model, Move, Out, World, CONTROLS};
use crate::support::*;

// ---------------------------------------------------------------------------
// Scaled constants (R7-02 "Constants"): these numbers are the ruling's own
// choice for the small search, not specification values.
// ---------------------------------------------------------------------------

/// R7-02: entries per block 2 (for 32).
const S_EPB: u32 = 2;
/// R7-02: cap 5 (for 240).
const S_CAP: u32 = 5;
/// R7-02: rule (c) distance 3 (for 64).
const S_STALE: u32 = 3;
/// R7-02: skipped-key cap 4 entries (for 64).
const S_SKIP: usize = 4;
/// R7-02: headroom top cap + 2 and, in a second run, cap + 3.
const S_TOP_EXTRA: [u32; 2] = [2, 3];

/// Search bounds (R7-02 "Bound", split as the ruling allows). The full
/// space to block 2 x cap is out of reach (it grows about 2.4 times per move:
/// 257,000 states after 12 moves from the start, measured), so the exhaustive
/// part is: every move sequence of at most `DEPTH` moves, with no sending
/// block above 2 x cap, from each of the start states of [`prefixes`] (the
/// fresh pair, and states on the way to and inside a capped period reached
/// by legal moves with every frame lost). The seeded random walks run to
/// 5 x cap with partition and boot phases. The walk count and length keep the
/// debug-profile run of this unit within a few minutes (N25: the whole m3
/// target within 20 minutes).
const EXHAUSTIVE_BLOCKS: u32 = 2 * S_CAP;
const DEPTH: usize = 7;
const WALK_BLOCKS: u32 = 5 * S_CAP;
const WALKS: u64 = 300;
const WALK_DEPTH: usize = 400;
/// A cap on the exhaustive frontier, so a defect that makes the state space
/// explode fails loudly instead of running for hours.
const STATE_BUDGET: usize = 400_000;

/// `ResyncParams` with the scaled constants, as a plain value (the model).
fn scaled_value(top_extra: u32) -> ResyncParams {
    ResyncParams {
        entries_per_block: S_EPB,
        cap: S_CAP,
        headroom_top: S_CAP + top_extra,
        window: S_CAP + top_extra + 1,
        stale: S_STALE,
        behind: behind(),
        max_block: max_block(),
    }
}

/// The same constants through the implementation's seam (plan 1.6.1
/// `ResyncParams::scaled`, D-4).
fn scaled_impl(top_extra: u32) -> ResyncParams {
    let want = scaled_value(top_extra);
    let got = must(
        ResyncParams::scaled(
            want.entries_per_block,
            want.cap,
            want.headroom_top,
            want.stale,
            want.behind,
            want.max_block,
        ),
        "ResyncParams::scaled",
    );
    assert_eq!(
        got, want,
        "ResyncParams::scaled keeps the values it is given"
    );
    got
}

/// A small deterministic generator (splitmix64); not a vector.
pub struct Walk(u64);

impl Walk {
    pub fn new(seed: u64) -> Self {
        Walk(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn chance(&mut self, per_mille: u64) -> bool {
        self.below(1000) < per_mille
    }
}

/// A violation and the moves that reach it.
#[derive(Clone, Debug)]
pub struct Failure {
    pub why: String,
    pub trace: Vec<Move>,
}

/// Replay `trace` from a fresh world; a Deliver whose index is out of range
/// is skipped (used when shortening a trace).
fn run(m: &dyn Machine, p: ResyncParams, skip: usize, trace: &[Move]) -> World {
    let mut w = World::new(p, skip);
    for mv in trace {
        if let Move::Deliver(k) = mv {
            if *k >= w.net.len() {
                continue;
            }
        }
        w.step(m, *mv);
        if w.bad.is_some() {
            break;
        }
    }
    w
}

fn fails(m: &dyn Machine, p: ResyncParams, skip: usize, trace: &[Move]) -> Option<String> {
    let w = run(m, p, skip, trace);
    if let Some(bad) = w.bad.clone() {
        return Some(bad);
    }
    w.live(m).err()
}

/// Greedy shortening: drop each move whose removal keeps the trace failing.
fn shorten(m: &dyn Machine, p: ResyncParams, skip: usize, f: Failure) -> Failure {
    let mut trace = f.trace;
    let mut why = f.why;
    let mut i = 0;
    while i < trace.len() {
        let mut t = trace.clone();
        t.remove(i);
        match fails(m, p, skip, &t) {
            Some(w) => {
                trace = t;
                why = w;
            }
            None => i += 1,
        }
    }
    Failure { why, trace }
}

/// The moves from `w`: a user frame or a reboot of either party, a poll of a
/// capped party (its retransmission or rule (e) RESYNC), and the delivery of
/// any frame that could still be accepted.
fn moves(w: &World) -> Vec<Move> {
    let mut out = vec![
        Move::Send(0),
        Move::Send(1),
        Move::Reboot(0),
        Move::Reboot(1),
    ];
    for x in 0..2 {
        if w.capped(x) {
            out.push(Move::Poll(x));
        }
    }
    let alive = w.alive();
    for (k, f) in w.net.iter().enumerate() {
        if alive.contains(f) {
            out.push(Move::Deliver(k));
        }
    }
    out
}

/// Start states for the exhaustive part, as legal move sequences in which
/// nothing is delivered: `x` sends until it is capped (and polls its rule (e)
/// RESYNC), or until one entry before its cap, and capped parties reboot.
fn prefixes(m: &dyn Machine, p: ResyncParams, skip: usize) -> Vec<Vec<Move>> {
    let until_capped = |w: &mut World, t: &mut Vec<Move>, x: usize, stop_short: bool| {
        for _ in 0..200 {
            if w.capped(x) {
                break;
            }
            if stop_short {
                let mut probe = w.clone();
                probe.step(m, Move::Send(x));
                if probe.capped(x) {
                    break;
                }
            }
            w.step(m, Move::Send(x));
            t.push(Move::Send(x));
        }
        if w.capped(x) {
            w.step(m, Move::Poll(x));
            t.push(Move::Poll(x));
        }
    };
    let build = |plan: &[(usize, bool, usize)]| {
        let mut w = World::new(p, skip);
        let mut t = Vec::new();
        for &(x, short, boots) in plan {
            until_capped(&mut w, &mut t, x, short);
            for _ in 0..boots {
                w.step(m, Move::Reboot(x));
                t.push(Move::Reboot(x));
            }
        }
        t
    };
    vec![
        Vec::new(),
        build(&[(0, false, 0)]),
        build(&[(1, false, 0)]),
        build(&[(0, true, 0), (1, true, 0)]),
        build(&[(0, false, 0), (1, true, 0)]),
        build(&[(0, false, 0), (1, false, 0)]),
        build(&[(0, false, 3), (1, false, 3)]),
    ]
}

/// Exhaustive breadth-first search from each prefix; each new state is
/// checked at once and from it (R7-02 "Assertions at every state" and
/// "Assertion from every state"). Within one prefix the first failure has a
/// shortest suffix. Returns the states seen.
/// `budget_fails`: whether passing `STATE_BUDGET` fails (a backend under
/// test) or ends the exhaustive part early (a control, which then goes on to
/// the random walks).
fn exhaustive(
    m: &dyn Machine,
    p: ResyncParams,
    skip: usize,
    budget_fails: bool,
) -> Result<usize, Failure> {
    let mut seen = HashSet::new();
    for prefix in prefixes(m, p, skip) {
        let mut start = run(m, p, skip, &prefix);
        // Every message frame of the prefix is lost except the last two of
        // each party (kept for late delivery, R7-29); RESYNCs stay in flight.
        for x in 0..2 {
            let msgs: Vec<Frame> = start
                .net
                .iter()
                .filter(|f| f.from() == x && matches!(f, Frame::Msg { .. }))
                .copied()
                .collect();
            for f in msgs.iter().take(msgs.len().saturating_sub(2)) {
                start.lost.insert(*f);
            }
        }
        if let Some(why) = start.bad.clone() {
            return Err(Failure { why, trace: prefix });
        }
        if seen.insert(start.key()) {
            if let Err(why) = start.live(m) {
                return Err(Failure { why, trace: prefix });
            }
        }
        let mut queue = VecDeque::new();
        queue.push_back((start, prefix.clone()));
        while let Some((w, trace)) = queue.pop_front() {
            if trace.len() >= prefix.len() + DEPTH {
                continue;
            }
            for mv in moves(&w) {
                let mut next = w.clone();
                next.step(m, mv);
                let mut t: Vec<Move> = trace.clone();
                t.push(mv);
                if let Some(why) = next.bad.clone() {
                    return Err(Failure { why, trace: t });
                }
                if next.max_block() > EXHAUSTIVE_BLOCKS {
                    continue;
                }
                if !seen.insert(next.key()) {
                    continue;
                }
                if let Err(why) = next.live(m) {
                    return Err(Failure { why, trace: t });
                }
                if seen.len() > STATE_BUDGET {
                    assert!(
                        !budget_fails,
                        "exhaustive search exceeded {STATE_BUDGET} states"
                    );
                    return Ok(seen.len());
                }
                queue.push_back((next, t));
            }
        }
    }
    Ok(seen.len())
}

/// Seeded random walks with phases: send-heavy, boot-heavy, partitions (no
/// delivery for a phase) and replays of old frames.
fn walks(m: &dyn Machine, p: ResyncParams, skip: usize, seed: u64) -> Result<usize, Failure> {
    let mut seen = HashSet::new();
    let mut rnd = Walk::new(seed);
    for _ in 0..WALKS {
        let mut w = World::new(p, skip);
        let mut trace = Vec::new();
        let (mut ws, mut wb, mut cut) = (500, 50, [false, false]);
        for d in 0..WALK_DEPTH {
            if d % 25 == 0 {
                ws = [50, 300, 600, 900][rnd.below(4) as usize];
                wb = [0, 50, 300, 600][rnd.below(4) as usize];
                cut = [rnd.chance(300), rnd.chance(300)];
            }
            let r = rnd.below(1000);
            let mv = if r < ws {
                Move::Send(rnd.below(2) as usize)
            } else if r < ws + wb {
                Move::Reboot(rnd.below(2) as usize)
            } else if r < ws + wb + 80 {
                Move::Poll(rnd.below(2) as usize)
            } else if !w.net.is_empty() {
                let k = if rnd.chance(500) {
                    rnd.below(w.net.len() as u64) as usize
                } else {
                    w.net.len() - 1 - rnd.below(w.net.len().min(4) as u64) as usize
                };
                if cut[w.net[k].from()] {
                    continue;
                }
                Move::Deliver(k)
            } else {
                continue;
            };
            w.step(m, mv);
            trace.push(mv);
            if let Some(why) = w.bad.clone() {
                return Err(Failure { why, trace });
            }
            if w.max_block() > WALK_BLOCKS {
                break;
            }
            if !seen.insert(w.key()) {
                continue;
            }
            if let Err(why) = w.live(m) {
                return Err(Failure { why, trace });
            }
        }
    }
    Ok(seen.len())
}

/// Both searches against one backend at one headroom. `Ok(states)`.
fn search(m: &dyn Machine, p: ResyncParams, what: &str) -> Result<(usize, usize), Failure> {
    let t = Instant::now();
    let exhaustive_states = exhaustive(m, p, S_SKIP, true)?;
    let walk_states = walks(m, p, S_SKIP, 0x5EED_0000 ^ u64::from(p.headroom_top))?;
    println!(
        "{what}: headroom top {}: {exhaustive_states} distinct states exhaustive ({DEPTH} moves from each start, blocks to {EXHAUSTIVE_BLOCKS}), \
         {walk_states} distinct states in {WALKS} walks to block {WALK_BLOCKS}, {:?}",
        p.headroom_top,
        t.elapsed()
    );
    Ok((exhaustive_states, walk_states))
}

/// The first failure of a control, shortened. Panics if the control passes.
fn control_failure(control: Control, p: ResyncParams) -> Failure {
    let m = Model {
        control: Some(control),
    };
    let found = exhaustive(&m, p, S_SKIP, false)
        .err()
        .or_else(|| walks(&m, p, S_SKIP, 0xC0_4721).err())
        .unwrap_or_else(|| {
            panic!("control {control:?} passed the liveness check: the check is void (R7-02)")
        });
    let short = shorten(&m, p, S_SKIP, found);
    println!(
        "control {control:?}, headroom top {}: violation \"{}\" in {} moves",
        p.headroom_top,
        short.why,
        short.trace.len()
    );
    short
}

/// The shortest failing trace of each control at headroom cap + 2.
pub fn control_traces() -> Vec<Failure> {
    CONTROLS
        .iter()
        .map(|c| control_failure(*c, scaled_value(S_TOP_EXTRA[0])))
        .collect()
}

/// `m3-cap-liveness-exhaustive-small` (R7-02, its specification after the
/// ruling; plan 4.2): the R7-02 search at the scaled constants against the
/// implementation's `cairn_core::resync` functions (through
/// `ResyncParams::scaled`) and the test's chain model, at headroom top cap + 2
/// and cap + 3: no entry seals two plaintexts, I2, I5 and G4 at every state;
/// from every state recovery within 12 rounds and 8 delivered blocks each
/// way. The same harness with the reference model must pass, and with each of
/// the three controls must report a violation (a check that passes a control
/// is void).
pub fn m3_cap_liveness_exhaustive_small() {
    // R7-02: "cap at least 4 and rule (c) distance at least 3 and less than the cap".
    assert!(S_CAP >= 4, "R7-02: cap at least 4");
    assert!((3..S_CAP).contains(&S_STALE), "R7-02: 3 <= stale < cap");
    // The reference model passes, and every control fails.
    for extra in S_TOP_EXTRA {
        let p = scaled_value(extra);
        if let Err(f) = search(&Model { control: None }, p, "reference model") {
            panic!(
                "the reference model fails at headroom {}: {} after {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
        for control in CONTROLS {
            control_failure(control, p);
        }
    }
    // The implementation (Stage E: the backend is `cairn_core::resync`).
    for extra in S_TOP_EXTRA {
        let p = scaled_impl(extra);
        if let Err(f) = search(&Impl, p, "implementation") {
            panic!(
                "liveness or safety violation at headroom top {}: {} after the moves {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Trace replay at the real constants.
// ---------------------------------------------------------------------------

/// The real constants of `ResyncParams`, read from the specification.
fn real_params() -> ResyncParams {
    spec_params()
}

/// §7.5 "Skipped-key window | 64 stored keys per contact" (line 54).
fn real_skip() -> usize {
    number_after("| Skipped-key window | ") as usize
}

/// A released session frame as the model names it.
fn as_model_frame(from: usize, frame: &[u8], what: &str) -> crate::model::Frame {
    let dir = if from == 0 { "i2r" } else { "r2i" };
    match seen(dir, frame) {
        Seen::Resync { j, f } => {
            assert_eq!(
                (f.epoch, f.block, f.ack_epoch),
                (0, j, 0),
                "{what}: RESYNC fields epoch, block, ack_epoch"
            );
            crate::model::Frame::Resync {
                from: from as u8,
                j,
                ack: f.ack_block,
                flag: f.capped,
            }
        }
        Seen::Message { ty, j, i } => {
            assert_eq!(ty, FrameType::Data, "{what}: a user frame is DATA");
            crate::model::Frame::Msg {
                from: from as u8,
                j,
                i: u32::from(i),
            }
        }
        Seen::Unknown => {
            panic!("{what}: party {from} released a frame no entry of its chain opens")
        }
    }
}

/// Two `Session`s and the model beside them.
struct Replay {
    pair: Pair,
    w: World,
    /// Released bytes, aligned with `w.net` (first release order).
    net: Vec<Vec<u8>>,
    sent: u64,
    step: u64,
}

impl Replay {
    fn side(&mut self, x: usize) -> &mut Side {
        if x == 0 {
            &mut self.pair.i
        } else {
            &mut self.pair.r
        }
    }

    fn ms(&self) -> u64 {
        // Two hours per move: every reply the limiter governs is granted
        // (R7-02 "Every reply is granted"; the limiter has its own units).
        (self.step + 1) * 2 * HOUR_S * 1000
    }

    /// Compare a call's result with the model's prediction. `load`: the model's
    /// retransmissions of F may be absent (oracle assumption: whether `load`
    /// of a capped sender releases F is not fixed by plan 1.5).
    fn compare(&mut self, x: usize, got: Released, want: &[Out], load: bool, what: &str) {
        let got: Vec<crate::model::Frame> = got
            .frames
            .iter()
            .map(|f| as_model_frame(x, f, what))
            .collect();
        let want_all: Vec<crate::model::Frame> = want.iter().map(|o| o.frame).collect();
        let want_fresh: Vec<crate::model::Frame> =
            want.iter().filter(|o| o.fresh).map(|o| o.frame).collect();
        if load {
            assert!(
                got == want_all || got == want_fresh,
                "{what}: party {x} released {got:?}, the model {want_all:?}"
            );
        } else {
            assert_eq!(
                got, want_all,
                "{what}: party {x}'s frames against the model"
            );
        }
    }

    fn record(&mut self, x: usize, released: &Released) {
        for f in &released.frames {
            if !self.net.contains(f) {
                self.net.push(f.clone());
            }
        }
        let _ = x;
    }

    fn play(&mut self, mv: Move, what: &str) {
        self.step += 1;
        let ms = self.ms();
        match mv {
            Move::Send(x) => {
                let mut out = Vec::new();
                let taken = self.w.send(&Model { control: None }, x, &mut out);
                self.w.settle();
                self.sent += 1;
                let body = format!("{x}:{}", self.sent).into_bytes();
                let got = self.side(x).send_at(&body, ms);
                if taken {
                    let got = must(got, what);
                    self.record(x, &got);
                    self.compare(x, got, &out, false, what);
                } else {
                    match got {
                        Err(CoreError::Capped) => {}
                        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                        other => {
                            panic!("{what}: the model refuses (capped), the session gave {other:?}")
                        }
                    }
                }
            }
            Move::Reboot(x) => {
                let mut out = Vec::new();
                self.w.reboot(&Model { control: None }, x, &mut out);
                self.w.settle();
                let got = must(self.side(x).reboot(), what);
                self.record(x, &got);
                self.compare(x, got, &out, true, what);
            }
            Move::Poll(x) => {
                if !self.w.capped(x) {
                    // Oracle assumption: `poll` of a sender that is not capped is
                    // not replayed (rule (g)'s block start is a send's).
                    return;
                }
                let mut out = Vec::new();
                self.w.poll(&Model { control: None }, x, &mut out);
                self.w.settle();
                let got = must(self.side(x).poll_at(ms), what);
                self.record(x, &got);
                self.compare(x, got, &out, false, what);
            }
            Move::Deliver(k) => {
                if self.net.is_empty() {
                    return;
                }
                let k = k % self.net.len();
                let f = self.w.net[k];
                let bytes = self.net[k].clone();
                let y = 1 - f.from();
                let mut out = Vec::new();
                let accepted = self.w.deliver(&Model { control: None }, f, &mut out);
                self.w.settle();
                let got = self.side(y).recv_at(&bytes, ms);
                if accepted {
                    let got = must(got, what);
                    self.record(y, &got);
                    self.compare(y, got, &out, false, what);
                } else {
                    match got {
                        Err(CoreError::Reject(FailureId::M03)) => {}
                        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                        other => panic!(
                            "{what}: the model finds no tag for {f:?}, party {y} gave {other:?}"
                        ),
                    }
                }
            }
        }
        assert_eq!(
            self.net.len(),
            self.w.net.len(),
            "{what}: frames on the air"
        );
        if let Some(bad) = &self.w.bad {
            panic!("{what}: the reference model at the real constants: {bad}");
        }
    }
}

/// A replay from two fresh sessions, or from both parties booted at block
/// `cap - 1` with A = 0 (state surgery through the codec, `support::boot_at`;
/// the model is put in the same stored state and rebooted).
fn replay(trace: &[Move], near_cap: bool, what: &str) {
    let mut r = Replay {
        pair: pair(),
        w: World::new(real_params(), real_skip()),
        net: Vec::new(),
        sent: 0,
        step: 0,
    };
    if near_cap {
        let lease = cap() - 1;
        for x in 0..2 {
            {
                let q = &mut r.w.parts[x];
                q.p = lease;
                q.lease = lease;
            }
            let mut out = Vec::new();
            r.w.reboot(&Model { control: None }, x, &mut out);
            r.w.settle();
            let got = must(boot_at(r.side(x), lease, 0), "boot_at");
            r.record(x, &got);
            r.compare(x, got, &out, true, &format!("{what}: boot at {lease}"));
        }
    }
    for (n, mv) in trace.iter().enumerate() {
        r.play(*mv, &format!("{what}, move {n} {mv:?}"));
    }
}

/// Random replay traces: 16 moves each (a user frame, a run of user frames to
/// the end of the block, a reboot, a poll, a delivery of any frame in flight).
/// 16 moves and two block fills on average keep 1,000 traces within a few
/// minutes of session calls in the debug profile (N25).
fn random_trace(rnd: &mut Walk) -> Vec<Move> {
    let mut t = Vec::new();
    while t.len() < 16 {
        let r = rnd.below(100);
        let x = rnd.below(2) as usize;
        if r < 30 {
            t.push(Move::Send(x));
        } else if r < 38 {
            for _ in 0..entries_per_block() {
                t.push(Move::Send(x));
            }
        } else if r < 48 {
            t.push(Move::Reboot(x));
        } else if r < 58 {
            t.push(Move::Poll(x));
        } else {
            t.push(Move::Deliver(rnd.below(64) as usize));
        }
    }
    t
}

/// `m3-cap-liveness-trace-replay` (R7-02 "What it runs against"; plan 4.2):
/// the shortest failing trace of each control and 1,000 seeded random traces,
/// replayed against two `Session`s at the real constants with the reference
/// model at the real constants run beside them: every frame the sessions
/// release equals the model's prediction in type, epoch, block, `ack_epoch`,
/// `ack_block` and flags (and, for a message, its entry index). Half of the
/// random traces start from both parties booted at block 239 (the cap minus
/// one), so the capped paths (rules (e), (f), the retransmission, the
/// release) are reached without 7,680 sends.
pub fn m3_cap_liveness_trace_replay() {
    let real = real_params();
    assert_eq!(real.entries_per_block, entries_per_block());
    for (n, f) in control_traces().iter().enumerate() {
        for near in [false, true] {
            replay(
                &f.trace,
                near,
                &format!("control trace {n} (near cap {near})"),
            );
        }
    }
    let mut rnd = Walk::new(0x7AC3);
    for n in 0..1_000 {
        let t = random_trace(&mut rnd);
        replay(&t, n % 2 == 1, &format!("random trace {n}"));
    }
}

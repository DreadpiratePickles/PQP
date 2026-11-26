//! `c7-cap-liveness-reorder-small`: the M3 liveness search
//! (`m3-cap-liveness-exhaustive-small`, R7-02) with the reorder move that ruling
//! R7-C7 asks it to gain. The M3 search (`m3/liveness.rs`, `m3/model.rs`) is
//! frozen under `ORACLE_m3` and its harness hard-codes the window of line 604
//! as written (w = max(b, r) + 1, in `World::deliver` and `World::alive`), so
//! this is a new bounded search beside it. It reuses, unchanged and read-only,
//! the M3 decision backends (`model::Machine`, `model::Impl`, the reference
//! `model::Model`), the party record (`model::Party`), the frame and move
//! types and the scaled constants of R7-02. What differs from the M3 harness:
//!
//! 1. The window floor is the backend's: the reference reads w = max(b, r + 1)
//!    (R7-C7), the control reads line 604 as written, and the implementation's
//!    floor is read from `cairn_core::resync::WindowTags::build` (each window
//!    is checked to be exactly fresh blocks w ..= min(b + window, 2^19 - 1)
//!    plus k below w, and w must equal max(b, r + 1)).
//! 2. A late RESYNC (its block equal to b) is therefore a move the search
//!    offers (`alive`), and its receipt is checked like any other.
//! 3. The reorder move: besides the in-order recovery of R7-02 ("Assertion
//!    from every state"), every state must also recover through a relay that
//!    holds each RESYNC until the next message frame of the same sender and
//!    delivers it right after that frame (so every RESYNC that is followed by
//!    data of its block is overtaken by it). A RESYNC of a capped sender, which
//!    sends no data, is not held, and in the 12 poll rounds the relay hands
//!    over what it holds at the end of each round.
//!
//! The control (line 604 as written) must fail the search: a check that
//! passes it is void (R7-02). Its shortest failing trace is printed.
//!
//! Scope (oracle review C7O-9): epoch 0 only, and only the pure functions of
//! `cairn_core::resync` and `WindowTags::build`; no `Session` runs here. The
//! harness owns the message entries, so a re-derived erased message key, the
//! commit, the reboot path and rule (g) at the session cannot show in it.
//! Those are the units' (`c7/units.rs`) and `m3-cap-liveness-trace-replay`'s.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::time::Instant;

use cairn_core::resync::{
    DecisionPoint, LastResync, MessageGate, RecvResync, Report, ResyncDecision, ResyncParams,
    ResyncReceipt, ResyncRule, RuleSet, SendResync, SendResyncRam, SendView, WindowHit, WindowTags,
};
use cairn_core::{FailureId, ResyncFields};
use cairn_primitives::SecretBytes;

use crate::model::{
    current, next_entry, Frame, Impl, Machine, Model, Move, Out, Party, World as M3World,
};
use crate::support::*;

// ---------------------------------------------------------------------------
// Scaled constants: R7-02's own choice for the small search (the same values
// as `m3/liveness.rs`), not specification values.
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

/// Search bounds. The depth is one less than the M3 search's 8, because every
/// state is checked twice (in order and through the reordering relay); about
/// 20 seconds per backend and headroom at opt-level 2.
const EXHAUSTIVE_BLOCKS: u32 = 2 * S_CAP;
const DEPTH: usize = 7;
const WALK_BLOCKS: u32 = 5 * S_CAP;
const WALKS: u64 = 600;
const WALK_DEPTH: usize = 400;
const STATE_BUDGET: usize = 3_000_000;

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

/// R7-C7: w = max(b, r + 1).
fn c7_floor(b: u32, rr: &RecvResync) -> u32 {
    b.max(rr.opened + 1)
}

// ---------------------------------------------------------------------------
// Backends: a `model::Machine` and where its window starts.
// ---------------------------------------------------------------------------

pub trait Backend: Machine {
    /// w for a receive chain at `b` with `rr`, or why the window is malformed.
    fn floor(&self, p: &ResyncParams, b: u32, rr: &RecvResync) -> Result<u32, String>;
    /// Whether the harness requires w = max(b, r + 1) (not for the control).
    fn is_c7(&self) -> bool;
}

macro_rules! delegate_machine {
    ($ty:ty, $field:ident) => {
        impl Machine for $ty {
            fn gate(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> MessageGate {
                self.$field.gate(p, v, st)
            }
            fn is_capped(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> bool {
                self.$field.is_capped(p, v, st)
            }
            fn fresh_block(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32> {
                self.$field.fresh_block(p, v, st)
            }
            fn decide(
                &self,
                p: &ResyncParams,
                v: &SendView,
                st: &SendResync,
                ram: &SendResyncRam,
                report: Report,
                owed: RuleSet,
                at: DecisionPoint,
            ) -> ResyncDecision {
                self.$field.decide(p, v, st, ram, report, owed, at)
            }
            fn sealed(&self, st: &SendResync, block: u32, last: LastResync) -> SendResync {
                self.$field.sealed(st, block, last)
            }
            fn message_sealed(&self, st: &SendResync) -> SendResync {
                self.$field.message_sealed(st)
            }
            fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync {
                self.$field.on_peer_ack(st, ack, sending_epoch)
            }
            fn on_resync(
                &self,
                p: &ResyncParams,
                st: &RecvResync,
                chain_epoch: u32,
                b: u32,
                hit: WindowHit,
                fields: &ResyncFields,
            ) -> Result<(RecvResync, ResyncReceipt), FailureId> {
                self.$field.on_resync(p, st, chain_epoch, b, hit, fields)
            }
            fn on_message_frame(&self, st: &RecvResync, frame_block: u32) -> RecvResync {
                self.$field.on_message_frame(st, frame_block)
            }
        }
    };
}

/// The M3 reference model (`model::Model`, no control) with the window of
/// R7-C7, or, as the control, with line 604 as written.
pub struct Reference {
    pub old_window: bool,
    pub m: Model,
}

impl Reference {
    pub fn c7() -> Self {
        Reference {
            old_window: false,
            m: Model { control: None },
        }
    }
    pub fn control() -> Self {
        Reference {
            old_window: true,
            m: Model { control: None },
        }
    }
}

delegate_machine!(Reference, m);

impl Backend for Reference {
    fn floor(&self, _p: &ResyncParams, b: u32, rr: &RecvResync) -> Result<u32, String> {
        Ok(if self.old_window {
            b.max(rr.opened) + 1
        } else {
            c7_floor(b, rr)
        })
    }
    fn is_c7(&self) -> bool {
        !self.old_window
    }
}

/// The implementation: `model::Impl` (`cairn_core::resync`), with its window
/// read from `WindowTags::build` under the epoch-0 `RSK` of `i2r`.
pub struct Implementation {
    pub m: Impl,
    windows: RefCell<HashMap<(u32, u32, u32, u32), Result<u32, String>>>,
    tags: RefCell<HashMap<u32, [u8; 4]>>,
}

impl Implementation {
    pub fn new() -> Self {
        Implementation {
            m: Impl,
            windows: RefCell::new(HashMap::new()),
            tags: RefCell::new(HashMap::new()),
        }
    }

    fn tag(&self, j: u32) -> [u8; 4] {
        *self
            .tags
            .borrow_mut()
            .entry(j)
            .or_insert_with(|| resync_tag("i2r", j))
    }

    fn read_window(&self, p: &ResyncParams, b: u32, rr: &RecvResync) -> Result<u32, String> {
        let w = WindowTags::build(p, &SecretBytes::new(rsk("i2r")), b, rr)
            .map_err(|e| format!("WindowTags::build at b {b}, {rr:?}: {e:?}"))?;
        let top = (b + p.window).min(p.max_block - 1);
        let mut fresh = Vec::new();
        let mut kept = Vec::new();
        for j in 1..=top + 1 {
            for hit in w.lookup(self.tag(j)) {
                match hit {
                    WindowHit::Fresh(h) if h == j => fresh.push(j),
                    WindowHit::Kept(h) if h == j => kept.push(j),
                    other => return Err(format!("tag of block {j} gave {other:?}")),
                }
            }
        }
        let Some(&from) = fresh.first() else {
            return Err(format!("no fresh block at b {b}, {rr:?}"));
        };
        let want_fresh: Vec<u32> = (from..=top).collect();
        let want_kept: Vec<u32> = if rr.kept != 0 && rr.kept < from {
            vec![rr.kept]
        } else {
            vec![]
        };
        if fresh != want_fresh || kept != want_kept || w.len() != fresh.len() + kept.len() {
            return Err(format!(
                "window at b {b}, {rr:?}: fresh {fresh:?}, kept {kept:?}, {} tags",
                w.len()
            ));
        }
        Ok(from)
    }
}

delegate_machine!(Implementation, m);

impl Backend for Implementation {
    fn floor(&self, p: &ResyncParams, b: u32, rr: &RecvResync) -> Result<u32, String> {
        let key = (b, rr.opened, rr.kept, p.window);
        if let Some(got) = self.windows.borrow().get(&key) {
            return got.clone();
        }
        let got = self.read_window(p, b, rr);
        self.windows.borrow_mut().insert(key, got.clone());
        got
    }
    fn is_c7(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// The world: `m3/model.rs`'s `World`, with the window floor of the backend
// (the lines marked C7) and the reordering relay.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct World {
    pub p: ResyncParams,
    pub skip_cap: usize,
    pub parts: [Party; 2],
    pub net: Vec<Frame>,
    pub lost: BTreeSet<Frame>,
    pub bad: Option<String>,
}

impl World {
    pub fn new(p: ResyncParams, skip_cap: usize) -> Self {
        let m3 = M3World::new(p, skip_cap);
        World {
            p,
            skip_cap,
            parts: m3.parts,
            net: Vec::new(),
            lost: BTreeSet::new(),
            bad: None,
        }
    }

    fn fail(&mut self, why: String) {
        if self.bad.is_none() {
            self.bad = Some(why);
        }
    }

    pub fn view(&self, x: usize) -> SendView {
        let q = &self.parts[x];
        SendView {
            epoch: 0,
            block: q.p,
            index: q.used,
            entered: q.entered,
            lease: q.lease,
        }
    }

    pub fn capped(&self, x: usize) -> bool {
        let q = &self.parts[x];
        let (n, i) = next_entry(&self.p, &self.view(x));
        i == 0 && n >= q.a_big + self.p.cap
    }

    pub fn report(&self, x: usize) -> Report {
        Report {
            ack_epoch: 0,
            ack_block: self.parts[x].b,
        }
    }

    fn harness_cap_ann(&self, x: usize) -> bool {
        let q = &self.parts[x];
        q.st.last.is_some() && !q.st.sealed_since && q.st.last.is_some_and(|l| l.capped)
    }

    fn at_announced(&self, x: usize) -> bool {
        let q = &self.parts[x];
        let (n, i) = next_entry(&self.p, &self.view(x));
        i == 0 && q.st.announced != 0 && n == q.st.announced && current(&q.st)
    }

    fn with_capped_bit(&self, x: usize, owed: RuleSet) -> RuleSet {
        if self.capped(x) && !self.harness_cap_ann(x) {
            RuleSet(owed.0 | rules(&[ResyncRule::Capped]).0)
        } else {
            owed
        }
    }

    fn record(&mut self, frame: Frame, fresh: bool, out: &mut Vec<Out>) {
        if !self.net.contains(&frame) {
            self.net.push(frame);
        }
        out.push(Out { frame, fresh });
    }

    fn decide(
        &self,
        m: &dyn Backend,
        x: usize,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision {
        let q = &self.parts[x];
        let owed = self.with_capped_bit(x, owed);
        m.decide(
            &self.p,
            &self.view(x),
            &q.st,
            &ram_for(owed, q.heard),
            self.report(x),
            owed,
            at,
        )
    }

    fn seal(
        &mut self,
        m: &dyn Backend,
        x: usize,
        block: u32,
        flag: bool,
        report: Report,
        out: &mut Vec<Out>,
    ) {
        let y = 1 - x;
        let (a_big, resync_hi, period) = {
            let q = &self.parts[x];
            (q.a_big, q.resync_hi, q.period_sealed)
        };
        if report != self.report(x) {
            self.fail(format!(
                "party {x}: Fresh report {report:?} is not the report"
            ));
        }
        if block <= resync_hi {
            self.fail(format!(
                "I3: party {x} seals RESYNC({block}) at or below {resync_hi}"
            ));
        }
        if block == 0 || block >= self.p.max_block {
            self.fail(format!("G3: party {x} seals RESYNC({block})"));
        }
        if block > a_big + self.p.headroom_top {
            self.fail(format!(
                "I2: party {x} seals RESYNC({block}) with A = {a_big}"
            ));
        }
        let (pb, pr) = (self.parts[y].b, self.parts[y].rr.opened);
        if block <= pb.max(pr) || block > pb + self.p.window {
            self.fail(format!(
                "I2: party {x}'s RESYNC({block}) is outside the peer's window (b {pb}, r {pr})"
            ));
        }
        if !period && block > a_big + self.p.cap {
            self.fail(format!(
                "I5: first RESYNC of a capped period of party {x} at {block}, A = {a_big}"
            ));
        }
        if flag != (block >= a_big + self.p.cap) {
            self.fail(format!(
                "G4: party {x}'s RESYNC({block}) flag {flag} with A = {a_big}"
            ));
        }
        let l = last(block, 0, report.ack_block, flag);
        let st = m.sealed(&self.parts[x].st, block, l);
        if st.announced != block
            || st.last != Some(l)
            || st.sealed_since
            || st.acked != self.parts[x].st.acked
        {
            self.fail(format!("G3: sealed() gave {st:?} for RESYNC({block})"));
        }
        {
            let q = &mut self.parts[x];
            q.st = st;
            q.p = block;
            q.used = 0;
            q.entered = false;
            q.lease = block + 1;
            q.heard = false;
            q.boot_due = false;
            q.g_pending = false;
            q.resync_hi = block;
            q.f_ack = Some(report.ack_block);
        }
        if self.capped(x) {
            self.parts[x].period_sealed = true;
        }
        self.record(
            Frame::Resync {
                from: x as u8,
                j: block,
                ack: report.ack_block,
                flag,
            },
            true,
            out,
        );
    }

    fn retransmit(&mut self, x: usize, out: &mut Vec<Out>) {
        let q = &self.parts[x];
        if let (Some(l), Some(ack)) = (q.st.last, q.f_ack) {
            let frame = Frame::Resync {
                from: x as u8,
                j: q.resync_hi,
                ack,
                flag: l.capped,
            };
            self.record(frame, false, out);
        }
    }

    fn apply(&mut self, m: &dyn Backend, x: usize, d: ResyncDecision, out: &mut Vec<Out>) -> bool {
        match d {
            ResyncDecision::Fresh {
                block,
                capped,
                report,
                ..
            } => {
                self.seal(m, x, block, capped, report, out);
                true
            }
            ResyncDecision::Retransmit => {
                let serves = self.capped(x) || self.at_announced(x);
                self.retransmit(x, out);
                serves
            }
            ResyncDecision::Nothing => false,
        }
    }

    pub fn send(&mut self, m: &dyn Backend, x: usize, out: &mut Vec<Out>) -> bool {
        let v = self.view(x);
        let gate = m.gate(&self.p, &v, &self.parts[x].st);
        let truth = self.capped(x);
        if (gate == MessageGate::Capped) != truth {
            self.fail(format!("G2: party {x} gate {gate:?}, capped {truth}"));
        }
        if gate != MessageGate::Open {
            return false;
        }
        let (n, i) = next_entry(&self.p, &v);
        if i == 0 && !self.at_announced(x) {
            let q = &self.parts[x];
            let mut owed = Vec::new();
            if q.boot_due {
                owed.push(ResyncRule::Boot);
            }
            if !q.heard && n >= 1 {
                owed.push(ResyncRule::QuietBlock);
            }
            if q.is_i && q.lease == 0 && q.resync_hi == 0 && q.msg_hi.is_none() {
                owed.push(ResyncRule::Hello);
            }
            if q.g_pending {
                owed.push(ResyncRule::PeerBehind);
            }
            let d = self.decide(m, x, rules(&owed), DecisionPoint::BlockStart);
            let sealed = matches!(d, ResyncDecision::Fresh { .. });
            if !matches!(d, ResyncDecision::Retransmit) {
                self.apply(m, x, d, out);
            } else {
                self.fail(format!("party {x}: Retransmit at a block start {n}"));
            }
            if !sealed {
                if !owed.is_empty() {
                    self.fail(format!(
                        "party {x}: rules {owed:?} owed at block {n}, nothing sealed"
                    ));
                }
                let q = &mut self.parts[x];
                q.p = n;
                q.used = 0;
                q.lease = n + 1;
                q.heard = false;
                q.g_pending = false;
            }
        }
        let q = &mut self.parts[x];
        q.entered = true;
        let pos = (q.p, q.used);
        if q.msg_hi.is_some_and(|hi| pos <= hi) {
            let hi = q.msg_hi;
            self.fail(format!("R5: party {x} seals message {pos:?} after {hi:?}"));
        }
        let q = &mut self.parts[x];
        q.msg_hi = Some(pos);
        q.used += 1;
        q.st = m.message_sealed(&q.st);
        let frame = Frame::Msg {
            from: x as u8,
            j: pos.0,
            i: pos.1,
        };
        self.record(frame, true, out);
        true
    }

    fn evict(&mut self, y: usize) {
        let cap = self.skip_cap;
        let q = &mut self.parts[y];
        loop {
            let skipped: Vec<(u32, u32)> =
                q.unused.iter().filter(|(j, _)| *j < q.b).copied().collect();
            if skipped.len() <= cap {
                break;
            }
            q.unused.remove(&skipped[0]);
        }
    }

    /// C7: the window floor of `y`'s receive chain, from the backend, checked
    /// against R7-C7 for a backend that claims it.
    fn floor_of(&mut self, m: &dyn Backend, y: usize) -> Option<u32> {
        let (b, rr) = (self.parts[y].b, self.parts[y].rr);
        match m.floor(&self.p, b, &rr) {
            Ok(w) => {
                if m.is_c7() && w != c7_floor(b, &rr) {
                    self.fail(format!(
                        "R7-C7: party {y}'s window starts at {w} at b {b}, r {}; the ruling's w = max(b, r + 1) = {}",
                        rr.opened,
                        c7_floor(b, &rr)
                    ));
                }
                Some(w)
            }
            Err(why) => {
                self.fail(format!("party {y}: {why}"));
                None
            }
        }
    }

    pub fn deliver(&mut self, m: &dyn Backend, f: Frame, out: &mut Vec<Out>) -> bool {
        let y = 1 - f.from();
        let epb = self.p.entries_per_block;
        let mut owed = Vec::new();
        match f {
            Frame::Msg { j, i, .. } => {
                if !self.parts[y].unused.remove(&(j, i)) {
                    return false;
                }
                let q = &mut self.parts[y];
                if j == q.b + 1 {
                    q.b = j;
                    for i in 0..epb {
                        q.unused.insert((j + 1, i));
                    }
                }
                q.heard = true;
                q.accepted += 1;
                q.rr = m.on_message_frame(&q.rr, j);
                self.evict(y);
            }
            Frame::Resync { j, ack, flag, .. } => {
                // C7: the floor is the backend's.
                let Some(floor) = self.floor_of(m, y) else {
                    return true;
                };
                let q = &self.parts[y];
                let top = (q.b + self.p.window).min(self.p.max_block - 1);
                let hit = if j >= floor && j <= top {
                    WindowHit::Fresh(j)
                } else if q.rr.kept != 0 && j == q.rr.kept {
                    WindowHit::Kept(j)
                } else {
                    return false;
                };
                let fields = ResyncFields {
                    epoch: 0,
                    block: j,
                    ack_epoch: 0,
                    ack_block: ack,
                    capped: flag,
                };
                let (rr, receipt) = match m.on_resync(&self.p, &q.rr, 0, q.b, hit, &fields) {
                    Ok(r) => r,
                    Err(e) => {
                        self.fail(format!(
                            "party {y}: on_resync refused an honest RESYNC({j}) at b {}, {:?}: {e:?}",
                            q.b, q.rr
                        ));
                        return true;
                    }
                };
                match (hit, receipt) {
                    (WindowHit::Fresh(_), ResyncReceipt::Accepted { jump_to }) => {
                        let b = self.parts[y].b;
                        let want = (j > b + 1).then_some(j);
                        if jump_to != want {
                            self.fail(format!(
                                "line 605: jump {jump_to:?} for RESYNC({j}) at b {b}"
                            ));
                        }
                        if rr
                            != (RecvResync {
                                opened: j.max(self.parts[y].rr.opened),
                                kept: j,
                            })
                        {
                            self.fail(format!("G1: r, k {rr:?} after RESYNC({j})"));
                        }
                        let q = &mut self.parts[y];
                        q.rr = rr;
                        if j > b + 1 {
                            q.b = j;
                            for jj in [j, j + 1] {
                                for i in 0..epb {
                                    q.unused.insert((jj, i));
                                }
                            }
                        }
                        self.evict(y);
                        let q = &mut self.parts[y];
                        q.heard = true;
                        if ack > q.a_big {
                            q.a_big = ack;
                        }
                        let st = m.on_peer_ack(&q.st, report(ack), 0);
                        q.st = st;
                        if q.st.acked != q.a_big {
                            let got = q.st.acked;
                            let want = q.a_big;
                            self.fail(format!("line 605: A {got}, expected {want}"));
                        }
                        if flag {
                            owed.push(ResyncRule::Reply);
                        }
                        let q = &self.parts[y];
                        let pb = q.p;
                        if ack + self.p.behind <= pb
                            && (q.g_block != Some(pb) || self.at_announced(y))
                        {
                            owed.push(ResyncRule::PeerBehind);
                        }
                    }
                    (WindowHit::Kept(_), ResyncReceipt::ReopenedKept) => {
                        if rr != self.parts[y].rr {
                            self.fail("line 605: a reopened kept RESYNC changed r or k".into());
                        }
                        if flag {
                            owed.push(ResyncRule::Reply);
                        }
                        return self.emit(m, y, owed, out);
                    }
                    (h, r) => {
                        self.fail(format!("on_resync gave {r:?} for {h:?}"));
                        return true;
                    }
                }
            }
        }
        let q = &self.parts[y];
        let l = q.f_ack.unwrap_or(0);
        if q.b >= l + self.p.stale {
            owed.push(ResyncRule::ReportStale);
        }
        if q.boot_due && !self.capped(y) {
            owed.push(ResyncRule::Boot);
        }
        self.emit(m, y, owed, out)
    }

    fn emit(
        &mut self,
        m: &dyn Backend,
        y: usize,
        owed: Vec<ResyncRule>,
        out: &mut Vec<Out>,
    ) -> bool {
        let set = self.with_capped_bit(y, rules(&owed));
        if set.0 == 0 {
            return true;
        }
        let has_g = owed.contains(&ResyncRule::PeerBehind);
        let d = self.decide(m, y, set, DecisionPoint::Reply);
        let served = self.apply(m, y, d, out);
        if has_g {
            let q = &mut self.parts[y];
            if !served {
                q.g_pending = true;
            }
            q.g_block = Some(q.p);
        }
        true
    }

    pub fn poll(&mut self, m: &dyn Backend, x: usize, out: &mut Vec<Out>) {
        let q = &self.parts[x];
        let mut owed = if q.boot_due {
            rules(&[ResyncRule::Boot])
        } else {
            RuleSet(0)
        };
        if q.is_i && q.lease == 0 && q.resync_hi == 0 && q.msg_hi.is_none() {
            owed.0 |= rules(&[ResyncRule::Hello]).0;
        }
        let owed = self.with_capped_bit(x, owed);
        if owed.0 == 0 && !self.capped(x) {
            return;
        }
        let d = self.decide(m, x, owed, DecisionPoint::Poll);
        self.apply(m, x, d, out);
    }

    pub fn reboot(&mut self, m: &dyn Backend, x: usize, out: &mut Vec<Out>) {
        {
            let q = &mut self.parts[x];
            q.p = q.lease;
            q.used = 0;
            q.entered = false;
            q.boot_due = q.lease > 0 || q.st.announced > 0;
            q.heard = false;
            q.g_pending = false;
            q.g_block = None;
        }
        if !self.capped(x) {
            self.parts[x].period_sealed = false;
        }
        let owed = if self.parts[x].boot_due {
            rules(&[ResyncRule::Boot])
        } else {
            RuleSet(0)
        };
        let owed = self.with_capped_bit(x, owed);
        if owed.0 == 0 {
            return;
        }
        let d = self.decide(m, x, owed, DecisionPoint::Load);
        self.apply(m, x, d, out);
    }

    pub fn settle(&mut self) {
        for x in 0..2 {
            if !self.capped(x) {
                self.parts[x].period_sealed = false;
            }
        }
    }

    pub fn key(&self, m: &dyn Backend) -> (Vec<u64>, Vec<u64>, Vec<Frame>) {
        (self.parts[0].key(), self.parts[1].key(), self.alive(m))
    }

    /// C7: a RESYNC is alive from the backend's floor up, or as k.
    pub fn alive(&self, m: &dyn Backend) -> Vec<Frame> {
        let mut out: Vec<Frame> = self
            .net
            .iter()
            .copied()
            .filter(|f| !self.lost.contains(f))
            .filter(|f| {
                let q = &self.parts[1 - f.from()];
                match *f {
                    Frame::Msg { j, i, .. } => j > q.b + 1 || q.unused.contains(&(j, i)),
                    Frame::Resync { j, .. } => {
                        let floor = m.floor(&self.p, q.b, &q.rr).unwrap_or(u32::MAX);
                        j >= floor || j == q.rr.kept
                    }
                }
            })
            .collect();
        out.sort();
        out
    }

    pub fn max_block(&self) -> u32 {
        self.parts[0].p.max(self.parts[1].p)
    }

    pub fn step(&mut self, m: &dyn Backend, mv: Move) {
        let mut out = Vec::new();
        match mv {
            Move::Send(x) => {
                self.send(m, x, &mut out);
            }
            Move::Reboot(x) => self.reboot(m, x, &mut out),
            Move::Deliver(k) => {
                let f = self.net[k];
                self.deliver(m, f, &mut out);
            }
            Move::Poll(x) => self.poll(m, x, &mut out),
        }
        self.settle();
    }

    fn drain(&mut self, m: &dyn Backend, mut q: VecDeque<Frame>) -> Result<(), String> {
        let mut n = 0;
        while let Some(f) = q.pop_front() {
            n += 1;
            if n > 5_000 {
                return Err("reply storm: more than 5,000 deliveries".into());
            }
            let mut out = Vec::new();
            self.deliver(m, f, &mut out);
            self.settle();
            q.extend(out.iter().map(|o| o.frame));
            if let Some(bad) = &self.bad {
                return Err(bad.clone());
            }
        }
        Ok(())
    }

    /// The reordering relay. Each RESYNC is held until the next message frame
    /// of its sender and delivered right after it; a RESYNC of a capped sender
    /// is not held, and `hold = false` frames are handed over as they come.
    fn relay(
        &mut self,
        m: &dyn Backend,
        held: &mut [Vec<Frame>; 2],
        batch: Vec<(Frame, bool)>,
        n: &mut usize,
    ) -> Result<(), String> {
        let mut q: VecDeque<(Frame, bool)> = batch.into();
        loop {
            for (x, h) in held.iter_mut().enumerate() {
                if self.capped(x) && !h.is_empty() {
                    for f in std::mem::take(h).into_iter().rev() {
                        q.push_front((f, false));
                    }
                }
            }
            let Some((f, may_hold)) = q.pop_front() else {
                return Ok(());
            };
            *n += 1;
            if *n > 5_000 {
                return Err("reply storm: more than 5,000 deliveries through the relay".into());
            }
            if may_hold && matches!(f, Frame::Resync { .. }) && !self.capped(f.from()) {
                held[f.from()].push(f);
                continue;
            }
            let mut out = Vec::new();
            self.deliver(m, f, &mut out);
            self.settle();
            if let Some(bad) = &self.bad {
                return Err(bad.clone());
            }
            if matches!(f, Frame::Msg { .. }) {
                for g in std::mem::take(&mut held[f.from()]).into_iter().rev() {
                    q.push_front((g, false));
                }
            }
            q.extend(out.iter().map(|o| (o.frame, true)));
        }
    }

    fn flush(
        &mut self,
        m: &dyn Backend,
        held: &mut [Vec<Frame>; 2],
        n: &mut usize,
    ) -> Result<(), String> {
        while held.iter().any(|h| !h.is_empty()) {
            let mut batch = Vec::new();
            for h in held.iter_mut() {
                batch.extend(std::mem::take(h).into_iter().map(|f| (f, false)));
            }
            self.relay(m, held, batch, n)?;
        }
        Ok(())
    }

    /// R7-02 "Assertion from every state", in order (as `m3/model.rs`), or
    /// through the reordering relay (`swap`).
    pub fn live(&self, m: &dyn Backend, swap: bool) -> Result<(), String> {
        let tag = if swap { "reordered" } else { "in order" };
        let mut w = self.clone();
        let mut held: [Vec<Frame>; 2] = [Vec::new(), Vec::new()];
        let mut n = 0usize;
        let pass = |w: &mut World, held: &mut [Vec<Frame>; 2], batch: Vec<Frame>, n: &mut usize| {
            if swap {
                w.relay(m, held, batch.into_iter().map(|f| (f, true)).collect(), n)
            } else {
                w.drain(m, batch.into())
            }
        };
        let mut quiet = false;
        for _round in 0..12 {
            let mut q = Vec::new();
            for x in 0..2 {
                let mut out = Vec::new();
                w.poll(m, x, &mut out);
                w.settle();
                q.extend(out.iter().map(|o| o.frame));
            }
            if q.is_empty() && !w.capped(0) && !w.capped(1) {
                quiet = true;
                break;
            }
            pass(&mut w, &mut held, q, &mut n).map_err(|e| format!("{tag}: {e}"))?;
            w.flush(m, &mut held, &mut n)
                .map_err(|e| format!("{tag}: {e}"))?;
        }
        if !quiet {
            return Err(format!(
                "{tag}: still capped or in flight after 12 rounds (capped {} {})",
                w.capped(0),
                w.capped(1)
            ));
        }
        let epb = w.p.entries_per_block as usize;
        let mut tail = [0u64; 2];
        for round in 0..8 * epb {
            for x in 0..2 {
                let before = w.parts[1 - x].accepted;
                let mut out = Vec::new();
                w.send(m, x, &mut out);
                w.settle();
                pass(
                    &mut w,
                    &mut held,
                    out.iter().map(|o| o.frame).collect(),
                    &mut n,
                )
                .map_err(|e| format!("{tag}: {e}"))?;
                for _ in 0..4 {
                    let mut q = Vec::new();
                    for z in 0..2 {
                        if w.capped(z) {
                            let mut out = Vec::new();
                            w.poll(m, z, &mut out);
                            w.settle();
                            q.extend(out.iter().map(|o| o.frame));
                        }
                    }
                    if q.is_empty() {
                        break;
                    }
                    pass(&mut w, &mut held, q, &mut n).map_err(|e| format!("{tag}: {e}"))?;
                }
                if round >= 6 * epb {
                    tail[1 - x] += w.parts[1 - x].accepted - before;
                }
            }
        }
        // What the relay still holds waits for a message that the bounded run
        // does not send; hand it over, then let a capped party poll.
        w.flush(m, &mut held, &mut n)
            .map_err(|e| format!("{tag}: {e}"))?;
        for _ in 0..4 {
            let mut q = Vec::new();
            for z in 0..2 {
                if w.capped(z) {
                    let mut out = Vec::new();
                    w.poll(m, z, &mut out);
                    w.settle();
                    q.extend(out.iter().map(|o| o.frame));
                }
            }
            if q.is_empty() {
                break;
            }
            pass(&mut w, &mut held, q, &mut n).map_err(|e| format!("{tag}: {e}"))?;
            w.flush(m, &mut held, &mut n)
                .map_err(|e| format!("{tag}: {e}"))?;
        }
        if let Some(bad) = &w.bad {
            return Err(format!("{tag}: {bad}"));
        }
        if w.capped(0) || w.capped(1) {
            return Err(format!("{tag}: capped after 8 blocks of delivered traffic"));
        }
        if tail[0] == 0 || tail[1] == 0 {
            return Err(format!(
                "{tag}: a direction is dead: accepted in the last 2 blocks {tail:?}"
            ));
        }
        Ok(())
    }

    /// Both liveness checks.
    pub fn live_both(&self, m: &dyn Backend) -> Result<(), String> {
        self.live(m, false)?;
        self.live(m, true)
    }
}

// ---------------------------------------------------------------------------
// The search (the structure of `m3/liveness.rs`).
// ---------------------------------------------------------------------------

/// splitmix64; not a vector.
struct Walk(u64);

impl Walk {
    fn new(seed: u64) -> Self {
        Walk(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn chance(&mut self, per_mille: u64) -> bool {
        self.below(1000) < per_mille
    }
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub why: String,
    pub trace: Vec<Move>,
}

fn run(m: &dyn Backend, p: ResyncParams, trace: &[Move]) -> World {
    let mut w = World::new(p, S_SKIP);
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

fn fails(m: &dyn Backend, p: ResyncParams, trace: &[Move]) -> Option<String> {
    let w = run(m, p, trace);
    if let Some(bad) = w.bad.clone() {
        return Some(bad);
    }
    w.live_both(m).err()
}

fn shorten(m: &dyn Backend, p: ResyncParams, f: Failure) -> Failure {
    let mut trace = f.trace;
    let mut why = f.why;
    let mut i = 0;
    while i < trace.len() {
        let mut t = trace.clone();
        t.remove(i);
        match fails(m, p, &t) {
            Some(w) => {
                trace = t;
                why = w;
            }
            None => i += 1,
        }
    }
    Failure { why, trace }
}

/// The moves of `m3/liveness.rs`: a send or a reboot of either party, a poll
/// of a capped party, the delivery of any frame still alive, in any order
/// (with the C7 window, a RESYNC overtaken by its block is alive).
fn moves(w: &World, m: &dyn Backend) -> Vec<Move> {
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
    let alive = w.alive(m);
    for (k, f) in w.net.iter().enumerate() {
        if alive.contains(f) {
            out.push(Move::Deliver(k));
        }
    }
    out
}

fn latest_resync(w: &World, m: &dyn Backend, x: usize) -> Option<usize> {
    let alive = w.alive(m);
    w.net
        .iter()
        .enumerate()
        .rev()
        .find(|(_, f)| f.from() == x && matches!(f, Frame::Resync { .. }) && alive.contains(f))
        .map(|(k, _)| k)
}

#[derive(Clone, Copy)]
enum Plan {
    Cap(usize, bool, usize),
    Release(usize),
    /// `x` sends `n` messages and its frames are delivered to the peer with
    /// every RESYNC after the message frame that follows it.
    Swapped(usize, usize),
}

/// Start states: those of `m3/liveness.rs`, plus states reached through
/// overtaken RESYNCs.
fn prefixes(m: &dyn Backend, p: ResyncParams) -> Vec<Vec<Move>> {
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
    let build = |plan: &[Plan]| {
        let mut w = World::new(p, S_SKIP);
        let mut t = Vec::new();
        for step in plan {
            match *step {
                Plan::Cap(x, short, boots) => {
                    until_capped(&mut w, &mut t, x, short);
                    for _ in 0..boots {
                        w.step(m, Move::Reboot(x));
                        t.push(Move::Reboot(x));
                    }
                }
                Plan::Release(x) => {
                    for from in [x, 1 - x] {
                        if let Some(k) = latest_resync(&w, m, from) {
                            w.step(m, Move::Deliver(k));
                            t.push(Move::Deliver(k));
                        }
                    }
                }
                Plan::Swapped(x, n) => {
                    for _ in 0..n {
                        let start = w.net.len();
                        w.step(m, Move::Send(x));
                        t.push(Move::Send(x));
                        let new: Vec<usize> = (start..w.net.len()).collect();
                        let (mut res, mut msg): (Vec<usize>, Vec<usize>) = new
                            .into_iter()
                            .partition(|k| matches!(w.net[*k], Frame::Resync { .. }));
                        msg.append(&mut res);
                        for k in msg {
                            w.step(m, Move::Deliver(k));
                            t.push(Move::Deliver(k));
                        }
                    }
                }
            }
        }
        t
    };
    use Plan::{Cap, Release, Swapped};
    let epb = p.entries_per_block as usize;
    vec![
        Vec::new(),
        build(&[Cap(0, false, 0)]),
        build(&[Cap(1, false, 0)]),
        build(&[Cap(0, true, 0), Cap(1, true, 0)]),
        build(&[Cap(0, false, 0), Cap(1, false, 0)]),
        build(&[Cap(0, false, 3), Cap(1, false, 3)]),
        build(&[Cap(0, false, 0), Release(0)]),
        build(&[Cap(0, false, 0), Release(0), Cap(0, false, 0)]),
        // Overtaken RESYNCs: I's hello and rule (b) RESYNCs, then R's.
        build(&[Swapped(0, 2 * epb + 1)]),
        build(&[Swapped(0, 2 * epb + 1), Swapped(1, 2 * epb + 1)]),
        build(&[Swapped(1, 3 * epb), Cap(0, true, 0)]),
        build(&[Swapped(0, epb + 1), Cap(1, false, 0)]),
    ]
}

fn exhaustive(m: &dyn Backend, p: ResyncParams, budget_fails: bool) -> Result<usize, Failure> {
    let mut seen: HashMap<_, usize> = HashMap::new();
    for prefix in prefixes(m, p) {
        let mut start = run(m, p, &prefix);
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
        match seen.get(&start.key(m)) {
            Some(&0) => continue,
            Some(_) => {}
            None => {
                if let Err(why) = start.live_both(m) {
                    return Err(Failure { why, trace: prefix });
                }
            }
        }
        seen.insert(start.key(m), 0);
        let mut queue = VecDeque::new();
        queue.push_back((start, prefix.clone()));
        while let Some((w, trace)) = queue.pop_front() {
            if trace.len() >= prefix.len() + DEPTH {
                continue;
            }
            for mv in moves(&w, m) {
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
                let d = t.len() - prefix.len();
                let key = next.key(m);
                match seen.get(&key) {
                    Some(&e) if e <= d => continue,
                    Some(_) => {}
                    None => {
                        if let Err(why) = next.live_both(m) {
                            return Err(Failure { why, trace: t });
                        }
                    }
                }
                seen.insert(key, d);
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

/// Coverage of the walks: distinct states; walks with a capped party, a
/// release, a delivered overtaken RESYNC (its block equal to the receiver's b
/// when it was accepted), and a release by an overtaken RESYNC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub states: usize,
    pub capped: u64,
    pub released: u64,
    pub late_accepted: u64,
    pub released_by_late: u64,
}

/// Seeded random walks with phases (send-heavy, boot-heavy, cut directions,
/// and a reorder phase in which a sender's RESYNC is delivered after the
/// message frame that followed it).
fn walks(m: &dyn Backend, p: ResyncParams, seed: u64) -> Result<Coverage, Failure> {
    let mut seen = HashSet::new();
    let mut cov = Coverage::default();
    let mut rnd = Walk::new(seed);
    for _ in 0..WALKS {
        let mut w = World::new(p, S_SKIP);
        let mut trace = Vec::new();
        let mut was_capped = [false, false];
        let (mut c_any, mut c_rel, mut c_late, mut c_rel_late) = (false, false, false, false);
        let (mut ws, mut wb, mut cut, mut swap) = (500, 50, [false, false], false);
        for d in 0..WALK_DEPTH {
            if d % 25 == 0 {
                ws = [50, 300, 600, 900][rnd.below(4) as usize];
                wb = [0, 50, 300, 600][rnd.below(4) as usize];
                cut = [rnd.chance(300), rnd.chance(300)];
                swap = rnd.chance(500);
            }
            let r = rnd.below(1000);
            let mv = if r < ws {
                Move::Send(rnd.below(2) as usize)
            } else if r < ws + wb {
                Move::Reboot(rnd.below(2) as usize)
            } else if r < ws + wb + 80 {
                Move::Poll(rnd.below(2) as usize)
            } else if !w.net.is_empty() {
                let alive = w.alive(m);
                let mut k = if rnd.chance(500) {
                    rnd.below(w.net.len() as u64) as usize
                } else {
                    w.net.len() - 1 - rnd.below(w.net.len().min(4) as u64) as usize
                };
                if swap {
                    // The reorder move: a RESYNC whose sender released a
                    // message frame after it waits for that frame.
                    if let Frame::Resync { from, .. } = w.net[k] {
                        if let Some(later) = (k + 1..w.net.len()).find(|&n| {
                            matches!(w.net[n], Frame::Msg { from: f, .. } if f == from)
                                && alive.contains(&w.net[n])
                        }) {
                            k = later;
                        }
                    }
                }
                if cut[w.net[k].from()] {
                    continue;
                }
                Move::Deliver(k)
            } else {
                continue;
            };
            let late_before = if let Move::Deliver(k) = mv {
                match w.net[k] {
                    Frame::Resync { from, j, .. } => {
                        let q = &w.parts[1 - usize::from(from)];
                        j == q.b && j > q.rr.opened
                    }
                    _ => false,
                }
            } else {
                false
            };
            let capped_before = [w.capped(0), w.capped(1)];
            w.step(m, mv);
            trace.push(mv);
            if let Some(why) = w.bad.clone() {
                return Err(Failure { why, trace });
            }
            if late_before {
                c_late = true;
                if (0..2).any(|x| capped_before[x] && !w.capped(x)) {
                    c_rel_late = true;
                }
            }
            for (x, was) in was_capped.iter_mut().enumerate() {
                let now = w.capped(x);
                c_any |= now;
                c_rel |= *was && !now;
                *was = now;
            }
            if w.max_block() > WALK_BLOCKS {
                break;
            }
            if !seen.insert(w.key(m)) {
                continue;
            }
            if let Err(why) = w.live_both(m) {
                return Err(Failure { why, trace });
            }
        }
        cov.capped += u64::from(c_any);
        cov.released += u64::from(c_rel);
        cov.late_accepted += u64::from(c_late);
        cov.released_by_late += u64::from(c_rel_late);
    }
    cov.states = seen.len();
    Ok(cov)
}

/// Floors, about half of what the reference reaches with these seeds, so a
/// backend or harness change whose search no longer reaches capped periods,
/// releases and overtaken RESYNCs fails instead of passing a search that never
/// looked. Measured at oracle time (opt-level 2, depth 7, 600 walks), headroom
/// tops 7 and 8: 625,069 exhaustive states each; walks 47,403 and 46,418
/// states, 600 capped, 599 and 597 released, 223 and 199 with an overtaken
/// RESYNC accepted, 78 and 77 released by one.
const FLOORS: Coverage = Coverage {
    states: 23_000,
    capped: 300,
    released: 290,
    late_accepted: 95,
    released_by_late: 35,
};
const EXHAUSTIVE_FLOOR: usize = 312_000;

fn assert_floors(what: &str, exhaustive_states: usize, c: &Coverage) {
    assert!(
        exhaustive_states >= EXHAUSTIVE_FLOOR,
        "{what}: coverage floor: {exhaustive_states} exhaustive states < {EXHAUSTIVE_FLOOR}"
    );
    let checks = [
        ("distinct states", c.states as u64, FLOORS.states as u64),
        ("walks with a capped party", c.capped, FLOORS.capped),
        ("walks with a release", c.released, FLOORS.released),
        (
            "walks with an overtaken RESYNC accepted",
            c.late_accepted,
            FLOORS.late_accepted,
        ),
        (
            "walks with a release by an overtaken RESYNC",
            c.released_by_late,
            FLOORS.released_by_late,
        ),
    ];
    for (name, got, floor) in checks {
        assert!(
            got >= floor,
            "{what}: coverage floor: {name} {got} < {floor} ({c:?})"
        );
    }
}

fn search(m: &dyn Backend, p: ResyncParams, what: &str) -> Result<(usize, Coverage), Failure> {
    let t = Instant::now();
    let states = exhaustive(m, p, true)?;
    let cov = walks(m, p, 0xC7_5EED ^ u64::from(p.headroom_top))?;
    println!(
        "{what}: headroom top {}: {states} distinct states exhaustive ({DEPTH} moves from each start, blocks to {EXHAUSTIVE_BLOCKS}), \
         {WALKS} walks to block {WALK_BLOCKS}: {cov:?}, {:?}",
        p.headroom_top,
        t.elapsed()
    );
    assert_floors(what, states, &cov);
    Ok((states, cov))
}

/// Unit `c7-cap-liveness-reorder-small` (R7-C7 "The M3 liveness search gains
/// a reorder move"; R7-02 for the rest). At the scaled constants and both
/// headroom tops: the reference model with the C7 window passes the search
/// (in-order and reordered recovery from every state, every safety check of
/// the M3 harness at every state); the control, line 604 as written, fails it;
/// the implementation (`cairn_core::resync`, its window read from
/// `WindowTags::build`) passes it.
pub fn c7_cap_liveness_reorder_small() {
    assert!(S_CAP >= 4, "R7-02: cap at least 4");
    assert!((3..S_CAP).contains(&S_STALE), "R7-02: 3 <= stale < cap");
    for extra in S_TOP_EXTRA {
        let p = scaled_value(extra);
        if let Err(f) = search(&Reference::c7(), p, "reference model, C7 window") {
            panic!(
                "the reference model fails at headroom {}: {} after {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
        let control = Reference::control();
        let found = exhaustive(&control, p, false)
            .err()
            .or_else(|| walks(&control, p, 0xC7_0C7).err())
            .unwrap_or_else(|| {
                panic!("the control (line 604 as written) passed the reorder search: the check is void")
            });
        let short = shorten(&control, p, found);
        println!(
            "control (line 604 as written), headroom top {}: violation \"{}\" in {} moves: {:?}",
            p.headroom_top,
            short.why,
            short.trace.len(),
            short.trace
        );
        assert!(
            run(&control, p, &short.trace).live(&control, false).is_ok(),
            "the control's shortest trace fails only through the reorder move: {}",
            short.why
        );
    }
    for extra in S_TOP_EXTRA {
        let p = scaled_impl(extra);
        let imp = Implementation::new();
        if let Err(f) = search(&imp, p, "implementation") {
            panic!(
                "liveness or safety violation at headroom top {}: {} after the moves {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
    }
}

//! The M3 reference model and the two-party harness (plan 2026-11-21, 4.2,
//! "a reference model `conformance/tests/m3/model.rs` (positions only, no
//! keys, written by the oracle author from G1 to G14)").
//!
//! Two parts:
//!
//! - [`Machine`]: the pure §7.6 decision functions of plan 1.6.1. [`Impl`]
//!   calls `cairn_core::resync::*` (the implementation under test); [`Model`]
//!   is this file's own reading of rulings G1 to G14 (revision 7, Part 3),
//!   with the three controls of R7-02 ("Controls, required to fail") as
//!   optional mutations.
//! - [`World`]: two parties, each with one sending and one receive chain of
//!   epoch 0, playing the session's role (plan 1.7 steps of send and receive)
//!   over a [`Machine`]. The chain model (look-ahead of two blocks, skipped
//!   keys with oldest-first eviction, §7.5) and every invariant check are the
//!   harness's own, never the machine's.
//!
//! Oracle assumptions (progress.md, "liveness harness"):
//! - The harness hands `decide` each owed rule both as a `RuleSet` bit and in
//!   the matching `SendResyncRam` field (`support::ram_for`).
//! - Rule (e) is owed (the `Capped` bit) whenever the sender is capped and no
//!   capped announcement exists (G7 item 1), at every decision point.
//! - A deferred boot RESYNC (G8) is owed in the emission commit of the call in
//!   which the sender stops being capped; rule (g) acts at the next block start
//!   of a user send (or at once, as a retransmission, at (a, 0) with F current,
//!   G6 item 2); `poll` serves rule (e), the capped retransmission and a due
//!   boot RESYNC only.
//! - After sealing RESYNC(a) the chain stands at block a, not entered, with
//!   `send_lease = a + 1` (the first of `support::announced_start`'s forms).
#![allow(dead_code)]

use std::collections::{BTreeSet, VecDeque};

use cairn_core::resync::{
    self, DecisionPoint, LastResync, MessageGate, RecvResync, Report, ResyncDecision, ResyncParams,
    ResyncReceipt, ResyncRule, RuleSet, SendResync, SendView, WindowHit,
};
use cairn_core::{FailureId, ResyncFields};

use crate::support::{has, last, ram_for, rules};

// ---------------------------------------------------------------------------
// The decision backend.
// ---------------------------------------------------------------------------

/// The pure functions of plan 1.6.1 the session composes.
pub trait Machine {
    fn gate(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> MessageGate;
    fn is_capped(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> bool;
    fn fresh_block(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32>;
    #[allow(clippy::too_many_arguments)]
    fn decide(
        &self,
        p: &ResyncParams,
        v: &SendView,
        st: &SendResync,
        ram: &cairn_core::resync::SendResyncRam,
        report: Report,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision;
    fn sealed(&self, st: &SendResync, block: u32, last: LastResync) -> SendResync;
    fn message_sealed(&self, st: &SendResync) -> SendResync;
    fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync;
    fn on_resync(
        &self,
        p: &ResyncParams,
        st: &RecvResync,
        chain_epoch: u32,
        b: u32,
        hit: WindowHit,
        fields: &ResyncFields,
    ) -> Result<(RecvResync, ResyncReceipt), FailureId>;
    fn on_message_frame(&self, st: &RecvResync, frame_block: u32) -> RecvResync;
}

/// The implementation under test: `cairn_core::resync`.
pub struct Impl;

impl Machine for Impl {
    fn gate(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> MessageGate {
        resync::gate(p, v, st)
    }
    fn is_capped(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> bool {
        resync::is_capped(p, v, st)
    }
    fn fresh_block(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32> {
        resync::fresh_block(p, v, st)
    }
    fn decide(
        &self,
        p: &ResyncParams,
        v: &SendView,
        st: &SendResync,
        ram: &cairn_core::resync::SendResyncRam,
        report: Report,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision {
        resync::decide(p, v, st, ram, report, owed, at)
    }
    fn sealed(&self, st: &SendResync, block: u32, last: LastResync) -> SendResync {
        resync::sealed(st, block, last)
    }
    fn message_sealed(&self, st: &SendResync) -> SendResync {
        resync::message_sealed(st)
    }
    fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync {
        resync::on_peer_ack(st, ack, sending_epoch)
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
        resync::on_resync(p, st, chain_epoch, b, hit, fields)
    }
    fn on_message_frame(&self, st: &RecvResync, frame_block: u32) -> RecvResync {
        resync::on_message_frame(st, frame_block)
    }
}

/// The three controls of R7-02, each a rule set that must lose liveness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// (1) A boot RESYNC sealed in the headroom (draft 1, R7-02 counter-execution).
    BootInHeadroom,
    /// (2) The reply rule of line 606 as frozen (R7-03 "Check of the objection").
    FrozenReply,
    /// (3) The kept entry dropped by any message frame (R7-29, line 604 as frozen).
    KeptDroppedByAnyFrame,
}

pub const CONTROLS: [Control; 3] = [
    Control::BootInHeadroom,
    Control::FrozenReply,
    Control::KeptDroppedByAnyFrame,
];

/// The reference model of G1 to G14, optionally with one control applied.
pub struct Model {
    pub control: Option<Control>,
}

/// The next message entry `(n, i)` of a sending chain (G2: "after a boot the
/// next message entry is (send_lease, 0)").
pub fn next_entry(p: &ResyncParams, v: &SendView) -> (u32, u32) {
    if !v.entered {
        (v.block, 0)
    } else if v.index >= p.entries_per_block {
        (v.block + 1, 0)
    } else {
        (v.block, v.index)
    }
}

/// G1 derived: F is current (F stored and m = 0).
pub fn current(st: &SendResync) -> bool {
    st.last.is_some() && !st.sealed_since
}

/// G1 derived: capped announcement (F current and flagged).
pub fn capped_announcement(st: &SendResync) -> bool {
    current(st) && st.last.is_some_and(|l| l.capped)
}

/// G1 derived: news (no F, or the report differs from F.ack).
pub fn news(st: &SendResync, report: Report) -> bool {
    match st.last {
        None => true,
        Some(l) => (l.ack_epoch, l.ack_block) != (report.ack_epoch, report.ack_block),
    }
}

impl Model {
    fn fresh(
        &self,
        p: &ResyncParams,
        v: &SendView,
        st: &SendResync,
        report: Report,
        owed: RuleSet,
    ) -> ResyncDecision {
        match self.fresh_block(p, v, st) {
            Some(block) => ResyncDecision::Fresh {
                block,
                capped: block >= st.acked + p.cap,
                report,
                rules: owed,
            },
            None if current(st) => ResyncDecision::Retransmit,
            None => ResyncDecision::Nothing,
        }
    }
}

impl Machine for Model {
    fn gate(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> MessageGate {
        let (n, _) = next_entry(p, v);
        if n >= p.max_block {
            MessageGate::Spent
        } else if self.is_capped(p, v, st) {
            MessageGate::Capped
        } else {
            MessageGate::Open
        }
    }

    /// G2.
    fn is_capped(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> bool {
        let (n, i) = next_entry(p, v);
        i == 0 && n >= st.acked + p.cap
    }

    /// G5, G3.
    fn fresh_block(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32> {
        let (n, i) = next_entry(p, v);
        let block = if i > 0 {
            n + 1
        } else if st.announced != 0 && n == st.announced && current(st) {
            n + 1
        } else if n == 0 {
            1
        } else {
            n
        };
        (block < p.max_block && block > st.announced).then_some(block)
    }

    /// G6 to G9.
    fn decide(
        &self,
        p: &ResyncParams,
        v: &SendView,
        st: &SendResync,
        _ram: &cairn_core::resync::SendResyncRam,
        report: Report,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision {
        let (n, i) = next_entry(p, v);
        let mut owed = owed;
        if i == 0 && n == 0 {
            // G6 item 1: rule (b) is not evaluated at block 0 of a chain.
            owed.0 &= !rules(&[ResyncRule::QuietBlock]).0;
        }
        let capped = self.is_capped(p, v, st);
        if capped {
            if !capped_announcement(st) {
                // G7 item 1, rule (e).
                let owed = RuleSet(owed.0 | rules(&[ResyncRule::Capped]).0);
                return self.fresh(p, v, st, report, owed);
            }
            let room = self
                .fresh_block(p, v, st)
                .is_some_and(|j| j <= st.acked + p.headroom_top);
            let c_or_f = has(owed, ResyncRule::ReportStale) || has(owed, ResyncRule::Reply);
            if c_or_f && news(st, report) && room {
                return self.fresh(p, v, st, report, owed);
            }
            if self.control == Some(Control::BootInHeadroom) && has(owed, ResyncRule::Boot) && room
            {
                return self.fresh(p, v, st, report, owed);
            }
            // G7 item 3: F byte-identical.
            return if owed.0 != 0 || at == DecisionPoint::Poll {
                ResyncDecision::Retransmit
            } else {
                ResyncDecision::Nothing
            };
        }
        if owed.0 == 0 {
            return ResyncDecision::Nothing;
        }
        let only_g = owed.0 == rules(&[ResyncRule::PeerBehind]).0;
        let reply_only = owed.0 & !rules(&[ResyncRule::Reply, ResyncRule::PeerBehind]).0 == 0
            && has(owed, ResyncRule::Reply);
        if reply_only {
            // G9 (or line 606 as frozen, control 2).
            let retransmit = match self.control {
                Some(Control::FrozenReply) => {
                    st.last.is_some_and(|l| report.ack_block <= l.ack_block)
                }
                _ => {
                    current(st)
                        && st.last.is_some_and(|l| {
                            (l.ack_epoch, l.ack_block) == (report.ack_epoch, report.ack_block)
                                && !l.capped
                        })
                }
            };
            return if retransmit {
                ResyncDecision::Retransmit
            } else {
                self.fresh(p, v, st, report, owed)
            };
        }
        if only_g {
            // G6 item 2.
            let at_announced = i == 0 && st.announced != 0 && n == st.announced && current(st);
            if at_announced {
                return ResyncDecision::Retransmit;
            }
            if at != DecisionPoint::BlockStart {
                return ResyncDecision::Nothing;
            }
        }
        self.fresh(p, v, st, report, owed)
    }

    /// G3 fields.
    fn sealed(&self, st: &SendResync, block: u32, last: LastResync) -> SendResync {
        SendResync {
            announced: block,
            last: Some(last),
            sealed_since: false,
            acked: st.acked,
        }
    }

    fn message_sealed(&self, st: &SendResync) -> SendResync {
        SendResync {
            sealed_since: true,
            ..st.clone()
        }
    }

    /// Line 605, A test.
    fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync {
        let mut out = st.clone();
        if ack.ack_epoch == sending_epoch && ack.ack_block > st.acked {
            out.acked = ack.ack_block;
        }
        out
    }

    /// R7-08, line 605, G1 (r, k).
    fn on_resync(
        &self,
        p: &ResyncParams,
        st: &RecvResync,
        chain_epoch: u32,
        b: u32,
        hit: WindowHit,
        fields: &ResyncFields,
    ) -> Result<(RecvResync, ResyncReceipt), FailureId> {
        let block = match hit {
            WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
        };
        if fields.epoch != chain_epoch || fields.block != block || fields.block >= p.max_block {
            return Err(FailureId::M07);
        }
        match hit {
            WindowHit::Kept(_) => Ok((*st, ResyncReceipt::ReopenedKept)),
            WindowHit::Fresh(j) => Ok((
                RecvResync {
                    opened: st.opened.max(j),
                    kept: j,
                },
                ResyncReceipt::Accepted {
                    jump_to: (j > b + 1).then_some(j),
                },
            )),
        }
    }

    /// G12 (R7-29), or line 604 as frozen (control 3).
    fn on_message_frame(&self, st: &RecvResync, frame_block: u32) -> RecvResync {
        let drop = st.kept != 0
            && (frame_block >= st.kept || self.control == Some(Control::KeptDroppedByAnyFrame));
        RecvResync {
            opened: st.opened,
            kept: if drop { 0 } else { st.kept },
        }
    }
}

// ---------------------------------------------------------------------------
// The harness: two parties, one epoch, positions only.
// ---------------------------------------------------------------------------

/// A frame on the air, identified by what the model needs: its sender, its
/// entry and, for a RESYNC, its plaintext (epoch 0 throughout).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Frame {
    Msg {
        from: u8,
        j: u32,
        i: u32,
    },
    Resync {
        from: u8,
        j: u32,
        ack: u32,
        flag: bool,
    },
}

impl Frame {
    pub fn from(&self) -> usize {
        match *self {
            Frame::Msg { from, .. } | Frame::Resync { from, .. } => usize::from(from),
        }
    }
}

/// A frame a call released, and whether it is a fresh seal or F again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Out {
    pub frame: Frame,
    pub fresh: bool,
}

/// One party. Sending-chain fields are those of G1 plus the chain position;
/// receive-chain fields are b, the unused entries (blocks b and b + 1 and the
/// skipped keys) and r, k.
#[derive(Clone, Debug)]
pub struct Party {
    pub me: u8,
    pub is_i: bool,
    // Sending chain.
    pub p: u32,
    pub used: u32,
    pub entered: bool,
    pub lease: u32,
    pub st: SendResync,
    // RAM (G1 "Not stored").
    pub boot_due: bool,
    pub heard: bool,
    pub g_pending: bool,
    pub g_block: Option<u32>,
    // The harness's own record, never the machine's: A, the highest RESYNC
    // block and message entry sealed, F's report, the capped period.
    pub a_big: u32,
    pub resync_hi: u32,
    pub msg_hi: Option<(u32, u32)>,
    pub f_ack: Option<u32>,
    pub period_sealed: bool,
    // Receive chain.
    pub b: u32,
    pub unused: BTreeSet<(u32, u32)>,
    pub rr: RecvResync,
    pub accepted: u64,
}

impl Party {
    fn new(me: u8, is_i: bool, epb: u32) -> Self {
        let mut unused = BTreeSet::new();
        for j in 0..2 {
            for i in 0..epb {
                unused.insert((j, i));
            }
        }
        Party {
            me,
            is_i,
            p: 0,
            used: 0,
            entered: false,
            lease: 0,
            st: SendResync {
                announced: 0,
                last: None,
                sealed_since: false,
                acked: 0,
            },
            boot_due: false,
            heard: false,
            g_pending: false,
            g_block: None,
            a_big: 0,
            resync_hi: 0,
            msg_hi: None,
            f_ack: None,
            period_sealed: false,
            b: 0,
            unused,
            rr: RecvResync::default(),
            accepted: 0,
        }
    }

    /// The state that matters for a search (stored fields and RAM flags).
    pub fn key(&self) -> Vec<u64> {
        let mut k = vec![
            u64::from(self.p),
            u64::from(self.used),
            u64::from(self.entered),
            u64::from(self.lease),
            u64::from(self.st.announced),
            u64::from(self.st.sealed_since),
            u64::from(self.st.acked),
            self.st.last.map_or(u64::MAX, |l| {
                (u64::from(l.ack_block) << 1) | u64::from(l.capped)
            }),
            u64::from(self.boot_due),
            u64::from(self.heard),
            u64::from(self.g_pending),
            self.g_block.map_or(u64::MAX, u64::from),
            u64::from(self.b),
            u64::from(self.rr.opened),
            u64::from(self.rr.kept),
        ];
        k.extend(
            self.unused
                .iter()
                .map(|(j, i)| (u64::from(*j) << 32) | u64::from(*i)),
        );
        k
    }
}

/// Two parties and everything they have put on the air.
#[derive(Clone, Debug)]
pub struct World {
    pub p: ResyncParams,
    pub skip_cap: usize,
    pub parts: [Party; 2],
    /// Every frame released so far, in order of first release.
    pub net: Vec<Frame>,
    /// Frames a search treats as lost for good (never offered for delivery).
    pub lost: BTreeSet<Frame>,
    pub bad: Option<String>,
}

impl World {
    /// Two fresh parties; party 0 is I (rule (d)), party 1 is R.
    pub fn new(p: ResyncParams, skip_cap: usize) -> Self {
        World {
            p,
            skip_cap,
            parts: [
                Party::new(0, true, p.entries_per_block),
                Party::new(1, false, p.entries_per_block),
            ],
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

    /// G2, from the harness's own A (never the machine's answer).
    pub fn capped(&self, x: usize) -> bool {
        let q = &self.parts[x];
        let (n, i) = next_entry(&self.p, &self.view(x));
        i == 0 && n >= q.a_big + self.p.cap
    }

    /// The report (G1): epoch 0 and this party's b.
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
        m: &dyn Machine,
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

    /// G3, with the invariant checks I2, I3, I5 and G4.
    fn seal(
        &mut self,
        m: &dyn Machine,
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
        // A RESYNC at a block in which a message was sealed would make the next
        // message reuse an entry; `send` catches that (R5).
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
            // No `g_block` here (M3 erratum of 2026-11-23): G6 item 1 leaves
            // rule (g) out of what a seal satisfies, and G1's field is "the
            // block for which rule (g) has already acted"; `emit` sets it.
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

    /// Apply a decision. Returns true when it served rule (g) (a fresh
    /// RESYNC, or F while capped or at (a, 0) with F current).
    fn apply(&mut self, m: &dyn Machine, x: usize, d: ResyncDecision, out: &mut Vec<Out>) -> bool {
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

    /// A user message (plan 1.7, send steps 3 to 6). `false`: refused
    /// (`Err(Capped)` or `Err(Reject(M10))` at session level), nothing changed.
    pub fn send(&mut self, m: &dyn Machine, x: usize, out: &mut Vec<Out>) -> bool {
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

    /// Delivery of `f` to its addressee (plan 1.7 receive steps 1 to 12).
    /// `false`: no tag (M-03), nothing changed.
    pub fn deliver(&mut self, m: &dyn Machine, f: Frame, out: &mut Vec<Out>) -> bool {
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
                let q = &self.parts[y];
                let top = (q.b + self.p.window).min(self.p.max_block - 1);
                // R7-C7 (adjusted 2026-11-26, owner's grant of 2026-11-22): the
                // window starts at w = max(b, r + 1), so a RESYNC overtaken by a
                // message of its own block (j = b) is still fresh.
                let hit = if j >= q.b.max(q.rr.opened + 1) && j <= top {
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
                            "party {y}: on_resync refused an honest RESYNC({j}): {e:?}"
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
                        let st = m.on_peer_ack(&q.st, crate::support::report(ack), 0);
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
                        // Only rule (f) (G13 last sentence).
                        return self.emit(m, y, owed, out);
                    }
                    (h, r) => {
                        self.fail(format!("on_resync gave {r:?} for {h:?}"));
                        return true;
                    }
                }
            }
        }
        // Rule (c) (G10): b of the acknowledged chain at least L + stale.
        let q = &self.parts[y];
        let l = q.f_ack.unwrap_or(0);
        if q.b >= l + self.p.stale {
            owed.push(ResyncRule::ReportStale);
        }
        // G8: a deferred boot RESYNC is due once the sender is not capped.
        if q.boot_due && !self.capped(y) {
            owed.push(ResyncRule::Boot);
        }
        self.emit(m, y, owed, out)
    }

    /// The emission commit (plan 1.7 receive step 12).
    fn emit(
        &mut self,
        m: &dyn Machine,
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
            // Rule (g) has acted for this block, served or not (line 602:
            // at most once per block; M3 erratum of 2026-11-23).
            let q = &mut self.parts[y];
            if !served {
                q.g_pending = true;
            }
            q.g_block = Some(q.p);
        }
        true
    }

    /// `Session::poll`: rule (e), the capped retransmission, a due boot RESYNC.
    pub fn poll(&mut self, m: &dyn Machine, x: usize, out: &mut Vec<Out>) {
        let q = &self.parts[x];
        let mut owed = if q.boot_due {
            rules(&[ResyncRule::Boot])
        } else {
            RuleSet(0)
        };
        // G1: rule (d) is due while I's epoch-0 chain has sealed nothing;
        // §6.4 sends the hello at Done, before any user frame, so `poll`
        // seals it too (decisions.md 2026-11-23, M3 item 5).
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

    /// Power loss and `Session::load` (G1 RAM rebuilt, G8).
    pub fn reboot(&mut self, m: &dyn Machine, x: usize, out: &mut Vec<Out>) {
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

    /// Clear the capped-period marks of parties that are not capped (I5).
    pub fn settle(&mut self) {
        for x in 0..2 {
            if !self.capped(x) {
                self.parts[x].period_sealed = false;
            }
        }
    }

    /// Search key: both parties and the frames still deliverable.
    pub fn key(&self) -> (Vec<u64>, Vec<u64>, Vec<Frame>) {
        (self.parts[0].key(), self.parts[1].key(), self.alive())
    }

    /// Frames that some delivery could still make the addressee accept: a
    /// message whose entry is held or lies beyond the look-ahead, a RESYNC in
    /// or above the window or equal to k (entries are only consumed and the
    /// floor only rises, so every other frame is dead for good).
    pub fn alive(&self) -> Vec<Frame> {
        let mut out: Vec<Frame> = self
            .net
            .iter()
            .copied()
            .filter(|f| !self.lost.contains(f))
            .filter(|f| {
                let q = &self.parts[1 - f.from()];
                match *f {
                    Frame::Msg { j, i, .. } => j > q.b + 1 || q.unused.contains(&(j, i)),
                    // R7-C7: alive from w = max(b, r + 1) up, or as k.
                    Frame::Resync { j, .. } => j >= q.b.max(q.rr.opened + 1) || j == q.rr.kept,
                }
            })
            .collect();
        out.sort();
        out
    }

    pub fn max_block(&self) -> u32 {
        self.parts[0].p.max(self.parts[1].p)
    }
}

/// A move of the search and of the replay.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    Send(usize),
    Reboot(usize),
    /// Deliver `World::net[k]`.
    Deliver(usize),
    Poll(usize),
}

impl World {
    /// Apply one move; the frames it released.
    pub fn step(&mut self, m: &dyn Machine, mv: Move) -> Vec<Out> {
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
        out
    }

    /// Deliver `q` and everything it causes, in order. `Err` on a storm.
    fn drain(&mut self, m: &dyn Machine, mut q: VecDeque<Frame>) -> Result<(), String> {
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

    /// R7-02 "Assertion from every state": deliver in rounds every frame the
    /// two parties emit (the capped ones retransmitting F); within 12 rounds
    /// neither is capped and nothing is in flight; then 8 blocks of user
    /// frames each way, all delivered; neither capped at the end and each has
    /// accepted frames of the other in the last 2 blocks.
    pub fn live(&self, m: &dyn Machine) -> Result<(), String> {
        let mut w = self.clone();
        let mut quiet = false;
        for _round in 0..12 {
            let mut q = VecDeque::new();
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
            w.drain(m, q)?;
        }
        if !quiet {
            return Err(format!(
                "still capped or in flight after 12 rounds (capped {} {})",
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
                w.drain(m, out.iter().map(|o| o.frame).collect())?;
                for _ in 0..4 {
                    let mut q = VecDeque::new();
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
                    w.drain(m, q)?;
                }
                if round >= 6 * epb {
                    tail[1 - x] += w.parts[1 - x].accepted - before;
                }
            }
        }
        if let Some(bad) = &w.bad {
            return Err(bad.clone());
        }
        if w.capped(0) || w.capped(1) {
            return Err("capped after 8 blocks of delivered traffic".into());
        }
        if tail[0] == 0 || tail[1] == 0 {
            return Err(format!(
                "a direction is dead: accepted in the last 2 blocks {tail:?}"
            ));
        }
        Ok(())
    }
}

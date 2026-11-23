//! `m3-cap-liveness-across-step` (plan 2026-11-21, 4.3 "Moved from M3";
//! R7-02 "A third unit for the step" and the specification of
//! `m3-cap-liveness-exhaustive-small`; rulings G1 to G14, R7-05, R7-07).
//!
//! Adapted from `conformance/tests/m3/model.rs` and
//! `conformance/tests/m3/liveness.rs`, which cannot be included as they
//! stand: they name `crate::support` and `crate::model`, and the M4b crate
//! has `crate::m3s` instead (and their world has one epoch). Copied
//! unchanged in substance: the decision backend ([`Machine`], [`Impl`], the
//! reference [`Model`] of G1 to G14 with the three controls of R7-02), the
//! scaled constants, the search (exhaustive part from start states, seeded
//! walks with phases, coverage floors), every assertion at every state (no
//! entry seals two plaintexts, I2, I3, I5, G2, G3, G4, R5) and the assertion
//! from every state (recovery within 12 rounds, then 8 blocks each way,
//! neither capped, both directions alive). Added for the step:
//!
//! - A `Propose` move: I (the turn holder at epoch 0, line 701) seals its
//!   next message as the DATA_RK proposing epoch 1 (if the send is taken),
//!   computes the epoch-1 chains (an ahead receive chain with its own window,
//!   R7-05, G12) and from then on repeats the DATA_RK in every message frame
//!   (line 727). It is a move of the exhaustive part at every state and of
//!   every walk at a random point, and some start states make it first.
//! - R accepts the first DATA_RK it opens (line 737): its sending chain is
//!   replaced by the epoch-1 chain at (0, 0) with the resync state
//!   `Machine::chain_replaced` gives (the implementation's
//!   `resync::chain_replaced`; G14: A = 0, no a, no F, m = 0), its boot
//!   RESYNC of the old chain is no longer due (G8), and it computes I's
//!   epoch-1 receive chain (ahead, with a window). A repeat of the DATA_RK
//!   under epoch 0 is delivered with no change (line 744).
//! - I switches at the first frame it accepts under epoch 1, a message or a
//!   fresh RESYNC opened through the ahead chain's window (line 749, G13:
//!   the switch before the A test).
//! - Receive chains per R7-07: the current chain is the newest epoch in
//!   which a frame was accepted; when a frame of a newer epoch is accepted,
//!   the old current chain becomes retained (no window, r and k erased, G14)
//!   and is erased with the retention count (scaled, below). The report is
//!   (current epoch, its b) (G1); L of rule (c) is F's `ack_block` only when
//!   F reports the current epoch (G1, G10); rule (g) applies with
//!   `ack_block` 0 when the RESYNC reports an epoch below the sending epoch
//!   (G11); A rises only for a report of the sending epoch (line 605).
//! - One more assertion from every state: if the proposal was made, the step
//!   completes (R accepted, I switched) within the same recovery and traffic.
//! - One more control (required to fail): A kept across the switch (plan
//!   4.3 mutation 16).

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::time::Instant;

use cairn_core::resync::{
    self, DecisionPoint, LastResync, MessageGate, RecvResync, Report, ResyncDecision, ResyncParams,
    ResyncReceipt, ResyncRule, RuleSet, SendResync, SendResyncRam, SendView, WindowHit,
};
use cairn_core::{FailureId, ResyncFields};

use crate::m3s::{behind, has, last, max_block, must, ram_for, rules};

// ---------------------------------------------------------------------------
// Scaled constants (R7-02 "Constants"): the ruling's own choice for the small
// search, not specification values.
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
/// R7-07 item 3: the retained chain is erased with the 64th frame accepted in
/// the current epoch. Scaled here to 4, as R7-02 scales the skipped-key cap
/// of 64 to 4 (open-point ruling of this oracle: R7-02 names no retention
/// constant).
const S_RETAIN: u32 = 4;

/// Search bounds. M3's exhaustive part (`conformance/tests/m3/liveness.rs`:
/// depth 8 from each of 11 start states, blocks to 2 x cap) and walks (600
/// to 5 x cap), resized for this unit: depth 7 from each of 21 start states
/// (M3's 11 and 10 around the step; the proposal adds a move at every state)
/// and 1,500 walks (controller's ruling on the Stage C review of
/// `oracle/m4b`, 2026-11-23). The depth-8 search is the separate unit
/// [`m3_cap_liveness_across_step_depth8`], outside the default gate; Stage E
/// runs it once and records its result as evidence.
const EXHAUSTIVE_BLOCKS: u32 = 2 * S_CAP;
const DEPTH: usize = 7;
/// The depth of [`m3_cap_liveness_across_step_depth8`], and its state budget.
const DEPTH_8: usize = 8;
const STATE_BUDGET_8: usize = 40_000_000;
const WALK_BLOCKS: u32 = 5 * S_CAP;
const WALKS: u64 = 1_500;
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

// ---------------------------------------------------------------------------
// The decision backend (from `conformance/tests/m3/model.rs`, plus G14's
// `chain_replaced`).
// ---------------------------------------------------------------------------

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
        ram: &SendResyncRam,
        report: Report,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision;
    fn sealed(&self, st: &SendResync, block: u32, last: LastResync) -> SendResync;
    fn message_sealed(&self, st: &SendResync) -> SendResync;
    fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync;
    /// G14: the resync state of a chain that replaces `old`.
    fn chain_replaced(&self, old: &SendResync) -> SendResync;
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
        ram: &SendResyncRam,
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
    fn chain_replaced(&self, _old: &SendResync) -> SendResync {
        resync::chain_replaced()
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

/// The three controls of R7-02 and one for the step, each required to fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// (1) A boot RESYNC sealed in the headroom.
    BootInHeadroom,
    /// (2) The reply rule of line 606 as frozen.
    FrozenReply,
    /// (3) The kept entry dropped by any message frame.
    KeptDroppedByAnyFrame,
    /// (4) A of the old chain kept in the new one (G14; plan 4.3 mutation 16).
    KeepAckedAtSwitch,
}

pub const CONTROLS: [Control; 4] = [
    Control::BootInHeadroom,
    Control::FrozenReply,
    Control::KeptDroppedByAnyFrame,
    Control::KeepAckedAtSwitch,
];

/// The reference model of G1 to G14 (M3's), optionally with one control.
pub struct Model {
    pub control: Option<Control>,
}

/// G2: after a boot the next message entry is (send_lease, 0).
pub fn next_entry(p: &ResyncParams, v: &SendView) -> (u32, u32) {
    if !v.entered {
        (v.block, 0)
    } else if v.index >= p.entries_per_block {
        (v.block + 1, 0)
    } else {
        (v.block, v.index)
    }
}

/// G1 derived: F is current.
pub fn current(st: &SendResync) -> bool {
    st.last.is_some() && !st.sealed_since
}

pub fn capped_announcement(st: &SendResync) -> bool {
    current(st) && st.last.is_some_and(|l| l.capped)
}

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

    fn is_capped(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> bool {
        let (n, i) = next_entry(p, v);
        i == 0 && n >= st.acked + p.cap
    }

    fn fresh_block(&self, p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32> {
        let (n, i) = next_entry(p, v);
        let block = if i > 0 || (st.announced != 0 && n == st.announced && current(st)) {
            n + 1
        } else if n == 0 {
            1
        } else {
            n
        };
        (block < p.max_block && block > st.announced).then_some(block)
    }

    fn decide(
        &self,
        p: &ResyncParams,
        v: &SendView,
        st: &SendResync,
        _ram: &SendResyncRam,
        report: Report,
        owed: RuleSet,
        at: DecisionPoint,
    ) -> ResyncDecision {
        let (n, i) = next_entry(p, v);
        let mut owed = owed;
        if i == 0 && n == 0 {
            owed.0 &= !rules(&[ResyncRule::QuietBlock]).0;
        }
        if self.is_capped(p, v, st) {
            if !capped_announcement(st) {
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

    fn on_peer_ack(&self, st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync {
        let mut out = st.clone();
        if ack.ack_epoch == sending_epoch && ack.ack_block > st.acked {
            out.acked = ack.ack_block;
        }
        out
    }

    fn chain_replaced(&self, old: &SendResync) -> SendResync {
        SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: if self.control == Some(Control::KeepAckedAtSwitch) {
                old.acked
            } else {
                0
            },
        }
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
// The harness: two parties, epochs 0 and 1, positions only.
// ---------------------------------------------------------------------------

/// A frame on the air: sender, epoch of the chain that sealed it, entry, and
/// for a RESYNC its plaintext; `rk` marks a DATA_RK.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Frame {
    Msg {
        from: u8,
        e: u8,
        j: u32,
        i: u32,
        rk: bool,
    },
    Resync {
        from: u8,
        e: u8,
        j: u32,
        ack_e: u8,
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Out {
    pub frame: Frame,
    pub fresh: bool,
}

/// One sending chain: G1's fields, its position, and the harness's own
/// record (A, the highest RESYNC and message entry sealed, F's report, the
/// capped period), all of which go with the chain (G14).
#[derive(Clone, Debug)]
pub struct SendM {
    pub e: u32,
    pub p: u32,
    pub used: u32,
    pub entered: bool,
    pub lease: u32,
    pub st: SendResync,
    pub a_big: u32,
    pub resync_hi: u32,
    pub msg_hi: Option<(u32, u32)>,
    pub f_ack: Option<(u32, u32)>,
    pub period_sealed: bool,
}

impl SendM {
    fn new(e: u32, st: SendResync) -> Self {
        SendM {
            e,
            p: 0,
            used: 0,
            entered: false,
            lease: 0,
            st,
            a_big: 0,
            resync_hi: 0,
            msg_hi: None,
            f_ack: None,
            period_sealed: false,
        }
    }
}

fn st0() -> SendResync {
    SendResync {
        announced: 0,
        last: None,
        sealed_since: false,
        acked: 0,
    }
}

/// One receive chain: b, the unused entries (blocks b and b + 1 and the
/// skipped rows), and r, k while it is live (current or ahead).
#[derive(Clone, Debug)]
pub struct RecvM {
    pub b: u32,
    pub unused: BTreeSet<(u32, u32)>,
    pub rr: RecvResync,
    pub live: bool,
}

impl RecvM {
    fn new(epb: u32) -> Self {
        let mut unused = BTreeSet::new();
        for j in 0..2 {
            for i in 0..epb {
                unused.insert((j, i));
            }
        }
        RecvM {
            b: 0,
            unused,
            rr: RecvResync::default(),
            live: true,
        }
    }
}

/// The ratchet of the one step (§9.2): I is Turn at 0, then Proposing, then
/// Wait at 1 (`Switched`); R is Wait at 0, then Turn at 1 (`Accepted`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Turn0,
    Wait0,
    Proposing,
    Accepted,
    Switched,
}

#[derive(Clone, Debug)]
pub struct Party {
    pub is_i: bool,
    pub send: SendM,
    pub phase: Phase,
    // RAM (G1 "Not stored").
    pub boot_due: bool,
    pub heard: bool,
    pub g_pending: bool,
    pub g_block: Option<u32>,
    /// Receive chains of the peer's direction, by epoch.
    pub rc: [Option<RecvM>; 2],
    /// The current receive epoch (R7-07 item 1).
    pub cur: u32,
    /// Frames accepted in the current epoch (R7-07 item 3).
    pub count: u32,
    pub accepted: u64,
}

impl Party {
    fn new(is_i: bool, epb: u32) -> Self {
        Party {
            is_i,
            send: SendM::new(0, st0()),
            phase: if is_i { Phase::Turn0 } else { Phase::Wait0 },
            boot_due: false,
            heard: false,
            g_pending: false,
            g_block: None,
            rc: [Some(RecvM::new(epb)), None],
            cur: 0,
            count: 0,
            accepted: 0,
        }
    }

    pub fn key(&self) -> Vec<u64> {
        let s = &self.send;
        let mut k = vec![
            u64::from(s.e),
            u64::from(s.p),
            u64::from(s.used),
            u64::from(s.entered),
            u64::from(s.lease),
            u64::from(s.st.announced),
            u64::from(s.st.sealed_since),
            u64::from(s.st.acked),
            s.st.last.map_or(u64::MAX, |l| {
                (u64::from(l.ack_epoch) << 40) | (u64::from(l.ack_block) << 1) | u64::from(l.capped)
            }),
            self.phase as u64,
            u64::from(self.boot_due),
            u64::from(self.heard),
            u64::from(self.g_pending),
            self.g_block.map_or(u64::MAX, u64::from),
            u64::from(self.cur),
            u64::from(self.count.min(S_RETAIN)),
        ];
        for c in &self.rc {
            match c {
                None => k.push(u64::MAX - 1),
                Some(c) => {
                    k.push(u64::from(c.live));
                    k.push(u64::from(c.b));
                    k.push(u64::from(c.rr.opened));
                    k.push(u64::from(c.rr.kept));
                    k.push(c.unused.len() as u64);
                    k.extend(
                        c.unused
                            .iter()
                            .map(|(j, i)| (u64::from(*j) << 32) | u64::from(*i)),
                    );
                }
            }
        }
        k
    }
}

/// What one walk reached in the step (for the coverage floors).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepSeen {
    pub accepted: bool,
    pub switched: bool,
    pub released_by_replacement: bool,
    pub retention_ended: bool,
    pub resync_under_1: bool,
}

#[derive(Clone, Debug)]
pub struct World {
    pub p: ResyncParams,
    pub skip_cap: usize,
    pub parts: [Party; 2],
    pub net: Vec<Frame>,
    pub lost: BTreeSet<Frame>,
    pub bad: Option<String>,
    pub seen: StepSeen,
}

impl World {
    pub fn new(p: ResyncParams, skip_cap: usize) -> Self {
        World {
            p,
            skip_cap,
            parts: [
                Party::new(true, p.entries_per_block),
                Party::new(false, p.entries_per_block),
            ],
            net: Vec::new(),
            lost: BTreeSet::new(),
            bad: None,
            seen: StepSeen::default(),
        }
    }

    fn fail(&mut self, why: String) {
        if self.bad.is_none() {
            self.bad = Some(why);
        }
    }

    pub fn proposed(&self) -> bool {
        self.parts[0].phase != Phase::Turn0
    }

    pub fn view(&self, x: usize) -> SendView {
        let s = &self.parts[x].send;
        SendView {
            epoch: s.e,
            block: s.p,
            index: s.used,
            entered: s.entered,
            lease: s.lease,
        }
    }

    /// G2, from the harness's own A of the current sending chain.
    pub fn capped(&self, x: usize) -> bool {
        let s = &self.parts[x].send;
        let (n, i) = next_entry(&self.p, &self.view(x));
        i == 0 && n >= s.a_big + self.p.cap
    }

    /// The report (G1): the current receive epoch and its b.
    pub fn report(&self, x: usize) -> Report {
        let q = &self.parts[x];
        Report {
            ack_epoch: q.cur,
            ack_block: q.rc[q.cur as usize].as_ref().map_or(0, |c| c.b),
        }
    }

    fn harness_cap_ann(&self, x: usize) -> bool {
        let st = &self.parts[x].send.st;
        st.last.is_some() && !st.sealed_since && st.last.is_some_and(|l| l.capped)
    }

    fn at_announced(&self, x: usize) -> bool {
        let st = &self.parts[x].send.st;
        let (n, i) = next_entry(&self.p, &self.view(x));
        i == 0 && st.announced != 0 && n == st.announced && current(st)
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
            &q.send.st,
            &ram_for(owed, q.heard),
            self.report(x),
            owed,
            at,
        )
    }

    /// Rule (d) is due while I's chain of epoch 0 has sealed nothing (G1).
    fn hello_due(&self, x: usize) -> bool {
        let q = &self.parts[x];
        q.is_i
            && q.send.e == 0
            && q.send.lease == 0
            && q.send.resync_hi == 0
            && q.send.msg_hi.is_none()
    }

    /// G3 with the checks I2, I3, I5 and G4.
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
        let (e, a_big, resync_hi, period) = {
            let s = &self.parts[x].send;
            (s.e, s.a_big, s.resync_hi, s.period_sealed)
        };
        if report != self.report(x) {
            self.fail(format!(
                "party {x}: Fresh report {report:?} is not the report"
            ));
        }
        if block <= resync_hi {
            self.fail(format!(
                "I3: party {x} seals RESYNC({block}) at or below {resync_hi} in epoch {e}"
            ));
        }
        if block == 0 || block >= self.p.max_block {
            self.fail(format!("G3: party {x} seals RESYNC({block})"));
        }
        if block > a_big + self.p.headroom_top {
            self.fail(format!(
                "I2: party {x} seals RESYNC({block}) with A = {a_big} in epoch {e}"
            ));
        }
        match self.parts[y].rc[e as usize].as_ref() {
            Some(c) if c.live => {
                let (pb, pr) = (c.b, c.rr.opened);
                if block <= pb.max(pr) || block > pb + self.p.window {
                    self.fail(format!(
                        "I2: party {x}'s RESYNC({block}) of epoch {e} is outside the peer's window (b {pb}, r {pr})"
                    ));
                }
            }
            _ => self.fail(format!(
                "I2, G12: party {x} seals a RESYNC of epoch {e}, for which the peer holds no live chain"
            )),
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
        let l = last(block, report.ack_epoch, report.ack_block, flag);
        let st = m.sealed(&self.parts[x].send.st, block, l);
        if st.announced != block
            || st.last != Some(l)
            || st.sealed_since
            || st.acked != self.parts[x].send.st.acked
        {
            self.fail(format!("G3: sealed() gave {st:?} for RESYNC({block})"));
        }
        {
            let q = &mut self.parts[x];
            q.send.st = st;
            q.send.p = block;
            q.send.used = 0;
            q.send.entered = false;
            q.send.lease = block + 1;
            q.send.resync_hi = block;
            q.send.f_ack = Some((report.ack_epoch, report.ack_block));
            q.heard = false;
            q.boot_due = false;
            q.g_pending = false;
            // No `g_block` here (M3 erratum of 2026-11-23): G6 item 1 leaves
            // rule (g) out of what a seal satisfies, and G1's field is "the
            // block for which rule (g) has already acted"; `emit` sets it.
        }
        if self.capped(x) {
            self.parts[x].send.period_sealed = true;
        }
        if e == 1 {
            self.seen.resync_under_1 = true;
        }
        self.record(
            Frame::Resync {
                from: x as u8,
                e: e as u8,
                j: block,
                ack_e: report.ack_epoch as u8,
                ack: report.ack_block,
                flag,
            },
            true,
            out,
        );
    }

    fn retransmit(&mut self, x: usize, out: &mut Vec<Out>) {
        let s = &self.parts[x].send;
        if let (Some(l), Some((ack_e, ack))) = (s.st.last, s.f_ack) {
            let frame = Frame::Resync {
                from: x as u8,
                e: s.e as u8,
                j: s.resync_hi,
                ack_e: ack_e as u8,
                ack,
                flag: l.capped,
            };
            self.record(frame, false, out);
        }
    }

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

    /// The sending chain of `x` replaced by its epoch-1 chain (G14, G8).
    fn replace_chain(&mut self, m: &dyn Machine, x: usize) {
        let was_capped = self.capped(x);
        let old = self.parts[x].send.st.clone();
        let st = m.chain_replaced(&old);
        let q = &mut self.parts[x];
        q.send = SendM::new(1, st);
        q.boot_due = false;
        q.g_pending = false;
        q.g_block = None;
        if was_capped {
            self.seen.released_by_replacement = true;
        }
    }

    /// The §9.2 effect at `y` of a frame accepted under epoch `e`.
    fn ratchet_effect(&mut self, m: &dyn Machine, y: usize, e: usize, rk: bool) {
        let phase = self.parts[y].phase;
        if phase == Phase::Wait0 && e == 0 && rk {
            // Line 737: R accepts the proposal; its sending chain is replaced.
            self.parts[y].phase = Phase::Accepted;
            self.replace_chain(m, y);
            self.parts[y].rc[1] = Some(RecvM::new(self.p.entries_per_block));
            self.seen.accepted = true;
        } else if phase == Phase::Proposing && e == 1 {
            // Line 749: the proposer switches at its first frame under c + 1.
            self.parts[y].phase = Phase::Switched;
            self.replace_chain(m, y);
            self.seen.switched = true;
        }
    }

    /// R7-07 items 2 and 3 for a frame accepted at `y` under epoch `e`.
    fn accept_epoch(&mut self, y: usize, e: usize) {
        let q = &mut self.parts[y];
        if e as u32 > q.cur {
            if let Some(c) = q.rc[q.cur as usize].as_mut() {
                c.live = false;
                c.rr = RecvResync::default();
            }
            q.cur = e as u32;
            q.count = 0;
        }
        if e as u32 == q.cur {
            q.count += 1;
            if q.count == S_RETAIN && q.cur >= 1 && q.rc[q.cur as usize - 1].take().is_some() {
                self.seen.retention_ended = true;
            }
        }
    }

    /// A user message (`propose`: the Turn/SEND that makes the proposal).
    pub fn send_msg(
        &mut self,
        m: &dyn Machine,
        x: usize,
        propose: bool,
        out: &mut Vec<Out>,
    ) -> bool {
        if propose && (x != 0 || self.parts[0].phase != Phase::Turn0) {
            return false;
        }
        let v = self.view(x);
        let gate = m.gate(&self.p, &v, &self.parts[x].send.st);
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
            if self.hello_due(x) {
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
                q.send.p = n;
                q.send.used = 0;
                q.send.lease = n + 1;
                q.heard = false;
                q.g_pending = false;
            }
        }
        let rk = propose || self.parts[x].phase == Phase::Proposing;
        let q = &mut self.parts[x];
        q.send.entered = true;
        let pos = (q.send.p, q.send.used);
        if q.send.msg_hi.is_some_and(|hi| pos <= hi) {
            let hi = q.send.msg_hi;
            let e = q.send.e;
            self.fail(format!(
                "R5: party {x} seals message {pos:?} after {hi:?} in epoch {e}"
            ));
        }
        let q = &mut self.parts[x];
        q.send.msg_hi = Some(pos);
        q.send.used += 1;
        q.send.st = m.message_sealed(&q.send.st);
        let e = q.send.e as u8;
        if propose {
            // §9.2 line 742: the epoch-1 chains are computed in the proposal's commit.
            q.phase = Phase::Proposing;
            q.rc[1] = Some(RecvM::new(self.p.entries_per_block));
        }
        self.record(
            Frame::Msg {
                from: x as u8,
                e,
                j: pos.0,
                i: pos.1,
                rk,
            },
            true,
            out,
        );
        true
    }

    /// §7.5 with R7-07: the skipped rows of every chain and the stored entries
    /// of the retained chain count toward the cap; the lowest counter of the
    /// oldest epoch goes first.
    fn evict(&mut self, y: usize) {
        let cap = self.skip_cap;
        let q = &mut self.parts[y];
        loop {
            let mut counted: Vec<(usize, (u32, u32))> = Vec::new();
            for (e, c) in q.rc.iter().enumerate() {
                if let Some(c) = c {
                    for &(j, i) in &c.unused {
                        if j < c.b || (!c.live && j == c.b) {
                            counted.push((e, (j, i)));
                        }
                    }
                }
            }
            if counted.len() <= cap {
                break;
            }
            let (e, entry) = counted[0];
            q.rc[e].as_mut().unwrap().unused.remove(&entry);
        }
    }

    /// Delivery of `f` (plan 1.7 receive steps). `false`: no tag (M-03).
    pub fn deliver(&mut self, m: &dyn Machine, f: Frame, out: &mut Vec<Out>) -> bool {
        let y = 1 - f.from();
        let epb = self.p.entries_per_block;
        let mut owed = Vec::new();
        match f {
            Frame::Msg { e, j, i, rk, .. } => {
                let eu = usize::from(e);
                let Some(c) = self.parts[y].rc[eu].as_mut() else {
                    return false;
                };
                if !c.unused.remove(&(j, i)) {
                    return false;
                }
                if j == c.b + 1 {
                    c.b = j;
                    for i in 0..epb {
                        c.unused.insert((j + 1, i));
                    }
                }
                if c.live {
                    c.rr = m.on_message_frame(&c.rr, j);
                }
                self.ratchet_effect(m, y, eu, rk);
                self.accept_epoch(y, eu);
                let q = &mut self.parts[y];
                q.heard = true;
                q.accepted += 1;
                self.evict(y);
            }
            Frame::Resync {
                e,
                j,
                ack_e,
                ack,
                flag,
                ..
            } => {
                let eu = usize::from(e);
                let (b, rr) = match self.parts[y].rc[eu].as_ref() {
                    Some(c) if c.live => (c.b, c.rr),
                    _ => return false,
                };
                let top = (b + self.p.window).min(self.p.max_block - 1);
                let hit = if j > b.max(rr.opened) && j <= top {
                    WindowHit::Fresh(j)
                } else if rr.kept != 0 && j == rr.kept {
                    WindowHit::Kept(j)
                } else {
                    return false;
                };
                let fields = ResyncFields {
                    epoch: u32::from(e),
                    block: j,
                    ack_epoch: u32::from(ack_e),
                    ack_block: ack,
                    capped: flag,
                };
                let (new_rr, receipt) = match m.on_resync(
                    &self.p,
                    &rr,
                    u32::from(e),
                    b,
                    hit,
                    &fields,
                ) {
                    Ok(r) => r,
                    Err(err) => {
                        self.fail(format!("party {y}: on_resync refused an honest RESYNC({j}) of epoch {e}: {err:?}"));
                        return true;
                    }
                };
                match (hit, receipt) {
                    (WindowHit::Fresh(_), ResyncReceipt::Accepted { jump_to }) => {
                        let want = (j > b + 1).then_some(j);
                        if jump_to != want {
                            self.fail(format!(
                                "line 605: jump {jump_to:?} for RESYNC({j}) at b {b}"
                            ));
                        }
                        if new_rr
                            != (RecvResync {
                                opened: j.max(rr.opened),
                                kept: j,
                            })
                        {
                            self.fail(format!("G1: r, k {new_rr:?} after RESYNC({j})"));
                        }
                        // G13: the §9.2 effect first, then position, r and k.
                        self.ratchet_effect(m, y, eu, false);
                        let c = self.parts[y].rc[eu].as_mut().unwrap();
                        c.rr = new_rr;
                        if j > b + 1 {
                            c.b = j;
                            for jj in [j, j + 1] {
                                for i in 0..epb {
                                    c.unused.insert((jj, i));
                                }
                            }
                        }
                        self.accept_epoch(y, eu);
                        self.evict(y);
                        // The A test against the sending epoch as it now is.
                        let se = self.parts[y].send.e;
                        let q = &mut self.parts[y];
                        if u32::from(ack_e) == se && ack > q.send.a_big {
                            q.send.a_big = ack;
                        }
                        let report = Report {
                            ack_epoch: u32::from(ack_e),
                            ack_block: ack,
                        };
                        q.send.st = m.on_peer_ack(&q.send.st, report, se);
                        if q.send.st.acked != q.send.a_big {
                            let (got, want) = (q.send.st.acked, q.send.a_big);
                            self.fail(format!("line 605: A {got}, expected {want} (epoch {se})"));
                        }
                        let q = &mut self.parts[y];
                        q.heard = true;
                        q.accepted += 1;
                        if flag {
                            owed.push(ResyncRule::Reply);
                        }
                        // Rule (g); G11: a report of an older epoch acts as ack_block 0.
                        let pb = q.send.p;
                        let g_ack = match u32::from(ack_e).cmp(&se) {
                            std::cmp::Ordering::Less => Some(0),
                            std::cmp::Ordering::Equal => Some(ack),
                            std::cmp::Ordering::Greater => None,
                        };
                        let gb = q.g_block;
                        if g_ack.is_some_and(|a| a + self.p.behind <= pb)
                            && (gb != Some(pb) || self.at_announced(y))
                        {
                            owed.push(ResyncRule::PeerBehind);
                        }
                    }
                    (WindowHit::Kept(_), ResyncReceipt::ReopenedKept) => {
                        if new_rr != rr {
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
        // Rule (c) (G10) on the chain the report names, with L of G1.
        let q = &self.parts[y];
        let cb = q.rc[q.cur as usize].as_ref().map_or(0, |c| c.b);
        let l = match q.send.f_ack {
            Some((fe, fb)) if fe == q.cur => fb,
            _ => 0,
        };
        if cb >= l + self.p.stale {
            owed.push(ResyncRule::ReportStale);
        }
        if q.boot_due && !self.capped(y) {
            owed.push(ResyncRule::Boot);
        }
        self.emit(m, y, owed, out)
    }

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
            q.g_block = Some(q.send.p);
        }
        true
    }

    pub fn poll(&mut self, m: &dyn Machine, x: usize, out: &mut Vec<Out>) {
        let mut owed = if self.parts[x].boot_due {
            rules(&[ResyncRule::Boot])
        } else {
            RuleSet(0)
        };
        if self.hello_due(x) {
            owed.0 |= rules(&[ResyncRule::Hello]).0;
        }
        let owed = self.with_capped_bit(x, owed);
        if owed.0 == 0 && !self.capped(x) {
            return;
        }
        let d = self.decide(m, x, owed, DecisionPoint::Poll);
        self.apply(m, x, d, out);
    }

    /// Power loss and load (G1 RAM rebuilt, G8). The ratchet phase, the
    /// receive chains and the proposed chain are stored and survive.
    pub fn reboot(&mut self, m: &dyn Machine, x: usize, out: &mut Vec<Out>) {
        {
            let q = &mut self.parts[x];
            q.send.p = q.send.lease;
            q.send.used = 0;
            q.send.entered = false;
            q.boot_due = q.send.lease > 0 || q.send.st.announced > 0;
            q.heard = false;
            q.g_pending = false;
            q.g_block = None;
        }
        if !self.capped(x) {
            self.parts[x].send.period_sealed = false;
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
                self.parts[x].send.period_sealed = false;
            }
        }
    }

    pub fn key(&self) -> (Vec<u64>, Vec<u64>, Vec<Frame>) {
        (self.parts[0].key(), self.parts[1].key(), self.alive())
    }

    /// Frames a delivery could still make the addressee accept.
    pub fn alive(&self) -> Vec<Frame> {
        let mut out: Vec<Frame> = self
            .net
            .iter()
            .copied()
            .filter(|f| !self.lost.contains(f))
            .filter(|f| {
                let q = &self.parts[1 - f.from()];
                match *f {
                    Frame::Msg { e, j, i, .. } => q.rc[usize::from(e)]
                        .as_ref()
                        .is_some_and(|c| j > c.b + 1 || c.unused.contains(&(j, i))),
                    Frame::Resync { e, j, .. } => q.rc[usize::from(e)]
                        .as_ref()
                        .is_some_and(|c| c.live && (j > c.b.max(c.rr.opened) || j == c.rr.kept)),
                }
            })
            .collect();
        out.sort();
        out
    }

    pub fn max_block(&self) -> u32 {
        self.parts[0].send.p.max(self.parts[1].send.p)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    Send(usize),
    Reboot(usize),
    Deliver(usize),
    Poll(usize),
    /// I's SEND that is the proposal (§9.2 line 742).
    Propose,
}

impl World {
    pub fn step(&mut self, m: &dyn Machine, mv: Move) -> Vec<Out> {
        let mut out = Vec::new();
        match mv {
            Move::Send(x) => {
                self.send_msg(m, x, false, &mut out);
            }
            Move::Propose => {
                self.send_msg(m, 0, true, &mut out);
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

    /// R7-02 "Assertion from every state", and the step completes.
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
                w.send_msg(m, x, false, &mut out);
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
        if w.proposed()
            && (w.parts[0].phase, w.parts[1].phase) != (Phase::Switched, Phase::Accepted)
        {
            return Err(format!(
                "the step did not complete after 8 blocks of delivered traffic (I {:?}, R {:?})",
                w.parts[0].phase, w.parts[1].phase
            ));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The search (from `conformance/tests/m3/liveness.rs`, with the step).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Failure {
    pub why: String,
    pub trace: Vec<Move>,
}

/// A small deterministic generator (splitmix64), as `m3/liveness.rs` `Walk`.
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

/// The moves from `w`: a user frame or a reboot of either party, the
/// proposal while I holds the turn, a poll of a capped party, and the
/// delivery of any frame that could still be accepted.
fn moves(w: &World) -> Vec<Move> {
    let mut out = vec![
        Move::Send(0),
        Move::Send(1),
        Move::Reboot(0),
        Move::Reboot(1),
    ];
    if !w.proposed() {
        out.push(Move::Propose);
    }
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

#[derive(Clone, Copy)]
enum Plan {
    /// `x` sends until capped (then polls), or until one entry before its cap
    /// (`short`), then reboots `boots` times.
    Cap(usize, bool, usize),
    /// Deliver `x`'s latest RESYNC to the peer, then the peer's latest to `x`.
    Release(usize),
    /// I proposes; with `true` the DATA_RK is delivered to R (R accepts).
    Step(bool),
    /// R's latest RESYNC under epoch 1 delivered to I (I switches).
    Switch,
}

fn latest_resync(w: &World, x: usize, epoch: Option<u8>) -> Option<usize> {
    let alive = w.alive();
    w.net
        .iter()
        .enumerate()
        .rev()
        .find(|(_, f)| {
            f.from() == x
                && matches!(f, Frame::Resync { e, .. } if epoch.is_none_or(|want| *e == want))
                && alive.contains(f)
        })
        .map(|(k, _)| k)
}

/// Start states: M3's eleven, and the same kind of states around the step
/// (W4: a party capped in each epoch; a release by chain replacement; the
/// proposal unanswered while I is capped).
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
    let build = |plan: &[Plan]| {
        let mut w = World::new(p, skip);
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
                        if let Some(k) = latest_resync(&w, from, None) {
                            w.step(m, Move::Deliver(k));
                            t.push(Move::Deliver(k));
                        }
                    }
                }
                Plan::Step(deliver) => {
                    w.step(m, Move::Propose);
                    t.push(Move::Propose);
                    if deliver {
                        let alive = w.alive();
                        if let Some(k) = w.net.iter().rposition(|f| {
                            matches!(f, Frame::Msg { rk: true, .. }) && alive.contains(f)
                        }) {
                            w.step(m, Move::Deliver(k));
                            t.push(Move::Deliver(k));
                        }
                    }
                }
                Plan::Switch => {
                    if let Some(k) = latest_resync(&w, 1, Some(1)) {
                        w.step(m, Move::Deliver(k));
                        t.push(Move::Deliver(k));
                    }
                }
            }
        }
        t
    };
    use Plan::{Cap, Release, Step, Switch};
    vec![
        // M3's start states (the proposal is a move from each).
        Vec::new(),
        build(&[Cap(0, false, 0)]),
        build(&[Cap(1, false, 0)]),
        build(&[Cap(0, true, 0), Cap(1, true, 0)]),
        build(&[Cap(0, false, 0), Cap(1, true, 0)]),
        build(&[Cap(0, false, 0), Cap(1, false, 0)]),
        build(&[Cap(0, false, 3), Cap(1, false, 3)]),
        build(&[Cap(0, false, 0), Release(0)]),
        build(&[Cap(1, false, 1), Release(1)]),
        build(&[Cap(0, false, 0), Release(0), Cap(0, false, 0)]),
        build(&[
            Cap(0, false, 0),
            Release(0),
            Cap(0, false, 1),
            Cap(1, false, 0),
        ]),
        // Around the step.
        build(&[Step(false)]),
        build(&[Step(true)]),
        build(&[Step(true), Cap(0, false, 0), Cap(1, false, 0)]),
        build(&[Step(true), Cap(1, false, 1), Cap(0, false, 1)]),
        build(&[Step(true), Cap(1, false, 0), Switch]),
        build(&[Step(true), Cap(0, false, 0), Cap(1, false, 0), Release(0)]),
        build(&[Step(false), Cap(0, false, 0), Cap(1, true, 0)]),
        build(&[Cap(1, false, 0), Step(true)]),
        build(&[Cap(1, true, 0), Step(true), Cap(1, false, 0)]),
        build(&[Cap(0, true, 0), Step(true), Cap(0, false, 0)]),
    ]
}

/// Exhaustive breadth-first search from each start state, every sequence of
/// at most `depth` moves from each (M3's, with the M3 erratum of 2026-11-23):
/// `seen` maps a state to the fewest moves from a start at which it was
/// expanded, and a state reached again in fewer moves (from a later start) is
/// expanded again. The checks at a state run once, the first time it is
/// seen. Returns the distinct states seen.
fn exhaustive(
    m: &dyn Machine,
    p: ResyncParams,
    skip: usize,
    budget_fails: bool,
    depth: usize,
    budget: usize,
) -> Result<usize, Failure> {
    let mut seen: HashMap<_, usize> = HashMap::new();
    for prefix in prefixes(m, p, skip) {
        let mut start = run(m, p, skip, &prefix);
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
        match seen.get(&start.key()) {
            Some(&0) => continue,
            Some(_) => {}
            None => {
                if let Err(why) = start.live(m) {
                    return Err(Failure { why, trace: prefix });
                }
            }
        }
        seen.insert(start.key(), 0);
        let mut queue = VecDeque::new();
        queue.push_back((start, prefix.clone()));
        while let Some((w, trace)) = queue.pop_front() {
            if trace.len() >= prefix.len() + depth {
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
                let d = t.len() - prefix.len();
                match seen.get(&next.key()) {
                    Some(&e) if e <= d => continue,
                    Some(_) => {}
                    None => {
                        if let Err(why) = next.live(m) {
                            return Err(Failure { why, trace: t });
                        }
                    }
                }
                seen.insert(next.key(), d);
                if seen.len() > budget {
                    assert!(!budget_fails, "exhaustive search exceeded {budget} states");
                    return Ok(seen.len());
                }
                queue.push_back((next, t));
            }
        }
    }
    Ok(seen.len())
}

/// What the walks reached: M3's counts and the step's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    pub states: usize,
    pub capped: u64,
    pub released: u64,
    pub second_period: u64,
    pub boot_while_capped: u64,
    pub past_2cap: u64,
    pub accepted: u64,
    pub switched: u64,
    pub released_by_replacement: u64,
    pub retention_ended: u64,
    pub resync_under_1: u64,
}

/// Coverage floors of the walks, about half of what the reference model
/// reaches with these seeds (measured at oracle time, opt-level 2, 1,500
/// walks): 126,937 and 125,624 distinct states at headroom top cap + 2 and
/// cap + 3; 1,500 walks capped; 1,499 and 1,495 released; 1,498 and 1,492
/// with a second period; 1,500 booted while capped; 1,444 and 1,436 past
/// 2 x cap; 1,051 and 1,050 in which R accepted; 968 and 964 in which I
/// switched; 607 and 560 with a release by chain replacement; 670 and 688 in
/// which the retained chain was erased by the count; 1,051 and 1,050 with a
/// RESYNC under epoch 1. A backend or a harness change whose walks no longer
/// reach these fails here instead of passing a search that never looked.
const FLOORS: Coverage = Coverage {
    states: 62_000,
    capped: 750,
    released: 740,
    second_period: 740,
    boot_while_capped: 750,
    past_2cap: 710,
    accepted: 520,
    switched: 480,
    released_by_replacement: 270,
    retention_ended: 330,
    resync_under_1: 520,
};

/// About half the distinct states of the exhaustive part (measured after the
/// Stage C fixes of 2026-11-23, with the per-state depth and the rule (g)
/// model fix: 2,034,933 at both headrooms, depth 7 from 21 start states, about
/// 47 s per search and 4.5 GB resident; 374,031 at depth 6 before them).
const EXHAUSTIVE_FLOOR: usize = 1_017_000;

fn assert_floors(what: &str, c: &Coverage) {
    let checks = [
        ("distinct states", c.states as u64, FLOORS.states as u64),
        ("walks with a capped party", c.capped, FLOORS.capped),
        ("walks with a release", c.released, FLOORS.released),
        (
            "walks with a second capped period",
            c.second_period,
            FLOORS.second_period,
        ),
        (
            "walks with a boot while capped",
            c.boot_while_capped,
            FLOORS.boot_while_capped,
        ),
        ("walks past block 2 x cap", c.past_2cap, FLOORS.past_2cap),
        ("walks in which R accepted", c.accepted, FLOORS.accepted),
        ("walks in which I switched", c.switched, FLOORS.switched),
        (
            "walks with a release by chain replacement",
            c.released_by_replacement,
            FLOORS.released_by_replacement,
        ),
        (
            "walks in which retention ended",
            c.retention_ended,
            FLOORS.retention_ended,
        ),
        (
            "walks with a RESYNC under epoch 1",
            c.resync_under_1,
            FLOORS.resync_under_1,
        ),
    ];
    for (name, got, floor) in checks {
        assert!(
            got >= floor,
            "{what}: coverage floor: {name} {got} < {floor} ({c:?})"
        );
    }
}

/// Seeded walks with phases (M3's), the proposal at a random move.
fn walks(m: &dyn Machine, p: ResyncParams, skip: usize, seed: u64) -> Result<Coverage, Failure> {
    let mut seen = HashSet::new();
    let mut cov = Coverage::default();
    let mut rnd = Walk::new(seed);
    for _ in 0..WALKS {
        let mut w = World::new(p, skip);
        let mut trace = Vec::new();
        let mut was_capped = [false, false];
        let mut periods = [0u32, 0];
        let (mut c_any, mut c_rel, mut c_two, mut c_boot, mut c_far) =
            (false, false, false, false, false);
        let (mut ws, mut wb, mut cut) = (500, 50, [false, false]);
        let propose_at = rnd.below(WALK_DEPTH as u64 * 3 / 4) as usize;
        for d in 0..WALK_DEPTH {
            if d % 25 == 0 {
                ws = [50, 300, 600, 900][rnd.below(4) as usize];
                wb = [0, 50, 300, 600][rnd.below(4) as usize];
                cut = [rnd.chance(300), rnd.chance(300)];
            }
            let r = rnd.below(1000);
            let mv = if d >= propose_at && !w.proposed() && !w.capped(0) {
                Move::Propose
            } else if r < ws {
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
            if let Move::Reboot(x) = mv {
                c_boot |= w.capped(x);
            }
            w.step(m, mv);
            trace.push(mv);
            if let Some(why) = w.bad.clone() {
                return Err(Failure { why, trace });
            }
            for (x, was) in was_capped.iter_mut().enumerate() {
                let now = w.capped(x);
                if now && !*was {
                    periods[x] += 1;
                    c_any = true;
                    c_two |= periods[x] >= 2;
                }
                c_rel |= *was && !now;
                *was = now;
            }
            c_far |= w.max_block() > EXHAUSTIVE_BLOCKS;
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
        cov.capped += u64::from(c_any);
        cov.released += u64::from(c_rel);
        cov.second_period += u64::from(c_two);
        cov.boot_while_capped += u64::from(c_boot);
        cov.past_2cap += u64::from(c_far);
        cov.accepted += u64::from(w.seen.accepted);
        cov.switched += u64::from(w.seen.switched);
        cov.released_by_replacement += u64::from(w.seen.released_by_replacement);
        cov.retention_ended += u64::from(w.seen.retention_ended);
        cov.resync_under_1 += u64::from(w.seen.resync_under_1);
    }
    cov.states = seen.len();
    Ok(cov)
}

fn search(m: &dyn Machine, p: ResyncParams, what: &str) -> Result<(usize, Coverage), Failure> {
    search_to(m, p, what, DEPTH, STATE_BUDGET)
}

fn search_to(
    m: &dyn Machine,
    p: ResyncParams,
    what: &str,
    depth: usize,
    budget: usize,
) -> Result<(usize, Coverage), Failure> {
    let t = Instant::now();
    let exhaustive_states = exhaustive(m, p, S_SKIP, true, depth, budget)?;
    let t1 = t.elapsed();
    let cov = walks(m, p, S_SKIP, 0x57E9_0000 ^ u64::from(p.headroom_top))?;
    println!(
        "{what}: headroom top {}: {exhaustive_states} distinct states exhaustive ({depth} moves from each start, blocks to {EXHAUSTIVE_BLOCKS}, {t1:?}), \
         {WALKS} walks to block {WALK_BLOCKS}: {cov:?}, {:?}",
        p.headroom_top,
        t.elapsed()
    );
    assert!(
        exhaustive_states >= EXHAUSTIVE_FLOOR,
        "{what}: coverage floor: {exhaustive_states} exhaustive states < {EXHAUSTIVE_FLOOR}"
    );
    assert_floors(what, &cov);
    Ok((exhaustive_states, cov))
}

fn control_failure(control: Control, p: ResyncParams) -> Failure {
    let m = Model {
        control: Some(control),
    };
    let found = exhaustive(&m, p, S_SKIP, false, DEPTH, STATE_BUDGET)
        .err()
        .or_else(|| walks(&m, p, S_SKIP, 0xC0_4722).err())
        .unwrap_or_else(|| {
            panic!("control {control:?} passed the liveness check: the check is void (R7-02)")
        });
    let short = shorten(&m, p, S_SKIP, found);
    println!(
        "control {control:?}, headroom top {}: violation \"{}\" in {} moves {:?}",
        p.headroom_top,
        short.why,
        short.trace.len(),
        short.trace
    );
    short
}

/// Unit `m3-cap-liveness-across-step` (plan 4.3 "Moved from M3", line
/// 1191; R7-02's specification of `m3-cap-liveness-exhaustive-small` and its
/// "third unit for the step"; G1 to G14; R7-05; R7-07; lines 737, 742, 749):
/// the M3 search at the scaled constants with one proposal and acceptance at
/// a random point (a move of the exhaustive part at every state; a random
/// move of every walk), against the implementation's `cairn_core::resync`
/// functions through `ResyncParams::scaled` and `resync::chain_replaced`, at
/// headroom top cap + 2 and cap + 3. At every state: no entry seals two
/// plaintexts (R5, I3), I2 (inside the peer's window of the sealing epoch),
/// I5, G2, G3, G4, and A = 0 in a replaced chain as the harness keeps it. From
/// every state: recovery within 12 rounds, 8 blocks each way, neither capped,
/// both directions alive, and the step completed if it was begun. The same
/// harness with the reference model passes, and with each of the four
/// controls reports a violation.
pub fn m3_cap_liveness_across_step() {
    const { assert!(S_CAP >= 4, "R7-02: cap at least 4") };
    assert!((3..S_CAP).contains(&S_STALE), "R7-02: 3 <= stale < cap");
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
    // G14 at the seam, directly: the replacing chain's resync state.
    assert_eq!(
        resync::chain_replaced(),
        st0(),
        "G14: resync::chain_replaced() is A = 0, no a, no F, m = 0"
    );
    for extra in S_TOP_EXTRA {
        let p = scaled_impl(extra);
        if let Err(f) = search(&Impl, p, "implementation") {
            panic!(
                "liveness or safety violation across the step at headroom top {}: {} after the moves {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
    }
}

/// The depth-8 run of `m3-cap-liveness-across-step` (controller's ruling on
/// the Stage C review of `oracle/m4b`, 2026-11-23): the same search, at M3's
/// depth 8 from each of the 21 start states, for the reference model and the
/// implementation at both headrooms, with the state budget raised to
/// `STATE_BUDGET_8`. Not a checklist unit and not in the default gate (the
/// wrapper is `#[ignore]`; it needs about 12 GB). Stage E runs it once,
/// `cargo test --manifest-path conformance/Cargo.toml --locked --test m4b --
/// --ignored --exact m3_cap_liveness_across_step_depth8 --nocapture`, and
/// records its output as evidence. A depth-8 search covers every state of the
/// depth-7 one, so the same floors hold.
pub fn m3_cap_liveness_across_step_depth8() {
    for extra in S_TOP_EXTRA {
        let p = scaled_value(extra);
        if let Err(f) = search_to(
            &Model { control: None },
            p,
            "reference model, depth 8",
            DEPTH_8,
            STATE_BUDGET_8,
        ) {
            panic!(
                "the reference model fails at depth 8, headroom {}: {} after {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
    }
    assert_eq!(
        resync::chain_replaced(),
        st0(),
        "G14: resync::chain_replaced() is A = 0, no a, no F, m = 0"
    );
    for extra in S_TOP_EXTRA {
        let p = scaled_impl(extra);
        if let Err(f) = search_to(&Impl, p, "implementation, depth 8", DEPTH_8, STATE_BUDGET_8) {
            panic!(
                "liveness or safety violation across the step at depth 8, headroom top {}: {} after the moves {:?}",
                p.headroom_top, f.why, f.trace
            );
        }
    }
}

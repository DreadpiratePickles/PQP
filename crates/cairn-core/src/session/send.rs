//! Sending (§7.3; §7.6 "When to send"; plan 2026-11-21, 1.7 "Order of
//! evaluation on send"): the refusals before any change, the block-start
//! rules, the new API's one-commit `send_message`, and the legacy `send` and
//! `take_resync` of plan 1.9 as decided by Q-17 (decisions.md 2026-11-23, M3
//! item 10).

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy};
use cairn_store::{Medium, SessionStatus, Store};

use super::commit::Undo;
use super::ratchet::SendPlan;
use super::sync::{bit, has, legacy_point};
use super::{Notice, Released, Session, DATA_RK_FIXED};
use crate::audit::Audit;
use crate::error::{CoreError, FailureId};
use crate::frame::FRAME_OVERHEAD;
use crate::resync::{self, DecisionPoint, MessageGate, ResyncDecision, ResyncRule};

impl Session {
    /// The refusals of a send that come before any change (§7.3 step 1,
    /// M-10, R7-37 item 1), without changing anything: halted or lost, then
    /// Pending, then the body (R7-11: the DATA_RK limit for every body), then
    /// the counter limit and the send cap (G2).
    pub(crate) fn send_check(&self, body: &[u8]) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        if self.status == SessionStatus::Pending {
            return Err(CoreError::Pending);
        }
        if body.is_empty() {
            return Err(CoreError::BodyEmpty);
        }
        let framed = body.len().saturating_add(FRAME_OVERHEAD + DATA_RK_FIXED);
        if framed > self.profile.max_frame {
            return Err(CoreError::BodyTooLong);
        }
        match resync::gate(
            &Self::params(),
            &self.send_view(),
            &self.state.hot.send_resync,
        ) {
            // R7-12: a turn holder at c = 2^32 - 1 gets `EpochLimit` from the
            // ratchet, also when no entry is left.
            MessageGate::Spent if self.at_epoch_limit() => Ok(()),
            MessageGate::Spent => Err(CoreError::Reject(FailureId::M10)),
            MessageGate::Capped => Err(CoreError::Capped),
            MessageGate::Open | MessageGate::Limit => Ok(()),
        }
    }

    /// The next message entry is entry 0 of a block that a RESYNC has not
    /// just announced (§7.6 "At the start of a block (i = 0)"; G6 item 2:
    /// at (a, 0) with F current the block start was served by F).
    pub(super) fn at_block_start(&self) -> bool {
        matches!(self.state.hot.send.next_position(), Ok((_, 0, true))) && !self.at_announced()
    }

    /// The rules owed at a block start: (a) while due, (b) when nothing was
    /// heard since the previous block began (not at block 0, G6 item 1), (d)
    /// while due (G1), (g) while pending (G6 item 2).
    pub(super) fn block_start_rules(&self) -> u8 {
        let block = self
            .state
            .hot
            .send
            .next_position()
            .map_or(0, |(block, _, _)| block);
        let mut owed = 0u8;
        if self.sync.boot_due {
            owed |= bit(ResyncRule::Boot);
        }
        if !self.sync.heard && block >= 1 {
            owed |= bit(ResyncRule::QuietBlock);
        }
        if self.hello_due() {
            owed |= bit(ResyncRule::Hello);
        }
        if self.sync.rule_g_owed > 0 {
            owed |= bit(ResyncRule::PeerBehind);
        }
        owed
    }

    /// The rules decided at `Poll` (decisions.md 2026-11-23, M3 item 5): (a)
    /// while due, (d) while due, and (c) from stored state (G10, N10).
    pub(super) fn poll_rules(&self) -> u8 {
        let mut owed = 0u8;
        if self.sync.boot_due {
            owed |= bit(ResyncRule::Boot);
        }
        if self.hello_due() {
            owed |= bit(ResyncRule::Hello);
        }
        if self.rule_c_due() {
            owed |= bit(ResyncRule::ReportStale);
        }
        owed
    }

    /// A block entered without a RESYNC: "heard" is false (G1) and rule (g)
    /// acts at the next block start, which this is (G6 item 2).
    fn entered_unannounced(&mut self) {
        self.sync.heard = false;
        self.sync.rule_g_owed = 0;
    }

    /// One user message (§7.3), with the RESYNC the block-start rules call
    /// for sealed before it, both released after the one commit that records
    /// them (1.5, 1.7 step 7).
    ///
    /// # Errors
    /// `Halted`, `Pending`, `BodyEmpty`, `BodyTooLong`, `Capped`, M-10 at the
    /// counter limit and at LIMIT, `EpochLimit` (R7-12), with nothing changed;
    /// `Reject(M08)` when the commit fails (the store is stopped), `Store(e)`
    /// when the store refused without writing; in each case `encode_state()`
    /// is unchanged.
    pub fn send_message<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        monotonic_ms: u64,
        audit: &mut dyn Audit,
        rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        self.send_check(body)?;
        self.tick(monotonic_ms);
        let mut undo = self.undo_point()?;
        let result = self.send_staged::<M, E>(store, body, audit, rng, &mut undo);
        if result.is_err() {
            self.roll_back(undo);
        }
        // A proposal computed an ahead chain: its window is live now (G12).
        self.ensure_window();
        result
    }

    /// Steps 4 to 7 of 1.7, on the state in place: the ratchet's SEND row,
    /// the block-start RESYNC, the message frame, then the one commit.
    fn send_staged<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        audit: &mut dyn Audit,
        rng: Option<&mut CheckedEntropy<E>>,
        undo: &mut Undo,
    ) -> Result<Released, CoreError> {
        let wants = audit.wants_digests();
        let mut frames = Vec::new();
        let mut events = Vec::new();
        let (seal, notice) = match self.ratchet_send(rng, Some(undo))? {
            SendPlan::Frame { seal, notice } => (seal, notice),
            SendPlan::Nothing(error) => {
                return Ok(Released {
                    notices: alloc::vec![Notice::ShowError(error)],
                    ..Released::default()
                });
            }
        };
        if self.at_block_start() {
            let owed = self.with_capped_bit(self.block_start_rules());
            match self.decide_now(owed, DecisionPoint::BlockStart) {
                ResyncDecision::Fresh {
                    block,
                    capped,
                    report,
                    rules,
                } => {
                    let (frame, event) = self.seal_resync(block, capped, report, rules, wants)?;
                    frames.push(frame);
                    events.extend(event);
                }
                ResyncDecision::Retransmit | ResyncDecision::Nothing => self.entered_unannounced(),
            }
        }
        let frame = self.seal_message(&seal, body, wants, &mut events, |session, block| {
            // §7.3 step 2: the lease is raised before the block is derived
            // and is written by the one commit below (I3).
            session.state.hot.send.raise_lease(block.saturating_add(1));
            Ok(())
        })?;
        self.note_message_sealed();
        frames.push(frame);
        let mut staged = self.stage_hot(frames, events, false)?;
        staged.release.notices.extend(notice.map(Notice::ShowError));
        self.commit_and_release::<M, E>(store, staged, None, FailureId::M08, audit)
    }

    /// A message frame was sealed under an entry of the sending chain: m = 1
    /// (G1) and one more for cadence (a) (R7-25).
    fn note_message_sealed(&mut self) {
        let hot = &mut self.state.hot;
        hot.send_resync = resync::message_sealed(&hot.send_resync);
        hot.counters.cadence_a = hot.counters.cadence_a.saturating_add(1);
    }

    /// Legacy send (M2, plan 1.9; Q-17): the message frame only. A block
    /// entry commits the lease first, then the message commit (two commits at
    /// a block entry, M2 tests e2 and f4). The RESYNC rules are the legacy
    /// `take_resync`'s, which the node calls first.
    ///
    /// As in M2, RAM stays ahead of the store when a commit fails; a proposal
    /// made by the failed call stays pending, and the next commit writes the
    /// cold record with it. At Turn/LIMIT with the RNG test failed nothing is
    /// sealed (R7-33) and the result is M-10: this path returns no notice.
    pub fn send<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        audit: &mut dyn Audit,
        reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Vec<u8>, CoreError> {
        self.send_check(body)?;
        let at_start = self.at_block_start();
        let mut undo = self.undo_point()?;
        let seal = match self.ratchet_send(reseed, Some(&mut undo)) {
            Ok(SendPlan::Frame { seal, .. }) => seal,
            Ok(SendPlan::Nothing(_)) => return Err(CoreError::Reject(FailureId::M10)),
            Err(error) => {
                self.roll_back(undo);
                return Err(error);
            }
        };
        drop(undo);
        let ram = self.sync;
        if at_start {
            self.entered_unannounced();
        }
        let mut events = Vec::new();
        let sealed = self.seal_message(
            &seal,
            body,
            audit.wants_digests(),
            &mut events,
            |session, block| {
                // §7.3 step 2: the lease of the block about to be entered is
                // in the store before the block is derived.
                session.legacy_commit::<M, E>(store, Some(block.saturating_add(1)), FailureId::M08)
            },
        );
        self.ensure_window();
        let frame = match sealed {
            Ok(frame) => frame,
            Err(error) => {
                self.sync = ram;
                return Err(error);
            }
        };
        self.note_message_sealed();
        // M2 emitted these before the message commit.
        for event in events {
            audit.event(event);
        }
        self.legacy_commit::<M, E>(store, None, FailureId::M08)?;
        Ok(frame)
    }

    /// A RESYNC the rules require, committed before it is returned (legacy,
    /// Q-17): at a block start the rules `send_message` evaluates there, else
    /// the `Poll` rules, with the replies and rule (c) owed by the legacy
    /// receive path. At most one RESYNC is sealed. While capped, F is
    /// returned byte-identically when nothing fresh is allowed (G7 item 3).
    pub fn take_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        audit: &mut dyn Audit,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        if self.status == SessionStatus::Pending {
            return Err(CoreError::Pending);
        }
        let at_start = self.at_block_start();
        let rules = if at_start {
            self.block_start_rules()
        } else {
            self.poll_rules()
        };
        let owed = self.with_capped_bit(rules | self.deferred);
        if owed == 0 && !self.capped_now() {
            return Ok(None);
        }
        let decision = self.decide_now(owed, legacy_point(at_start));
        let served = self.serves_rule_g(&decision);
        let out = match decision {
            ResyncDecision::Fresh {
                block,
                capped,
                report,
                rules,
            } => {
                let before = self.snapshot()?;
                let ram = self.sync;
                let wants = audit.wants_digests();
                let (frame, event) = self.seal_resync(block, capped, report, rules, wants)?;
                // A fresh seal only; emitted before the commit, as M2 did.
                if let Some(event) = event {
                    audit.event(event);
                }
                if let Err(error) = self.legacy_commit::<M, E>(store, None, FailureId::M08) {
                    // Never released, so never sent again (finding 6).
                    self.restore(&before);
                    self.sync = ram;
                    return Err(error);
                }
                Some(frame)
            }
            ResyncDecision::Retransmit => self.last_frame(),
            ResyncDecision::Nothing => None,
        };
        self.deferred = 0;
        // Only a decision that rule (g) was owed for settles it (line 602,
        // G6 item 1); a seal for another rule leaves a pending (g) pending.
        if has(owed, ResyncRule::PeerBehind) {
            if served {
                self.sync.rule_g_owed = 0;
            } else {
                self.rule_g_pending();
            }
        }
        Ok(out)
    }

    /// G6 item 2: a decision serves rule (g) when it is a fresh RESYNC, or F
    /// while capped or at (a, 0) with F current.
    pub(super) fn serves_rule_g(&self, decision: &ResyncDecision) -> bool {
        match decision {
            ResyncDecision::Fresh { .. } => true,
            ResyncDecision::Retransmit => self.capped_now() || self.at_announced(),
            ResyncDecision::Nothing => false,
        }
    }

    /// Rule (g) waits for the next block start (G6 item 2).
    pub(super) fn rule_g_pending(&mut self) {
        self.sync.rule_g_owed = 1;
        self.sync.rule_g_block = Some(self.state.hot.send.position().1);
    }
}

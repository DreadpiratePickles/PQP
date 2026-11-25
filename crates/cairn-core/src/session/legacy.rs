//! The legacy session calls of plan 1.9 (M2's API): `establish`,
//! `establish_ratcheted`, `reload`, `send`, `recv`, `take_resync`.
//!
//! Compiled only with the feature `test-hooks`, which only the conformance
//! crate and this crate's own M2 and M3 tests enable: frozen tests call them
//! (`stages/02_build/loop/m7/legacy_removal.md`). A normal build contains none
//! of them and `Node` calls none of them. They keep M2's commits; both
//! families run the one §9 machine (`session/ratchet.rs`) and the one §7.6
//! machine (`session/sync.rs`).

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store};

use super::commit::{self, CreateHow};
use super::create::{
    copy_secret, epoch_keys, establish_ratchet, establish_state, CreateAs, Origin,
};
use super::load::{peer_of, stored_status};
use super::ratchet::SendPlan;
use super::receive::Receipt;
use super::sync::{bit, has};
use super::{Session, SessionSeed};
use crate::audit::{Audit, AuditEvent};
use crate::codec;
use crate::error::{CoreError, FailureId};
use crate::frame::{FrameType, FRAME_OVERHEAD, MAX_CANDIDATES};
use crate::profile::Profile;
use crate::resync::{DecisionPoint, ResyncDecision, ResyncRule};
use crate::Fingerprint;

/// `DecisionPoint` of a legacy `take_resync` call (decisions.md 2026-11-23,
/// M3 item 10): the block-start rules at a block start, the `Poll` rules
/// elsewhere.
fn legacy_point(at_start: bool) -> DecisionPoint {
    if at_start {
        DecisionPoint::BlockStart
    } else {
        DecisionPoint::Poll
    }
}

impl Session {
    /// Epoch 0 with no ratchet and no Braid (M2).
    pub fn establish<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Self, CoreError> {
        let origin = Origin {
            role: seed.role,
            th: seed.th,
            fp_i: seed.fp_i,
            fp_r: seed.fp_r,
        };
        let state = establish_state(&origin, epoch_keys(seed.s0)?, None, None)?;
        let create = CreateHow {
            index,
            peer,
            status: SessionStatus::Paired,
            how: CreateAs::Fresh,
        };
        Self::establish_records(store, create, state, profile, rng)
    }

    /// Epoch 0 with M2's classical ratchet. `x0_secret` is set only for R.
    /// The cold record holds the epoch-0 ratchet (1.9), and no Braid.
    #[allow(clippy::too_many_arguments)]
    pub fn establish_ratcheted<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
        x0_public: [u8; 32],
        x0_secret: Option<SecretBytes<32>>,
    ) -> Result<Self, CoreError> {
        let origin = Origin {
            role: seed.role,
            th: seed.th,
            fp_i: seed.fp_i,
            fp_r: seed.fp_r,
        };
        let keys = epoch_keys(seed.s0)?;
        let ratchet = establish_ratchet(origin.role, copy_secret(&keys.rk), x0_public, x0_secret);
        let state = establish_state(&origin, keys, Some(ratchet), None)?;
        let create = CreateHow {
            index,
            peer,
            status: SessionStatus::Paired,
            how: CreateAs::Fresh,
        };
        Self::establish_records(store, create, state, profile, rng)
    }

    /// M2's reload (legacy): the records through the
    /// version-2 decoder, the sending chain resumed at `(send_lease, 0)` in
    /// RAM and the boot RESYNC due (G8). Seals nothing: `take_resync` does.
    pub fn reload<M: Medium>(
        store: &Store<M>,
        index: u8,
        profile: Profile,
    ) -> Result<Self, CoreError> {
        let (hot, cold) = commit::read_records(store, index)?;
        let state = codec::decode_state(&hot, &cold)?;
        drop((hot, cold));
        let status = stored_status(store, index, &state);
        let peer = peer_of(&state.cold);
        let mut session = Self::from_state(state, profile, index, status, peer);
        session.boot()?;
        Ok(session)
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

    /// Accept one carrier frame (legacy). `Ok(Some(body))` is a delivered user
    /// message, returned only after the commit that records it (§7.4 step 7).
    /// `Ok(None)` is a silent reject or an accepted frame that carries no body.
    pub fn recv<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        _reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        // §10.3 Halted: "no frame is sent or accepted"; §9.2 row "Halted | any | Reject".
        // A Pending session does accept: step 7 promotes it.
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        // Step 1 (M-01), and the plan's Review Focus 4 for a frame longer than
        // the carrier allows: before any lookup, trial or allocation.
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Ok(None);
        }
        // Step 2 (M-02), before the tag table is consulted.
        if frame
            .first()
            .copied()
            .and_then(FrameType::from_code)
            .is_none()
        {
            return Ok(None);
        }
        // Step 3: every held message entry, in table order, at most four.
        audit.event(AuditEvent::TagLookup);
        let mut receipt = Receipt::legacy();
        let received =
            self.receive_mode::<M, E>(store, frame, audit, MAX_CANDIDATES, &mut receipt)?;
        self.defer(received.owed);
        Ok(received.body)
    }

    /// The legacy receive path cannot release frames: what a receipt owes is
    /// kept in RAM for the next `take_resync` (Q-17). Rule (a) is in
    /// `boot_due` already; rule (g) waits for the next block start.
    fn defer(&mut self, owed: u8) {
        let kept = bit(ResyncRule::Reply) | bit(ResyncRule::ReportStale);
        self.deferred |= owed & kept;
        if has(owed, ResyncRule::PeerBehind) {
            self.rule_g_pending();
        }
    }
}

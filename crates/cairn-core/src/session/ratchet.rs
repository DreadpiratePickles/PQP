//! The §9 ratchet machine composed into the session (plan 2026-11-21, 1.7
//! steps 4 and 5; M4a owns the pure machine of `crate::ratchet`). This file
//! reads the session's stored state into the machine and applies what it
//! decides, in place, for the caller's single commit (1.5). The cold record
//! changes exactly when the machine changes a cold field or pops the queue;
//! the hot record carries the chains the `Stepped`/`Switched` effects name,
//! applied in the order the machine lists them (M4a Stage D item 2).

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use zeroize::Zeroize;

use crate::chain::{RecvChain, SendChain, MAX_BLOCK};
use crate::error::{CoreError, FailureId};
use crate::frame::Plain;
use crate::ratchet::{
    EpochKeys, OwnSecret, RatchetCtx, RatchetEffect, RatchetEvent, RatchetOutcome, RatchetState,
    RefuseReason,
};
use crate::resync::{self, RecvResync};
use crate::session::{ChainRole, OtherRecvChain, ProposedChain};
use crate::{Role, ShowError};

/// Line 590: "retained until 64 frames have been accepted in the new epoch".
const RETENTION_FRAMES: u16 = 64;

/// What a send seals, decided by the ratchet machine (1.7 step 4), with the
/// R-04 notice and whether the cold record changed (a new proposal).
pub(crate) struct SendOutcome {
    pub(super) seal: Seal,
    pub(super) notice: Option<ShowError>,
    pub(super) cold_changed: bool,
}

/// The frame a send seals.
pub(crate) enum Seal {
    /// Nothing: Turn at LIMIT with the RNG test failed seals no frame (M4b
    /// ruling 10).
    None,
    /// DATA under the current sending chain.
    Data,
    /// DATA_RK carrying `x` and `absorb` (a proposal or its repeat).
    Rk { x: [u8; 32], absorb: bool },
}

/// What a receipt does at the ratchet (1.7 step 5).
pub(crate) enum RxOutcome {
    /// The frame is accepted; the chains are already updated. `replaced_send`
    /// is true when a `Switched` effect replaced the sending chain (G14): the
    /// commit that can carry `CapReleased` (1.5 item 2).
    Accepted { replaced_send: bool },
    /// The frame halts (R-01, R-02, R-03, R-06): consume the entry and store
    /// Halted; nothing else of the frame is applied (R7-26 (i)).
    Halt(crate::error::HaltCause),
    /// A session made by `establish` holds no ratchet: accept plainly.
    Plain,
}

impl super::Session {
    /// The LIMIT position condition (R7-33): the next message entry is the
    /// first of the last block. A spent chain is past it. Read from stored
    /// state, so a reboot does not lose it (mutation 12 of plan 4.3).
    pub(super) fn send_limit(&self) -> bool {
        match self.state.hot.send.next_position() {
            Ok((block, _, _)) => block.saturating_add(1) >= MAX_BLOCK,
            Err(_) => true,
        }
    }

    /// R7-12: the turn holder's SEND at c = 2^32 - 1 that finds LIMIT is
    /// `EpochLimit`, which takes precedence over the position refusal (M-10):
    /// `send_check` skips the position and the gate so the machine rules.
    pub(super) fn send_is_epoch_limit(&self) -> bool {
        self.state.cold.ratchet.as_ref().is_some_and(|ratchet| {
            ratchet.cs == u32::MAX && ratchet.state == RatchetState::Turn
        }) && self.send_limit()
    }

    /// The `RatchetCtx` of a call: the levels and the cadence count from the
    /// hot record (R7-33, R7-25), the RNG test from the caller's source.
    fn ctx(&self, rng_ok: bool) -> RatchetCtx {
        RatchetCtx {
            limit: self.send_limit(),
            frames_in_epoch: self.state.hot.counters.cadence_a,
            rng_ok,
        }
    }

    /// Call the machine over the stored ratchet and absorb queue.
    fn machine<E: Entropy>(
        &self,
        event: RatchetEvent<'_>,
        ctx: &RatchetCtx,
        rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<RatchetOutcome, CoreError> {
        crate::ratchet::on_event(
            self.state.cold.ratchet.as_ref().expect("ratchet"),
            &self.state.cold.queue,
            ctx,
            self.role(),
            &self.state.cold.fp_i,
            &self.state.cold.fp_r,
            &self.state.cold.th,
            event,
            rng,
        )
    }

    /// Run the ratchet for a send (1.7 step 4) and apply the outcome. A
    /// refusal (`Err(Reject(M10))` at Wait/LIMIT, `Err(EpochLimit)` at
    /// Turn/LIMIT with c = 2^32 - 1) changes nothing; the R-04 notice names a
    /// failed RNG test and changes nothing else.
    ///
    /// A session made by `establish` holds no ratchet: the frame is DATA.
    pub(super) fn ratchet_send<E: Entropy>(
        &mut self,
        rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<SendOutcome, CoreError> {
        if self.state.cold.ratchet.is_none() {
            return Ok(SendOutcome {
                seal: Seal::Data,
                notice: None,
                cold_changed: false,
            });
        }
        let ctx = self.ctx(rng.is_some());
        let outcome = self.machine(RatchetEvent::Send, &ctx, rng)?;
        let RatchetOutcome {
            state,
            cs,
            rk,
            peer_x,
            own,
            pop,
            effects,
        } = outcome;
        let notice = effects.iter().find_map(|effect| match effect {
            RatchetEffect::ShowError(error) => Some(*error),
            _ => None,
        });
        // A refusal returns before any change; it never carries a notice.
        if let Some(cause) = effects.iter().find_map(|effect| match effect {
            RatchetEffect::Refuse(RefuseReason::WaitingForPeer) => {
                Some(CoreError::Reject(FailureId::M10))
            }
            RatchetEffect::Refuse(RefuseReason::RePairInPerson) => Some(CoreError::EpochLimit),
            _ => None,
        }) {
            return Err(cause);
        }
        let cold_changed =
            state.is_some() || cs.is_some() || rk.is_some() || peer_x.is_some() || own.is_some() || pop;
        let seal = self.apply_send_chains(effects)?;
        self.apply_cold_fields(state, cs, rk, peer_x, own, pop);
        Ok(SendOutcome {
            seal,
            notice,
            cold_changed,
        })
    }

    /// The seal plan and the chain changes of a send outcome. A proposal
    /// stores the proposed chain and the ahead receive chain of the new epoch
    /// (§9.1; the peer may answer before the switch, row 15 of the table).
    fn apply_send_chains(&mut self, effects: Vec<RatchetEffect>) -> Result<Seal, CoreError> {
        let mut seal = Seal::None;
        for effect in effects {
            match effect {
                RatchetEffect::SendData => seal = Seal::Data,
                RatchetEffect::SendProposal { x, absorb } => seal = Seal::Rk { x, absorb },
                RatchetEffect::Stepped { next_epoch, keys } => {
                    let (own_ck, own_rsk, peer_ck, peer_rsk) = self.split_keys(&keys);
                    self.state.hot.proposed = Some(ProposedChain {
                        epoch: next_epoch,
                        chain_key: own_ck,
                        rsk: own_rsk,
                    });
                    // A stale chain of the same epoch is replaced; chains of
                    // other epochs the peer may still send under (after a
                    // loss) are kept (R7-07 holds at most three).
                    self.state
                        .hot
                        .others
                        .retain(|other| other.chain.epoch() != next_epoch);
                    let chain = RecvChain::new(next_epoch, peer_ck)?;
                    self.state.hot.others.push(OtherRecvChain {
                        role: ChainRole::Ahead,
                        chain,
                        resync: Some((RecvResync::default(), peer_rsk)),
                    });
                    // The proposal computed a further epoch secret: a stored
                    // retained chain ends here (R7-07 item 3).
                    self.erase_retained();
                }
                // A SEND never switches (N11); nothing else lists chains.
                _ => {}
            }
        }
        Ok(seal)
    }

    /// Run the ratchet for a receipt (1.7 step 5) and apply the outcome:
    /// `Switched` replaces the sending chain (G14), `Stepped` installs the new
    /// epoch's chains (R7-07), a halt consumes the entry and stores Halted
    /// (R7-26 (i)). `epoch` is the epoch of the chain whose entry opened the
    /// frame; `plain` decides RX_DATA from RX_PROPOSAL.
    pub(super) fn ratchet_receive<E: Entropy>(
        &mut self,
        epoch: u32,
        plain: &Plain,
    ) -> Result<RxOutcome, CoreError> {
        if self.state.cold.ratchet.is_none() {
            return Ok(RxOutcome::Plain);
        }
        let event = match plain {
            Plain::DataRk { ratchet_pk, absorb, .. } => RatchetEvent::RxProposal {
                epoch,
                x: ratchet_pk,
                absorb: *absorb,
            },
            _ => RatchetEvent::RxData { epoch },
        };
        // A receipt never draws entropy.
        let ctx = self.ctx(false);
        let outcome = self.machine::<E>(event, &ctx, None)?;
        let RatchetOutcome {
            state,
            cs,
            rk,
            peer_x,
            own,
            pop,
            ..
        } = &outcome;
        let cold_changed = state.is_some()
            || cs.is_some()
            || rk.is_some()
            || peer_x.is_some()
            || own.is_some()
            || *pop;
        let result = self.apply_receive(outcome);
        // The receipt commit writes the cold record when the ratchet changed
        // it (a proposal accepted, a step, a pop), on both commit paths.
        if cold_changed {
            self.pending_cold = Some(crate::codec::encode_cold(&self.state.cold)?);
        }
        result
    }

    /// Apply a receipt outcome, in the order the machine lists it: a halt
    /// first (nothing else applied), then `Switched`/`Stepped` in order, then
    /// the cold fields.
    fn apply_receive(&mut self, outcome: RatchetOutcome) -> Result<RxOutcome, CoreError> {
        if let Some(cause) = outcome.effects.iter().find_map(|effect| match effect {
            RatchetEffect::Halt(cause) => Some(*cause),
            _ => None,
        }) {
            return Ok(RxOutcome::Halt(cause));
        }
        let RatchetOutcome {
            state,
            cs,
            rk,
            peer_x,
            own,
            pop,
            effects,
        } = outcome;
        let mut replaced_send = false;
        for effect in effects {
            match effect {
                RatchetEffect::Switched { cs } => {
                    replaced_send = true;
                    self.switch_sending(cs)?;
                }
                RatchetEffect::Stepped { next_epoch, keys } => {
                    self.install_step(next_epoch, keys)?
                }
                _ => {}
            }
        }
        self.apply_cold_fields(state, cs, rk, peer_x, own, pop);
        Ok(RxOutcome::Accepted { replaced_send })
    }

    /// `Switched { cs }` replaces the sending chain (G14): with a stored
    /// proposal of `cs` (the proposer's answer arrived, row 15) the proposed
    /// chain becomes the sending chain; on acceptance (no proposal of `cs`)
    /// the send chain the `Stepped` effect installed stays. The receive chain
    /// is not touched here: it advanced already, when the frame under the
    /// higher epoch was taken (R7-07 item 2, `take_from_higher_epoch`). Either
    /// way the resync part resets (A = 0, no a, F, m), cadence (a) is zero
    /// (R7-25) and the old chain's boot RESYNC due is cleared (G8).
    fn switch_sending(&mut self, cs: u32) -> Result<(), CoreError> {
        if let Some(proposed) = self
            .state
            .hot
            .proposed
            .take_if(|proposed| proposed.epoch == cs)
        {
            self.state.hot.send = SendChain::new(proposed.epoch, proposed.chain_key);
            self.state.hot.send_rsk = proposed.rsk;
        }
        self.state.hot.send_resync = resync::chain_replaced();
        self.sync.boot_due = false;
        self.state.hot.counters.cadence_a = 0;
        Ok(())
    }

    /// `Stepped { next_epoch, keys }` on acceptance (Wait/RX_P, or the Wait row
    /// of Proposing/RX_P(c+1)): the sending chain becomes the new epoch's; the
    /// new epoch's receive chain is stored ahead (it becomes current when a
    /// frame under it is taken, R7-07 item 2). The commit computes a further
    /// epoch secret, so a stored retained chain is erased (R7-07 item 3).
    fn install_step(&mut self, next_epoch: u32, keys: EpochKeys) -> Result<(), CoreError> {
        let (own_ck, own_rsk, peer_ck, peer_rsk) = self.split_keys(&keys);
        self.state.hot.send = SendChain::new(next_epoch, own_ck);
        self.state.hot.send_rsk = own_rsk;
        // The ahead chain of `next_epoch` is this party's own computation: it
        // replaces a stale chain of the same epoch, and is added beside the
        // chains still needed (the retained chain and other ahead chains),
        // which a loss may leave un-entered (R7-07 holds at most three).
        self.state
            .hot
            .others
            .retain(|other| other.chain.epoch() != next_epoch);
        self.state.hot.others.push(OtherRecvChain {
            role: ChainRole::Ahead,
            chain: RecvChain::new(next_epoch, peer_ck)?,
            resync: Some((RecvResync::default(), peer_rsk)),
        });
        self.erase_retained();
        Ok(())
    }

    /// Erase the retained chain and every skipped row of its epoch (R7-07
    /// items 3 and 4): a further epoch secret, or the 64th frame of the
    /// current epoch, ends retention.
    pub(super) fn erase_retained(&mut self) {
        let Some(at) = self
            .state
            .hot
            .others
            .iter()
            .position(|other| other.role == ChainRole::Retained)
        else {
            return;
        };
        let epoch = self.state.hot.others[at].chain.epoch();
        self.state.hot.others.remove(at);
        self.state.hot.skipped.remove_epoch(epoch);
    }

    /// Count one accepted frame toward the retention of the current epoch
    /// (line 590): at the 64th the retained chain and its skipped rows go.
    pub(super) fn count_retained_frame(&mut self) {
        self.state.hot.counters.retention = self.state.hot.counters.retention.saturating_add(1);
        if self.state.hot.counters.retention >= RETENTION_FRAMES {
            self.erase_retained();
        }
    }

    /// The `RSK` of the live receive chain of `epoch`: the current one or an
    /// ahead chain. A retained chain has none (G14).
    pub(super) fn chain_rsk(&self, epoch: u32) -> Option<&SecretBytes<32>> {
        if self.state.hot.recv.epoch() == epoch {
            return Some(&self.state.hot.recv_rsk);
        }
        self.state
            .hot
            .others
            .iter()
            .find(|other| other.chain.epoch() == epoch)
            .and_then(|other| other.resync.as_ref().map(|(_, rsk)| rsk))
    }

    /// G13's switch-first order: a frame under cs + 1 when Proposing is the
    /// ratchet's row 15 (line 749), so a RESYNC under the ahead epoch adopts
    /// the proposal before the receipt's ack fields are read. The receive
    /// chain has advanced already (R7-07 item 2); this moves the ratchet
    /// with it (cs := epoch, Wait; the proposed chain becomes the send chain).
    pub(super) fn ratchet_switch_for(&mut self, epoch: u32) -> Result<(), CoreError> {
        let switching = self.state.cold.ratchet.as_ref().is_some_and(|ratchet| {
            ratchet.state == RatchetState::Proposing && epoch == ratchet.cs.saturating_add(1)
        });
        if switching {
            self.switch_sending(epoch)?;
            if let Some(ratchet) = self.state.cold.ratchet.as_mut() {
                ratchet.cs = epoch;
                ratchet.state = RatchetState::Wait;
            }
        }
        Ok(())
    }

    /// R7-07 item 2: the first frame taken under a chain of an epoch above the
    /// current makes that chain the current receive chain. The chain one epoch
    /// below it becomes the retained chain (its resync part and `RSK` go,
    /// G14); every chain of an epoch below that is erased (it is two or more
    /// below current, outside cs - 1 to cs + 1), and the retention count
    /// restarts. `index` names the taken chain in `others`; after frames may
    /// have been lost, the epoch below is an ahead chain, not the old current.
    pub(super) fn advance_recv_epoch(&mut self, index: usize) {
        let target = self.state.hot.others[index].chain.epoch();
        let incoming = self.state.hot.others.remove(index);
        let old = core::mem::replace(&mut self.state.hot.recv, incoming.chain);
        match incoming.resync {
            Some((recv_resync, rsk)) => {
                self.state.hot.recv_resync = recv_resync;
                self.state.hot.recv_rsk = rsk;
            }
            None => {
                self.state.hot.recv_resync = RecvResync::default();
            }
        }
        // Every chain below `target` competes for the retained slot, which is
        // `target - 1`; the rest are erased, and every skipped row of an
        // erased chain's epoch goes with it (R7-07 item 4).
        let kept = target.saturating_sub(1);
        let mut below: Vec<OtherRecvChain> = Vec::with_capacity(self.state.hot.others.len() + 1);
        below.push(OtherRecvChain { role: ChainRole::Retained, chain: old, resync: None });
        below.append(&mut self.state.hot.others);
        self.state.hot.others.clear();
        for chain in below {
            let epoch = chain.chain.epoch();
            if epoch == kept {
                self.state.hot.others.push(OtherRecvChain {
                    role: ChainRole::Retained,
                    chain: chain.chain,
                    resync: None,
                });
            } else if epoch < kept {
                self.state.hot.skipped.remove_epoch(epoch);
            }
        }
        self.state.hot.counters.retention = 0;
    }

    /// Apply the cold fields the machine returned; `None` leaves a field as it
    /// is (the frozen doc of `RatchetOutcome`). A pop erases the oldest key.
    fn apply_cold_fields(
        &mut self,
        state: Option<RatchetState>,
        cs: Option<u32>,
        rk: Option<SecretBytes<32>>,
        peer_x: Option<([u8; 32], bool)>,
        own: Option<Option<OwnSecret>>,
        pop: bool,
    ) {
        let ratchet = self.state.cold.ratchet.as_mut().expect("ratchet");
        if let Some(state) = state {
            ratchet.state = state;
        }
        if let Some(cs) = cs {
            ratchet.cs = cs;
        }
        if let Some(rk) = rk {
            ratchet.rk = rk;
        }
        if let Some((x, absorb)) = peer_x {
            ratchet.peer_x = Some(x);
            ratchet.peer_absorb = absorb;
        }
        if let Some(own) = own {
            ratchet.own = own;
        }
        if pop {
            self.state.cold.queue.pop();
        }
    }

    /// Split the five epoch values by role: this party's chain key and `RSK`,
    /// then the peer's.
    fn split_keys(
        &self,
        keys: &EpochKeys,
    ) -> (
        SecretBytes<32>,
        SecretBytes<32>,
        SecretBytes<32>,
        SecretBytes<32>,
    ) {
        let copy = |secret: &SecretBytes<32>| {
            let mut bytes = *secret.expose();
            let copy = SecretBytes::new(bytes);
            bytes.zeroize();
            copy
        };
        match self.role() {
            Role::I => (
                copy(&keys.ck_i2r),
                copy(&keys.rsk_i2r),
                copy(&keys.ck_r2i),
                copy(&keys.rsk_r2i),
            ),
            Role::R => (
                copy(&keys.ck_r2i),
                copy(&keys.rsk_r2i),
                copy(&keys.ck_i2r),
                copy(&keys.rsk_i2r),
            ),
        }
    }
}

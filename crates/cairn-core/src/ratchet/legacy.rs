//! M2's classical ratchet types, moved verbatim from `ratchet.rs` by the F0
//! oracle author (rebuild plan 2026-11-21, 1.6 "The legacy move", B4).
//!
//! Not an oracle file: F0 Stage D may change it only to wire it. M4 deletes it.
//! The items are `pub(crate)` and no longer re-exported (task C0 retired the
//! tests that imported them); the module is declared from `session.rs`, a
//! mutable file, so its deletion touches no oracle file (Stage C B8). The old `AbsorbQueue` and
//! `RatchetState` are not here: both have the same public API as the new types
//! of `ratchet.rs`, which this code now uses.

use alloc::vec;
use alloc::vec::Vec;

use cairn_primitives::{x25519, Entropy, SecretBytes};

use crate::error::{CoreError, FailureId};
use crate::ratchet::{epoch_keys, step, AbsorbQueue, EpochKeys, RatchetState};
use crate::{Fingerprint, Role};

const CADENCE_FRAMES: u32 = 32;

pub(crate) enum RatchetEvent<'a> {
    Send,
    RxData {
        epoch: u32,
    },
    RxProposal {
        epoch: u32,
        x: &'a [u8; 32],
        absorb: bool,
    },
    Limit,
}

pub(crate) enum RatchetEffect {
    SendData {
        epoch: u32,
    },
    SendProposal {
        epoch: u32,
        x: [u8; 32],
        absorb: bool,
    },
    NewEpoch(EpochKeys, u32),
    Deliver,
    Halt(FailureId),
    Refuse,
}

struct Sent {
    x: [u8; 32],
    absorb: bool,
}

pub(crate) struct Ratchet {
    role: Role,
    state: RatchetState,
    cs: u32,
    frames_sent: u32,
    force_cadence: bool,
    peer_public: [u8; 32],
    own_secret: Option<SecretBytes<32>>,
    /// Proposal this party is repeating, including the secret it must keep.
    pending: Option<(Sent, SecretBytes<32>)>,
    /// `X_c` this party sent, checked when a peer repeats it.
    sent: Option<Sent>,
    rk: SecretBytes<32>,
    fp_i: Fingerprint,
    fp_r: Fingerprint,
    th: [u8; 32],
}

impl Ratchet {
    /// Epoch 0. `own_x0` is R's secret. `peer_public` is `X_0` for I, and unused for R until a proposal arrives (R still stores its own public as the peer of a future echo).
    pub fn start(
        role: Role,
        s0: SecretBytes<32>,
        own_x0: Option<SecretBytes<32>>,
        peer_public: [u8; 32],
        fp_i: Fingerprint,
        fp_r: Fingerprint,
        th: [u8; 32],
    ) -> Result<Self, CoreError> {
        let keys = epoch_keys(s0)?;
        let rk = SecretBytes::new(*keys.rk.expose());
        drop(keys);
        let own_turn = matches!(role, Role::I);
        Ok(Self {
            role,
            state: if own_turn {
                RatchetState::Turn
            } else {
                RatchetState::Wait
            },
            cs: 0,
            frames_sent: 0,
            force_cadence: false,
            peer_public,
            own_secret: own_x0,
            pending: None,
            sent: None,
            rk,
            fp_i,
            fp_r,
            th,
        })
    }

    /// A ratchet rebuilt from a session's cold record (F0 `Session::load`,
    /// 1.9): its stored state, `cs`, `RK`, the peer's public (for R in Wait,
    /// its own `X_0`, as `start` keeps it) and its own secret. Nothing of a
    /// pending proposal is stored by a legacy session, whose cold record is
    /// the one written at creation.
    #[allow(clippy::too_many_arguments)] // every field the cold record holds
    pub fn from_cold(
        role: Role,
        state: RatchetState,
        cs: u32,
        rk: SecretBytes<32>,
        peer_public: [u8; 32],
        own_secret: Option<SecretBytes<32>>,
        fp_i: Fingerprint,
        fp_r: Fingerprint,
        th: [u8; 32],
    ) -> Self {
        Self {
            role,
            state,
            cs,
            frames_sent: 0,
            force_cadence: false,
            peer_public,
            own_secret,
            pending: None,
            sent: None,
            rk,
            fp_i,
            fp_r,
            th,
        }
    }

    pub fn state(&self) -> RatchetState {
        self.state
    }

    /// The next `Send` in `Turn` will be a proposal.
    pub fn proposal_due(&self, queue: &AbsorbQueue) -> bool {
        self.state == RatchetState::Turn && self.cadence_met(queue)
    }

    pub fn sending_epoch(&self) -> u32 {
        self.cs
    }

    fn own_turn(&self) -> bool {
        match self.role {
            Role::I => self.cs.is_multiple_of(2),
            Role::R => !self.cs.is_multiple_of(2),
        }
    }

    fn cadence_met(&self, queue: &AbsorbQueue) -> bool {
        self.force_cadence || self.frames_sent >= CADENCE_FRAMES || queue.oldest_confirmed()
    }

    fn halt(&mut self, id: FailureId) -> Result<Vec<RatchetEffect>, CoreError> {
        self.state = RatchetState::Halted;
        Ok(vec![RatchetEffect::Halt(id)])
    }

    pub fn on_event<E: Entropy>(
        &mut self,
        ev: RatchetEvent<'_>,
        queue: &mut AbsorbQueue,
        rng: Option<&mut cairn_primitives::CheckedEntropy<E>>,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        if self.state == RatchetState::Halted {
            return Ok(vec![RatchetEffect::Halt(FailureId::M10)]);
        }
        match ev {
            RatchetEvent::Limit => self.on_limit(),
            RatchetEvent::Send => self.on_send(queue, rng),
            RatchetEvent::RxData { epoch } => self.on_data(epoch),
            RatchetEvent::RxProposal { epoch, x, absorb } => {
                self.on_proposal(epoch, x, absorb, queue)
            }
        }
    }

    fn on_limit(&mut self) -> Result<Vec<RatchetEffect>, CoreError> {
        match self.state {
            RatchetState::Turn => {
                self.force_cadence = true;
                Ok(vec![RatchetEffect::Refuse])
            }
            RatchetState::Wait | RatchetState::Proposing => Ok(vec![RatchetEffect::Refuse]),
            RatchetState::Halted => Ok(vec![RatchetEffect::Halt(FailureId::M10)]),
        }
    }

    fn on_send<E: Entropy>(
        &mut self,
        queue: &mut AbsorbQueue,
        rng: Option<&mut cairn_primitives::CheckedEntropy<E>>,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        match self.state {
            RatchetState::Wait => {
                self.frames_sent = self.frames_sent.saturating_add(1);
                Ok(vec![RatchetEffect::SendData { epoch: self.cs }])
            }
            RatchetState::Proposing => {
                let pending = self.pending.as_ref().ok_or(CoreError::Halted)?;
                Ok(vec![RatchetEffect::SendProposal {
                    epoch: self.cs,
                    x: pending.0.x,
                    absorb: pending.0.absorb,
                }])
            }
            RatchetState::Turn => {
                if !self.own_turn() {
                    return self.halt(FailureId::R01);
                }
                if !self.cadence_met(queue) {
                    self.frames_sent = self.frames_sent.saturating_add(1);
                    return Ok(vec![RatchetEffect::SendData { epoch: self.cs }]);
                }
                let Some(rng) = rng else {
                    self.frames_sent = self.frames_sent.saturating_add(1);
                    return Ok(vec![RatchetEffect::SendData { epoch: self.cs }]);
                };
                self.propose(queue, rng)
            }
            RatchetState::Halted => Ok(vec![RatchetEffect::Halt(FailureId::M10)]),
        }
    }

    fn propose<E: Entropy>(
        &mut self,
        queue: &mut AbsorbQueue,
        rng: &mut cairn_primitives::CheckedEntropy<E>,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        let (secret, public) = x25519::keygen(rng).map_err(CoreError::Prim)?;
        let absorb = queue.oldest_confirmed();
        let popped = if absorb {
            let Some(item) = queue.pop() else {
                return self.halt(FailureId::R02);
            };
            Some(item)
        } else {
            None
        };
        let dh = match x25519::dh(&secret, &self.peer_public) {
            Ok(shared) => shared,
            Err(_) => return self.halt(FailureId::R03),
        };
        let next_epoch = self.cs.saturating_add(1);
        let absorbed = popped.as_ref().map(|(epoch, key)| (key, *epoch));
        let s_next = step(
            SecretBytes::new(*self.rk.expose()),
            &dh,
            &public,
            &self.peer_public,
            absorbed,
            &self.fp_i,
            &self.fp_r,
            &self.th,
            next_epoch,
        )?;
        let keys = epoch_keys(s_next)?;
        self.rk = SecretBytes::new(*keys.rk.expose());
        self.own_secret = Some(secret);
        self.pending = Some((
            Sent { x: public, absorb },
            SecretBytes::new(*self.own_secret.as_ref().unwrap().expose()),
        ));
        self.sent = Some(Sent { x: public, absorb });
        self.peer_public = public;
        self.state = RatchetState::Proposing;
        self.force_cadence = false;
        Ok(vec![
            RatchetEffect::NewEpoch(keys, next_epoch),
            RatchetEffect::SendProposal {
                epoch: self.cs,
                x: public,
                absorb,
            },
        ])
    }

    fn on_data(&mut self, epoch: u32) -> Result<Vec<RatchetEffect>, CoreError> {
        match self.state {
            RatchetState::Proposing if epoch == self.cs.saturating_add(1) => {
                self.cs = epoch;
                self.frames_sent = 0;
                self.pending = None;
                self.state = RatchetState::Wait;
                Ok(vec![RatchetEffect::Deliver])
            }
            RatchetState::Wait | RatchetState::Turn | RatchetState::Proposing
                if epoch == self.cs || (self.cs > 0 && epoch == self.cs - 1) =>
            {
                Ok(vec![RatchetEffect::Deliver])
            }
            _ => self.halt(FailureId::R01),
        }
    }

    fn on_proposal(
        &mut self,
        epoch: u32,
        x: &[u8; 32],
        absorb: bool,
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        if self.cs == 0 && epoch == u32::MAX {
            return self.halt(FailureId::R01);
        }
        match self.state {
            RatchetState::Wait => self.proposal_while_waiting(epoch, x, absorb, queue),
            RatchetState::Turn => self.proposal_on_our_turn(epoch, x, absorb),
            RatchetState::Proposing => self.proposal_while_proposing(epoch, x, absorb, queue),
            RatchetState::Halted => Ok(vec![RatchetEffect::Halt(FailureId::M10)]),
        }
    }

    fn proposal_while_waiting(
        &mut self,
        epoch: u32,
        x: &[u8; 32],
        absorb: bool,
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        if self.cs > 0 && epoch == self.cs - 1 {
            return self.halt(FailureId::R01);
        }
        if epoch != self.cs {
            return self.halt(FailureId::R01);
        }
        self.accept_proposal(x, absorb, queue)
    }

    fn proposal_on_our_turn(
        &mut self,
        epoch: u32,
        x: &[u8; 32],
        absorb: bool,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        if epoch == self.cs {
            return self.halt(FailureId::R01);
        }
        if self.cs > 0 && epoch == self.cs - 1 {
            if self.echo_matches(x, absorb) {
                return Ok(vec![RatchetEffect::Deliver]);
            }
            return self.halt(FailureId::R01);
        }
        self.halt(FailureId::R01)
    }

    fn proposal_while_proposing(
        &mut self,
        epoch: u32,
        x: &[u8; 32],
        absorb: bool,
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        let next = self.cs.saturating_add(1);
        if epoch == next {
            self.cs = next;
            self.frames_sent = 0;
            self.pending = None;
            self.state = RatchetState::Wait;
            return self.accept_proposal(x, absorb, queue);
        }
        if epoch == self.cs {
            return self.halt(FailureId::R01);
        }
        if self.cs > 0 && epoch + 1 == self.cs && self.echo_matches(x, absorb) {
            return Ok(vec![RatchetEffect::Deliver]);
        }
        if epoch + 1 == self.cs && self.echo_matches(x, absorb) {
            return Ok(vec![RatchetEffect::Deliver]);
        }
        self.halt(FailureId::R01)
    }

    fn echo_matches(&self, x: &[u8; 32], absorb: bool) -> bool {
        self.sent
            .as_ref()
            .is_some_and(|sent| sent.x == *x && sent.absorb == absorb)
    }

    fn accept_proposal(
        &mut self,
        x: &[u8; 32],
        absorb: bool,
        queue: &mut AbsorbQueue,
    ) -> Result<Vec<RatchetEffect>, CoreError> {
        if absorb && queue.is_empty() {
            return self.halt(FailureId::R02);
        }
        let secret = self.own_secret.as_ref().ok_or(CoreError::Halted)?;
        let dh = match x25519::dh(secret, x) {
            Ok(shared) => shared,
            Err(_) => return self.halt(FailureId::R03),
        };
        let popped = if absorb { queue.pop() } else { None };
        if absorb && popped.is_none() {
            return self.halt(FailureId::R02);
        }
        let next_epoch = self.cs.saturating_add(1);
        let absorbed = popped.as_ref().map(|(epoch, key)| (key, *epoch));
        let s_next = step(
            SecretBytes::new(*self.rk.expose()),
            &dh,
            x,
            &self.peer_public,
            absorbed,
            &self.fp_i,
            &self.fp_r,
            &self.th,
            next_epoch,
        )?;
        let keys = epoch_keys(s_next)?;
        self.rk = SecretBytes::new(*keys.rk.expose());
        self.peer_public = *x;
        self.own_secret = None;
        self.cs = next_epoch;
        self.frames_sent = 0;
        self.state = RatchetState::Turn;
        Ok(vec![
            RatchetEffect::NewEpoch(keys, next_epoch),
            RatchetEffect::Deliver,
        ])
    }
}

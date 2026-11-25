//! Behaviour of the §9 ratchet machine (plan 2026-11-21, 1.6.2), filled by M4a.
//!
//! The `AbsorbQueue` methods carry M2's bodies, adapted only to the
//! two-slot layout, because the M2 tests that are still on `main`
//! (`tests/ratchet.rs`, `tests/braid.rs`; their retirement in task C0 is
//! parked for the owner) and the legacy ratchet use the queue. F0 Stage D
//! owns them (they are in F0's implemented list); the F0 oracle reviewer
//! checks they are M2's.

use alloc::vec;
use alloc::vec::Vec;

use cairn_primitives::{x25519, CheckedEntropy, Entropy, PrimError, SecretBytes};

use super::{
    epoch_keys, step, AbsorbQueue, OwnSecret, QueuedKey, RatchetCold, RatchetCtx, RatchetEffect,
    RatchetEvent, RatchetOutcome, RatchetState, RefuseReason,
};
use crate::error::{CoreError, FailureId, HaltCause, RuledFailure};
use crate::session::ShowError;
use crate::{Fingerprint, Role};

impl AbsorbQueue {
    pub fn new() -> Self {
        Self {
            slots: [None, None],
        }
    }

    pub fn len(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.slots[0].is_none()
    }

    /// Refuses a third key (R-05). The key is dropped and the queue is unchanged.
    pub fn push(
        &mut self,
        epoch: u64,
        key: SecretBytes<32>,
        confirmed: bool,
    ) -> Result<(), RuledFailure> {
        let Some(free) = self.slots.iter_mut().find(|slot| slot.is_none()) else {
            return Err(RuledFailure::R05);
        };
        *free = Some(QueuedKey {
            epoch,
            key,
            confirmed,
        });
        Ok(())
    }

    /// No-op if `epoch` is absent (already popped).
    pub fn confirm(&mut self, epoch: u64) {
        if let Some(item) = self
            .slots
            .iter_mut()
            .flatten()
            .find(|item| item.epoch == epoch)
        {
            item.confirmed = true;
        }
    }

    pub fn oldest_confirmed(&self) -> bool {
        self.slots[0].as_ref().is_some_and(|item| item.confirmed)
    }

    pub fn pop(&mut self) -> Option<(u64, SecretBytes<32>)> {
        let [first, second] = &mut self.slots;
        let item = first.as_mut()?;
        // The key is moved out and its place left zero, so that the slot this
        // gives up holds no key (line 721: the popped key is erased).
        let key = core::mem::replace(&mut item.key, SecretBytes::new([0u8; 32]));
        let epoch = item.epoch;
        core::mem::swap(first, second);
        *second = None;
        Some((epoch, key))
    }
}

impl Default for AbsorbQueue {
    fn default() -> Self {
        Self::new()
    }
}

/// Cadence (a) of §9.1: "(a) it has sent 32 frames in its current sending
/// epoch" (`docs/spec/cairn-wire-v0.3.md` line 725, SHA-256
/// `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`).
const CADENCE_FRAMES: u16 = 32;

/// Where an event's epoch lies relative to `cs`. `None` when the state has no
/// row for it (line 757; ruling 8 of `stages/02_build/loop/m4a/progress.md`).
enum Rel {
    Prev,
    Same,
    Next,
}

fn rel(cs: u32, epoch: u32) -> Option<Rel> {
    if epoch == cs {
        Some(Rel::Same)
    } else if cs.checked_sub(1) == Some(epoch) {
        Some(Rel::Prev)
    } else if cs.checked_add(1) == Some(epoch) {
        Some(Rel::Next)
    } else {
        None
    }
}

/// An event under an epoch without a row of the state (ruling 8).
const NO_ROW: CoreError = CoreError::Reject(FailureId::M03);

/// An impossible stored state (ruling 11; decisions.md, M4a Stage D).
fn damaged() -> CoreError {
    CoreError::Reject(FailureId::S02)
}

fn copy(secret: &SecretBytes<32>) -> SecretBytes<32> {
    SecretBytes::new(*secret.expose())
}

/// An outcome that changes no stored field (ruling 2).
fn only(effects: Vec<RatchetEffect>) -> RatchetOutcome {
    RatchetOutcome {
        state: None,
        cs: None,
        rk: None,
        peer_x: None,
        own: None,
        pop: false,
        effects,
    }
}

/// A drop that halts: the only effect, nothing changed (ruling 1).
fn halt(cause: HaltCause) -> RatchetOutcome {
    only(vec![RatchetEffect::Halt(cause)])
}

const R01: HaltCause = HaltCause::Table(FailureId::R01);

fn oldest(queue: &AbsorbQueue) -> Option<&QueuedKey> {
    queue.slots.first().and_then(Option::as_ref)
}

/// The session's pairing values, passed through to `step`.
struct Pairing<'a> {
    fp_i: &'a Fingerprint,
    fp_r: &'a Fingerprint,
    th: &'a [u8; 32],
}

/// Pure transition of §9.2 (lines 735 to 755, R7-12, R7-14, R7-33, and the
/// rulings of `stages/02_build/loop/m4a/progress.md` and `decisions.md`).
#[allow(clippy::too_many_arguments)] // The frozen signature of plan 1.6.2.
pub(super) fn on_event<E: Entropy>(
    st: &RatchetCold,
    queue: &AbsorbQueue,
    ctx: &RatchetCtx,
    role: Role,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    ev: RatchetEvent<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    // Ruling 10: a halted state refuses every event before any other check.
    if st.state == RatchetState::Halted {
        return Err(CoreError::Halted);
    }
    // Ruling 11 (turn parity, line 701), then the fields each state's rows read.
    let own_turn = role == turn_holder(st.cs);
    let valid = match st.state {
        RatchetState::Wait => !own_turn && st.own.is_some(),
        RatchetState::Turn => own_turn && st.peer_x.is_some(),
        RatchetState::Proposing => own_turn && st.own.is_some() && st.peer_x.is_some(),
        RatchetState::Halted => false,
    };
    if !valid {
        return Err(damaged());
    }
    let pairing = Pairing { fp_i, fp_r, th };
    let c = st.cs;
    match ev {
        RatchetEvent::Send => send(st, queue, ctx, &pairing, rng),
        RatchetEvent::RxData { epoch } => match (st.state, rel(c, epoch)) {
            (_, Some(Rel::Same | Rel::Prev)) => Ok(only(vec![RatchetEffect::Deliver])),
            (RatchetState::Proposing, Some(Rel::Next)) => {
                // Line 749: the proposed chain becomes the sending chain.
                let mut out = only(vec![
                    RatchetEffect::Switched { cs: epoch },
                    RatchetEffect::Deliver,
                ]);
                out.state = Some(RatchetState::Wait);
                out.cs = Some(epoch);
                Ok(out)
            }
            _ => Err(NO_ROW),
        },
        RatchetEvent::RxProposal { epoch, x, absorb } => match (st.state, rel(c, epoch)) {
            (RatchetState::Wait, Some(Rel::Same)) => {
                accept(st, queue, &pairing, epoch, x, absorb, false)
            }
            (RatchetState::Wait, Some(Rel::Prev)) => Ok(halt(R01)),
            // Lines 744 and 752: the echo of the accepted proposal.
            (RatchetState::Turn | RatchetState::Proposing, Some(Rel::Prev)) => {
                if st.peer_x.as_ref() == Some(x) && st.peer_absorb == absorb {
                    Ok(only(vec![RatchetEffect::Deliver]))
                } else {
                    Ok(halt(R01))
                }
            }
            (RatchetState::Turn | RatchetState::Proposing, Some(Rel::Same)) => Ok(halt(R01)),
            // Line 750: cs := c + 1, then the Wait row at c + 1.
            (RatchetState::Proposing, Some(Rel::Next)) => {
                accept(st, queue, &pairing, epoch, x, absorb, true)
            }
            _ => Err(NO_ROW),
        },
    }
}

/// The SEND rows (lines 735, 740, 741, 742, 747, 748, 754 as amended).
fn send<E: Entropy>(
    st: &RatchetCold,
    queue: &AbsorbQueue,
    ctx: &RatchetCtx,
    pairing: &Pairing<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    match st.state {
        RatchetState::Wait if ctx.limit => Ok(only(vec![RatchetEffect::Refuse(
            RefuseReason::WaitingForPeer,
        )])),
        RatchetState::Wait => Ok(only(vec![RatchetEffect::SendData])),
        // Line 748 and R7-33: repeat the same proposal, at LIMIT too.
        RatchetState::Proposing => {
            let own = st.own.as_ref().ok_or_else(damaged)?;
            Ok(only(vec![RatchetEffect::SendProposal {
                x: own.public,
                absorb: own.absorb,
            }]))
        }
        RatchetState::Turn => propose(st, queue, ctx, pairing, rng),
        RatchetState::Halted => Err(CoreError::Halted),
    }
}

/// Turn/SEND (lines 741, 742, 747; R7-12, R7-14, R7-33; rulings 6 and 7).
fn propose<E: Entropy>(
    st: &RatchetCold,
    queue: &AbsorbQueue,
    ctx: &RatchetCtx,
    pairing: &Pairing<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    // R7-12: no proposal is ever due at c = 2^32 - 1.
    let Some(next) = st.cs.checked_add(1) else {
        return Ok(only(vec![if ctx.limit {
            RatchetEffect::Refuse(RefuseReason::RePairInPerson)
        } else {
            RatchetEffect::SendData
        }]));
    };
    let due = ctx.limit || ctx.frames_in_epoch >= CADENCE_FRAMES || queue.oldest_confirmed();
    if !due {
        return Ok(only(vec![RatchetEffect::SendData]));
    }
    let rng_failed = || {
        let error = RatchetEffect::ShowError(ShowError::RatchetRngFailed);
        // R-04 sends DATA instead; at LIMIT nothing is sealed (R7-33 re-review).
        only(if ctx.limit {
            vec![error]
        } else {
            vec![RatchetEffect::SendData, error]
        })
    };
    // Ruling 6: with `rng_ok` false nothing is drawn.
    let Some(source) = rng.filter(|_| ctx.rng_ok) else {
        return Ok(rng_failed());
    };
    let Ok((x, public)) = x25519::keygen(source) else {
        return Ok(rng_failed());
    };
    let peer_x = st.peer_x.as_ref().ok_or_else(damaged)?;
    // A stored X_c with an all-zero output passed no guard of line 737: damaged.
    let dh = x25519::dh(&x, peer_x).map_err(|_| damaged())?;
    // Line 723: absorb only the oldest key, and only when it is confirmed.
    let absorbed = oldest(queue).filter(|item| item.confirmed);
    let s_next = step(
        copy(&st.rk),
        &dh,
        &public,
        peer_x,
        absorbed.map(|item| (&item.key, item.epoch)),
        pairing.fp_i,
        pairing.fp_r,
        pairing.th,
        next,
    )?;
    drop(dh);
    let keys = epoch_keys(s_next)?;
    let rk = copy(&keys.rk);
    let absorb = absorbed.is_some();
    // Room for every effect: a vector that moved would free the old buffer
    // with the new epoch's keys still in it.
    let mut effects = Vec::with_capacity(3);
    effects.push(RatchetEffect::Stepped {
        next_epoch: next,
        keys,
    });
    if let Some(item) = absorbed {
        effects.push(RatchetEffect::Popped {
            braid_epoch: item.epoch,
        });
    }
    effects.push(RatchetEffect::SendProposal { x: public, absorb });
    let mut out = only(effects);
    out.state = Some(RatchetState::Proposing);
    // RK_c is replaced by RK_(c+1) and the popped key erased in this commit.
    out.rk = Some(rk);
    out.own = Some(Some(OwnSecret { x, public, absorb }));
    out.pop = absorb;
    Ok(out)
}

/// The Wait row for RX_P(c, X, a) (lines 737, 738; R7-12; ruling 9). `switched`:
/// it follows Proposing/RX_P(c) (line 750), whose `cs := c` comes first.
fn accept(
    st: &RatchetCold,
    queue: &AbsorbQueue,
    pairing: &Pairing<'_>,
    c: u32,
    x: &[u8; 32],
    absorb: bool,
    switched: bool,
) -> Result<RatchetOutcome, CoreError> {
    // Ruling 9: R-06, then R-02, then R-03; nothing computed before them.
    let Some(next) = c.checked_add(1) else {
        return Ok(halt(HaltCause::Ruled(RuledFailure::R06)));
    };
    let absorbed = match (absorb, oldest(queue)) {
        (false, _) => None,
        (true, Some(item)) => Some(item),
        (true, None) => return Ok(halt(HaltCause::Table(FailureId::R02))),
    };
    let own = st.own.as_ref().ok_or_else(damaged)?;
    let dh = match x25519::dh(&own.x, x) {
        Ok(dh) => dh,
        Err(PrimError::InvalidPublicKey) => {
            return Ok(halt(HaltCause::Table(FailureId::R03)));
        }
        Err(e) => return Err(CoreError::Prim(e)),
    };
    let s_next = step(
        copy(&st.rk),
        &dh,
        x,
        &own.public,
        absorbed.map(|item| (&item.key, item.epoch)),
        pairing.fp_i,
        pairing.fp_r,
        pairing.th,
        next,
    )?;
    drop(dh);
    let keys = epoch_keys(s_next)?;
    let rk = copy(&keys.rk);
    let mut effects = Vec::with_capacity(5);
    if switched {
        effects.push(RatchetEffect::Switched { cs: c });
    }
    effects.push(RatchetEffect::Stepped {
        next_epoch: next,
        keys,
    });
    effects.push(RatchetEffect::Switched { cs: next });
    if let Some(item) = absorbed {
        effects.push(RatchetEffect::Popped {
            braid_epoch: item.epoch,
        });
    }
    effects.push(RatchetEffect::Deliver);
    let mut out = only(effects);
    out.state = Some(RatchetState::Turn);
    out.cs = Some(next);
    // RK_c replaced, x_c erased, the popped key erased: one commit (line 737).
    out.rk = Some(rk);
    out.peer_x = Some((*x, absorb));
    out.own = Some(None);
    out.pop = absorb;
    Ok(out)
}

/// The turn holder of epoch `c` (line 701): I when c is even, R when c is odd.
pub(super) fn turn_holder(c: u32) -> Role {
    if c.is_multiple_of(2) {
        Role::I
    } else {
        Role::R
    }
}

//! Behaviour of the §9 ratchet machine (plan 2026-11-21, 1.6.2). Filled by M4.
//!
//! The `AbsorbQueue` methods carry M2's bodies, adapted only to the
//! two-slot layout, because the M2 tests that are still on `main`
//! (`tests/ratchet.rs`, `tests/braid.rs`; their retirement in task C0 is
//! parked for the owner) and the legacy ratchet use the queue. F0 Stage D
//! owns them (they are in F0's implemented list); the F0 oracle reviewer
//! checks they are M2's.

use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};

use super::{AbsorbQueue, QueuedKey, RatchetCold, RatchetCtx, RatchetEvent, RatchetOutcome};
use crate::error::{CoreError, RuledFailure};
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
        let item = self.slots[0].take()?;
        self.slots[0] = self.slots[1].take();
        Some((item.epoch, item.key))
    }
}

impl Default for AbsorbQueue {
    fn default() -> Self {
        Self::new()
    }
}

/// M4 fills this (rows of §9.2, R7-12, R7-14, R7-33).
#[allow(clippy::too_many_arguments)]
pub(super) fn on_event<E: Entropy>(
    _st: &RatchetCold,
    _queue: &AbsorbQueue,
    _ctx: &RatchetCtx,
    _role: Role,
    _fp_i: &Fingerprint,
    _fp_r: &Fingerprint,
    _th: &[u8; 32],
    _ev: RatchetEvent<'_>,
    _rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    Err(CoreError::NotImplemented)
}

/// Placeholder until M4 (it cannot return `Result`): always `Role::I`.
pub(super) fn turn_holder(_c: u32) -> Role {
    Role::I
}

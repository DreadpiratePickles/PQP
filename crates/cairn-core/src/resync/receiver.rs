//! Behaviour of the §7.6 receiver and its window (plan 2026-11-21, 1.6.1).
//! Filled by M3. Functions that cannot return `Result` return the placeholder
//! their doc comment names; no caller relies on it before M3.

use cairn_primitives::SecretBytes;

use super::{RecvResync, ResyncParams, ResyncReceipt, WindowHit, WindowTags};
use crate::error::{CoreError, FailureId};
use crate::frame::ResyncFields;

impl WindowTags {
    pub fn build(
        _p: &ResyncParams,
        _rsk: &SecretBytes<32>,
        _b: u32,
        _st: &RecvResync,
    ) -> Result<Self, CoreError> {
        Err(CoreError::NotImplemented)
    }

    pub fn lookup(&self, tag: [u8; 4]) -> impl Iterator<Item = WindowHit> + '_ {
        self.tags
            .iter()
            .filter(move |(held, _)| *held == tag)
            .map(|(_, hit)| *hit)
    }

    pub fn len(&self) -> usize {
        self.tags.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// Derivations made by `build`, for v10 and m3-jump-walk-bound.
    pub fn expands(&self) -> u64 {
        self.expands
    }
}

/// M3 fills it.
pub(super) fn on_resync(
    _p: &ResyncParams,
    _st: &RecvResync,
    _chain_epoch: u32,
    _b: u32,
    _hit: WindowHit,
    _fields: &ResyncFields,
) -> Result<(RecvResync, ResyncReceipt), FailureId> {
    // `FailureId` has no "not implemented"; M-07 is the refusal this returns
    // until M3, and the session skeleton never calls it.
    Err(FailureId::M07)
}

/// Placeholder until M3: `st` unchanged.
pub(super) fn on_resync_entry_dropped(st: &RecvResync, _block: u32) -> RecvResync {
    *st
}

/// Placeholder until M3: `st` unchanged.
pub(super) fn on_message_frame(st: &RecvResync, _frame_block: u32) -> RecvResync {
    *st
}

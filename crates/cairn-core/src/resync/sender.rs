//! Behaviour of the §7.6 sender (plan 2026-11-21, 1.6.1). Filled by M3.
//!
//! The `ReplyLimiter` methods are M2's bodies, moved verbatim by the F0 oracle
//! author and adapted only to the R7-24 field names (`last_now` is
//! `reference_ms`, `next_ok` is `next_ok_ms`; B9), so that
//! `m3_limiter_schedule_anomalies_and_reset` keeps passing; M3 replaces them
//! with R7-24's behaviour. Every other function here is a placeholder: those
//! that cannot return `Result` return the value their doc comment names, and
//! no caller relies on it before M3.

use super::{
    DecisionPoint, LastResync, MessageGate, ReplyLimiter, Report, ResyncDecision, ResyncParams,
    RuleSet, SendResync, SendResyncRam, SendView,
};
use crate::error::CoreError;

const FIRST_GAP_MS: u64 = 60_000;
const HOUR_MS: u64 = 3_600_000;
/// After a 960 second gap the next gap is one hour (§7.6's listed times).
const GAP_BEFORE_HOUR_MS: u64 = 960_000;

impl ReplyLimiter {
    pub fn new() -> Self {
        Self {
            interval_ms: FIRST_GAP_MS,
            next_ok_ms: None,
            reference_ms: None,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// `true` when a reply is allowed. Time that repeats, moves backwards or wraps grants nothing.
    pub fn allow(&mut self, monotonic_ms: u64) -> bool {
        if let Some(last) = self.reference_ms {
            if monotonic_ms <= last {
                return false;
            }
        }
        if let Some(next) = self.next_ok_ms {
            if monotonic_ms < next {
                return false;
            }
        }
        let wait = self.interval_ms;
        self.interval_ms = if wait >= GAP_BEFORE_HOUR_MS {
            HOUR_MS
        } else {
            wait.saturating_mul(2)
        };
        self.next_ok_ms = Some(monotonic_ms.saturating_add(wait));
        self.reference_ms = Some(monotonic_ms);
        true
    }
}

impl Default for ReplyLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl ResyncParams {
    /// Placeholder until M3: every field 0.
    pub fn spec() -> Self {
        Self {
            entries_per_block: 0,
            cap: 0,
            headroom_top: 0,
            window: 0,
            stale: 0,
            behind: 0,
            max_block: 0,
        }
    }

    /// `Err(CoreError::Reject(FailureId::S02))` unless cap >= 4, 3 <= stale < cap,
    /// cap + 2 <= headroom_top, window == headroom_top + 1, behind >= 1,
    /// max_block > headroom_top. M3 fills it.
    pub fn scaled(
        _entries_per_block: u32,
        _cap: u32,
        _headroom_top: u32,
        _stale: u32,
        _behind: u32,
        _max_block: u32,
    ) -> Result<Self, CoreError> {
        Err(CoreError::NotImplemented)
    }
}

/// Placeholder until M3: `MessageGate::Spent`.
pub(super) fn gate(_p: &ResyncParams, _v: &SendView, _st: &SendResync) -> MessageGate {
    MessageGate::Spent
}

/// Placeholder until M3: `false`.
pub(super) fn is_capped(_p: &ResyncParams, _v: &SendView, _st: &SendResync) -> bool {
    false
}

/// Placeholder until M3: `None`.
pub(super) fn fresh_block(_p: &ResyncParams, _v: &SendView, _st: &SendResync) -> Option<u32> {
    None
}

/// Placeholder until M3: `ResyncDecision::Nothing`.
pub(super) fn decide(
    _p: &ResyncParams,
    _v: &SendView,
    _st: &SendResync,
    _ram: &SendResyncRam,
    _report: Report,
    _owed: RuleSet,
    _at: DecisionPoint,
) -> ResyncDecision {
    ResyncDecision::Nothing
}

/// Placeholder until M3: `st` unchanged.
pub(super) fn sealed(st: &SendResync, _block: u32, _last: LastResync) -> SendResync {
    st.clone()
}

/// Placeholder until M3: `st` unchanged.
pub(super) fn message_sealed(st: &SendResync) -> SendResync {
    st.clone()
}

/// Placeholder until M3: `st` unchanged.
pub(super) fn on_peer_ack(st: &SendResync, _ack: Report, _sending_epoch: u32) -> SendResync {
    st.clone()
}

/// Placeholder until M3: `acked` is `u32::MAX`, a value G14 never produces.
pub(super) fn chain_replaced() -> SendResync {
    SendResync {
        announced: 0,
        last: None,
        sealed_since: false,
        acked: u32::MAX,
    }
}

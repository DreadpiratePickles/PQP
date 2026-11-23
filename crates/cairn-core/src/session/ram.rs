//! The RAM half of a session (plan 2026-11-21, 1.1 "RAM only", 1.5). Not
//! frozen (Stage C B9, a recorded deviation from 1.6's file table): no test
//! reads these types, and F0 Stage D and later milestones add RAM fields here.

use alloc::vec::Vec;

use super::Diagnostics;
use crate::braid::BraidRam;
use crate::resync::{ReplyLimiter, SendResyncRam, WindowTags};

/// RAM only, rebuilt by `Session::load` (1.1 "RAM only"). Look-ahead entries
/// and `BK_(b+2)` live inside each `RecvChain`. Not read by any conformance
/// test.
#[allow(dead_code)] // skeleton: F0 Stage D builds it
pub(crate) struct SessionRam {
    /// R7-26 (iii): a halting commit that failed.
    pub(crate) halted: bool,
    /// G1 RAM of the current sending chain (G8 boot due, heard, rules (f), (g)).
    pub(crate) send_resync: SendResyncRam,
    /// Window tags of each live receive chain, current first (G12).
    pub(crate) windows: Vec<WindowTags>,
    /// R7-24.
    pub(crate) limiter: ReplyLimiter,
    /// R7-16 user request, ACK obligations, reassembler and chunker.
    pub(crate) braid: Option<BraidRam>,
    /// §13 counts.
    pub(crate) diagnostics: Diagnostics,
}

/// RAM-only changes of one call, applied only after its commit succeeded (1.5).
/// F0 uses `halted`, `limiter_reset` and the two counts; M3 the rest.
#[allow(dead_code)] // send_resync and rebuild_windows: M3
pub(crate) struct RamDelta {
    pub(crate) halted: bool,
    pub(crate) send_resync: Option<SendResyncRam>,
    pub(crate) rebuild_windows: bool,
    pub(crate) limiter_reset: bool,
    pub(crate) aead_failures: u32,
    pub(crate) invalid_plaintexts: u32,
}

impl RamDelta {
    /// No RAM change.
    pub(crate) fn none() -> Self {
        Self {
            halted: false,
            send_resync: None,
            rebuild_windows: false,
            limiter_reset: false,
            aead_failures: 0,
            invalid_plaintexts: 0,
        }
    }
}

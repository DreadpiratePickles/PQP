//! The persisted state of one session and its RAM half (plan 2026-11-21,
//! 1.1, 1.6.4). Types only; protected from the F0 Stage C commit on.
//!
//! `SessionState` is what the version-2 codec encodes: `hot` into the hot
//! record (record id 2s+1), `cold` into the cold record (2s+2). The store adds
//! the cold key, slot and generation to the hot plaintext itself; the core
//! never encodes them. `SessionRam` is rebuilt at load and never stored.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use super::Diagnostics;
use crate::braid::{BraidCold, BraidHot, BraidRam};
use crate::chain::{RecvChain, SendChain};
use crate::ratchet::{AbsorbQueue, RatchetCold};
use crate::resync::{RecvResync, ReplyLimiter, SendResync, SendResyncRam, WindowTags};
use crate::skipped::Skipped;
use crate::{Fingerprint, Role};

pub struct SessionState {
    pub hot: HotState,
    pub cold: ColdState,
}

/// Hot fields, in the byte order of the record (1.1, 1.3).
pub struct HotState {
    /// The current sending chain (M2 layout, first in the record).
    pub send: SendChain,
    pub send_resync: SendResync,
    pub send_rsk: SecretBytes<32>,
    /// Present exactly in Proposing (cross-record check, 1.3).
    pub proposed: Option<ProposedChain>,
    /// The current receive chain (R7-07 item 1; M2 layout).
    pub recv: RecvChain,
    pub recv_resync: RecvResync,
    pub recv_rsk: SecretBytes<32>,
    /// The retained chain and the ahead chains, at most 2 in all, at most one retained.
    pub others: Vec<OtherRecvChain>,
    pub counters: SessionCounters,
    pub skipped: Skipped,
}

/// G1 last paragraph, §9.1: its keys, position (0, 0), `send_lease` 0, A = 0
/// and nothing else.
pub struct ProposedChain {
    pub epoch: u32,
    pub chain_key: SecretBytes<32>,
    pub rsk: SecretBytes<32>,
}

pub struct OtherRecvChain {
    pub role: ChainRole,
    pub chain: RecvChain,
    /// Ahead chains only: their resync part and `RSK` (a retained chain has none, G14).
    pub resync: Option<(RecvResync, SecretBytes<32>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChainRole {
    Retained,
    Ahead,
}

/// No `Default` (N13): `halted` is set only by the constructors and the decoder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionCounters {
    pub halted: bool,
    /// Rule (a) cadence count; zero at a sending-epoch change (R7-25).
    pub cadence_a: u16,
    /// Retention count (R7-07); zero when a chain becomes current.
    pub retention: u16,
    pub braid: BraidHot,
}

/// Cold fields (1.1).
pub struct ColdState {
    pub role: Role,
    pub th: [u8; 32],
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
    /// `None` only for sessions made by the legacy constructors (1.9).
    pub ratchet: Option<RatchetCold>,
    pub queue: AbsorbQueue,
    /// `None` only for sessions made by the legacy constructors (1.9).
    pub braid: Option<BraidCold>,
}

/// RAM only, rebuilt by `Session::load` (1.1 "RAM only"). Look-ahead entries
/// and `BK_(b+2)` live inside each `RecvChain`. Not read by any conformance
/// test; the F0 oracle author proposes to the Stage C reviewer that this type
/// and `RamDelta` stay outside the frozen set, so Stage D can add RAM fields.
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
#[allow(dead_code)] // skeleton: F0 Stage D builds it
pub(crate) struct RamDelta {
    pub(crate) halted: bool,
    pub(crate) send_resync: Option<SendResyncRam>,
    pub(crate) rebuild_windows: bool,
    pub(crate) limiter_reset: bool,
    pub(crate) aead_failures: u32,
    pub(crate) invalid_plaintexts: u32,
}

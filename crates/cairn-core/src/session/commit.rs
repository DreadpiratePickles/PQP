//! The single commit, then release (plan 2026-11-21, 1.4, 1.4a, 1.5).
//!
//! With `node.rs`, this is the only file of `cairn-core` that calls the store
//! (D-1; unit `f0-store-touched-only-in-commit-and-node`). F0 Stage D fills it;
//! the bodies below are the skeleton's `NotImplemented`.

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy};
use cairn_store::{Medium, Store};
use zeroize::Zeroizing;

use super::notice::Released;
use super::state::RamDelta;
use super::Session;
use crate::audit::AuditEvent;
use crate::error::{CoreError, FailureId, HaltCause};

/// One path's next records and what it releases (1.5).
#[allow(dead_code)] // skeleton: F0 Stage D builds it
pub(crate) struct Staged {
    /// The encoded hot record after the event.
    pub(crate) hot: Zeroizing<Vec<u8>>,
    /// The encoded cold record, only when it changes (§8 commit step 2).
    pub(crate) cold: Option<Zeroizing<Vec<u8>>>,
    /// Typed changes to apply to `self.state` after the commit.
    pub(crate) delta: StateDelta,
    /// RAM-only changes, applied only on success.
    pub(crate) ram: RamDelta,
    /// Completed Braid epoch: reseeding hot commit (§8, Decision r3).
    pub(crate) reseed: bool,
    /// This commit stores Halted (R7-26).
    pub(crate) halts: bool,
    /// What the caller gets on success.
    pub(crate) release: Released,
    /// Emitted only after the commit returned `Ok` (N6).
    pub(crate) audit: Vec<AuditEvent>,
}

/// Typed changes to `SessionState` (1.5, N5): entries erased, chains advanced
/// or replaced, counters, and the machines' outcomes, which own their new
/// secrets by value. F0 Stage D defines its fields; this file stays mutable.
#[allow(dead_code)] // skeleton: F0 Stage D builds it
pub(crate) struct StateDelta {}

impl Session {
    /// The only function of cairn-core outside node.rs that writes the store.
    /// On Ok: store committed, then `delta` applied to `self.state` by moves,
    /// RAM delta applied, audit events emitted, `release` returned.
    /// On Err: `self.state` unchanged; see 1.5 and 1.4a for the error mapping.
    #[allow(dead_code)] // skeleton: F0 Stage D wires every path through it
    pub(crate) fn commit_and_release<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _staged: Staged,
        _rng: Option<&mut CheckedEntropy<E>>,
        _on_fail: FailureId,
    ) -> Result<Released, CoreError> {
        Err(CoreError::NotImplemented)
    }

    /// R7-26 (ii): a commit of its own storing Halted, before any other action.
    #[allow(dead_code)] // skeleton: F0 Stage D wires it
    pub(crate) fn halt_commit<M: Medium>(
        &mut self,
        _store: &mut Store<M>,
        _cause: HaltCause,
    ) -> Result<(), CoreError> {
        Err(CoreError::NotImplemented)
    }
}

/// The only caller of `Store::load_session` (1.4a). Maps every `StoreError`
/// to `CoreError::Store(e)` unchanged.
#[allow(dead_code)] // skeleton: F0 Stage D wires `Session::load` through it
pub(crate) fn read_records<M: Medium>(
    _store: &Store<M>,
    _index: u8,
) -> Result<crate::codec::Records, CoreError> {
    Err(CoreError::NotImplemented)
}

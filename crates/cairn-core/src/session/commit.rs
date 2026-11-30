//! The single commit, then release (plan 2026-11-21, 1.4, 1.4a, 1.5).
//!
//! With `node.rs`, this is the only file of `cairn-core` that calls the store
//! (D-1; unit `f0-store-touched-only-in-commit-and-node`): session creation,
//! `read_records` (the only caller of `load_session`), `commit_and_release`
//! (every commit of the new API), `halt_commit`, and, in `test-hooks` builds
//! only, M2's commit of the legacy calls.
//!
//! F0 stages a commit by changing `self.state` in place after the caller took
//! a zeroizing copy of the encoded hot record; on any failure the caller
//! decodes that copy back, so `encode_state()` is unchanged (unit
//! `f0-ram-equals-store-after-failed-commit`). `StateDelta` is therefore empty
//! in F0 (decision of 2026-11-23, decisions.md); M3 to M5 may give it fields.

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store, StoreError};
use zeroize::Zeroizing;

use super::create::CreateAs;
use super::notice::Released;
use super::ram::RamDelta;
use super::{place, ColdState, Session};
use crate::audit::{Audit, AuditEvent};
use crate::codec;
use crate::error::{CoreError, FailureId, HaltCause, RuledFailure};
use crate::resync::SendResyncRam;
use crate::Fingerprint;

/// One path's next records and what it releases (1.5).
pub(crate) struct Staged {
    /// The encoded hot record after the event.
    pub(crate) hot: Zeroizing<Vec<u8>>,
    /// The encoded cold record, only when it changes (§8 commit step 2).
    pub(crate) cold: Option<Zeroizing<Vec<u8>>>,
    /// Typed changes to apply to `self.state` after the commit (empty in F0:
    /// the state is changed in place, see the module comment).
    #[allow(dead_code)] // F0 stages in place; M3 to M5 may carry typed changes here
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

/// The state as it was before a call (1.5): the hot record, the cold record
/// once the ratchet changes it, and the RAM the call changes. The records
/// hold keys and are wiped when dropped.
pub(crate) struct Undo {
    hot: Zeroizing<Vec<u8>>,
    cold: Option<Zeroizing<Vec<u8>>>,
    sync: SendResyncRam,
    cold_dirty: bool,
}

impl Undo {
    /// Keep the cold record of `cold`, unless an earlier one is kept.
    pub(super) fn save_cold(&mut self, cold: &ColdState) -> Result<(), CoreError> {
        if self.cold.is_none() {
            self.cold = Some(codec::encode_cold(cold)?);
        }
        Ok(())
    }
}

/// Typed changes to `SessionState` (1.5, N5). Empty in F0 (module comment).
pub(crate) struct StateDelta {}

/// Where a new session's records go (§8 Session creation, §6.4).
pub(crate) struct CreateHow {
    pub(crate) index: u8,
    pub(crate) peer: Fingerprint,
    pub(crate) status: SessionStatus,
    pub(crate) how: CreateAs,
}

/// The creation commit (§8 Session creation) of `hot` and `cold`.
pub(crate) fn create_records<M: Medium, E: Entropy>(
    store: &mut Store<M>,
    create: &CreateHow,
    hot: &[u8],
    cold: &[u8],
    rng: &mut CheckedEntropy<E>,
) -> Result<(), CoreError> {
    let CreateHow {
        index,
        peer,
        status,
        how,
    } = *create;
    match how {
        CreateAs::Fresh => store.create_session(index, peer, status, hot, cold, rng),
        CreateAs::Beside if status == SessionStatus::Pending => {
            store.create_pending_beside(index, peer, hot, cold, rng)
        }
        CreateAs::Beside => Err(StoreError::Parse),
        CreateAs::Replacing(old) => {
            store.create_replacing(index, old, peer, status, hot, cold, rng)
        }
    }
    .map_err(CoreError::Store)
}

impl Session {
    /// The state now, to put back if this call fails before its commit.
    pub(super) fn undo_point(&self) -> Result<Undo, CoreError> {
        Ok(Undo {
            hot: self.snapshot()?,
            cold: None,
            sync: self.sync,
            cold_dirty: self.cold_dirty,
        })
    }

    /// Put the state back as `undo` holds it. A copy that does not decode
    /// (never expected: it was encoded from a valid state) halts the session
    /// in RAM rather than leave it changed.
    pub(super) fn roll_back(&mut self, undo: Undo) {
        // R7-C11 (INB-19): a body staged for a receipt commit that did not
        // return is dropped; the held body and its mark are untouched.
        self.drop_incoming();
        self.restore(&undo.hot);
        if let Some(cold) = &undo.cold {
            self.restore_cold(cold);
        }
        self.sync = undo.sync;
        self.cold_dirty = undo.cold_dirty;
    }

    fn restore_cold(&mut self, before: &[u8]) {
        match codec::decode_cold(before) {
            Ok(cold) => place::put_cold(&mut self.state.cold, cold),
            Err(_) => self.ram_halt = true,
        }
    }

    /// The only function of cairn-core outside node.rs that commits for the
    /// new API. On Ok: store committed, RAM delta applied, audit events
    /// emitted, `release` returned. On Err nothing is released and no event
    /// is emitted, and the caller puts the state back (module comment):
    ///
    /// - a store already stopped: `Store(e)` without trying (1.4a);
    /// - a commit that stopped the store (it may have written): `Reject(on_fail)`
    ///   (M-08 on a send path, M-09 on a receive path), and `self` is halted
    ///   in RAM if the commit was halting (R7-26 (iii));
    /// - a refusal that wrote nothing: `Store(e)`.
    pub(crate) fn commit_and_release<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        staged: Staged,
        rng: Option<&mut CheckedEntropy<E>>,
        on_fail: FailureId,
        audit: &mut dyn Audit,
    ) -> Result<Released, CoreError> {
        let Staged {
            hot,
            cold,
            delta: _,
            ram,
            reseed,
            halts,
            release,
            audit: events,
        } = staged;
        if let Some(stopped) = store.poisoned() {
            self.drop_incoming();
            return Err(CoreError::Store(stopped));
        }
        // R7-C11 (draft §8.6.3): the held body rides in every commit until
        // its mark; the first commit after the mark writes the record
        // without it.
        let hot = match self.hot_with_body(hot) {
            Ok(hot) => hot,
            Err(error) => {
                self.drop_incoming();
                return Err(error);
            }
        };
        let rng = if reseed { rng } else { None };
        let wrote_cold = cold.is_some();
        let cold = cold.as_ref().map(|bytes| bytes.as_slice());
        match store.commit_session::<E>(self.index, &hot, cold, rng) {
            Ok(()) => {
                if wrote_cold {
                    self.cold_dirty = false;
                }
                self.body_committed();
                self.apply_ram(ram);
                for event in events {
                    audit.event(event);
                }
                Ok(release)
            }
            Err(error) => {
                self.drop_incoming();
                if store.poisoned().is_some() {
                    if halts {
                        self.ram_halt = true;
                    }
                    Err(CoreError::Reject(on_fail))
                } else {
                    Err(CoreError::Store(error))
                }
            }
        }
    }

    fn apply_ram(&mut self, ram: RamDelta) {
        if ram.halted {
            self.ram_halt = true;
        }
        if ram.limiter_reset {
            self.limiter.reset();
        }
        let d = &mut self.diagnostics;
        d.aead_failures = d.aead_failures.saturating_add(ram.aead_failures);
        d.invalid_plaintexts = d.invalid_plaintexts.saturating_add(ram.invalid_plaintexts);
    }

    /// R7-26 (ii): a commit of its own storing Halted, before any other
    /// action; hot only. It never reseeds: `E` is the type of the node's one
    /// entropy source (threat T7), named by the caller, and nothing is drawn. On failure the hot state is put back and, if the
    /// store stopped, the session is halted in RAM (`Reject(M08)`).
    pub(crate) fn halt_commit<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        _cause: HaltCause,
    ) -> Result<(), CoreError> {
        let before = self.snapshot()?;
        self.state.hot.counters.halted = true;
        let result = self
            .stage_hot(Vec::new(), Vec::new(), true)
            .and_then(|staged| {
                self.commit_and_release::<M, E>(
                    store,
                    staged,
                    None,
                    FailureId::M08,
                    &mut crate::audit::NoAudit,
                )
            });
        match result {
            Ok(_) => {
                self.status = SessionStatus::Halted;
                Ok(())
            }
            Err(error) => {
                self.restore(&before);
                Err(error)
            }
        }
    }

    /// R7-C11 (draft §8.6.3 item 6): the node's own hot commit at `tick` for
    /// a session holding a marked body, whatever its state. Commits the
    /// state as it is, so it writes the record without the body and, on
    /// success, wipes the body. Never for a session halted in RAM (the
    /// caller checks). On failure nothing changed and the body stays.
    pub(crate) fn commit_removal<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
    ) -> Result<(), CoreError> {
        let staged = self.stage_hot(Vec::new(), Vec::new(), false)?;
        self.commit_and_release::<M, E>(
            store,
            staged,
            None,
            FailureId::M08,
            &mut crate::audit::NoAudit,
        )
        .map(drop)
    }

    /// R7-16 (conformance hook): `key` into the absorb queue by a commit of
    /// the hot and the cold record. A third key is R-05, a halt of its own.
    #[cfg_attr(not(feature = "test-hooks"), allow(dead_code))] // only the conformance hook calls it
    pub(crate) fn push_queued_key<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        epoch: u64,
        key: SecretBytes<32>,
        confirmed: bool,
    ) -> Result<(), CoreError> {
        let before = codec::encode_cold(&self.state.cold)?;
        if self.state.cold.queue.push(epoch, key, confirmed).is_err() {
            let cause = HaltCause::Ruled(RuledFailure::R05);
            self.halt_commit::<M, E>(store, cause)?;
            return Err(CoreError::HaltedBy(cause));
        }
        let result = self
            .stage_hot(Vec::new(), Vec::new(), false)
            .and_then(|mut staged| {
                staged.cold = Some(codec::encode_cold(&self.state.cold)?);
                self.commit_and_release::<M, E>(
                    store,
                    staged,
                    None,
                    FailureId::M08,
                    &mut crate::audit::NoAudit,
                )
            });
        match result {
            Ok(_) => Ok(()),
            Err(error) => {
                self.restore_cold(&before);
                Err(error)
            }
        }
    }

    /// The cold record, only when it changed since the last commit that wrote
    /// it (§8 commit step 2).
    pub(super) fn changed_cold(&self) -> Result<Option<Zeroizing<Vec<u8>>>, CoreError> {
        if !self.cold_dirty {
            return Ok(None);
        }
        codec::encode_cold(&self.state.cold).map(Some)
    }

    /// M2's commit of the hot record (legacy adapters, 1.9), with the cold
    /// record when the ratchet changed it, so the two never disagree. `lease`, when
    /// given, raises the chain's lease in RAM before the record is encoded,
    /// so this commit and every later one writes it: no later commit writes
    /// an older lease back (ruling G3, invariant I3). The lease is raised
    /// even when the commit then fails, because the store may hold it; a
    /// higher lease only skips entries. M2's error mapping: a medium error
    /// is `Reject(on_medium)`, any other `Store(e)`.
    #[cfg(feature = "test-hooks")]
    pub(super) fn legacy_commit<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        lease: Option<u32>,
        on_medium: FailureId,
    ) -> Result<(), CoreError> {
        if let Some(lease) = lease {
            self.state.hot.send.raise_lease(lease);
        }
        let hot = self.hot_with_body(codec::encode_hot(&self.state.hot)?)?;
        let cold = self.changed_cold()?;
        let cold = cold.as_ref().map(|bytes| bytes.as_slice());
        match store.commit_session::<E>(self.index, &hot, cold, None) {
            Ok(()) => {}
            Err(error) => {
                // R7-C11 (INB-19): a staged body whose commit did not return
                // is dropped, as on every other commit path.
                self.drop_incoming();
                return Err(match error {
                    StoreError::Medium(_) => CoreError::Reject(on_medium),
                    other => CoreError::Store(other),
                });
            }
        }
        self.cold_dirty = false;
        self.body_committed();
        Ok(())
    }
}

/// The only caller of `Store::load_session` (1.4a). Maps every `StoreError`
/// to `CoreError::Store(e)` unchanged. Both plaintexts hold keys and are
/// wiped when dropped.
pub(crate) fn read_records<M: Medium>(
    store: &Store<M>,
    index: u8,
) -> Result<codec::Records, CoreError> {
    let (hot, cold) = store.load_session(index).map_err(CoreError::Store)?;
    Ok((Zeroizing::new(hot), Zeroizing::new(cold)))
}

/// Test fixture only (ruling F0-D1, decisions.md 2026-11-29, second run): the
/// store's format, for `session/inbox_guard_tests.rs`, which rule D-1 keeps
/// from calling the store itself. Not in any non-test build.
#[cfg(test)]
pub(super) fn test_format_keeping<M: Medium, E: Entropy>(
    medium: M,
    rng: &mut CheckedEntropy<E>,
) -> Result<Store<M>, cairn_store::KeptMedium<M>> {
    Store::format_keeping(medium, rng)
}

/// Test fixture only (as above): one commit of slot `index`, as given.
#[cfg(test)]
pub(super) fn test_commit_session<M: Medium, E: Entropy>(
    store: &mut Store<M>,
    index: u8,
    hot: &[u8],
    cold: Option<&[u8]>,
    reseed: Option<&mut CheckedEntropy<E>>,
) -> Result<(), StoreError> {
    store.commit_session::<E>(index, hot, cold, reseed)
}

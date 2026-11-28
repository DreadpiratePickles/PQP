//! Conformance hooks (plan 2026-11-21, 4.1; Q-7), compiled only with the
//! feature `test-hooks`.

use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, Store};

use core::sync::atomic::AtomicBool;

use super::Session;
use crate::error::CoreError;

/// Conformance only; never enabled by a product crate. While set, the next
/// frame that opens (AEAD-Open succeeds) is refused with M-07 before any
/// commit, and the flag clears. It forces the rolled-back refusal that no
/// valid state reaches (review S1A-2).
pub static TEST_REFUSE_AFTER_OPEN: AtomicBool = AtomicBool::new(false);

impl Session {
    /// Conformance only; never enabled by a product crate.
    /// R7-26 (ii): a halt that no frame caused, through `halt_commit`.
    /// The last argument is the node's single entropy source, as every other
    /// entry point takes it (threat T7). A halt commit never reseeds, so
    /// nothing is drawn; the argument gives the commit its concrete `E`
    /// (oracle correction of 2026-11-23, `stages/00_design/output/decisions.md`).
    /// The implementer threads it through `halt_commit`.
    pub fn test_halt_now<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        cause: crate::error::HaltCause,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        self.halt_commit::<M, E>(store, cause)
    }

    /// Conformance only; never enabled by a product crate.
    /// R7-16: place a key in the absorb queue through a normal commit (no
    /// input reaches a third key). A third key is R-05: the halt is committed
    /// on its own and `HaltedBy(Ruled(R05))` returned. The last argument is
    /// the node's entropy source, as for `test_halt_now`: it names `E`, and
    /// the commit does not reseed, so nothing is drawn.
    pub fn test_push_queued_key<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        epoch: u64,
        key: [u8; 32],
        confirmed: bool,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        self.push_queued_key::<M, E>(store, epoch, SecretBytes::new(key), confirmed)
    }
}

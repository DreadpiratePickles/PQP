//! The one place a checked entropy source is constructed (threat T7).
//!
//! The platform supplies an [`cairn_primitives::Entropy`]. Every later draw
//! goes through the value returned here.

use cairn_primitives::{CheckedEntropy, Entropy};

/// Wrap the platform source. This is the only `CheckedEntropy::new` in the core.
pub fn wrap<E: Entropy>(source: E) -> CheckedEntropy<E> {
    CheckedEntropy::new(source)
}

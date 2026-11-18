use crate::PrimError;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

/// A source of random bytes supplied by the platform (a hardware RNG on the
/// device, a seeded generator in tests). The crate never reads an operating
/// system RNG itself.
pub trait Entropy {
    /// Fills `out` completely, or returns an error and leaves `out` unspecified.
    ///
    /// # Errors
    /// [`PrimError::Entropy`] when the source cannot produce `out.len()` bytes.
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError>;
}

/// Draws shorter than this are not screened: a short constant draw is not
/// evidence of a stuck source.
const MIN_SCREENED_LEN: usize = 16;
/// Digests of earlier draws kept for the repeat check.
const HISTORY: usize = 8;

/// Wraps an [`Entropy`] source and refuses output that looks stuck: a draw of
/// 16 or more bytes in which every byte is equal, or a draw identical to one of
/// the last eight draws. On refusal the buffer is wiped and
/// [`PrimError::Entropy`] is returned.
///
/// This is a sanity check against a broken source, not a randomness test.
pub struct CheckedEntropy<E: Entropy> {
    inner: E,
    seen: [[u8; 32]; HISTORY],
    stored: usize,
    next_slot: usize,
}

impl<E: Entropy> CheckedEntropy<E> {
    /// Wraps `inner` with an empty history.
    #[must_use]
    pub fn new(inner: E) -> Self {
        CheckedEntropy {
            inner,
            seen: [[0u8; 32]; HISTORY],
            stored: 0,
            next_slot: 0,
        }
    }
}

impl<E: Entropy> Entropy for CheckedEntropy<E> {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        if let Err(e) = self.inner.fill(out) {
            out.zeroize();
            return Err(e);
        }
        if out.len() < MIN_SCREENED_LEN {
            return Ok(());
        }
        let first = out[0];
        let all_equal = out.iter().fold(0u8, |acc, b| acc | (b ^ first)) == 0;
        let digest: [u8; 32] = Sha256::digest(&*out).into();
        let mut repeated = false;
        for old in &self.seen[..self.stored] {
            repeated |= bool::from(old.ct_eq(&digest));
        }
        if all_equal || repeated {
            out.zeroize();
            return Err(PrimError::Entropy);
        }
        self.seen[self.next_slot] = digest;
        self.next_slot = (self.next_slot + 1) % HISTORY;
        self.stored = (self.stored + 1).min(HISTORY);
        Ok(())
    }
}

impl<E: Entropy> Drop for CheckedEntropy<E> {
    fn drop(&mut self) {
        self.seen.zeroize();
    }
}

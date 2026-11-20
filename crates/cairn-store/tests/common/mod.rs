//! Shared deterministic entropy for the store tests.

use cairn_primitives::{CheckedEntropy, Entropy, PrimError};

pub struct SeqEntropy {
    pub next: u128,
}

impl SeqEntropy {
    pub fn new(start: u128) -> Self {
        Self { next: start }
    }
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            let bytes = state.to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
            state = state
                .wrapping_mul(0x6C62_272E_EB0B_7A5D)
                .wrapping_add(0x9E37);
        }
        Ok(())
    }
}

/// Used by the behavioural tests; the power-loss suite does not construct it.
#[allow(dead_code)]
pub struct FailEntropy;

impl Entropy for FailEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        out.fill(0);
        Err(PrimError::Entropy)
    }
}

pub fn entropy(start: u128) -> CheckedEntropy<SeqEntropy> {
    CheckedEntropy::new(SeqEntropy::new(start))
}

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x11; 32];
    out[0] = n;
    out[31] = n.wrapping_mul(9).wrapping_add(1);
    out
}

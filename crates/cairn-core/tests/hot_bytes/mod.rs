//! Reading and rewriting the stored hot record of session 0, shared by the M2
//! tests and the node tests (moved from `m2_support`, unchanged).
#![allow(dead_code)]

use cairn_primitives::{Entropy, PrimError};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

pub struct SeqEntropy {
    pub next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

pub type St = Store<MemMedium>;

/// The hot plaintext of session 0 as the store holds it.
pub fn hot(store: &St) -> Vec<u8> {
    store.load_session(0).unwrap().0
}

/// Replace the hot record of session 0.
pub fn put_hot(store: &mut St, hot: &[u8]) {
    store
        .commit_session::<SeqEntropy>(0, hot, None, None)
        .unwrap();
}

/// Offsets of the version-1 hot record, sending chain first.
pub mod at {
    pub const SEND_BLOCK: usize = 5;
    pub const SEND_INDEX: usize = 9;
    pub const SEND_ENTERED: usize = 10;
    pub const SEND_LEASE: usize = 11;
    pub const SEND_COUNT: usize = 47;
}

/// A fresh hot record rewritten so that the sending chain has used every
/// entry of `block` and holds `lease`.
pub fn hot_with_spent_block(fresh: &[u8], block: u32, lease: u32) -> Vec<u8> {
    let mut record = fresh.to_vec();
    assert_eq!(record[at::SEND_COUNT], 0, "a fresh chain holds no entry");
    record[at::SEND_BLOCK..at::SEND_BLOCK + 4].copy_from_slice(&block.to_be_bytes());
    record[at::SEND_INDEX] = 32;
    record[at::SEND_ENTERED] = 1;
    record[at::SEND_LEASE..at::SEND_LEASE + 4].copy_from_slice(&lease.to_be_bytes());
    record
}

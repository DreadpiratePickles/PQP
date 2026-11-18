//! Shared helpers for the integration tests (not a test target itself).
#![allow(dead_code)]

use cairn_primitives::{Entropy, PrimError};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

pub fn vector_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors")
        .join(name)
}

/// Reads a vector file and asserts its SHA-256 appears on the file's row of
/// `SOURCE.md`, so a changed vector file fails until a human re-records it.
pub fn load_vectors(name: &str) -> Value {
    let bytes = std::fs::read(vector_path(name)).expect("vector file readable");
    let digest = hex::encode(Sha256::digest(&bytes));
    let source = std::fs::read_to_string(vector_path("SOURCE.md")).expect("SOURCE.md readable");
    let row = source
        .lines()
        .find(|l| l.starts_with(&format!("| `{name}`")))
        .unwrap_or_else(|| panic!("{name} has no row in SOURCE.md"));
    assert!(
        row.contains(&digest),
        "{name}: SHA-256 {digest} is not recorded in SOURCE.md"
    );
    serde_json::from_slice(&bytes).expect("vector file is JSON")
}

pub fn unhex(v: &Value) -> Vec<u8> {
    hex::decode(v.as_str().expect("hex string")).expect("valid hex")
}

pub fn arr<const N: usize>(v: &Value) -> [u8; N] {
    unhex(v).try_into().expect("expected length")
}

/// Entropy that replays fixed bytes, for known-answer tests.
pub struct FixedEntropy {
    bytes: Vec<u8>,
    pos: usize,
}

impl FixedEntropy {
    pub fn new(bytes: &[u8]) -> Self {
        FixedEntropy {
            bytes: bytes.to_vec(),
            pos: 0,
        }
    }
}

impl Entropy for FixedEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        let end = self.pos + out.len();
        if end > self.bytes.len() {
            return Err(PrimError::Entropy);
        }
        out.copy_from_slice(&self.bytes[self.pos..end]);
        self.pos = end;
        Ok(())
    }
}

/// Entropy that returns one repeated byte.
pub struct ConstEntropy(pub u8);

impl Entropy for ConstEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        out.fill(self.0);
        Ok(())
    }
}

/// Entropy that always fails.
pub struct FailingEntropy;

impl Entropy for FailingEntropy {
    fn fill(&mut self, _out: &mut [u8]) -> Result<(), PrimError> {
        Err(PrimError::Entropy)
    }
}

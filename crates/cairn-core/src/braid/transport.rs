//! The §11 binding of the Braid: header checks, routing, the reassembler and
//! the emitting chunker (plan 2026-11-21, 1.6.3). M5 fills it. Functions that
//! cannot return `Result` return the placeholder their doc comment names.

use alloc::vec::Vec;
use cairn_chunk::{Chunker, Reassembler};

use super::{BraidCold, ObjectKind};
use crate::error::{CoreError, FailureId};

/// One `cairn_chunk::Reassembler` with `max_objects = 2` (line 979) and the
/// emitting chunker.
#[allow(dead_code)] // skeleton: M5 reads the fields
pub struct Transport {
    pub(crate) reassembler: Reassembler,
    pub(crate) chunker: Option<Chunker>,
}

pub enum Pushed<'a> {
    Incomplete,
    Completed(&'a [u8]),
    Duplicate,
    Late,
}

pub enum Classified {
    Expected { epoch: u64, kind: ObjectKind },
    LateObject { epoch: u64, kind: ObjectKind },
    Other,
}

/// The fixed §11 chunk header fields (`object_id`, `k`, `index`, `object_len`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChunkHeader {
    pub object_id: u16,
    pub k: u8,
    pub index: u8,
    pub object_len: u16,
}

/// R7-18 order: C-01, C-02, C-03, C-04, C-06 (header), then state routing,
/// then C-05, C-07 (reassembler). `FailureId` has no "not implemented": until
/// M5 this returns C-01.
pub fn check_header(_chunk: &[u8]) -> Result<ChunkHeader, FailureId> {
    Err(FailureId::C01)
}

/// Placeholder until M5: `Classified::Other`.
pub fn classify(_st: &BraidCold, _header: &ChunkHeader) -> Classified {
    Classified::Other
}

impl Transport {
    /// Placeholder until M5: an empty reassembler for two objects, no chunker.
    pub fn new() -> Self {
        Self {
            reassembler: Reassembler::new(2),
            chunker: None,
        }
    }

    /// C-05, C-07; C-08 duplicate. Until M5 this returns C-05.
    pub fn push<'a>(&'a mut self, _chunk: &[u8]) -> Result<Pushed<'a>, FailureId> {
        Err(FailureId::C05)
    }

    /// Epoch advance, halt (line 979). Placeholder until M5: does nothing.
    pub fn discard_all(&mut self) {}

    pub fn chunk_at(
        &mut self,
        _object_id: u16,
        _object: &[u8],
        _payload: usize,
        _index: u8,
    ) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::NotImplemented)
    }
}

impl Default for Transport {
    fn default() -> Self {
        Self::new()
    }
}

/// R7-17, line 975. Placeholder until M5: 0.
pub fn payload_len(_profile_payload: usize, _object_len: usize) -> usize {
    0
}

/// Placeholder until M5: 0.
pub(super) fn object_id(_epoch: u64, _kind: ObjectKind) -> u16 {
    0
}

/// Placeholder until M5: `(0, ObjectKind::Hdr)`.
pub(super) fn object_kind_of(_object_id: u16) -> (u16, ObjectKind) {
    (0, ObjectKind::Hdr)
}

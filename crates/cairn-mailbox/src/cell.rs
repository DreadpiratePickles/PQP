//! The cell envelope (draft section 3, ruling R7-C10). Skeleton.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

/// The three values derived from a queue's `queue_secret` (draft section 3.1).
#[derive(Debug)]
pub struct CellKeys {
    send_cap: SecretBytes<32>,
    k_env: SecretBytes<32>,
    k_nonce: SecretBytes<32>,
}

/// A queue's two public parameters, both fixed for its whole life (draft
/// section 3.2): the AAD is built from exactly these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QueueShape {
    pub send_id: [u8; 16],
    pub cell_len: u16,
}

/// Why `CellKeys::derive` refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeriveError {
    NotImplemented,
    Primitive,
}

/// Why `seal_cell` refused. Nothing is returned with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SealError {
    NotImplemented,
    /// `cell_len` below the draft's smallest (212).
    CellLen,
    /// The frame is shorter than 21 or longer than `cell_len - 30` bytes.
    FrameLen,
    Primitive,
}

/// The envelope failure rows of draft section 8.2. Each one deletes the cell
/// at the relay and delivers nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenError {
    NotImplemented,
    /// E-01: the cell's length is not the queue's `cell_len`.
    E01,
    /// E-02: AEAD-Open failed.
    E02,
    /// E-03: `frame_len` out of range, or a padding byte not zero.
    E03,
}

impl CellKeys {
    /// `send_cap`, `k_env` and `k_nonce` from `queue_secret` (draft section 3.1).
    ///
    /// # Errors
    /// Not implemented in the skeleton.
    pub fn derive(_queue_secret: &SecretBytes<32>) -> Result<CellKeys, DeriveError> {
        Err(DeriveError::NotImplemented)
    }

    #[must_use]
    pub fn send_cap(&self) -> &SecretBytes<32> {
        &self.send_cap
    }

    #[must_use]
    pub fn k_env(&self) -> &SecretBytes<32> {
        &self.k_env
    }

    #[must_use]
    pub fn k_nonce(&self) -> &SecretBytes<32> {
        &self.k_nonce
    }
}

/// `SHA-256(send-verifier label || send_cap)`. Placeholder: all zero bytes
/// until built.
#[must_use]
pub fn send_verifier(_send_cap: &SecretBytes<32>) -> [u8; 32] {
    [0; 32]
}

/// `SHA-256(recv-verifier label || recv_cap)`. Placeholder: all zero bytes
/// until built.
#[must_use]
pub fn recv_verifier(_recv_cap: &SecretBytes<32>) -> [u8; 32] {
    [0; 32]
}

/// SHA-256 of a whole cell (the relay's deduplication key and the DELETE
/// digest, draft section 4.2). Placeholder: all zero bytes until built.
#[must_use]
pub fn cell_digest(_cell: &[u8]) -> [u8; 32] {
    [0; 32]
}

/// Seals one section 7 frame into a cell of exactly `shape.cell_len` bytes.
///
/// # Errors
/// Not implemented in the skeleton.
pub fn seal_cell(
    _keys: &CellKeys,
    _shape: &QueueShape,
    _frame: &[u8],
) -> Result<Vec<u8>, SealError> {
    Err(SealError::NotImplemented)
}

/// Opens a cell, checking in the order of draft section 3.3: length (E-01),
/// AEAD-Open (E-02), `frame_len` and padding (E-03). Returns the frame.
///
/// # Errors
/// Not implemented in the skeleton.
pub fn open_cell(
    _keys: &CellKeys,
    _shape: &QueueShape,
    _cell: &[u8],
) -> Result<Vec<u8>, OpenError> {
    Err(OpenError::NotImplemented)
}

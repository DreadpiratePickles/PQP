//! The cell envelope (draft section 3, ruling R7-C10).
//!
//! Experimental: do not rely on this for safety.

use alloc::vec;
use alloc::vec::Vec;
use cairn_primitives::{aead, hash, hkdf_expand_sha256, hmac_sha256, SecretBytes};
use zeroize::Zeroize;

// Labels: ruling R7-C10 item 1 (the table of six), draft section 3.1 and 3.2.
/// HKDF info for `send_cap` (R7-C10 item 1, row 1).
const LABEL_SEND_CAP: &[u8] = b"cairn/v1/mbx/send-cap";
/// HKDF info for `k_env` (R7-C10 item 1, row 2).
const LABEL_ENVELOPE: &[u8] = b"cairn/v1/mbx/envelope";
/// HKDF info for `k_nonce` (R7-C10 item 1, row 3).
const LABEL_CELL_NONCE: &[u8] = b"cairn/v1/mbx/cell-nonce";
/// SHA-256 domain of `send_verifier` (R7-C10 item 1, row 4; item 3).
const LABEL_SEND_VERIFIER: &[u8] = b"cairn/v1/mbx/send-verifier";
/// SHA-256 domain of `recv_verifier` (R7-C10 item 1, row 5; item 3).
const LABEL_RECV_VERIFIER: &[u8] = b"cairn/v1/mbx/recv-verifier";
/// AEAD associated-data domain (R7-C10 item 1, row 6; item 5).
const LABEL_CELL_AAD: &[u8] = b"cairn/v1/mbx/cell-aad";

/// Nonce bytes at the front of a cell (R7-C10 item 4: "`nonce` (12 bytes)").
const NONCE_LEN: usize = 12;
/// AES-256-GCM-SIV tag bytes at the end of a cell (R7-C10 item 4: "the 16-byte tag").
const TAG_LEN: usize = 16;
/// Bytes the cell spends beyond the ciphertext: nonce and tag (R7-C10 item 4:
/// the ciphertext is `cell_len - 28` bytes).
const NONCE_AND_TAG_LEN: usize = NONCE_LEN + TAG_LEN;
/// The `frame_len` field of the plaintext (R7-C10 item 4: "`frame_len` u16").
const FRAME_LEN_FIELD: usize = 2;
/// Overhead of a cell around a frame: nonce, tag and the length field
/// (R7-C10 item 8: "30 bytes of overhead"; item 4: a frame is at most
/// `cell_len - 30`).
pub const CELL_OVERHEAD: usize = NONCE_AND_TAG_LEN + FRAME_LEN_FIELD;
/// The shortest frame a cell may hold (R7-C10 item 4: "21 to `cell_len - 30` bytes").
pub const MIN_FRAME_LEN: usize = 21;
/// The smallest `cell_len` (R7-C10 item 8: "at least 212").
const MIN_CELL_LEN: usize = 212;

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
    Primitive,
}

/// Why `seal_cell` refused. Nothing is returned with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SealError {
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
    /// E-01: the cell's length is not the queue's `cell_len`.
    E01,
    /// E-02: AEAD-Open failed.
    E02,
    /// E-03: `frame_len` out of range, or a padding byte not zero.
    E03,
}

impl CellKeys {
    /// `send_cap`, `k_env` and `k_nonce` from `queue_secret` (draft section 3.1):
    /// each `Expand(queue_secret, info, 32)` with the info of R7-C10 item 1.
    ///
    /// # Errors
    /// `DeriveError::Primitive` when the key derivation refuses (not reachable
    /// for a 32-byte output).
    pub fn derive(queue_secret: &SecretBytes<32>) -> Result<CellKeys, DeriveError> {
        Ok(CellKeys {
            send_cap: expand32(queue_secret, LABEL_SEND_CAP)?,
            k_env: expand32(queue_secret, LABEL_ENVELOPE)?,
            k_nonce: expand32(queue_secret, LABEL_CELL_NONCE)?,
        })
    }

    #[must_use]
    pub fn send_cap(&self) -> &SecretBytes<32> {
        &self.send_cap
    }

    /// Public because the frozen oracle units read it (review S1B-9); nothing
    /// else outside this module needs it.
    #[must_use]
    pub fn k_env(&self) -> &SecretBytes<32> {
        &self.k_env
    }

    /// Public because the frozen oracle units read it (review S1B-9); nothing
    /// else outside this module needs it.
    #[must_use]
    pub fn k_nonce(&self) -> &SecretBytes<32> {
        &self.k_nonce
    }
}

/// `Expand(prk, info, 32)` into a wiped-on-drop value; the local buffer is wiped too.
fn expand32(prk: &SecretBytes<32>, info: &[u8]) -> Result<SecretBytes<32>, DeriveError> {
    let mut out = [0u8; 32];
    let result = hkdf_expand_sha256(prk, info, &mut out);
    let value = SecretBytes::new(out);
    out.zeroize();
    result.map_err(|_| DeriveError::Primitive)?;
    Ok(value)
}

/// `SHA-256(send-verifier label || send_cap)` (R7-C10 item 3).
#[must_use]
pub fn send_verifier(send_cap: &SecretBytes<32>) -> [u8; 32] {
    hash::sha256(&[LABEL_SEND_VERIFIER, send_cap.expose()])
}

/// `SHA-256(recv-verifier label || recv_cap)` (R7-C10 item 3).
#[must_use]
pub fn recv_verifier(recv_cap: &SecretBytes<32>) -> [u8; 32] {
    hash::sha256(&[LABEL_RECV_VERIFIER, recv_cap.expose()])
}

/// SHA-256 of a whole cell (the relay's deduplication key and the DELETE
/// digest, draft section 4.2).
#[must_use]
pub fn cell_digest(cell: &[u8]) -> [u8; 32] {
    hash::sha256(&[cell])
}

/// The associated data: `cell-aad label || send_id || u16(cell_len)`
/// (R7-C10 item 5; integers are big-endian as everywhere in v0.3).
fn cell_aad(shape: &QueueShape) -> Vec<u8> {
    let mut aad = Vec::with_capacity(LABEL_CELL_AAD.len() + 16 + 2);
    aad.extend_from_slice(LABEL_CELL_AAD);
    aad.extend_from_slice(&shape.send_id);
    aad.extend_from_slice(&shape.cell_len.to_be_bytes());
    aad
}

/// The largest frame a cell of `cell_len` holds: `cell_len - 30` (R7-C10 item 4).
fn max_frame_len(cell_len: u16) -> usize {
    usize::from(cell_len).saturating_sub(CELL_OVERHEAD)
}

/// Seals one section 7 frame into a cell of exactly `shape.cell_len` bytes
/// (R7-C10 item 4): `nonce || ciphertext || tag`, the nonce being the first 12
/// bytes of `HMAC(k_nonce, LP(frame))` with `LP(x) = u32(len(x)) || x`
/// (v0.3 section 1).
///
/// # Errors
/// `CellLen` for a `cell_len` below 212, `FrameLen` for a frame under 21 or
/// over `cell_len - 30` bytes, `Primitive` if a primitive refuses. Nothing is
/// returned with an error.
pub fn seal_cell(keys: &CellKeys, shape: &QueueShape, frame: &[u8]) -> Result<Vec<u8>, SealError> {
    let cell_len = usize::from(shape.cell_len);
    if cell_len < MIN_CELL_LEN {
        return Err(SealError::CellLen);
    }
    if frame.len() < MIN_FRAME_LEN || frame.len() > max_frame_len(shape.cell_len) {
        return Err(SealError::FrameLen);
    }
    let frame_len = u16::try_from(frame.len()).map_err(|_| SealError::FrameLen)?;
    let frame_len_prefix = u32::try_from(frame.len()).map_err(|_| SealError::FrameLen)?;

    let mut lp_frame = Vec::with_capacity(4 + frame.len());
    lp_frame.extend_from_slice(&frame_len_prefix.to_be_bytes());
    lp_frame.extend_from_slice(frame);
    let mac = hmac_sha256(keys.k_nonce.expose(), &lp_frame).map_err(|_| SealError::Primitive)?;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(mac.get(..NONCE_LEN).ok_or(SealError::Primitive)?);

    // Plaintext: frame_len, frame, zero padding to cell_len - 28 in all.
    let plaintext_len = cell_len - NONCE_AND_TAG_LEN;
    let mut plaintext = vec![0u8; plaintext_len];
    plaintext
        .get_mut(..FRAME_LEN_FIELD)
        .ok_or(SealError::Primitive)?
        .copy_from_slice(&frame_len.to_be_bytes());
    plaintext
        .get_mut(FRAME_LEN_FIELD..FRAME_LEN_FIELD + frame.len())
        .ok_or(SealError::Primitive)?
        .copy_from_slice(frame);

    let sealed = aead::try_seal(&keys.k_env, &nonce, &cell_aad(shape), &plaintext)
        .map_err(|_| SealError::Primitive)?;
    let mut cell = Vec::with_capacity(cell_len);
    cell.extend_from_slice(&nonce);
    cell.extend_from_slice(&sealed);
    if cell.len() != cell_len {
        return Err(SealError::Primitive);
    }
    Ok(cell)
}

/// Opens a cell, checking in the order of draft section 3.3 and R7-C10 item 7:
/// length (E-01), AEAD-Open (E-02), `frame_len` and padding (E-03). Returns the
/// frame. The nonce is not recomputed (decision 4b of the oracle session).
///
/// # Errors
/// `E01`, `E02` or `E03`; nothing is returned with an error.
pub fn open_cell(keys: &CellKeys, shape: &QueueShape, cell: &[u8]) -> Result<Vec<u8>, OpenError> {
    if cell.len() != usize::from(shape.cell_len) {
        return Err(OpenError::E01);
    }
    let nonce_bytes = cell.get(..NONCE_LEN).ok_or(OpenError::E02)?;
    let sealed = cell.get(NONCE_LEN..).ok_or(OpenError::E02)?;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(nonce_bytes);
    let plaintext =
        aead::open(&keys.k_env, &nonce, &cell_aad(shape), sealed).map_err(|_| OpenError::E02)?;

    let prefix = plaintext.get(..FRAME_LEN_FIELD).ok_or(OpenError::E03)?;
    let frame_len = usize::from(u16::from_be_bytes([
        *prefix.first().ok_or(OpenError::E03)?,
        *prefix.get(1).ok_or(OpenError::E03)?,
    ]));
    if frame_len < MIN_FRAME_LEN || frame_len > max_frame_len(shape.cell_len) {
        return Err(OpenError::E03);
    }
    let frame_end = FRAME_LEN_FIELD + frame_len;
    let frame = plaintext
        .get(FRAME_LEN_FIELD..frame_end)
        .ok_or(OpenError::E03)?;
    let padding = plaintext.get(frame_end..).ok_or(OpenError::E03)?;
    if padding.iter().any(|b| *b != 0) {
        return Err(OpenError::E03);
    }
    Ok(frame.to_vec())
}

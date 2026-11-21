//! Wrap-key slots and the one-way ratchet (§8).
//!
//! A slot is the 50-byte frame "wrap key slot". Its check is the first 8 bytes
//! of SHA-256 over the label `cairn/v1/store/slot`, then record_id, generation
//! and the key, each in the frame's big-endian layout. A torn slot fails the
//! check and is ignored.
//!
//! ```text
//! wk_(g+1) = Expand(wk_g, "cairn/v1/store/next", 32)                         ordinary
//! wk_(g+1) = Expand(HKDF-Extract(salt = wk_g, IKM = 32 fresh bytes), same)   reseed
//! cold key = Expand(wk_(g+1), "cairn/v1/store/cold", 32)
//! ```

use cairn_primitives::{
    hash::sha256, hkdf_expand_sha256, hkdf_extract_sha256, CheckedEntropy, Entropy, SecretBytes,
};
use zeroize::Zeroize;

use crate::StoreError;

/// Byte length of "Frame: wrap key slot" (§8). Conformance tests compare this
/// with the specification's Total line.
pub const KEY_SLOT_LEN: usize = 50;

const LABEL_SLOT: &[u8] = b"cairn/v1/store/slot";
const LABEL_NEXT: &[u8] = b"cairn/v1/store/next";
const LABEL_COLD: &[u8] = b"cairn/v1/store/cold";
const CHECK_LEN: usize = 8;

/// A slot whose check matched.
pub struct DecodedSlot {
    pub record_id: u16,
    pub generation: u64,
    pub key: SecretBytes<32>,
}

/// Programmable image of one wrap-key slot.
#[must_use]
pub fn encode_slot(record_id: u16, generation: u64, key: &SecretBytes<32>) -> [u8; KEY_SLOT_LEN] {
    let mut slot = [0u8; KEY_SLOT_LEN];
    slot[0..2].copy_from_slice(&record_id.to_be_bytes());
    slot[2..10].copy_from_slice(&generation.to_be_bytes());
    slot[10..42].copy_from_slice(key.expose());
    slot[42..50].copy_from_slice(&check(record_id, generation, key));
    slot
}

/// `None` when `bytes` is the wrong length or the check does not match.
/// The key copy is wiped on failure.
#[must_use]
pub fn decode_slot(bytes: &[u8]) -> Option<DecodedSlot> {
    if bytes.len() != KEY_SLOT_LEN {
        return None;
    }
    let record_id = u16::from_be_bytes([bytes[0], bytes[1]]);
    let mut gen_bytes = [0u8; 8];
    gen_bytes.copy_from_slice(&bytes[2..10]);
    let generation = u64::from_be_bytes(gen_bytes);
    let mut key_bytes = [0u8; 32];
    key_bytes.copy_from_slice(&bytes[10..42]);
    let key = SecretBytes::new(key_bytes);
    key_bytes.zeroize();
    let expected = check(record_id, generation, &key);
    if !eq8(&expected, &bytes[42..50]) {
        return None;
    }
    Some(DecodedSlot {
        record_id,
        generation,
        key,
    })
}

fn check(record_id: u16, generation: u64, key: &SecretBytes<32>) -> [u8; CHECK_LEN] {
    let hash = sha256(&[
        LABEL_SLOT,
        &record_id.to_be_bytes(),
        &generation.to_be_bytes(),
        key.expose(),
    ]);
    let mut out = [0u8; CHECK_LEN];
    out.copy_from_slice(&hash[..CHECK_LEN]);
    out
}

fn eq8(a: &[u8], b: &[u8]) -> bool {
    if a.len() != CHECK_LEN || b.len() != CHECK_LEN {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..CHECK_LEN {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub(crate) fn copy_key(key: &SecretBytes<32>) -> SecretBytes<32> {
    SecretBytes::new(*key.expose())
}

pub(crate) fn draw32<E: Entropy>(
    rng: &mut CheckedEntropy<E>,
) -> Result<SecretBytes<32>, StoreError> {
    let mut buf = [0u8; 32];
    if rng.fill(&mut buf).is_err() {
        buf.zeroize();
        return Err(StoreError::Entropy);
    }
    let secret = SecretBytes::new(buf);
    buf.zeroize();
    Ok(secret)
}

fn expand_to_key(prk: &SecretBytes<32>, info: &[u8]) -> Result<SecretBytes<32>, StoreError> {
    let mut out = [0u8; 32];
    if hkdf_expand_sha256(prk, info, &mut out).is_err() {
        out.zeroize();
        return Err(StoreError::Parse);
    }
    let secret = SecretBytes::new(out);
    out.zeroize();
    Ok(secret)
}

/// Ordinary step: `Expand(wk, "cairn/v1/store/next", 32)`.
pub(crate) fn ratchet_ordinary(wk: &SecretBytes<32>) -> Result<SecretBytes<32>, StoreError> {
    expand_to_key(wk, LABEL_NEXT)
}

/// Reseeding step. `ikm` is 32 fresh bytes; the caller wipes it.
pub(crate) fn ratchet_reseed(
    wk: &SecretBytes<32>,
    ikm: &[u8; 32],
) -> Result<SecretBytes<32>, StoreError> {
    let prk = hkdf_extract_sha256(wk.expose(), ikm);
    expand_to_key(&prk, LABEL_NEXT)
}

/// Cold-record key written with hot generation g+1: `Expand(wk_(g+1), "cairn/v1/store/cold", 32)`.
pub(crate) fn derive_cold(wk_next: &SecretBytes<32>) -> Result<SecretBytes<32>, StoreError> {
    expand_to_key(wk_next, LABEL_COLD)
}

/// Next wrapping key. A failed reseed draw falls back to the ordinary step (§8).
pub(crate) fn next_wrapping<E: Entropy>(
    wk: &SecretBytes<32>,
    reseed: Option<&mut CheckedEntropy<E>>,
) -> Result<SecretBytes<32>, StoreError> {
    let Some(rng) = reseed else {
        return ratchet_ordinary(wk);
    };
    let mut ikm = [0u8; 32];
    if rng.fill(&mut ikm).is_err() {
        ikm.zeroize();
        return ratchet_ordinary(wk);
    }
    let next = ratchet_reseed(wk, &ikm);
    ikm.zeroize();
    next
}

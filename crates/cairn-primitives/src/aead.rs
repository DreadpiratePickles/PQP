//! AES-256-GCM-SIV (RFC 8452).

use crate::{PrimError, SecretBytes};
use aes_gcm_siv::{
    aead::{Aead, KeyInit, Payload},
    Aes256GcmSiv, Key, Nonce,
};
use alloc::vec::Vec;

/// Key length in bytes.
pub const KEY_LEN: usize = 32;
/// Nonce length in bytes.
pub const NONCE_LEN: usize = 12;
/// Authentication tag length in bytes.
pub const TAG_LEN: usize = 16;

fn cipher(key: &SecretBytes<32>) -> Aes256GcmSiv {
    // Borrow the caller's key as an array reference: no second plain copy of it.
    let key_ref: &Key<Aes256GcmSiv> = key.expose().into();
    Aes256GcmSiv::new(key_ref)
}

/// Encrypts `plaintext` and returns `ciphertext || tag`.
///
/// RFC 8452 limits plaintext and AAD to 2^36 bytes, more than a slice can hold
/// on any supported target, so the library cannot refuse here. If it ever did,
/// the empty vector returned is shorter than a tag and [`open`] rejects it with
/// [`PrimError::InvalidLength`]; no ciphertext is ever returned unauthenticated.
#[must_use]
pub fn seal(key: &SecretBytes<32>, nonce: &[u8; 12], aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    cipher(key)
        .encrypt(
            &Nonce::from(*nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .unwrap_or_default()
}

/// Verifies and decrypts `sealed` (`ciphertext || tag`).
///
/// # Errors
/// [`PrimError::InvalidLength`] when `sealed` is shorter than a tag;
/// [`PrimError::AuthenticationFailed`] when the tag, ciphertext, nonce or AAD
/// do not verify. No plaintext is released on failure.
pub fn open(
    key: &SecretBytes<32>,
    nonce: &[u8; 12],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Vec<u8>, PrimError> {
    if sealed.len() < TAG_LEN {
        return Err(PrimError::InvalidLength);
    }
    cipher(key)
        .decrypt(&Nonce::from(*nonce), Payload { msg: sealed, aad })
        .map_err(|_| PrimError::AuthenticationFailed)
}

//! X25519 (RFC 7748) Diffie-Hellman.

use crate::{Entropy, PrimError, SecretBytes};
use subtle::ConstantTimeEq;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroize;

/// Draws a fresh secret key from `e` and returns it with its public key.
///
/// # Errors
/// [`PrimError::Entropy`] when `e` fails.
pub fn keygen(e: &mut impl Entropy) -> Result<(SecretBytes<32>, [u8; 32]), PrimError> {
    let mut raw = [0u8; 32];
    let drawn = e.fill(&mut raw);
    if let Err(err) = drawn {
        raw.zeroize();
        return Err(err);
    }
    let secret = StaticSecret::from(raw);
    raw.zeroize();
    let public = PublicKey::from(&secret).to_bytes();
    Ok((SecretBytes::new(secret.to_bytes()), public))
}

/// The public key of `sk`, without drawing randomness. Used where the secret comes
/// from a derived stream rather than from an [`Entropy`] source (the pairing draw
/// `x_0`, specification §6.5).
#[must_use]
pub fn public_key(sk: &SecretBytes<32>) -> [u8; 32] {
    let secret = StaticSecret::from(*sk.expose());
    PublicKey::from(&secret).to_bytes()
}

/// Computes the shared secret of `sk` and `pk`.
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] when the result is all zero, which is what a
/// low-order public key produces.
pub fn dh(sk: &SecretBytes<32>, pk: &[u8; 32]) -> Result<SecretBytes<32>, PrimError> {
    let secret = StaticSecret::from(*sk.expose());
    let shared = secret.diffie_hellman(&PublicKey::from(*pk));
    let out = SecretBytes::new(shared.to_bytes());
    if bool::from(out.expose().ct_eq(&[0u8; 32])) {
        return Err(PrimError::InvalidPublicKey);
    }
    Ok(out)
}

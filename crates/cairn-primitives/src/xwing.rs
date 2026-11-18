//! X-Wing, the X25519 + ML-KEM-768 hybrid KEM (draft-connolly-cfrg-xwing-kem).

use crate::{Entropy, PrimError, SecretBytes};
use x_wing::{
    Decapsulate, Decapsulator, EncapsulationKey, KeyExport, TryKeyInit, DECAPSULATION_KEY_SIZE,
    ENCAPSULATION_RANDOMNESS_SIZE,
};
use zeroize::Zeroize;

/// Encapsulation (public) key length in bytes, from the x-wing crate.
pub const PK_LEN: usize = x_wing::ENCAPSULATION_KEY_SIZE;
/// Ciphertext length in bytes, from the x-wing crate.
pub const CT_LEN: usize = x_wing::CIPHERTEXT_SIZE;
/// Shared secret length in bytes.
pub const SS_LEN: usize = 32;

/// A decapsulation (secret) key: the 32-byte X-Wing seed. The underlying key
/// wipes itself on drop.
pub struct DecapsKey(x_wing::DecapsulationKey);

impl core::fmt::Debug for DecapsKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("DecapsKey(..)")
    }
}

/// Generates an X-Wing key pair from a 32-byte seed drawn from `e`.
///
/// # Errors
/// [`PrimError::Entropy`] when `e` fails.
pub fn keygen(e: &mut impl Entropy) -> Result<(DecapsKey, [u8; PK_LEN]), PrimError> {
    let mut seed = [0u8; DECAPSULATION_KEY_SIZE];
    if let Err(err) = e.fill(&mut seed) {
        seed.zeroize();
        return Err(err);
    }
    let dk = x_wing::DecapsulationKey::from(seed);
    seed.zeroize();
    let pk: [u8; PK_LEN] = dk.encapsulation_key().to_bytes().into();
    Ok((DecapsKey(dk), pk))
}

/// Encapsulates a fresh shared secret to `pk`, drawing 64 bytes from `e`.
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] when the ML-KEM part of `pk` fails the
/// FIPS 203 encapsulation key check; [`PrimError::Entropy`] when `e` fails.
pub fn encaps(
    pk: &[u8; PK_LEN],
    e: &mut impl Entropy,
) -> Result<([u8; CT_LEN], SecretBytes<32>), PrimError> {
    let ek = <EncapsulationKey as TryKeyInit>::new(&(*pk).into())
        .map_err(|_| PrimError::InvalidPublicKey)?;
    let mut eseed = [0u8; ENCAPSULATION_RANDOMNESS_SIZE];
    if let Err(err) = e.fill(&mut eseed) {
        eseed.zeroize();
        return Err(err);
    }
    let (ct, mut ss) = ek.encapsulate_deterministic(&eseed.into());
    eseed.zeroize();
    let secret = SecretBytes::new(ss.into());
    ss.zeroize();
    Ok((ct.into(), secret))
}

/// Decapsulates `ct`. X-Wing decapsulation never fails: a modified ciphertext
/// yields a different secret.
#[must_use]
pub fn decaps(sk: &DecapsKey, ct: &[u8; CT_LEN]) -> SecretBytes<32> {
    let mut ss = sk.0.decapsulate(&(*ct).into());
    let secret = SecretBytes::new(ss.into());
    ss.zeroize();
    secret
}

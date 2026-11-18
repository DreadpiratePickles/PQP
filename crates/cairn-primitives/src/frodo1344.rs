//! FrodoKEM-1344-SHAKE for pairing (decision "FrodoKEM option decided by the owner",
//! 2026-11-18, option 1), through `vendor/frodo-kem-rs-nostd`: `frodo-kem-rs` 0.9.2 with the
//! `no_std` plus `alloc` patch.
//!
//! The wrapper returns the shared secret only. The library's `decapsulate` also returns the
//! decrypted message, which advisory `GHSA-9p4m-92ff-mw8p` showed can be used to recover a
//! secret key over repeated queries when the caller sees it; this module wipes it and has no
//! function that returns it. Public keys and ciphertexts are `Vec<u8>` (21,520 and 21,696
//! bytes) so they do not sit on the stack of a small device.
//!
//! `decaps` yields a bare 32-byte secret, not a pair (the test `frodo_wrapper_exposes_no_message`
//! also pins its type):
//!
//! ```compile_fail,E0308
//! use cairn_primitives::frodo1344::{decaps, DecapsKey};
//! fn pair(dk: &DecapsKey, ct: &[u8]) {
//!     let (_secret, _message) = decaps(dk, ct).unwrap();
//! }
//! ```
//!
//! and the library key inside `DecapsKey` is private:
//!
//! ```compile_fail,E0616
//! use cairn_primitives::frodo1344::DecapsKey;
//! fn inner(dk: &DecapsKey) { let _ = &dk.0; }
//! ```

use crate::{Entropy, PrimError, SecretBytes};
use alloc::vec::Vec;
use frodo_kem_rs::{Algorithm, AlgorithmParams, DecryptionKey, EncryptionKey};
use zeroize::Zeroize;

const ALG: Algorithm = Algorithm::FrodoKem1344Shake;
const PARAMS: AlgorithmParams = ALG.params();

/// Encapsulation (public) key length, from the library's parameters (FrodoKEM table A.5: 21,520).
pub const PK_LEN: usize = PARAMS.encryption_key_length;
/// Decapsulation (secret) key length, from the library's parameters (43,088).
pub const SK_LEN: usize = PARAMS.decryption_key_length;
/// Ciphertext length, from the library's parameters (21,696).
pub const CT_LEN: usize = PARAMS.ciphertext_length;
/// Shared secret length, from the library's parameters (32).
pub const SS_LEN: usize = PARAMS.shared_secret_length;
/// Key-generation seed length, from the library's parameters.
pub const KEYGEN_SEED_LEN: usize = PARAMS.key_seed_length;
/// Encapsulation randomness length: the message, then the public salt of this variant.
pub const ENCAPS_SEED_LEN: usize = PARAMS.message_length + PARAMS.salt_length;
const MESSAGE_LEN: usize = PARAMS.message_length;

/// A decapsulation (secret) key. The library wipes it on drop.
pub struct DecapsKey(DecryptionKey);

impl core::fmt::Debug for DecapsKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("DecapsKey(..)")
    }
}

impl DecapsKey {
    /// Loads a decapsulation key from its encoding.
    ///
    /// # Errors
    /// [`PrimError::InvalidLength`] when `bytes` is not [`SK_LEN`] long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PrimError> {
        if bytes.len() != SK_LEN {
            return Err(PrimError::InvalidLength);
        }
        ALG.decryption_key_from_bytes(bytes)
            .map(DecapsKey)
            .map_err(|_| PrimError::InvalidSecretKey)
    }
}

/// Generates a key pair from `seed`, without drawing any randomness.
///
/// # Errors
/// [`PrimError::InvalidLength`] if the library refuses the seed (not reachable: the length is fixed).
pub fn keygen_derand(
    seed: &SecretBytes<KEYGEN_SEED_LEN>,
) -> Result<(DecapsKey, Vec<u8>), PrimError> {
    let (ek, dk) = ALG
        .generate_keypair_from_seed(seed.expose())
        .map_err(|_| PrimError::InvalidLength)?;
    Ok((DecapsKey(dk), ek.value().to_vec()))
}

/// Generates a key pair from a seed drawn from `e`.
///
/// # Errors
/// [`PrimError::Entropy`] when `e` fails.
pub fn keygen(e: &mut impl Entropy) -> Result<(DecapsKey, Vec<u8>), PrimError> {
    let mut raw = [0u8; KEYGEN_SEED_LEN];
    if let Err(err) = e.fill(&mut raw) {
        raw.zeroize();
        return Err(err);
    }
    let seed = SecretBytes::new(raw);
    raw.zeroize();
    keygen_derand(&seed)
}

/// Encapsulates to `pk` with the message and salt in `seed`, without drawing any randomness.
/// The seed is the [`MESSAGE_LEN`]-byte message followed by the salt.
///
/// # Errors
/// [`PrimError::InvalidLength`] when `pk` is not [`PK_LEN`] long;
/// [`PrimError::InvalidPublicKey`] when the library refuses the key.
pub fn encaps_derand(
    pk: &[u8],
    seed: &SecretBytes<ENCAPS_SEED_LEN>,
) -> Result<(Vec<u8>, SecretBytes<32>), PrimError> {
    let ek = check_pk(pk)?;
    encaps_to(&ek, seed)
}

/// The length and encoding checks on a public key, done before any entropy is drawn.
fn check_pk(pk: &[u8]) -> Result<EncryptionKey, PrimError> {
    if pk.len() != PK_LEN {
        return Err(PrimError::InvalidLength);
    }
    ALG.encryption_key_from_bytes(pk)
        .map_err(|_| PrimError::InvalidPublicKey)
}

fn encaps_to(
    ek: &EncryptionKey,
    seed: &SecretBytes<ENCAPS_SEED_LEN>,
) -> Result<(Vec<u8>, SecretBytes<32>), PrimError> {
    let (message, salt) = seed
        .expose()
        .split_first_chunk::<MESSAGE_LEN>()
        .ok_or(PrimError::InvalidLength)?;
    let (ct, ss) = ek
        .encapsulate(message, salt)
        .map_err(|_| PrimError::InvalidPublicKey)?;
    let secret: [u8; SS_LEN] = ss
        .value()
        .try_into()
        .map_err(|_| PrimError::InvalidLength)?;
    Ok((ct.value().to_vec(), SecretBytes::new(secret)))
}

/// Encapsulates to `pk`, drawing the message and salt from `e`. The key is checked first.
///
/// # Errors
/// As [`encaps_derand`]; [`PrimError::Entropy`] when `e` fails.
pub fn encaps(pk: &[u8], e: &mut impl Entropy) -> Result<(Vec<u8>, SecretBytes<32>), PrimError> {
    let ek = check_pk(pk)?;
    let mut raw = [0u8; ENCAPS_SEED_LEN];
    if let Err(err) = e.fill(&mut raw) {
        raw.zeroize();
        return Err(err);
    }
    let seed = SecretBytes::new(raw);
    raw.zeroize();
    encaps_to(&ek, &seed)
}

/// Decapsulates `ct` and returns the shared secret only; the decrypted message is wiped.
/// A modified ciphertext yields a different secret (implicit rejection), not an error.
///
/// # Errors
/// [`PrimError::InvalidLength`] when `ct` is not [`CT_LEN`] long;
/// [`PrimError::AuthenticationFailed`] if the library reports a failure.
pub fn decaps(dk: &DecapsKey, ct: &[u8]) -> Result<SecretBytes<32>, PrimError> {
    if ct.len() != CT_LEN {
        return Err(PrimError::InvalidLength);
    }
    let ciphertext = ALG
        .ciphertext_from_bytes(ct)
        .map_err(|_| PrimError::InvalidLength)?;
    let (ss, mut message) = ALG
        .decapsulate(&dk.0, &ciphertext)
        .map_err(|_| PrimError::AuthenticationFailed)?;
    message.zeroize();
    let secret: [u8; SS_LEN] = ss
        .value()
        .try_into()
        .map_err(|_| PrimError::AuthenticationFailed)?;
    Ok(SecretBytes::new(secret))
}

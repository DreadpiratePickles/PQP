//! Signature verification for the identity (specification section 5): Ed25519 and
//! ML-DSA-65. This crate only verifies; no signing key and no signing code path exists
//! here, because the identity secret keys live on the phone and never on a radio node.
//!
//! # Ed25519
//!
//! [`ed25519_verify`] calls `ed25519-dalek`'s `verify_strict`. It checks the cofactorless
//! equation `[S]B = R + [k]A` with `k = SHA-512(R || A || M)` (RFC 8032 section 5.1.7 calls
//! it sufficient, though the RFC's own equation is the cofactored `[8][S]B = [8]R + [8][k]A`)
//! and adds these refusals:
//!
//! - `S` must be canonical (`S < L`), so a signature cannot be re-encoded (malleability);
//! - `R` must be the canonical encoding of the point the equation produces (checked by
//!   comparing the bytes), and a public key that does not decode to a curve point is
//!   refused;
//! - a public key of small order, and an `R` of small order, are refused.
//!
//! Public keys of mixed order are accepted when the equation holds (Wycheproof marks that
//! class "acceptable"). Specification section 5 states no strictness for Ed25519; strict
//! verification was chosen by the controlling session on 2026-11-18, and this is a finding
//! for the next specification revision. (`ed25519-dalek` computes SHA-512 inside Ed25519
//! itself; the specification's own hashes are SHA-256 and SHA3-256.)
//!
//! # ML-DSA-65
//!
//! [`mldsa65_verify`] is FIPS 204 Algorithm 3 (`ML-DSA.Verify`, the external "pure"
//! interface) with the empty context string, as section 5 requires. A signature made under
//! any other context does not verify.
//!
//! Both functions refuse every malformed input with an error; neither panics, and neither
//! returns anything but `Ok(())` for a verified signature.

use crate::PrimError;
use core::mem::size_of;
use ed25519_dalek::{Signature as EdSignature, VerifyingKey as EdVerifyingKey};
use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa65, Signature, VerifyingKey};

/// Ed25519 public key length in bytes, from the ed25519-dalek crate.
pub const ED25519_PK_LEN: usize = ed25519_dalek::PUBLIC_KEY_LENGTH;
/// Ed25519 signature length in bytes, from the ed25519-dalek crate.
pub const ED25519_SIG_LEN: usize = ed25519_dalek::SIGNATURE_LENGTH;
/// ML-DSA-65 public key length in bytes, from the ml-dsa crate's encoded-key type.
pub const MLDSA65_PK_LEN: usize = size_of::<EncodedVerifyingKey<MlDsa65>>();
/// ML-DSA-65 signature length in bytes, from the ml-dsa crate's encoded-signature type.
pub const MLDSA65_SIG_LEN: usize = size_of::<EncodedSignature<MlDsa65>>();

/// Verifies an Ed25519 signature over `msg` (strict verification, see the module notes).
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] when `pk` is not a valid point encoding;
/// [`PrimError::AuthenticationFailed`] when the signature does not verify, is
/// non-canonical, or the key has small order.
pub fn ed25519_verify(
    pk: &[u8; ED25519_PK_LEN],
    msg: &[u8],
    sig: &[u8; ED25519_SIG_LEN],
) -> Result<(), PrimError> {
    let key = EdVerifyingKey::from_bytes(pk).map_err(|_| PrimError::InvalidPublicKey)?;
    key.verify_strict(msg, &EdSignature::from_bytes(sig))
        .map_err(|_| PrimError::AuthenticationFailed)
}

/// Verifies an ML-DSA-65 signature over `msg` with the empty context string.
///
/// # Errors
/// [`PrimError::InvalidLength`] if the library refuses the encoded key or signature
/// (not reachable for the fixed-size arrays); [`PrimError::AuthenticationFailed`] when
/// the signature is malformed or does not verify.
pub fn mldsa65_verify(
    pk: &[u8; MLDSA65_PK_LEN],
    msg: &[u8],
    sig: &[u8; MLDSA65_SIG_LEN],
) -> Result<(), PrimError> {
    let encoded_key = EncodedVerifyingKey::<MlDsa65>::try_from(pk.as_slice())
        .map_err(|_| PrimError::InvalidLength)?;
    let key = VerifyingKey::<MlDsa65>::decode(&encoded_key);
    let encoded_sig = EncodedSignature::<MlDsa65>::try_from(sig.as_slice())
        .map_err(|_| PrimError::InvalidLength)?;
    let signature =
        Signature::<MlDsa65>::decode(&encoded_sig).ok_or(PrimError::AuthenticationFailed)?;
    if key.verify_with_context(msg, &[], &signature) {
        Ok(())
    } else {
        Err(PrimError::AuthenticationFailed)
    }
}

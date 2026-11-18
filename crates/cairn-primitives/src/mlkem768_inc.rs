//! Incremental ML-KEM-768 for the Braid (specification section 10): the encapsulation key
//! travels as a 64-byte header and a 1152-byte vector, and encapsulation is split in two.
//! Wraps `libcrux-ml-kem` 0.0.11 (feature `incremental`), the library chosen by the
//! 2026-11-17 spike (`spikes/incremental-mlkem/RESULT.md`).
//!
//! The header is `rho || SHA3-256(ek_vector || rho)` with the hash in FIPS 203 byte order
//! (`SHA3-256(ek)`), not the order written in specification section 10.2: the library
//! cannot use the other order and the spike found it in 10 of 10 ACVP cases.
//!
//! The decapsulation key is held in the standard FIPS 203 form of [`DK_LEN`] bytes
//! (`dk_pke | ek | H(ek) | z`), the size section 8's record bound assumes.
//!
//! [`encaps2`] runs [`validate_ek`] on the header and the vector before it produces anything,
//! so a vector that does not match its header never yields a ciphertext part. Two obligations
//! stay with the caller, because the saved state is kept at exactly [`ENCAPS_STATE_LEN`]
//! bytes and holds no header.
//!
//! `header` must be the header that was given to [`encaps1_derand`] for this state.
//!
//! The shared secret returned by [`encaps1_derand`] must not be used or released until
//! [`encaps2`] has returned `Ok` for the same header.
//!
//! The secret types are never `Clone` and never print their contents:
//!
//! ```compile_fail,E0599
//! use cairn_primitives::mlkem768_inc::DecapsKey;
//! fn needs_clone(k: &DecapsKey) -> DecapsKey { k.clone() }
//! ```
//!
//! ```compile_fail,E0599
//! use cairn_primitives::mlkem768_inc::EncapsState;
//! fn needs_clone(s: &EncapsState) -> EncapsState { s.clone() }
//! ```

use crate::{PrimError, SecretBytes};
use core::fmt;
use libcrux_ml_kem::mlkem768::incremental as inc;
use libcrux_ml_kem::{ENCAPS_SEED_SIZE, KEY_GENERATION_SEED_SIZE};
use subtle::ConstantTimeEq;
use zeroize::Zeroize;

/// Header length: `ek_seed` (32) then `hek` (32).
pub const HEADER_LEN: usize = inc::pk1_len();
/// Encapsulation-key vector length (the `t` vector of the key).
pub const EK_VECTOR_LEN: usize = inc::pk2_len();
/// First ciphertext part length.
pub const CT1_LEN: usize = inc::Ciphertext1::len();
/// Second ciphertext part length.
pub const CT2_LEN: usize = inc::Ciphertext2::len();
/// Key-generation seed length (`d || z`, FIPS 203).
pub const KEYGEN_SEED_LEN: usize = KEY_GENERATION_SEED_SIZE;
/// Encapsulation randomness length (`m`, FIPS 203).
pub const ENCAPS_SEED_LEN: usize = ENCAPS_SEED_SIZE;
/// Decapsulation key length in the standard FIPS 203 form.
pub const DK_LEN: usize = inc::key_pair_compressed_len();
/// Length of the saved state between `encaps1_derand` and `encaps2` (library layout).
pub const ENCAPS_STATE_LEN: usize = inc::encaps_state_len();

/// Start of the embedded `ek` inside a standard-form `dk`: after `dk_pke`, which is as long as the vector.
const EK_OFFSET: usize = EK_VECTOR_LEN;
/// Start of the header (`rho || H(ek)`) inside `dk`: after `dk_pke` and the vector.
const HEADER_OFFSET: usize = EK_OFFSET + EK_VECTOR_LEN;
/// Offset of `H(ek)` inside `dk`.
const HASH_OFFSET: usize = HEADER_OFFSET + 32;

/// A decapsulation (secret) key in the standard FIPS 203 form. Wiped on drop.
pub struct DecapsKey(SecretBytes<DK_LEN>);

impl fmt::Debug for DecapsKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DecapsKey(..)")
    }
}

impl DecapsKey {
    /// The key in the standard form (a copy, wiped when dropped).
    #[must_use]
    pub fn to_bytes(&self) -> SecretBytes<DK_LEN> {
        SecretBytes::new(*self.0.expose())
    }

    /// Loads a key from the standard form after the FIPS 203 decapsulation-key hash check:
    /// `H(ek)` stored in the key must equal SHA3-256 of the embedded `ek` (compared in
    /// constant time), and the embedded `ek` must pass the encapsulation-key check.
    ///
    /// # Errors
    /// [`PrimError::InvalidSecretKey`] when either check fails.
    pub fn from_bytes(bytes: &SecretBytes<DK_LEN>) -> Result<Self, PrimError> {
        let dk = bytes.expose();
        let ek = dk
            .get(EK_OFFSET..HEADER_OFFSET + 32)
            .ok_or(PrimError::InvalidSecretKey)?;
        let stored = dk
            .get(HASH_OFFSET..HASH_OFFSET + 32)
            .ok_or(PrimError::InvalidSecretKey)?;
        let header: &[u8; HEADER_LEN] = dk
            .get(HEADER_OFFSET..HEADER_OFFSET + HEADER_LEN)
            .and_then(|s| s.try_into().ok())
            .ok_or(PrimError::InvalidSecretKey)?;
        let vector: &[u8; EK_VECTOR_LEN] = ek
            .get(..EK_VECTOR_LEN)
            .and_then(|s| s.try_into().ok())
            .ok_or(PrimError::InvalidSecretKey)?;
        if !bool::from(crate::hash::sha3_256(&[ek]).ct_eq(stored)) {
            return Err(PrimError::InvalidSecretKey);
        }
        inc::validate_pk_bytes(header, vector).map_err(|_| PrimError::InvalidSecretKey)?;
        Ok(DecapsKey(SecretBytes::new(*bytes.expose())))
    }
}

/// The state kept between [`encaps1_derand`] and [`encaps2`]. Wiped on drop.
pub struct EncapsState(SecretBytes<ENCAPS_STATE_LEN>);

impl fmt::Debug for EncapsState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EncapsState(..)")
    }
}

impl EncapsState {
    /// The state bytes (a copy, wiped when dropped), for the state store.
    #[must_use]
    pub fn to_bytes(&self) -> SecretBytes<ENCAPS_STATE_LEN> {
        SecretBytes::new(*self.0.expose())
    }

    /// Rebuilds a state from stored bytes. Any bytes are accepted; [`encaps2`] does not
    /// panic on them (tests feed it all-equal fills), but only bytes produced by
    /// [`encaps1_derand`] give a ciphertext that decapsulates to the shared secret.
    #[must_use]
    pub fn from_bytes(bytes: &SecretBytes<ENCAPS_STATE_LEN>) -> Self {
        EncapsState(SecretBytes::new(*bytes.expose()))
    }
}

/// Generates a key pair from the seed `d || z`: the decapsulation key, the header and the vector.
///
/// The library's `KeyPairCompressedBytes::from_seed` has no `unwrap` on this path. (Its
/// sibling `KeyPairBytes::from_seed` does, at `libcrux-ml-kem-0.0.11/src/mlkem.rs` line 170;
/// that type is not used here.)
///
/// # Errors
/// [`PrimError::InvalidLength`] if the library's key layout were not the expected one;
/// not reachable with the pinned version (a test checks the layout).
pub fn keygen_derand(
    seed: &SecretBytes<KEYGEN_SEED_LEN>,
) -> Result<(DecapsKey, [u8; HEADER_LEN], [u8; EK_VECTOR_LEN]), PrimError> {
    let pair = inc::KeyPairCompressedBytes::from_seed(*seed.expose());
    let mut raw = pair.to_bytes();
    let dk = SecretBytes::new(raw);
    raw.zeroize();
    let bytes = dk.expose();
    let header: [u8; HEADER_LEN] = bytes
        .get(HEADER_OFFSET..HEADER_OFFSET + HEADER_LEN)
        .and_then(|s| s.try_into().ok())
        .ok_or(PrimError::InvalidLength)?;
    let vector: [u8; EK_VECTOR_LEN] = bytes
        .get(EK_OFFSET..EK_OFFSET + EK_VECTOR_LEN)
        .and_then(|s| s.try_into().ok())
        .ok_or(PrimError::InvalidLength)?;
    Ok((DecapsKey(dk), header, vector))
}

/// Checks a header against a vector: `hek` must equal SHA3-256 of the vector then `ek_seed`
/// (FIPS 203 order), and every coefficient of the vector must be in range.
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] when either check fails.
pub fn validate_ek(
    header: &[u8; HEADER_LEN],
    ek_vector: &[u8; EK_VECTOR_LEN],
) -> Result<(), PrimError> {
    inc::validate_pk_bytes(header, ek_vector).map_err(|_| PrimError::InvalidPublicKey)
}

/// Encapsulation part 1: from the header alone and the randomness `m`, returns the first
/// ciphertext part, the state for part 2 and the shared secret. Does not check the header
/// against the vector (the vector has not arrived yet); [`validate_ek`] does.
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] if the library refuses the header.
pub fn encaps1_derand(
    header: &[u8; HEADER_LEN],
    m: &SecretBytes<ENCAPS_SEED_LEN>,
) -> Result<([u8; CT1_LEN], EncapsState, SecretBytes<32>), PrimError> {
    let mut state = [0u8; ENCAPS_STATE_LEN];
    let mut secret = [0u8; 32];
    match inc::encapsulate1(header, *m.expose(), &mut state, &mut secret) {
        Ok(ct1) => {
            let out = (
                ct1.value,
                EncapsState(SecretBytes::new(state)),
                SecretBytes::new(secret),
            );
            state.zeroize();
            secret.zeroize();
            Ok(out)
        }
        Err(_) => {
            state.zeroize();
            secret.zeroize();
            Err(PrimError::InvalidPublicKey)
        }
    }
}

/// Encapsulation part 2: the second ciphertext part, from the saved state and the vector.
/// First checks the vector against `header` as [`validate_ek`] does and returns the error
/// with no output when it fails. `header` must be the one given to [`encaps1_derand`] for
/// `state`; this function cannot check that.
///
/// # Errors
/// [`PrimError::InvalidPublicKey`] when the vector does not match the header or a
/// coefficient is out of range.
pub fn encaps2(
    state: &EncapsState,
    header: &[u8; HEADER_LEN],
    ek_vector: &[u8; EK_VECTOR_LEN],
) -> Result<[u8; CT2_LEN], PrimError> {
    validate_ek(header, ek_vector)?;
    Ok(inc::encapsulate2(state.0.expose(), ek_vector).value)
}

/// Decapsulates `ct1 || ct2`. A modified ciphertext yields a different secret, not an error
/// (FIPS 203 implicit rejection).
#[must_use]
pub fn decaps(dk: &DecapsKey, ct1: &[u8; CT1_LEN], ct2: &[u8; CT2_LEN]) -> SecretBytes<32> {
    let c1 = inc::Ciphertext1 { value: *ct1 };
    let c2 = inc::Ciphertext2 { value: *ct2 };
    let mut secret = inc::decapsulate_compressed_key(dk.0.expose(), &c1, &c2);
    let out = SecretBytes::new(secret);
    secret.zeroize();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The offsets above must agree with the library's own accessors on the same bytes.
    #[test]
    fn layout_matches_the_library_accessors() {
        let seed = [0x42u8; KEYGEN_SEED_LEN];
        let pair = inc::KeyPairCompressedBytes::from_seed(seed);
        let (dk, header, vector) = keygen_derand(&SecretBytes::new(seed)).expect("keygen");
        assert_eq!(&header, pair.pk1());
        assert_eq!(&vector, pair.pk2());
        assert_eq!(dk.0.expose(), pair.sk());
        assert_eq!(HEADER_LEN, 64);
        assert_eq!(HASH_OFFSET + 32 + 32, DK_LEN, "dk ends with H(ek) then z");
    }
}

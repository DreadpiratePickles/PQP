//! Throwaway spike: thin wrapper over libcrux-ml-kem's incremental ML-KEM-768 API.
#![no_std]
#![forbid(unsafe_code)]

use libcrux_ml_kem::mlkem768::incremental as inc;

pub const PK1_LEN: usize = inc::pk1_len();
pub const PK2_LEN: usize = inc::pk2_len();
pub const CT1_LEN: usize = inc::Ciphertext1::len();
pub const CT2_LEN: usize = inc::Ciphertext2::len();
pub const SS_LEN: usize = inc::shared_secret_size();
pub const KEYPAIR_LEN: usize = inc::key_pair_len();
pub const ENCAPS_STATE_LEN: usize = inc::encaps_state_len();

/// The library's `Error` enum is re-exported only through a private `use` inside a macro
/// (not nameable downstream, see RESULT.md), so the cause cannot be carried; the call site is.
#[derive(Debug, PartialEq, Eq)]
pub enum SpikeError {
    Encaps1,
    Decaps,
    ValidatePk,
}

pub struct Keys(pub inc::KeyPairBytes);

/// 64-byte seed = ML-KEM `d || z`.
pub fn keygen_from_seed(seed: [u8; 64]) -> Keys {
    Keys(inc::KeyPairBytes::from_seed(seed))
}

impl Keys {
    pub fn pk1(&self) -> &[u8; PK1_LEN] {
        self.0.pk1()
    }
    pub fn pk2(&self) -> &[u8; PK2_LEN] {
        self.0.pk2()
    }
}

pub struct Encaps1Out {
    pub ct1: [u8; CT1_LEN],
    pub state: [u8; ENCAPS_STATE_LEN],
    pub shared_secret: [u8; SS_LEN],
}

pub fn encaps1(pk1: &[u8], randomness: [u8; 32]) -> Result<Encaps1Out, SpikeError> {
    let mut state = [0u8; ENCAPS_STATE_LEN];
    let mut ss = [0u8; SS_LEN];
    let ct1 = inc::encapsulate1(pk1, randomness, &mut state, &mut ss).map_err(|_| SpikeError::Encaps1)?;
    Ok(Encaps1Out { ct1: ct1.value, state, shared_secret: ss })
}

pub fn encaps2(state: &[u8; ENCAPS_STATE_LEN], pk2: &[u8; PK2_LEN]) -> [u8; CT2_LEN] {
    inc::encapsulate2(state, pk2).value
}

pub fn decaps(
    keypair_bytes: &[u8],
    ct1: &[u8; CT1_LEN],
    ct2: &[u8; CT2_LEN],
) -> Result<[u8; SS_LEN], SpikeError> {
    let c1 = inc::Ciphertext1 { value: *ct1 };
    let c2 = inc::Ciphertext2 { value: *ct2 };
    inc::decapsulate_incremental_key(keypair_bytes, &c1, &c2).map_err(|_| SpikeError::Decaps)
}

pub fn validate_pk(pk1: &[u8], pk2: &[u8]) -> Result<(), SpikeError> {
    inc::validate_pk_bytes(pk1, pk2).map_err(|_| SpikeError::ValidatePk)
}

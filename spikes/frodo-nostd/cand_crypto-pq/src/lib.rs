//! Spike: use crypto-pq FrodoKEM-1344-SHAKE under no_std + alloc.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::vec::Vec;
use crypto_pq::{hazmat, Error, KemKeyPair, FRODOKEM_1344_SHAKE};

/// Keypair from a caller-supplied seed (no OS entropy needed).
pub fn keygen(seed: &[u8]) -> Result<KemKeyPair, Error> {
    hazmat::generate_kem_key_pair(FRODOKEM_1344_SHAKE, seed)
}

/// Encapsulate with caller-supplied randomness: returns (ciphertext, shared secret).
pub fn encaps(pk: &crypto_pq::KemPublicKey, rnd: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let e = hazmat::encapsulate(pk, rnd)?;
    Ok((e.ciphertext.clone(), e.shared_secret.as_ref().to_vec()))
}

/// Decapsulate.
pub fn decaps(sk: &crypto_pq::KemPrivateKey, ct: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(sk.decapsulate(ct)?.as_ref().to_vec())
}

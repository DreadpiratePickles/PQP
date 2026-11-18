#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::vec::Vec;
use frodo_kem_rs::Algorithm;
const ALG: Algorithm = Algorithm::FrodoKem1344Shake;

/// Decapsulate: returns the shared secret only (the message output is dropped).
pub fn decaps(sk: Vec<u8>, ct: &[u8]) -> Result<Vec<u8>, frodo_kem_rs::Error> {
    let sk = ALG.decryption_key_from_bytes(sk)?;
    let ct = ALG.ciphertext_from_bytes(ct)?;
    let (ss, _msg) = ALG.decapsulate(&sk, &ct)?;
    Ok(ss.value().to_vec())
}

//! FrodoKEM-1344-SHAKE known-answer test, compiled only with the `pairing-frodo`
//! feature (std only; excluded from the bare-metal build).
#![cfg(feature = "pairing-frodo")]

mod common;

use common::{load_vectors, unhex};
use frodo_kem_rs::Algorithm;

const ALG: Algorithm = Algorithm::FrodoKem1344Shake;

/// FrodoKEM standard proposal, Table A.5 "Size (in bytes) of inputs and outputs
/// of FrodoKEM" (https://frodokem.org/files/FrodoKEM-standard_proposal-20230314.pdf):
///   FrodoKEM-1344  43,088 (sk)  21,520 (pk)  21,696 (ct)  32 (ss)
#[test]
fn frodokem1344_sizes_match_specification() {
    let p = ALG.params();
    assert_eq!(p.decryption_key_length, 43_088);
    assert_eq!(p.encryption_key_length, 21_520);
    assert_eq!(p.ciphertext_length, 21_696);
    assert_eq!(p.shared_secret_length, 32);
}

#[test]
fn frodokem1344_shake_decapsulation_kat() {
    let v = load_vectors("frodokem1344_shake_kat.json");
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1);
    let c = &cases[0];
    assert_eq!(c["algorithm"], "FrodoKEM-1344-SHAKE");
    let sk = ALG.decryption_key_from_bytes(unhex(&c["sk"])).unwrap();
    let pk = ALG.encryption_key_from_bytes(unhex(&c["pk"])).unwrap();
    assert_eq!(
        ALG.encryption_key_from_decryption_key(&sk).value(),
        pk.value(),
        "pk of sk"
    );
    let ct = ALG.ciphertext_from_bytes(&unhex(&c["ct"])).unwrap();
    let (ss, _msg) = ALG.decapsulate(&sk, &ct).unwrap();
    assert_eq!(ss.value(), unhex(&c["ss"]).as_slice(), "shared secret");
    // Round trip through the deterministic encapsulation entry point.
    let p = ALG.params();
    let (ct2, ss2) = pk
        .encapsulate(vec![1u8; p.message_length], vec![2u8; p.salt_length])
        .unwrap();
    let (back, _) = ALG.decapsulate(&sk, &ct2).unwrap();
    assert_eq!(back.value(), ss2.value());
}

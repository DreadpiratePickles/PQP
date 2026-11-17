//! FrodoKEM-976 known-answer test, compiled only with the `pairing-frodo`
//! feature (std only; excluded from the bare-metal build).
#![cfg(feature = "pairing-frodo")]

mod common;

use common::{load_vectors, unhex};
use frodo_kem_rs::Algorithm;

#[test]
fn frodokem976_decapsulation_kat() {
    let v = load_vectors("frodokem976_kat.json");
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    for c in cases {
        let alg = match c["algorithm"].as_str().unwrap() {
            "FrodoKEM-976-AES" => Algorithm::FrodoKem976Aes,
            "FrodoKEM-976-SHAKE" => Algorithm::FrodoKem976Shake,
            other => panic!("unexpected algorithm {other}"),
        };
        let sk = alg.decryption_key_from_bytes(unhex(&c["sk"])).unwrap();
        let pk = alg.encryption_key_from_bytes(unhex(&c["pk"])).unwrap();
        assert_eq!(
            alg.encryption_key_from_decryption_key(&sk).value(),
            pk.value(),
            "{alg:?}: pk of sk"
        );
        let ct = alg.ciphertext_from_bytes(&unhex(&c["ct"])).unwrap();
        let (ss, _msg) = alg.decapsulate(&sk, &ct).unwrap();
        assert_eq!(
            ss.value(),
            unhex(&c["ss"]).as_slice(),
            "{alg:?}: shared secret"
        );
        // Round trip through the deterministic encapsulation entry point.
        let (ct2, ss2) = pk.encapsulate([1u8; 24], [2u8; 48]).unwrap();
        let (back, _) = alg.decapsulate(&sk, &ct2).unwrap();
        assert_eq!(back.value(), ss2.value());
    }
}

//! Spike tests. ACVP vectors are READ from the protected project files by relative path.
use incremental_mlkem_spike as sp;
use libcrux_ml_kem::mlkem768::incremental as inc;
use ml_kem::{Decapsulate, KeyExport};
use serde_json::Value;
use sha3::{Digest, Sha3_256};

const KEYGEN: &str = include_str!("../../../crates/cairn-primitives/tests/vectors/mlkem_keygen_acvp.json");
const ENCDEC: &str = include_str!("../../../crates/cairn-primitives/tests/vectors/mlkem_encapdecap_acvp.json");

// Sizes from docs/spec/cairn-wire-v0.3.md section 10.2 (lines 787-818): header 64, ek_vector 1152,
// ct1 960, ct2 128. FIPS 203 ML-KEM-768 sizes (ek 1184, dk 2400, ct 1088) are checked from the
// ACVP file lengths below, not typed here.
const SPEC_PK1: usize = 64;
const SPEC_PK2: usize = 1152;
const SPEC_CT1: usize = 960;
const SPEC_CT2: usize = 128;

fn h(s: &str) -> Vec<u8> { hex::decode(s).unwrap() }
fn sha3(parts: &[&[u8]]) -> [u8; 32] {
    let mut d = Sha3_256::new();
    for p in parts { d.update(p); }
    d.finalize().into()
}
fn tests_of(src: &str, function: Option<&str>) -> Vec<Value> {
    let j: Value = serde_json::from_str(src).unwrap();
    let mut out = vec![];
    for g in j["groups"].as_array().unwrap() {
        if g["parameterSet"] != "ML-KEM-768" { continue; }
        if let Some(f) = function { if g["function"] != f { continue; } }
        out.extend(g["tests"].as_array().unwrap().iter().cloned());
    }
    out
}
fn seed_of(t: &Value) -> [u8; 64] {
    let mut s = [0u8; 64];
    s[..32].copy_from_slice(&h(t["d"].as_str().unwrap()));
    s[32..].copy_from_slice(&h(t["z"].as_str().unwrap()));
    s
}

#[test]
fn sizes_match_spec_table() {
    assert_eq!(sp::PK1_LEN, SPEC_PK1);
    assert_eq!(sp::PK2_LEN, SPEC_PK2);
    assert_eq!(sp::CT1_LEN, SPEC_CT1);
    assert_eq!(sp::CT2_LEN, SPEC_CT2);
    assert_eq!(sp::SS_LEN, 32);
    println!("key_pair_len={} encaps_state_len={} compressed_len={}",
        sp::KEYPAIR_LEN, sp::ENCAPS_STATE_LEN, inc::key_pair_compressed_len());
}

/// 4a: keygen from ACVP (d, z).
#[test]
fn keygen_acvp_header_and_vector() {
    let cases = tests_of(KEYGEN, None);
    assert_eq!(cases.len(), 10);
    let (mut n_fips_hash, mut n_braid_hash) = (0, 0);
    for t in &cases {
        let ek = h(t["ek"].as_str().unwrap());
        assert_eq!(ek.len(), 1184);
        let (vector, rho) = ek.split_at(1152);
        let k = sp::keygen_from_seed(seed_of(t));
        assert_eq!(k.pk2().as_slice(), vector, "pk2 == ek[..1152] (t vector)");
        assert_eq!(&k.pk1()[..32], rho, "pk1[..32] == ek[1152..] (rho, A seed)");
        let fips = sha3(&[&ek]);            // SHA3-256(t || rho) = H(ek) of FIPS 203
        let braid = sha3(&[rho, vector]);   // SHA3-256(ek_seed || ek_vector) as in spec 10.2
        if k.pk1()[32..] == fips { n_fips_hash += 1; }
        if k.pk1()[32..] == braid { n_braid_hash += 1; }
        // consistency check in the library accepts its own key
        sp::validate_pk(k.pk1(), k.pk2()).unwrap();
        // compressed form reproduces the ACVP dk (standard 2400-byte decapsulation key)
        let kc = inc::KeyPairCompressedBytes::from_seed(seed_of(t));
        assert_eq!(kc.sk().as_slice(), h(t["dk"].as_str().unwrap()).as_slice(), "compressed sk == ACVP dk");
    }
    println!("FINDING pk1[32..64]: equals FIPS H(ek)=SHA3(t||rho) in {n_fips_hash}/10; equals Braid SHA3(rho||t) in {n_braid_hash}/10");
    assert_eq!(n_fips_hash, 10);
    assert_eq!(n_braid_hash, 0);
}

/// 4b: encapsulation with explicit m against ACVP.
#[test]
fn encaps_acvp_explicit_randomness() {
    let cases = tests_of(ENCDEC, Some("encapsulation"));
    assert_eq!(cases.len(), 5);
    for t in &cases {
        let ek = h(t["ek"].as_str().unwrap());
        let (vector, rho) = ek.split_at(1152);
        let mut pk1 = [0u8; 64];
        pk1[..32].copy_from_slice(rho);
        pk1[32..].copy_from_slice(&sha3(&[&ek]));
        let pk2: [u8; 1152] = vector.try_into().unwrap();
        sp::validate_pk(&pk1, &pk2).unwrap();
        let m: [u8; 32] = h(t["m"].as_str().unwrap()).try_into().unwrap();
        let e1 = sp::encaps1(&pk1, m).unwrap();
        let ct2 = sp::encaps2(&e1.state, &pk2);
        let c = h(t["c"].as_str().unwrap());
        assert_eq!(c.len(), 1088);
        assert_eq!([e1.ct1.as_slice(), ct2.as_slice()].concat(), c, "ct1||ct2 == ACVP c");
        assert_eq!(e1.shared_secret.as_slice(), h(t["k"].as_str().unwrap()).as_slice(), "ss == ACVP k");
    }
}

/// 4c (reverse): ACVP decapsulation vectors (incl. implicit rejection) through incremental decaps.
#[test]
fn decaps_acvp_through_incremental_decaps() {
    let cases = tests_of(ENCDEC, Some("decapsulation"));
    assert_eq!(cases.len(), 10);
    let mut changed = 0;
    for t in &cases {
        let dk: [u8; 2400] = h(t["dk"].as_str().unwrap()).try_into().unwrap();
        let c = h(t["c"].as_str().unwrap());
        let ct1 = inc::Ciphertext1 { value: c[..960].try_into().unwrap() };
        let ct2 = inc::Ciphertext2 { value: c[960..].try_into().unwrap() };
        let ss = inc::decapsulate_compressed_key(&dk, &ct1, &ct2);
        assert_eq!(ss.as_slice(), h(t["k"].as_str().unwrap()).as_slice(), "tcId {}", t["tcId"]);
        // Same through the KeyPairBytes-free slice entry point is not possible (needs the
        // full key pair layout); the compressed entry point is the one that takes a standard dk.
        changed += 1;
    }
    println!("decaps ACVP: {changed}/10 match");
}

fn rustcrypto_dk(seed: [u8; 64]) -> ml_kem::ml_kem_768::DecapsulationKey {
    ml_kem::ml_kem_768::DecapsulationKey::from_seed(seed.into())
}

/// 4c (forward): incremental encaps -> RustCrypto ml-kem decaps under the same seed.
#[test]
fn cross_incremental_encaps_to_rustcrypto_decaps() {
    for (i, t) in tests_of(KEYGEN, None).iter().enumerate() {
        let seed = seed_of(t);
        let k = sp::keygen_from_seed(seed);
        let mut m = [0u8; 32];
        for (j, b) in m.iter_mut().enumerate() { *b = (i * 31 + j * 7 + 1) as u8; }
        let e1 = sp::encaps1(k.pk1(), m).unwrap();
        let ct2 = sp::encaps2(&e1.state, k.pk2());
        let ct = [e1.ct1.as_slice(), ct2.as_slice()].concat();
        let ct: [u8; 1088] = ct.try_into().unwrap();
        let dk = rustcrypto_dk(seed);
        let ss = dk.decapsulate(&ct.into());
        assert_eq!(ss.as_slice(), e1.shared_secret.as_slice());
        // and the incremental decaps accepts its own pair
        let own = sp::decaps(k.0.as_ref(), &e1.ct1, &ct2).unwrap();
        assert_eq!(own, e1.shared_secret);
    }
}

/// 4c (reverse, standard encaps): RustCrypto encaps (standard ek) -> incremental decaps.
#[test]
fn cross_rustcrypto_encaps_to_incremental_decaps() {
    for t in tests_of(KEYGEN, None).iter() {
        let seed = seed_of(t);
        let dk = rustcrypto_dk(seed);
        let ek = dk.encapsulation_key();
        let (ct, ss) = ek.encapsulate_deterministic(&[0x5Au8; 32].into());
        let k = sp::keygen_from_seed(seed);
        let ct: Vec<u8> = ct.as_slice().to_vec();
        let ct1: [u8; 960] = ct[..960].try_into().unwrap();
        let ct2: [u8; 128] = ct[960..].try_into().unwrap();
        let got = sp::decaps(k.0.as_ref(), &ct1, &ct2).unwrap();
        assert_eq!(got.as_slice(), ss.as_slice());
        let _ = ek.to_bytes();
    }
}

/// 5: negative checks.
#[test]
fn negative_flip_ct2_and_pk2() {
    let cases = tests_of(ENCDEC, Some("encapsulation"));
    for t in &cases {
        let ek = h(t["ek"].as_str().unwrap());
        let (vector, rho) = ek.split_at(1152);
        let mut pk1 = [0u8; 64];
        pk1[..32].copy_from_slice(rho);
        pk1[32..].copy_from_slice(&sha3(&[&ek]));
        let pk2: [u8; 1152] = vector.try_into().unwrap();
        let m: [u8; 32] = h(t["m"].as_str().unwrap()).try_into().unwrap();
        let e1 = sp::encaps1(&pk1, m).unwrap();
        let ct2 = sp::encaps2(&e1.state, &pk2);
        let c_acvp = h(t["c"].as_str().unwrap());

        // flip ct2 byte: concatenation no longer equals ACVP c
        let mut bad2 = ct2;
        bad2[7] ^= 1;
        assert_ne!([e1.ct1.as_slice(), bad2.as_slice()].concat(), c_acvp);
    }
    // decaps of a flipped ct2 under a real key gives a different secret (implicit rejection)
    let t = &tests_of(KEYGEN, None)[0];
    let k = sp::keygen_from_seed(seed_of(t));
    let e1 = sp::encaps1(k.pk1(), [9u8; 32]).unwrap();
    let ct2 = sp::encaps2(&e1.state, k.pk2());
    let mut bad2 = ct2;
    bad2[0] ^= 1;
    let ss_bad = sp::decaps(k.0.as_ref(), &e1.ct1, &bad2).unwrap();
    assert_ne!(ss_bad, e1.shared_secret);
    // flipped ct1 byte too
    let mut bad1 = e1.ct1;
    bad1[100] ^= 1;
    assert_ne!(sp::decaps(k.0.as_ref(), &bad1, &ct2).unwrap(), e1.shared_secret);
    // flip pk2: hash check fails, both in the library and in an independent SHA3 recomputation
    let mut bad_pk2 = *k.pk2();
    bad_pk2[3] ^= 1;
    assert!(sp::validate_pk(k.pk1(), &bad_pk2).is_err());
    let mut ek = bad_pk2.to_vec();
    ek.extend_from_slice(&k.pk1()[..32]);
    assert_ne!(sha3(&[&ek]).as_slice(), &k.pk1()[32..]);
    // wrong lengths are errors, not panics
    assert!(sp::encaps1(&k.pk1()[..63], [0; 32]).is_err());
    assert!(sp::validate_pk(&k.pk1()[..], &bad_pk2[..1151]).is_err());
}

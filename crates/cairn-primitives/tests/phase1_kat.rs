//! Phase 1 known-answer tests (plan Task 6): hashes, signature verification, the
//! incremental ML-KEM-768 of the Braid, derandomised key generation and
//! encapsulation, and `try_seal`. Every vector comes from a primary source
//! recorded in `tests/vectors/SOURCE.md`; each file is checked against the File
//! SHA-256 column and `protected.sha256` by `phase1_support::load_vectors_strict`.

mod phase1_support;

use cairn_primitives::mlkem768_inc as inc;
use cairn_primitives::{
    aead, hash, mlkem1024, mlkem768, sig, xwing, Entropy, PrimError, SecretBytes,
};
use phase1_support::{arr, load_vectors_strict, unhex};
use serde_json::Value;

/// Entropy that replays fixed bytes.
struct Replay(Vec<u8>, usize);
impl Replay {
    fn new(b: &[u8]) -> Self {
        Replay(b.to_vec(), 0)
    }
}
impl Entropy for Replay {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        let end = self.1 + out.len();
        if end > self.0.len() {
            return Err(PrimError::Entropy);
        }
        out.copy_from_slice(&self.0[self.1..end]);
        self.1 = end;
        Ok(())
    }
}

/// All tests of one ML-KEM parameter set (and, if given, one ACVP `function`).
fn acvp_cases(file: &str, set: &str, function: Option<&str>) -> Vec<Value> {
    let v = load_vectors_strict(file);
    let mut out = Vec::new();
    for g in v["groups"].as_array().expect("groups") {
        if g["parameterSet"] != set {
            continue;
        }
        if let Some(f) = function {
            if g["function"] != f {
                continue;
            }
        }
        out.extend(g["tests"].as_array().expect("tests").iter().cloned());
    }
    out
}

fn seed_of(t: &Value) -> SecretBytes<64> {
    let mut s = unhex(&t["d"]);
    s.extend(unhex(&t["z"]));
    SecretBytes::new(s.try_into().expect("64 bytes"))
}

/// The header of an ACVP encapsulation key in FIPS 203 order: rho, then SHA3-256(ek).
fn header_of(ek: &[u8]) -> ([u8; inc::HEADER_LEN], [u8; inc::EK_VECTOR_LEN]) {
    let (vector, rho) = ek.split_at(inc::EK_VECTOR_LEN);
    let mut header = [0u8; inc::HEADER_LEN];
    header[..32].copy_from_slice(rho);
    header[32..].copy_from_slice(&hash::sha3_256(&[ek]));
    (header, vector.try_into().expect("1152 bytes"))
}

/// Numbers in the first spec section 2 row whose first cell starts with `label`.
fn spec_row_numbers(label: &str) -> Vec<usize> {
    let spec = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec/cairn-wire-v0.3.md"
    ))
    .expect("specification readable");
    let row = spec
        .lines()
        .find(|l| l.starts_with(&format!("| {label}")))
        .unwrap_or_else(|| panic!("no section 2 row starting with {label:?}"));
    let value_cell = row.split('|').nth(2).expect("value cell");
    value_cell
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().expect("number"))
        .collect()
}

// ---------------------------------------------------------------- mlkem768_inc

/// Specification section 2 rows ("Braid header", "Braid ek_vector, ct1, ct2",
/// "ML-KEM-768 ek, dk, ct, ss"), whose primary sources are the Braid specification
/// (https://signal.org/docs/specifications/mlkembraid/, constant table: ML-KEM 768
/// column HEADER_SIZE 64, EK_SIZE 1152, CT1_SIZE 960, CT2_SIZE 128) and FIPS 203 Table 3
/// (ML-KEM-768: 1184, 2400, 1088, 32). Both documents are recorded in SOURCE.md.
#[test]
fn sizes_match_spec_table() {
    assert_eq!(spec_row_numbers("Braid header"), [64]);
    assert_eq!(
        spec_row_numbers("Braid ek_vector, ct1, ct2 (ML-KEM-768)"),
        [1152, 960, 128]
    );
    assert_eq!(
        spec_row_numbers("ML-KEM-768 ek, dk, ct, ss"),
        [1184, 2400, 1088, 32]
    );
    assert_eq!(inc::HEADER_LEN, 64);
    assert_eq!(inc::EK_VECTOR_LEN, 1152);
    assert_eq!(inc::CT1_LEN, 960);
    assert_eq!(inc::CT2_LEN, 128);
    assert_eq!(inc::DK_LEN, 2400);
    assert_eq!(inc::CT1_LEN + inc::CT2_LEN, mlkem768::CT_LEN);
    assert_eq!(inc::EK_VECTOR_LEN + 32, mlkem768::PK_LEN);
    // The encapsulation state is the library's own layout (no standard): r_as_ntt
    // (3 ring elements of 512 bytes), error2 (512) and the 32-byte randomness.
    assert_eq!(inc::ENCAPS_STATE_LEN, 3 * 512 + 512 + 32);
    // Draw lengths: FIPS 203 Algorithm 16 takes d and z (32 bytes each), Algorithm 17 takes m (32).
    assert_eq!(inc::KEYGEN_SEED_LEN, 64);
    assert_eq!(inc::ENCAPS_SEED_LEN, 32);
    let cases = acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None);
    assert_eq!(
        unhex(&cases[0]["d"]).len() + unhex(&cases[0]["z"]).len(),
        inc::KEYGEN_SEED_LEN
    );
    let enc = acvp_cases(
        "mlkem_encapdecap_acvp.json",
        "ML-KEM-768",
        Some("encapsulation"),
    );
    assert_eq!(unhex(&enc[0]["m"]).len(), inc::ENCAPS_SEED_LEN);
}

#[test]
fn keygen_acvp_header_and_vector() {
    let cases = acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None);
    assert_eq!(cases.len(), 10);
    let (mut fips_order, mut braid_order) = (0, 0);
    for t in &cases {
        let ek = unhex(&t["ek"]);
        assert_eq!(ek.len(), mlkem768::PK_LEN);
        let (vector, rho) = ek.split_at(inc::EK_VECTOR_LEN);
        let (dk, header, ek_vector) = inc::keygen_derand(&seed_of(t)).expect("keygen");
        assert_eq!(
            ek_vector.as_slice(),
            vector,
            "ek_vector is ek[..1152], tcId {}",
            t["tcId"]
        );
        assert_eq!(
            &header[..32],
            rho,
            "header starts with rho, tcId {}",
            t["tcId"]
        );
        if header[32..] == hash::sha3_256(&[&ek]) {
            fips_order += 1;
        }
        if header[32..] == hash::sha3_256(&[rho, vector]) {
            braid_order += 1;
        }
        inc::validate_ek(&header, &ek_vector).expect("own key validates");
        assert_eq!(
            dk.to_bytes().expose().as_slice(),
            unhex(&t["dk"]),
            "standard-form dk equals the ACVP dk, tcId {}",
            t["tcId"]
        );
    }
    assert_eq!((fips_order, braid_order), (10, 0));
}

#[test]
fn header_hash_is_sha3_of_vector_then_seed() {
    for t in &acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None) {
        let (_dk, header, vector) = inc::keygen_derand(&seed_of(t)).expect("keygen");
        let (seed, hek) = header.split_at(32);
        assert_eq!(hek, hash::sha3_256(&[&vector, seed]), "tcId {}", t["tcId"]);
        assert_ne!(hek, hash::sha3_256(&[seed, &vector]), "tcId {}", t["tcId"]);
    }
}

#[test]
fn encaps_acvp_explicit_randomness() {
    let cases = acvp_cases(
        "mlkem_encapdecap_acvp.json",
        "ML-KEM-768",
        Some("encapsulation"),
    );
    assert_eq!(cases.len(), 5);
    for t in &cases {
        let (header, vector) = header_of(&unhex(&t["ek"]));
        inc::validate_ek(&header, &vector).expect("ACVP ek is valid");
        let m = SecretBytes::new(arr::<32>(&t["m"]));
        let (ct1, state, ss) = inc::encaps1_derand(&header, &m).expect("encaps1");
        let ct2 = inc::encaps2(&state, &header, &vector).expect("vector matches header");
        assert_eq!(
            [ct1.as_slice(), ct2.as_slice()].concat(),
            unhex(&t["c"]),
            "ct1||ct2, tcId {}",
            t["tcId"]
        );
        assert_eq!(
            ss.expose().as_slice(),
            unhex(&t["k"]),
            "shared secret, tcId {}",
            t["tcId"]
        );
    }
}

#[test]
fn decaps_acvp_through_incremental_decaps() {
    let cases = acvp_cases(
        "mlkem_encapdecap_acvp.json",
        "ML-KEM-768",
        Some("decapsulation"),
    );
    assert_eq!(cases.len(), 10);
    for t in &cases {
        let dk = inc::DecapsKey::from_bytes(&SecretBytes::new(arr::<{ inc::DK_LEN }>(&t["dk"])))
            .expect("ACVP dk");
        let c = unhex(&t["c"]);
        let (c1, c2) = c.split_at(inc::CT1_LEN);
        let ss = inc::decaps(
            &dk,
            &c1.try_into().expect("ct1"),
            &c2.try_into().expect("ct2"),
        );
        assert_eq!(ss.expose().as_slice(), unhex(&t["k"]), "tcId {}", t["tcId"]);
    }
}

#[test]
fn acvp_encapsulation_key_check_cases_match_validate_ek() {
    let cases = acvp_cases(
        "mlkem_encapdecap_acvp.json",
        "ML-KEM-768",
        Some("encapsulationKeyCheck"),
    );
    assert_eq!(cases.len(), 10);
    let (mut accepted, mut rejected) = (0, 0);
    for t in &cases {
        let ek = unhex(&t["ek"]);
        let want = t["testPassed"].as_bool().expect("testPassed");
        let got = if ek.len() == mlkem768::PK_LEN {
            let (header, vector) = header_of(&ek);
            inc::validate_ek(&header, &vector).is_ok()
        } else {
            false // a wrong-length key cannot be presented to the typed interface
        };
        assert_eq!(got, want, "tcId {}", t["tcId"]);
        if got {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    assert!(
        accepted > 0 && rejected > 0,
        "the set must hold both outcomes: {accepted} accepted, {rejected} rejected"
    );
}

fn rustcrypto_dk(seed: &SecretBytes<64>) -> ml_kem::ml_kem_768::DecapsulationKey {
    ml_kem::ml_kem_768::DecapsulationKey::from_seed((*seed.expose()).into())
}

#[test]
fn cross_incremental_encaps_to_rustcrypto_decaps() {
    use ml_kem::Decapsulate;
    let cases = acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None);
    assert_eq!(cases.len(), 10);
    for (i, t) in cases.iter().enumerate() {
        let seed = seed_of(t);
        let (dk, header, vector) = inc::keygen_derand(&seed).expect("keygen");
        let mut m = [0u8; 32];
        for (j, b) in m.iter_mut().enumerate() {
            *b = (i * 31 + j * 7 + 1) as u8;
        }
        let (ct1, state, ss) = inc::encaps1_derand(&header, &SecretBytes::new(m)).expect("encaps1");
        let ct2 = inc::encaps2(&state, &header, &vector).expect("vector matches header");
        let ct: [u8; 1088] = [ct1.as_slice(), ct2.as_slice()]
            .concat()
            .try_into()
            .expect("1088");
        let theirs = rustcrypto_dk(&seed).decapsulate(&ct.into());
        assert_eq!(
            theirs.as_slice(),
            ss.expose().as_slice(),
            "RustCrypto decapsulates ct1||ct2"
        );
        assert_eq!(inc::decaps(&dk, &ct1, &ct2), ss, "own decaps agrees");
    }
}

#[test]
fn cross_rustcrypto_encaps_to_incremental_decaps() {
    for t in &acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None) {
        let seed = seed_of(t);
        let ek = rustcrypto_dk(&seed).encapsulation_key().clone();
        let (ct, ss) = ek.encapsulate_deterministic(&[0x5Au8; 32].into());
        let (dk, _, _) = inc::keygen_derand(&seed).expect("keygen");
        let ct = ct.as_slice();
        let (c1, c2) = ct.split_at(inc::CT1_LEN);
        let got = inc::decaps(
            &dk,
            &c1.try_into().expect("ct1"),
            &c2.try_into().expect("ct2"),
        );
        assert_eq!(got.expose().as_slice(), ss.as_slice());
    }
}

#[test]
fn negative_flip_ct2_and_pk2() {
    let cases = acvp_cases(
        "mlkem_encapdecap_acvp.json",
        "ML-KEM-768",
        Some("encapsulation"),
    );
    assert_eq!(cases.len(), 5);
    for t in &cases {
        let (header, vector) = header_of(&unhex(&t["ek"]));
        let m = SecretBytes::new(arr::<32>(&t["m"]));
        let (ct1, state, _ss) = inc::encaps1_derand(&header, &m).expect("encaps1");
        let mut ct2 = inc::encaps2(&state, &header, &vector).expect("vector matches header");
        ct2[7] ^= 1;
        assert_ne!([ct1.as_slice(), ct2.as_slice()].concat(), unhex(&t["c"]));
    }
    let t = &acvp_cases("mlkem_keygen_acvp.json", "ML-KEM-768", None)[0];
    let (dk, header, vector) = inc::keygen_derand(&seed_of(t)).expect("keygen");
    let (ct1, state, ss) =
        inc::encaps1_derand(&header, &SecretBytes::new([9u8; 32])).expect("encaps1");
    let ct2 = inc::encaps2(&state, &header, &vector).expect("vector matches header");
    assert_eq!(inc::decaps(&dk, &ct1, &ct2), ss);
    let mut bad2 = ct2;
    bad2[0] ^= 1;
    assert_ne!(
        inc::decaps(&dk, &ct1, &bad2),
        ss,
        "implicit rejection, ct2 flipped"
    );
    let mut bad1 = ct1;
    bad1[100] ^= 1;
    assert_ne!(
        inc::decaps(&dk, &bad1, &ct2),
        ss,
        "implicit rejection, ct1 flipped"
    );
    let mut bad_vector = vector;
    bad_vector[3] ^= 1;
    assert_eq!(
        inc::validate_ek(&header, &bad_vector),
        Err(PrimError::InvalidPublicKey)
    );
    let mut bad_header = header;
    bad_header[40] ^= 1;
    assert_eq!(
        inc::validate_ek(&bad_header, &vector),
        Err(PrimError::InvalidPublicKey)
    );
}

// ----------------------------------------------------------------------- hashes

fn sha_cases(key: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
    let v = load_vectors_strict("sha_acvp_aft.json");
    v[key]
        .as_array()
        .expect("cases")
        .iter()
        .map(|c| {
            let msg = unhex(&c["msg"]);
            assert_eq!(msg.len() * 8, c["len"].as_u64().expect("len") as usize);
            (msg, unhex(&c["md"]))
        })
        .collect()
}

fn check_hash(f: fn(&[&[u8]]) -> [u8; 32], key: &str, expect_empty_message: bool) {
    let cases = sha_cases(key);
    assert_eq!(cases.len(), 40);
    // ACVP's SHA2-256 byte-aligned messages start at one byte; SHA3-256's set holds the empty message.
    assert_eq!(
        cases.iter().any(|(m, _)| m.is_empty()),
        expect_empty_message
    );
    assert!(
        cases.iter().any(|(m, _)| m.len() > 200),
        "a multi-block message is in the set"
    );
    for (msg, md) in &cases {
        assert_eq!(
            f(&[msg]).as_slice(),
            md.as_slice(),
            "one part, {} bytes",
            msg.len()
        );
        let third = msg.len() / 3;
        let (a, rest) = msg.split_at(third);
        let (b, c) = rest.split_at(rest.len() / 2);
        assert_eq!(
            f(&[a, b, c]).as_slice(),
            md.as_slice(),
            "three parts, {} bytes",
            msg.len()
        );
        assert_eq!(
            f(&[a, &[], b, c, &[]]).as_slice(),
            md.as_slice(),
            "empty parts are neutral"
        );
    }
    assert_eq!(f(&[]), f(&[&[]]), "no parts equals one empty part");
}

#[test]
fn sha256_matches_nist_examples() {
    check_hash(hash::sha256, "sha256", false);
}

#[test]
fn sha3_256_matches_nist_examples() {
    check_hash(hash::sha3_256, "sha3_256", true);
}

// ------------------------------------------------------------------- signatures

#[test]
fn sig_constants_match_primary_sources() {
    // RFC 8032: public key 32 octets, signature 64 octets: the lengths of the section 7.1 vectors.
    let rfc = load_vectors_strict("ed25519_rfc8032.json");
    for c in rfc["cases"].as_array().expect("cases") {
        assert_eq!(unhex(&c["pk"]).len(), sig::ED25519_PK_LEN);
        assert_eq!(unhex(&c["sig"]).len(), sig::ED25519_SIG_LEN);
    }
    assert_eq!(spec_row_numbers("Ed25519 public key, signature"), [32, 64]);
    // FIPS 204 Table 2 (https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.204.pdf), ML-DSA-65 row:
    // private key 4032, public key 1952, signature 3309.
    assert_eq!(sig::MLDSA65_PK_LEN, 1952);
    assert_eq!(sig::MLDSA65_SIG_LEN, 3309);
    assert_eq!(
        spec_row_numbers("ML-DSA-65 public key, signature"),
        [1952, 3309]
    );
    // And the lengths of the valid Wycheproof and ACVP cases.
    let w = load_vectors_strict("mldsa65_wycheproof.json");
    let valid = w["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|c| c["result"] == "valid")
        .expect("a valid case");
    assert_eq!(unhex(&valid["pk"]).len(), sig::MLDSA65_PK_LEN);
    assert_eq!(unhex(&valid["sig"]).len(), sig::MLDSA65_SIG_LEN);
    let a = load_vectors_strict("mldsa65_sigver_acvp.json");
    assert_eq!(unhex(&a["cases"][0]["pk"]).len(), sig::MLDSA65_PK_LEN);
    assert_eq!(
        unhex(&a["cases"][0]["signature"]).len(),
        sig::MLDSA65_SIG_LEN
    );
}

#[test]
fn ed25519_rfc8032_vectors() {
    let v = load_vectors_strict("ed25519_rfc8032.json");
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 5);
    assert!(
        cases.iter().any(|c| unhex(&c["msg"]).is_empty()),
        "the empty message"
    );
    assert!(cases
        .iter()
        .any(|c| unhex(&c["msg"]).len() == 1023 || unhex(&c["msg"]).len() == 1024));
    for c in cases {
        let (pk, sig_bytes, msg) = (arr(&c["pk"]), arr(&c["sig"]), unhex(&c["msg"]));
        assert_eq!(
            sig::ed25519_verify(&pk, &msg, &sig_bytes),
            Ok(()),
            "test {}",
            c["name"]
        );
        let mut other = msg.clone();
        other.push(0);
        assert!(
            sig::ed25519_verify(&pk, &other, &sig_bytes).is_err(),
            "extended message, test {}",
            c["name"]
        );
        let mut bad = sig_bytes;
        bad[10] ^= 1;
        assert!(
            sig::ed25519_verify(&pk, &msg, &bad).is_err(),
            "flipped signature, test {}",
            c["name"]
        );
    }
}

/// Wycheproof `ed25519_test.json` through `ed25519_verify` (strict verification). Every
/// class is asserted explicitly, so a library change that moves a class fails here:
/// valid cases accept, invalid cases reject, and the "acceptable" classes give what was
/// observed with ed25519-dalek 3.0.0: small-order public keys reject, mixed-order keys accept.
#[test]
fn ed25519_wycheproof_invalid_cases_reject() {
    use std::collections::BTreeMap;
    let v = load_vectors_strict("ed25519_wycheproof.json");
    let mut table: BTreeMap<String, (u32, u32)> = BTreeMap::new(); // class -> (accepted, rejected)
    for g in v["testGroups"].as_array().expect("groups") {
        let pk: [u8; 32] = arr(&g["publicKey"]["pk"]);
        for t in g["tests"].as_array().expect("tests") {
            let msg = unhex(&t["msg"]);
            let flags: Vec<&str> = t["flags"]
                .as_array()
                .expect("flags")
                .iter()
                .map(|f| f.as_str().expect("flag"))
                .collect();
            assert_eq!(flags.len(), 1, "tcId {}", t["tcId"]);
            let sig_bytes = unhex(&t["sig"]);
            let got = match <[u8; 64]>::try_from(sig_bytes.as_slice()) {
                Ok(s) => sig::ed25519_verify(&pk, &msg, &s).is_ok(),
                Err(_) => false, // a wrong-length signature is refused by the typed interface
            };
            let class = format!("{}/{}", t["result"].as_str().expect("result"), flags[0]);
            let e = table.entry(class).or_default();
            if got {
                e.0 += 1;
            } else {
                e.1 += 1;
            }
        }
    }
    let want: BTreeMap<String, (u32, u32)> = [
        ("acceptable/MixedOrderPublicKey", (21, 0)),
        ("acceptable/SmallOrderPublicKey", (0, 8)),
        ("invalid/CompressedSignature", (0, 4)),
        ("invalid/InvalidEncoding", (0, 22)),
        ("invalid/InvalidKtv", (0, 1)),
        ("invalid/InvalidSignature", (0, 20)),
        ("invalid/MixedOrderPublicKey", (0, 1)),
        ("invalid/SignatureMalleability", (0, 8)),
        ("invalid/SignatureWithGarbage", (0, 5)),
        ("invalid/TruncatedSignature", (0, 3)),
        ("valid/Ktv", (38, 0)),
        ("valid/TinkOverflow", (32, 0)),
        ("valid/Valid", (47, 0)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(table, want);
}

#[test]
fn mldsa65_acvp_sigver_cases() {
    // ACVP ML-DSA-sigVer-FIPS204, ML-DSA-65, external interface, pure: 15 cases, each with its
    // own context string. The wrapper always passes the empty context, so only a case with an
    // empty context and expected result "pass" could verify, and ACVP has none (tcId 39 is the
    // one empty-context case and expects failure). Every case must therefore be rejected.
    let v = load_vectors_strict("mldsa65_sigver_acvp.json");
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 15);
    let empty_ctx: Vec<u64> = cases
        .iter()
        .filter(|c| c["context"] == "")
        .map(|c| c["tcId"].as_u64().expect("tcId"))
        .collect();
    assert_eq!(empty_ctx, [39]);
    let passing = cases.iter().filter(|c| c["testPassed"] == true).count();
    let failing = cases.iter().filter(|c| c["testPassed"] == false).count();
    assert!(
        passing >= 3 && failing >= 1 && passing + failing == cases.len(),
        "both outcomes are present: {passing} expected to pass, {failing} expected to fail"
    );
    for c in cases {
        let r = sig::mldsa65_verify(&arr(&c["pk"]), &unhex(&c["message"]), &arr(&c["signature"]));
        assert!(
            r.is_err(),
            "tcId {} must be rejected under the empty context",
            c["tcId"]
        );
    }
}

/// The ACVP cases that are valid under their own non-empty context do verify through the
/// `ml-dsa` crate with that context (test-only use of the dependency), and the others do not.
/// So the wrapper's rejection of them above comes from the context it fixes to empty, not
/// from a parsing fault in the key or signature encoding.
#[test]
fn mldsa65_acvp_cases_verify_through_the_library_with_their_own_context() {
    use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa65, Signature, VerifyingKey};
    let v = load_vectors_strict("mldsa65_sigver_acvp.json");
    let (mut verified, mut refused) = (0, 0);
    for c in v["cases"].as_array().expect("cases") {
        let ctx = unhex(&c["context"]);
        let key = VerifyingKey::<MlDsa65>::decode(
            &EncodedVerifyingKey::<MlDsa65>::try_from(unhex(&c["pk"]).as_slice()).expect("pk"),
        );
        let sig_bytes = unhex(&c["signature"]);
        let encoded =
            EncodedSignature::<MlDsa65>::try_from(sig_bytes.as_slice()).expect("signature size");
        let ok = match Signature::<MlDsa65>::decode(&encoded) {
            Some(signature) => key.verify_with_context(&unhex(&c["message"]), &ctx, &signature),
            None => false,
        };
        assert_eq!(ok, c["testPassed"] == true, "tcId {}", c["tcId"]);
        if ok {
            assert!(!ctx.is_empty(), "tcId {}", c["tcId"]);
            verified += 1;
        } else {
            refused += 1;
        }
    }
    assert_eq!((verified, refused), (3, 12));
}

#[test]
fn mldsa65_wycheproof_empty_context_valid_and_invalid() {
    let v = load_vectors_strict("mldsa65_wycheproof.json");
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 17);
    let (mut valid_ok, mut invalid_rejected, mut ctx_rejected) = (0, 0, 0);
    for c in cases {
        let ctx = unhex(&c["ctx"]);
        let (pk, signature, msg) = (unhex(&c["pk"]), unhex(&c["sig"]), unhex(&c["msg"]));
        let got = match (
            <[u8; 1952]>::try_from(pk.as_slice()),
            <[u8; 3309]>::try_from(signature.as_slice()),
        ) {
            (Ok(p), Ok(s)) => sig::mldsa65_verify(&p, &msg, &s).is_ok(),
            _ => false, // wrong-length key or signature: refused by the typed interface
        };
        if !ctx.is_empty() {
            // Valid under a non-empty context, so it must not verify under the empty one.
            assert!(!got, "tcId {} verifies under the empty context", c["tcId"]);
            ctx_rejected += 1;
        } else if c["result"] == "valid" {
            assert!(got, "tcId {} {:?}", c["tcId"], c["flags"]);
            valid_ok += 1;
        } else {
            assert!(!got, "tcId {} {:?}", c["tcId"], c["flags"]);
            invalid_rejected += 1;
        }
    }
    assert_eq!((valid_ok, invalid_rejected, ctx_rejected), (7, 8, 2));
}

// ------------------------------------------------- derandomised keygen and encaps

#[test]
fn derand_keygen_and_encaps_match_existing_kats() {
    // X-Wing, draft-connolly-cfrg-xwing-kem-11 Appendix C.
    let v = load_vectors_strict("xwing_draft11.json");
    let vectors = v["vectors"].as_array().expect("vectors");
    assert_eq!(vectors.len(), 3);
    assert_eq!(unhex(&vectors[0]["seed"]).len(), xwing::KEYGEN_SEED_LEN);
    assert_eq!(unhex(&vectors[0]["eseed"]).len(), xwing::ENCAPS_SEED_LEN);
    for (i, t) in vectors.iter().enumerate() {
        let (dk, pk) = xwing::keygen_derand(&SecretBytes::new(arr(&t["seed"]))).expect("keygen");
        assert_eq!(pk.as_slice(), unhex(&t["pk"]), "pk, vector {i}");
        let (ct, ss) =
            xwing::encaps_derand(&pk, &SecretBytes::new(arr(&t["eseed"]))).expect("encaps");
        assert_eq!(ct.as_slice(), unhex(&t["ct"]), "ct, vector {i}");
        assert_eq!(ss.expose().as_slice(), unhex(&t["ss"]), "ss, vector {i}");
        assert_eq!(xwing::decaps(&dk, &ct), ss);
        // The drawing functions are "draw, then call the derandomised function".
        let (_, pk2) = xwing::keygen(&mut Replay::new(&unhex(&t["seed"]))).expect("keygen");
        assert_eq!(pk2, pk);
        let (ct2, ss2) = xwing::encaps(&pk, &mut Replay::new(&unhex(&t["eseed"]))).expect("encaps");
        assert_eq!((ct2, ss2), (ct, ss));
    }
}

macro_rules! mlkem_derand_kat {
    ($name:ident, $set:ident, $param:literal) => {
        #[test]
        fn $name() {
            let kg = acvp_cases("mlkem_keygen_acvp.json", $param, None);
            let enc = acvp_cases("mlkem_encapdecap_acvp.json", $param, Some("encapsulation"));
            assert_eq!((kg.len(), enc.len()), (10, 5));
            assert_eq!(
                unhex(&kg[0]["d"]).len() + unhex(&kg[0]["z"]).len(),
                $set::KEYGEN_SEED_LEN
            );
            assert_eq!(unhex(&enc[0]["m"]).len(), $set::ENCAPS_SEED_LEN);
            for t in &kg {
                let (dk, ek) = $set::keygen_derand(&seed_of_any(t)).expect("keygen");
                assert_eq!(ek.as_slice(), unhex(&t["ek"]), "ek, tcId {}", t["tcId"]);
                let (ct, ss) =
                    $set::encaps_derand(&ek, &SecretBytes::new([7u8; 32])).expect("encaps");
                assert_eq!($set::decaps(&dk, &ct), ss);
                // `dk` against the ACVP `dk`: the wrapper does not expose the key bytes, so
                // load the ACVP key and require the same answers, for a valid ciphertext and
                // for a modified one (implicit rejection depends on `z` and on `dk_pke`).
                let acvp_dk =
                    $set::DecapsKey::from_expanded_bytes(&unhex(&t["dk"])).expect("acvp dk");
                assert_eq!($set::decaps(&acvp_dk, &ct), ss, "dk, tcId {}", t["tcId"]);
                let mut bad = ct;
                bad[5] ^= 1;
                assert_eq!(
                    $set::decaps(&dk, &bad),
                    $set::decaps(&acvp_dk, &bad),
                    "dk on a modified ciphertext, tcId {}",
                    t["tcId"]
                );
                assert_ne!($set::decaps(&dk, &bad), ss);
                // The drawing `keygen` is "draw, then call `keygen_derand`".
                let mut drawn = unhex(&t["d"]);
                drawn.extend(unhex(&t["z"]));
                let (dk2, ek2) = $set::keygen(&mut Replay::new(&drawn)).expect("keygen");
                assert_eq!(ek2, ek, "drawn ek, tcId {}", t["tcId"]);
                assert_eq!($set::decaps(&dk2, &ct), ss, "drawn dk, tcId {}", t["tcId"]);
                assert_eq!($set::decaps(&dk2, &bad), $set::decaps(&dk, &bad));
            }
            for t in &enc {
                let ek: [u8; $set::PK_LEN] = arr(&t["ek"]);
                let (ct, ss) =
                    $set::encaps_derand(&ek, &SecretBytes::new(arr(&t["m"]))).expect("encaps");
                assert_eq!(ct.as_slice(), unhex(&t["c"]), "c, tcId {}", t["tcId"]);
                assert_eq!(
                    ss.expose().as_slice(),
                    unhex(&t["k"]),
                    "k, tcId {}",
                    t["tcId"]
                );
                let (ct2, ss2) =
                    $set::encaps(&ek, &mut Replay::new(&unhex(&t["m"]))).expect("encaps");
                assert_eq!((ct2, ss2), (ct, ss));
            }
        }
    };
}

fn seed_of_any<const N: usize>(t: &Value) -> SecretBytes<N> {
    let mut s = unhex(&t["d"]);
    s.extend(unhex(&t["z"]));
    SecretBytes::new(s.try_into().expect("seed length"))
}

mlkem_derand_kat!(derand_mlkem1024_matches_acvp, mlkem1024, "ML-KEM-1024");
mlkem_derand_kat!(derand_mlkem768_matches_acvp, mlkem768, "ML-KEM-768");

// ------------------------------------------------------------------------ AEAD

#[test]
fn try_seal_matches_rfc8452() {
    let v = load_vectors_strict("aes_256_gcm_siv_rfc8452.json");
    let cases = v["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 26);
    for (i, c) in cases.iter().enumerate() {
        let key = SecretBytes::new(arr::<32>(&c["key"]));
        let (nonce, aad, pt, result) = (
            arr::<12>(&c["nonce"]),
            unhex(&c["aad"]),
            unhex(&c["plaintext"]),
            unhex(&c["result"]),
        );
        assert_eq!(
            aead::try_seal(&key, &nonce, &aad, &pt),
            Ok(result.clone()),
            "case {i}"
        );
        assert_eq!(aead::open(&key, &nonce, &aad, &result), Ok(pt), "case {i}");
    }
}

/// Through the public interface this asserts only that a successful `try_seal` returns
/// `plaintext.len() + TAG_LEN` bytes (never fewer, so an empty vector cannot stand for a
/// success). It cannot reach the error branch: the library fails only above 2^36 bytes. That
/// branch, the mapping of a library seal error to `Err(InvalidLength)` and never to an empty
/// `Ok`, is covered by the unit test `aead::seal_result_tests` inside the crate.
#[test]
fn try_seal_error_is_not_empty_output() {
    let key = SecretBytes::new([3u8; 32]);
    for len in [0usize, 1, 15, 16, 17, 1000] {
        let sealed = aead::try_seal(&key, &[1u8; 12], b"aad", &vec![9u8; len]).expect("seal");
        assert_eq!(sealed.len(), len + aead::TAG_LEN);
    }
}

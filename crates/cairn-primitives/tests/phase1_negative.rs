//! Phase 1 negative and robustness tests (plan Task 6): the secret-key error, stricter
//! copies of two weak guards in the protected `kat.rs` and `common/mod.rs`, and inputs
//! that must be refused without a panic (R9). A panic in any of these fails the test.

mod phase1_support;

use cairn_primitives::mlkem768_inc as inc;
use cairn_primitives::{mlkem1024, mlkem768, sig, x25519, xwing, PrimError, SecretBytes};
use phase1_support::{
    arr, file_sha_column_is, load_vectors_strict, sha256_hex, unhex, vectors_dir,
};

fn valid_dk_768() -> [u8; inc::DK_LEN] {
    let v = load_vectors_strict("mlkem_encapdecap_acvp.json");
    let g = v["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .find(|g| g["parameterSet"] == "ML-KEM-768" && g["function"] == "decapsulation")
        .expect("decapsulation group");
    arr(&g["tests"][0]["dk"])
}

// ------------------------------------------------------ the secret-key error

#[test]
fn secret_key_check_failure_has_its_own_error() {
    // FIPS 203 dk = dk_pke (1152) | ek (1184) | H(ek) (32) | z (32): flip a byte of H(ek).
    let good = valid_dk_768();
    assert!(
        inc::DecapsKey::from_bytes(&SecretBytes::new(good)).is_ok(),
        "the unmodified key loads"
    );
    assert!(mlkem768::DecapsKey::from_expanded_bytes(&good).is_ok());
    let mut bad = good;
    bad[1152 + 1184] ^= 1;
    assert_eq!(
        inc::DecapsKey::from_bytes(&SecretBytes::new(bad)).err(),
        Some(PrimError::InvalidSecretKey)
    );
    assert_eq!(
        mlkem768::DecapsKey::from_expanded_bytes(&bad).err(),
        Some(PrimError::InvalidSecretKey)
    );
    // A flipped byte inside the embedded ek breaks the same hash check.
    let mut bad_ek = good;
    bad_ek[1152 + 5] ^= 0x80;
    assert_eq!(
        inc::DecapsKey::from_bytes(&SecretBytes::new(bad_ek)).err(),
        Some(PrimError::InvalidSecretKey)
    );
    assert_eq!(
        mlkem768::DecapsKey::from_expanded_bytes(&bad_ek).err(),
        Some(PrimError::InvalidSecretKey)
    );
    // The same for ML-KEM-1024.
    let v = load_vectors_strict("mlkem_encapdecap_acvp.json");
    let g = v["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .find(|g| g["parameterSet"] == "ML-KEM-1024" && g["function"] == "decapsulation")
        .expect("group");
    let mut dk1024 = unhex(&g["tests"][0]["dk"]);
    assert!(mlkem1024::DecapsKey::from_expanded_bytes(&dk1024).is_ok());
    let hash_at = 1536 + 1568;
    dk1024[hash_at] ^= 1;
    assert_eq!(
        mlkem1024::DecapsKey::from_expanded_bytes(&dk1024).err(),
        Some(PrimError::InvalidSecretKey)
    );
    // Wrong length stays a length error.
    assert_eq!(
        mlkem1024::DecapsKey::from_expanded_bytes(&dk1024[1..]).err(),
        Some(PrimError::InvalidLength)
    );
    // And the variant is distinct from the public-key one.
    assert_ne!(PrimError::InvalidSecretKey, PrimError::InvalidPublicKey);
}

// ------------------------------------- stricter copies of two weak guards (T7)

#[test]
fn strict_source_row_check_ignores_the_upstream_column() {
    let d = "a".repeat(64);
    let u = "b".repeat(64);
    let row = format!("| `f.json` | src | 2026-11-17 | `{d}` | `{u}` (rfc.txt) | how |");
    assert!(file_sha_column_is(&row, &d));
    // `common::load_vectors` uses `row.contains(digest)`, which would accept this: the
    // digest sits only in the Upstream SHA-256 column.
    assert!(row.contains(&u));
    assert!(!file_sha_column_is(&row, &u));
    assert!(!file_sha_column_is("| `f.json` | too | few |", &d));
}

#[test]
fn every_vector_file_is_in_its_file_sha_column_and_in_protected_sha256() {
    let source = std::fs::read_to_string(vectors_dir().join("SOURCE.md")).expect("SOURCE.md");
    let manifest = std::fs::read_to_string(vectors_dir().join("../../../../protected.sha256"))
        .expect("protected.sha256");
    let mut checked = 0;
    for entry in std::fs::read_dir(vectors_dir()).expect("vectors dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("name")
            .to_string();
        let digest = sha256_hex(&std::fs::read(&path).expect("read"));
        let rows: Vec<&str> = source
            .lines()
            .filter(|l| l.starts_with(&format!("| `{name}`")))
            .collect();
        assert_eq!(rows.len(), 1, "{name}: one SOURCE.md row");
        assert!(
            file_sha_column_is(rows[0], &digest),
            "{name}: File SHA-256 column"
        );
        let want = format!("{digest}  crates/cairn-primitives/tests/vectors/{name}");
        assert!(
            manifest.lines().any(|l| l == want),
            "{name}: protected.sha256"
        );
        checked += 1;
    }
    assert!(checked >= 16, "only {checked} vector files found");
}

/// `kat.rs::x25519_rfc7748` runs its iterated check only for labels that exist in the
/// file, and asserts nothing if `iterated` is empty. Here the labels must be exactly 1 and
/// 1000 and every one must be compared.
#[test]
fn x25519_iterated_vectors_are_not_vacuous() {
    let v = load_vectors_strict("x25519_rfc7748.json");
    let iterated = v["iterated"].as_object().expect("iterated object");
    let mut labels: Vec<usize> = iterated
        .keys()
        .map(|k| k.parse().expect("numeric label"))
        .collect();
    labels.sort_unstable();
    assert_eq!(labels, [1, 1000]);
    let mut k = SecretBytes::new({
        let mut nine = [0u8; 32];
        nine[0] = 9;
        nine
    });
    let mut u = *k.expose();
    let mut compared = 0;
    for step in 1..=1000usize {
        let next = x25519::dh(&k, &u).expect("dh");
        u = *k.expose();
        k = next;
        if let Some(expected) = iterated.get(&step.to_string()) {
            assert_eq!(
                k.expose().as_slice(),
                unhex(expected),
                "after {step} iterations"
            );
            compared += 1;
        }
    }
    assert_eq!(compared, iterated.len());
}

// ------------------------------------------------ no panic, no partial output

#[test]
fn inc_functions_do_not_panic_on_arbitrary_bytes() {
    for fill in [0x00u8, 0x01, 0x7F, 0xFF] {
        let header = [fill; inc::HEADER_LEN];
        let vector = [fill; inc::EK_VECTOR_LEN];
        let state = inc::EncapsState::from_bytes(&SecretBytes::new([fill; inc::ENCAPS_STATE_LEN]));
        let _ = inc::encaps2(&state, &header, &vector);
        let _ = inc::validate_ek(&header, &vector);
        let _ = inc::encaps1_derand(&header, &SecretBytes::new([fill; inc::ENCAPS_SEED_LEN]));
        assert!(
            inc::DecapsKey::from_bytes(&SecretBytes::new([fill; inc::DK_LEN])).is_err(),
            "fill {fill:#x}"
        );
    }
    // A key whose hash was recomputed over garbage still must not panic when used.
    let good = valid_dk_768();
    let dk = inc::DecapsKey::from_bytes(&SecretBytes::new(good)).expect("valid key");
    for fill in [0x00u8, 0xFF] {
        let _ = inc::decaps(&dk, &[fill; inc::CT1_LEN], &[fill; inc::CT2_LEN]);
    }
}

#[test]
fn state_and_key_round_trip_through_bytes() {
    let t = load_vectors_strict("mlkem_keygen_acvp.json");
    let g = t["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .find(|g| g["parameterSet"] == "ML-KEM-768")
        .expect("768");
    let mut seed = unhex(&g["tests"][0]["d"]);
    seed.extend(unhex(&g["tests"][0]["z"]));
    let (dk, header, vector) =
        inc::keygen_derand(&SecretBytes::new(seed.try_into().expect("64"))).expect("keygen");
    let dk2 = inc::DecapsKey::from_bytes(&dk.to_bytes()).expect("reload");
    let (ct1, state, ss) =
        inc::encaps1_derand(&header, &SecretBytes::new([4u8; 32])).expect("encaps1");
    let state2 = inc::EncapsState::from_bytes(&state.to_bytes());
    assert_eq!(
        inc::encaps2(&state, &header, &vector),
        inc::encaps2(&state2, &header, &vector)
    );
    let ct2 = inc::encaps2(&state2, &header, &vector).expect("matching vector");
    assert_eq!(inc::decaps(&dk2, &ct1, &ct2), ss);
    assert_eq!(format!("{dk:?}"), "DecapsKey(..)");
    assert_eq!(format!("{state:?}"), "EncapsState(..)");
}

#[test]
fn signature_verifiers_refuse_garbage_without_panicking() {
    for fill in [0x00u8, 0x01, 0x7F, 0x80, 0xFF] {
        let r = sig::ed25519_verify(
            &[fill; sig::ED25519_PK_LEN],
            b"m",
            &[fill; sig::ED25519_SIG_LEN],
        );
        assert!(r.is_err(), "ed25519 fill {fill:#x}");
        let r = sig::mldsa65_verify(
            &[fill; sig::MLDSA65_PK_LEN],
            b"m",
            &[fill; sig::MLDSA65_SIG_LEN],
        );
        assert!(r.is_err(), "ml-dsa fill {fill:#x}");
    }
}

#[test]
fn derand_encaps_rejects_a_malformed_public_key() {
    let mut bad = [0u8; mlkem768::PK_LEN];
    bad[0] = 0xFF;
    bad[1] = 0xFF;
    assert_eq!(
        mlkem768::encaps_derand(&bad, &SecretBytes::new([1u8; 32])).err(),
        Some(PrimError::InvalidPublicKey)
    );
    let mut bad = [0u8; mlkem1024::PK_LEN];
    bad[0] = 0xFF;
    bad[1] = 0xFF;
    assert_eq!(
        mlkem1024::encaps_derand(&bad, &SecretBytes::new([1u8; 32])).err(),
        Some(PrimError::InvalidPublicKey)
    );
    let (_dk, mut pk) = xwing::keygen_derand(&SecretBytes::new([5u8; 32])).expect("keygen");
    pk[0] = 0xFF;
    pk[1] = 0xFF;
    assert_eq!(
        xwing::encaps_derand(&pk, &SecretBytes::new([1u8; 64])).err(),
        Some(PrimError::InvalidPublicKey)
    );
}

// ------------------------------------- the key is checked before entropy is drawn

struct FailingEntropy;
impl cairn_primitives::Entropy for FailingEntropy {
    fn fill(&mut self, _: &mut [u8]) -> Result<(), PrimError> {
        Err(PrimError::Entropy)
    }
}

/// A bad public key must be reported as such even when the entropy source also fails, and a
/// good key with a failing source must still report the entropy error.
#[test]
fn encaps_checks_the_public_key_before_drawing_entropy() {
    let mut bad = [0u8; mlkem768::PK_LEN];
    bad[0] = 0xFF;
    bad[1] = 0xFF;
    assert_eq!(
        mlkem768::encaps(&bad, &mut FailingEntropy).err(),
        Some(PrimError::InvalidPublicKey)
    );
    let mut bad = [0u8; mlkem1024::PK_LEN];
    bad[0] = 0xFF;
    bad[1] = 0xFF;
    assert_eq!(
        mlkem1024::encaps(&bad, &mut FailingEntropy).err(),
        Some(PrimError::InvalidPublicKey)
    );
    let (_dk, mut pk) = xwing::keygen_derand(&SecretBytes::new([5u8; 32])).expect("keygen");
    assert_eq!(
        xwing::encaps(&pk, &mut FailingEntropy).err(),
        Some(PrimError::Entropy),
        "a good key with a failing source reports the entropy error"
    );
    pk[0] = 0xFF;
    pk[1] = 0xFF;
    assert_eq!(
        xwing::encaps(&pk, &mut FailingEntropy).err(),
        Some(PrimError::InvalidPublicKey)
    );
    let (_dk, good) = mlkem768::keygen_derand(&SecretBytes::new([6u8; 64])).expect("keygen");
    assert_eq!(
        mlkem768::encaps(&good, &mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
}

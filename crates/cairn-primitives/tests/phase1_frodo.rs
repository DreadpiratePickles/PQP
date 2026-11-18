//! FrodoKEM-1344-SHAKE wrapper tests (plan Task 6 Step 7), compiled only with the
//! `pairing-frodo` feature. `frodo_wrapper_exposes_no_message` pins the type of `decaps`;
//! the `compile_fail` doc tests in `src/frodo1344.rs` (they run with this feature too) try
//! to take a second value out of it and to read the key's inner field.
#![cfg(feature = "pairing-frodo")]

mod phase1_support;

use cairn_primitives::frodo1344 as frodo;
use cairn_primitives::{Entropy, PrimError, SecretBytes};
use phase1_support::{load_vectors_strict, unhex};

struct Replay(Vec<u8>, usize);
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

/// FrodoKEM standard proposal (2023-03-14), Table A.5, FrodoKEM-1344 row (recorded in SOURCE.md):
/// 43,088 (sk), 21,520 (pk), 21,696 (ct), 32 (ss). The seed lengths are checked in
/// `frodo_seed_lengths_match_the_library_and_the_specification`.
#[test]
fn frodo_wrapper_lengths() {
    assert_eq!(frodo::SK_LEN, 43_088);
    assert_eq!(frodo::PK_LEN, 21_520);
    assert_eq!(frodo::CT_LEN, 21_696);
    assert_eq!(frodo::SS_LEN, 32);
    let v = load_vectors_strict("frodokem1344_shake_kat.json");
    let c = &v["cases"][0];
    assert_eq!(unhex(&c["pk"]).len(), frodo::PK_LEN);
    assert_eq!(unhex(&c["sk"]).len(), frodo::SK_LEN);
    assert_eq!(unhex(&c["ct"]).len(), frodo::CT_LEN);
    assert_eq!(unhex(&c["ss"]).len(), frodo::SS_LEN);
}

#[test]
fn frodo_wrapper_decapsulates_the_reference_kat_and_returns_the_secret_only() {
    let v = load_vectors_strict("frodokem1344_shake_kat.json");
    let c = &v["cases"][0];
    let dk = frodo::DecapsKey::from_bytes(&unhex(&c["sk"])).expect("reference sk");
    let ct = unhex(&c["ct"]);
    let ss: SecretBytes<32> = frodo::decaps(&dk, &ct).expect("decaps");
    assert_eq!(ss.expose().as_slice(), unhex(&c["ss"]));
    let mut bad = ct.clone();
    bad[100] ^= 1;
    let rejected = frodo::decaps(&dk, &bad).expect("implicit rejection is not an error");
    assert_ne!(rejected, ss);
    assert_eq!(format!("{dk:?}"), "DecapsKey(..)");
}

#[test]
fn frodo_derand_is_deterministic_and_round_trips() {
    let seed = SecretBytes::new([0x11u8; frodo::KEYGEN_SEED_LEN]);
    let (dk, pk) = frodo::keygen_derand(&seed).expect("keygen");
    let (_, pk_again) = frodo::keygen_derand(&seed).expect("keygen");
    assert_eq!(pk, pk_again);
    assert_eq!(pk.len(), frodo::PK_LEN);
    let (_, other) =
        frodo::keygen_derand(&SecretBytes::new([0x12u8; frodo::KEYGEN_SEED_LEN])).expect("keygen");
    assert_ne!(pk, other);
    let eseed = SecretBytes::new([0x33u8; frodo::ENCAPS_SEED_LEN]);
    let (ct, ss) = frodo::encaps_derand(&pk, &eseed).expect("encaps");
    assert_eq!(ct.len(), frodo::CT_LEN);
    assert_eq!(
        frodo::encaps_derand(&pk, &eseed).expect("encaps"),
        (ct.clone(), ss)
    );
    let ss_back = frodo::decaps(&dk, &ct).expect("decaps");
    let (ct2, ss2) = frodo::encaps_derand(&pk, &eseed).expect("encaps");
    assert_eq!(
        (ct2, ss2),
        (ct.clone(), frodo::decaps(&dk, &ct).expect("decaps"))
    );
    assert_eq!(ss_back, frodo::decaps(&dk, &ct).expect("decaps"));
    // The drawing functions are "draw, then call the derandomised function".
    let (_, pk_drawn) =
        frodo::keygen(&mut Replay(vec![0x11u8; frodo::KEYGEN_SEED_LEN], 0)).expect("keygen");
    assert_eq!(pk_drawn, pk);
    let (ct_drawn, ss_drawn) =
        frodo::encaps(&pk, &mut Replay(vec![0x33u8; frodo::ENCAPS_SEED_LEN], 0)).expect("encaps");
    assert_eq!(ct_drawn, ct);
    assert_eq!(ss_drawn, ss_back);
}

#[test]
fn frodo_wrapper_refuses_bad_input_without_panicking() {
    let (dk, pk) =
        frodo::keygen_derand(&SecretBytes::new([0x21u8; frodo::KEYGEN_SEED_LEN])).expect("keygen");
    assert_eq!(
        frodo::decaps(&dk, &[0u8; 10]).err(),
        Some(PrimError::InvalidLength)
    );
    assert_eq!(
        frodo::encaps_derand(&pk[1..], &SecretBytes::new([0u8; frodo::ENCAPS_SEED_LEN])).err(),
        Some(PrimError::InvalidLength)
    );
    assert_eq!(
        frodo::DecapsKey::from_bytes(&[0u8; 5]).err(),
        Some(PrimError::InvalidLength)
    );
    let _ = frodo::decaps(&dk, &vec![0xFFu8; frodo::CT_LEN]);
    let _ = frodo::decaps(&dk, &vec![0x00u8; frodo::CT_LEN]);
    let _ = frodo::encaps_derand(
        &vec![0xFFu8; frodo::PK_LEN],
        &SecretBytes::new([1u8; frodo::ENCAPS_SEED_LEN]),
    );
    struct Failing;
    impl Entropy for Failing {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), PrimError> {
            Err(PrimError::Entropy)
        }
    }
    assert_eq!(frodo::keygen(&mut Failing).err(), Some(PrimError::Entropy));
    assert_eq!(
        frodo::encaps(&pk, &mut Failing).err(),
        Some(PrimError::Entropy)
    );
}

/// The seed lengths, against the vendored crate and against the FrodoKEM specification.
///
/// Library: `vendor/frodo-kem-rs-nostd/src/hazmat/traits.rs` lines 80 to 86 define `BYTES_MU`,
/// `BYTES_SALT = 2 * SHARED_SECRET_LENGTH` and `KEY_SEED_SIZE`; `src/lib.rs` lines 879 to 881
/// expose them as `AlgorithmParams::{message_length, salt_length, key_seed_length}`.
///
/// Specification: FrodoKEM standard proposal (2023-03-14, hash in `tests/vectors/SOURCE.md`),
/// section 8.1 step 1 (key generation chooses `s`, `seedSE`, `z` of `len_sec`, `len_SE`,
/// `len_A` bits) and section 8.2 step 1 (encapsulation chooses `u`, `salt` of `len_sec`,
/// `len_salt` bits). The 1344 column of Table A.1 gives `len_sec` 256 and `len_A` 128, and the
/// FrodoKEM-1344 column of Table A.2 gives `len_SE` 512 and `len_salt` 512 (all in bits).
#[test]
fn frodo_seed_lengths_match_the_library_and_the_specification() {
    let params = frodo_kem_rs::Algorithm::FrodoKem1344Shake.params();
    assert_eq!(frodo::KEYGEN_SEED_LEN, params.key_seed_length);
    assert_eq!(
        frodo::ENCAPS_SEED_LEN,
        params.message_length + params.salt_length
    );
    let (len_sec, len_a, len_se, len_salt) = (256usize, 128usize, 512usize, 512usize);
    assert_eq!(params.message_length * 8, len_sec, "u has len_sec bits");
    assert_eq!(params.salt_length * 8, len_salt);
    assert_eq!(
        frodo::KEYGEN_SEED_LEN * 8,
        len_sec + len_se + len_a,
        "s || seedSE || z"
    );
    assert_eq!(frodo::ENCAPS_SEED_LEN * 8, len_sec + len_salt, "u || salt");
    assert_eq!(frodo::SS_LEN * 8, len_sec, "shared secret has len_sec bits");
}

/// The decapsulation function returns the shared secret and nothing else: its exact type is
/// pinned, so it cannot start returning the decrypted message (advisory GHSA-9p4m-92ff-mw8p)
/// without this test failing to compile.
#[test]
fn frodo_wrapper_exposes_no_message() {
    let _: fn(&frodo::DecapsKey, &[u8]) -> Result<SecretBytes<32>, PrimError> = frodo::decaps;
    type EncapsDerand = fn(
        &[u8],
        &SecretBytes<{ frodo::ENCAPS_SEED_LEN }>,
    ) -> Result<(Vec<u8>, SecretBytes<32>), PrimError>;
    let _: EncapsDerand = frodo::encaps_derand;
}

/// Too short, too long and empty inputs are errors for every function that takes a slice.
#[test]
fn frodo_wrapper_rejects_wrong_lengths() {
    let (dk, pk) =
        frodo::keygen_derand(&SecretBytes::new([0x31u8; frodo::KEYGEN_SEED_LEN])).expect("keygen");
    let (ct, _ss) = frodo::encaps_derand(&pk, &SecretBytes::new([0x32u8; frodo::ENCAPS_SEED_LEN]))
        .expect("encaps");
    let eseed = SecretBytes::new([1u8; frodo::ENCAPS_SEED_LEN]);
    // The empty input, one byte too few and one byte too many.
    let resized = |good: &[u8]| -> Vec<Vec<u8>> {
        let mut longer = good.to_vec();
        longer.push(0);
        vec![Vec::new(), good[..good.len() - 1].to_vec(), longer]
    };
    for bad in resized(&pk) {
        assert_eq!(
            frodo::encaps_derand(&bad, &eseed).err(),
            Some(PrimError::InvalidLength),
            "encaps_derand, {} bytes",
            bad.len()
        );
        assert_eq!(
            frodo::encaps(&bad, &mut Replay(vec![1u8; frodo::ENCAPS_SEED_LEN], 0)).err(),
            Some(PrimError::InvalidLength),
            "encaps, {} bytes",
            bad.len()
        );
    }
    for bad in resized(&ct) {
        assert_eq!(
            frodo::decaps(&dk, &bad).err(),
            Some(PrimError::InvalidLength),
            "decaps, {} bytes",
            bad.len()
        );
    }
    let sk = unhex(&load_vectors_strict("frodokem1344_shake_kat.json")["cases"][0]["sk"]);
    assert!(frodo::DecapsKey::from_bytes(&sk).is_ok());
    for bad in resized(&sk) {
        assert_eq!(
            frodo::DecapsKey::from_bytes(&bad).err(),
            Some(PrimError::InvalidLength),
            "from_bytes, {} bytes",
            bad.len()
        );
    }
}

/// A bad public key is reported as such even when the entropy source also fails.
#[test]
fn frodo_encaps_checks_the_public_key_before_drawing_entropy() {
    struct Failing;
    impl Entropy for Failing {
        fn fill(&mut self, _: &mut [u8]) -> Result<(), PrimError> {
            Err(PrimError::Entropy)
        }
    }
    assert_eq!(
        frodo::encaps(&[0u8; 5], &mut Failing).err(),
        Some(PrimError::InvalidLength)
    );
    let (_dk, pk) =
        frodo::keygen_derand(&SecretBytes::new([0x31u8; frodo::KEYGEN_SEED_LEN])).expect("keygen");
    assert_eq!(
        frodo::encaps(&pk, &mut Failing).err(),
        Some(PrimError::Entropy)
    );
}

//! FrodoKEM-1344-SHAKE wrapper tests (plan Task 6 Step 7), compiled only with the
//! `pairing-frodo` feature. The "no message accessor" check is the pair of `compile_fail`
//! doc tests in `src/frodo1344.rs` (they run with this feature too).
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
/// 43,088 (sk), 21,520 (pk), 21,696 (ct), 32 (ss). The seed lengths are the values taken by the
/// pinned implementation (specification section 6.5, draws I3 and R4, "UNSOURCED"): they are
/// recorded here and in the Task 16 pairing vectors, not quoted from a standard.
#[test]
fn frodo_wrapper_lengths() {
    assert_eq!(frodo::SK_LEN, 43_088);
    assert_eq!(frodo::PK_LEN, 21_520);
    assert_eq!(frodo::CT_LEN, 21_696);
    assert_eq!(frodo::SS_LEN, 32);
    assert_eq!((frodo::KEYGEN_SEED_LEN, frodo::ENCAPS_SEED_LEN), (112, 96));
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

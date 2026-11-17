//! One macro that stamps out the ML-KEM wrapper for a parameter set, so the
//! 768 and 1024 modules cannot drift apart.

macro_rules! define_mlkem {
    ($set:ident, $params:ident, $label:literal) => {
        use crate::{Entropy, PrimError, SecretBytes};
        use ml_kem::{
            array::typenum::Unsigned, kem::Kem, Decapsulate, KeyExport, KeySizeUser, TryKeyInit,
        };
        use zeroize::Zeroize;

        type Params = ml_kem::$set::$params;
        type Dk = ml_kem::$set::DecapsulationKey;
        type Ek = ml_kem::$set::EncapsulationKey;

        /// Encapsulation (public) key length in bytes, from the ml-kem crate's
        /// type-level size for this parameter set.
        pub const PK_LEN: usize = <<Ek as KeySizeUser>::KeySize as Unsigned>::USIZE;
        /// Ciphertext length in bytes, from the ml-kem crate's type-level size.
        pub const CT_LEN: usize = <<Params as Kem>::CiphertextSize as Unsigned>::USIZE;
        /// Shared secret length in bytes.
        pub const SS_LEN: usize = <<Params as Kem>::SharedKeySize as Unsigned>::USIZE;

        /// Seed length FIPS 203 draws for key generation: `d || z`.
        const SEED_LEN: usize = 64;
        /// Randomness length FIPS 203 draws for encapsulation: `m`.
        const M_LEN: usize = 32;

        /// A decapsulation (secret) key. The underlying key wipes itself on drop.
        pub struct DecapsKey(Dk);

        impl core::fmt::Debug for DecapsKey {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str("DecapsKey(..)")
            }
        }

        impl DecapsKey {
            /// Loads a decapsulation key from the expanded FIPS 203 encoding
            /// (the form NIST's ACVP vectors use). Key generation here stores a
            /// seed instead; this exists for interoperability and for the
            /// decapsulation known-answer tests.
            ///
            /// # Errors
            /// [`PrimError::InvalidLength`] when `bytes` is not the expanded key
            /// length; [`PrimError::InvalidPublicKey`] when the embedded
            /// encapsulation key or its hash fails the FIPS 203 checks.
            #[allow(deprecated)]
            pub fn from_expanded_bytes(bytes: &[u8]) -> Result<Self, PrimError> {
                let expanded = ml_kem::$set::ExpandedDecapsulationKey::try_from(bytes)
                    .map_err(|_| PrimError::InvalidLength)?;
                Dk::from_expanded(&expanded)
                    .map(DecapsKey)
                    .map_err(|_| PrimError::InvalidPublicKey)
            }
        }

        #[doc = concat!("Generates an ", $label, " key pair from 64 bytes drawn from `e` (`d || z`).")]
        ///
        /// # Errors
        /// [`PrimError::Entropy`] when `e` fails.
        pub fn keygen(e: &mut impl Entropy) -> Result<(DecapsKey, [u8; PK_LEN]), PrimError> {
            let mut seed = [0u8; SEED_LEN];
            if let Err(err) = e.fill(&mut seed) {
                seed.zeroize();
                return Err(err);
            }
            let dk = Dk::from_seed(seed.into());
            seed.zeroize();
            let pk: [u8; PK_LEN] = dk.encapsulation_key().to_bytes().into();
            Ok((DecapsKey(dk), pk))
        }

        /// Encapsulates a fresh shared secret to `pk`, drawing 32 bytes from `e`.
        ///
        /// # Errors
        /// [`PrimError::InvalidPublicKey`] when `pk` fails the FIPS 203
        /// encapsulation key check (a coefficient is out of range);
        /// [`PrimError::Entropy`] when `e` fails.
        pub fn encaps(
            pk: &[u8; PK_LEN],
            e: &mut impl Entropy,
        ) -> Result<([u8; CT_LEN], SecretBytes<32>), PrimError> {
            let ek = <Ek as TryKeyInit>::new(&(*pk).into()).map_err(|_| PrimError::InvalidPublicKey)?;
            let mut m = [0u8; M_LEN];
            if let Err(err) = e.fill(&mut m) {
                m.zeroize();
                return Err(err);
            }
            let (ct, mut ss) = ek.encapsulate_deterministic(&m.into());
            m.zeroize();
            let secret = SecretBytes::new(ss.into());
            ss.zeroize();
            Ok((ct.into(), secret))
        }

        /// Decapsulates `ct`. A modified ciphertext yields a different secret,
        /// not an error (FIPS 203 implicit rejection).
        #[must_use]
        pub fn decaps(sk: &DecapsKey, ct: &[u8; CT_LEN]) -> SecretBytes<32> {
            let mut ss = sk.0.decapsulate(&(*ct).into());
            let secret = SecretBytes::new(ss.into());
            ss.zeroize();
            secret
        }
    };
}

pub(crate) use define_mlkem;

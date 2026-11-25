//! Fail-closed behaviour: every bad input returns an error and no output.

mod common;

use cairn_primitives::{
    aead, hkdf_expand_sha256, hkdf_extract_sha256, hkdf_sha256, hmac_sha256, hmac_sha256_verify,
    mlkem1024, mlkem768, x25519, xwing, CheckedEntropy, Entropy, PrimError, SecretBytes,
};
use common::{arr, load_vectors, unhex, ConstEntropy, FailingEntropy, FixedEntropy};

fn aead_fixture() -> (SecretBytes<32>, [u8; 12], Vec<u8>, Vec<u8>) {
    let key = SecretBytes::new([0x42; 32]);
    let nonce = [0x24; 12];
    let aad = b"header".to_vec();
    let sealed = aead::try_seal(&key, &nonce, &aad, b"attack at dawn, bring the radios").unwrap();
    (key, nonce, aad, sealed)
}

#[test]
fn open_rejects_flipped_tag_bit() {
    let (key, nonce, aad, sealed) = aead_fixture();
    let tag_start = sealed.len() - aead::TAG_LEN;
    for bit in 0..128 {
        let mut bad = sealed.clone();
        bad[tag_start + bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            aead::open(&key, &nonce, &aad, &bad),
            Err(PrimError::AuthenticationFailed),
            "tag bit {bit}"
        );
    }
}

#[test]
fn open_rejects_flipped_ciphertext_bit() {
    let (key, nonce, aad, sealed) = aead_fixture();
    for bit in 0..(sealed.len() - aead::TAG_LEN) * 8 {
        let mut bad = sealed.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            aead::open(&key, &nonce, &aad, &bad),
            Err(PrimError::AuthenticationFailed),
            "ciphertext bit {bit}"
        );
    }
}

#[test]
fn open_rejects_wrong_aad() {
    let (key, nonce, _aad, sealed) = aead_fixture();
    assert_eq!(
        aead::open(&key, &nonce, b"headeR", &sealed),
        Err(PrimError::AuthenticationFailed)
    );
    assert_eq!(
        aead::open(&key, &nonce, b"", &sealed),
        Err(PrimError::AuthenticationFailed)
    );
    let other_nonce = [0x25; 12];
    assert_eq!(
        aead::open(&key, &other_nonce, b"header", &sealed),
        Err(PrimError::AuthenticationFailed)
    );
}

#[test]
fn open_rejects_short_input() {
    let (key, nonce, aad, _) = aead_fixture();
    for len in 0..=15 {
        assert_eq!(
            aead::open(&key, &nonce, &aad, &vec![0u8; len]),
            Err(PrimError::InvalidLength),
            "len {len}"
        );
    }
}

#[test]
fn open_returns_no_plaintext_on_failure() {
    // PrimError has only unit variants, so an Err cannot carry data. Check the
    // type shape and that a failing open on a long message yields only the Err.
    let (key, nonce, aad, mut sealed) = aead_fixture();
    sealed[0] ^= 1;
    let err = aead::open(&key, &nonce, &aad, &sealed).unwrap_err();
    assert_eq!(err, PrimError::AuthenticationFailed);
    assert_eq!(std::mem::size_of::<PrimError>(), 1);
    assert_eq!(format!("{err:?}"), "AuthenticationFailed");
}

#[test]
fn x25519_rejects_low_order_points() {
    let v = load_vectors("x25519_wycheproof.json");
    let mut low_order = 0;
    for g in v["testGroups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            if unhex(&t["shared"]).iter().all(|b| *b == 0) {
                // These carry the Wycheproof flags LowOrderPublic and ZeroSharedSecret.
                let flags: Vec<&str> = t["flags"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f.as_str().unwrap())
                    .collect();
                assert!(flags.contains(&"ZeroSharedSecret"), "tcId {}", t["tcId"]);
                let res = x25519::dh(&SecretBytes::new(arr(&t["private"])), &arr(&t["public"]));
                assert_eq!(
                    res.err(),
                    Some(PrimError::InvalidPublicKey),
                    "tcId {}",
                    t["tcId"]
                );
                low_order += 1;
            }
        }
    }
    assert_eq!(low_order, 31);
    // Every case flagged LowOrderPublic must be among the rejected ones.
    for g in v["testGroups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            if t["flags"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f == "LowOrderPublic")
            {
                let res = x25519::dh(&SecretBytes::new(arr(&t["private"])), &arr(&t["public"]));
                let zero = unhex(&t["shared"]).iter().all(|b| *b == 0);
                assert_eq!(res.is_err(), zero, "tcId {}", t["tcId"]);
            }
        }
    }
}

macro_rules! mlkem_negative {
    ($implicit:ident, $malformed:ident, $set:ident) => {
        #[test]
        fn $implicit() {
            let (dk, ek) = $set::keygen(&mut FixedEntropy::new(&[3u8; 64])).unwrap();
            let (ct, ss) = $set::encaps(&ek, &mut FixedEntropy::new(&[9u8; 32])).unwrap();
            assert_eq!($set::decaps(&dk, &ct), ss);
            for pos in [0, ct.len() / 2, ct.len() - 1] {
                let mut bad = ct;
                bad[pos] ^= 0x01;
                let other = $set::decaps(&dk, &bad);
                assert_ne!(
                    other, ss,
                    "modified ciphertext (byte {pos}) must give a different secret"
                );
                // Implicit rejection is deterministic.
                assert_eq!($set::decaps(&dk, &bad), other);
            }
        }

        #[test]
        fn $malformed() {
            let (_dk, ek) = $set::keygen(&mut FixedEntropy::new(&[3u8; 64])).unwrap();
            // The first two bytes hold two 12-bit coefficients; 0xFFF is above q = 3329.
            let mut bad = ek;
            bad[0] = 0xFF;
            bad[1] = 0xFF;
            assert_eq!(
                $set::encaps(&bad, &mut FixedEntropy::new(&[9u8; 32])).err(),
                Some(PrimError::InvalidPublicKey)
            );
            assert!($set::encaps(&ek, &mut FixedEntropy::new(&[9u8; 32])).is_ok());
        }
    };
}

mlkem_negative!(
    mlkem768_decaps_of_modified_ciphertext_differs,
    mlkem768_encaps_rejects_malformed_public_key,
    mlkem768
);
mlkem_negative!(
    mlkem1024_decaps_of_modified_ciphertext_differs,
    mlkem1024_encaps_rejects_malformed_public_key,
    mlkem1024
);

#[test]
fn xwing_encaps_rejects_malformed_public_key() {
    let (_dk, pk) = xwing::keygen(&mut FixedEntropy::new(&[5u8; 32])).unwrap();
    let mut bad = pk;
    bad[0] = 0xFF;
    bad[1] = 0xFF;
    assert_eq!(
        xwing::encaps(&bad, &mut FixedEntropy::new(&[8u8; 64])).err(),
        Some(PrimError::InvalidPublicKey)
    );
}

#[test]
fn checked_entropy_rejects_constant_output() {
    for byte in [0x00u8, 0xAA, 0xFF] {
        let mut e = CheckedEntropy::new(ConstEntropy(byte));
        let mut buf = [1u8; 32];
        assert_eq!(
            e.fill(&mut buf),
            Err(PrimError::Entropy),
            "constant {byte:#04x}"
        );
        assert_eq!(buf, [0u8; 32], "rejected draw must be wiped");
    }
}

#[test]
fn checked_entropy_rejects_repeated_draw() {
    let same: Vec<u8> = (0u8..32).collect();
    let mut bytes = same.clone();
    bytes.extend(&same);
    let mut e = CheckedEntropy::new(FixedEntropy::new(&bytes));
    let mut first = [0u8; 32];
    assert_eq!(e.fill(&mut first), Ok(()));
    assert_eq!(first.as_slice(), same.as_slice());
    let mut second = [0u8; 32];
    assert_eq!(e.fill(&mut second), Err(PrimError::Entropy));
    assert_eq!(second, [0u8; 32]);
}

#[test]
fn checked_entropy_passes_distinct_draws_and_propagates_failure() {
    let bytes: Vec<u8> = (0u8..96).collect();
    let mut e = CheckedEntropy::new(FixedEntropy::new(&bytes));
    for _ in 0..3 {
        assert_eq!(e.fill(&mut [0u8; 32]), Ok(()));
    }
    assert_eq!(e.fill(&mut [0u8; 32]), Err(PrimError::Entropy)); // source exhausted
    assert_eq!(
        CheckedEntropy::new(FailingEntropy).fill(&mut [0u8; 32]),
        Err(PrimError::Entropy)
    );
}

#[test]
fn keygen_fails_closed_on_bad_entropy() {
    for byte in [0x00u8, 0xAA] {
        assert_eq!(
            x25519::keygen(&mut CheckedEntropy::new(ConstEntropy(byte))).err(),
            Some(PrimError::Entropy)
        );
        assert_eq!(
            mlkem768::keygen(&mut CheckedEntropy::new(ConstEntropy(byte))).err(),
            Some(PrimError::Entropy)
        );
        assert_eq!(
            mlkem1024::keygen(&mut CheckedEntropy::new(ConstEntropy(byte))).err(),
            Some(PrimError::Entropy)
        );
        assert_eq!(
            xwing::keygen(&mut CheckedEntropy::new(ConstEntropy(byte))).err(),
            Some(PrimError::Entropy)
        );
    }
    assert_eq!(
        x25519::keygen(&mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
    assert_eq!(
        mlkem768::keygen(&mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
    assert_eq!(
        mlkem1024::keygen(&mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
    assert_eq!(
        xwing::keygen(&mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
}

#[test]
fn encaps_fails_closed_on_bad_entropy() {
    let (_, pk768) = mlkem768::keygen(&mut FixedEntropy::new(&[1u8; 64])).unwrap();
    let (_, pk1024) = mlkem1024::keygen(&mut FixedEntropy::new(&[1u8; 64])).unwrap();
    let (_, pkx) = xwing::keygen(&mut FixedEntropy::new(&[1u8; 32])).unwrap();
    assert_eq!(
        mlkem768::encaps(&pk768, &mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
    assert_eq!(
        mlkem1024::encaps(&pk1024, &mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
    assert_eq!(
        xwing::encaps(&pkx, &mut FailingEntropy).err(),
        Some(PrimError::Entropy)
    );
}

#[test]
fn secret_debug_does_not_leak() {
    let s = SecretBytes::new([0xAB; 32]);
    assert_eq!(format!("{s:?}"), "SecretBytes(..)");
    assert_eq!(format!("{s:#?}"), "SecretBytes(..)");
    let (dk, _) = mlkem768::keygen(&mut FixedEntropy::new(&[2u8; 64])).unwrap();
    assert!(!format!("{dk:?}").contains("2, 2"));
}

#[test]
fn hkdf_output_too_long() {
    let mut out = vec![0x11u8; 255 * 32 + 1];
    assert_eq!(
        hkdf_sha256(b"salt", b"ikm", b"info", &mut out),
        Err(PrimError::OutputTooLong)
    );
    assert!(out.iter().all(|b| *b == 0));
    let mut max = vec![0u8; 255 * 32];
    assert_eq!(hkdf_sha256(b"salt", b"ikm", b"info", &mut max), Ok(()));

    let prk = hkdf_extract_sha256(b"salt", b"ikm");
    let mut out = vec![0x11u8; 255 * 32 + 1];
    assert_eq!(
        hkdf_expand_sha256(&prk, b"info", &mut out),
        Err(PrimError::OutputTooLong)
    );
    assert!(out.iter().all(|b| *b == 0));
    let mut max = vec![0u8; 255 * 32];
    assert_eq!(hkdf_expand_sha256(&prk, b"info", &mut max), Ok(()));
}

#[test]
fn hkdf_split_and_one_shot_agree() {
    let mut one = [0u8; 64];
    hkdf_sha256(b"salt", b"ikm", b"info", &mut one).unwrap();
    let prk = hkdf_extract_sha256(b"salt", b"ikm");
    let mut two = [0u8; 64];
    hkdf_expand_sha256(&prk, b"info", &mut two).unwrap();
    assert_eq!(one, two);
}

#[test]
fn hmac_verify_rejects_every_single_bit_flip_of_the_tag() {
    let key = b"a key for the test";
    let msg = b"a message for the test";
    let tag = hmac_sha256(key, msg).unwrap();
    assert_eq!(hmac_sha256_verify(key, msg, &tag), Ok(()));
    for bit in 0..256 {
        let mut bad = tag;
        bad[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(
            hmac_sha256_verify(key, msg, &bad),
            Err(PrimError::AuthenticationFailed),
            "bit {bit}"
        );
    }
}

#[test]
fn hmac_verify_rejects_wrong_length_tags_key_and_message() {
    let (key, msg) = (b"key".as_slice(), b"msg".as_slice());
    let tag = hmac_sha256(key, msg).unwrap();
    for len in [0usize, 1, 16, 31] {
        assert_eq!(
            hmac_sha256_verify(key, msg, &tag[..len]),
            Err(PrimError::InvalidLength),
            "length {len}"
        );
    }
    let mut long = tag.to_vec();
    long.push(0);
    assert_eq!(
        hmac_sha256_verify(key, msg, &long),
        Err(PrimError::InvalidLength)
    );
    assert_eq!(
        hmac_sha256_verify(b"other", msg, &tag),
        Err(PrimError::AuthenticationFailed)
    );
    assert_eq!(
        hmac_sha256_verify(key, b"other", &tag),
        Err(PrimError::AuthenticationFailed)
    );
}

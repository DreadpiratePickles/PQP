//! Known-answer tests: one test per vector file; every vector must pass.

mod common;

use cairn_primitives::{
    aead, hkdf_expand_sha256, hkdf_extract_sha256, hkdf_sha256, hmac_sha256, hmac_sha256_verify,
    mlkem1024, mlkem768, x25519, xwing, PrimError, SecretBytes,
};
use common::{arr, load_vectors, unhex, FixedEntropy};

#[test]
fn aes_256_gcm_siv_rfc8452() {
    let v = load_vectors("aes_256_gcm_siv_rfc8452.json");
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 26);
    for (i, c) in cases.iter().enumerate() {
        let key = SecretBytes::new(arr::<32>(&c["key"]));
        let nonce = arr::<12>(&c["nonce"]);
        let (aad, pt, result) = (
            unhex(&c["aad"]),
            unhex(&c["plaintext"]),
            unhex(&c["result"]),
        );
        assert_eq!(
            aead::try_seal(&key, &nonce, &aad, &pt),
            Ok(result.clone()),
            "seal, case {i}"
        );
        assert_eq!(
            aead::open(&key, &nonce, &aad, &result),
            Ok(pt),
            "open, case {i}"
        );
    }
}

#[test]
fn x25519_rfc7748() {
    let v = load_vectors("x25519_rfc7748.json");
    for (i, c) in v["x25519"].as_array().unwrap().iter().enumerate() {
        let out = x25519::dh(&SecretBytes::new(arr(&c["scalar"])), &arr(&c["u"])).unwrap();
        assert_eq!(
            out.expose().as_slice(),
            unhex(&c["out"]),
            "section 5.2 vector {i}"
        );
    }
    // Section 5.2 iterated test: k, u start at 9; each step k <- X25519(k, u), u <- old k.
    let mut k = SecretBytes::new({
        let mut nine = [0u8; 32];
        nine[0] = 9;
        nine
    });
    let mut u = *k.expose();
    for step in 1..=1000 {
        let next = x25519::dh(&k, &u).unwrap();
        u = *k.expose();
        k = next;
        for (label, expected) in v["iterated"].as_object().unwrap() {
            if label.parse::<usize>().unwrap() == step {
                assert_eq!(
                    k.expose().as_slice(),
                    unhex(expected),
                    "after {step} iterations"
                );
            }
        }
    }
    // Section 6.1: Alice and Bob, with keygen fed the RFC's private keys.
    let dh = &v["diffie_hellman"];
    let (a_sk, a_pk) =
        x25519::keygen(&mut FixedEntropy::new(&unhex(&dh["alice_private"]))).unwrap();
    let (b_sk, b_pk) = x25519::keygen(&mut FixedEntropy::new(&unhex(&dh["bob_private"]))).unwrap();
    assert_eq!(a_pk.as_slice(), unhex(&dh["alice_public"]));
    assert_eq!(b_pk.as_slice(), unhex(&dh["bob_public"]));
    let shared = unhex(&dh["shared"]);
    assert_eq!(
        x25519::dh(&a_sk, &b_pk).unwrap().expose().as_slice(),
        shared
    );
    assert_eq!(
        x25519::dh(&b_sk, &a_pk).unwrap().expose().as_slice(),
        shared
    );
}

#[test]
fn x25519_wycheproof() {
    let v = load_vectors("x25519_wycheproof.json");
    let mut checked = 0;
    for g in v["testGroups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            let sk = SecretBytes::new(arr(&t["private"]));
            let shared = unhex(&t["shared"]);
            let got = x25519::dh(&sk, &arr(&t["public"]));
            if shared.iter().all(|b| *b == 0) {
                assert_eq!(
                    got.err(),
                    Some(PrimError::InvalidPublicKey),
                    "tcId {}",
                    t["tcId"]
                );
            } else {
                assert_eq!(
                    got.unwrap().expose().as_slice(),
                    shared,
                    "tcId {}",
                    t["tcId"]
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 518);
}

#[test]
fn hkdf_sha256_rfc5869() {
    let v = load_vectors("hkdf_sha256_rfc5869.json");
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 3);
    for (i, c) in cases.iter().enumerate() {
        let (ikm, salt, info) = (unhex(&c["ikm"]), unhex(&c["salt"]), unhex(&c["info"]));
        let len = c["length"].as_u64().unwrap() as usize;
        let prk = hkdf_extract_sha256(&salt, &ikm);
        assert_eq!(prk.expose().as_slice(), unhex(&c["prk"]), "PRK, case {i}");
        let mut okm = vec![0u8; len];
        hkdf_expand_sha256(&prk, &info, &mut okm).unwrap();
        assert_eq!(okm, unhex(&c["okm"]), "expand, case {i}");
        let mut one_shot = vec![0u8; len];
        hkdf_sha256(&salt, &ikm, &info, &mut one_shot).unwrap();
        assert_eq!(one_shot, unhex(&c["okm"]), "one call, case {i}");
    }
}

#[test]
fn hkdf_sha256_wycheproof() {
    let v = load_vectors("hkdf_sha256_wycheproof.json");
    let (mut valid, mut invalid) = (0, 0);
    for g in v["testGroups"].as_array().unwrap() {
        for t in g["tests"].as_array().unwrap() {
            let (ikm, salt, info) = (unhex(&t["ikm"]), unhex(&t["salt"]), unhex(&t["info"]));
            let size = t["size"].as_u64().unwrap() as usize;
            let mut out = vec![0xA5u8; size];
            let res = hkdf_sha256(&salt, &ikm, &info, &mut out);
            match t["result"].as_str().unwrap() {
                "valid" => {
                    assert_eq!(res, Ok(()), "tcId {}", t["tcId"]);
                    assert_eq!(out, unhex(&t["okm"]), "tcId {}", t["tcId"]);
                    valid += 1;
                }
                "invalid" => {
                    assert_eq!(size, 255 * 32 + 1, "tcId {}", t["tcId"]);
                    assert_eq!(res, Err(PrimError::OutputTooLong), "tcId {}", t["tcId"]);
                    assert!(
                        out.iter().all(|b| *b == 0),
                        "failed call left partial output"
                    );
                    invalid += 1;
                }
                other => panic!("unexpected result {other}"),
            }
        }
    }
    assert_eq!((valid, invalid), (83, 3));
}

#[test]
fn hmac_sha256_rfc4231() {
    let v = load_vectors("hmac_sha256_rfc4231.json");
    let cases = v["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    let mut truncated = 0;
    for c in cases {
        let (key, data, want) = (
            unhex(&c["key"]),
            unhex(&c["data"]),
            unhex(&c["hmac_sha256"]),
        );
        let tag = hmac_sha256(&key, &data).unwrap();
        if c["truncated"].as_bool().unwrap() {
            // RFC 4231 test case 5 gives only the leftmost 128 bits.
            assert_eq!(want.len(), 16);
            assert_eq!(&tag[..16], want.as_slice(), "case {}", c["test_case"]);
            truncated += 1;
        } else {
            assert_eq!(tag.as_slice(), want.as_slice(), "case {}", c["test_case"]);
            assert_eq!(hmac_sha256_verify(&key, &data, &want), Ok(()));
        }
    }
    assert_eq!(truncated, 1);
}

#[test]
fn hmac_sha256_wycheproof() {
    let v = load_vectors("hmac_sha256_wycheproof.json");
    let (mut valid, mut invalid) = (0, 0);
    for g in v["testGroups"].as_array().unwrap() {
        let tag_bytes = g["tagSize"].as_u64().unwrap() as usize / 8;
        assert!(tag_bytes == 32 || tag_bytes == 16);
        for t in g["tests"].as_array().unwrap() {
            let (key, msg, tag) = (unhex(&t["key"]), unhex(&t["msg"]), unhex(&t["tag"]));
            let computed = hmac_sha256(&key, &msg).unwrap();
            let matches = tag.len() == tag_bytes && computed.starts_with(&tag);
            let verified = hmac_sha256_verify(&key, &msg, &tag);
            match t["result"].as_str().unwrap() {
                "valid" => {
                    assert!(matches, "tcId {}", t["tcId"]);
                    // The verify function takes full-length tags only.
                    if tag_bytes == 32 {
                        assert_eq!(verified, Ok(()), "tcId {}", t["tcId"]);
                    } else {
                        assert_eq!(
                            verified,
                            Err(PrimError::InvalidLength),
                            "tcId {}",
                            t["tcId"]
                        );
                    }
                    valid += 1;
                }
                "invalid" => {
                    assert!(!matches, "tcId {}", t["tcId"]);
                    assert!(verified.is_err(), "tcId {}", t["tcId"]);
                    invalid += 1;
                }
                other => panic!("unexpected result {other}"),
            }
        }
    }
    assert_eq!((valid, invalid), (66, 108));
}

/// ML-KEM known-answer test for one parameter set. `$set` is the module under
/// test and `$name` the ACVP parameterSet string.
macro_rules! mlkem_kat {
    ($fn_name:ident, $set:ident, $name:literal) => {
        #[test]
        fn $fn_name() {
            let kg = load_vectors("mlkem_keygen_acvp.json");
            let mut n_keygen = 0;
            for g in kg["groups"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|g| g["parameterSet"] == $name)
            {
                for t in g["tests"].as_array().unwrap() {
                    let mut seed = unhex(&t["d"]);
                    seed.extend(unhex(&t["z"]));
                    let (dk, ek) = $set::keygen(&mut FixedEntropy::new(&seed)).unwrap();
                    assert_eq!(
                        ek.as_slice(),
                        unhex(&t["ek"]),
                        "keygen ek, tcId {}",
                        t["tcId"]
                    );
                    // The seed-derived key and ACVP's expanded dk must decapsulate alike.
                    let expanded = $set::DecapsKey::from_expanded_bytes(&unhex(&t["dk"])).unwrap();
                    let (ct, ss) = $set::encaps(&ek, &mut FixedEntropy::new(&[7u8; 32])).unwrap();
                    assert_eq!(
                        $set::decaps(&dk, &ct),
                        ss,
                        "seed key round trip, tcId {}",
                        t["tcId"]
                    );
                    assert_eq!(
                        $set::decaps(&expanded, &ct),
                        ss,
                        "expanded key, tcId {}",
                        t["tcId"]
                    );
                    n_keygen += 1;
                }
            }
            assert_eq!(n_keygen, 10);

            let ed = load_vectors("mlkem_encapdecap_acvp.json");
            let (mut n_encaps, mut n_decaps, mut n_check) = (0, 0, 0);
            for g in ed["groups"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|g| g["parameterSet"] == $name)
            {
                for t in g["tests"].as_array().unwrap() {
                    match g["function"].as_str().unwrap() {
                        "encapsulation" => {
                            let (ct, ss) = $set::encaps(
                                &arr(&t["ek"]),
                                &mut FixedEntropy::new(&unhex(&t["m"])),
                            )
                            .unwrap();
                            assert_eq!(
                                ct.as_slice(),
                                unhex(&t["c"]),
                                "encaps ct, tcId {}",
                                t["tcId"]
                            );
                            assert_eq!(
                                ss.expose().as_slice(),
                                unhex(&t["k"]),
                                "encaps k, tcId {}",
                                t["tcId"]
                            );
                            n_encaps += 1;
                        }
                        "decapsulation" => {
                            let dk =
                                $set::DecapsKey::from_expanded_bytes(&unhex(&t["dk"])).unwrap();
                            let ss = $set::decaps(&dk, &arr(&t["c"]));
                            assert_eq!(
                                ss.expose().as_slice(),
                                unhex(&t["k"]),
                                "decaps, tcId {}",
                                t["tcId"]
                            );
                            n_decaps += 1;
                        }
                        "encapsulationKeyCheck" => {
                            let accepted =
                                $set::encaps(&arr(&t["ek"]), &mut FixedEntropy::new(&[1u8; 32]))
                                    .is_ok();
                            assert_eq!(
                                accepted,
                                t["testPassed"].as_bool().unwrap(),
                                "ek check, tcId {}",
                                t["tcId"]
                            );
                            n_check += 1;
                        }
                        other => panic!("unexpected function {other}"),
                    }
                }
            }
            assert_eq!((n_encaps, n_decaps, n_check), (5, 10, 10));
        }
    };
}

mlkem_kat!(mlkem768_keygen_encaps_decaps, mlkem768, "ML-KEM-768");
mlkem_kat!(mlkem1024_keygen_encaps_decaps, mlkem1024, "ML-KEM-1024");

#[test]
fn xwing_draft_vectors() {
    let v = load_vectors("xwing_draft11.json");
    let vectors = v["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 3);
    for (i, t) in vectors.iter().enumerate() {
        let (dk, pk) = xwing::keygen(&mut FixedEntropy::new(&unhex(&t["sk"]))).unwrap();
        assert_eq!(pk.as_slice(), unhex(&t["pk"]), "pk, vector {i}");
        let (ct, ss) = xwing::encaps(&pk, &mut FixedEntropy::new(&unhex(&t["eseed"]))).unwrap();
        assert_eq!(ct.as_slice(), unhex(&t["ct"]), "ct, vector {i}");
        assert_eq!(ss.expose().as_slice(), unhex(&t["ss"]), "ss, vector {i}");
        let back = xwing::decaps(&dk, &arr(&t["ct"]));
        assert_eq!(
            back.expose().as_slice(),
            unhex(&t["ss"]),
            "decaps, vector {i}"
        );
    }
}

/// FIPS 203, Table 3 "Sizes (in bytes) of keys and ciphertexts of ML-KEM"
/// (https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.203.pdf):
///   ML-KEM-768   1184 2400 1088 32
#[test]
fn mlkem768_sizes_match_datasheet() {
    assert_eq!(mlkem768::PK_LEN, 1184);
    assert_eq!(mlkem768::CT_LEN, 1088);
    assert_eq!(mlkem768::SS_LEN, 32);
}

/// FIPS 203, Table 3 (same URL):
///   ML-KEM-1024  1568 3168 1568 32
#[test]
fn mlkem1024_sizes_match_fips203() {
    assert_eq!(mlkem1024::PK_LEN, 1568);
    assert_eq!(mlkem1024::CT_LEN, 1568);
    assert_eq!(mlkem1024::SS_LEN, 32);
}

/// draft-connolly-cfrg-xwing-kem-11, section 5.1 "Encoding and sizes"
/// (https://www.ietf.org/archive/id/draft-connolly-cfrg-xwing-kem-11.txt):
///   "Encapsulation key (public):  1216 bytes", "Ciphertext:  1120 bytes",
///   "Shared secret:  32 bytes".
#[test]
fn xwing_sizes_match_draft() {
    assert_eq!(xwing::PK_LEN, 1216);
    assert_eq!(xwing::CT_LEN, 1120);
    assert_eq!(xwing::SS_LEN, 32);
}

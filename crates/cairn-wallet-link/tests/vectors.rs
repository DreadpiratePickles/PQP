//! BIP-174, BIP-143 and BIP-173 vectors, copied from the BIP texts (URLs and
//! SHA-256 in each file under `tests/vectors/`).

mod support;

use cairn_wallet_link::address::segwit_v0_address_hrp;
use cairn_wallet_link::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, sha256d, Psbt, PsbtError, Tx,
};
use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::ecdsa::{Signature, SigningKey, VerifyingKey};
use support::{bip143, hex, BIP173, BIP174};

fn records(section: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut case = String::new();
    for line in BIP174.lines() {
        if let Some(c) = line.strip_prefix("# case: ") {
            case = c.to_string();
        } else if let Some(h) = line.strip_prefix(&format!("{section} ")) {
            out.push((case.clone(), hex(h)));
        }
    }
    out
}

#[test]
fn bip174_file_holds_every_case() {
    assert_eq!(records("invalid").len(), 20);
    assert_eq!(records("valid").len(), 10);
    assert_eq!(records("signer_fail").len(), 4);
}

/// Each invalid vector is refused, for the reason its case names. The last
/// case's bad value length is caught as a witness-serialized unsigned
/// transaction (its version is followed by `00 01`), which is also a refusal
/// BIP-174 requires.
#[test]
fn bip174_invalid_vectors_are_refused() {
    use PsbtError::*;
    let expected = [
        BadMagic,
        Truncated,
        UnsignedTxNotEmpty,
        MissingUnsignedTx,
        DuplicateKey,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        BadKeyData,
        UnsignedTxNotEmpty,
        UnsignedTxNotEmpty,
    ];
    let cases = records("invalid");
    assert_eq!(cases.len(), expected.len());
    for ((case, bytes), want) in cases.iter().zip(expected) {
        assert_eq!(Psbt::parse(bytes), Err(want), "{case}");
    }
}

/// Every valid vector parses, except the one with unknown key types, which
/// v1 refuses on purpose (decision of 2026-11-23: unknown pairs are not
/// passed through). A parsed vector serializes back to its own bytes.
#[test]
fn bip174_valid_vectors_parse_and_round_trip() {
    for (case, bytes) in records("valid") {
        let result = Psbt::parse(&bytes);
        if case.contains("unknown types") {
            assert_eq!(result, Err(PsbtError::UnknownKeyType), "{case}");
            continue;
        }
        let psbt = result.unwrap_or_else(|e| panic!("refused valid case {case}: {e:?}"));
        assert_eq!(psbt.serialize(), bytes, "round trip: {case}");
    }
}

/// The signer-check cases parse (they are structurally valid).
#[test]
fn bip174_signer_fail_vectors_parse() {
    for (case, bytes) in records("signer_fail") {
        assert!(Psbt::parse(&bytes).is_ok(), "{case}");
    }
}

/// Every truncation of every vector is refused or parses, never panics.
#[test]
fn bip174_truncations_never_panic() {
    for section in ["invalid", "valid", "signer_fail"] {
        for (_, bytes) in records(section) {
            for len in 0..bytes.len() {
                let _ = Psbt::parse(&bytes[..len]);
            }
        }
    }
}

fn example(name: &str) {
    let tx = Tx::parse(&bip143(name, "unsigned_tx"), false).expect("unsigned tx");
    let outpoint = bip143(name, "outpoint");
    let index = tx
        .inputs
        .iter()
        .position(|i| {
            let mut o = i.prev_txid.to_vec();
            o.extend_from_slice(&i.vout.to_le_bytes());
            o == outpoint
        })
        .expect("input of the example");
    let mut prevouts = Vec::new();
    let mut sequences = Vec::new();
    for i in &tx.inputs {
        prevouts.extend_from_slice(&i.prev_txid);
        prevouts.extend_from_slice(&i.vout.to_le_bytes());
        sequences.extend_from_slice(&i.sequence.to_le_bytes());
    }
    assert_eq!(sha256d(&prevouts).to_vec(), bip143(name, "hashPrevouts"));
    assert_eq!(sha256d(&sequences).to_vec(), bip143(name, "hashSequence"));

    let pubkey = bip143(name, "public_key");
    let script_code = p2wpkh_script_code(&hash160(&pubkey));
    assert_eq!(script_code, bip143(name, "scriptCode"));
    let mut amount = [0u8; 8];
    amount.copy_from_slice(&bip143(name, "amount"));
    let amount = u64::from_le_bytes(amount);
    let sighash = bip143_sighash_all(&tx, index, &script_code, amount).unwrap();
    assert_eq!(
        sha256d(&bip143(name, "preimage")).to_vec(),
        bip143(name, "sigHash")
    );
    assert_eq!(sighash.to_vec(), bip143(name, "sigHash"));

    let key = SigningKey::from_slice(&bip143(name, "private_key")).unwrap();
    assert_eq!(
        key.verifying_key().to_sec1_point(true).as_bytes(),
        pubkey.as_slice()
    );
    // The BIP's signature verifies against our digest.
    let bip_sig = bip143(name, "signature");
    let (der, ty) = bip_sig.split_at(bip_sig.len() - 1);
    assert_eq!(ty, [0x01]);
    let parsed = Signature::from_der(der).unwrap();
    let vk: &VerifyingKey = key.verifying_key();
    vk.verify_prehash(&sighash, &parsed).unwrap();
    // Our RFC 6979 signature verifies too, and is low-S.
    let ours: Signature = key.sign_prehash(&sighash).unwrap();
    assert_eq!(ours.normalize_s(), ours);
    vk.verify_prehash(&sighash, &ours).unwrap();
}

#[test]
fn bip143_native_p2wpkh_example() {
    example("native_p2wpkh");
}

#[test]
fn bip143_p2sh_p2wpkh_example_digest() {
    example("p2sh_p2wpkh");
}

#[test]
fn bip173_segwit_v0_addresses() {
    let mut n = 0;
    for line in BIP173.lines().filter(|l| !l.starts_with('#')) {
        let (addr, spk) = line.split_once(' ').unwrap();
        let addr = addr.to_lowercase();
        let hrp = &addr[..addr.rfind('1').unwrap()];
        assert_eq!(segwit_v0_address_hrp(hrp, &hex(spk)).unwrap(), addr);
        n += 1;
    }
    assert_eq!(n, 3);
}

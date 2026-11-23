//! The demo's fixed test key and test UTXO, and the PSBT built from them.
//!
//! The key is the private key of BIP-143's "Native P2WPKH" example, a
//! published test vector (read from the wallet-link crate's vector file, not
//! typed here). It is public and worthless. The UTXO is a made-up funding
//! transaction that exists nowhere.

use cairn_wallet_link::psbt::{hash160, Pair, Psbt, Tx, TxIn, TxOut};

const BIP143: &str = include_str!("../../cairn-wallet-link/tests/vectors/bip143_p2wpkh.txt");

/// Value of the test UTXO, in satoshis.
pub const UTXO_SATS: u64 = 250_000;
/// Paid to the (made-up) destination.
pub const PAY_SATS: u64 = 100_000;
/// Fee of the demo transaction.
pub const FEE_SATS: u64 = 1_000;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex digit in the vector file"))
        .collect()
}

fn field(name: &str) -> Vec<u8> {
    for line in BIP143.lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        if line.starts_with('#') || p.len() != 3 {
            continue;
        }
        if p[0] == "native_p2wpkh" && p[1] == name {
            return hex(p[2]);
        }
    }
    panic!("BIP-143 vector file lacks native_p2wpkh {name}");
}

/// The test private key. Public knowledge; never a real key.
#[must_use]
pub fn test_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    k.copy_from_slice(&field("private_key"));
    k
}

/// The matching compressed public key.
#[must_use]
pub fn test_pubkey() -> Vec<u8> {
    field("public_key")
}

fn p2wpkh(pkh: &[u8; 20]) -> Vec<u8> {
    let mut s = vec![0x00, 0x14];
    s.extend_from_slice(pkh);
    s
}

/// A PSBT spending the one test UTXO (paying the test key) to a made-up
/// address and change back to the test key. Both UTXO fields are present, as
/// the signer requires.
#[must_use]
pub fn build_request_psbt() -> Vec<u8> {
    let pubkey = test_pubkey();
    let ours = p2wpkh(&hash160(&pubkey));
    let funding = Tx {
        version: 2,
        inputs: vec![TxIn {
            prev_txid: [0xD3; 32],
            vout: 0,
            script_sig: Vec::new(),
            sequence: 0xffff_ffff,
        }],
        outputs: vec![
            TxOut {
                value: 1_000,
                script_pubkey: p2wpkh(&[0x77; 20]),
            },
            TxOut {
                value: UTXO_SATS,
                script_pubkey: ours.clone(),
            },
        ],
        lock_time: 0,
        had_witness: false,
    };
    let input = TxIn {
        prev_txid: funding.txid(),
        vout: 1,
        script_sig: Vec::new(),
        sequence: 0xffff_fffd,
    };
    let mut witness_utxo = UTXO_SATS.to_le_bytes().to_vec();
    witness_utxo.push(ours.len() as u8);
    witness_utxo.extend_from_slice(&ours);
    let input_map = vec![
        Pair {
            key: vec![0x00],
            key_type: 0x00,
            data_at: 1,
            value: funding.serialize_legacy(),
        },
        Pair {
            key: vec![0x01],
            key_type: 0x01,
            data_at: 1,
            value: witness_utxo,
        },
    ];
    let tx = Tx {
        version: 2,
        inputs: vec![input],
        outputs: vec![
            TxOut {
                value: PAY_SATS,
                script_pubkey: p2wpkh(&[0xAB; 20]),
            },
            TxOut {
                value: UTXO_SATS - PAY_SATS - FEE_SATS,
                script_pubkey: ours,
            },
        ],
        lock_time: 0,
        had_witness: false,
    };
    Psbt {
        global: vec![Pair {
            key: vec![0x00],
            key_type: 0x00,
            data_at: 1,
            value: tx.serialize_legacy(),
        }],
        tx,
        inputs: vec![input_map],
        outputs: vec![Vec::new(); 2],
    }
    .serialize()
}

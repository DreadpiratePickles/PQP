//! End to end over the S7b carriers: a wallet's spend request goes out as
//! Cairn frames, each frame as UR parts (animated-QR style, with loss,
//! duplication and reordering) or as USB/BLE envelopes (split at random
//! chunk boundaries); the signer shows its own summary, confirms, and its
//! response comes back the same way; the wallet verifies every signature
//! against the BIP-143 digest. Also the user's rejection.

mod support;

use cairn_core::MESHTASTIC;
use cairn_wallet_link::adapters::envelope::{encode, StreamDecoder};
use cairn_wallet_link::adapters::node::{ferry_for, max_body, receive, send_due, SendStop};
use cairn_wallet_link::adapters::ur::{Progress, UrDecoder, UrEncoder, TYPE_FRAME};
use cairn_wallet_link::address::Network;
use cairn_wallet_link::ferry::FerryConfig;
use cairn_wallet_link::protocol::{Decision, Message, RejectReason};
use cairn_wallet_link::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, parse_txout, Psbt, PSBT_IN_PARTIAL_SIG,
    PSBT_IN_WITNESS_UTXO,
};
use cairn_wallet_link::signer::{Signer, SignerOutput, UserEvent};
use k256::ecdsa::signature::hazmat::PrehashVerifier;
use k256::ecdsa::{Signature, VerifyingKey};
use support::{build_psbt, carriers, fp, pair, test_key, test_pubkey, Spend, XorShift};

#[derive(Clone, Copy)]
enum Carrier {
    Ur,
    Envelope,
}

/// Carry frames across `carrier` and return what the other side received.
fn carry(carrier: Carrier, frames: &[Vec<u8>], rng: &mut XorShift) -> Vec<Vec<u8>> {
    match carrier {
        Carrier::Ur => frames
            .iter()
            .map(|f| {
                let frag = 20 + rng.below(80) as usize;
                let mut enc = UrEncoder::new(TYPE_FRAME, f, frag).unwrap();
                let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
                let mut held: Vec<String> = Vec::new();
                for _ in 0..10_000 {
                    let p = enc.next_part().unwrap();
                    if rng.below(3) == 0 {
                        continue; // lost
                    }
                    held.push(p.clone());
                    if rng.below(4) == 0 {
                        held.push(p); // shown twice
                    }
                    let i = rng.below(held.len() as u64) as usize; // out of order
                    let s = held.swap_remove(i);
                    if let Progress::Done(m) = dec.receive(&s).unwrap() {
                        return m;
                    }
                }
                panic!("UR did not converge");
            })
            .collect(),
        Carrier::Envelope => {
            let wire: Vec<u8> = frames.iter().flat_map(|f| encode(f).unwrap()).collect();
            let mut dec = StreamDecoder::new();
            let mut out = Vec::new();
            let mut at = 0;
            while at < wire.len() {
                let n = (1 + rng.below(40) as usize).min(wire.len() - at);
                out.extend(dec.push(&wire[at..at + n]).unwrap());
                at += n;
            }
            dec.finish().unwrap();
            out
        }
    }
}

fn verify(signed: &[u8], request: &[u8], pubkey: &[u8]) -> usize {
    let psbt = Psbt::parse(signed).unwrap();
    assert_eq!(psbt.tx.txid(), Psbt::parse(request).unwrap().tx.txid());
    let vk = VerifyingKey::from_sec1_bytes(pubkey).unwrap();
    let code = p2wpkh_script_code(&hash160(pubkey));
    let mut n = 0;
    for (i, map) in psbt.inputs.iter().enumerate() {
        let wu = parse_txout(psbt.input_value(i, PSBT_IN_WITNESS_UTXO).unwrap()).unwrap();
        let digest = bip143_sighash_all(&psbt.tx, i, &code, wu.value).unwrap();
        let sigs: Vec<_> = map
            .iter()
            .filter(|p| p.key_type == PSBT_IN_PARTIAL_SIG)
            .collect();
        assert_eq!(sigs.len(), 1);
        let v = &sigs[0].value;
        let sig = Signature::from_der(&v[..v.len() - 1]).unwrap();
        vk.verify_prehash(&digest, &sig).unwrap();
        n += 1;
    }
    n
}

fn run(carrier: Carrier, seed: u64, approve: bool) {
    let mut rng = XorShift(seed | 1);
    let (mut wn, mut sn, _, _) = pair();
    let (wallet_fp, signer_fp) = (fp(1), fp(2));
    let body = max_body(&MESHTASTIC);
    let mut wallet = ferry_for(&wn, &signer_fp, FerryConfig::new(body)).unwrap();
    let mut signer = Signer::new(
        &test_key(),
        Network::Testnet,
        ferry_for(&sn, &wallet_fp, FerryConfig::new(body)).unwrap(),
    )
    .unwrap();
    let pk = test_pubkey();
    let spend = Spend {
        amounts: vec![60_000, 70_000],
        pay: 90_000,
        fee: 700,
    };
    let psbt = build_psbt(&pk, &spend, seed);
    let request = Message::SpendRequest {
        request_id: 7,
        psbt: psbt.clone(),
    };
    wallet.submit(&request.encode().unwrap()).unwrap();

    // Wallet -> carrier -> signer.
    let (out, stop) = send_due(&mut wallet, &mut wn, &signer_fp, 1_000);
    assert_eq!(stop, SendStop::Done);
    let sent = carriers(&out);
    assert!(sent.len() >= 2, "a PSBT takes several frames");
    let got = carry(carrier, &sent, &mut rng);
    assert_eq!(got, sent);
    let mut display = None;
    for frame in &got {
        let (_, bodies) = receive(&mut signer, &mut sn, &wallet_fp, frame, 2_000);
        for outs in bodies {
            for o in outs {
                if let SignerOutput::Display(s) = o {
                    display = Some(s);
                }
            }
        }
    }
    let summary = display.expect("the signer shows the request");
    assert_eq!(summary.request_id, 7);
    assert_eq!(summary.fee, 700);
    assert_eq!(summary.inputs, 2);
    assert_eq!(signer.inspect(7, &psbt).unwrap(), summary);
    signer.on_user(UserEvent::Shown {
        request_id: 7,
        digest: summary.digest,
    });
    signer.on_user(if approve {
        UserEvent::Confirm {
            request_id: 7,
            digest: summary.digest,
        }
    } else {
        UserEvent::Reject { request_id: 7 }
    });

    // Signer -> carrier -> wallet.
    let (out, stop) = send_due(&mut signer, &mut sn, &wallet_fp, 3_000);
    assert_eq!(stop, SendStop::Done);
    let sent = carriers(&out);
    let got = carry(carrier, &sent, &mut rng);
    assert_eq!(got, sent);
    let mut response = None;
    for frame in &got {
        let (_, bodies) = receive(&mut wallet, &mut wn, &signer_fp, frame, 4_000);
        for r in bodies {
            if let Ok(Some(p)) = r {
                response = Some(p);
            }
        }
    }
    let Message::SpendResponse {
        request_id,
        decision,
    } = Message::decode(&response.expect("the wallet gets the response")).unwrap()
    else {
        panic!("not a response");
    };
    assert_eq!(request_id, 7);
    match decision {
        Decision::Approve(signed) => {
            assert!(approve);
            assert_eq!(verify(&signed, &psbt, &pk), 2);
            assert_eq!(signer.signatures(), 2);
        }
        Decision::Reject(reason) => {
            assert!(!approve);
            assert_eq!(reason, RejectReason::User);
            assert_eq!(signer.signatures(), 0);
        }
    }
}

#[test]
fn ur_carrier_approve() {
    for seed in 1..6 {
        run(Carrier::Ur, seed, true);
    }
}

#[test]
fn ur_carrier_reject() {
    run(Carrier::Ur, 9, false);
}

#[test]
fn envelope_carrier_approve() {
    for seed in 1..6 {
        run(Carrier::Envelope, seed, true);
    }
}

#[test]
fn envelope_carrier_reject() {
    run(Carrier::Envelope, 9, false);
}

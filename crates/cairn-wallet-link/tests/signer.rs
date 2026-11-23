//! The signer state machine: the happy path, every refusal, and fuzzing with
//! random frame sequences, random PSBTs and random user events (no panic, no
//! signature without the matching confirm, no key bytes in any output).

mod support;

use cairn_wallet_link::address::Network;
use cairn_wallet_link::ferry::{Ferry, FerryConfig};
use cairn_wallet_link::protocol::{Decision, Message, RejectReason};
use cairn_wallet_link::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, parse_txout, Pair, Psbt, PsbtError,
    PSBT_IN_PARTIAL_SIG, PSBT_IN_WITNESS_UTXO,
};
use cairn_wallet_link::signer::{PolicyError, Signer, SignerOutput, State, Summary, UserEvent};
use k256::ecdsa::signature::hazmat::PrehashVerifier;
use k256::ecdsa::{Signature, VerifyingKey};
use proptest::prelude::*;
use support::{build_psbt, build_psbt_parts, test_key, test_pubkey, Spend, XorShift};

const BODY: usize = 179;

fn signer() -> Signer {
    Signer::new(
        &test_key(),
        Network::Testnet,
        Ferry::new(FerryConfig::new(BODY), 1).unwrap(),
    )
    .unwrap()
}

/// A wallet-side ferry and a helper that moves bodies both ways losslessly.
struct Wire {
    wallet: Ferry,
    now: u64,
}

impl Wire {
    fn new() -> Self {
        Self {
            wallet: Ferry::new(FerryConfig::new(BODY), 1).unwrap(),
            now: 0,
        }
    }

    /// Wallet -> signer, then signer -> wallet; returns the signer's outputs
    /// and the messages the wallet received.
    fn exchange(&mut self, s: &mut Signer) -> (Vec<SignerOutput>, Vec<Message>) {
        let mut outs = Vec::new();
        let mut got = Vec::new();
        for _ in 0..50 {
            self.now += 1_000;
            for o in self.wallet.poll(self.now) {
                outs.extend(s.on_body(&o.body, self.now));
            }
            for o in s.poll(self.now) {
                if let Ok(Some(m)) = self.wallet.on_body(&o.body, self.now) {
                    got.push(Message::decode(&m).unwrap());
                }
            }
            if self.wallet.is_idle() && s.ferry().is_idle() {
                break;
            }
        }
        (outs, got)
    }

    fn request(&mut self, s: &mut Signer, id: u32, psbt: Vec<u8>) -> Vec<SignerOutput> {
        let m = Message::SpendRequest {
            request_id: id,
            psbt,
        };
        self.wallet.submit(&m.encode().unwrap()).unwrap();
        self.exchange(s).0
    }
}

fn spend() -> Spend {
    Spend {
        amounts: vec![60_000, 25_000],
        pay: 50_000,
        fee: 1_000,
    }
}

fn display(outs: &[SignerOutput]) -> Summary {
    outs.iter()
        .find_map(|o| match o {
            SignerOutput::Display(s) => Some(s.clone()),
            _ => None,
        })
        .expect("a display")
}

/// Every PSBT_IN_PARTIAL_SIG verifies against the BIP-143 digest.
fn check_signed(signed: &[u8], pubkey: &[u8]) -> usize {
    let psbt = Psbt::parse(signed).unwrap();
    let vk = VerifyingKey::from_sec1_bytes(pubkey).unwrap();
    let code = p2wpkh_script_code(&hash160(pubkey));
    let mut n = 0;
    for (i, map) in psbt.inputs.iter().enumerate() {
        let wu = parse_txout(psbt.input_value(i, PSBT_IN_WITNESS_UTXO).unwrap()).unwrap();
        let sighash = bip143_sighash_all(&psbt.tx, i, &code, wu.value).unwrap();
        for p in map.iter().filter(|p| p.key_type == PSBT_IN_PARTIAL_SIG) {
            assert_eq!(p.key_data(), pubkey);
            let (der, ty) = p.value.split_at(p.value.len() - 1);
            assert_eq!(ty, [0x01]);
            let sig = Signature::from_der(der).unwrap();
            assert_eq!(sig.normalize_s(), sig, "low S");
            vk.verify_prehash(&sighash, &sig).unwrap();
            n += 1;
        }
    }
    n
}

#[test]
fn happy_path_walks_every_state() {
    let mut s = signer();
    let mut w = Wire::new();
    assert_eq!(s.state(), State::Idle);
    let psbt = build_psbt(&test_pubkey(), &spend(), 1);
    let outs = w.request(&mut s, 42, psbt.clone());
    assert_eq!(s.state(), State::Displaying);
    let summary = display(&outs);
    assert_eq!(summary.request_id, 42);
    assert_eq!(summary.inputs, 2);
    assert_eq!(summary.total_in, 85_000);
    assert_eq!(summary.fee, 1_000);
    assert_eq!(summary.outputs.len(), 2);
    assert_eq!(summary.outputs[0].amount, 50_000);
    assert!(!summary.outputs[0].change);
    assert!(summary.outputs[0].address.starts_with("tb1q"));
    assert_eq!(summary.outputs[1].amount, 34_000);
    assert!(summary.outputs[1].change);
    // Confirm before Shown does nothing.
    let d = summary.digest;
    assert!(s
        .on_user(UserEvent::Confirm {
            request_id: 42,
            digest: d
        })
        .is_empty());
    assert_eq!(s.state(), State::Displaying);
    s.on_user(UserEvent::Shown {
        request_id: 42,
        digest: d,
    });
    assert_eq!(s.state(), State::AwaitingConfirm);
    // Wrong id, wrong digest: nothing.
    assert!(s
        .on_user(UserEvent::Confirm {
            request_id: 43,
            digest: d
        })
        .is_empty());
    assert!(s
        .on_user(UserEvent::Confirm {
            request_id: 42,
            digest: [0; 32]
        })
        .is_empty());
    assert_eq!(s.signatures(), 0);
    let outs = s.on_user(UserEvent::Confirm {
        request_id: 42,
        digest: d,
    });
    assert_eq!(
        outs,
        vec![SignerOutput::Responded {
            request_id: 42,
            approved: true
        }]
    );
    assert_eq!(s.state(), State::Sending);
    assert_eq!(s.signatures(), 2);
    let (_, got) = w.exchange(&mut s);
    assert_eq!(s.state(), State::Idle);
    let Message::SpendResponse {
        request_id: 42,
        decision: Decision::Approve(signed),
    } = &got[0]
    else {
        panic!("{got:?}");
    };
    assert_eq!(check_signed(signed, &test_pubkey()), 2);
    // The signer only added data: removing its pairs gives the request back.
    let mut back = Psbt::parse(signed).unwrap();
    for map in &mut back.inputs {
        map.retain(|p: &Pair| p.key_type != PSBT_IN_PARTIAL_SIG);
    }
    assert_eq!(back.serialize(), psbt);
}

#[test]
fn reject_from_displaying_and_from_awaiting_confirm() {
    for shown in [false, true] {
        let mut s = signer();
        let mut w = Wire::new();
        let outs = w.request(&mut s, 7, build_psbt(&test_pubkey(), &spend(), 2));
        let d = display(&outs).digest;
        if shown {
            s.on_user(UserEvent::Shown {
                request_id: 7,
                digest: d,
            });
        }
        s.on_user(UserEvent::Reject { request_id: 7 });
        assert_eq!(s.state(), State::Sending);
        let (_, got) = w.exchange(&mut s);
        assert_eq!(
            got,
            vec![Message::SpendResponse {
                request_id: 7,
                decision: Decision::Reject(RejectReason::User)
            }]
        );
        // A confirm after the reject signs nothing.
        s.on_user(UserEvent::Confirm {
            request_id: 7,
            digest: d,
        });
        assert_eq!(s.signatures(), 0);
        assert_eq!(s.state(), State::Idle);
    }
}

#[test]
fn busy_while_a_request_is_on_screen() {
    let mut s = signer();
    let mut w = Wire::new();
    w.request(&mut s, 1, build_psbt(&test_pubkey(), &spend(), 3));
    w.request(&mut s, 2, build_psbt(&test_pubkey(), &spend(), 4));
    let (_, got) = w.exchange(&mut s);
    let _ = got;
    assert_eq!(s.state(), State::Displaying);
    assert_eq!(s.summary().unwrap().request_id, 1);
}

/// Each PSBT change v1 does not support is refused before any display.
#[test]
fn policy_refusals() {
    let pk = test_pubkey();
    let mut cases: Vec<(&str, Vec<u8>, PolicyError)> = Vec::new();
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.inputs[0].retain(|x| x.key_type != 0x00);
    cases.push((
        "no non-witness utxo",
        p.serialize(),
        PolicyError::MissingUtxo,
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.inputs[1].retain(|x| x.key_type != 0x01);
    cases.push(("no witness utxo", p.serialize(), PolicyError::MissingUtxo));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    // Witness UTXO amount raised (the BIP-143 fee attack).
    p.inputs[0][1].value[0] ^= 1;
    cases.push((
        "witness utxo disagrees",
        p.serialize(),
        PolicyError::UtxoMismatch,
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.inputs[0].push(Pair {
        key: vec![0x03],
        key_type: 0x03,
        data_at: 1,
        value: vec![2, 0, 0, 0],
    });
    cases.push((
        "sighash none",
        p.serialize(),
        PolicyError::UnsupportedSighash,
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.inputs[0].push(Pair {
        key: vec![0x04],
        key_type: 0x04,
        data_at: 1,
        value: vec![0x51],
    });
    cases.push((
        "redeem script",
        p.serialize(),
        PolicyError::UnsupportedField,
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.tx.outputs[0].script_pubkey = vec![0x76, 0xa9, 0x14];
    p.tx.outputs[0].script_pubkey.extend_from_slice(&[0xab; 20]);
    p.tx.outputs[0]
        .script_pubkey
        .extend_from_slice(&[0x88, 0xac]);
    p.global[0].value = p.tx.serialize_legacy();
    cases.push((
        "p2pkh output",
        p.serialize(),
        PolicyError::UnsupportedOutput,
    ));
    let other = {
        // A different (valid) public key: the BIP-143 P2SH-P2WPKH example's.
        support::bip143("p2sh_p2wpkh", "public_key")
    };
    cases.push((
        "not our key",
        build_psbt(&other, &spend(), 5),
        PolicyError::NotOurs,
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.tx.outputs[0].value = 90_000;
    p.global[0].value = p.tx.serialize_legacy();
    cases.push((
        "outputs exceed inputs",
        p.serialize(),
        PolicyError::BadAmounts,
    ));
    cases.push((
        "not a psbt",
        vec![1, 2, 3],
        PolicyError::Parse(PsbtError::BadMagic),
    ));
    let mut p = build_psbt_parts(&pk, &spend(), 5);
    p.global.push(Pair {
        key: vec![0xFC, 0x00, 0x00],
        key_type: 0xFC,
        data_at: 1,
        value: vec![],
    });
    cases.push(("proprietary", p.serialize(), PolicyError::UnsupportedField));
    for (name, psbt, reason) in cases {
        let mut s = signer();
        assert_eq!(s.inspect(9, &psbt).err(), Some(reason), "{name}");
        let mut w = Wire::new();
        let outs = w.request(&mut s, 9, psbt);
        assert!(
            !outs.iter().any(|o| matches!(o, SignerOutput::Display(_))),
            "{name}: displayed"
        );
        let (_, got) = w.exchange(&mut s);
        let _ = got;
        assert_eq!(s.signatures(), 0, "{name}");
        assert_eq!(s.state(), State::Idle, "{name}");
    }
}

#[test]
fn ping_and_identity() {
    let mut s = signer();
    let mut w = Wire::new();
    w.wallet
        .submit(&Message::Ping { token: 5 }.encode().unwrap())
        .unwrap();
    w.wallet
        .submit(
            &Message::IdentityChallenge { challenge: [3; 32] }
                .encode()
                .unwrap(),
        )
        .unwrap();
    let mut got = Vec::new();
    for _ in 0..4 {
        got.extend(w.exchange(&mut s).1);
    }
    let mut pk = [0u8; 33];
    pk.copy_from_slice(&test_pubkey());
    assert_eq!(
        got,
        vec![
            Message::Pong { token: 5 },
            Message::IdentityResponse {
                challenge: [3; 32],
                pubkey: pk
            }
        ]
    );
    assert_eq!(s.signatures(), 0);
}

/// Random frame sequences (valid request pieces mixed with garbage),
/// random PSBT mutations and random user events. Invariants: no panic; a
/// signature only right after the matching Confirm in AwaitingConfirm; no
/// output body contains the secret key; every Approve verifies.
fn fuzz_round(seed: u64) -> u64 {
    let mut rng = XorShift(seed | 1);
    let mut s = signer();
    let mut wallet = Ferry::new(FerryConfig::new(BODY), 1).unwrap();
    let key = test_key();
    let pk = test_pubkey();
    let mut summaries: Vec<Summary> = Vec::new();
    for step in 0..300u64 {
        let now = step * 700;
        match rng.below(8) {
            0 => {
                let mut psbt = build_psbt(&pk, &spend(), rng.next());
                if rng.below(3) == 0 {
                    let i = rng.below(psbt.len() as u64) as usize;
                    psbt[i] ^= 1 << rng.below(8);
                }
                if rng.below(5) == 0 {
                    let len = rng.below(psbt.len() as u64) as usize;
                    psbt.truncate(len.max(1));
                }
                let m = Message::SpendRequest {
                    request_id: rng.below(4) as u32,
                    psbt,
                };
                let _ = wallet.submit(&m.encode().unwrap());
            }
            1 => {
                let len = rng.below(BODY as u64 + 20) as usize;
                let body = rng.bytes(len);
                let _ = s.on_body(&body, now);
            }
            2 | 3 => {
                for o in wallet.poll(now) {
                    if rng.below(5) == 0 {
                        continue;
                    }
                    for out in s.on_body(&o.body, now) {
                        if let SignerOutput::Display(sm) = out {
                            summaries.push(sm);
                        }
                    }
                }
            }
            4 => {
                for o in s.poll(now) {
                    assert!(!o.body.windows(32).any(|w| w == key), "key in a body");
                    if rng.below(5) == 0 {
                        continue;
                    }
                    if let Ok(Some(m)) = wallet.on_body(&o.body, now) {
                        assert!(!m.windows(32).any(|w| w == key), "key in a message");
                        if let Ok(Message::SpendResponse {
                            decision: Decision::Approve(signed),
                            ..
                        }) = Message::decode(&m)
                        {
                            assert!(check_signed(&signed, &pk) > 0);
                        }
                    }
                }
            }
            _ => {
                let (rid, digest) = match summaries.last() {
                    Some(sm) if rng.below(4) != 0 => (sm.request_id, sm.digest),
                    _ => (rng.below(4) as u32, [rng.next() as u8; 32]),
                };
                let event = match rng.below(3) {
                    0 => UserEvent::Shown {
                        request_id: rid,
                        digest,
                    },
                    1 => UserEvent::Confirm {
                        request_id: rid,
                        digest,
                    },
                    _ => UserEvent::Reject { request_id: rid },
                };
                let before_state = s.state();
                let before = s.signatures();
                let pending = s.summary();
                let _ = s.on_user(event);
                if s.signatures() > before {
                    assert_eq!(before_state, State::AwaitingConfirm);
                    let pending = pending.expect("a pending request");
                    assert_eq!(
                        event,
                        UserEvent::Confirm {
                            request_id: pending.request_id,
                            digest: pending.digest
                        }
                    );
                }
            }
        }
        let _ = wallet.take_events();
    }
    s.signatures()
}

#[test]
fn fuzz_signer_fixed_seeds() {
    let mut signed = 0;
    for seed in 0..200 {
        signed += fuzz_round(seed);
    }
    // The fuzz reaches the signing path, not only refusals.
    assert!(signed > 0, "no signature in the fuzz");
}

proptest! {
    #[test]
    fn fuzz_signer_random_seeds(seed in any::<u64>()) {
        let _ = fuzz_round(seed);
    }

    /// Random bytes as a PSBT: never a display, never a signature.
    #[test]
    fn random_psbts_are_refused(psbt in proptest::collection::vec(any::<u8>(), 1..800)) {
        let mut s = signer();
        let mut w = Wire::new();
        let outs = w.request(&mut s, 1, psbt);
        prop_assert!(!outs.iter().any(|o| matches!(o, SignerOutput::Display(_))));
        prop_assert_eq!(s.signatures(), 0);
    }
}

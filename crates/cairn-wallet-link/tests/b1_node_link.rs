//! Plan Phase B1 end state: a wallet and a signer exchange 100
//! SpendRequest/SpendResponse pairs over the in-process node channel with 20%
//! injected loss (each direction, independent), with zero dead sessions and
//! zero key reuse.
//!
//! The wallet is node I (`fp(1)`) with a bare ferry; the signer is node R
//! (`fp(2)`) with a [`Signer`]. The user on the signer confirms every request
//! except every tenth, which it rejects. "Zero key reuse": every message key
//! the two nodes sealed with (the `Sealed` audit events, `entry_digest`) is
//! distinct. "Zero dead sessions": both sessions are Paired at the end and no
//! node reported a halt, a lost session or a store error.

mod support;

use std::collections::{BTreeMap, HashSet};

use cairn_core::node::{Output, Status};
use cairn_core::MESHTASTIC;
use cairn_sim::{Channel, ChannelConfig, LossModel};
use cairn_store::SessionStatus;
use cairn_wallet_link::adapters::node::{delivered, ferry_for, max_body, send_due, SendStop};
use cairn_wallet_link::address::Network;
use cairn_wallet_link::ferry::{FerryConfig, FerryEvent};
use cairn_wallet_link::protocol::{Decision, Message, RejectReason};
use cairn_wallet_link::psbt::{
    bip143_sighash_all, hash160, p2wpkh_script_code, parse_txout, Psbt, PSBT_IN_PARTIAL_SIG,
    PSBT_IN_WITNESS_UTXO,
};
use cairn_wallet_link::signer::{Signer, SignerOutput, UserEvent};
use k256::ecdsa::signature::hazmat::PrehashVerifier;
use k256::ecdsa::{Signature, VerifyingKey};
use support::{build_psbt, carriers, fp, pair, test_key, test_pubkey, Spend, XorShift};

const PAIRS: u32 = 100;
const LOSS_PPM: u32 = 200_000;
const STEP_MS: u64 = 500;
const MAX_ROUNDS: u64 = 40_000;

fn channel(seed: u64) -> Channel {
    Channel::new(ChannelConfig {
        loss: LossModel::Independent { loss_ppm: LOSS_PPM },
        seed,
        max_reorder: 0,
        duplicate_ppm: 0,
        radio: None,
    })
}

fn bad_status(outputs: &[Output]) -> Option<Status> {
    outputs.iter().find_map(|o| match o {
        Output::Status { status, .. }
            if matches!(
                status,
                Status::RePairInPerson
                    | Status::SessionLost
                    | Status::StoreError
                    | Status::RngError
            ) =>
        {
            Some(*status)
        }
        _ => None,
    })
}

fn verify(signed: &[u8], pubkey: &[u8]) -> usize {
    let psbt = Psbt::parse(signed).expect("signed PSBT parses");
    let vk = VerifyingKey::from_sec1_bytes(pubkey).unwrap();
    let code = p2wpkh_script_code(&hash160(pubkey));
    let mut n = 0;
    for (i, map) in psbt.inputs.iter().enumerate() {
        let wu = parse_txout(psbt.input_value(i, PSBT_IN_WITNESS_UTXO).unwrap()).unwrap();
        let sighash = bip143_sighash_all(&psbt.tx, i, &code, wu.value).unwrap();
        let sigs: Vec<_> = map
            .iter()
            .filter(|p| p.key_type == PSBT_IN_PARTIAL_SIG)
            .collect();
        assert_eq!(sigs.len(), 1, "one signature per input");
        let v = &sigs[0].value;
        let sig = Signature::from_der(&v[..v.len() - 1]).unwrap();
        vk.verify_prehash(&sighash, &sig).unwrap();
        n += 1;
    }
    n
}

fn run(seed: u64) {
    let (mut wn, mut sn, w_seals, s_seals) = pair();
    let body = max_body(&MESHTASTIC);
    let mut wallet = ferry_for(&wn, &fp(2), FerryConfig::new(body)).unwrap();
    let mut signer = Signer::new(
        &test_key(),
        Network::Testnet,
        ferry_for(&sn, &fp(1), FerryConfig::new(body)).unwrap(),
    )
    .unwrap();
    let pk = test_pubkey();
    let (wallet_fp, signer_fp) = (fp(1), fp(2));
    let mut to_signer = channel(seed);
    let mut to_wallet = channel(seed ^ 0x5eed);
    let mut rng = XorShift(seed | 1);

    let mut next: u32 = 0;
    let mut outstanding: Option<(u32, Vec<u8>)> = None;
    let mut answers: BTreeMap<u32, Decision> = BTreeMap::new();
    let mut signed_inputs = 0usize;
    let mut now = 0u64;
    let mut capped_rounds = 0u64;

    for _ in 0..MAX_ROUNDS {
        now += STEP_MS;
        if outstanding.is_none() && next < PAIRS {
            let n_in = 1 + rng.below(3) as usize;
            let amounts: Vec<u64> = (0..n_in).map(|_| 20_000 + rng.below(80_000)).collect();
            let total: u64 = amounts.iter().sum();
            let spend = Spend {
                amounts,
                pay: total / 2,
                fee: 500 + rng.below(500),
            };
            let psbt = build_psbt(&pk, &spend, u64::from(next) + seed * 1_000);
            let m = Message::SpendRequest {
                request_id: next,
                psbt: psbt.clone(),
            };
            wallet.submit(&m.encode().unwrap()).unwrap();
            outstanding = Some((next, psbt));
            next += 1;
        }

        // Wallet -> signer.
        let (mut out, stop) = send_due(&mut wallet, &mut wn, &signer_fp, now);
        assert!(
            !matches!(stop, SendStop::Refused(_) | SendStop::Unbound),
            "wallet send: {stop:?}"
        );
        if stop == SendStop::Capped {
            capped_rounds += 1;
        }
        out.extend(wn.tick(now));
        assert_eq!(bad_status(&out), None);
        for f in carriers(&out) {
            to_signer.send(f);
        }
        while let Some(frame) = to_signer.deliver() {
            let out = sn.on_carrier(&frame);
            assert_eq!(bad_status(&out), None);
            for f in carriers(&out) {
                to_wallet.send(f);
            }
            for b in delivered(&out, &wallet_fp) {
                for so in signer.on_body(b, sn.session_th(&wallet_fp), now) {
                    if let SignerOutput::Display(summary) = so {
                        let (rid, d) = (summary.request_id, summary.digest);
                        let (want, psbt) = outstanding.as_ref().expect("a request in flight");
                        assert_eq!(rid, *want);
                        assert_eq!(signer.inspect(rid, psbt).unwrap(), summary);
                        signer.on_user(UserEvent::Shown {
                            request_id: rid,
                            digest: d,
                        });
                        let user = if rid % 10 == 9 {
                            UserEvent::Reject { request_id: rid }
                        } else {
                            UserEvent::Confirm {
                                request_id: rid,
                                digest: d,
                            }
                        };
                        signer.on_user(user);
                    }
                }
            }
        }

        // Signer -> wallet.
        let (mut out, stop) = send_due(&mut signer, &mut sn, &wallet_fp, now);
        assert!(
            !matches!(stop, SendStop::Refused(_) | SendStop::Unbound),
            "signer send: {stop:?}"
        );
        if stop == SendStop::Capped {
            capped_rounds += 1;
        }
        out.extend(sn.tick(now));
        assert_eq!(bad_status(&out), None);
        for f in carriers(&out) {
            to_wallet.send(f);
        }
        while let Some(frame) = to_wallet.deliver() {
            let out = wn.on_carrier(&frame);
            assert_eq!(bad_status(&out), None);
            for f in carriers(&out) {
                to_signer.send(f);
            }
            for b in delivered(&out, &signer_fp) {
                let Ok(Some(payload)) = wallet.on_body(b, wn.session_th(&signer_fp), now) else {
                    continue;
                };
                let Message::SpendResponse {
                    request_id,
                    decision,
                } = Message::decode(&payload).expect("a message")
                else {
                    panic!("wallet got something else");
                };
                let (want, _) = outstanding.take().expect("a request in flight");
                assert_eq!(request_id, want);
                match &decision {
                    Decision::Approve(signed) => {
                        assert_ne!(request_id % 10, 9);
                        signed_inputs += verify(signed, &pk);
                    }
                    Decision::Reject(reason) => {
                        assert_eq!(request_id % 10, 9);
                        assert_eq!(*reason, RejectReason::User);
                    }
                }
                assert!(
                    answers.insert(request_id, decision).is_none(),
                    "answered twice"
                );
            }
        }
        for e in wallet.take_events() {
            assert!(
                !matches!(e, FerryEvent::Failed(_)),
                "wallet ferry gave up: {e:?}"
            );
        }
        if answers.len() == PAIRS as usize && wallet.is_idle() && signer.ferry().is_idle() {
            break;
        }
    }

    assert_eq!(
        answers.len(),
        PAIRS as usize,
        "seed {seed}: pairs completed"
    );
    assert_eq!(
        answers
            .values()
            .filter(|d| matches!(d, Decision::Approve(_)))
            .count(),
        90
    );
    assert_eq!(signer.signatures() as usize, signed_inputs);

    // Zero dead sessions.
    for node in [&wn, &sn] {
        let sessions = node.sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, SessionStatus::Paired, "seed {seed}");
    }
    // Zero key reuse: every sealed entry is distinct, across both nodes.
    let seals: Vec<_> = w_seals
        .borrow()
        .iter()
        .chain(s_seals.borrow().iter())
        .cloned()
        .collect();
    let entries: HashSet<[u8; 32]> = seals.iter().map(|s| s.5).collect();
    assert_eq!(
        entries.len(),
        seals.len(),
        "seed {seed}: a message key was used twice"
    );
    let positions: HashSet<_> = seals
        .iter()
        .map(|s| (s.0, s.1 == cairn_core::Dir::I2R, s.2, s.3, s.4))
        .collect();
    assert_eq!(
        positions.len(),
        seals.len(),
        "seed {seed}: a chain position was sealed twice"
    );
    eprintln!(
        "seed {seed}: {} pairs in {} ms simulated, {} seals, {} capped rounds",
        answers.len(),
        now,
        seals.len(),
        capped_rounds
    );
}

#[test]
fn b1_hundred_pairs_at_twenty_percent_loss() {
    run(1);
}

#[test]
fn b1_more_seeds() {
    for seed in 2..5 {
        run(seed);
    }
}

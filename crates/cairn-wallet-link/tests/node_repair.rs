//! A ferry is bound to one session instance, not only to the peer (slice
//! review of PR #26, gap 1).
//!
//! After an in-person re-pair with the same peer the new session starts again
//! at epoch 0, block 0, so the wallet's new ferry reuses low message ids. A
//! ferry bound only by fingerprint would take the first new request for a
//! retransmission of one it delivered, ack Done, and the wallet would record
//! Delivered for a request that never arrived. Each ferry is therefore bound
//! to the session's pairing transcript hash `th` (public, new at every
//! pairing): a ferry whose session is gone sends nothing, acks nothing and
//! is fed nothing, and the adapter replaces it.

mod support;

use cairn_core::node::{InstallStatus, Output};
use cairn_core::{FullSeed, Role, MESHTASTIC};
use cairn_primitives::{x25519, SecretBytes};
use cairn_wallet_link::adapters::node::{
    delivered, ferry_for, max_body, receive, send_due, SendStop,
};
use cairn_wallet_link::address::Network;
use cairn_wallet_link::ferry::{Ferry, FerryConfig, FerryEvent};
use cairn_wallet_link::protocol::Message;
use cairn_wallet_link::signer::{Signer, SignerOutput, State, UserEvent};
use support::{build_psbt, carriers, fp, pair, test_key, test_pubkey, Spend, N};

fn config() -> FerryConfig {
    FerryConfig::new(max_body(&MESHTASTIC))
}

/// The second pairing's seed: other keys and another transcript hash, as a
/// real second run of §6 gives.
fn second_seed(role: Role) -> FullSeed {
    let x0 = SecretBytes::new([0x6c; 32]);
    FullSeed {
        role,
        s0: SecretBytes::new([0x6b; 32]),
        th: [0x22; 32],
        fp_i: fp(1),
        fp_r: fp(2),
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7d; 32]),
    }
}

/// Re-pair in person: both sides delete the session and install a new one
/// with the same peer; I's hello reaches R, and the statements are exchanged.
fn re_pair(wn: &mut N, sn: &mut N) {
    wn.delete_session(&fp(2)).unwrap();
    sn.delete_session(&fp(1)).unwrap();
    let hello = wn
        .install_session(second_seed(Role::I), InstallStatus::Paired)
        .unwrap();
    sn.install_session(second_seed(Role::R), InstallStatus::Pending)
        .unwrap();
    for frame in carriers(&hello) {
        sn.on_carrier(&frame);
    }
    // R7-C8: the capability exchange of the new session.
    support::complete_exchange(wn, sn);
}

/// One lossless round each way, both sides fed directly by `delivered` and
/// `Ferry::on_body` with the session read after `on_carrier`. Returns what the signer's application received and the
/// wallet's events.
fn round(
    wn: &mut N,
    wallet: &mut Ferry,
    sn: &mut N,
    signer: &mut Ferry,
    now: u64,
) -> (Vec<Vec<u8>>, Vec<FerryEvent>) {
    let mut got = Vec::new();
    let (out, stop) = send_due(wallet, wn, &fp(2), now);
    assert_eq!(stop, SendStop::Done);
    for frame in carriers(&out) {
        let out = sn.on_carrier(&frame);
        for b in delivered(&out, &fp(1)) {
            if let Ok(Some(m)) = signer.on_body(b, sn.session_th(&fp(1)), now) {
                got.push(m);
            }
        }
    }
    let (out, stop) = send_due(signer, sn, &fp(1), now);
    assert!(!matches!(stop, SendStop::Refused(_)), "{stop:?}");
    for frame in carriers(&out) {
        let out: Vec<Output> = wn.on_carrier(&frame);
        for b in delivered(&out, &fp(2)) {
            let _ = wallet.on_body(b, wn.session_th(&fp(2)), now);
        }
    }
    (got, wallet.take_events())
}

#[test]
fn after_a_re_pair_a_stale_ferry_never_acks_a_request_that_did_not_arrive() {
    let (mut wn, mut sn, _, _) = pair();
    let mut signer = ferry_for(&sn, &fp(1), config()).unwrap();
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let first = wallet.submit(b"one").unwrap();
    let mut now = 0u64;
    let mut got = Vec::new();
    for _ in 0..10 {
        now += 1_000;
        let (g, _) = round(&mut wn, &mut wallet, &mut sn, &mut signer, now);
        got.extend(g);
        if wallet.queued() == 0 {
            break;
        }
    }
    assert_eq!(got, vec![b"one".to_vec()]);

    // In-person re-pair. The wallet builds a ferry for its new session; the
    // signer's platform still holds the old one.
    re_pair(&mut wn, &mut sn);
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let second = wallet.submit(b"two").unwrap();
    assert_eq!(second, first, "the new session's ferry reuses the low ids");

    let mut got = Vec::new();
    let mut delivered_events = 0;
    for _ in 0..40 {
        now += config().rto_ms;
        let (g, events) = round(&mut wn, &mut wallet, &mut sn, &mut signer, now);
        got.extend(g);
        for e in events {
            assert_eq!(e, FerryEvent::Delivered(second), "{e:?}");
            assert_eq!(
                got,
                vec![b"two".to_vec()],
                "the wallet recorded Delivered for a request that never arrived"
            );
            delivered_events += 1;
        }
        if wallet.queued() == 0 {
            break;
        }
    }
    assert_eq!(delivered_events, 1);
    assert_eq!(got, vec![b"two".to_vec()]);
}

/// One lossless round each way through [`receive`] on both sides.
fn round_via_receive(
    wn: &mut N,
    wallet: &mut Ferry,
    sn: &mut N,
    signer: &mut Ferry,
    now: u64,
) -> (Vec<Vec<u8>>, Vec<FerryEvent>) {
    let mut got = Vec::new();
    let (out, stop) = send_due(wallet, wn, &fp(2), now);
    assert_eq!(stop, SendStop::Done);
    for frame in carriers(&out) {
        let (_, received) = receive(signer, sn, &fp(1), &frame, now);
        got.extend(received.into_iter().filter_map(|r| r.ok().flatten()));
    }
    let (out, stop) = send_due(signer, sn, &fp(1), now);
    assert!(!matches!(stop, SendStop::Refused(_)), "{stop:?}");
    for frame in carriers(&out) {
        let _ = receive(wallet, wn, &fp(2), &frame, now);
    }
    (got, wallet.take_events())
}

#[test]
fn after_a_re_pair_a_message_reaches_the_application_once() {
    let (mut wn, mut sn, _, _) = pair();
    let mut signer = ferry_for(&sn, &fp(1), config()).unwrap();
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let first = wallet.submit(b"one").unwrap();
    let mut now = 0u64;
    let mut got = Vec::new();
    for _ in 0..10 {
        now += 1_000;
        got.extend(round_via_receive(&mut wn, &mut wallet, &mut sn, &mut signer, now).0);
        if wallet.queued() == 0 {
            break;
        }
    }
    assert_eq!(got, vec![b"one".to_vec()]);

    // Re-pair; the new session sends one body before the wallet's new ferry
    // is built, so the new ferry's first id is one the old signer ferry has
    // never delivered. A stale ferry fed that message would deliver it, and
    // its replacement would deliver the retransmission again.
    re_pair(&mut wn, &mut sn);
    assert!(wn.send(&fp(2), b"lost on the carrier").is_ok());
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let second = wallet.submit(b"two").unwrap();
    assert_ne!(second, first);
    assert_eq!(
        signer.session(),
        Some([0x11; 32]),
        "still the old session's"
    );

    let mut got = Vec::new();
    let mut events = Vec::new();
    for _ in 0..40 {
        now += config().rto_ms;
        let (g, e) = round_via_receive(&mut wn, &mut wallet, &mut sn, &mut signer, now);
        got.extend(g);
        events.extend(e);
        if wallet.queued() == 0 {
            break;
        }
    }
    // Late retransmissions after the Done change nothing.
    for _ in 0..5 {
        now += config().rto_ms;
        got.extend(round_via_receive(&mut wn, &mut wallet, &mut sn, &mut signer, now).0);
    }
    assert_eq!(
        got,
        vec![b"two".to_vec()],
        "delivered once to the application"
    );
    assert_eq!(events, vec![FerryEvent::Delivered(second)]);
    assert_eq!(
        signer.session(),
        Some([0x22; 32]),
        "replaced for the new session"
    );
}

#[test]
fn a_stale_ferry_is_replaced_and_a_stale_display_signs_nothing() {
    let (mut wn, mut sn, _, _) = pair();
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let mut signer = Signer::new(
        &test_key(),
        Network::Testnet,
        ferry_for(&sn, &fp(1), config()).unwrap(),
    )
    .unwrap();
    let psbt = build_psbt(
        &test_pubkey(),
        &Spend {
            amounts: vec![60_000],
            pay: 30_000,
            fee: 500,
        },
        3,
    );
    let request = Message::SpendRequest {
        request_id: 4,
        psbt,
    };
    wallet.submit(&request.encode().unwrap()).unwrap();
    let mut now = 0u64;
    let mut summary = None;
    for _ in 0..10 {
        now += 1_000;
        let (out, _) = send_due(&mut wallet, &mut wn, &fp(2), now);
        for frame in carriers(&out) {
            let (_, received) = receive(&mut signer, &mut sn, &fp(1), &frame, now);
            for so in received.into_iter().flatten() {
                if let SignerOutput::Display(s) = so {
                    summary = Some(s);
                }
            }
        }
        let (out, _) = send_due(&mut signer, &mut sn, &fp(1), now);
        for frame in carriers(&out) {
            let _ = receive(&mut wallet, &mut wn, &fp(2), &frame, now);
        }
        if wallet.queued() == 0 {
            break;
        }
    }
    let summary = summary.expect("the request was shown");
    let digest = summary.digest;
    signer.on_user(UserEvent::Shown {
        request_id: 4,
        digest,
    });
    assert_eq!(signer.state(), State::AwaitingConfirm);
    assert_eq!(wallet.queued(), 0, "the request was delivered");
    wallet.take_events();
    let waiting = wallet.submit(b"queued before the re-pair").unwrap();

    re_pair(&mut wn, &mut sn);

    // The wallet's stale ferry sends nothing and is replaced; what it had
    // queued is reported Failed.
    let (out, stop) = send_due(&mut wallet, &mut wn, &fp(2), now);
    assert_eq!(stop, SendStop::Stale);
    assert!(out.is_empty());
    assert_eq!(wallet.take_events(), vec![FerryEvent::Failed(waiting)]);
    assert_eq!(wallet.queued(), 0);
    assert_eq!(wallet.session(), Some([0x22; 32]));
    let (_, stop) = send_due(&mut wallet, &mut wn, &fp(2), now);
    assert_eq!(stop, SendStop::Done);

    // The signer's too; the request on its screen is dropped, and a Confirm
    // of it signs nothing.
    let (out, stop) = send_due(&mut signer, &mut sn, &fp(1), now);
    assert_eq!(stop, SendStop::Stale);
    assert!(out.is_empty());
    assert_eq!(signer.state(), State::Idle);
    assert_eq!(signer.ferry().session(), Some([0x22; 32]));
    assert!(signer
        .on_user(UserEvent::Confirm {
            request_id: 4,
            digest,
        })
        .is_empty());
    assert_eq!(signer.signatures(), 0);
    assert!(signer.ferry().is_idle());

    // With no session at all the stale ferry stays refused and is not
    // replaced.
    wn.delete_session(&fp(2)).unwrap();
    wallet.submit(b"x").unwrap();
    for _ in 0..2 {
        let (out, stop) = send_due(&mut wallet, &mut wn, &fp(2), now);
        assert_eq!(stop, SendStop::Stale);
        assert!(out.is_empty());
    }
    assert_eq!(wallet.session(), Some([0x22; 32]));
    assert_eq!(wallet.queued(), 1);
}

/// The PR #27 review's reproduction: the old session sent three frames before
/// its ferries were built, so the old signer ferry's delivered ids sit above
/// the new session's first id. Fed directly through `delivered` and
/// `on_body` (the path the S7b adapters use), a stale ferry must refuse the
/// body, or it delivers the message and its replacement delivers the
/// retransmission again.
#[test]
fn the_direct_path_delivers_once_after_a_re_pair() {
    let (mut wn, mut sn, _, _) = pair();
    for _ in 0..3 {
        assert!(wn.send(&fp(2), b"before the ferries").is_ok());
    }
    let mut signer = ferry_for(&sn, &fp(1), config()).unwrap();
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let first = wallet.submit(b"one").unwrap();
    let mut now = 0u64;
    let mut got = Vec::new();
    for _ in 0..10 {
        now += 1_000;
        got.extend(round(&mut wn, &mut wallet, &mut sn, &mut signer, now).0);
        if wallet.queued() == 0 {
            break;
        }
    }
    assert_eq!(got, vec![b"one".to_vec()]);

    re_pair(&mut wn, &mut sn);
    let mut wallet = ferry_for(&wn, &fp(2), config()).unwrap();
    let second = wallet.submit(b"two").unwrap();
    assert!(
        second < first,
        "the new session's ids sit below the old ones"
    );

    let mut got = Vec::new();
    let mut events = Vec::new();
    for _ in 0..40 {
        now += config().rto_ms;
        let (g, e) = round(&mut wn, &mut wallet, &mut sn, &mut signer, now);
        got.extend(g);
        events.extend(e);
        if wallet.queued() == 0 {
            break;
        }
    }
    for _ in 0..5 {
        now += config().rto_ms;
        got.extend(round(&mut wn, &mut wallet, &mut sn, &mut signer, now).0);
    }
    assert_eq!(
        got,
        vec![b"two".to_vec()],
        "delivered once to the application"
    );
    assert_eq!(events, vec![FerryEvent::Delivered(second)]);
}

/// A ferry built by `ferry_for` refuses a body offered with no session (the
/// off-node `None`): `Stale`, and nothing changes (PR #27 re-check).
#[test]
fn a_bound_ferry_refuses_a_body_with_no_session() {
    let (_, sn, _, _) = pair();
    let mut signer = ferry_for(&sn, &fp(1), config()).unwrap();
    let th = sn.session_th(&fp(1));
    assert!(th.is_some());
    let mut piece = vec![cairn_wallet_link::ferry::FERRY_VERSION, 0x01];
    piece.extend_from_slice(&5u64.to_be_bytes());
    piece.extend_from_slice(&0u16.to_be_bytes());
    piece.extend_from_slice(&1u16.to_be_bytes());
    piece.extend_from_slice(b"hi");
    assert_eq!(
        signer.on_body(&piece, None, 0),
        Err(cairn_wallet_link::ferry::FerryError::Stale)
    );
    assert!(signer.is_idle());
    assert!(signer.poll(0).is_empty());
    // The same body under the ferry's own session is delivered.
    assert_eq!(signer.on_body(&piece, th, 0), Ok(Some(b"hi".to_vec())));
}

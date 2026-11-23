//! The demo's own flow in one process: simulated pairing, wallet request as UR
//! lines, signer summary and answer, response as UR lines, wallet verifies.
//! TEST KEYS ONLY.

use cairn_wallet_demo::apps::{summary_text, Outcome, Request, SignerApp, WalletApp};
use cairn_wallet_demo::carry::{frames_to_ur, qr_art, ur_to_frames};
use cairn_wallet_demo::keys::{FEE_SATS, PAY_SATS, UTXO_SATS};
use cairn_wallet_demo::pairing::pair_devices;
use cairn_wallet_link::protocol::RejectReason;

fn flow(approve: bool) -> Outcome {
    let d = pair_devices().unwrap();
    let mut wallet = WalletApp::new(d.wallet, d.signer_fp).unwrap();
    let mut signer = SignerApp::new(d.signer, d.wallet_fp).unwrap();
    let lines = frames_to_ur(&wallet.request_frames(1_000).unwrap()).unwrap();
    assert!(lines.len() >= 2);
    for l in &lines {
        assert!(qr_art(l).unwrap().lines().count() > 10);
    }
    let text = lines.join("\n");
    let Request::Display(summary) = signer.on_frames(&ur_to_frames(&text).unwrap(), 2_000) else {
        panic!("the signer should display the request");
    };
    assert_eq!(summary.fee, FEE_SATS);
    assert_eq!(summary.total_in, UTXO_SATS);
    assert_eq!(summary.outputs[0].amount, PAY_SATS);
    assert!(!summary.outputs[0].change && summary.outputs[1].change);
    assert!(summary_text(&summary).contains("fee 1000 sat"));
    let reply = signer.answer(&summary, approve, 2_000).unwrap();
    let text = frames_to_ur(&reply).unwrap().join("\n");
    wallet.finish(&ur_to_frames(&text).unwrap(), 3_000).unwrap()
}

#[test]
fn approved_and_verified() {
    match flow(true) {
        Outcome::Approved { inputs, .. } => assert_eq!(inputs, 1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn rejected_by_the_user() {
    assert_eq!(flow(false), Outcome::Rejected(RejectReason::User));
}

#[test]
fn pairing_is_deterministic() {
    let a = pair_devices().unwrap();
    let b = pair_devices().unwrap();
    assert_eq!((a.wallet_fp, a.signer_fp), (b.wallet_fp, b.signer_fp));
}

#[test]
fn damaged_input_is_an_error_not_a_panic() {
    assert!(ur_to_frames("ur:cairn-frame/1-2/zzzz").is_err());
    assert!(ur_to_frames("garbage").is_err());
    let d = pair_devices().unwrap();
    let mut wallet = WalletApp::new(d.wallet, d.signer_fp).unwrap();
    assert!(wallet.finish(&[], 1).is_err());
    assert!(wallet.finish(&[vec![1, 2, 3]], 1).is_err());
}

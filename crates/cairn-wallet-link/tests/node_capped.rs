//! The node adapter at the send cap (§7.6, R7-37): `Node::send` returns
//! `Err(Capped)` once the peer has not been heard for the cap's span, and
//! keeps nothing. The ferry is the queue: the body the node refused goes back
//! to the ferry without using one of its transmissions, every later round
//! offers it again, and the message never fails while the node is capped.

mod support;

use cairn_core::MESHTASTIC;
use cairn_wallet_link::adapters::node::{ferry_for, max_body, send_due, SendStop};
use cairn_wallet_link::ferry::FerryConfig;
use support::{fp, pair};

#[test]
fn capped_bodies_stay_with_the_ferry() {
    let (mut wallet_node, _signer_node, _, _) = pair();
    let mut config = FerryConfig::new(max_body(&MESHTASTIC));
    // Every unacked piece is due on every round, and transmissions never
    // run out, so the wallet keeps sending into a silent channel.
    config.rto_ms = 0;
    config.max_transmissions = u16::MAX;
    let mut wallet = ferry_for(&wallet_node, &fp(2), config).unwrap();
    wallet.submit(&vec![0x5a; 8 * wallet.piece_data()]).unwrap();

    let mut rounds = 0u64;
    let stop = loop {
        rounds += 1;
        assert!(rounds < 5_000, "never capped");
        let (_frames_lost, stop) = send_due(&mut wallet, &mut wallet_node, &fp(2), rounds);
        if stop != SendStop::Done {
            break stop;
        }
    };
    assert_eq!(stop, SendStop::Capped);
    // Capped from now on; the message stays queued and is offered each round.
    for r in 0..50 {
        let (out, stop) = send_due(&mut wallet, &mut wallet_node, &fp(2), rounds + 1 + r);
        assert_eq!(stop, SendStop::Capped);
        assert!(out.is_empty(), "a capped round output a frame");
        assert_eq!(wallet.queued(), 1);
        assert!(
            wallet.take_events().is_empty(),
            "the message failed while capped"
        );
    }
}

//! INB-R-5 (`stages/03_verify/output/inbox_build_review.md`): the H-01
//! "not held" count (draft §8.6.4, §8.6.5) is readable by the platform
//! through `Node::inbox_not_held(&peer)`: `None` for an unknown peer, the
//! loaded session's `Session::inbox_not_held()` otherwise.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::node::{InboxConfig, NodeConfig, Output, Status};
use cairn_core::Fingerprint;
use wiring_support::*;

/// The largest content the receiver holds (draft §8.6.4: `11 + len <=
/// record_plaintext_bytes - hot_bound()`).
const BUDGET: u32 = 4;

/// The inbox on, with a slot that holds `BUDGET` bytes of content.
fn small_inbox() -> NodeConfig {
    let mut config = config();
    let bound = u32::try_from(cairn_core::codec::hot_bound()).expect("hot_bound fits u32");
    config.inbox = Some(InboxConfig {
        record_plaintext_bytes: bound + 11 + BUDGET,
    });
    config
}

/// R (receiver, `inbox`) paired with S (sender, inbox off), the exchange
/// completed.
fn paired(inbox: NodeConfig, r_seed: u64, s_seed: u64, start: u128) -> (Side, Side) {
    let node = N::boot(medium(), SeqEntropy { next: start }, inbox)
        .expect("boot the receiver")
        .0;
    let mut receiver = provision(node, cairn_sim::phone::Phone::from_seed(r_seed));
    let mut sender = provisioned(s_seed, start + 10_000);
    pair(
        &mut receiver,
        &mut sender,
        cairn_core::controller::Mode::Optical,
        &mut pass,
    );
    complete_exchange(&mut receiver, &mut sender);
    (receiver, sender)
}

fn not_held_shown(outputs: &[Output], peer: Fingerprint) -> usize {
    outputs
        .iter()
        .filter(|output| {
            matches!(
                output,
                Output::Status {
                    peer: Some(p),
                    status: Status::NotHeld,
                } if *p == peer
            )
        })
        .count()
}

/// S sends `body`; every frame reaches R. Returns R's outputs.
fn carry(receiver: &mut Side, sender: &mut Side, body: &[u8]) -> Vec<Output> {
    let sent = sender
        .node
        .send(&receiver.fp(), body)
        .expect("the sender sends");
    let frames = carrier_frames(&sent);
    assert!(!frames.is_empty(), "premise: the message is sealed");
    let mut got = Vec::new();
    for frame in &frames {
        got.extend(receiver.node.on_carrier(frame));
    }
    got
}

#[test]
fn inb_r5_not_held_count_is_readable() {
    let (mut receiver, mut sender) = paired(small_inbox(), 91, 92, 510_000);
    let sender_fp = sender.fp();
    assert_eq!(
        receiver.node.inbox_not_held(&sender_fp),
        Some(0),
        "nothing above the budget yet"
    );

    let first = b"first body, above the four-byte budget";
    let got = carry(&mut receiver, &mut sender, first);
    assert_eq!(
        delivered(&got),
        vec![first.to_vec()],
        "premise: above the budget, delivered as in v0.3, got {got:?}"
    );
    assert_eq!(
        not_held_shown(&got, sender_fp),
        1,
        "premise: H-01 NotHeld is shown once, got {got:?}"
    );
    assert_eq!(
        receiver.node.inbox_not_held(&sender_fp),
        Some(1),
        "one body not held"
    );

    let second = b"second body, also above the budget";
    let got = carry(&mut receiver, &mut sender, second);
    assert_eq!(
        delivered(&got),
        vec![second.to_vec()],
        "premise: delivered as in v0.3, got {got:?}"
    );
    assert_eq!(
        not_held_shown(&got, sender_fp),
        0,
        "H-01 is not shown a second time, got {got:?}"
    );
    assert_eq!(
        receiver.node.inbox_not_held(&sender_fp),
        Some(2),
        "two bodies not held"
    );

    let unknown: Fingerprint = [0xEE; 32];
    assert_ne!(unknown, sender_fp, "premise: an unknown peer");
    assert_eq!(
        receiver.node.inbox_not_held(&unknown),
        None,
        "an unknown peer has no count"
    );
}

#[test]
fn inb_r5_inbox_off_counts_nothing() {
    let (mut receiver, mut sender) = paired(config(), 93, 94, 530_000);
    let sender_fp = sender.fp();
    for body in [
        b"first body with the inbox off".as_slice(),
        b"second body with the inbox off".as_slice(),
    ] {
        let got = carry(&mut receiver, &mut sender, body);
        assert_eq!(
            delivered(&got),
            vec![body.to_vec()],
            "premise: delivered as in v0.3, got {got:?}"
        );
        assert_eq!(
            not_held_shown(&got, sender_fp),
            0,
            "no H-01 with the inbox off, got {got:?}"
        );
    }
    assert_eq!(
        receiver.node.inbox_not_held(&sender_fp),
        Some(0),
        "with the inbox off nothing is counted"
    );
}

//! INB-EDGE on the two public paths the conformance fixture cannot drive
//! (the `pairing` feature): the phone's DELETE_SESSION, and a replacing
//! pairing. The happy paths are already pinned (`inb_discard_wiring.rs`,
//! `inb_discard_owed.rs`). These units are the store-stopped edges.
//!
//! A non-poisoned refusal of a replacing install or of a supersede is not
//! expressible here: `wiring_support` boots `MemMedium`, whose `fail_at` is
//! a power loss, and that medium has enough erased slots that a live node
//! does not hit `NoErasedLocation`. Reaching those refusals takes the
//! test-local medium in `inb_discard_owed.rs`, whose ceremony is not a
//! library this file can call. No seam is added.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::node::{InboxConfig, InboxId, Output, Status};
use cairn_core::Fingerprint;
use wiring_support::*;

fn inbox_on() -> cairn_core::node::NodeConfig {
    let mut config = config();
    config.inbox = Some(InboxConfig::default());
    config
}

fn provisioned_inbox(phone_seed: u64, start: u128) -> Side {
    let node = N::boot(medium(), SeqEntropy { next: start }, inbox_on())
        .expect("boot with the inbox on")
        .0;
    provision(node, cairn_sim::phone::Phone::from_seed(phone_seed))
}

fn reboot_inbox(node: N, start: u128) -> (N, Vec<Output>) {
    N::boot(
        node.into_medium().reboot(),
        SeqEntropy { next: start },
        inbox_on(),
    )
    .expect("reboot with the inbox on")
}

fn discarded_peers(outputs: &[Output]) -> Vec<Option<Fingerprint>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Status {
                peer,
                status: Status::InboxDiscarded,
            } => Some(*peer),
            _ => None,
        })
        .collect()
}

fn releases_for(outputs: &[Output], peer: Fingerprint) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Received { peer: p, body, .. } | Output::Deliver { peer: p, body }
                if *p == peer =>
            {
                Some(body.clone())
            }
            _ => None,
        })
        .collect()
}

/// I (inbox on) paired with R. R sends `body`; I holds it unmarked.
fn hold_unmarked(i_seed: u64, r_seed: u64, start: u128, body: &[u8]) -> (Side, Side, InboxId) {
    let mut receiver = provisioned_inbox(i_seed, start);
    let mut sender = provisioned(r_seed, start + 10_000);
    pair(
        &mut receiver,
        &mut sender,
        cairn_core::controller::Mode::Optical,
        &mut pass,
    );
    complete_exchange(&mut receiver, &mut sender);
    let sent = sender
        .node
        .send(&receiver.fp(), body)
        .expect("the sender sends one message");
    let frames = carrier_frames(&sent);
    assert_eq!(frames.len(), 1, "one carrier frame");
    let got = receiver.node.on_carrier(&frames[0]);
    let held: Vec<InboxId> = got
        .iter()
        .filter_map(|output| match output {
            Output::Received { id, body: held, .. } if held == body => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 1, "one Received of the body, got {got:?}");
    assert!(
        delivered(&got).is_empty(),
        "an unmarked body is not Delivered"
    );
    (receiver, sender, held[0])
}

/// The phone's DELETE_SESSION, cut at the first mutation of the call. The
/// store stops. The outputs carry no `InboxDiscarded` and no body. The
/// reboot releases the body once: the cut was before the deletion landed.
#[test]
fn edge_controller_poisoned_delete_shows_no_discard() {
    let body = b"edge controller poisoned delete";
    let (mut receiver, sender, _) = hold_unmarked(201, 202, 2_100_000, body);
    let sender_fp = sender.fp();
    let at = receiver.node.medium().mutations();
    receiver.node.medium_mut().fail_at(at, false);
    let outputs = receiver
        .node
        .on_controller(&receiver.phone.delete_session(&sender_fp));
    assert!(
        discarded_peers(&outputs).is_empty(),
        "a stopped deletion shows no InboxDiscarded, got {outputs:?}"
    );
    assert!(
        releases_for(&outputs, sender_fp).is_empty(),
        "a stopped deletion does not release the body, got {outputs:?}"
    );
    assert!(
        statuses(&outputs).contains(&Status::StoreError),
        "the phone is told the store stopped, got {outputs:?}"
    );
    let (_node, boot) = reboot_inbox(receiver.node, 2_200_000);
    assert_eq!(
        releases_for(&boot, sender_fp),
        vec![body.to_vec()],
        "the body was still stored, so the reboot releases it once, got {boot:?}"
    );
    assert!(
        discarded_peers(&boot).is_empty(),
        "the reboot does not also discard it, got {boot:?}"
    );
}

/// A replacing pairing whose first write stops the store. The ceremony does
/// not show `InboxDiscarded`, and the reboot still releases the unmarked
/// body: the replacement did not remove it.
#[test]
fn edge_replacing_stopped_store_keeps_the_body() {
    let body = b"edge replacing stopped store";
    let (mut receiver, mut sender, _) = hold_unmarked(203, 204, 2_300_000, body);
    let sender_fp = sender.fp();
    receiver.replace = true;
    sender.replace = true;
    receiver.log.clear();
    sender.log.clear();
    let at = receiver.node.medium().mutations();
    receiver.node.medium_mut().fail_at(at, false);
    pair(
        &mut receiver,
        &mut sender,
        cairn_core::controller::Mode::Optical,
        &mut pass,
    );
    assert!(
        discarded_peers(&receiver.log).is_empty(),
        "a replacing ceremony whose store stopped shows no InboxDiscarded, got {:?}",
        receiver.log
    );
    assert!(
        releases_for(&receiver.log, sender_fp).is_empty(),
        "the ceremony does not release the body, got {:?}",
        receiver.log
    );
    let (_node, boot) = reboot_inbox(receiver.node, 2_400_000);
    assert_eq!(
        releases_for(&boot, sender_fp),
        vec![body.to_vec()],
        "the unmarked body is still stored and is released once, got {boot:?}"
    );
    assert!(
        discarded_peers(&boot).is_empty(),
        "the reboot does not discard it, got {boot:?}"
    );
}

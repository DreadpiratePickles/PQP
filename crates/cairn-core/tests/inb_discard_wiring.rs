//! R7-C11 O-6 on the two paths the conformance fixture cannot drive
//! (ruling of 2026-11-29, `stages/00_design/output/decisions.md`):
//! the phone's DELETE_SESSION, and a replacing pairing, each when the
//! removed row holds an unmarked body.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::node::{InboxConfig, InboxId, KeptReport, Output, Status};
use cairn_core::Fingerprint;
use wiring_support::*;

fn inbox_on() -> cairn_core::node::NodeConfig {
    let mut config = config();
    config.inbox = Some(InboxConfig::default());
    config
}

/// A provisioned node with receipt-durable delivery on.
fn provisioned_inbox(phone_seed: u64, start: u128) -> Side {
    let node = N::boot(medium(), SeqEntropy { next: start }, inbox_on())
        .expect("boot with the inbox on")
        .0;
    provision(node, cairn_sim::phone::Phone::from_seed(phone_seed))
}

/// Power loss and a boot that keeps the inbox on. The boot outputs are the
/// release a held body would take.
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

fn releases_for(outputs: &[Output], peer: Fingerprint) -> usize {
    outputs
        .iter()
        .filter(|output| {
            matches!(
                output,
                Output::Received { peer: p, .. } | Output::Deliver { peer: p, .. } if *p == peer
            )
        })
        .count()
}

/// I (inbox on) paired with R. R sends `body`; I's carrier input holds it
/// as one `Received` and does not deliver it. `kept` is not called.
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
    let sender_fp = sender.fp();
    let sent = sender
        .node
        .send(&receiver.fp(), body)
        .expect("the sender sends one message");
    let frames = carrier_frames(&sent);
    assert_eq!(frames.len(), 1, "one carrier frame");
    let got = receiver.node.on_carrier(&frames[0]);
    let held: Vec<(Fingerprint, InboxId, Vec<u8>)> = got
        .iter()
        .filter_map(|output| match output {
            Output::Received {
                peer,
                id,
                body: held,
            } => Some((*peer, *id, held.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        held.len(),
        1,
        "the receiver's carrier input yields one Received, got {got:?}"
    );
    assert_eq!(held[0].0, sender_fp, "Received names the sender");
    assert_eq!(held[0].2, body, "Received body is the message");
    assert!(
        delivered(&got).is_empty(),
        "an unmarked body is not Delivered"
    );
    (receiver, sender, held[0].1)
}

fn assert_reboot_releases_nothing(node: N, peer: Fingerprint, start: u128) {
    let (_node, boot) = reboot_inbox(node, start);
    assert_eq!(
        releases_for(&boot, peer),
        0,
        "a reboot releases nothing for the removed peer, got {boot:?}"
    );
}

#[test]
fn o6_controller_delete_shows_discarded() {
    let body = b"unmarked body discarded by the phone";
    let (mut receiver, sender, _) = hold_unmarked(81, 82, 410_000, body);
    let sender_fp = sender.fp();
    let outputs = receiver
        .node
        .on_controller(&receiver.phone.delete_session(&sender_fp));
    assert_eq!(
        discarded_peers(&outputs),
        vec![Some(sender_fp)],
        "DELETE_SESSION shows InboxDiscarded once for the sender, got {outputs:?}"
    );
    assert_eq!(
        releases_for(&outputs, sender_fp),
        0,
        "the deletion does not Received or Deliver the body, got {outputs:?}"
    );
    assert_reboot_releases_nothing(receiver.node, sender_fp, 430_000);
}

#[test]
fn o6_controller_delete_marked_shows_nothing() {
    let body = b"marked body deleted by the phone";
    let (mut receiver, sender, id) = hold_unmarked(83, 84, 440_000, body);
    assert_eq!(
        receiver.node.kept(id),
        KeptReport::Marked,
        "kept marks the held id"
    );
    let sender_fp = sender.fp();
    let outputs = receiver
        .node
        .on_controller(&receiver.phone.delete_session(&sender_fp));
    assert!(
        discarded_peers(&outputs).is_empty(),
        "a marked body shows no InboxDiscarded, got {outputs:?}"
    );
    assert_eq!(
        releases_for(&outputs, sender_fp),
        0,
        "the deletion does not Received or Deliver the body, got {outputs:?}"
    );
    assert_reboot_releases_nothing(receiver.node, sender_fp, 460_000);
}

#[test]
fn o6_replacing_pairing_shows_discarded() {
    let body = b"unmarked body discarded by a replacing pairing";
    let (mut receiver, mut sender, _) = hold_unmarked(85, 86, 470_000, body);
    let sender_fp = sender.fp();
    receiver.replace = true;
    sender.replace = true;
    receiver.log.clear();
    sender.log.clear();
    pair(
        &mut receiver,
        &mut sender,
        cairn_core::controller::Mode::Optical,
        &mut pass,
    );
    let mut ceremony = receiver.log.clone();
    ceremony.extend(sender.log.iter().cloned());
    assert_eq!(
        discarded_peers(&ceremony),
        vec![Some(sender_fp)],
        "the replacing ceremony shows InboxDiscarded for P exactly once, got {ceremony:?}"
    );
    assert_reboot_releases_nothing(receiver.node, sender_fp, 490_000);
}

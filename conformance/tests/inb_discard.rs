#![forbid(unsafe_code)]

//! Failing proof for ruling R7-C11 O-6 (Bobby via CTO, 2026-11-29,
//! `stages/00_design/output/decisions.md`): deleting a session that holds an
//! unmarked body shows `Status::InboxDiscarded` for that peer and still
//! deletes. The frozen oracle under `inb/` is reused read-only.
//!
//! `o6_controller_delete_shows_discarded` is not in this file.
//! `Node::on_controller` is compiled only with cairn-core's `pairing` feature
//! (`node.rs` includes `mod wiring` under that cfg), and this package enables
//! `test-hooks` only. A `Cargo.toml` edit is outside this card, and calling
//! the method adds a second compile error. `o6_replacing_pairing_shows_discarded`
//! is absent: a replacing install is `pub(super) Node::install`
//! (`CreateAs::Replacing`), and these fixtures only call public
//! `install_session` (`CreateAs::Fresh`). The pairing harness that drives a
//! replacement (`crates/cairn-core/tests/wiring_replace.rs`) is not a library
//! these fixtures can call, and it does not plant an unmarked body.

mod api {
    pub use cairn_core::node::Disposition;
    use cairn_core::node::{Node, Output};
    use cairn_primitives::Entropy;
    use cairn_store::Medium;

    pub fn receive<M: Medium, E: Entropy>(
        node: &mut Node<M, E>,
        frame: &[u8],
    ) -> (Vec<Output>, Option<Disposition>) {
        let (outputs, disposition) = node.on_carrier_with_disposition(frame);
        (outputs, Some(disposition))
    }

    pub fn name(disposition: Disposition) -> &'static str {
        match disposition {
            Disposition::Accepted => "Accepted",
            Disposition::NoTag => "NoTag",
            Disposition::Kept => "Kept",
            Disposition::NotCommitted => "NotCommitted",
        }
    }
}
#[path = "f0/support.rs"]
#[allow(dead_code, unused_imports)]
mod f0s;
#[path = "inb/api.rs"]
mod inbox;
#[path = "m3/support.rs"]
#[allow(dead_code, unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(dead_code, unused_imports)]
mod m4as;
#[path = "s1a/support.rs"]
#[allow(dead_code, unused_imports)]
mod s1as;
#[path = "inb/support.rs"]
mod support;

use cairn_core::error::{CoreError, FailureId};
use cairn_core::node::{NodeConfig, Output, Status};
use cairn_core::Fingerprint;

use support::{any_record_holds, Dev, PROFILE};

fn discarded(peer: Fingerprint) -> Output {
    Output::Status {
        peer: Some(peer),
        status: Status::InboxDiscarded,
    }
}

/// No second delivery, and no `Received` for `peer`, in this output.
fn assert_quiet(out: &[Output], peer: Fingerprint) {
    let received = out
        .iter()
        .filter(|output| matches!(output, Output::Received { peer: p, .. } if *p == peer))
        .count();
    let delivered = out
        .iter()
        .filter(|output| matches!(output, Output::Deliver { peer: p, .. } if *p == peer))
        .count();
    assert_eq!(received, 0, "no Received for the peer after deletion");
    assert_eq!(delivered, 0, "nothing delivered twice");
}

fn assert_erased(dev: &mut Dev, secret: &[u8], peer: Fingerprint, outputs: &[Output]) {
    assert!(
        !any_record_holds(&dev.flash, secret),
        "the body is erased from the flash"
    );
    assert_quiet(outputs, peer);
    let boot = dev.reboot();
    assert!(boot.received.is_empty(), "a reboot releases nothing");
    assert!(boot.delivered.is_empty(), "a reboot delivers nothing");
    assert_quiet(&boot.out, peer);
}

#[test]
fn o6_delete_unmarked_shows_discarded() {
    let secret = b"unmarked body discarded by delete";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    let peer = dev.peer(0);
    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer)
        .expect("delete an unmarked body");
    assert_eq!(outputs, vec![discarded(peer)]);
    assert_erased(&mut dev, secret, peer, &outputs);
}

#[test]
fn o6_delete_marked_shows_nothing() {
    let secret = b"marked body deleted without a status";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    let id = dev.id_at(0, 0, 1);
    dev.mark(&id, "o6 marked");
    let peer = dev.peer(0);
    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer)
        .expect("delete a marked body");
    assert!(outputs.is_empty(), "a marked body shows nothing");
    assert_erased(&mut dev, secret, peer, &outputs);
}

#[test]
fn o6_delete_without_body_shows_nothing() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let peer = dev.peer(0);
    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer)
        .expect("delete a session that holds no body");
    assert!(outputs.is_empty(), "no body shows nothing");
    assert_quiet(&outputs, peer);
    let boot = dev.reboot();
    assert!(boot.received.is_empty(), "a reboot releases nothing");
    assert!(boot.delivered.is_empty(), "a reboot delivers nothing");
    assert_quiet(&boot.out, peer);
}

#[test]
fn o6_inbox_off_never_shows() {
    let body = b"delivered while the inbox is off";
    let mut dev = Dev::open_i(NodeConfig::new(PROFILE), 1);
    let got = dev.offer(&dev.user(1, body));
    assert_eq!(
        got.delivered,
        vec![body.to_vec()],
        "inbox off delivers once"
    );
    assert!(got.received.is_empty(), "inbox off does not hold");
    let peer = dev.peer(0);
    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer)
        .expect("delete with the inbox off");
    assert!(
        !outputs.iter().any(|output| matches!(
            output,
            Output::Status {
                status: Status::InboxDiscarded,
                ..
            }
        )),
        "inbox off never shows InboxDiscarded"
    );
    assert!(outputs.is_empty(), "nothing otherwise");
    assert_quiet(&outputs, peer);
    let boot = dev.reboot();
    assert!(boot.received.is_empty(), "a reboot releases nothing");
    assert!(boot.delivered.is_empty(), "the body is not delivered again");
    assert_quiet(&boot.out, peer);
}

#[test]
fn o6_refused_delete_shows_nothing() {
    let secret = b"still held after a refused delete";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    let peer = dev.peer(0);
    let unknown = peer.map(|byte| byte ^ 0xff);
    assert_ne!(unknown, peer, "the refused peer is not the held session");
    let refused: Result<Vec<Output>, CoreError> = dev.node().delete_session(&unknown);
    assert_eq!(refused, Err(CoreError::Reject(FailureId::P14)));
    assert!(
        any_record_holds(&dev.flash, secret),
        "a refused deletion leaves the held body untouched"
    );
    let boot = dev.reboot();
    assert_eq!(boot.received.len(), 1, "the body is released again, once");
    assert_eq!(boot.received[0].peer, peer);
    assert_eq!(boot.received[0].body, secret);
    assert!(boot.delivered.is_empty(), "the re-release is not a Deliver");
    assert_quiet(&boot.out, unknown);
}

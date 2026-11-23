//! Provisioning through `Node` (§5 "Provisioning", §6.1 KEY_REPORT and
//! CERT_INSTALL, §13 P-10 and P-13), with the identity in the global record's
//! secret settings (controller's ruling of 2026-11-22).
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::ControllerMsg;
use cairn_core::node::{NodeConfig, Status};
use cairn_core::{CoreError, FailureId, MESHTASTIC};
use cairn_sim::phone::Phone;
use wiring_support::*;

fn reported_ek(node: &mut N) -> Vec<u8> {
    let out = node.key_report().expect("key report");
    let msgs = controller_msgs(&out);
    assert_eq!(msgs.len(), 1);
    match ControllerMsg::parse_from_node(&msgs[0]) {
        Ok(ControllerMsg::KeyReport(ek)) => ek.to_vec(),
        other => panic!("not a KEY_REPORT: {other:?}"),
    }
}

#[test]
fn key_report_then_cert_install_provisions_the_node() {
    let side = provisioned(11, 100);
    let cert = side.node.certificate().unwrap().to_vec();
    assert_eq!(cert.len(), 6655);
    // The certificate carries the key the node reported.
    let mut node = side.node;
    let ek = reported_ek(&mut node);
    assert_eq!(&cert[2..2 + 1216], &ek[..]);
}

#[test]
fn the_seed_is_generated_once_and_survives_reboot() {
    let mut node = boot(medium(), 200);
    let first = reported_ek(&mut node);
    assert_eq!(reported_ek(&mut node), first, "no second seed");
    let mut node = reboot(node, 300);
    assert_eq!(reported_ek(&mut node), first);
}

#[test]
fn a_provisioned_node_keeps_its_certificate_across_reboot() {
    let side = provisioned(12, 400);
    let fp = side.fp();
    let cert = side.node.certificate().unwrap().to_vec();
    let mut node = reboot(side.node, 500);
    assert_eq!(node.fingerprint(), Some(fp));
    assert_eq!(node.certificate(), Some(&cert[..]));
    let ek = reported_ek(&mut node);
    assert_eq!(&cert[2..2 + 1216], &ek[..]);
}

/// P-13: a certificate for another key is refused and the previous one stays,
/// in RAM and after a reboot.
#[test]
fn cert_install_for_another_key_keeps_the_previous_certificate() {
    let mut side = provisioned(13, 600);
    let cert = side.node.certificate().unwrap().to_vec();
    let mut other = Phone::from_seed(14);
    let foreign = other.issue_certificate(&[0x42; 1216], ISSUED_AT, NOT_AFTER);
    let mut msg = vec![0x02];
    msg.extend_from_slice(&foreign);
    let out = side.node.on_controller(&msg);
    assert_eq!(statuses(&out), vec![Status::Refused(FailureId::P13)]);
    assert_eq!(side.node.certificate(), Some(&cert[..]));
    // An invalid certificate for the right key is refused too.
    let mut broken = cert.clone();
    broken[6000] ^= 1;
    let mut msg = vec![0x02];
    msg.extend_from_slice(&broken);
    let out = side.node.on_controller(&msg);
    assert_eq!(statuses(&out), vec![Status::Refused(FailureId::P13)]);
    let node = reboot(side.node, 700);
    assert_eq!(node.certificate(), Some(&cert[..]));
}

#[test]
fn cert_install_before_key_report_is_refused() {
    let mut node = boot(medium(), 800);
    let mut phone = Phone::from_seed(15);
    let cert = phone.issue_certificate(&[0x42; 1216], ISSUED_AT, NOT_AFTER);
    let mut msg = vec![0x02];
    msg.extend_from_slice(&cert);
    let out = node.on_controller(&msg);
    assert_eq!(statuses(&out), vec![Status::Refused(FailureId::P13)]);
    assert_eq!(node.certificate(), None);
}

/// A second valid CERT_INSTALL for the node's own key replaces the first.
#[test]
fn a_new_valid_certificate_replaces_the_old_one() {
    let mut side = provisioned(16, 900);
    let old = side.node.certificate().unwrap().to_vec();
    let ek = reported_ek(&mut side.node);
    let new = side.phone.issue_certificate(&ek, ISSUED_AT + 1, NOT_AFTER);
    let mut msg = vec![0x02];
    msg.extend_from_slice(&new);
    assert!(statuses(&side.node.on_controller(&msg)).is_empty());
    assert_ne!(old, new);
    let node = reboot(side.node, 1000);
    assert_eq!(node.certificate(), Some(&new[..]));
}

/// §6.5, P-10: with the RNG startup test failed, no seed is generated.
#[test]
fn a_failed_rng_test_blocks_key_generation() {
    let mut config = NodeConfig::new(MESHTASTIC);
    config.rng_startup_test = |_| false;
    // Format with a working RNG first: a blank medium needs one (§8).
    let node = boot(medium(), 1100);
    let medium = node.into_medium().reboot();
    let (mut node, _) = N::boot(medium, SeqEntropy { next: 1200 }, config).unwrap();
    assert!(!node.rng_ok());
    assert_eq!(
        node.key_report().err(),
        Some(CoreError::Reject(FailureId::P10))
    );
}

/// The seed is committed before KEY_REPORT is released: a power loss at any
/// mutation of that commit releases nothing, and a key once reported is the
/// one reported after every later reboot.
#[test]
fn key_report_is_released_only_after_its_commit() {
    let probe = {
        let mut node = boot(medium(), 1300);
        let before = node.medium().mutations();
        node.key_report().unwrap();
        node.medium().mutations() - before
    };
    assert!(probe >= 3);
    for k in 0..probe {
        for torn in [false, true] {
            let mut node = boot(medium(), 1300);
            let at = node.medium().mutations() + k;
            node.medium_mut().fail_at(at, torn);
            assert!(node.key_report().is_err(), "k {k} torn {torn}");
            let mut node = reboot(node, 1400);
            let ek = reported_ek(&mut node);
            let mut node = reboot(node, 1500);
            assert_eq!(reported_ek(&mut node), ek, "k {k} torn {torn}");
        }
    }
}

/// No `Debug` output and no byte of the medium shows the seed. The seed is
/// one of the node's 32-byte draws of `SeqEntropy`; every candidate draw is
/// searched for.
#[test]
fn the_seed_is_not_visible_in_debug_output_or_on_the_medium() {
    let start = 1600u128;
    let mut side = provisioned(17, start);
    let mut debug = format!("{:?}", side.log);
    debug.push_str(&format!("{:?}", side.node.sessions()));
    let out = side.node.key_report().unwrap();
    debug.push_str(&format!("{out:?}"));
    let node = reboot(side.node, start + 500);
    debug.push_str(&format!("{:?}", node.sessions()));
    debug.push_str(&format!("{:?}", node.medium().op_log()));
    let dump = node.medium().dump();
    for n in start + 1..start + 200 {
        let draw = seq_draw32(n);
        assert!(!debug.contains(&format!("{draw:?}")), "draw {n} in Debug");
        assert!(
            !dump.windows(32).any(|w| w == draw),
            "draw {n} in the clear on the medium"
        );
    }
}

//! The tag table as a union over sessions (§7.4 step 3, plan unit
//! `m7-frame-for-nobody-costs-no-aead`) and random input into `on_carrier`
//! (R9: no panic on any input, nothing delivered, nothing written).
#![forbid(unsafe_code)]

mod node_support;

use cairn_core::node::InstallStatus;
use cairn_core::Role;
use node_support::*;

/// A node with three sessions: two Paired as I, one Pending as R.
fn busy_node() -> (N, Vec<N>) {
    let (mut node, _) = boot(medium(), 1);
    let mut peers = Vec::new();
    for r in 2..4u8 {
        let (mut peer, _) = boot(medium(), 100 * u128::from(r));
        let hello = node
            .install_session(seed(Role::I, 1, r), InstallStatus::Paired)
            .unwrap();
        peer.install_session(seed(Role::R, 1, r), InstallStatus::Pending)
            .unwrap();
        feed(&mut peer, &frames(&hello));
        // R7-C8: the capability exchange before the first user message.
        complete_exchange(&mut node, &mut peer, 0);
        peers.push(peer);
    }
    let (mut peer, _) = boot(medium(), 900);
    let hello = peer
        .install_session(seed(Role::I, 9, 1), InstallStatus::Paired)
        .unwrap();
    node.install_session(seed(Role::R, 9, 1), InstallStatus::Pending)
        .unwrap();
    drop(hello);
    peers.push(peer);
    (node, peers)
}

/// §7.4 step 3: a frame whose tag no session holds is rejected at the tag
/// table, with one lookup and zero AEAD trials, and writes nothing.
#[test]
fn a_frame_for_nobody_costs_no_aead_trial() {
    let (mut node, mut peers) = busy_node();
    let counts = counting(&mut node);
    let writes = node.medium().mutations();
    let mut rng = XorShift(0x5eed_0001);
    let mut reaching = 0u64;
    for _ in 0..2_000 {
        let len = 21 + rng.below(212) as usize;
        let mut frame = rng.bytes(len);
        frame[0] = 1 + rng.below(5) as u8;
        reaching += 1;
        assert!(node.on_carrier(&frame).is_empty());
    }
    assert_eq!(
        counts.borrow().trials,
        0,
        "a frame for nobody cost an AEAD trial"
    );
    assert_eq!(counts.borrow().lookups, reaching, "one lookup per frame");
    assert_eq!(node.medium().mutations(), writes);

    // A frame for one of the sessions costs at most four trials and is delivered.
    let sent = peers[1].send(&fp(1), b"for you").unwrap();
    let before = counts.borrow().trials;
    let got = feed(&mut node, &frames(&sent));
    assert_eq!(delivered(&got), vec![(fp(3), b"for you".to_vec())]);
    let trials = counts.borrow().trials - before;
    assert!((1..=4).contains(&trials), "{trials} trials");
}

/// Frames shorter than 21 bytes, longer than the carrier allows, or of an
/// unknown type never reach the tag table (§7.4 steps 1 and 2).
#[test]
fn malformed_frames_do_not_reach_the_tag_table() {
    let (mut node, _peers) = busy_node();
    let counts = counting(&mut node);
    for frame in [
        vec![],
        vec![1u8; 20],
        vec![0u8; 40],
        vec![6u8; 40],
        vec![1u8; 234],
    ] {
        assert!(node.on_carrier(&frame).is_empty());
    }
    assert_eq!(counts.borrow().lookups, 0);
    assert_eq!(counts.borrow().trials, 0);
}

/// R9: random bytes and bit-flipped genuine frames into `on_carrier` never
/// panic, deliver nothing and write nothing.
#[test]
fn random_bytes_into_on_carrier_never_panic() {
    let (mut node, mut peers) = busy_node();
    let mut genuine = Vec::new();
    for n in 0..8u8 {
        genuine.extend(frames(&peers[0].send(&fp(1), &[n; 9]).unwrap()));
    }
    let writes = node.medium().mutations();
    let mut rng = XorShift(0x5eed_0002);
    for round in 0..4_000u32 {
        let frame = if round % 4 == 0 {
            let mut frame = genuine[rng.below(genuine.len() as u64) as usize].clone();
            let at = rng.below(frame.len() as u64) as usize;
            frame[at] ^= 1 << rng.below(8);
            frame
        } else {
            let len = rng.below(300) as usize;
            let mut frame = rng.bytes(len);
            if len > 0 && round % 2 == 0 {
                frame[0] = 1 + rng.below(5) as u8;
            }
            frame
        };
        let out = node.on_carrier(&frame);
        assert!(delivered(&out).is_empty(), "round {round}");
    }
    assert_eq!(node.medium().mutations(), writes, "random input wrote");
    // The genuine frames are still good afterwards.
    let got = feed(&mut node, &genuine);
    assert_eq!(delivered(&got).len(), 8);
}

//! The node (plan Task 15 as amended by the rebuild plan's Q-1, Q-3, Q-5 and
//! Q-10): boot, session install, the tag union, sending and receiving through
//! `Node`, deletion, halted and capped sessions. Specification §6.4 "Session
//! status", §6.5, §7.3, §7.4, §7.6, §8 and §13 rows M-10, P-10, P-14, S-*.
#![forbid(unsafe_code)]

mod hot_bytes;
mod node_support;

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output, Status};
use cairn_core::{CoreError, FailureId, Role, MESHTASTIC};
use cairn_primitives::CheckedEntropy;
use cairn_store::keyring::decode_slot;
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, SessionStatus, Store, StoreError};
use node_support::*;

/// RESYNC frame type (§7.1 table of types: 0x05).
const RESYNC: u8 = 0x05;

/// The frozen `Node::boot` signature of plan Task 15.
type BootFn = fn(MemMedium, SeqEntropy, NodeConfig) -> Result<(N, Vec<Output>), CoreError>;

fn store_of(medium: MemMedium) -> Store<MemMedium> {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 77_000 });
    Store::boot(medium, &mut rng).unwrap().0
}

// ------------------------------------------------------------------ boot

/// §8 first boot: a blank medium is formatted and holds an empty table; the
/// next boot loads it and does not format again.
#[test]
fn first_boot_formats_a_blank_medium() {
    let (node, out) = boot(medium(), 1);
    assert!(rows(&node).is_empty());
    assert!(frames(&out).is_empty());
    assert!(node.rng_ok());
    let store = store_of(node.into_medium());
    assert!(store.table().entries.iter().all(Option::is_none));

    let (mut node, _) = boot(store.into_medium(), 2);
    node.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    let (node, _) = reboot(node, 3);
    assert_eq!(rows(&node), vec![(fp(2), SessionStatus::Paired)]);
}

/// §6.5: the startup test runs at every boot. A failure on a blank medium
/// blocks the format (a record is created only after the test passed); on a
/// formatted one it is shown, blocks key generation (a new session), and
/// messaging under existing keys continues.
#[test]
fn rng_startup_failure_blocks_key_generation_and_messaging_continues() {
    let mut failing = config();
    failing.rng_startup_test = |_| false;
    assert_eq!(
        N::boot(medium(), SeqEntropy { next: 1 }, failing).err(),
        Some(CoreError::Reject(FailureId::P10))
    );

    let (i, mut r) = pair();
    let medium = i.into_medium().reboot();
    let (mut i, out) = N::boot(medium, SeqEntropy { next: 5 }, failing).unwrap();
    assert!(!i.rng_ok());
    assert!(statuses(&out).contains(&(None, Status::RngError)));
    assert_eq!(
        i.install_session(seed(Role::I, 1, 3), InstallStatus::Paired)
            .err(),
        Some(CoreError::Reject(FailureId::P10))
    );
    feed(&mut r, &frames(&out));
    let sent = i.send(&fp(2), b"still works").unwrap();
    let got = feed(&mut r, &frames(&sent));
    assert_eq!(delivered(&got), vec![(fp(1), b"still works".to_vec())]);
}

/// §7.6 rule (a), R7-01 and Q-3: every Paired session is loaded at boot and
/// seals one boot RESYNC; the node releases them one at a time, the first
/// at boot and the rest by `tick`, no faster than one per gap.
#[test]
fn reboot_resumes_every_session_and_paces_one_boot_resync_each() {
    let (mut i, _) = boot(medium(), 1);
    let mut peers = Vec::new();
    for r in 2..5u8 {
        let (mut peer, _) = boot(medium(), 1_000 * u128::from(r));
        i.install_session(seed(Role::I, 1, r), InstallStatus::Paired)
            .unwrap();
        peer.install_session(seed(Role::R, 1, r), InstallStatus::Pending)
            .unwrap();
        peers.push(peer);
    }
    let (mut i, out) = reboot(i, 9);
    assert_eq!(rows(&i).len(), 3);
    let mut released = carriers(&out);
    assert_eq!(released.len(), 1, "boot releases one RESYNC");
    released.extend(carriers(&i.tick(10_000)));
    assert_eq!(released.len(), 2, "the first tick releases the next");
    assert!(carriers(&i.tick(10_000 + GAP_MS - 1)).is_empty());
    released.extend(carriers(&i.tick(10_000 + GAP_MS)));
    assert_eq!(released.len(), 3);
    assert!(carriers(&i.tick(10_000 + 10 * GAP_MS)).is_empty());

    let mut seen: Vec<_> = released.iter().map(|(peer, _)| *peer).collect();
    seen.sort();
    assert_eq!(seen, vec![fp(2), fp(3), fp(4)], "one per session");
    for (peer, frame) in &released {
        assert_eq!(frame[0], RESYNC);
        let node = &mut peers[usize::from(peer[0]) - 2];
        let got = node.on_carrier(frame);
        assert!(statuses(&got).contains(&(Some(fp(1)), Status::Paired)));
    }
    // Each session still works after the boot.
    for (index, peer) in peers.iter_mut().enumerate() {
        let r = u8::try_from(index).unwrap() + 2;
        let sent = i.send(&fp(r), &[r]).unwrap();
        assert_eq!(
            delivered(&feed(peer, &frames(&sent))),
            vec![(fp(1), vec![r])]
        );
    }
}

/// A held boot RESYNC goes out before the first message of its session
/// (§7.6 rule (a): "before any other frame").
#[test]
fn a_held_boot_resync_precedes_the_first_message() {
    let (mut i, _) = boot(medium(), 1);
    for r in 2..4u8 {
        i.install_session(seed(Role::I, 1, r), InstallStatus::Paired)
            .unwrap();
    }
    let (mut i, out) = reboot(i, 2);
    let first = carriers(&out);
    assert_eq!(first.len(), 1);
    let other = if first[0].0 == fp(2) { fp(3) } else { fp(2) };
    let sent = carriers(&i.send(&other, b"m").unwrap());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].1[0], RESYNC);
    assert_eq!(sent[1].1[0], 0x01);
    assert!(
        carriers(&i.tick(5_000)).is_empty(),
        "nothing is released twice"
    );
}

// ------------------------------------------------------ talking, Pending

/// Two nodes with sessions installed from one seed exchange messages both
/// ways over an in-memory hop.
#[test]
fn two_nodes_exchange_messages_both_ways() {
    let (mut i, mut r) = pair();
    for n in 0..40u8 {
        let sent = i.send(&fp(2), &[b'i', n]).unwrap();
        assert_eq!(
            delivered(&feed(&mut r, &frames(&sent))),
            vec![(fp(1), vec![b'i', n])]
        );
        let sent = r.send(&fp(1), &[b'r', n]).unwrap();
        assert_eq!(
            delivered(&feed(&mut i, &frames(&sent))),
            vec![(fp(2), vec![b'r', n])]
        );
    }
    // A replay delivers nothing.
    let sent = i.send(&fp(2), b"once").unwrap();
    assert_eq!(delivered(&feed(&mut r, &frames(&sent))).len(), 1);
    assert!(delivered(&feed(&mut r, &frames(&sent))).is_empty());
}

/// §6.4 "Session status", §7.3 step 1, §7.4 step 7, Q-5: R's Pending session
/// sends nothing, not even a boot RESYNC; I's hello promotes it; it is Paired
/// after a reboot.
#[test]
fn pending_sends_nothing_is_promoted_by_the_hello_and_stays_paired() {
    let (mut i, r, hello) = pair_pending();
    assert_eq!(hello.len(), 1);
    assert_eq!(hello[0][0], RESYNC, "the hello is a RESYNC (§6.4, §7.6 d)");

    let (mut r, out) = reboot(r, 5);
    assert!(frames(&out).is_empty(), "Pending seals no boot RESYNC");
    assert!(statuses(&out).contains(&(Some(fp(1)), Status::Pending)));
    assert!(frames(&r.tick(1)).is_empty());
    let writes = r.medium().mutations();
    assert_eq!(r.send(&fp(1), b"no"), Err(CoreError::Pending));
    assert_eq!(
        r.medium().mutations(),
        writes,
        "a refused send writes nothing"
    );
    assert_eq!(rows(&r), vec![(fp(1), SessionStatus::Pending)]);

    let out = feed(&mut r, &hello);
    assert!(statuses(&out).contains(&(Some(fp(1)), Status::Paired)));
    assert_eq!(rows(&r), vec![(fp(1), SessionStatus::Paired)]);
    let sent = r.send(&fp(1), b"hi").unwrap();
    assert_eq!(
        delivered(&feed(&mut i, &frames(&sent))),
        vec![(fp(2), b"hi".to_vec())]
    );

    let (r, out) = reboot(r, 6);
    assert_eq!(rows(&r), vec![(fp(1), SessionStatus::Paired)]);
    assert_eq!(
        frames(&out).len(),
        1,
        "a Paired session seals its boot RESYNC"
    );
}

/// Q-5: the core reports the promotion and the node commits the table. When
/// that table commit is lost, the session is Pending again after the reboot
/// and the next accepted frame promotes it again; nothing is delivered twice.
#[test]
fn promotion_is_idempotent_when_the_table_commit_is_lost() {
    // The hello is lost on air: I's first message is the first frame R accepts.
    let probe = {
        let (mut i, mut r, _hello) = pair_pending();
        let frame = frames(&i.send(&fp(2), b"first").unwrap());
        let before = r.medium().mutations();
        feed(&mut r, &frame);
        r.medium().mutations() - before
    };
    let mut table_lost = 0;
    for k in 0..probe {
        let (mut i, mut r, _hello) = pair_pending();
        let first = frames(&i.send(&fp(2), b"first").unwrap());
        let at = r.medium().mutations() + k;
        r.medium_mut().fail_at(at, false);
        let out = feed(&mut r, &first);
        let mut count = delivered(&out).len();
        let (mut r, _) = reboot(r, 50);
        count += delivered(&feed(&mut r, &first)).len();
        assert!(count <= 1, "k {k}: delivered twice");
        if delivered(&out).len() == 1 && rows(&r) == vec![(fp(1), SessionStatus::Pending)] {
            table_lost += 1;
        }
        let second = frames(&i.send(&fp(2), b"second").unwrap());
        let out = feed(&mut r, &second);
        assert_eq!(delivered(&out), vec![(fp(1), b"second".to_vec())], "k {k}");
        assert_eq!(rows(&r), vec![(fp(1), SessionStatus::Paired)], "k {k}");
        let (r, _) = reboot(r, 60);
        assert_eq!(rows(&r), vec![(fp(1), SessionStatus::Paired)], "k {k}");
    }
    assert!(
        table_lost > 0,
        "no run lost the table commit after the receipt"
    );
}

// ------------------------------------------------------------- deletion

/// §13 P-14: deleting a fingerprint the node does not store is refused and
/// changes nothing.
#[test]
fn deleting_an_unknown_peer_is_p14() {
    let (mut i, _r) = pair();
    let writes = i.medium().mutations();
    assert_eq!(
        i.delete_session(&fp(9)),
        Err(CoreError::Reject(FailureId::P14))
    );
    assert_eq!(i.medium().mutations(), writes);
    assert_eq!(rows(&i).len(), 1);
}

/// §8 Session deletion: the table no longer lists the session, its hot key
/// slots are destroyed, it is gone after a reboot, and its frames open nothing.
#[test]
fn delete_erases_the_session() {
    let (mut i, mut r) = pair();
    let sent = r.send(&fp(1), b"before").unwrap();
    i.delete_session(&fp(2)).unwrap();
    assert!(rows(&i).is_empty());
    assert_eq!(i.send(&fp(2), b"x"), Err(CoreError::UnknownPeer));
    assert!(delivered(&feed(&mut i, &frames(&sent))).is_empty());
    assert_eq!(
        i.delete_session(&fp(2)),
        Err(CoreError::Reject(FailureId::P14))
    );

    let (i, out) = reboot(i, 4);
    assert!(rows(&i).is_empty());
    assert!(frames(&out).is_empty());
    let medium = i.into_medium();
    for (_, bytes) in medium.key_slots().unwrap() {
        if let Some(slot) = decode_slot(&bytes) {
            assert_ne!(
                slot.record_id, 1,
                "a key of the deleted hot record survives"
            );
        }
    }
    let store = store_of(medium);
    assert_eq!(store.load_session(0).err(), Some(StoreError::NoSuchSession));
}

// ------------------------------------------------------ halted, capped

/// §10.3 Halted, §9.2 row Halted, Q-10: a halted session seals no boot
/// RESYNC, sends nothing and accepts nothing, and writes nothing.
#[test]
fn a_halted_session_sends_and_accepts_nothing() {
    let (i, mut r) = pair();
    let mut store = store_of(i.into_medium().reboot());
    let mut table = store.table().clone();
    let row = table.entries[0].unwrap();
    table.entries[0] = Some((row.0, SessionStatus::Halted));
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 88_000 });
    store.commit_table(&table, &mut rng).unwrap();
    let (mut i, out) = boot(store.into_medium(), 7);
    assert!(frames(&out).is_empty(), "halted seals no boot RESYNC");
    assert_eq!(rows(&i), vec![(fp(2), SessionStatus::Halted)]);

    let writes = i.medium().mutations();
    assert_eq!(i.send(&fp(2), b"x"), Err(CoreError::Halted));
    let sent = r.send(&fp(1), b"to a halted peer").unwrap();
    let out = feed(&mut i, &frames(&sent));
    assert!(out.is_empty(), "{out:?}");
    assert!(frames(&i.tick(1)).is_empty());
    assert_eq!(i.medium().mutations(), writes);
}

/// §7.6 send cap, R7-37 and Q-1: a capped `send` returns `Err(Capped)`, writes
/// nothing, and the node holds no copy: nothing is released later.
///
/// Adjusted for M3 under the owner's standing grant of 2026-11-22. The reason
/// is ruling G7 item 1 with G8 (decisions.md 2026-11-23, M3 item 6: "A capped
/// boot's `load` releases exactly one fresh frame, the flagged RESYNC at
/// A + cap"). The capped boot now seals that rule (e) RESYNC(240). The node
/// holds it and releases it, alone, by the boot or the first tick. M2's
/// `take_resync` refused with M-10 there, and the node's `WaitingForPeer`
/// output came from that refusal, so the boot no longer shows it; the capped
/// state is read from `Err(Capped)` below. Replacement units:
/// `m3-capped-boot-seals-nothing`, `m3-send-cap`,
/// `m3-capped-send-refused-without-state-change`. The assertions on the
/// message (refused, nothing written, no copy held, nothing released later)
/// are unchanged.
///
/// Adjusted for M7 under the same grant. Reason: §7.6 "Send cap" (a capped
/// sender "retransmits its most recent RESYNC byte-identically at the
/// carrier's pacing") with G7 item 3 and plan 4.2 line 994 (the pacing is the
/// node's), which the legacy `tick` did not do. What may come out later is
/// only that RESYNC, byte-identical, at `capped_resync_gap_ms`, with nothing
/// written; nothing else is released.
#[test]
fn a_capped_send_is_refused_and_the_node_holds_nothing() {
    let (i, _r) = pair();
    let mut store = store_of(i.into_medium().reboot());
    // Block 239 = A + 239 spent and lease 240: the next user block is the cap.
    let hot = hot_bytes::hot_with_spent_block(&hot_bytes::hot(&store), 239, 240);
    hot_bytes::put_hot(&mut store, &hot);
    let (mut i, out) = boot(store.into_medium(), 8);
    let mut announced = frames(&out);
    announced.extend(frames(&i.tick(1)));
    assert_eq!(announced.len(), 1, "G7 item 1: one rule (e) RESYNC");
    assert_eq!(announced[0][0], RESYNC, "the capped announcement");

    let writes = i.medium().mutations();
    for _ in 0..3 {
        assert_eq!(i.send(&fp(2), b"held by nobody"), Err(CoreError::Capped));
    }
    assert_eq!(i.medium().mutations(), writes, "a capped send wrote");
    let mut copies = 0;
    for t in [1, GAP_MS, 100 * GAP_MS, 101 * GAP_MS] {
        for output in i.tick(t) {
            let Output::Carrier { peer, frame } = output else {
                panic!("the node released something later: {output:?}");
            };
            assert_eq!(peer, fp(2));
            assert_eq!(frame, announced[0], "not the announced RESYNC");
            copies += 1;
        }
    }
    // One copy when the gap of 60 seconds passed, none before and none again
    // one second later.
    assert_eq!(copies, 1);
    assert_eq!(i.medium().mutations(), writes);
}

/// Plan Review Focus 1: an empty body and a body longer than the carrier
/// allows are refused before anything changes.
#[test]
fn empty_and_too_long_bodies_are_refused() {
    let (mut i, _r) = pair();
    let writes = i.medium().mutations();
    assert_eq!(i.send(&fp(2), b""), Err(CoreError::BodyEmpty));
    let long = vec![7u8; MESHTASTIC.max_frame];
    assert_eq!(i.send(&fp(2), &long), Err(CoreError::BodyTooLong));
    assert_eq!(i.send(&fp(9), b"x"), Err(CoreError::UnknownPeer));
    assert_eq!(i.medium().mutations(), writes);
}

/// An installed session is committed before `install_session` returns
/// (§6.4: R's Pending session is in the store before flight 4 leaves), and a
/// second session with the same peer is refused.
#[test]
fn install_commits_before_returning_and_refuses_a_duplicate_peer() {
    let (mut r, _) = boot(medium(), 1);
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    let medium = r.into_medium().reboot();
    let store = store_of(medium);
    assert_eq!(
        store.table().entries[0],
        Some((fp(1), SessionStatus::Pending))
    );
    assert!(store.load_session(0).is_ok());

    let (mut r, _) = boot(store.into_medium(), 2);
    let writes = r.medium().mutations();
    assert_eq!(
        r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
            .err(),
        Some(CoreError::Reject(FailureId::P12))
    );
    assert_eq!(r.medium().mutations(), writes);
}

/// The config constructor keeps the frozen fields.
#[test]
fn config_defaults() {
    let config = NodeConfig::new(MESHTASTIC);
    assert_eq!(config.profile, MESHTASTIC);
    assert!(!config.busy_mesh);
    assert!((config.rng_startup_test)(&[1, 2, 3]));
    let _: BootFn = Node::boot;
}

// Lint attributes only: this file is the verifier's test file, kept as written
// (stages/03_verify/output/experiments/m2_fix_review_tests.rs). No assertion is changed.
#![allow(clippy::needless_range_loop, clippy::manual_is_multiple_of)]
//! Independent verifier's tests for the M2 fix round (branch
//! `fix/m2-message-chain`, tip 858d37a). Not committed. Each test asserts what
//! the specification requires; a failing test is a finding in
//! `stages/03_verify/output/m2_fix_review.md`.
//!
//! Uses the fixer's fixture module `m2_support` for stores, sessions and the
//! spec-derived entries (read and found independent of the code under test).
#![forbid(unsafe_code)]

mod m2_support;

use std::collections::{BTreeMap, BTreeSet};

use cairn_core::chain::MAX_BLOCK;
use cairn_core::codec::decode_hot;
use cairn_core::{
    resync_entry, seal_frame, CoreError, Entry, EntryRef, FailureId, NoAudit, Plain, RecvChain,
    ResyncFields, ResyncSend, Skipped, MESHTASTIC,
};
use cairn_primitives::SecretBytes;
use m2_support::*;

fn frames_from(i: &mut cairn_core::Session, si: &mut St, n: usize) -> Vec<Vec<u8>> {
    (0..n)
        .map(|k| send(i, si, &[(k % 251) as u8, (k / 251) as u8, 0xa5]).unwrap())
        .collect()
}

fn body(k: usize) -> Vec<u8> {
    vec![(k % 251) as u8, (k / 251) as u8, 0xa5]
}

// ---------------------------------------------------------------- boundaries

/// §12 Meshtastic largest frame 233: a frame of exactly 233 bytes is sent and
/// accepted; a body one byte longer is refused before anything changes.
#[test]
fn v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let most = MESHTASTIC.max_frame - 21;
    let writes = si.medium().mutations();
    assert_eq!(
        send(&mut i, &mut si, &vec![7u8; most + 1]),
        Err(CoreError::BodyTooLong)
    );
    assert_eq!(si.medium().mutations(), writes);
    let frame = send(&mut i, &mut si, &vec![7u8; most]).unwrap();
    assert_eq!(frame.len(), MESHTASTIC.max_frame);
    assert_eq!(&frame[1..5], &tag_of(0, 0), "the refusal used no entry");
    assert_eq!(
        recv_counted(&mut r, &mut sr, &frame),
        (Ok(Some(vec![7u8; most])), 1, 1)
    );
    // One byte over, same held tag (the next entry's): no lookup.
    let mut over = send(&mut i, &mut si, &vec![7u8; most]).unwrap();
    over.push(0);
    assert_eq!(recv_counted(&mut r, &mut sr, &over), (Ok(None), 0, 0));
}

/// §7.5 skipped keys: the first and the last entry of a block both open as
/// skipped keys, once each, also across a reload.
#[test]
fn v02_first_and_last_entry_of_a_block_open_as_skipped_keys_once() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let frames = frames_from(&mut i, &mut si, 33);
    assert_eq!(recv(&mut r, &mut sr, &frames[32]).unwrap(), Some(body(32)));
    assert_eq!(recv(&mut r, &mut sr, &frames[0]).unwrap(), Some(body(0)));
    assert_eq!(recv(&mut r, &mut sr, &frames[0]).unwrap(), None);
    drop(r);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    assert_eq!(recv(&mut r, &mut sr, &frames[0]).unwrap(), None);
    assert_eq!(recv(&mut r, &mut sr, &frames[31]).unwrap(), Some(body(31)));
    assert_eq!(recv(&mut r, &mut sr, &frames[31]).unwrap(), None);
    assert_eq!(recv(&mut r, &mut sr, &frames[32]).unwrap(), None);
}

/// §7.5: at most 64 skipped entries; the 65th erases the lowest counter. With
/// 32 + 31 + 31 unused entries passing through, the 30 lowest counters (block
/// 0, indexes 0..29) are gone and exactly the other 64 open, once each.
#[test]
fn v03_skipped_window_keeps_exactly_64_and_evicts_the_lowest_counters() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let frames = frames_from(&mut i, &mut si, 98);
    for n in [32usize, 64] {
        assert_eq!(recv(&mut r, &mut sr, &frames[n]).unwrap(), Some(body(n)));
    }
    // 32 + 31 = 63 skipped: nothing evicted yet, frame 0 still opens.
    assert_eq!(decode_hot(&hot(&sr)).unwrap().skipped.len(), 63);
    assert_eq!(recv(&mut r, &mut sr, &frames[96]).unwrap(), Some(body(96)));
    // 63 + 31 = 94 passed through; 64 kept.
    assert_eq!(decode_hot(&hot(&sr)).unwrap().skipped.len(), 64);
    drop(r);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    let mut delivered = BTreeSet::new();
    for round in 0..2 {
        for n in 0..96usize {
            if let Some(got) = recv(&mut r, &mut sr, &frames[n]).unwrap() {
                assert_eq!(got, body(n));
                assert!(
                    delivered.insert(n),
                    "frame {n} delivered twice (round {round})"
                );
            }
        }
    }
    let expect: BTreeSet<usize> = (30..96).filter(|n| *n != 32 && *n != 64).collect();
    assert_eq!(delivered, expect);
}

/// §7.6 send cap with A above zero: `j >= A + 240` is refused, `A + 239` is not;
/// an acknowledgement for another epoch does not raise A.
#[test]
fn v04_cap_boundary_follows_the_acknowledged_block() {
    let mut control = ResyncSend::new();
    assert!(control.may_enter(239, false) && !control.may_enter(240, false));
    control.on_peer_ack(1, 50, 0);
    assert!(!control.may_enter(240, false), "ack for another epoch");
    control.on_peer_ack(0, 5, 0);
    assert!(control.may_enter(244, false) && !control.may_enter(245, false));
    control.on_peer_ack(0, 3, 0);
    assert!(!control.may_enter(245, false), "A never goes down");
}

/// §7.2 `j < 2^19`: the receive chain reaches the last block through the
/// look-ahead and through a jump, holds no look-ahead there, and never panics.
#[test]
fn v05_receive_chain_at_the_last_block() {
    let last = MAX_BLOCK - 1;
    let mut skipped = Skipped::new();
    let mut chain = RecvChain::restored(
        0,
        last - 1,
        Vec::new(),
        Vec::new(),
        SecretBytes::new([9; 32]),
    )
    .unwrap();
    assert_eq!(chain.tags().len(), 32, "look-ahead block is the last block");
    chain
        .take(
            EntryRef {
                ahead: 1,
                index: 31,
            },
            &mut skipped,
        )
        .unwrap();
    assert_eq!(chain.current_block(), last);
    assert_eq!(chain.tags().len(), 31);
    assert!(chain.tags().iter().all(|(_, at)| at.ahead == 0));
    assert_eq!(
        chain.jump_to(MAX_BLOCK, &mut skipped).err(),
        Some(CoreError::Reject(FailureId::M07))
    );
    let mut chain = RecvChain::restored(
        0,
        last - 256,
        Vec::new(),
        Vec::new(),
        SecretBytes::new([9; 32]),
    )
    .unwrap();
    chain.jump_to(last, &mut skipped).unwrap();
    assert_eq!((chain.current_block(), chain.tags().len()), (last, 32));
    for index in 0..32 {
        chain
            .take(EntryRef { ahead: 0, index }, &mut skipped)
            .unwrap();
    }
    assert!(chain.tags().is_empty());
}

// ------------------------------------------------------------ power loss, R5

/// R5 on the receive paths the fix round added or rebuilt: a frame that moves
/// b, frames under skipped keys, an M-05 and an M-06 drop. A store mutation
/// fails at every point of the sequence (clean and torn). After an error the
/// node either reboots or carries on in RAM. No body is delivered twice, at any
/// point, including after a final reboot and two replays of everything.
#[test]
fn v06_receive_power_loss_never_delivers_a_body_twice() {
    // Probe: how many store mutations the whole sequence makes.
    let run = |fail: Option<(u64, bool)>, reboot_on_error: bool| -> (u64, BTreeMap<usize, u32>) {
        let (mut rng, mut si, mut i, mut sr, mut r) = pair();
        let frames = frames_from(&mut i, &mut si, 100);
        let m05 = seal_frame(
            Entry::from_bytes(&spec_entry(0, 9), false),
            &Plain::Resync(ResyncFields {
                epoch: 0,
                block: 1,
                ack_epoch: 0,
                ack_block: 0,
                capped: false,
            }),
        )
        .unwrap();
        let m06 = data_under(&spec_entry(1, 7), b"");
        // usize::MAX - 1 and - 2 stand for the two forged frames.
        let order: [usize; 14] = [
            3,
            usize::MAX - 1,
            32,
            5,
            0,
            9,
            31,
            usize::MAX - 2,
            39,
            64,
            40,
            63,
            96,
            34,
        ];
        let start = sr.medium().mutations();
        if let Some((k, torn)) = fail {
            sr.medium_mut().fail_at(start + k, torn);
        }
        let mut seen: BTreeMap<usize, u32> = BTreeMap::new();
        let mut step = |r: &mut cairn_core::Session, sr: &mut St, n: usize| -> bool {
            let frame = match n {
                x if x == usize::MAX - 1 => &m05,
                x if x == usize::MAX - 2 => &m06,
                x => &frames[x],
            };
            match recv(r, sr, frame) {
                Ok(Some(got)) => {
                    assert_eq!(got, body(n), "wrong body for frame {n}");
                    *seen.entry(n).or_default() += 1;
                    true
                }
                Ok(None) => true,
                Err(CoreError::Reject(FailureId::M05)) => true,
                Err(_) => false,
            }
        };
        for n in order {
            if !step(&mut r, &mut sr, n) {
                if reboot_on_error {
                    drop(r);
                    sr = reboot(sr, &mut rng);
                    r = reload(&sr);
                }
                // The carrier delivers the same frame again.
                step(&mut r, &mut sr, n);
            }
        }
        let used = sr.medium().mutations() - start;
        for _ in 0..2 {
            drop(r);
            sr = reboot(sr, &mut rng);
            r = reload(&sr);
            for n in 0..100usize {
                step(&mut r, &mut sr, n);
            }
            step(&mut r, &mut sr, usize::MAX - 1);
            step(&mut r, &mut sr, usize::MAX - 2);
        }
        (used, seen)
    };
    let (total, clean) = run(None, true);
    assert!(clean.values().all(|count| *count == 1));
    // Entries (0,9) and (1,7) were consumed by the forged frames.
    assert!(!clean.contains_key(&9) && !clean.contains_key(&39));
    for k in 0..total {
        for torn in [false, true] {
            for reboot_on_error in [true, false] {
                let (_, seen) = run(Some((k, torn)), reboot_on_error);
                for (n, count) in &seen {
                    assert!(
                        *count <= 1,
                        "k {k} torn {torn} reboot {reboot_on_error}: frame {n} delivered {count} times"
                    );
                }
            }
        }
    }
}

/// R5 on the send path with the lease written before every block: whichever
/// store mutation fails around a block boundary, and whether the node reboots
/// or carries on, no two released frames share a tag (an entry).
#[test]
fn v07_send_power_loss_around_block_boundaries_never_reuses_an_entry() {
    for warm in [30usize, 31, 32, 33, 63, 64] {
        // Mutations made by the three sends after the warm-up.
        let total = {
            let (_rng, mut si, mut i, _sr, _r) = pair();
            frames_from(&mut i, &mut si, warm);
            let start = si.medium().mutations();
            frames_from(&mut i, &mut si, 3);
            si.medium().mutations() - start
        };
        for k in 0..total {
            for torn in [false, true] {
                for reboot_on_error in [true, false] {
                    let (mut rng, mut si, mut i, _sr, _r) = pair();
                    let mut tags: Vec<[u8; 4]> = frames_from(&mut i, &mut si, warm)
                        .iter()
                        .map(|frame| frame[1..5].try_into().unwrap())
                        .collect();
                    let start = si.medium().mutations();
                    si.medium_mut().fail_at(start + k, torn);
                    let mut errors: Vec<(usize, CoreError)> = Vec::new();
                    for round in 0..70 {
                        match send(&mut i, &mut si, b"x") {
                            Ok(frame) => tags.push(frame[1..5].try_into().unwrap()),
                            Err(error) if reboot_on_error => {
                                errors.push((round, error));
                                drop(i);
                                si = reboot(si, &mut rng);
                                i = reload(&si);
                            }
                            Err(error) => errors.push((round, error)),
                        }
                        if round == 40 {
                            drop(i);
                            si = reboot(si, &mut rng);
                            i = reload(&si);
                        }
                    }
                    let distinct: BTreeSet<[u8; 4]> = tags.iter().copied().collect();
                    assert_eq!(
                        distinct.len(),
                        tags.len(),
                        "warm {warm} k {k} torn {torn} reboot {reboot_on_error}: a tag was released twice"
                    );
                    // The test medium stays failed until it is rebooted, so
                    // only the rebooting variant must keep releasing frames.
                    assert!(
                        !reboot_on_error || tags.len() >= warm + 60,
                        "warm {warm} k {k} torn {torn} reboot {reboot_on_error}: only {} of 70 sends released a frame; errors {errors:?}",
                        tags.len() - warm
                    );
                }
            }
        }
    }
}

// --------------------------------------------------- the four trials of §7.4

/// §7.4 step 4: resync entries come after message entries in table order and
/// share the four trials. Three message entries under the tag of the genuine
/// RESYNC leave one trial, which opens it; four leave none, so the RESYNC is
/// M-04: counted, nothing written, and still good afterwards.
#[test]
fn v08_message_and_resync_candidates_share_four_trials() {
    let rsk: [u8; 32] = expand(&SECRET, b"cairn/v1/resync/i2r");
    let tag = resync_entry(&SecretBytes::new(rsk), 1).tag();
    let row = |n: u8| {
        let mut entry = [n; 48];
        entry[44..48].copy_from_slice(&tag);
        (0u32, 5000 + u32::from(n), entry)
    };
    for colliding in [3u8, 4] {
        let (mut rng, mut si, mut i, mut sr, r) = pair();
        drop(r);
        let rows: Vec<_> = (1..=colliding).map(row).collect();
        let crafted = with_skipped(hot(&sr), &rows);
        put_hot(&mut sr, &crafted);
        let mut sr = reboot(sr, &mut rng);
        let mut r = reload(&sr);
        let resync = i
            .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
            .unwrap()
            .expect("a quiet block start announces block 1");
        assert_eq!((resync[0], &resync[1..5]), (0x05, &tag[..]));
        let writes = sr.medium().mutations();
        let (out, lookups, trials) = recv_counted(&mut r, &mut sr, &resync);
        assert_eq!(
            (out, lookups, trials),
            (Ok(None), 1, 4),
            "{colliding} collisions"
        );
        let accepted = sr.medium().mutations() > writes;
        assert_eq!(accepted, colliding == 3, "{colliding} collisions");
        assert_eq!(
            r.diagnostics().aead_failures,
            u32::from(colliding == 4),
            "{colliding} collisions"
        );
        assert_eq!(
            decode_hot(&hot(&sr)).unwrap().skipped.len(),
            usize::from(colliding)
        );
    }
}

// ------------------------------------------------- new behaviour of the fix

/// §7.6 Send cap: "Let A be the largest `ack_block` received from the peer";
/// §8: the hot record holds "resync state". With the cap now applied to user
/// frames (M2-F3) and A kept in RAM only, a sender that the peer has
/// acknowledged far past block 240 must still be able to send after a reboot.
#[test]
#[ignore = "M2R-1: resync rebuild (rulings R7-06, R7-02)"]
fn v09_a_sender_past_block_240_can_still_send_after_a_reboot() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let mut sent = 0usize;
    // 244 blocks, the receiver accepting the first frame of each block and
    // reporting its position whenever §7.6 rule (c) says so.
    while sent < 244 * 32 + 3 {
        let frame = send(&mut i, &mut si, b"m").unwrap_or_else(|error| {
            panic!(
                "send {sent} (block {}) failed before the reboot: {error:?}",
                sent / 32
            )
        });
        if sent % 32 == 0 {
            assert_eq!(recv(&mut r, &mut sr, &frame).unwrap(), Some(b"m".to_vec()));
            if let Some(report) = r
                .take_resync::<_, SeqEntropy>(&mut sr, &mut NoAudit)
                .unwrap()
            {
                assert_eq!(recv(&mut i, &mut si, &report), Ok(None));
            }
        }
        sent += 1;
    }
    drop(i);
    let mut si = reboot(si, &mut rng);
    let mut i = reload(&si);
    let boot_resync = i.take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit);
    let after = send(&mut i, &mut si, b"after boot");
    // What the peer would send unprompted to lift the cap.
    let peer = r.take_resync::<_, SeqEntropy>(&mut sr, &mut NoAudit);
    assert!(
        boot_resync.is_ok() && after.is_ok(),
        "after a reboot at block 244 with A acknowledged before it: boot RESYNC {:?}, send {:?}, peer's unprompted RESYNC {:?}",
        boot_resync.as_ref().map(|frame| frame.as_ref().map(Vec::len)),
        after.as_ref().map(Vec::len),
        peer.as_ref().map(|frame| frame.as_ref().map(Vec::len)),
    );
}

/// §7.5 jump cap, §7.6 "Tags are kept in RAM": an unauthenticated RESYNC-type
/// frame costs no hashing. `Session::expands` does not count the resync
/// window's derivations, so this is measured by time instead: 2,000 unknown
/// RESYNC-type frames against 2,000 unknown DATA-type frames.
#[test]
#[ignore = "M2R-2 / M3-F10: resync rebuild"]
fn v10_an_unknown_resync_type_frame_costs_about_what_an_unknown_data_frame_costs() {
    let (_rng, _si, _i, mut sr, mut r) = pair();
    let mut cost = |ty: u8| {
        let mut frame = vec![0xeeu8; 30];
        frame[0] = ty;
        let start = std::time::Instant::now();
        for n in 0..2000u32 {
            frame[5..9].copy_from_slice(&n.to_be_bytes());
            assert_eq!(recv(&mut r, &mut sr, &frame), Ok(None));
        }
        start.elapsed()
    };
    let data = cost(0x01);
    let resync = cost(0x05);
    assert!(
        resync < data * 20,
        "2000 unknown DATA frames {data:?}; 2000 unknown RESYNC-type frames {resync:?}"
    );
}

/// §7.4 steps 3 to 5, §13 M-05 "Key source does not fit type: Drop; entry
/// erased", the half the fixer lists as open: a DATA-type frame that opens
/// under a held resync entry is authentic. It costs one trial, is dropped, and
/// consumes the resync entry, so the genuine RESYNC for that block finds no tag.
#[test]
#[ignore = "M2-F7 other half (M-05): resync rebuild (rulings R7-06, R7-02)"]
fn v11_a_message_type_under_a_resync_entry_is_m05_and_consumes_the_entry() {
    let rsk: [u8; 32] = expand(&SECRET, b"cairn/v1/resync/i2r");
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let forged = seal_frame(
        resync_entry(&SecretBytes::new(rsk), 1),
        &Plain::Data {
            body: b"x".to_vec(),
        },
    )
    .unwrap();
    let (out, lookups, trials) = recv_counted(&mut r, &mut sr, &forged);
    let genuine = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("a quiet block start announces block 1");
    assert_eq!(&genuine[1..5], &forged[1..5], "same resync entry");
    let writes = sr.medium().mutations();
    let _ = recv(&mut r, &mut sr, &genuine);
    let accepted_afterwards = sr.medium().mutations() > writes;
    assert_eq!(
        (out, lookups, trials, accepted_afterwards),
        (Err(CoreError::Reject(FailureId::M05)), 1, 1, false)
    );
}

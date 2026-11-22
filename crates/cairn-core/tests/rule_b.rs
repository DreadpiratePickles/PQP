//! §7.6 "When to send" rule (b), and the heal it drives with rule (g).
//!
//! Rule (b): "At the start of a block, when no authenticated frame has been
//! received from the peer since the previous block began" send a RESYNC.
//! Rulings G1 (revision7_rulings.md Part 3): "heard", for rule (b), is
//! "false at boot and at each block entry, true when a frame other than a
//! reopened kept RESYNC is accepted".
//!
//! Block arithmetic these tests pin. Rule (b) is evaluated at the start of
//! block k + 2, before its first entry is used. "The previous block" is
//! k + 1, and "since it began" means since block k + 1 was entered: the
//! commit of its lease, which comes with the first frame sealed in it (or the
//! RESYNC that announces it). So:
//! - a frame heard while the sender was in block k + 1 suppresses rule (b) at
//!   k + 2;
//! - a frame heard in block k, or after the last entry of block k was used but
//!   before block k + 1 was entered, does not: the RESYNC is due at k + 2;
//! - a frame heard in block k suppresses rule (b) at k + 1.
//!
//! "The start of a block" is every position whose next entry is entry 0 of a
//! block (§7.6 "At the start of a block (i = 0)"): also the position after the
//! 32nd entry of a block has been used, not only a block skipped to.
#![forbid(unsafe_code)]

mod m2_support;
mod node_support;

use std::collections::BTreeSet;

use cairn_core::{resync_entry, NoAudit, Session};
use cairn_primitives::SecretBytes;
use m2_support::{expand, pair, recv, send, tag_of, SeqEntropy, St, SECRET};

/// Entries per block (§7.2: `entry(j, i)` for i = 0..31).
const BLOCK: usize = 32;

/// The tag `resync_entry(j)` of the i2r chain of epoch 0 (§7.6, §9.1 line 717).
fn i2r_resync_tag(j: u32) -> [u8; 4] {
    let rsk: [u8; 32] = expand(&SECRET, b"cairn/v1/resync/i2r");
    resync_entry(&SecretBytes::new(rsk), j).tag()
}

/// What the node does for one user message (`Node::send`): the RESYNC the
/// rules call for, then the message. Returns `(resync, message)`.
fn node_like_send(i: &mut Session, si: &mut St, body: &[u8]) -> (Option<Vec<u8>>, Vec<u8>) {
    let resync = i
        .take_resync::<_, SeqEntropy>(si, &mut NoAudit)
        .expect("take_resync");
    let message = send(i, si, body).expect("send");
    (resync, message)
}

/// I is in block 1 (announced by its first RESYNC), entry 0 not yet used.
/// R is untouched at (0, 0), so its DATA frames open at I (§7.5 look-ahead).
fn start() -> (St, Session, St, Session) {
    let (_rng, mut si, mut i, sr, r) = pair();
    let first = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("the chain's first RESYNC announces block 1");
    assert_eq!(&first[1..5], &i2r_resync_tag(1)[..]);
    (si, i, sr, r)
}

/// Fill the rest of the block I is in with `n` sends; no RESYNC may come.
fn fill(i: &mut Session, si: &mut St, n: usize, label: &str) {
    for k in 0..n {
        let (resync, _) = node_like_send(i, si, b"i");
        assert!(resync.is_none(), "{label}: send {k} carried a RESYNC");
    }
}

/// The frame announcing block `j`, and I's next message is entry (j, 0).
fn assert_announces(resync: Option<Vec<u8>>, message: &[u8], j: u32, label: &str) {
    let resync = resync.unwrap_or_else(|| panic!("{label}: no RESYNC at the start of block {j}"));
    assert_eq!(resync[0], 0x05, "{label}: RESYNC type");
    assert_eq!(
        &resync[1..5],
        &i2r_resync_tag(j)[..],
        "{label}: announces {j}"
    );
    assert_eq!(
        &message[1..5],
        &tag_of(j, 0)[..],
        "{label}: next is ({j}, 0)"
    );
}

/// k = 1: I hears R while in block 1, then nothing during block 2. At the
/// start of block 2 no RESYNC (heard since block 1 began); at the start of
/// block 3 a RESYNC announcing block 3, and the next DATA is entry (3, 0).
#[test]
fn heard_in_block_k_silent_in_k_plus_1_resync_at_k_plus_2() {
    let (mut si, mut i, mut sr, mut r) = start();
    // Block 1 (k): first entry, then R's frame is heard, then the rest.
    let (resync, _) = node_like_send(&mut i, &mut si, b"i");
    assert!(
        resync.is_none(),
        "the announced block 1 needs no second RESYNC"
    );
    let from_r = send(&mut r, &mut sr, b"r").unwrap();
    assert_eq!(recv(&mut i, &mut si, &from_r).unwrap(), Some(b"r".to_vec()));
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 1");
    // Start of block 2 (k + 1): heard since block 1 began, so no rule (b).
    let (resync, message) = node_like_send(&mut i, &mut si, b"i");
    assert!(
        resync.is_none(),
        "heard in block 1: no RESYNC at the start of block 2"
    );
    assert_eq!(&message[1..5], &tag_of(2, 0)[..]);
    // Block 2: nothing heard.
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 2");
    // Start of block 3 (k + 2): nothing heard since block 2 began.
    let (resync, message) = node_like_send(&mut i, &mut si, b"i");
    assert_announces(resync, &message, 3, "silent block 2");
}

/// Control: a frame heard while I is in block k + 1 = 2 suppresses rule (b)
/// at the start of block 3.
#[test]
fn heard_in_block_k_plus_1_no_resync_at_k_plus_2() {
    let (mut si, mut i, mut sr, mut r) = start();
    fill(&mut i, &mut si, BLOCK, "block 1");
    let (resync, _) = node_like_send(&mut i, &mut si, b"i");
    assert!(resync.is_none());
    let from_r = send(&mut r, &mut sr, b"r").unwrap();
    assert_eq!(recv(&mut i, &mut si, &from_r).unwrap(), Some(b"r".to_vec()));
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 2");
    let (resync, message) = node_like_send(&mut i, &mut si, b"i");
    assert!(
        resync.is_none(),
        "heard in block 2: no RESYNC at the start of block 3"
    );
    assert_eq!(&message[1..5], &tag_of(3, 0)[..]);
}

/// A frame heard after the last entry of block 1 was used and before block 2
/// was entered lies before "the previous block began" at the start of block
/// 3: the RESYNC is due there.
#[test]
fn heard_between_blocks_k_and_k_plus_1_still_resync_at_k_plus_2() {
    let (mut si, mut i, mut sr, mut r) = start();
    fill(&mut i, &mut si, BLOCK, "block 1");
    let from_r = send(&mut r, &mut sr, b"r").unwrap();
    assert_eq!(recv(&mut i, &mut si, &from_r).unwrap(), Some(b"r".to_vec()));
    // Start of block 2: heard since block 1 began.
    let (resync, _) = node_like_send(&mut i, &mut si, b"i");
    assert!(
        resync.is_none(),
        "heard during block 1's span: no RESYNC at block 2"
    );
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 2");
    let (resync, message) = node_like_send(&mut i, &mut si, b"i");
    assert_announces(resync, &message, 3, "heard only before block 2 was entered");
}

/// G1: a reopened kept RESYNC is not "heard". R's RESYNC is accepted in
/// block 1 (heard); its byte-identical retransmission during block 2 is not,
/// so the RESYNC is due at the start of block 3.
#[test]
fn a_reopened_kept_resync_is_not_heard() {
    let (mut si, mut i, mut sr, mut r) = start();
    let (resync, _) = node_like_send(&mut i, &mut si, b"i");
    assert!(resync.is_none());
    let from_r = r
        .take_resync::<_, SeqEntropy>(&mut sr, &mut NoAudit)
        .unwrap()
        .expect("R's first RESYNC");
    assert_eq!(recv(&mut i, &mut si, &from_r), Ok(None));
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 1");
    let (resync, _) = node_like_send(&mut i, &mut si, b"i");
    assert!(resync.is_none(), "R's RESYNC was heard in block 1");
    // The kept entry opens again and changes nothing (§7.6 receiver window).
    assert_eq!(recv(&mut i, &mut si, &from_r), Ok(None));
    fill(&mut i, &mut si, BLOCK - 1, "rest of block 2");
    let (resync, message) = node_like_send(&mut i, &mut si, b"i");
    assert_announces(
        resync,
        &message,
        3,
        "only a reopened kept RESYNC in block 2",
    );
}

/// Ruling G3: "Sealing a RESYNC for block j commits, in one commit and before
/// the frame is handed to the carrier: `send_lease = j + 1`". §7.6: "Each
/// resync entry is therefore used for at most one plaintext." A boot RESYNC
/// followed by a second power loss before any message must leave the lease
/// past its block, so the next boot announces the next block under a new
/// resync entry, never the same entry again (whose plaintext could differ:
/// its acknowledgement fields follow what was received in between).
#[test]
fn a_boot_resync_leaves_the_lease_past_its_block() {
    let (mut rng, mut si, mut i, _sr, _r) = pair();
    let first = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("block 1");
    assert_eq!(&first[1..5], &i2r_resync_tag(1)[..]);
    fill(&mut i, &mut si, 5, "block 1");
    drop(i);
    // Boot 1: the lease is 2, so the boot RESYNC announces block 2.
    let mut si = m2_support::reboot(si, &mut rng);
    let mut i = m2_support::reload(&si);
    let boot1 = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("boot RESYNC");
    assert_eq!(&boot1[1..5], &i2r_resync_tag(2)[..], "boot 1 announces 2");
    drop(i);
    // Boot 2, nothing sent since: block 3, a fresh resync entry.
    let mut si = m2_support::reboot(si, &mut rng);
    let mut i = m2_support::reload(&si);
    let boot2 = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("boot RESYNC");
    assert_eq!(
        &boot2[1..5],
        &i2r_resync_tag(3)[..],
        "boot 2 announces 3, not resync_entry(2) again"
    );
    let message = send(&mut i, &mut si, b"after").unwrap();
    assert_eq!(&message[1..5], &tag_of(3, 0)[..]);
}

// ------------------------------------------------------------- node level

/// Bound on the R messages I can fail to deliver after R's lost boot RESYNCs,
/// with one message per side per round, I first, and no loss.
///
/// - Rule (b) at I: I last heard R in some block k of I's chain. I sends at
///   most the rest of block k (at most 32 frames) and all of block k + 1 (32
///   frames) before the start of block k + 2, where rule (b) seals a RESYNC
///   carrying I's b for R's chain: at most 64 rounds after the reboot, the
///   RESYNC goes out in round 65 at the latest.
/// - Rule (g) at R: that RESYNC reports `ack_block` below R's sending block
///   minus 1, so R seals a RESYNC "at the next block start": at most 32 more
///   R messages (R's rest of its block), the RESYNC preceding the first
///   message of the next block, which lies inside I's resync window (§7.6
///   claim (1)) and moves I's b there.
///
/// So R's messages 1 to at most 96 after the reboot may be lost, and every R
/// message from round 97 on is delivered. About two blocks per side.
const HEAL_ROUNDS: usize = 2 * BLOCK + BLOCK;

/// Everything both sides sealed and delivered.
#[derive(Default)]
struct Log {
    sealed_by_i: Vec<Vec<u8>>,
    sealed_by_r: Vec<Vec<u8>>,
    got_at_i: Vec<Vec<u8>>,
    got_at_r: Vec<Vec<u8>>,
}

/// One round: I sends `i<n>` and R receives every frame I output, then R
/// sends `r<n>` and I receives every frame R output. `true` when I
/// delivered `r<n>`.
fn round(i: &mut node_support::N, r: &mut node_support::N, n: usize, log: &mut Log) -> bool {
    use node_support::{delivered, fp, frames};
    let body_i = format!("i{n}").into_bytes();
    let out = i.send(&fp(2), &body_i).expect("I sends");
    for frame in frames(&out) {
        log.sealed_by_i.push(frame.clone());
        for (_, body) in delivered(&r.on_carrier(&frame)) {
            log.got_at_r.push(body);
        }
    }
    let body_r = format!("r{n}").into_bytes();
    let out = r.send(&fp(1), &body_r).expect("R sends");
    let mut now = Vec::new();
    for frame in frames(&out) {
        log.sealed_by_r.push(frame.clone());
        for (_, body) in delivered(&i.on_carrier(&frame)) {
            now.push(body);
        }
    }
    let ok = now.contains(&body_r);
    log.got_at_i.extend(now);
    ok
}

/// R reboots twice without sending in between and both boot RESYNCs are
/// dropped (§7.6 rule (a)). One reboot alone leaves R's next frames in block
/// b + 1, inside I's look-ahead (§7.5); two put them at b + 2, beyond it,
/// where only a RESYNC lets I recognise them (the acceptance harness reached
/// the same state through a reboot and loss, seed 5048). Then both sides keep
/// talking with no loss: within `HEAL_ROUNDS` I delivers R's messages again,
/// and from then on every one; no frame of either side is sealed twice and no
/// body is delivered twice.
#[test]
fn a_lost_boot_resync_heals_through_rules_b_and_g() {
    let (mut i, mut r) = node_support::pair();
    let mut log = Log::default();
    // 40 rounds before the reboot: both sides mid-block, I at b = 1 for R.
    for n in 0..40 {
        assert!(
            round(&mut i, &mut r, n, &mut log),
            "round {n} before the reboot"
        );
    }
    // Two reboots; each boot RESYNC is sealed and dropped on the air.
    for start in [5_000u128, 6_000] {
        let (rebooted, out) = node_support::reboot(r, start);
        r = rebooted;
        let boot_frames = node_support::frames(&out);
        assert_eq!(boot_frames.len(), 1, "one boot RESYNC (rule (a))");
        log.sealed_by_r.extend(boot_frames);
    }
    // Both keep talking, no loss.
    let mut first_delivered: Option<usize> = None;
    let total = HEAL_ROUNDS + 64;
    for k in 1..=total {
        let ok = round(&mut i, &mut r, 1_000 + k, &mut log);
        match (first_delivered, ok) {
            (None, true) => first_delivered = Some(k),
            (Some(first), false) => {
                panic!("R's message of round {k} lost after the heal in round {first}")
            }
            _ => {}
        }
    }
    let first = first_delivered
        .unwrap_or_else(|| panic!("I delivered none of R's {total} messages after R's reboots"));
    assert!(
        first <= HEAL_ROUNDS + 1,
        "heal in round {first}, bound {} (rules (b) and (g))",
        HEAL_ROUNDS + 1
    );
    // The scenario did cut the direction: R's first frames after the
    // reboots lay beyond I's look-ahead.
    assert!(
        first > 1,
        "R's frames after the reboots were never out of reach"
    );
    // No counter reused: every sealed frame's entry tag is distinct (no side
    // is capped, so no RESYNC is retransmitted in this run).
    for (side, sealed) in [("I", &log.sealed_by_i), ("R", &log.sealed_by_r)] {
        let tags: BTreeSet<&[u8]> = sealed.iter().map(|frame| &frame[1..5]).collect();
        assert_eq!(tags.len(), sealed.len(), "{side} sealed an entry twice");
    }
    // No body delivered twice, and I's messages all reached R.
    for (side, got) in [("I", &log.got_at_i), ("R", &log.got_at_r)] {
        let unique: BTreeSet<&Vec<u8>> = got.iter().collect();
        assert_eq!(unique.len(), got.len(), "{side} delivered a body twice");
    }
    assert_eq!(log.got_at_r.len(), 40 + total, "every I message reached R");
}

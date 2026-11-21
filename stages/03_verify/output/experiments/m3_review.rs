//! M3 adversarial review experiments. Worktree only; not part of the real tree.
//! Each test asserts what specification §7.6 requires. A failing test is a finding.
#![forbid(unsafe_code)]

use cairn_core::{
    resync_entry, seal_frame, Audit, AuditEvent, CoreError, NoAudit, Plain, ReplyLimiter,
    ResyncFields, ResyncSend, Role, Session, SessionSeed, MESHTASTIC,
};
use cairn_primitives::{hkdf_expand_sha256, x25519, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16] ^ (i as u8);
        }
        Ok(())
    }
}

#[derive(Default)]
struct Count {
    aead: usize,
    lookups: usize,
}

impl Audit for Count {
    fn event(&mut self, e: AuditEvent) {
        match e {
            AuditEvent::AeadTrial => self.aead += 1,
            AuditEvent::TagLookup => self.lookups += 1,
            _ => {}
        }
    }
}

const SECRET: [u8; 32] = [0x5a; 32];
const I2R: &[u8] = b"cairn/v1/resync/i2r";
const R2I: &[u8] = b"cairn/v1/resync/r2i";

type St = Store<MemMedium>;

fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(SECRET),
        th: [3; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
    }
}

fn pair() -> (St, Session, St, Session, CheckedEntropy<SeqEntropy>) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let i = Session::establish(&mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng).unwrap();
    let r = Session::establish(&mut sr, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng).unwrap();
    (si, i, sr, r, rng)
}

fn rsk(label: &[u8]) -> SecretBytes<32> {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(SECRET), label, &mut out).unwrap();
    SecretBytes::new(out)
}

/// A RESYNC exactly as the epoch-0 peer of direction `label` would seal it.
fn craft(label: &[u8], epoch: u32, block: u32, ack_block: u32, capped: bool) -> Vec<u8> {
    seal_frame(
        resync_entry(&rsk(label), block),
        &Plain::Resync(ResyncFields {
            epoch,
            block,
            ack_epoch: 0,
            ack_block,
            capped,
        }),
    )
    .unwrap()
}

/// Which block's epoch-0 resync entry carries this frame's tag.
fn block_of(label: &[u8], frame: &[u8]) -> Option<u32> {
    let key = rsk(label);
    (0..1200u32).find(|j| resync_entry(&key, *j).tag() == frame[1..5])
}

fn send(s: &mut Session, st: &mut St, body: &[u8]) -> Result<Vec<u8>, CoreError> {
    s.send::<_, SeqEntropy>(st, body, &mut NoAudit, None)
}

fn recv(s: &mut Session, st: &mut St, frame: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
    s.recv::<_, SeqEntropy>(st, frame, &mut NoAudit, None)
}

fn take(s: &mut Session, st: &mut St) -> Result<Option<Vec<u8>>, CoreError> {
    s.take_resync::<_, SeqEntropy>(st, &mut NoAudit)
}

// ---------------------------------------------------------------- control

#[test]
fn c0_control_boot_resync_recovers_in_epoch0() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    for _ in 0..100 {
        send(&mut i, &mut si, b"lost").unwrap();
    }
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let rs = take(&mut i, &mut si).unwrap().expect("boot resync");
    assert_eq!(block_of(I2R, &rs), Some(4));
    assert_eq!(recv(&mut r, &mut sr, &rs).unwrap(), None);
    let f = send(&mut i, &mut si, b"x").unwrap();
    assert_eq!(recv(&mut r, &mut sr, &f).unwrap(), Some(b"x".to_vec()));
}

#[test]
fn c1_control_r5_no_resync_block_reuse_across_reboot() {
    let (mut si, mut i, _, _, _) = pair();
    for _ in 0..5 {
        send(&mut i, &mut si, b"m").unwrap();
    }
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let a = take(&mut i, &mut si).unwrap().unwrap();
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let b = take(&mut i, &mut si).unwrap().unwrap();
    let (ja, jb) = (block_of(I2R, &a).unwrap(), block_of(I2R, &b).unwrap());
    println!("boot resync blocks across two reboots: {ja} then {jb}");
    assert!(jb > ja);
    // DATA after the RESYNC, then reboot: next RESYNC is again a later block.
    send(&mut i, &mut si, b"m").unwrap();
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let c = take(&mut i, &mut si).unwrap().unwrap();
    assert!(block_of(I2R, &c).unwrap() > jb);
}

#[test]
fn c2_control_commit_failure_releases_no_resync() {
    // Fail every mutation index a successful take_resync would use, one run each.
    let mut k = 0u64;
    loop {
        let (mut si, mut i, _, _, _) = pair();
        for _ in 0..5 {
            send(&mut i, &mut si, b"m").unwrap();
        }
        drop(i);
        let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
        let n = si.medium().mutations();
        si.medium_mut().fail_at(n + k, false);
        match take(&mut i, &mut si) {
            Ok(Some(_)) => {
                println!("take_resync needs {k} mutations; every earlier failure returned Err");
                assert!(k > 0);
                break;
            }
            Ok(None) => panic!("no resync and no error at k={k}"),
            Err(e) => {
                assert!(matches!(e, CoreError::Reject(_)), "k={k} {e:?}");
            }
        }
        k += 1;
        assert!(k < 200);
    }
}

// ---------------------------------------------------------------- findings

/// §7.6 Send cap and claim (2): a sender that never hears its peer stops after 240 blocks.
#[test]
fn f01_send_cap_is_not_enforced_by_session_send() {
    let (mut si, mut i, _, _, _) = pair();
    let mut refused_at = None;
    for n in 0..(241u32 * 32) {
        if send(&mut i, &mut si, b"m").is_err() {
            refused_at = Some(n);
            break;
        }
    }
    println!("first refused DATA send index: {refused_at:?} (spec: 7680 = entering block 240)");
    assert_eq!(refused_at, Some(240 * 32));
}

/// Claim (1)/(3): build a session that cannot recover on air.
#[test]
fn f02_dead_session_after_256_unheard_blocks() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    for _ in 0..(258u32 * 32) {
        send(&mut i, &mut si, b"lost").unwrap();
    }
    // Sender tries every way the API offers to emit a RESYNC.
    let live = take(&mut i, &mut si);
    println!("take_resync without reboot: {live:?}");
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let boot = take(&mut i, &mut si);
    println!("boot take_resync at block >= 258 with A = 0: {boot:?}");
    // The peer's own RESYNC (ack_block 0) reaches the sender.
    let from_r = take(&mut r, &mut sr).unwrap().expect("R quiet-block resync");
    recv(&mut i, &mut si, &from_r).unwrap();
    let after = take(&mut i, &mut si);
    println!("take_resync after hearing the peer: {after:?}");
    let mut delivered = 0;
    if let Ok(Some(rs)) = &after {
        let _ = recv(&mut r, &mut sr, rs);
    }
    for _ in 0..80 {
        if let Ok(f) = send(&mut i, &mut si, b"now") {
            if let Ok(Some(_)) = recv(&mut r, &mut sr, &f) {
                delivered += 1;
            }
        }
    }
    println!("frames delivered after the partition healed: {delivered} of 80");
    assert!(delivered > 0, "session is dead on air");
}

/// §7.6 "Each resync entry is therefore used for at most one plaintext" (R5).
#[test]
fn f03_one_resync_entry_seals_two_different_plaintexts() {
    let (_, _, mut sr, mut r, _) = pair();
    let first = take(&mut r, &mut sr).unwrap().expect("rule (b) at block start");
    // A capped peer's flagged RESYNC for block 200 arrives; R must reply (rule f).
    let flagged = craft(I2R, 0, 200, 0, true);
    recv(&mut r, &mut sr, &flagged).unwrap();
    let reply = take(&mut r, &mut sr).unwrap().expect("reply");
    println!(
        "first block {:?} tag {:02x?}; reply block {:?} tag {:02x?}; identical bytes: {}",
        block_of(R2I, &first),
        &first[1..5],
        block_of(R2I, &reply),
        &reply[1..5],
        first == reply
    );
    assert!(
        first == reply || first[1..5] != reply[1..5],
        "same resync entry (key, nonce, tag) sealed two different plaintexts"
    );
}

/// §7.6 Receiver window: the kept entry is part of the hot record.
#[test]
fn f04_kept_entry_is_lost_on_reboot() {
    let (_, _, mut sr, mut r, _) = pair();
    let flagged = craft(I2R, 0, 5, 0, true);
    recv(&mut r, &mut sr, &flagged).unwrap();
    let mut before = Count::default();
    r.recv::<_, SeqEntropy>(&mut sr, &flagged, &mut before, None)
        .unwrap();
    assert_eq!(before.aead, 1, "control: retransmission reopens before reboot");
    drop(r);
    let mut r = Session::reload(&sr, 0, MESHTASTIC).unwrap();
    let mut after = Count::default();
    r.recv::<_, SeqEntropy>(&mut sr, &flagged, &mut after, None)
        .unwrap();
    println!("AEAD trials for the capped peer's retransmission after reboot: {}", after.aead);
    assert_eq!(after.aead, 1, "kept entry not recognised after reboot");
}

/// §7.6 On receipt: "Any older RESYNC finds no tag", including after a reboot.
#[test]
fn f05_window_floor_is_lost_on_reboot_old_resync_accepted_again() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    let old = craft(I2R, 0, 1, 0, true);
    recv(&mut r, &mut sr, &old).unwrap();
    let d = send(&mut i, &mut si, b"data").unwrap();
    assert_eq!(recv(&mut r, &mut sr, &d).unwrap(), Some(b"data".to_vec()));
    let mut c = Count::default();
    r.recv::<_, SeqEntropy>(&mut sr, &old, &mut c, None).unwrap();
    assert_eq!(c.aead, 0, "control: kept entry dropped by DATA, replay finds no tag");
    drop(r);
    let mut r = Session::reload(&sr, 0, MESHTASTIC).unwrap();
    let boot = take(&mut r, &mut sr).unwrap().expect("boot resync");
    let mut c = Count::default();
    r.recv::<_, SeqEntropy>(&mut sr, &old, &mut c, None).unwrap();
    let reply = take(&mut r, &mut sr).unwrap();
    println!(
        "after reboot the replayed old RESYNC cost {} AEAD trial(s); reply emitted: {} (new frame: {})",
        c.aead,
        reply.is_some(),
        reply.as_ref() != Some(&boot)
    );
    assert_eq!(c.aead, 0, "old RESYNC accepted again after reboot");
}

/// Rule (b): at the start of a block, when nothing was heard since the previous block began.
#[test]
fn f06_rule_b_never_fires_at_a_natural_block_boundary() {
    let (mut si, mut i, _, _, _) = pair();
    let first = take(&mut i, &mut si).unwrap();
    assert!(first.is_some());
    let mut resyncs = 0;
    for _ in 0..(32 * 4) {
        if take(&mut i, &mut si).unwrap().is_some() {
            resyncs += 1;
        }
        send(&mut i, &mut si, b"m").unwrap();
    }
    println!("RESYNCs during 4 silent blocks after the first: {resyncs} (spec: one per block start, 3 or 4)");
    assert!(resyncs >= 3);
}

/// Rule (b) the other way: "heard" must be per block, not for ever.
#[test]
fn f07_heard_flag_is_never_cleared_by_sending() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    // I hears R once.
    let d = send(&mut r, &mut sr, b"hi").unwrap();
    recv(&mut i, &mut si, &d).unwrap();
    // I boots so that it stands at a block start, then sends its boot RESYNC.
    // (heard flag is cleared by the reload.) Hear R again, then go silent.
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    take(&mut i, &mut si).unwrap().expect("boot");
    let d = send(&mut r, &mut sr, b"hi").unwrap();
    recv(&mut i, &mut si, &d).unwrap();
    let mut resyncs = 0;
    for _ in 0..(32 * 4) {
        if take(&mut i, &mut si).unwrap().is_some() {
            resyncs += 1;
        }
        send(&mut i, &mut si, b"m").unwrap();
    }
    println!("RESYNCs in 4 blocks with the peer silent since block 1: {resyncs}");
    assert!(resyncs >= 2);
}

/// Rule (g): peer reports it is two or more blocks behind: RESYNC at the next block start.
#[test]
fn f08_rule_g_never_fires() {
    let (mut si, mut i, _, _, _) = pair();
    for _ in 0..(32 * 4 + 5) {
        send(&mut i, &mut si, b"m").unwrap();
    }
    // R says: I have accepted nothing past block 0 of your epoch 0.
    let behind = craft(R2I, 0, 1, 0, false);
    recv(&mut i, &mut si, &behind).unwrap();
    let mut resyncs = 0;
    for _ in 0..(32 * 3) {
        if take(&mut i, &mut si).unwrap().is_some() {
            resyncs += 1;
        }
        send(&mut i, &mut si, b"m").unwrap();
    }
    println!("RESYNCs in the 3 blocks after the peer reported ack_block 0 while we are in block 4: {resyncs}");
    assert!(resyncs >= 1);
}

/// §7.6 Receiver window "for each live receive chain"; §9 new epoch keys RSK.
#[test]
fn f09_resync_is_not_recognised_after_a_ratchet_step() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut i = Session::establish_ratcheted(
        &mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng, x0_public, None,
    )
    .unwrap();
    let mut r = Session::establish_ratcheted(
        &mut sr, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng, x0_public, Some(x0),
    )
    .unwrap();
    for n in 0..32u8 {
        let f = i
            .send::<_, SeqEntropy>(&mut si, &[n], &mut NoAudit, Some(&mut rng))
            .unwrap();
        recv(&mut r, &mut sr, &f).unwrap();
    }
    let proposal = i
        .send::<_, SeqEntropy>(&mut si, b"rk", &mut NoAudit, Some(&mut rng))
        .unwrap();
    assert_eq!(proposal[0], 0x02);
    recv(&mut r, &mut sr, &proposal).unwrap();
    // R now sends in epoch 1. I (the proposer) holds the epoch-1 receive chain.
    // A flagged epoch-0 RESYNC from I makes R reply; the reply is R's RESYNC in epoch 1.
    let flagged = craft(I2R, 0, 3, 0, true);
    recv(&mut r, &mut sr, &flagged).unwrap();
    let reply = take(&mut r, &mut sr).unwrap().expect("reply");
    let mut c = Count::default();
    let out = i.recv::<_, SeqEntropy>(&mut si, &reply, &mut c, None);
    println!("I receiving R's epoch-1 RESYNC: {out:?}, AEAD trials {}", c.aead);
    assert_eq!(c.aead, 1, "RESYNC of the new epoch finds no tag");
}

/// A proposer still sends in epoch c; its RESYNC must be sealed under RSK of epoch c.
#[test]
fn f22_proposer_seals_its_epoch0_resync_under_the_epoch1_key() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (_x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut i = Session::establish_ratcheted(
        &mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng, x0_public, None,
    )
    .unwrap();
    for n in 0..32u8 {
        i.send::<_, SeqEntropy>(&mut si, &[n], &mut NoAudit, Some(&mut rng))
            .unwrap();
    }
    let proposal = i
        .send::<_, SeqEntropy>(&mut si, b"rk", &mut NoAudit, Some(&mut rng))
        .unwrap();
    assert_eq!(proposal[0], 0x02);
    // I is Proposing and still sends in epoch 0. R's flagged RESYNC makes I reply.
    let flagged = craft(R2I, 0, 1, 0, true);
    recv(&mut i, &mut si, &flagged).unwrap();
    let reply = take(&mut i, &mut si).unwrap().expect("reply");
    println!("proposer's epoch-0 RESYNC matches an epoch-0 resync entry: {:?}", block_of(I2R, &reply));
    assert!(block_of(I2R, &reply).is_some(), "sealed under another epoch's resync key");
}

/// Review Focus 5: never blocks a reply for longer than the schedule's longest interval.
#[test]
fn f10_limiter_blocks_for_ever_after_the_clock_restarts_or_wraps() {
    let mut limiter = ReplyLimiter::new();
    let ten_hours = 36_000_000u64;
    assert!(limiter.allow(ten_hours));
    // The timer restarts from zero (a wrapped 32-bit millisecond counter does this
    // every 49.7 days). One retransmission per second for three hours.
    let mut grants = 0;
    for s in 1..=(3 * 3600u64) {
        if limiter.allow(s * 1000) {
            grants += 1;
        }
    }
    println!("replies granted in the 3 hours after the clock restarted: {grants}");
    assert!(grants >= 1);
}

#[test]
fn f10b_limiter_saturates_and_locks() {
    let mut limiter = ReplyLimiter::new();
    assert!(limiter.allow(u64::MAX - 10));
    let mut grants = 0;
    for s in 0..(3 * 3600u64) {
        if limiter.allow(s * 1000) {
            grants += 1;
        }
    }
    println!("replies granted in 3 hours after a wrap of the 64-bit timer: {grants}");
    assert!(grants >= 1);
}

/// Review Focus 5 and claim (4): never more replies than the schedule, never a panic.
#[test]
fn c3_control_limiter_never_exceeds_schedule_under_anomalies() {
    let mut state = 0x9e3779b97f4a7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..200 {
        let mut limiter = ReplyLimiter::new();
        let mut granted: Vec<u64> = Vec::new();
        let mut now = next() % 10_000;
        for _ in 0..5_000 {
            match next() % 10 {
                0 => now = now.wrapping_sub(next() % 100_000),
                1 => now = next(),
                2 => now = u64::MAX - (next() % 5),
                3 => {}
                _ => now = now.wrapping_add(next() % 400_000),
            }
            if limiter.allow(now) {
                granted.push(now);
            }
        }
        // Gaps between successive grants are never shorter than the schedule's gaps.
        let gaps = [60_000u64, 120_000, 240_000, 480_000, 960_000];
        for (n, pair) in granted.windows(2).enumerate() {
            let need = gaps.get(n).copied().unwrap_or(3_600_000);
            assert!(pair[1] > pair[0] && pair[1] - pair[0] >= need, "{n}: {pair:?}");
        }
    }
}

/// Exact schedule of §7.6 at every millisecond boundary, then the hourly regime.
#[test]
fn c4_control_limiter_exact_schedule() {
    let mut limiter = ReplyLimiter::new();
    let mut granted = Vec::new();
    let mut t = 0u64;
    while t <= 1_860_000 + 3 * 3_600_000 {
        if limiter.allow(t) {
            granted.push(t / 1000);
        }
        t += 500;
    }
    println!("grant times (s): {granted:?}");
    assert_eq!(granted, vec![0, 60, 180, 420, 900, 1860, 5460, 9060, 12660]);
}

/// Rule (f): otherwise "a byte-identical retransmission of its last RESYNC".
#[test]
fn f11_reply_to_a_retransmission_is_a_fresh_resync_that_burns_a_block() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    let flagged = craft(I2R, 0, 5, 0, true);
    recv(&mut r, &mut sr, &flagged).unwrap();
    let reply1 = take(&mut r, &mut sr).unwrap().expect("first reply, fresh: b 5 > L 0");
    // R sends one user frame (the capped peer I cannot use it, but R may send).
    let d = send(&mut r, &mut sr, b"user").unwrap();
    let _ = recv(&mut i, &mut si, &d);
    let mut blocks = vec![block_of(R2I, &reply1).unwrap()];
    let mut all_identical = true;
    let mut t = 0u64;
    for gap in [1_000u64, 60_000, 120_000, 240_000, 480_000, 960_000] {
        t += gap;
        r.tick(t);
        recv(&mut r, &mut sr, &flagged).unwrap();
        let reply = take(&mut r, &mut sr).unwrap().expect("rate-limited reply");
        all_identical &= reply == reply1;
        blocks.push(block_of(R2I, &reply).unwrap());
    }
    println!("blocks announced by R's replies to one replayed flagged RESYNC: {blocks:?}");
    assert!(all_identical, "b never rose above L, so every reply must be the last RESYNC again");
}

/// §7.6 limiter: "reset to 60 seconds when any other authenticated frame from the peer is accepted".
#[test]
fn f12_limiter_is_not_reset_by_a_fresh_resync() {
    let (_, _, mut sr, mut r, _) = pair();
    let c5 = craft(I2R, 0, 5, 0, true);
    let c6 = craft(I2R, 0, 6, 0, true);
    recv(&mut r, &mut sr, &c5).unwrap();
    assert!(take(&mut r, &mut sr).unwrap().is_some());
    r.tick(1_000);
    recv(&mut r, &mut sr, &c5).unwrap();
    assert!(take(&mut r, &mut sr).unwrap().is_some(), "first retransmission answered");
    r.tick(2_000);
    recv(&mut r, &mut sr, &c6).unwrap(); // another authenticated frame from the peer
    assert!(take(&mut r, &mut sr).unwrap().is_some(), "fresh flagged RESYNC answered");
    r.tick(3_000);
    recv(&mut r, &mut sr, &c6).unwrap();
    let reply = take(&mut r, &mut sr).unwrap();
    println!("reply to the retransmission of the new kept RESYNC, 1 s after it reset the limiter: {}", reply.is_some());
    assert!(reply.is_some());
}

/// §7.5 jump cap: an unauthenticated frame costs at most 4 AEAD trials and no hashing.
#[test]
fn f13_unauthenticated_resync_type_frame_costs_256_expands() {
    let (_, _, mut sr, mut r, _) = pair();
    let mut bogus = vec![0u8; 38];
    let n = 2_000u32;
    bogus[0] = 0x01;
    let t0 = std::time::Instant::now();
    for k in 0..n {
        bogus[1..5].copy_from_slice(&k.to_be_bytes());
        assert_eq!(recv(&mut r, &mut sr, &bogus).unwrap(), None);
    }
    let data = t0.elapsed();
    bogus[0] = 0x05;
    let t1 = std::time::Instant::now();
    for k in 0..n {
        bogus[1..5].copy_from_slice(&k.to_be_bytes());
        assert_eq!(recv(&mut r, &mut sr, &bogus).unwrap(), None);
    }
    let resync = t1.elapsed();
    let ratio = resync.as_secs_f64() / data.as_secs_f64().max(1e-9);
    println!("{n} random-tag frames: type 0x01 {data:?}, type 0x05 {resync:?}, ratio {ratio:.0}x");
    assert!(ratio < 10.0, "a random RESYNC-type frame is far dearer than a random DATA frame");
}

/// §13 M-07: Drop, entry erased.
#[test]
fn f14_m07_does_not_erase_the_entry() {
    let (_, _, mut sr, mut r, _) = pair();
    let bad = craft(I2R, 9, 1, 0, false);
    let first = recv(&mut r, &mut sr, &bad);
    let mut c = Count::default();
    let second = r.recv::<_, SeqEntropy>(&mut sr, &bad, &mut c, None);
    println!("first {first:?}; second {second:?} with {} AEAD trial(s)", c.aead);
    assert_eq!(c.aead, 0, "entry was not erased by the M-07 drop");
}

/// §7.6 On receipt: unused entries of the old blocks b and b+1 become skipped keys.
#[test]
fn f15_skipped_keys_parked_by_a_jump_cannot_open_the_late_frame() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    let late = send(&mut i, &mut si, b"late").unwrap();
    for _ in 0..99 {
        send(&mut i, &mut si, b"lost").unwrap();
    }
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let rs = take(&mut i, &mut si).unwrap().unwrap();
    recv(&mut r, &mut sr, &rs).unwrap();
    let out = recv(&mut r, &mut sr, &late).unwrap();
    println!("late frame of old block 0 after the jump: {out:?}");
    assert_eq!(out, Some(b"late".to_vec()));
}

/// §7.6 Receiver window reaches b + 256.
#[test]
fn f16_top_of_window_is_held_but_cannot_be_jumped_to() {
    let (_, _, mut sr, mut r, _) = pair();
    let top = craft(I2R, 0, 256, 0, false);
    let out = recv(&mut r, &mut sr, &top);
    println!("RESYNC for block b + 256: {out:?}");
    assert!(out.is_ok());
}

/// §7.6 Send cap: "A = 0 when an epoch begins".
#[test]
fn f17_resync_send_has_no_way_to_start_a_new_epoch() {
    let mut s = ResyncSend::new();
    s.on_peer_ack(0, 400, 0);
    // The sending epoch is now 1; no ack for epoch 1 has arrived.
    s.on_peer_ack(0, 500, 1);
    println!("A after moving to epoch 1 with no epoch-1 ack: {}", s.ack_floor());
    assert_eq!(s.ack_floor(), 0);
}

/// R9: an error on a decision path changes no state.
#[test]
fn f18_refused_take_resync_still_moves_the_send_chain() {
    let (mut si, mut i, _, _, _) = pair();
    // Stand mid-block in block 239, the last block the cap allows with A = 0.
    for _ in 0..(239u32 * 32 + 3) {
        send(&mut i, &mut si, b"m").unwrap();
    }
    // The peer's flagged RESYNC makes a reply due; the reply needs block 240.
    let flagged = craft(R2I, 0, 1, 0, true);
    recv(&mut i, &mut si, &flagged).unwrap();
    let before = si.medium().mutations();
    let out = take(&mut i, &mut si);
    let wrote = si.medium().mutations() - before;
    // The next DATA frame shows where the chain now stands.
    let f = send(&mut i, &mut si, b"m").unwrap();
    let key = {
        let mut out = [0u8; 32];
        hkdf_expand_sha256(&SecretBytes::new(SECRET), b"cairn/v1/chain/i2r", &mut out).unwrap();
        SecretBytes::new(out)
    };
    let mut chain = cairn_core::RecvChain::new(0, key).unwrap();
    let mut sk = cairn_core::Skipped::new();
    chain.jump_to(239, &mut sk).unwrap();
    let in_239 = chain
        .tags()
        .iter()
        .any(|(t, r)| r.ahead == 0 && t[..] == f[1..5]);
    let in_240 = chain
        .tags()
        .iter()
        .any(|(t, r)| r.ahead == 1 && t[..] == f[1..5]);
    println!("take_resync: {out:?}, store mutations {wrote}; next DATA is in block 239: {in_239}, in block 240: {in_240}");
    assert!(out.is_ok() || in_239, "a refused take_resync skipped the rest of the block");
}

/// R5 across power loss: the lease written before a RESYNC is undone by the commit after it.
#[test]
fn f19_boot_resync_reuses_its_entry_after_a_second_power_loss() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    for _ in 0..5 {
        send(&mut i, &mut si, b"m").unwrap();
    }
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let first = take(&mut i, &mut si).unwrap().unwrap();
    // I accepts 40 frames from R: its b becomes 1. Then power is lost again.
    for _ in 0..40 {
        let f = send(&mut r, &mut sr, b"r").unwrap();
        recv(&mut i, &mut si, &f).unwrap();
    }
    drop(i);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let second = take(&mut i, &mut si).unwrap().unwrap();
    println!(
        "boot RESYNC 1: block {:?} tag {:02x?}; boot RESYNC 2: block {:?} tag {:02x?}; identical bytes {}",
        block_of(I2R, &first), &first[1..5], block_of(I2R, &second), &second[1..5], first == second
    );
    assert_ne!(first[1..5], second[1..5], "one resync entry, two plaintexts, across a reboot");
}

/// §7.6 Receiver window: from w to b + 256, where b moves with accepted DATA.
#[test]
fn f20_window_does_not_follow_b() {
    let (mut si, mut i, mut sr, mut r, _) = pair();
    // 20 blocks and one frame delivered: R's b is 20.
    for _ in 0..(20u32 * 32 + 1) {
        let f = send(&mut i, &mut si, b"ok").unwrap();
        assert!(recv(&mut r, &mut sr, &f).unwrap().is_some());
    }
    // A partition: I runs on into block 257 (inside its cap once it learns A = 20).
    for _ in 0..(237u32 * 32) {
        send(&mut i, &mut si, b"lost").unwrap();
    }
    // R's RESYNC reporting its true b = 20 reaches I. Flagged, so that I must reply (rule f).
    let from_r = craft(R2I, 0, 1, 20, true);
    recv(&mut i, &mut si, &from_r).unwrap();
    let rs = take(&mut i, &mut si).unwrap().expect("reply");
    let j = block_of(I2R, &rs).unwrap();
    let mut c = Count::default();
    r.recv::<_, SeqEntropy>(&mut sr, &rs, &mut c, None).unwrap();
    let f = send(&mut i, &mut si, b"after").unwrap();
    let out = recv(&mut r, &mut sr, &f).unwrap();
    println!("I announced block {j}; R's b is 20 so the spec window is 21..=276; AEAD trials {}; next DATA delivered: {}", c.aead, out.is_some());
    assert!(out.is_some());
}

/// The resync key of a new epoch is never stored: after a reboot the old epoch's key seals again.
#[test]
fn f21_after_a_ratchet_step_and_reboot_the_epoch0_resync_key_is_reused() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut i = Session::establish_ratcheted(
        &mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng, x0_public, None,
    )
    .unwrap();
    let mut r = Session::establish_ratcheted(
        &mut sr, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng, x0_public, Some(x0),
    )
    .unwrap();
    // Epoch 0: R sends a RESYNC for block 1 (rule b).
    let epoch0 = take(&mut r, &mut sr).unwrap().expect("rule (b)");
    for n in 0..32u8 {
        let f = i
            .send::<_, SeqEntropy>(&mut si, &[n], &mut NoAudit, Some(&mut rng))
            .unwrap();
        recv(&mut r, &mut sr, &f).unwrap();
    }
    let proposal = i
        .send::<_, SeqEntropy>(&mut si, b"rk", &mut NoAudit, Some(&mut rng))
        .unwrap();
    recv(&mut r, &mut sr, &proposal).unwrap();
    // R sends one frame in epoch 1, then reboots.
    let back = r
        .send::<_, SeqEntropy>(&mut sr, b"back", &mut NoAudit, Some(&mut rng))
        .unwrap();
    assert_eq!(recv(&mut i, &mut si, &back).unwrap(), Some(b"back".to_vec()));
    drop(r);
    let mut r = Session::reload(&sr, 0, MESHTASTIC).unwrap();
    let boot = take(&mut r, &mut sr).unwrap().expect("boot resync");
    println!(
        "epoch-0 RESYNC: block {:?} tag {:02x?}; boot RESYNC of the epoch-1 chain: epoch-0 key block {:?} tag {:02x?}; identical bytes {}",
        block_of(R2I, &epoch0), &epoch0[1..5], block_of(R2I, &boot), &boot[1..5], epoch0 == boot
    );
    assert_eq!(block_of(R2I, &boot), None, "epoch-1 RESYNC sealed under the epoch-0 resync key");
}

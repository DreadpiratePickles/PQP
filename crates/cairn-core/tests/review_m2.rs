//! Reviewer experiments for milestone M2. Each test asserts what the frozen
//! specification requires; a failing test is the reproduction of a finding.
#![forbid(unsafe_code)]

use cairn_core::codec::decode_hot;
use cairn_core::{
    seal_frame, Audit, AuditEvent, CoreError, Entry, FailureId, NoAudit, Plain, ResyncFields, Role,
    Session, SessionSeed, MESHTASTIC,
};
use cairn_primitives::{aead, hkdf_expand_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{SessionStatus, Store};

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

type Rng = CheckedEntropy<SeqEntropy>;
type St = Store<MemMedium>;

const SECRET: [u8; 32] = [0x5a; 32];

fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(SECRET),
        th: [0x11; 32],
        fp_i: fp(1),
        fp_r: fp(2),
    }
}

/// Two nodes, each with its own store, session index 0 on both.
fn pair() -> (Rng, St, Session, St, Session) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let i = Session::establish(&mut si, 0, fp(2), seed(Role::I), MESHTASTIC, &mut rng).unwrap();
    let r = Session::establish(&mut sr, 0, fp(1), seed(Role::R), MESHTASTIC, &mut rng).unwrap();
    (rng, si, i, sr, r)
}

fn send(s: &mut Session, store: &mut St, body: &[u8]) -> Result<Vec<u8>, CoreError> {
    s.send::<_, SeqEntropy>(store, body, &mut NoAudit, None)
}

fn recv(s: &mut Session, store: &mut St, frame: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
    s.recv::<_, SeqEntropy>(store, frame, &mut NoAudit, None)
}

fn expand<const N: usize>(key: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
    out
}

/// entry(j, i) of the i2r chain of epoch 0, derived here from the spec text only (§7.2, §9.1).
fn spec_entry(j: u32, i: u8) -> [u8; 48] {
    let mut bk: [u8; 32] = expand(&SECRET, b"cairn/v1/chain/i2r");
    for _ in 0..j {
        bk = expand(&bk, b"cairn/v1/chain/next");
    }
    let mut info = b"cairn/v1/msg".to_vec();
    info.push(i);
    expand(&bk, &info)
}

fn hot_writes(store: &St, from: usize) -> usize {
    store.medium().op_log()[from..]
        .iter()
        .filter(|op| matches!(op, MemOp::WriteRecord { record_id: 1, .. }))
        .count()
}

// ---------------------------------------------------------------- derivation

/// §7.2: frame n uses entry(n / 32, n % 32): key, nonce, tag at the stated offsets.
#[test]
fn e0_frames_match_independent_derivation() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    for n in 0..70u32 {
        let frame = send(&mut i, &mut si, &[7, n as u8]).unwrap();
        let e = spec_entry(n / 32, (n % 32) as u8);
        assert_eq!(frame[0], 0x01);
        assert_eq!(&frame[1..5], &e[44..48], "tag of frame {n}");
        let key = SecretBytes::new(<[u8; 32]>::try_from(&e[..32]).unwrap());
        let nonce = <[u8; 12]>::try_from(&e[32..44]).unwrap();
        let plain = aead::open(&key, &nonce, &frame[..5], &frame[5..]).unwrap();
        assert_eq!(plain, vec![7, n as u8]);
        assert_eq!(frame.len(), 2 + 21);
    }
}

// ------------------------------------------------------------- skipped keys

/// §7.4 step 3 and §7.5: an unused entry of a block below b is a skipped key
/// and its tag is in the tag table, so a late frame is still delivered.
#[test]
fn e1_late_frame_opens_with_a_skipped_key() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..33u8)
        .map(|n| send(&mut i, &mut si, &[n + 1]).unwrap())
        .collect();
    // In-block reordering works.
    assert_eq!(recv(&mut r, &mut sr, &frames[5]).unwrap(), Some(vec![6]));
    assert_eq!(recv(&mut r, &mut sr, &frames[0]).unwrap(), Some(vec![1]));
    // Frame 32 is entry (1, 0): accepting it sets b := 1; block 0 leftovers become skipped keys.
    assert_eq!(recv(&mut r, &mut sr, &frames[32]).unwrap(), Some(vec![33]));
    // Frame 1 is entry (0, 1), now a skipped key.
    assert_eq!(
        recv(&mut r, &mut sr, &frames[1]).unwrap(),
        Some(vec![2]),
        "late frame under a skipped key must be delivered"
    );
}

// ------------------------------------------------------------------- lease

/// §7.3 step 2: entering any block j writes send_lease = j + 1 first, then the
/// frame's own commit follows: two hot-record writes for the first frame of a block.
#[test]
fn e2_lease_is_written_before_every_block_not_only_the_first() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let mark = si.medium().op_log().len();
    send(&mut i, &mut si, b"a").unwrap();
    assert_eq!(hot_writes(&si, mark), 2, "block 0");
    for _ in 1..32 {
        send(&mut i, &mut si, b"a").unwrap();
    }
    let mark = si.medium().op_log().len();
    send(&mut i, &mut si, b"a").unwrap(); // entry (1, 0)
    assert_eq!(hot_writes(&si, mark), 2, "block 1");
}

struct Blocks(Vec<u32>);
impl Audit for Blocks {
    fn event(&mut self, e: AuditEvent) {
        if let AuditEvent::BlockEntered { block, .. } = e {
            self.0.push(block);
        }
    }
}

/// The audit hook reports the block that was entered.
#[test]
fn e2b_block_entered_event_names_the_entered_block() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let mut audit = Blocks(Vec::new());
    for _ in 0..65 {
        i.send::<_, SeqEntropy>(&mut si, b"a", &mut audit, None)
            .unwrap();
    }
    assert_eq!(audit.0, vec![0, 1, 2]);
}

// ---------------------------------------------------------------- send cap

/// §7.3 step 1, §7.6 send cap, M-10: with A = 0 a sender must not enter block 240 for a user frame.
#[test]
fn e3_send_cap_stops_user_frames_at_block_240() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let mut sent = 0u32;
    let mut stopped = None;
    for _ in 0..(240 * 32 + 1) {
        match send(&mut i, &mut si, b"a") {
            Ok(_) => sent += 1,
            Err(e) => {
                stopped = Some(e);
                break;
            }
        }
    }
    assert_eq!(
        sent,
        240 * 32,
        "frames sent with no acknowledgement from the peer"
    );
    assert!(stopped.is_some());
}

// --------------------------------------------------------------------- M-05

/// §7.4 step 5, M-05: a RESYNC-type frame that opens under a message entry is
/// dropped and the entry is erased.
#[test]
fn e6_resync_type_under_message_entry_is_m05_and_erases_the_entry() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let entry = Entry::from_bytes(&spec_entry(0, 0), false);
    let forged = seal_frame(
        entry,
        &Plain::Resync(ResyncFields {
            epoch: 0,
            block: 1,
            ack_epoch: 0,
            ack_block: 0,
            capped: false,
        }),
    )
    .unwrap();
    assert_eq!(forged[0], 0x05);
    let first = recv(&mut r, &mut sr, &forged);
    // The genuine frame under the same entry (0, 0).
    let genuine = send(&mut i, &mut si, b"x").unwrap();
    let second = recv(&mut r, &mut sr, &genuine).unwrap();
    assert_eq!(
        (first, second),
        (Err(CoreError::Reject(FailureId::M05)), None),
        "M-05 result, then the entry (0,0) must be gone"
    );
}

// ---------------------------------------------------------- order of checks

struct Count {
    lookups: u32,
    trials: u32,
}
impl Audit for Count {
    fn event(&mut self, event: AuditEvent) {
        match event {
            AuditEvent::TagLookup => self.lookups += 1,
            AuditEvent::AeadTrial => self.trials += 1,
            _ => {}
        }
    }
}

/// §7.4 steps 2 and 3: an unknown type is rejected before the tag lookup.
#[test]
fn e7_unknown_type_is_rejected_before_lookup() {
    let (_rng, _si, _i, mut sr, mut r) = pair();
    let mut frame = vec![0x09];
    frame.extend_from_slice(&spec_entry(0, 0)[44..48]);
    frame.extend_from_slice(&[0u8; 16]);
    let mut audit = Count {
        lookups: 0,
        trials: 0,
    };
    assert_eq!(
        r.recv::<_, SeqEntropy>(&mut sr, &frame, &mut audit, None),
        Ok(None)
    );
    assert_eq!((audit.lookups, audit.trials), (0, 0));
}

/// The AeadTrial count equals the AEAD operations performed.
#[test]
fn e7b_one_candidate_that_opens_is_one_trial() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frame = send(&mut i, &mut si, b"x").unwrap();
    let mut audit = Count {
        lookups: 0,
        trials: 0,
    };
    assert!(r
        .recv::<_, SeqEntropy>(&mut sr, &frame, &mut audit, None)
        .unwrap()
        .is_some());
    assert_eq!((audit.lookups, audit.trials), (1, 1));
}

// ------------------------------------------------------------------- Halted

/// §10.3 "Halted (both roles): ... no frame is sent or accepted".
#[test]
fn e8_halted_session_accepts_nothing() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frame = send(&mut i, &mut si, b"x").unwrap();
    r.set_status(SessionStatus::Halted);
    let got = recv(&mut r, &mut sr, &frame);
    assert!(
        !matches!(got, Ok(Some(_))),
        "a Halted session delivered a body"
    );
}

// ------------------------------------------------------------ record parsing

/// §13 S-02: a record whose contents fail to parse is refused. Trailing bytes
/// and impossible counts are parse failures.
#[test]
fn e10_decode_hot_rejects_trailing_bytes_and_bad_counts() {
    let (_rng, si, _i, _sr, _r) = pair();
    let (mut hot, _cold) = si.load_session(0).unwrap();
    assert!(decode_hot(&hot).is_ok());
    // byte 10 is the `entered` flag; 2 is not a boolean.
    let mut bad_flag = hot.clone();
    bad_flag[10] = 2;
    let flag_ok = decode_hot(&bad_flag).is_ok();
    hot.push(0xEE);
    let trailing_ok = decode_hot(&hot).is_ok();
    assert_eq!(
        (trailing_ok, flag_ok),
        (false, false),
        "(trailing byte, flag 2) accepted"
    );
}

/// R9: a hot record that opens but holds an impossible receive block must be
/// refused (S-02), not accepted and then panic in arithmetic.
#[test]
fn e19_decode_hot_with_impossible_block_does_not_panic_later() {
    let (_rng, si, _i, _sr, _r) = pair();
    let (mut hot, _cold) = si.load_session(0).unwrap();
    // version 1, send epoch 4, block 4, index 1, entered 1, lease 4, key 32, n 1 (= 0), recv epoch 4, then b.
    assert_eq!(hot[47], 0, "no sending entries in a fresh record");
    hot[52..56].copy_from_slice(&u32::MAX.to_be_bytes());
    let Ok(mut parts) = decode_hot(&hot) else {
        return; // refused: the expected behaviour
    };
    let _ = parts.recv.take(
        cairn_core::EntryRef { ahead: 1, index: 0 },
        &mut parts.skipped,
    );
}

// ---------------------------------------------------------------- fast link

/// §12: what `fast_link_record` writes, `split_fast_link` reads.
#[test]
fn e12_fast_link_empty_frame_is_refused_by_the_writer_too() {
    let record = cairn_core::fast_link_record(b"");
    let split = cairn_core::split_fast_link(&[0, 0]);
    assert!(split.is_err());
    assert!(
        record.is_err(),
        "writer accepts a record the reader refuses"
    );
}

// -------------------------------------------------------- power loss (R5)

fn reboot(store: St, rng: &mut Rng) -> St {
    let medium = store.into_medium().reboot();
    Store::boot(medium, rng).unwrap().0
}

/// R5, §7.3 step 4, M-08: at every power-loss point of a send, no released
/// frame's entry is ever used again after the reboot.
#[test]
fn e13_send_power_loss_never_reuses_an_entry() {
    for warm in [0usize, 3, 31, 32, 33] {
        for k in 0..12u64 {
            for torn in [false, true] {
                let (mut rng, mut si, mut i, _sr, _r) = pair();
                let mut released: Vec<[u8; 4]> = Vec::new();
                for _ in 0..warm {
                    let f = send(&mut i, &mut si, b"w").unwrap();
                    released.push(f[1..5].try_into().unwrap());
                }
                let n = si.medium().mutations();
                si.medium_mut().fail_at(n + k, torn);
                for _ in 0..2 {
                    if let Ok(f) = send(&mut i, &mut si, b"p") {
                        released.push(f[1..5].try_into().unwrap());
                    }
                }
                drop(i);
                let mut si = reboot(si, &mut rng);
                let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
                for _ in 0..40 {
                    let f = send(&mut i, &mut si, b"q").unwrap();
                    let tag: [u8; 4] = f[1..5].try_into().unwrap();
                    assert!(
                        !released.contains(&tag),
                        "entry reused: warm {warm} k {k} torn {torn}"
                    );
                    released.push(tag);
                }
            }
        }
    }
}

/// R5, §7.4 step 7, M-09: at every power-loss point of a receive, a frame is
/// delivered at most once in total, and never before its commit.
#[test]
fn e13b_recv_power_loss_delivers_at_most_once() {
    for which in [0usize, 31, 32, 40] {
        for k in 0..10u64 {
            for torn in [false, true] {
                let (mut rng, mut si, mut i, mut sr, mut r) = pair();
                let frames: Vec<Vec<u8>> = (0..41u8)
                    .map(|n| send(&mut i, &mut si, &[n]).unwrap())
                    .collect();
                let n = sr.medium().mutations();
                sr.medium_mut().fail_at(n + k, torn);
                let mut delivered = 0;
                if let Ok(Some(_)) = recv(&mut r, &mut sr, &frames[which]) {
                    delivered += 1;
                }
                if let Ok(Some(_)) = recv(&mut r, &mut sr, &frames[which]) {
                    delivered += 1;
                }
                drop(r);
                let mut sr = reboot(sr, &mut rng);
                let mut r = Session::reload(&sr, 0, MESHTASTIC).unwrap();
                for _ in 0..2 {
                    if let Ok(Some(_)) = recv(&mut r, &mut sr, &frames[which]) {
                        delivered += 1;
                    }
                }
                assert!(
                    delivered <= 1,
                    "which {which} k {k} torn {torn}: {delivered}"
                );
            }
        }
    }
}

// ------------------------------- checks that existing tests only name

/// M-04 through the session: a corrupted copy is rejected, costs no hashing,
/// and the genuine frame still opens afterwards (entries kept). §7.5 jump cap.
#[test]
fn e4_corrupted_copy_keeps_the_entry_and_hashes_nothing() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frame = send(&mut i, &mut si, b"real").unwrap();
    let before = r.expands();
    let mutations = sr.medium().mutations();
    for at in [0usize, 5, frame.len() - 1] {
        let mut bad = frame.clone();
        bad[at] ^= 0x80;
        assert_eq!(recv(&mut r, &mut sr, &bad), Ok(None), "byte {at}");
    }
    let mut short = frame.clone();
    short.truncate(20);
    assert_eq!(recv(&mut r, &mut sr, &short), Ok(None));
    assert_eq!(recv(&mut r, &mut sr, &[]), Ok(None));
    assert_eq!(
        r.expands(),
        before,
        "an unauthenticated frame caused hashing"
    );
    assert_eq!(
        sr.medium().mutations(),
        mutations,
        "a rejected frame wrote to the store"
    );
    assert_eq!(
        recv(&mut r, &mut sr, &frame).unwrap(),
        Some(b"real".to_vec())
    );
}

/// §7.1: a DATA body may be as long as the carrier's largest frame minus 21, and no longer.
#[test]
fn e15_body_length_boundary() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let most = vec![7u8; MESHTASTIC.max_frame - 21];
    let frame = send(&mut i, &mut si, &most).unwrap();
    assert_eq!(frame.len(), MESHTASTIC.max_frame);
    assert_eq!(recv(&mut r, &mut sr, &frame).unwrap(), Some(most.clone()));
    let mut over = most;
    over.push(7);
    assert_eq!(send(&mut i, &mut si, &over), Err(CoreError::BodyTooLong));
}

/// §7.5 as written: "when a 65th would be kept, the entry with the lowest
/// counter in the oldest epoch is erased" and "oldest-first eviction". With 64
/// held entries of epoch 1, a 65th of epoch 0 is itself the oldest.
#[test]
#[ignore = "M2-F11: owner ruling R7-09 pending"]
fn e16_eviction_is_oldest_first_when_the_newcomer_is_oldest() {
    let mut skipped = cairn_core::Skipped::new();
    for n in 0..64u32 {
        skipped.push(1, n, Entry::from_bytes(&[n as u8; 48], false));
    }
    skipped.push(0, 5, Entry::from_bytes(&[9u8; 48], false));
    let rows = skipped.tags();
    let epoch0 = rows.iter().filter(|(_, e, _)| *e == 0).count();
    let has_1_0 = rows.iter().any(|(_, e, c)| *e == 1 && *c == 0);
    assert_eq!(
        (epoch0, has_1_0),
        (0, true),
        "(epoch-0 entries kept, newer entry (1,0) still held)"
    );
}

/// §7.5 counter lease: "On boot, a sender resumes at block send_lease ...
/// skipping the rest of the block it was in".
#[test]
fn e17_boot_resumes_at_the_leased_block() {
    let (mut rng, mut si, mut i, _sr, _r) = pair();
    for _ in 0..3 {
        send(&mut i, &mut si, b"a").unwrap();
    }
    drop(i);
    let mut si = reboot(si, &mut rng);
    let mut i = Session::reload(&si, 0, MESHTASTIC).unwrap();
    let frame = send(&mut i, &mut si, b"b").unwrap();
    assert_eq!(
        &frame[1..5],
        &spec_entry(1, 0)[44..48],
        "first frame after boot is entry (1,0)"
    );
}

/// §7.2: the counter maximum is 2^24 - 1, block index j < 2^19 (M-10).
#[test]
fn e18_counter_limit_refuses_block_2_pow_19() {
    use cairn_core::SendChain;
    let mut chain = SendChain::restored(
        0,
        (1 << 19) - 1,
        0,
        Vec::new(),
        SecretBytes::new([1; 32]),
        false,
        (1 << 19) - 1,
    );
    for n in 0..32 {
        assert!(chain.next_entry().is_ok(), "entry {n} of the last block");
    }
    assert_eq!(
        chain.next_entry().map(|_| ()),
        Err(CoreError::Reject(FailureId::M10))
    );
}

// ------------------------------------------- M-03 must change no state

fn resync_frame(rsk_label: &[u8], block: u32, ack_block: u32, capped: bool) -> Vec<u8> {
    let rsk: [u8; 32] = expand(&SECRET, rsk_label);
    let mut info = b"cairn/v1/resync/msg".to_vec();
    info.extend_from_slice(&block.to_be_bytes());
    let entry = Entry::from_bytes(&expand::<48>(&rsk, &info), true);
    seal_frame(
        entry,
        &Plain::Resync(ResyncFields {
            epoch: 0,
            block,
            ack_epoch: 0,
            ack_block,
            capped,
        }),
    )
    .unwrap()
}

/// A proposer (it holds a second receive chain). Returns the initiator after its proposal.
fn proposer() -> (Rng, St, Session) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (_x0, x0_public) =
        cairn_primitives::x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 }))
            .unwrap();
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut i = Session::establish_ratcheted(
        &mut si,
        0,
        fp(2),
        seed(Role::I),
        MESHTASTIC,
        &mut rng,
        x0_public,
        None,
    )
    .unwrap();
    for n in 0..33u8 {
        let f = i
            .send::<_, SeqEntropy>(&mut si, &[n], &mut NoAudit, Some(&mut rng))
            .unwrap();
        assert_eq!(f[0], if n == 32 { 0x02 } else { 0x01 });
    }
    (rng, si, i)
}

/// §1 "Reject", §13 M-03 "State change: None": a frame whose tag matches
/// nothing must not change how the next genuine frame is treated.
#[test]
fn e9_unknown_tag_frame_changes_no_state() {
    let genuine = resync_frame(b"cairn/v1/resync/r2i", 1, 0, false);
    // Control: the peer's epoch-0 RESYNC is accepted by the proposer.
    let (_rng, mut si, mut i) = proposer();
    let control = recv(&mut i, &mut si, &genuine);
    // Same, after one frame from a stranger (type DATA, 30 bytes, tag 01010101).
    let (_rng, mut si, mut i) = proposer();
    let stranger = [0x01u8; 30];
    assert_eq!(recv(&mut i, &mut si, &stranger), Ok(None));
    let after = recv(&mut i, &mut si, &genuine);
    assert_eq!(control, Ok(None));
    assert_eq!(after, control, "a stranger's frame changed the session");
}

// ------------------- outside M2 (§7.6), recorded for the resync reviewer

/// §7.6: "Each resync entry is therefore used for at most one plaintext."
#[test]
#[ignore = "M2-X1 / M3-F5: resync rebuild, ruling R7-01"]
fn e14_resync_entry_is_not_used_for_two_plaintexts() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let a = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("first resync");
    // The peer's flagged RESYNC announcing block 5 moves our b and asks for a reply.
    let flagged = resync_frame(b"cairn/v1/resync/r2i", 5, 0, true);
    assert_eq!(recv(&mut i, &mut si, &flagged), Ok(None));
    let b = i
        .take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit)
        .unwrap()
        .expect("reply resync");
    assert!(
        a[1..5] != b[1..5] || a == b,
        "same resync entry (tag {:02x?}) sealed two different plaintexts",
        &a[1..5]
    );
}

/// M-08: a failed commit releases no frame, at any failure point of the send
/// (the existing test covers only the first mutation).
#[test]
fn e13c_no_frame_when_any_commit_of_a_send_fails() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let n0 = si.medium().mutations();
    send(&mut i, &mut si, b"a").unwrap();
    let per_send = si.medium().mutations() - n0;
    for k in 0..per_send {
        let (_rng, mut si, mut i, _sr, _r) = pair();
        let n = si.medium().mutations();
        si.medium_mut().fail_at(n + k, false);
        assert!(send(&mut i, &mut si, b"a").is_err(), "k {k} of {per_send}");
    }
}

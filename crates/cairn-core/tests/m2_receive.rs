//! M2 fixes, receive side: specification §7.4 steps 1 to 7, §7.5, §13 M-01 to
//! M-06 and M-09. Each test names the finding or the reviewer's mutation it pins.
// Runs on the legacy session calls (`test-hooks`; `loop/m7/legacy_removal.md`).
#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

mod m2_support;

use cairn_core::{
    open_frame, seal_frame, AuditEvent, CoreError, Diagnostics, Dir, Entry, FailureId, FrameType,
    Plain, ResyncFields, MESHTASTIC,
};
use cairn_primitives::hash::sha256;
use cairn_store::SessionStatus;
use m2_support::*;

// ------------------------------------------------------------ F1: skipped keys

/// §7.5, §7.4 step 7: a skipped entry opens one late frame, is erased before
/// the delivery, and stays erased across a reload. Other skipped entries are
/// in the hot record and still open their frames after a reload.
#[test]
fn f1_a_used_skipped_entry_opens_no_second_frame() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..33u8)
        .map(|n| send(&mut i, &mut si, &[n + 1]).unwrap())
        .collect();
    assert_eq!(recv(&mut r, &mut sr, &frames[32]).unwrap(), Some(vec![33]));
    assert_eq!(recv(&mut r, &mut sr, &frames[1]).unwrap(), Some(vec![2]));
    assert_eq!(recv(&mut r, &mut sr, &frames[1]).unwrap(), None, "replay");
    assert!(
        !contains(&hot(&sr), &spec_entry(0, 1)[..32]),
        "erased in the store"
    );
    assert!(
        contains(&hot(&sr), &spec_entry(0, 2)[..32]),
        "others are stored"
    );
    drop(r);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    assert_eq!(
        recv(&mut r, &mut sr, &frames[1]).unwrap(),
        None,
        "replay after boot"
    );
    assert_eq!(recv(&mut r, &mut sr, &frames[2]).unwrap(), Some(vec![3]));
    assert_eq!(recv(&mut r, &mut sr, &frames[2]).unwrap(), None);
}

/// R5, M-09: at every power-loss point of a receive under a skipped key the
/// frame is delivered at most once in total.
#[test]
fn f1_skipped_key_receive_survives_power_loss_without_a_second_delivery() {
    for k in 0..10u64 {
        for torn in [false, true] {
            let (mut rng, mut si, mut i, mut sr, mut r) = pair();
            let frames: Vec<Vec<u8>> = (0..33u8)
                .map(|n| send(&mut i, &mut si, &[n]).unwrap())
                .collect();
            recv(&mut r, &mut sr, &frames[32]).unwrap();
            let n = sr.medium().mutations();
            sr.medium_mut().fail_at(n + k, torn);
            let mut delivered = 0;
            for _ in 0..2 {
                if let Ok(Some(_)) = recv(&mut r, &mut sr, &frames[7]) {
                    delivered += 1;
                }
            }
            drop(r);
            let mut sr = reboot(sr, &mut rng);
            let mut r = reload(&sr);
            for _ in 0..2 {
                if let Ok(Some(_)) = recv(&mut r, &mut sr, &frames[7]) {
                    delivered += 1;
                }
            }
            assert!(delivered <= 1, "k {k} torn {torn}: delivered {delivered}");
        }
    }
}

// ------------------------------------------------- F2, F8: rejects cost nothing

/// §13 M-01 to M-03 "State change: None", §7.4 step order: a frame that is too
/// long, too short or of an unknown type causes no lookup; an unknown tag
/// causes one lookup and no trial; none of them writes or counts, and none
/// derives a chain block. For a RESYNC-type frame this test sees the lookup,
/// the trials and the store only: `Session::expands` does not count what the
/// resync window derives (see the ignored test below).
#[test]
fn f2_f8_rejects_before_authentication_change_nothing() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let genuine = send(&mut i, &mut si, b"real").unwrap();
    let record = hot(&sr);
    let (writes, hashes) = (sr.medium().mutations(), r.expands());
    let with_held_tag = |ty: u8, len: usize| {
        let mut frame = vec![0u8; len];
        frame[0] = ty;
        frame[1..5].copy_from_slice(&tag_of(0, 0));
        frame
    };
    // Longer than the carrier allows, with a held tag and a known type.
    let long = with_held_tag(0x01, MESHTASTIC.max_frame + 1);
    assert_eq!(recv_counted(&mut r, &mut sr, &long), (Ok(None), 0, 0));
    // 20 bytes: one short of the 21-byte overhead (M-01).
    let short = with_held_tag(0x01, 20);
    assert_eq!(recv_counted(&mut r, &mut sr, &short), (Ok(None), 0, 0));
    // Types outside 0x01 to 0x05, with a held tag (M-02).
    for ty in [0x00u8, 0x06, 0x09, 0xff] {
        let frame = with_held_tag(ty, 30);
        assert_eq!(
            recv_counted(&mut r, &mut sr, &frame),
            (Ok(None), 0, 0),
            "type {ty:#x}"
        );
    }
    // A tag nobody holds, for every known type (M-03).
    for ty in [0x01u8, 0x02, 0x03, 0x04, 0x05] {
        let mut frame = vec![0xeeu8; 30];
        frame[0] = ty;
        assert_eq!(
            recv_counted(&mut r, &mut sr, &frame),
            (Ok(None), 1, 0),
            "type {ty:#x}"
        );
    }
    assert_eq!(
        sr.medium().mutations(),
        writes,
        "a reject wrote to the store"
    );
    assert_eq!(r.expands(), hashes, "a reject derived a chain block");
    assert_eq!(hot(&sr), record);
    assert_eq!(r.diagnostics(), Diagnostics::default());
    assert_eq!(
        recv_counted(&mut r, &mut sr, &genuine),
        (Ok(Some(b"real".to_vec())), 1, 1)
    );
}

/// §7.5 Jump cap ("at most 4 AEAD trials and no hashing"), §7.6 ("Tags are
/// kept in RAM"): an unauthenticated RESYNC-type frame costs no hashing. The
/// resync window derives its whole tag list on every such frame today (first
/// resync review, M3-F10), and `Session::expands` does not count that, so the
/// requirement is stated here by time: 200 RESYNC-type frames with an unknown
/// tag may cost at most 20 times what 200 DATA-type ones cost.
#[test]
fn an_unauthenticated_resync_type_frame_costs_no_hashing() {
    let (_rng, _si, _i, mut sr, mut r) = pair();
    let mut cost = |ty: u8| {
        let mut frame = vec![0xeeu8; 30];
        frame[0] = ty;
        let start = std::time::Instant::now();
        for n in 0..200u32 {
            frame[5..9].copy_from_slice(&n.to_be_bytes());
            assert_eq!(recv(&mut r, &mut sr, &frame), Ok(None));
        }
        start.elapsed()
    };
    let data = cost(0x01);
    let resync = cost(0x05);
    assert!(
        resync < data * 20,
        "200 unknown DATA frames {data:?}; 200 unknown RESYNC-type frames {resync:?}"
    );
}

// ------------------------------------------------------------ M-04 and F12

/// §7.4 step 4, mutation 5: with five entries under one tag only the first
/// four are tried, so the frame of the fifth does not open.
#[test]
fn m04_a_fifth_candidate_is_never_tried() {
    let bytes = |n: u8| {
        let mut entry = [n; 48];
        entry[44..48].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
        entry
    };
    let held: Vec<Entry> = (1..=5u8)
        .map(|n| Entry::from_bytes(&bytes(n), false))
        .collect();
    let refs: Vec<&Entry> = held.iter().collect();
    let fourth = data_under(&bytes(4), b"four");
    assert_eq!(
        open_frame(&refs, &fourth),
        Ok((3, FrameType::Data, b"four".to_vec()))
    );
    let fifth = data_under(&bytes(5), b"five");
    assert_eq!(open_frame(&refs, &fifth), Err(FailureId::M04));
    assert_eq!(open_frame(&refs[1..], &fifth).map(|opened| opened.0), Ok(3));
}

/// §7.4 step 4, §13 M-04 "Reject, silent, count; entries kept", through the
/// session: five held entries share a tag. The frame of the fifth costs four
/// AEAD trials, is counted, writes nothing and erases nothing.
#[test]
fn m04_the_session_tries_four_keeps_every_entry_and_counts() {
    let (mut rng, _si, _i, mut sr, r) = pair();
    drop(r);
    let bytes = |n: u8| {
        let mut entry = [n; 48];
        entry[44..48].copy_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
        entry
    };
    let rows: Vec<(u32, u32, [u8; 48])> = (1..=5u8)
        .map(|n| (0, 1000 + u32::from(n), bytes(n)))
        .collect();
    let crafted = with_skipped(hot(&sr), &rows);
    put_hot(&mut sr, &crafted);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    let writes = sr.medium().mutations();

    let fifth = data_under(&bytes(5), b"five");
    assert_eq!(recv_counted(&mut r, &mut sr, &fifth), (Ok(None), 1, 4));
    assert_eq!(r.diagnostics().aead_failures, 1);
    assert_eq!(sr.medium().mutations(), writes, "M-04 wrote to the store");
    assert_eq!(hot(&sr), crafted, "M-04 changed the stored state");

    // Every entry was kept: the first still opens its own frame, in one trial.
    let first = data_under(&bytes(1), b"one");
    assert_eq!(
        recv_counted(&mut r, &mut sr, &first),
        (Ok(Some(b"one".to_vec())), 1, 1)
    );
    // With the first one used, the fifth is now the fourth candidate.
    assert_eq!(
        recv_counted(&mut r, &mut sr, &fifth),
        (Ok(Some(b"five".to_vec())), 1, 4)
    );
    assert_eq!(r.diagnostics().aead_failures, 1);
}

/// A corrupted copy of a genuine frame is one trial and one count.
#[test]
fn f12_a_corrupted_copy_is_counted_once() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let mut bad = send(&mut i, &mut si, b"real").unwrap();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert_eq!(recv_counted(&mut r, &mut sr, &bad), (Ok(None), 1, 1));
    assert_eq!(
        r.diagnostics(),
        Diagnostics {
            aead_failures: 1,
            invalid_plaintexts: 0
        }
    );
}

// ------------------------------------------------------------------- M-05

/// §7.4 step 5, §13 M-05 "Drop; entry erased": the erasure is committed, so
/// the entry is gone from the store and after a reboot.
#[test]
fn f7_m05_erasure_is_committed() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let forged = seal_frame(
        Entry::from_bytes(&spec_entry(0, 0), false),
        &Plain::Resync(ResyncFields {
            epoch: 0,
            block: 1,
            ack_epoch: 0,
            ack_block: 0,
            capped: false,
        }),
    )
    .unwrap();
    assert!(contains(&hot(&sr), &spec_entry(0, 0)[..32]));
    assert_eq!(
        recv(&mut r, &mut sr, &forged),
        Err(CoreError::Reject(FailureId::M05))
    );
    assert!(!contains(&hot(&sr), &spec_entry(0, 0)[..32]));
    drop(r);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    let genuine = send(&mut i, &mut si, b"x").unwrap();
    assert_eq!(recv(&mut r, &mut sr, &genuine), Ok(None));
}

// ------------------------------------------------------------------- M-06

/// §13 M-06, every length and value the row lists, at the boundary on both
/// sides (mutations 9 and 18).
#[test]
fn m06_every_listed_plaintext_fault_is_refused() {
    let m06 = |ty, bytes: &[u8]| assert_eq!(Plain::parse(ty, bytes), Err(FailureId::M06));
    m06(FrameType::Data, &[]);
    assert!(Plain::parse(FrameType::Data, &[1]).is_ok());
    m06(FrameType::DataRk, &[0u8; 32]);
    assert!(Plain::parse(FrameType::DataRk, &[0u8; 33]).is_ok());
    let mut absorb = [0u8; 33];
    absorb[32] = 1;
    assert!(Plain::parse(FrameType::DataRk, &absorb).is_ok());
    absorb[32] = 2;
    m06(FrameType::DataRk, &absorb);
    m06(FrameType::Ack, &[0u8; 1]);
    m06(FrameType::Ack, &[0u8; 3]);
    assert!(Plain::parse(FrameType::Ack, &[0u8; 2]).is_ok());
    m06(FrameType::Chunk, &[0u8; 37]);
    assert!(Plain::parse(FrameType::Chunk, &[0u8; 38]).is_ok());
    m06(FrameType::Resync, &[0u8; 16]);
    m06(FrameType::Resync, &[0u8; 18]);
    let mut flags = [0u8; 17];
    assert!(Plain::parse(FrameType::Resync, &flags).is_ok());
    flags[16] = 1;
    assert!(Plain::parse(FrameType::Resync, &flags).is_ok());
    flags[16] = 2;
    m06(FrameType::Resync, &flags);
}

/// One codec unit per plaintext frame of §7.1: CHUNK, ACK and RESYNC round trip.
#[test]
fn m06_chunk_ack_and_resync_plaintexts_round_trip() {
    for plain in [
        Plain::Chunk {
            chunk: (0..40u8).collect(),
        },
        Plain::Ack { object_id: 0xbeef },
        Plain::Resync(ResyncFields {
            epoch: 0x0102_0304,
            block: 0x0506_0708,
            ack_epoch: 0x090a_0b0c,
            ack_block: 0x0d0e_0f10,
            capped: true,
        }),
    ] {
        let bytes = plain.encode();
        assert_eq!(Plain::parse(plain.frame_type(), &bytes).unwrap(), plain);
    }
    let resync = Plain::Resync(ResyncFields {
        epoch: 1,
        block: 2,
        ack_epoch: 3,
        ack_block: 4,
        capped: true,
    });
    assert_eq!(
        resync.encode(),
        [0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 1],
        "epoch, block, ack_epoch, ack_block as u32 big-endian, then flags"
    );
}

/// §7.4 step 6, §13 M-06 "Drop, count; entry erased" (mutation 12): an
/// authentic frame with an invalid plaintext delivers nothing, is counted, and
/// its entry cannot open the genuine frame afterwards, also after a reboot.
#[test]
fn m06_drop_erases_the_entry_and_counts() {
    let (mut rng, mut si, mut i, mut sr, mut r) = pair();
    let empty = data_under(&spec_entry(0, 0), b"");
    assert_eq!(empty.len(), 21);
    assert_eq!(recv(&mut r, &mut sr, &empty), Ok(None));
    assert_eq!(
        r.diagnostics(),
        Diagnostics {
            aead_failures: 0,
            invalid_plaintexts: 1
        }
    );
    assert!(!contains(&hot(&sr), &spec_entry(0, 0)[..32]));
    let genuine = send(&mut i, &mut si, b"x").unwrap();
    assert_eq!(recv(&mut r, &mut sr, &genuine), Ok(None));
    drop(r);
    let mut sr = reboot(sr, &mut rng);
    let mut r = reload(&sr);
    assert_eq!(recv(&mut r, &mut sr, &genuine), Ok(None));
    let next = send(&mut i, &mut si, b"y").unwrap();
    assert_eq!(recv(&mut r, &mut sr, &next), Ok(Some(b"y".to_vec())));
}

// ------------------------------------------------------------------- M-09

/// §7.4 step 7, §13 M-09, mutation 4: whichever store mutation of the commit
/// fails, no body is returned and the error is M-09.
#[test]
fn m09_no_body_when_any_part_of_the_commit_fails() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frame = send(&mut i, &mut si, b"x").unwrap();
    let before = sr.medium().mutations();
    assert!(recv(&mut r, &mut sr, &frame).unwrap().is_some());
    let per_receive = sr.medium().mutations() - before;
    assert!(per_receive >= 2, "a commit is more than one store mutation");
    for k in 0..per_receive {
        let (_rng, mut si, mut i, mut sr, mut r) = pair();
        let frame = send(&mut i, &mut si, b"x").unwrap();
        let n = sr.medium().mutations();
        sr.medium_mut().fail_at(n + k, false);
        assert_eq!(
            recv(&mut r, &mut sr, &frame),
            Err(CoreError::Reject(FailureId::M09)),
            "failure at mutation {k} of {per_receive}"
        );
    }
}

// --------------------------------------------------------------- F6: Halted

/// §10.3 "no frame is sent or accepted", §9.2 row Halted: nothing is looked
/// up, written or erased, so the frame is still good if the status changes.
#[test]
fn f6_a_halted_or_lost_session_accepts_nothing_and_changes_nothing() {
    for status in [SessionStatus::Halted, SessionStatus::Lost] {
        let (_rng, mut si, mut i, mut sr, mut r) = pair();
        let frame = send(&mut i, &mut si, b"x").unwrap();
        let (record, writes) = (hot(&sr), sr.medium().mutations());
        r.set_status(status);
        assert_eq!(
            recv_counted(&mut r, &mut sr, &frame),
            (Err(CoreError::Halted), 0, 0)
        );
        assert_eq!(sr.medium().mutations(), writes);
        assert_eq!(hot(&sr), record);
        r.set_status(SessionStatus::Paired);
        assert_eq!(recv(&mut r, &mut sr, &frame), Ok(Some(b"x".to_vec())));
    }
}

/// §7.4 step 7 promotes a Pending session, so Pending does accept.
#[test]
fn f6_a_pending_session_still_accepts() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frame = send(&mut i, &mut si, b"x").unwrap();
    r.set_status(SessionStatus::Pending);
    assert_eq!(recv(&mut r, &mut sr, &frame), Ok(Some(b"x".to_vec())));
}

// ------------------------------------------------- look-ahead, stored/derived

/// §7.5 look-ahead and jump cap: a frame of block b+2 matches no tag and costs
/// no hashing; a frame of block b+1 is accepted and moves b.
#[test]
fn lookahead_recognises_block_b_plus_1_and_nothing_beyond() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..65u8)
        .map(|n| send(&mut i, &mut si, &[n]).unwrap())
        .collect();
    let (hashes, writes) = (r.expands(), sr.medium().mutations());
    assert_eq!(recv_counted(&mut r, &mut sr, &frames[64]), (Ok(None), 1, 0));
    assert_eq!(r.expands(), hashes, "an unrecognised frame caused hashing");
    assert_eq!(sr.medium().mutations(), writes);
    assert_eq!(recv(&mut r, &mut sr, &frames[63]), Ok(Some(vec![63])));
    // b is now 1: one new block (32 entries and the next block key) was derived.
    assert_eq!(r.expands(), hashes + 33);
    assert_eq!(recv(&mut r, &mut sr, &frames[64]), Ok(Some(vec![64])));
}

/// §7.5 "Stored versus derived", §7.2 erasure: the hot record holds the unused
/// entries of block b and BK_(b+1), and neither a used entry, nor an entry of
/// block b+1, nor BK_(b+2), nor the key of an entered block.
#[test]
fn stored_record_holds_block_b_and_the_next_block_key_only() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..34u8)
        .map(|n| send(&mut i, &mut si, &[n]).unwrap())
        .collect();
    let key = |j, n| spec_entry(j, n)[..32].to_vec();
    let record = hot(&sr);
    assert!(contains(&record, &key(0, 0)) && contains(&record, &key(0, 31)));
    assert!(contains(&record, &block_key(1)), "BK_(b+1) is stored");
    assert!(!contains(&record, &block_key(0)), "BK_b is erased on entry");
    assert!(!contains(&record, &key(1, 0)), "block b+1 is RAM only");
    assert!(!contains(&record, &block_key(2)), "BK_(b+2) is RAM only");

    assert_eq!(recv(&mut r, &mut sr, &frames[3]), Ok(Some(vec![3])));
    let record = hot(&sr);
    assert!(!contains(&record, &key(0, 3)), "a used entry is erased");
    assert!(contains(&record, &key(0, 4)));

    // Accepting entry (1, 1) sets b := 1.
    assert_eq!(recv(&mut r, &mut sr, &frames[33]), Ok(Some(vec![33])));
    let record = hot(&sr);
    assert!(!contains(&record, &key(1, 1)));
    assert!(contains(&record, &key(1, 0)), "the new block b is stored");
    assert!(
        contains(&record, &block_key(2)),
        "the new BK_(b+1) is stored"
    );
    assert!(!contains(&record, &block_key(1)) && !contains(&record, &block_key(3)));
    assert!(!contains(&record, &key(2, 0)));
    assert!(
        contains(&record, &key(0, 4)),
        "old block b entries are skipped keys"
    );
}

// ---------------------------------------------------------------- F9: audit

/// The audit hook reports each seal and each accepted open with the direction,
/// epoch, counter `n = 32 j + i` and SHA-256 digests of the entry and frame.
#[test]
fn f9_sealed_and_opened_events_name_the_entry_used() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let mut sent = Events::default();
    let frames: Vec<Vec<u8>> = (0..34u8)
        .map(|n| {
            i.send::<_, SeqEntropy>(&mut si, &[n], &mut sent, None)
                .unwrap()
        })
        .collect();
    let sealed: Vec<AuditEvent> = sent
        .all
        .iter()
        .copied()
        .filter(|event| matches!(event, AuditEvent::Sealed { .. }))
        .collect();
    assert_eq!(sealed.len(), 34);
    for (n, event) in sealed.iter().enumerate() {
        let (j, index) = (
            u32::try_from(n / 32).unwrap(),
            u8::try_from(n % 32).unwrap(),
        );
        assert_eq!(
            *event,
            AuditEvent::Sealed {
                session: fp(2),
                dir: Dir::I2R,
                epoch: 0,
                counter: u32::try_from(n).unwrap(),
                resync: false,
                entry_digest: sha256(&[&spec_entry(j, index)]),
                frame_digest: sha256(&[&frames[n]]),
            },
            "frame {n}"
        );
    }
    let mut got = Events::default();
    for n in [33usize, 2, 2] {
        let _ = r.recv::<_, SeqEntropy>(&mut sr, &frames[n], &mut got, None);
    }
    let opened: Vec<AuditEvent> = got
        .all
        .iter()
        .copied()
        .filter(|event| matches!(event, AuditEvent::Opened { .. }))
        .collect();
    let expect = |counter: u32, j: u32, index: u8| AuditEvent::Opened {
        session: fp(1),
        dir: Dir::I2R,
        epoch: 0,
        counter,
        resync: false,
        reopen_of_kept: false,
        entry_digest: sha256(&[&spec_entry(j, index)]),
    };
    // Entry (1, 1) in the look-ahead, then entry (0, 2) as a skipped key; the
    // replay opens nothing.
    assert_eq!(opened, vec![expect(33, 1, 1), expect(2, 0, 2)]);
}

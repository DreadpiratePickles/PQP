//! M2 fixes, sending side and stored state: specification §7.2, §7.3, §7.5,
//! §12 and §13 M-08, M-10, S-02. Each test names the finding or mutation it pins.
#![forbid(unsafe_code)]

mod m2_support;

use cairn_core::chain::{ENTRIES_PER_BLOCK, MAX_BLOCK};
use cairn_core::codec::{decode_cold, decode_hot, epoch0_hot_bound};
use cairn_core::{
    fast_link_record, next_fast_link, split_fast_link, CoreError, Entry, EntryRef, FailureId,
    NoAudit, Plain, RecvChain, SendChain, Skipped, FAST_LINK_BATCH,
};
use cairn_primitives::SecretBytes;
use cairn_store::SessionStatus;
use m2_support::*;

const S02: CoreError = CoreError::Reject(FailureId::S02);

// ------------------------------------------------------------- F4: the lease

/// §7.3 step 2, §7.5 counter lease: when power fails after the first of the
/// two commits of a block's first frame, the store already holds
/// `send_lease = j + 1`, so the sender resumes at block j + 1. Without the
/// lease write it would resume at block j.
#[test]
fn f4_the_lease_of_a_later_block_is_stored_before_the_block_is_entered() {
    for block in [1u32, 2] {
        let (mut rng, mut si, mut i, _sr, _r) = pair();
        send(&mut i, &mut si, b"a").unwrap();
        let before = si.medium().mutations();
        send(&mut i, &mut si, b"a").unwrap();
        let per_commit = si.medium().mutations() - before;
        for _ in 2..(block * 32) {
            send(&mut i, &mut si, b"a").unwrap();
        }
        // The next send enters `block`: its first commit is the lease.
        let n = si.medium().mutations();
        si.medium_mut().fail_at(n + per_commit, false);
        assert_eq!(
            send(&mut i, &mut si, b"lost"),
            Err(CoreError::Reject(FailureId::M08))
        );
        drop(i);
        let mut si = reboot(si, &mut rng);
        let mut i = reload(&si);
        let frame = send(&mut i, &mut si, b"b").unwrap();
        assert_eq!(
            &frame[1..5],
            &tag_of(block + 1, 0),
            "resumes at block {}",
            block + 1
        );
    }
}

/// §7.5: a reboot costs at most the rest of the block, and nothing when the
/// block was finished: after exactly 32 frames the sender resumes at (1, 0).
#[test]
fn f4_a_finished_block_costs_no_counter_at_boot() {
    let (mut rng, mut si, mut i, _sr, _r) = pair();
    for _ in 0..32 {
        send(&mut i, &mut si, b"a").unwrap();
    }
    drop(i);
    let mut si = reboot(si, &mut rng);
    let mut i = reload(&si);
    let frame = send(&mut i, &mut si, b"b").unwrap();
    assert_eq!(&frame[1..5], &tag_of(1, 0));
}

// ------------------------------------------------------- F3 and M-10: refusals

/// §7.6 Send cap with A = 0: block 239 may be entered, block 240 may not, and
/// the refusal changes nothing in RAM or in the store (§13 M-10 "None").
#[test]
fn f3_the_cap_is_block_240_and_a_refusal_changes_nothing() {
    let (mut rng, mut si, i, _sr, _r) = pair();
    drop(i);
    let fresh = hot(&si);
    let record = hot_with_spent_block(&fresh, 238, 239);
    put_hot(&mut si, &record);
    let mut si = reboot(si, &mut rng);
    let mut i = reload(&si);
    assert!(
        send(&mut i, &mut si, b"last block").is_ok(),
        "block 239 = A + 239"
    );

    let record = hot_with_spent_block(&fresh, 239, 240);
    put_hot(&mut si, &record);
    let mut i = reload(&si);
    let writes = si.medium().mutations();
    for _ in 0..3 {
        assert_eq!(send(&mut i, &mut si, b"too far"), Err(CoreError::Capped));
    }
    assert_eq!(
        si.medium().mutations(),
        writes,
        "a capped send wrote to the store"
    );
    assert_eq!(hot(&si), record);
}

/// §7.2 counter maximum through the session, §13 M-10: a chain that has used
/// block 2^19 - 1 refuses to send, changes nothing, and still loads.
#[test]
fn m10_a_spent_chain_refuses_to_send_and_changes_nothing() {
    let (mut rng, mut si, i, _sr, _r) = pair();
    drop(i);
    let record = hot_with_spent_block(&hot(&si), BLOCK_LIMIT - 1, BLOCK_LIMIT);
    put_hot(&mut si, &record);
    let mut si = reboot(si, &mut rng);
    let mut i = reload(&si);
    let writes = si.medium().mutations();
    assert_eq!(
        send(&mut i, &mut si, b"x"),
        Err(CoreError::Reject(FailureId::M10))
    );
    assert_eq!(si.medium().mutations(), writes);
    assert_eq!(hot(&si), record);
}

/// §7.3 step 1, §13 M-10: Halted, Lost and Pending refuse before any change.
#[test]
fn m10_halted_lost_and_pending_refuse_to_send() {
    for (status, error) in [
        (SessionStatus::Halted, CoreError::Halted),
        (SessionStatus::Lost, CoreError::Halted),
        (SessionStatus::Pending, CoreError::Pending),
    ] {
        let (_rng, mut si, mut i, _sr, _r) = pair();
        let (record, writes) = (hot(&si), si.medium().mutations());
        i.set_status(status);
        assert_eq!(send(&mut i, &mut si, b"x"), Err(error));
        assert_eq!(
            i.take_resync::<_, SeqEntropy>(&mut si, &mut NoAudit),
            Err(error)
        );
        assert_eq!(si.medium().mutations(), writes);
        assert_eq!(hot(&si), record);
    }
}

/// The chain's own limit (mutation 10), and `skip_to_next_block` at the end.
#[test]
fn m10_the_chain_stops_at_block_2_pow_19_without_changing() {
    assert_eq!(MAX_BLOCK, BLOCK_LIMIT);
    let last = BLOCK_LIMIT - 1;
    let mut chain = SendChain::restored(
        0,
        last,
        0,
        Vec::new(),
        SecretBytes::new([1; 32]),
        false,
        last,
    );
    assert_eq!(chain.next_position(), Ok((last, 0, true)));
    chain.next_entry().unwrap();
    assert_eq!(chain.next_position(), Ok((last, 1, false)));
    assert_eq!(chain.send_lease(), BLOCK_LIMIT);
    chain.skip_to_next_block().unwrap();
    assert_eq!(chain.position(), (0, BLOCK_LIMIT, 0));
    for _ in 0..2 {
        assert_eq!(
            chain.next_position(),
            Err(CoreError::Reject(FailureId::M10))
        );
        assert_eq!(
            chain.next_entry().map(|_| ()),
            Err(CoreError::Reject(FailureId::M10))
        );
        assert_eq!(
            chain.skip_to_next_block(),
            Err(CoreError::Reject(FailureId::M10))
        );
        assert_eq!(chain.position(), (0, BLOCK_LIMIT, 0));
    }
}

// -------------------------------------------------------- erasure when used

/// §7.2 "Each entry is erased when used", §7.3 step 4: after a send the hot
/// record holds neither the entry used nor the key of the entered block.
#[test]
fn a_sent_entry_and_the_entered_block_key_leave_the_store() {
    let (_rng, mut si, mut i, _sr, _r) = pair();
    let key = |j, n| spec_entry(j, n)[..32].to_vec();
    assert!(contains(&hot(&si), &block_key(0)), "before the first send");
    send(&mut i, &mut si, b"a").unwrap();
    let record = hot(&si);
    assert!(!contains(&record, &key(0, 0)), "the used entry");
    assert!(
        !contains(&record, &block_key(0)),
        "BK_0 after entering block 0"
    );
    assert!(contains(&record, &key(0, 1)) && contains(&record, &block_key(1)));
    for _ in 1..32 {
        send(&mut i, &mut si, b"a").unwrap();
    }
    let record = hot(&si);
    assert!(!(0..32).any(|n| contains(&record, &key(0, n))));
    assert!(contains(&record, &block_key(1)));
}

// ------------------------------------------------------------- F10: decoding

/// §13 S-02: every impossible count, flag, position and length is refused.
#[test]
fn f10_impossible_hot_records_are_refused() {
    let (_, _fresh_store, _, _, _) = pair();
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..40u8)
        .map(|n| send(&mut i, &mut si, &[n]).unwrap())
        .collect();
    // Receiver record: 31 stored entries of block 1, 31 skipped entries.
    recv(&mut r, &mut sr, &frames[0]).unwrap();
    recv(&mut r, &mut sr, &frames[32]).unwrap();
    let good = hot(&sr);
    assert!(decode_hot(&good).is_ok());
    let refused = |what: &str, edit: &dyn Fn(&mut Vec<u8>)| {
        let mut bad = good.clone();
        edit(&mut bad);
        assert_eq!(decode_hot(&bad).err(), Some(S02), "{what}");
    };
    // Receive chain: epoch at 48, b at 52, BK at 56, count at 88, rows of 49 from 89.
    let (count, rows) = (88usize, 89usize);
    assert_eq!(good[count], 31);
    assert_eq!(
        good[rows], 1,
        "first stored index after entry (1,0) was used"
    );
    let skipped = rows + 31 * 49;
    assert_eq!(good[skipped], 31);
    refused("version 0", &|b| b[0] = 0);
    refused("version 2", &|b| b[0] = 2);
    refused("trailing byte", &|b| b.push(0));
    refused("one byte short", &|b| {
        b.pop();
    });
    refused("sending index without an entered block", &|b| {
        b[at::SEND_INDEX] = 1
    });
    refused("sending block beyond 2^19", &|b| {
        b[at::SEND_BLOCK..at::SEND_BLOCK + 4].copy_from_slice(&(BLOCK_LIMIT + 1).to_be_bytes());
    });
    refused("lease beyond 2^19", &|b| {
        b[at::SEND_LEASE..at::SEND_LEASE + 4].copy_from_slice(&(BLOCK_LIMIT + 1).to_be_bytes());
    });
    refused("33 sending entries", &|b| b[at::SEND_COUNT] = 33);
    refused("receive block 2^19", &|b| {
        b[52..56].copy_from_slice(&BLOCK_LIMIT.to_be_bytes());
    });
    refused("33 stored entries", &|b| b[count] = 33);
    refused("stored index 32", &|b| b[rows + 30 * 49] = 32);
    refused("stored index repeated", &|b| b[rows + 49] = 1);
    refused("stored indexes out of order", &|b| b[rows] = 9);
    refused("65 skipped entries", &|b| b[skipped] = 65);
    // 65 well-formed rows: only the bound on the count refuses this one.
    let rows: Vec<(u32, u32, [u8; 48])> = (0..65u32).map(|n| (0, n, [7u8; 48])).collect();
    let fresh = hot(&_fresh_store);
    assert_eq!(
        decode_hot(&with_skipped(fresh.clone(), &rows[..64])).err(),
        None
    );
    assert_eq!(decode_hot(&with_skipped(fresh, &rows)).err(), Some(S02));
    refused("skipped counter 2^24", &|b| {
        b[skipped + 5..skipped + 9].copy_from_slice(&(1u32 << 24).to_be_bytes());
    });
    refused("skipped position held twice", &|b| {
        let first: Vec<u8> = b[skipped + 1..skipped + 9].to_vec();
        b[skipped + 57..skipped + 65].copy_from_slice(&first);
    });

    // Sender record: block 1 entered, 8 entries used, 24 held.
    let good = hot(&si);
    assert_eq!((good[at::SEND_INDEX], good[at::SEND_COUNT]), (8, 24));
    let refused = |what: &str, edit: &dyn Fn(&mut Vec<u8>)| {
        let mut bad = good.clone();
        edit(&mut bad);
        assert_eq!(decode_hot(&bad).err(), Some(S02), "{what}");
    };
    refused("entered flag 2", &|b| b[at::SEND_ENTERED] = 2);
    refused("entered flag 0 with entries held", &|b| {
        b[at::SEND_ENTERED] = 0
    });
    refused("index and entry count add up to 33", &|b| {
        b[at::SEND_INDEX] = 9
    });
    // M2R-5: the sum must be exactly 32, not at most 32.
    refused("index and entry count add up to 31", &|b| {
        b[at::SEND_INDEX] = 7
    });
    refused("one entry fewer than the index implies", &|b| {
        b[at::SEND_COUNT] = 23;
        b.drain(at::SEND_COUNT + 1..at::SEND_COUNT + 49);
    });
    refused("entered block 2^19", &|b| {
        b[at::SEND_BLOCK..at::SEND_BLOCK + 4].copy_from_slice(&BLOCK_LIMIT.to_be_bytes());
    });
}

/// The cold record is as strict.
#[test]
fn f10_impossible_cold_records_are_refused() {
    let (_rng, si, _i, _sr, _r) = pair();
    let good = si.load_session(0).unwrap().1;
    assert!(decode_cold(&good).is_ok());
    for (what, edit) in [
        (
            "version 2",
            &(|b: &mut Vec<u8>| b[0] = 2) as &dyn Fn(&mut Vec<u8>),
        ),
        ("role 2", &|b: &mut Vec<u8>| b[1] = 2),
        ("trailing byte", &|b: &mut Vec<u8>| b.push(0)),
        ("one byte short", &|b: &mut Vec<u8>| {
            b.pop();
        }),
    ] {
        let mut bad = good.clone();
        edit(&mut bad);
        assert_eq!(decode_cold(&bad).err(), Some(S02), "{what}");
    }
}

/// R9: no truncation and no single-byte change of a valid hot record makes
/// the decoder, or the chains it returns, panic.
#[test]
fn f10_no_damaged_record_panics_in_the_decoder_or_afterwards() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..34u8)
        .map(|n| send(&mut i, &mut si, &[n]).unwrap())
        .collect();
    recv(&mut r, &mut sr, &frames[33]).unwrap();
    let good = hot(&sr);
    let exercise = |bytes: &[u8]| {
        let Ok(mut parts) = decode_hot(bytes) else {
            return;
        };
        let _ = parts.send.next_position();
        let _ = parts.send.next_entry();
        let _ = parts.send.skip_to_next_block();
        // One entry of block b, then one of the look-ahead (which moves b).
        let held = parts.recv.tags();
        for (_, reference) in held.first().into_iter().chain(held.last()) {
            let _ = parts.recv.take(*reference, &mut parts.skipped);
        }
        let _ = parts.recv.jump_to(u32::MAX, &mut parts.skipped);
        let _ = parts.recv.jump_to(BLOCK_LIMIT - 1, &mut parts.skipped);
    };
    for len in 0..good.len() {
        exercise(&good[..len]);
    }
    for at in 0..120.min(good.len()) {
        for value in [0u8, 1, 2, 31, 32, 33, 64, 65, 0x7f, 0x80, 0xff] {
            let mut bad = good.clone();
            bad[at] = value;
            exercise(&bad);
        }
    }
}

/// `RecvChain::restored` is public: it refuses what the decoder refuses.
#[test]
fn f10_restored_receive_chain_checks_its_parts() {
    let entry = || Entry::from_bytes(&[7u8; 48], false);
    let key = || SecretBytes::new([1u8; 32]);
    let s02 = |chain: Result<RecvChain, CoreError>| assert_eq!(chain.err(), Some(S02));
    s02(RecvChain::restored(0, 0, vec![entry()], vec![], key()));
    s02(RecvChain::restored(0, 0, vec![], vec![0], key()));
    s02(RecvChain::restored(
        0,
        0,
        vec![entry(), entry()],
        vec![3, 3],
        key(),
    ));
    s02(RecvChain::restored(
        0,
        0,
        vec![entry(), entry()],
        vec![4, 3],
        key(),
    ));
    s02(RecvChain::restored(0, 0, vec![entry()], vec![32], key()));
    s02(RecvChain::restored(0, BLOCK_LIMIT, vec![], vec![], key()));
    // The last block has no look-ahead (§7.2: j < 2^19), so b cannot pass it.
    let mut chain =
        RecvChain::restored(0, BLOCK_LIMIT - 1, vec![entry()], vec![31], key()).unwrap();
    assert_eq!(chain.tags().len(), 1);
    let mut skipped = Skipped::new();
    assert_eq!(
        chain
            .take(EntryRef { ahead: 1, index: 0 }, &mut skipped)
            .err(),
        Some(CoreError::Reject(FailureId::M03))
    );
    let last = EntryRef {
        ahead: 0,
        index: 31,
    };
    assert!(chain.take(last, &mut skipped).is_ok());
    assert!(chain.take(last, &mut skipped).is_err(), "taken once");
    assert_eq!(chain.current_block(), BLOCK_LIMIT - 1);
}

/// The §8 size terms this milestone owns: the fullest hot record the session
/// can write is within `epoch0_hot_bound()`, and its length is the sum of its parts.
#[test]
fn the_fullest_hot_record_is_within_the_bound() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();
    let frames: Vec<Vec<u8>> = (0..98u8)
        .map(|n| send(&mut i, &mut si, &[n]).unwrap())
        .collect();
    // Accept only the first frame of blocks 1, 2 and 3: 32 + 31 + 31 unused
    // entries pass through the skipped window, which keeps 64.
    for n in [32usize, 64, 96] {
        recv(&mut r, &mut sr, &frames[n]).unwrap();
    }
    // The receiver has sent one frame too, so it holds 31 sending entries.
    send(&mut r, &mut sr, b"back").unwrap();
    let record = hot(&sr);
    let per_block = usize::from(ENTRIES_PER_BLOCK);
    // version; sending chain 47 + 31 entries of 48; receive chain 41 + 31
    // entries of 1 + 48; skipped count and 64 rows of 4 + 4 + 48.
    let expected = 1 + 47 + (per_block - 1) * 48 + 41 + (per_block - 1) * 49 + 1 + 64 * 56;
    assert_eq!(record.len(), expected);
    assert!(record.len() <= epoch0_hot_bound());
    let parts = decode_hot(&record).unwrap();
    assert_eq!(parts.skipped.len(), 64);
}

// --------------------------------------------------------------- F13: fast link

/// §12 fast link record: the reader hands back at most `FAST_LINK_BATCH`
/// frames per call and says where to continue; one record is read without a list.
#[test]
fn f13_the_fast_link_reader_is_bounded_and_resumable() {
    let mut stream = Vec::new();
    for n in 0..40u8 {
        stream.extend_from_slice(&fast_link_record(&[n]).unwrap());
    }
    stream.extend_from_slice(&[0, 9, 1]); // a partial record
    let (first, used) = split_fast_link(&stream).unwrap();
    assert_eq!(first.len(), FAST_LINK_BATCH);
    assert_eq!(used, FAST_LINK_BATCH * 3);
    let mut seen: Vec<u8> = first.iter().map(|frame| frame[0]).collect();
    let mut at = used;
    loop {
        let (frames, used) = split_fast_link(&stream[at..]).unwrap();
        if frames.is_empty() {
            break;
        }
        seen.extend(frames.iter().map(|frame| frame[0]));
        at += used;
    }
    assert_eq!(seen, (0..40u8).collect::<Vec<u8>>());
    assert_eq!(at, 120, "the partial record is left unconsumed");

    assert_eq!(next_fast_link(&[]), Ok(None));
    assert_eq!(next_fast_link(&[0]), Ok(None));
    assert_eq!(next_fast_link(&[0, 2, 7]), Ok(None));
    assert_eq!(
        next_fast_link(&[0, 2, 7, 8, 9]),
        Ok(Some((&[7u8, 8][..], 4)))
    );
    assert_eq!(
        next_fast_link(&[0, 0, 7]),
        Err(CoreError::Reject(FailureId::M01))
    );
    assert_eq!(
        fast_link_record(b""),
        Err(CoreError::Reject(FailureId::M01))
    );
    assert_eq!(
        fast_link_record(&vec![0u8; 65536]),
        Err(CoreError::BodyTooLong)
    );
    assert_eq!(fast_link_record(&vec![0u8; 65535]).unwrap().len(), 65537);
}

// ------------------------------------------------------------------ F14

/// A plaintext never prints its body, and the block-key comparison answers
/// for the whole key.
#[test]
fn f14_plaintext_debug_is_redacted_and_the_key_comparison_is_exact() {
    let shown = format!(
        "{:?} {:?} {:?}",
        Plain::Data {
            body: vec![0xab; 5]
        },
        Plain::DataRk {
            ratchet_pk: [0xcd; 32],
            absorb: true,
            body: vec![0xab; 6]
        },
        Plain::Chunk {
            chunk: vec![0xab; 38]
        },
    );
    assert_eq!(shown, "Data(5 bytes) DataRk(6 bytes) Chunk(38 bytes)");
    assert!(!shown.contains("171") && !shown.contains("205"));

    let chain = SendChain::new(0, SecretBytes::new([7u8; 32]));
    assert!(chain.holds_block_key(&[7u8; 32]));
    for at in [0usize, 15, 31] {
        let mut other = [7u8; 32];
        other[at] ^= 0x80;
        assert!(!chain.holds_block_key(&other), "differs at byte {at}");
    }
}

// ------------------------------------------------------------------ F15

/// §7.6 Receiver window: resync tags are held "for j from w to b + 256", so an
/// authenticated RESYNC may announce block b + 256; "at most 255" Expand calls
/// walk there. Block b + 257 is outside the window and changes nothing.
#[test]
fn f15_a_resync_jump_reaches_the_whole_window() {
    let mut skipped = Skipped::new();
    let mut chain = RecvChain::new(0, SecretBytes::new(block_key(0))).unwrap();
    let before = chain.expands();
    assert_eq!(
        chain.jump_to(257, &mut skipped),
        Err(CoreError::Reject(FailureId::M07))
    );
    assert_eq!(
        (chain.current_block(), chain.expands(), skipped.len()),
        (0, before, 0)
    );
    assert_eq!(chain.jump_to(256, &mut skipped), Ok(()));
    assert_eq!(chain.current_block(), 256);
    // From BK_2: 254 steps to BK_256, then blocks 256 and 257 (33 each).
    assert_eq!(chain.expands() - before, 254 + 33 + 33);
    assert!(
        chain.expands() - before - 66 <= 255,
        "the walk is at most 255 Expand calls"
    );
    let tags: Vec<[u8; 4]> = chain.tags().iter().map(|(tag, _)| *tag).collect();
    assert_eq!(tags[0], tag_of(256, 0));
    assert_eq!(tags[63], tag_of(257, 31));
    assert_eq!(
        skipped.len(),
        64,
        "the old blocks b and b+1 became skipped keys"
    );
}

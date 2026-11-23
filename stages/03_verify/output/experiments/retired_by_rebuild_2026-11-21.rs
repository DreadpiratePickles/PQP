//! Tests retired by the rebuild of M3 to M5 (plan `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md`,
//! section 1.9, task C0, controller's rulings Q-2). Kept for the record; no target builds this file.
//! Each entry names the unit that keeps its property.

// ---- crates/cairn-core/tests/m2_send_and_state.rs :: f10_impossible_hot_records_are_refused
// replaced by: f0-hot-v2-strict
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

// ---- crates/cairn-core/tests/m2_send_and_state.rs :: f10_impossible_cold_records_are_refused
// replaced by: f0-cold-v2-strict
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

// ---- crates/cairn-core/tests/m2_send_and_state.rs :: the_fullest_hot_record_is_within_the_bound
// replaced by: f0-hot-bound-fullest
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

// ---- crates/cairn-core/tests/review_m2.rs :: e15_body_length_boundary
// replaced by: f0-epoch0-send-body-limit, m2-receiver-accepts-data-body-to-frame-limit, m4-body-limit-is-uniform, m4-long-body-refused-without-state-change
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

// ---- crates/cairn-core/tests/review_m2_fix.rs :: v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted
// replaced by: as e15; its "one byte over, no lookup" half is kept by m2-s13-m-01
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

// ---- crates/cairn-core/tests/review_m2_fix.rs :: v04_cap_boundary_follows_the_acknowledged_block
// replaced by: m3-capped-is-derived-from-stored-state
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

// ---- crates/cairn-core/tests/resync.rs :: m3_send_cap_and_fresh_headroom
// replaced by: m3-send-cap, m3-fresh-resync-headroom
#[test]
fn m3_send_cap_and_fresh_headroom() {
    let mut send = ResyncSend::new();
    assert!(send.may_enter(239, false));
    assert!(!send.may_enter(240, false));
    assert!(send.may_enter(255, true));
    assert!(!send.may_enter(256, true));
    send.on_peer_ack(0, 10, 0);
    assert_eq!(send.ack_floor(), 10);
    assert!(send.may_enter(249, false));
    assert!(!send.may_enter(250, false));
    assert!(send.may_enter(265, true));
    assert!(!send.may_enter(266, true));
    send.on_peer_ack(1, 100, 0);
    assert_eq!(send.ack_floor(), 10);
}

// ---- crates/cairn-core/tests/resync.rs :: m3_rules_boot_quiet_stale_hello_capped_reply_behind
// replaced by: M3 rule units (a) to (g)
#[test]
fn m3_rules_boot_quiet_stale_hello_capped_reply_behind() {
    let mut send = ResyncSend::new();
    assert_eq!(send.due(true, false, 0), Some(ResyncRule::QuietBlock));
    assert_eq!(send.due(true, true, 0), None);
    send.mark_boot();
    assert_eq!(send.due(true, false, 0), Some(ResyncRule::Boot));
    assert_eq!(send.due(false, false, 0), None);
    send.note_sent(ResyncRule::Boot, 3, b"boot".to_vec());
    assert_eq!(send.last_report(), 3);
    send.mark_hello();
    assert_eq!(send.due(true, true, 0), Some(ResyncRule::Hello));
    send.note_sent(ResyncRule::Hello, 3, b"hello".to_vec());
    assert_eq!(send.due(false, true, 67), Some(ResyncRule::ReportStale));
    send.note_sent(ResyncRule::ReportStale, 9, b"stale".to_vec());
    assert_eq!(send.due(false, true, 9), None);
    send.mark_capped();
    assert!(send.is_capped());
    assert_eq!(send.flag_byte(), 1);
    assert_eq!(send.due(false, true, 0), Some(ResyncRule::Capped));
    send.note_sent(ResyncRule::Capped, 9, b"cap".to_vec());
    assert_eq!(send.retransmit(), Some(b"cap".as_slice()));
    assert_eq!(send.flag_byte(), 1);
    send.mark_reply();
    assert_eq!(send.due(false, true, 0), Some(ResyncRule::Reply));
    send.note_sent(ResyncRule::Reply, 9, b"reply".to_vec());
    assert_eq!(send.retransmit(), Some(b"reply".as_slice()));
    send.note_peer_behind(10, 8, true);
    assert_eq!(send.due(true, true, 0), Some(ResyncRule::PeerBehind));
    send.note_sent(ResyncRule::PeerBehind, 9, b"g".to_vec());
    assert_eq!(send.due(true, true, 0), None);
    send.note_peer_behind(10, 9, false);
    assert_eq!(send.due(true, true, 0), None);
    send.relax_cap(send.ack_floor() + 239);
    assert!(!send.is_capped());
    assert_eq!(send.flag_byte(), 0);
}

// ---- crates/cairn-core/tests/resync.rs :: m3_window_bounds_kept_entry_and_older_finds_nothing
// replaced by: m3-window-bounds, m3-kept-entry-reopens-and-changes-nothing
#[test]
fn m3_window_bounds_kept_entry_and_older_finds_nothing() {
    let mut window = ResyncWindow::new(0, rsk());
    assert_eq!(window.floor(), 1);
    let tags = window.tags();
    assert_eq!(tags.len(), 256);
    assert_eq!(tags.first().unwrap().1, 1);
    assert_eq!(tags.last().unwrap().1, 256);
    assert_eq!(window.accept(1), ResyncAccept::Fresh);
    assert_eq!(window.accept(1), ResyncAccept::RetransmissionOfKept);
    assert_eq!(window.accept(0), ResyncAccept::Unknown);
    assert_eq!(window.accept(300), ResyncAccept::Unknown);
    window.drop_kept();
    assert_eq!(window.accept(1), ResyncAccept::Unknown);
    assert_eq!(window.kept_block(), None);
    window.set_receive_block(20);
    assert!(window.floor() >= 21);
}

// ---- crates/cairn-core/tests/resync.rs :: m3_boot_resync_and_bad_epoch_is_m07
// replaced by: m3-s13-m-07, m3-boot-resync-sealed-at-load
#[test]
fn m3_boot_resync_and_bad_epoch_is_m07() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut store = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let secret = [0x5a; 32];
    let initiator = Session::establish(
        &mut store,
        0,
        [2; 32],
        SessionSeed {
            role: Role::I,
            s0: SecretBytes::new(secret),
            th: [0x11; 32],
            fp_i: [1; 32],
            fp_r: [2; 32],
        },
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    drop(initiator);
    let mut reloaded = Session::reload(&store, 0, MESHTASTIC).unwrap();
    let frame = reloaded
        .take_resync::<_, SeqEntropy>(&mut store, &mut NoAudit)
        .unwrap()
        .expect("boot resync");
    assert_eq!(frame[0], 0x05);
    assert_ne!(frame[0], 0x01);
    let mut responder = Session::establish(
        &mut store,
        1,
        [1; 32],
        SessionSeed {
            role: Role::R,
            s0: SecretBytes::new(secret),
            th: [0x11; 32],
            fp_i: [1; 32],
            fp_r: [2; 32],
        },
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    let mut info_key = [0u8; 32];
    hkdf_expand_sha256(
        &SecretBytes::new(secret),
        b"cairn/v1/resync/i2r",
        &mut info_key,
    )
    .unwrap();
    let send_rsk = SecretBytes::new(info_key);
    let entry = resync_entry(&send_rsk, 1);
    let bad = seal_frame(
        entry,
        &Plain::Resync(ResyncFields {
            epoch: 9,
            block: 1,
            ack_epoch: 0,
            ack_block: 0,
            capped: false,
        }),
    )
    .unwrap();
    let err = responder
        .recv::<_, SeqEntropy>(&mut store, &bad, &mut NoAudit, None)
        .unwrap_err();
    assert_eq!(err, CoreError::Reject(FailureId::M07));
}

// ---- crates/cairn-core/tests/resync.rs :: SeqEntropy (helper of the retired m3_boot_resync_and_bad_epoch_is_m07)
// replaced by: with it
struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = (self.next as u8).wrapping_add(i as u8);
        }
        Ok(())
    }
}

// ---- crates/cairn-core/tests/ratchet.rs :: pair
// replaced by: (helper of the retired ratchet tests)
fn pair() -> (Ratchet, Ratchet, [u8; 32]) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (secret, public) = x25519::keygen(&mut rng).unwrap();
    let fp_i = [1u8; 32];
    let fp_r = [2u8; 32];
    let th = [3u8; 32];
    let s0 = [9u8; 32];
    let initiator =
        Ratchet::start(Role::I, SecretBytes::new(s0), None, public, fp_i, fp_r, th).unwrap();
    let responder = Ratchet::start(
        Role::R,
        SecretBytes::new(s0),
        Some(secret),
        public,
        fp_i,
        fp_r,
        th,
    )
    .unwrap();
    (initiator, responder, public)
}

// ---- crates/cairn-core/tests/ratchet.rs :: send_until_proposal
// replaced by: (helper of the retired ratchet tests)
fn send_until_proposal(
    ratchet: &mut Ratchet,
    queue: &mut AbsorbQueue,
    rng: &mut CheckedEntropy<SeqEntropy>,
) -> (u32, [u8; 32], bool) {
    let mut proposal = None;
    for _ in 0..40 {
        let effects = ratchet
            .on_event::<SeqEntropy>(RatchetEvent::Send, queue, Some(rng))
            .unwrap();
        for effect in effects {
            if let RatchetEffect::SendProposal { epoch, x, absorb } = effect {
                proposal = Some((epoch, x, absorb));
            }
        }
        if proposal.is_some() {
            break;
        }
    }
    proposal.expect("cadence proposes")
}

// ---- crates/cairn-core/tests/ratchet.rs :: m4_queue_holds_two_and_refuses_a_third
// replaced by: M4 table and rule units
#[test]
fn m4_queue_holds_two_and_refuses_a_third() {
    let mut queue = AbsorbQueue::new();
    assert!(queue.push(1, SecretBytes::new([1; 32]), true).is_ok());
    assert!(queue.push(2, SecretBytes::new([2; 32]), false).is_ok());
    assert_eq!(queue.len(), 2);
    assert!(queue.push(3, SecretBytes::new([3; 32]), true).is_err());
    assert_eq!(queue.len(), 2);
    assert!(queue.oldest_confirmed());
    let (epoch, _) = queue.pop().unwrap();
    assert_eq!(epoch, 1);
}

// ---- crates/cairn-core/tests/ratchet.rs :: m4_cadence_and_rng_failure_sends_data
// replaced by: M4 table and rule units
#[test]
fn m4_cadence_and_rng_failure_sends_data() {
    let (mut initiator, _, _) = pair();
    let mut queue = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 9 });
    for _ in 0..31 {
        let effects = initiator
            .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, Some(&mut rng))
            .unwrap();
        assert!(matches!(effects[0], RatchetEffect::SendData { epoch: 0 }));
        assert_eq!(initiator.state(), RatchetState::Turn);
    }
    let effects = initiator
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, None)
        .unwrap();
    assert!(matches!(effects[0], RatchetEffect::SendData { epoch: 0 }));
    assert_eq!(initiator.state(), RatchetState::Turn);
}

// ---- crates/cairn-core/tests/ratchet.rs :: m4_proposal_round_trip_and_zero_dh_halts
// replaced by: M4 table and rule units
#[test]
fn m4_proposal_round_trip_and_zero_dh_halts() {
    let (mut initiator, mut responder, _) = pair();
    let mut iq = AbsorbQueue::new();
    let mut rq = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 11 });
    let (epoch, x, absorb) = send_until_proposal(&mut initiator, &mut iq, &mut rng);
    assert_eq!(epoch, 0);
    assert!(!absorb);
    assert_eq!(initiator.state(), RatchetState::Proposing);
    let effects = responder
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &x,
                absorb,
            },
            &mut rq,
            None,
        )
        .unwrap();
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, RatchetEffect::Deliver)));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, RatchetEffect::NewEpoch(_, 1))));
    assert_eq!(responder.state(), RatchetState::Turn);
    assert_eq!(responder.sending_epoch(), 1);
    let (_, mut fresh, _) = pair();
    let zero = fresh
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &[0u8; 32],
                absorb: false,
            },
            &mut AbsorbQueue::new(),
            None,
        )
        .unwrap();
    assert!(matches!(
        zero[0],
        RatchetEffect::Halt(cairn_core::FailureId::R03)
    ));
}

// ---- crates/cairn-core/tests/ratchet.rs :: m4_absorb_one_with_empty_queue_is_r02_and_c0_has_no_previous_epoch
// replaced by: M4 table and rule units
#[test]
fn m4_absorb_one_with_empty_queue_is_r02_and_c0_has_no_previous_epoch() {
    let (_, mut responder, _) = pair();
    let mut queue = AbsorbQueue::new();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 4 });
    let (_, public) = x25519::keygen(&mut rng).unwrap();
    let effects = responder
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &public,
                absorb: true,
            },
            &mut queue,
            None,
        )
        .unwrap();
    assert!(matches!(
        effects[0],
        RatchetEffect::Halt(cairn_core::FailureId::R02)
    ));
    assert_eq!(responder.state(), RatchetState::Halted);
    let (mut initiator, _, _) = pair();
    let early = initiator
        .on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &public,
                absorb: false,
            },
            &mut AbsorbQueue::new(),
            None,
        )
        .unwrap();
    assert!(matches!(early[0], RatchetEffect::Halt(_)));
}

// ---- crates/cairn-core/tests/ratchet.rs :: m4_confirmed_key_proposes_before_thirty_two_frames
// replaced by: M4 table and rule units
#[test]
fn m4_confirmed_key_proposes_before_thirty_two_frames() {
    let (mut initiator, _, _) = pair();
    let mut queue = AbsorbQueue::new();
    queue.push(1, SecretBytes::new([8; 32]), true).unwrap();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 20 });
    let effects = initiator
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut queue, Some(&mut rng))
        .unwrap();
    assert!(matches!(
        effects[1],
        RatchetEffect::SendProposal { absorb: true, .. }
    ));
    assert!(queue.is_empty());
}

// ---- crates/cairn-core/tests/braid.rs :: m5_lossless_epoch_keys_match_and_a_bad_header_mac_is_b02
// replaced by: m5-one-epoch-lossless
#[test]
fn m5_lossless_epoch_keys_match_and_a_bad_header_mac_is_b02() {
    let b_init = SecretBytes::new([0x11; 32]);
    let mut alice = SeqEntropy { next: 1 };
    let mut bob = SeqEntropy { next: 80 };
    let (key_a, key_b) = lossless_epoch(&b_init, 1, &mut alice, &mut bob).unwrap();
    assert_eq!(key_a.expose(), key_b.expose());
    let other = kdf_ok(&SecretBytes::new([9; 32]), 2).unwrap();
    assert_ne!(key_a.expose(), other.expose());
    let auth = Authenticator::init(1, &b_init).unwrap();
    let err = auth.verify_hdr(1, &[0u8; 64], &[1u8; 32]).unwrap_err();
    assert!(matches!(
        err,
        cairn_core::CoreError::Reject(cairn_core::FailureId::B02)
    ));
}

// ---- crates/cairn-core/tests/braid.rs :: m5_chunked_epoch_confirms_the_same_key_on_both_queues
// replaced by: m5-s13-b-02
#[test]
fn m5_chunked_epoch_confirms_the_same_key_on_both_queues() {
    let b_init = SecretBytes::new([0x22; 32]);
    let mut alice_rng = SeqEntropy { next: 3 };
    let mut bob_rng = SeqEntropy { next: 90 };
    let mut alice = Braid::ek_sender(1, &b_init, 206).unwrap();
    let mut bob = Braid::ek_receiver(1, &b_init, 206).unwrap();
    let mut aq = AbsorbQueue::new();
    let mut bq = AbsorbQueue::new();
    alice.due(Some(&mut alice_rng), &mut aq).unwrap();
    pump(&mut alice, &mut bob, &mut aq, &mut bq, &mut bob_rng);
    pump(&mut bob, &mut alice, &mut bq, &mut aq, &mut alice_rng);
    pump(&mut alice, &mut bob, &mut aq, &mut bq, &mut bob_rng);
    pump(&mut bob, &mut alice, &mut bq, &mut aq, &mut alice_rng);
    assert!(aq.oldest_confirmed(), "alice queue {:?}", aq.len());
    assert!(bq.oldest_confirmed(), "bob queue {}", bq.len());
    let (_, key_a) = aq.pop().unwrap();
    let (_, key_b) = bq.pop().unwrap();
    assert_eq!(key_a.expose(), key_b.expose());
}

// ---- crates/cairn-core/tests/braid.rs :: pump (helper)
// replaced by: with the braid tests
fn pump(
    from: &mut Braid,
    to: &mut Braid,
    from_queue: &mut AbsorbQueue,
    to_queue: &mut AbsorbQueue,
    rng: &mut SeqEntropy,
) {
    loop {
        let effects = from.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for effect in effects {
            if let BraidEffect::SendChunk(chunk) = effect {
                let back = to.chunk(&chunk, to_queue, Some(rng)).unwrap();
                for reply in back {
                    match reply {
                        BraidEffect::SendAck { object_id } => {
                            let _ = from.ack::<SeqEntropy>(object_id, from_queue, None);
                        }
                        BraidEffect::SendChunk(_) => panic!("unexpected chunk"),
                        BraidEffect::Halt(_) => panic!("halt"),
                    }
                }
            }
        }
    }
}

// ---- conformance/tests/m2_constants.rs :: m2_window_and_cap_constants_equal_the_specification (lines removed, rest of the function stays)
// replaced by: m3-send-cap, with the cap read through `spec`
// (the `ResyncSend` name also left the `use` list of that file, line 12)
    // §7.6 Send cap: "MUST NOT enter a block j >= A + 240" for a user frame.
    let cap = u32::try_from(number_after("MUST NOT enter a block j >= A + ")).unwrap();
    let send = ResyncSend::new();
    assert!(send.may_enter(cap - 1, false) && !send.may_enter(cap, false));

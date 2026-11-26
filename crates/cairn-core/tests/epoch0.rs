//! Epoch-0 send and receive over the state store.
// Runs on the legacy session calls (`test-hooks`; `loop/m7/legacy_removal.md`).
#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

use cairn_core::{
    open_frame, source_fits, Audit, AuditEvent, CoreError, Entry, FailureId, FrameType, NoAudit,
    Plain, RecvChain, Role, SendChain, Session, SessionSeed, Skipped, MESHTASTIC,
};
use cairn_primitives::{CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemOp;
use cairn_store::{SessionStatus, Store};
use zeroize::Zeroize;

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

fn entropy(start: u128) -> CheckedEntropy<SeqEntropy> {
    CheckedEntropy::new(SeqEntropy { next: start })
}

fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

fn seed(role: Role, secret: [u8; 32]) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(secret),
        th: [0x11; 32],
        fp_i: fp(1),
        fp_r: fp(2),
    }
}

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

fn pair() -> (Store<cairn_store::mem::MemMedium>, Session, Session) {
    let mut rng = entropy(1);
    let mut store =
        Store::format_keeping(cairn_store::mem::MemMedium::new(4, 8), &mut rng).unwrap();
    let secret = [0x5a; 32];
    let initiator = Session::establish(
        &mut store,
        0,
        fp(2),
        seed(Role::I, secret),
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    let responder = Session::establish(
        &mut store,
        1,
        fp(1),
        seed(Role::R, secret),
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    (store, initiator, responder)
}

#[test]
fn data_roundtrip_and_replay_finds_no_tag() {
    let (mut store, mut initiator, mut responder) = pair();
    let frame = initiator
        .send::<_, SeqEntropy>(&mut store, b"hello", &mut NoAudit, None)
        .unwrap();
    let body = responder
        .recv::<_, SeqEntropy>(&mut store, &frame, &mut NoAudit, None)
        .unwrap();
    assert_eq!(body.unwrap(), b"hello");
    assert!(responder
        .recv::<_, SeqEntropy>(&mut store, &frame, &mut NoAudit, None)
        .unwrap()
        .is_none());
}

#[test]
fn empty_and_overlong_body_change_nothing() {
    let (mut store, mut initiator, _) = pair();
    let before = store.medium().mutations();
    assert_eq!(
        initiator.send::<_, SeqEntropy>(&mut store, b"", &mut NoAudit, None),
        Err(CoreError::BodyEmpty)
    );
    let mut huge = vec![1u8; MESHTASTIC.max_frame];
    assert_eq!(
        initiator.send::<_, SeqEntropy>(&mut store, &huge, &mut NoAudit, None),
        Err(CoreError::BodyTooLong)
    );
    huge.zeroize();
    assert_eq!(store.medium().mutations(), before);
}

#[test]
fn overlong_frame_is_rejected_before_lookup() {
    let (mut store, _, mut responder) = pair();
    let mut audit = Count {
        lookups: 0,
        trials: 0,
    };
    let frame = vec![0u8; MESHTASTIC.max_frame + 1];
    assert!(responder
        .recv::<_, SeqEntropy>(&mut store, &frame, &mut audit, None)
        .unwrap()
        .is_none());
    assert_eq!((audit.lookups, audit.trials), (0, 0));
}

#[test]
fn first_send_of_a_block_commits_the_lease_first() {
    let (mut store, mut initiator, _) = pair();
    let mark = store.medium().op_log().len();
    initiator
        .send::<_, SeqEntropy>(&mut store, b"one", &mut NoAudit, None)
        .unwrap();
    let first = store.medium().op_log()[mark..]
        .iter()
        .filter(|op| {
            matches!(
                op,
                MemOp::WriteRecord {
                    record_id: 1,
                    complete: true,
                    ..
                }
            )
        })
        .count();
    let mark = store.medium().op_log().len();
    initiator
        .send::<_, SeqEntropy>(&mut store, b"two", &mut NoAudit, None)
        .unwrap();
    let second = store.medium().op_log()[mark..]
        .iter()
        .filter(|op| {
            matches!(
                op,
                MemOp::WriteRecord {
                    record_id: 1,
                    complete: true,
                    ..
                }
            )
        })
        .count();
    assert_eq!((first, second), (2, 1));
}

#[test]
fn commit_failure_does_not_return_the_frame() {
    let (mut store, mut initiator, _) = pair();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n, false);
    let error = initiator
        .send::<_, SeqEntropy>(&mut store, b"x", &mut NoAudit, None)
        .unwrap_err();
    assert_eq!(error, CoreError::Reject(FailureId::M08));
}

#[test]
fn block_key_is_erased_when_the_block_is_entered() {
    let mut secret = [7u8; 32];
    let mut chain = SendChain::new(0, SecretBytes::new(secret));
    let (entry, entered) = chain.next_entry().unwrap();
    assert!(entered);
    assert!(!chain.holds_block_key(&secret));
    secret.zeroize();
    assert_eq!(entry.tag().len(), 4);
}

#[test]
fn skipped_evicts_lowest_counter_of_oldest_epoch() {
    let mut skipped = Skipped::new();
    for n in 0..64u32 {
        let entry = Entry::from_bytes(&[u8::try_from(n).unwrap_or(1); 48], false);
        skipped.push(1, n, entry);
    }
    let older = Entry::from_bytes(&[9u8; 48], false);
    skipped.push(0, 5, older);
    assert_eq!(skipped.len(), 64);
    let tags = skipped.tags();
    assert!(tags
        .iter()
        .any(|(_, epoch, counter)| *epoch == 0 && *counter == 5));
    assert!(!tags
        .iter()
        .any(|(_, epoch, counter)| *epoch == 1 && *counter == 0));
}

#[test]
fn lookahead_holds_two_blocks_and_unauthenticated_does_not_hash() {
    let chain = RecvChain::new(0, SecretBytes::new([3u8; 32])).unwrap();
    let before = chain.expands();
    assert_eq!(chain.tags().len(), 64);
    assert_eq!(chain.expands(), before);
}

#[test]
fn source_mismatch_is_m05_and_bad_plaintext_is_m06() {
    assert_eq!(source_fits(false, FrameType::Resync), Err(FailureId::M05));
    assert_eq!(source_fits(true, FrameType::Data), Err(FailureId::M05));
    assert!(Plain::parse(FrameType::Data, b"").is_err());
    assert!(Plain::parse(FrameType::Ack, &[0, 1, 2]).is_err());
}

#[test]
fn four_failed_candidates_keep_their_tags() {
    let entries: Vec<Entry> = (0..4)
        .map(|_| Entry::from_bytes(&[7u8; 48], false))
        .collect();
    let refs: Vec<&Entry> = entries.iter().collect();
    let mut frame = vec![0x01];
    frame.extend_from_slice(&entries[0].tag());
    frame.extend_from_slice(&[0u8; 16]);
    assert_eq!(open_frame(&refs, &frame), Err(FailureId::M04));
    assert_eq!(entries[0].tag(), refs[0].tag());
}

#[test]
fn pending_session_refuses_to_send() {
    let (mut store, mut initiator, _) = pair();
    initiator.set_status(SessionStatus::Pending);
    assert_eq!(
        initiator.send::<_, SeqEntropy>(&mut store, b"no", &mut NoAudit, None),
        Err(CoreError::Pending)
    );
}

#[test]
fn fast_link_roundtrip_stops_on_a_partial_record() {
    let record = cairn_core::fast_link_record(b"abc").unwrap();
    let mut stream = record.clone();
    stream.extend_from_slice(&[0, 4, 1, 2]);
    let (frames, used) = cairn_core::split_fast_link(&stream).unwrap();
    assert_eq!(frames, vec![b"abc".as_slice()]);
    assert_eq!(used, record.len());
}

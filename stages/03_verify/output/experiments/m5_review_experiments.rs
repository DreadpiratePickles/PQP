//! M5 review experiments (reviewer's worktree only; not part of the tree under review).
//! Each test asserts what specification §10/§11 requires. A failing test is the evidence
//! for the finding named in its comment; a passing test is a positive check.
#![forbid(unsafe_code)]

use cairn_chunk::Chunker;
use cairn_core::braid_machine::{Braid, BraidEffect};
use cairn_core::ratchet::AbsorbQueue;
use cairn_core::{CoreError, FailureId};
use cairn_primitives::{Entropy, PrimError, SecretBytes};

const HDR: u8 = 0;
const EK: u8 = 1;
const CT1: u8 = 2;
const CT2: u8 = 3;
const P: usize = 206;

struct Seq {
    next: u128,
}
impl Entropy for Seq {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16].wrapping_add(i as u8);
        }
        Ok(())
    }
}

fn show(effects: &[BraidEffect]) -> Vec<String> {
    effects
        .iter()
        .map(|e| match e {
            BraidEffect::SendChunk(c) => format!("chunk(id={},idx={},len={})", id_of(c), c[3], c.len()),
            BraidEffect::SendAck { object_id } => format!("ack({object_id})"),
            BraidEffect::Halt(f) => format!("halt({})", f.as_str()),
        })
        .collect()
}

fn id_of(chunk: &[u8]) -> u16 {
    u16::from_be_bytes([chunk[0], chunk[1]])
}

fn drain(b: &mut Braid) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for _ in 0..600 {
        let effects = b.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for e in effects {
            if let BraidEffect::SendChunk(c) = e {
                out.push(c);
            }
        }
    }
    out
}

fn acks(effects: &[BraidEffect]) -> Vec<u16> {
    effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::SendAck { object_id } => Some(*object_id),
            _ => None,
        })
        .collect()
}

fn halts(effects: &[BraidEffect]) -> Vec<&'static str> {
    effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::Halt(f) => Some(f.as_str()),
            _ => None,
        })
        .collect()
}

struct Pair {
    a: Braid,
    b: Braid,
    aq: AbsorbQueue,
    bq: AbsorbQueue,
    ar: Seq,
    br: Seq,
}

fn pair(epoch: u64) -> Pair {
    let b_init = SecretBytes::new([0x33; 32]);
    Pair {
        a: Braid::ek_sender(epoch, &b_init, P).unwrap(),
        b: Braid::ek_receiver(epoch, &b_init, P).unwrap(),
        aq: AbsorbQueue::new(),
        bq: AbsorbQueue::new(),
        ar: Seq { next: 7 },
        br: Seq { next: 700 },
    }
}

/// Deliver every chunk `from` offers to `to`, and every ACK back. Returns all effects `to` produced.
fn pump(
    from: &mut Braid,
    to: &mut Braid,
    fq: &mut AbsorbQueue,
    tq: &mut AbsorbQueue,
    to_rng: &mut Seq,
) -> Vec<String> {
    let mut log = Vec::new();
    for chunk in drain(from) {
        let back = to.chunk(&chunk, tq, Some(to_rng)).unwrap();
        log.extend(show(&back));
        for id in acks(&back) {
            let r = from.ack::<Seq>(id, fq, None).unwrap();
            log.extend(show(&r));
        }
    }
    log
}

fn one_epoch(p: &mut Pair, a_is_sender: bool) -> Vec<String> {
    let mut log = Vec::new();
    if a_is_sender {
        p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
        for _ in 0..4 {
            log.extend(pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br));
            log.extend(pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar));
        }
    } else {
        p.b.due(Some(&mut p.br), &mut p.bq).unwrap();
        for _ in 0..4 {
            log.extend(pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar));
            log.extend(pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br));
        }
    }
    log
}

/// Bring the pair to: Alice KeysSampled (HDR object ready), nothing delivered.
fn hdr_chunks(p: &mut Pair) -> Vec<Vec<u8>> {
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    drain(&mut p.a)
}

// ---------------------------------------------------------------- E1
/// m5-two-epochs-alternate-roles: the second epoch (roles swapped) must complete.
#[test]
fn e01_two_epochs_alternate_roles() {
    let mut p = pair(1);
    let log1 = one_epoch(&mut p, true);
    assert_eq!(p.aq.len(), 1, "epoch 1 alice: {log1:?}");
    assert_eq!(p.bq.len(), 1, "epoch 1 bob");
    let log2 = one_epoch(&mut p, false);
    assert_eq!(
        (p.aq.len(), p.bq.len()),
        (2, 2),
        "epoch 2 did not complete on both sides; effects seen: {log2:?}"
    );
}

// ---------------------------------------------------------------- E2
/// §10.5: an object is emitted as data chunks then parity until acknowledged. One lost
/// CT1 data chunk must not stall the epoch.
#[test]
fn e02_one_lost_chunk_is_recovered_by_parity() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let mut acked = false;
    let mut offered = 0usize;
    for n in 0..300 {
        let effects = p.b.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for e in effects {
            if let BraidEffect::SendChunk(c) = e {
                offered += 1;
                if n == 2 {
                    continue; // lost on air
                }
                let back = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)).unwrap();
                if !acks(&back).is_empty() {
                    acked = true;
                }
            }
        }
        if acked {
            break;
        }
    }
    assert!(acked, "CT1 never completed after one loss; sender offered only {offered} chunks");
}

// ---------------------------------------------------------------- E3
/// §11: payload length = min(P, max(32, object_len)); HDR (96 bytes) goes as one 96-byte chunk.
#[test]
fn e03_hdr_chunk_payload_is_96_bytes() {
    let mut p = pair(1);
    let chunks = hdr_chunks(&mut p);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].len() - 6, 96, "HDR chunk payload length");
}

// ---------------------------------------------------------------- E4
/// §10.3 KeysSampled C(CT1,e): any accepted CT1 chunk (not only index 0) is transition 2.
/// Index 0 is lost; a compliant peer sends parity index 5 instead (R6: any k chunks).
#[test]
fn e04_ct1_without_index_0_still_starts_ek() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct1 = drain(&mut p.b);
    assert_eq!(ct1.len(), 5);
    let mut object = Vec::new();
    for c in &ct1 {
        object.extend_from_slice(&c[6..]);
    }
    object.truncate(960);
    let mut same = Chunker::new(Braid::object_id(1, CT1), &object, P).unwrap();
    assert_eq!(same.chunk_at(1).unwrap(), ct1[1], "same object, same chunks");
    let mut got_ack = Vec::new();
    for index in 1..=5u8 {
        let c = same.chunk_at(index).unwrap();
        let back = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)).unwrap();
        got_ack.extend(acks(&back));
    }
    assert_eq!(got_ack, vec![Braid::object_id(1, CT1)], "CT1 complete and acked");
    let ek = drain(&mut p.a);
    assert!(
        !ek.is_empty() && ek.iter().all(|c| id_of(c) == Braid::object_id(1, EK)),
        "after CT1 completed the ek sender must be emitting EK(e); it offers {} chunks",
        ek.len()
    );
}

// ---------------------------------------------------------------- E5
/// R9: a rejected chunk changes no state. A malformed "CT1 index 0" chunk must not move
/// KeysSampled to HeaderSent.
#[test]
fn e05_rejected_chunk_changes_no_state() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    // 6-byte header only: id = CT1(1), k=5, index=0, object_len=960, no payload (C-01).
    let id = Braid::object_id(1, CT1).to_be_bytes();
    let bad = [id[0], id[1], 5, 0, 0x03, 0xc0];
    let r = p.a.chunk(&bad, &mut p.aq, Some(&mut p.ar));
    assert!(matches!(r, Err(CoreError::Reject(_))), "malformed chunk is rejected");
    let next = drain(&mut p.a);
    assert!(
        next.iter().all(|c| id_of(c) == Braid::object_id(1, HDR)),
        "after a rejected chunk the ek sender must still be in KeysSampled emitting HDR; it emits ids {:?}",
        next.iter().map(|c| id_of(c)).collect::<Vec<_>>()
    );
}

/// Bring Bob to Ct2Sampled (CT2 object ready, not yet sent). Returns.
fn to_ct2_sampled(p: &mut Pair) {
    for c in hdr_chunks(p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar); // CT1 + ACK
    pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br); // EK
}

// ---------------------------------------------------------------- E6
/// B-01: an ACK of another epoch is not expected and is dropped. It must not confirm K_pq(e).
#[test]
fn e06_ack_ct2_of_wrong_epoch_does_not_confirm() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    assert_eq!(p.bq.len(), 1);
    assert!(!p.bq.oldest_confirmed());
    p.b.ack::<Seq>(Braid::object_id(999, CT2), &mut p.bq, None).unwrap();
    assert!(
        !p.bq.oldest_confirmed(),
        "ACK(CT2, epoch 999) confirmed K_pq(1) and advanced the epoch"
    );
}

/// B-01: ACK(CT1) of another epoch must not stop CT1(e).
#[test]
fn e06b_ack_ct1_of_wrong_epoch_does_not_stop_ct1() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let first = p.b.slot().unwrap();
    assert_eq!(first.len(), 1);
    p.b.ack::<Seq>(Braid::object_id(999, CT1), &mut p.bq, None).unwrap();
    let rest = drain(&mut p.b);
    assert!(!rest.is_empty(), "CT1 emission stopped on an ACK for epoch 999");
}

// ---------------------------------------------------------------- E7
/// B-01 / §11 item 2: a CT1 object of another epoch is not expected and never becomes ct1.
#[test]
fn e07_ct1_of_wrong_epoch_is_not_accepted() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let fake = [0xabu8; 960];
    let mut ch = Chunker::new(Braid::object_id(7, CT1), &fake, P).unwrap();
    let mut out = Vec::new();
    for _ in 0..ch.k() {
        let c = ch.next_chunk().unwrap();
        if let Ok(eff) = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)) {
            out.extend(show(&eff));
        }
    }
    assert!(out.is_empty(), "CT1 of epoch 7 was accepted in epoch 1: {out:?}");
}

/// Same, before DUE: KeysUnsampled drops everything.
#[test]
fn e07b_keys_unsampled_drops_everything() {
    let mut p = pair(1);
    let fake = [0xabu8; 960];
    let mut ch = Chunker::new(Braid::object_id(1, CT1), &fake, P).unwrap();
    let mut out = Vec::new();
    for _ in 0..ch.k() {
        let c = ch.next_chunk().unwrap();
        if let Ok(eff) = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)) {
            out.extend(show(&eff));
        }
    }
    assert!(out.is_empty(), "KeysUnsampled accepted a CT1 object: {out:?}");
}

// ---------------------------------------------------------------- E8
/// §11 item 1 and C-07: max two objects per session; and item 2: unexpected objects are
/// never pushed, so junk objects cannot take the slots the expected HDR needs.
#[test]
fn e08_unexpected_objects_do_not_occupy_reassembly_slots() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    let junk = [0x55u8; 400]; // k = 2 at P = 206: one chunk leaves the object pending
    let mut accepted = 0;
    for epoch in 50..60u64 {
        let mut ch = Chunker::new(Braid::object_id(epoch, EK), &junk, P).unwrap();
        let c = ch.next_chunk().unwrap();
        if p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).is_ok() {
            accepted += 1;
        }
    }
    let r = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br));
    assert!(
        r.is_ok(),
        "expected HDR(1) rejected after {accepted} junk partial objects were stored"
    );
    assert_eq!(accepted, 0, "junk objects of unexpected kind/epoch were pushed");
}

// ---------------------------------------------------------------- E9
/// §10.3 Ct1Received Late(CT1,e): send ACK(CT1,e) again.
#[test]
fn e09_late_ct1_chunk_is_reacked() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct1 = drain(&mut p.b);
    let mut n_acks = 0;
    for c in &ct1 {
        n_acks += acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()).len();
    }
    assert_eq!(n_acks, 1);
    let late = p.a.chunk(&ct1[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(acks(&late), vec![Braid::object_id(1, CT1)], "Late(CT1,e) must re-ACK");
}

/// §10.3 NoHeaderReceived Late(CT2,e-1): send ACK(CT2,e-1) again.
#[test]
fn e09b_late_ct2_chunk_is_reacked() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let ct2 = drain(&mut p.b);
    let mut n = 0;
    for c in &ct2 {
        n += acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()).len();
    }
    assert_eq!(n, 1);
    let late = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(acks(&late), vec![Braid::object_id(1, CT2)], "Late(CT2,e-1) must re-ACK");
}

// ---------------------------------------------------------------- E10
/// B-05: the session halts before the Braid epoch would wrap.
#[test]
fn e10_epoch_wrap_halts() {
    let mut p = pair(u64::MAX);
    let log = one_epoch(&mut p, true);
    assert_eq!((p.aq.len(), p.bq.len()), (1, 1), "epoch u64::MAX ran: {log:?}");
    // Bob is now the ek sender of the "next" epoch. It must be halted, not reuse the epoch.
    let due = p.b.due(Some(&mut p.br), &mut p.bq);
    let after = p.b.slot().unwrap();
    let halted = matches!(&due, Ok(e) if !halts(e).is_empty())
        || due.is_err()
        || !halts(&after).is_empty()
        || log.iter().any(|l| l.starts_with("halt"));
    assert!(
        halted,
        "no halt at the wrap; after u64::MAX the machine offers {:?}",
        show(&after)
    );
}

// ---------------------------------------------------------------- E11
/// §10.3 HeaderReceived SLOT: transition 7 happens at SLOT, and a failed RNG test leaves
/// HeaderReceived able to retry at the next SLOT.
#[test]
fn e11_header_received_without_rng_can_still_progress() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    let r = p.b.chunk::<Seq>(&hdr[0], &mut p.bq, None).unwrap();
    assert!(r.is_empty());
    // RNG becomes available. There is no rng parameter on slot(); re-offer the header too.
    let _ = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    let ct1 = drain(&mut p.b);
    assert!(!ct1.is_empty(), "ek receiver is stuck in HeaderReceived: no CT1 is ever emitted");
}

// ---------------------------------------------------------------- E12
/// decisions.md 2026-11-20: a Braid epoch is not started while two keys are unabsorbed.
#[test]
fn e12_no_new_epoch_at_queue_length_two() {
    let mut p = pair(1);
    p.aq.push(90, SecretBytes::new([1; 32]), true).unwrap();
    p.aq.push(91, SecretBytes::new([2; 32]), true).unwrap();
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let offered = drain(&mut p.a);
    assert!(offered.is_empty(), "DUE started an epoch with two unabsorbed keys");
}

/// decisions.md 2026-11-20: a third key halts the session (and stays halted).
#[test]
fn e12b_third_key_halts_and_stays_halted() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    p.bq.push(90, SecretBytes::new([1; 32]), true).unwrap();
    p.bq.push(91, SecretBytes::new([2; 32]), true).unwrap();
    let r = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br));
    let first_is_halt = matches!(&r, Err(CoreError::Halted))
        || matches!(&r, Ok(e) if !halts(e).is_empty());
    assert!(first_is_halt, "third key did not halt");
    let again = p.b.slot().unwrap();
    assert!(
        !halts(&again).is_empty(),
        "after the third-key halt the Braid is not Halted: slot() returned {:?}",
        show(&again)
    );
}

// ---------------------------------------------------------------- E13
/// R9: no panic on any input. Structured-random chunks and ACKs in every reachable state.
#[test]
fn e13_hostile_chunks_and_acks_never_panic() {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for round in 0..40u64 {
        let mut p = pair(if round % 5 == 0 { u64::MAX } else { 1 + round });
        let stage = round % 8;
        // Advance to a different stage each round.
        if stage >= 1 {
            let hdr = hdr_chunks(&mut p);
            if stage >= 2 {
                for c in hdr {
                    let _ = p.b.chunk(&c, &mut p.bq, Some(&mut p.br));
                }
            }
            if stage >= 3 {
                pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
            }
            if stage >= 4 {
                pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br);
            }
            if stage >= 5 {
                pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
            }
        }
        for _ in 0..400 {
            let r = rnd();
            let len = match r % 7 {
                0 => (r >> 8) as usize % 8,
                1 => 6 + 32,
                2 => 6 + 96,
                3 => 6 + 206,
                4 => 6 + 249,
                5 => 6 + 250,
                _ => (r >> 8) as usize % 300,
            };
            let mut bytes: Vec<u8> = (0..len).map(|_| rnd() as u8).collect();
            if bytes.len() >= 6 && r % 3 != 0 {
                // plausible header: current-epoch ids, small k, small index, known lengths
                let e = if r % 11 == 0 { rnd() } else { 1 + round };
                let id = Braid::object_id(e, (rnd() % 4) as u8).to_be_bytes();
                bytes[0] = id[0];
                bytes[1] = id[1];
                bytes[2] = (rnd() % 8) as u8;
                bytes[3] = (rnd() % 10) as u8;
                let ol: u16 = [96, 1152, 960, 160, 1, 0, 16384, 65535][(rnd() % 8) as usize];
                bytes[4..6].copy_from_slice(&ol.to_be_bytes());
            }
            let _ = p.a.chunk(&bytes, &mut p.aq, Some(&mut p.ar));
            let _ = p.b.chunk(&bytes, &mut p.bq, Some(&mut p.br));
            let _ = p.a.ack::<Seq>(rnd() as u16, &mut p.aq, None);
            let _ = p.b.ack::<Seq>(rnd() as u16, &mut p.bq, None);
            let _ = p.a.slot();
            let _ = p.b.slot();
            let _ = p.a.due(Some(&mut p.ar), &mut p.aq);
        }
    }
}

// ---------------------------------------------------------------- E14 (positive checks)
/// B-04 in the machine: a CT2 object with a bad MAC halts, pushes no key, and stays halted.
#[test]
fn e14_bad_ct_mac_halts_b04_and_pushes_no_key() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let mut ct2 = drain(&mut p.b);
    assert_eq!(ct2.len(), 1);
    ct2[0][6 + 128 + 5] ^= 0x01; // inside the 32-byte MAC
    let eff = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(halts(&eff), vec!["B-04"]);
    assert_eq!(p.aq.len(), 0, "no key on a failed VfyCt");
    assert!(!halts(&p.a.slot().unwrap()).is_empty(), "stays halted");
}

/// B-04 also when ct2 itself is modified (implicit rejection gives another secret).
#[test]
fn e14b_modified_ct2_halts_b04() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let mut ct2 = drain(&mut p.b);
    ct2[0][6 + 3] ^= 0x80;
    let eff = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(halts(&eff), vec!["B-04"]);
    assert_eq!(p.aq.len(), 0);
}

/// B-02 in the machine.
#[test]
fn e14c_bad_header_mac_halts_b02() {
    let mut p = pair(1);
    let mut hdr = hdr_chunks(&mut p);
    hdr[0][6 + 64 + 1] ^= 0x01;
    let eff = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    assert_eq!(halts(&eff), vec!["B-02"]);
    assert_eq!(p.bq.len(), 0);
    assert!(!halts(&p.b.slot().unwrap()).is_empty());
}

/// B-03 in the machine: a modified EK vector halts and no CT2 is produced.
#[test]
fn e14d_bad_ek_vector_halts_b03() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
    let mut ek = drain(&mut p.a);
    assert!(!ek.is_empty());
    ek[1][6 + 10] ^= 0x01;
    let mut seen = Vec::new();
    for c in &ek {
        match p.b.chunk(c, &mut p.bq, Some(&mut p.br)) {
            Ok(e) => seen.extend(halts(&e)),
            Err(e) => panic!("error instead of halt: {e:?}"),
        }
    }
    assert_eq!(seen, vec!["B-03"]);
    assert!(drain(&mut p.b).is_empty());
}

// ---------------------------------------------------------------- E16
/// §10.3 Ct1Sampled "Other -> Drop": a HDR object in Ct1Sampled is dropped, it is not
/// verified under the already-updated authenticator (which would halt on an honest copy).
#[test]
fn e16_hdr_object_in_ct1_sampled_is_dropped_not_halted() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let hdr = drain(&mut p.a);
    p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap(); // -> Ct1Sampled
    // The same authentic header object re-chunked under the id of HDR(2).
    let object = &hdr[0][6..6 + 96];
    let mut ch = Chunker::new(Braid::object_id(2, HDR), object, P).unwrap();
    let c = ch.next_chunk().unwrap();
    let eff = p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    assert!(halts(&eff).is_empty(), "HDR object in Ct1Sampled halted the session: {:?}", show(&eff));
}

// ---------------------------------------------------------------- E17
/// §10.2: object sizes on the wire (object_len field) are 96, 1152, 960, 160, and the
/// object ids are (epoch mod 2^14) * 4 + kind.
#[test]
fn e17_object_sizes_and_ids() {
    let mut p = pair(5);
    let hdr = hdr_chunks(&mut p);
    let len = |c: &Vec<u8>| u16::from_be_bytes([c[4], c[5]]);
    assert_eq!((id_of(&hdr[0]), len(&hdr[0])), (5 * 4, 96));
    p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    let ct1 = drain(&mut p.b);
    assert_eq!((id_of(&ct1[0]), len(&ct1[0]), ct1.len()), (5 * 4 + 2, 960, 5));
    for c in &ct1 {
        for id in acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()) {
            p.b.ack::<Seq>(id, &mut p.bq, None).unwrap();
        }
    }
    let ek = drain(&mut p.a);
    assert_eq!((id_of(&ek[0]), len(&ek[0]), ek.len()), (5 * 4 + 1, 1152, 6));
    for c in &ek {
        p.b.chunk(c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct2 = drain(&mut p.b);
    assert_eq!((id_of(&ct2[0]), len(&ct2[0]), ct2.len()), (5 * 4 + 3, 160, 1));
    assert_eq!(Braid::object_id(0x4000 + 3, CT2), 3 * 4 + 3);
    assert_eq!(Braid::object_id(u64::MAX, CT2), u16::MAX);
}

/// §11: CT2 (160 bytes) goes as one 160-byte chunk.
#[test]
fn e17b_ct2_chunk_payload_is_160_bytes() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let ct2 = drain(&mut p.b);
    assert_eq!(ct2[0].len() - 6, 160);
}

// ---------------------------------------------------------------- E19
/// Prints values for an independent recomputation (python3.11 hmac/hashlib) of KDF_AUTH,
/// MacHdr, MacCt and KDF_OK from the Braid specification text, section 2.2 and 2.4.
#[test]
fn e19_print_authenticator_values() {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut auth = cairn_core::Authenticator::init(1, &SecretBytes::new([0x11; 32])).unwrap();
    println!("HDR1 {}", hex(&auth.mac_hdr(1, &[0xaa; 64]).unwrap()));
    println!("CT1 {}", hex(&auth.mac_ct(1, &[0xbb; 1088]).unwrap()));
    let k = cairn_core::kdf_ok(&SecretBytes::new([9; 32]), 0x0102_0304_0506_0708).unwrap();
    println!("OK {}", hex(k.expose()));
    auth.update(0x0102_0304_0506_0708, &k).unwrap();
    println!("HDR2 {}", hex(&auth.mac_hdr(2, &[0xaa; 64]).unwrap()));
}

// ---------------------------------------------------------------- E18
/// C-06: a Braid object whose object_len is wrong for its kind is rejected before it is
/// stored (here: "CT1(1)" declared as 2 x 206 bytes).
#[test]
fn e18_wrong_object_len_for_kind_is_rejected_before_storage() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let junk = [0x77u8; 400];
    let mut ch = Chunker::new(Braid::object_id(1, CT1), &junk, P).unwrap();
    let c = ch.next_chunk().unwrap();
    let r = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar));
    assert!(
        matches!(r, Err(CoreError::Reject(FailureId::C06))),
        "CT1 chunk with object_len 400 was not rejected as C-06: {:?}",
        r.map(|e| show(&e))
    );
}

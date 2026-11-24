//! M5a units: the §11 transport rules and the §10.5 chunk budget of plan
//! 2026-11-21, 4.4 (`m5/transport.rs` in the plan's layout), at the machine
//! and `braid::transport` level — never through `Session` (that is M5b).
//! Expected values are read from the frozen text: the §10.5 allowance table,
//! the §12 chunk payloads, the §13 C-0x identifiers and the §10.2 object
//! lengths. Rulings: `stages/02_build/loop/m5a/progress.md`.

use std::panic::{catch_unwind, AssertUnwindSafe};

use cairn_conformance::spec;
use cairn_core::braid::transport::{check_header, classify, payload_len, Pushed, Transport};
use cairn_core::braid::{self, BraidEvent, BraidState, ObjectKind};
use cairn_core::FailureId;

use crate::support::*;

/// A seeded PRNG (xorshift64*) so the hostile runs are reproducible.
struct Prng(u64);

impl Prng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// One raw chunk: the fixed 6-byte header (object_id u16 big-endian, k,
/// index, object_len u16 big-endian, §11) then the payload.
fn chunk_bytes(object_id: u16, k: u8, index: u8, object_len: u16, payload: &[u8]) -> Vec<u8> {
    let mut c = Vec::with_capacity(6 + payload.len());
    c.extend_from_slice(&object_id.to_be_bytes());
    c.push(k);
    c.push(index);
    c.extend_from_slice(&object_len.to_be_bytes());
    c.extend_from_slice(payload);
    c
}

/// The §12 chunk payloads P, parsed from the carrier table (leading integer
/// of the "Chunk payload P" column).
fn profile_payloads() -> Vec<usize> {
    let rows = spec::table_after("§12");
    let mut out = Vec::new();
    for row in rows {
        let cell = &row.cells[3];
        let digits: String = cell.chars().take_while(char::is_ascii_digit).collect();
        assert!(!digits.is_empty(), "§12 line {}: P cell {cell:?}", row.line);
        out.push(digits.parse().expect("P is a number"));
    }
    out
}

/// The §13 C-0x identifiers, for the "a C-0x row or an accepted chunk"
/// assertion of the never-panic units.
fn c_ids() -> Vec<String> {
    spec::failure_ids()
        .into_iter()
        .filter(|id| id.starts_with("C-"))
        .collect()
}

/// The states with an incoming-chunk row of the §10.3 table, and the kind
/// each accepts (from `ten_three_tables`; HeaderReceived, EkReceivedCt1Sampled
/// and Ct2Sampled have no C row).
fn incoming_states() -> Vec<(BraidState, ObjectKind)> {
    let (sender, receiver) = ten_three_tables();
    let mut out = Vec::new();
    for row in sender.iter().chain(&receiver) {
        let state = state_of_cell(&row.cells[0]);
        let ev = &row.cells[1];
        if ev.starts_with("C(") || ev.starts_with("C*(") {
            let kind = match ev.split('(').nth(1).and_then(|s| s.split(',').next()) {
                Some("HDR") => ObjectKind::Hdr,
                Some("EK") => ObjectKind::Ek,
                Some("CT1") => ObjectKind::Ct1,
                Some("CT2") => ObjectKind::Ct2,
                other => panic!("§10.3 line {}: C row kind {other:?}", row.line),
            };
            if !out.iter().any(|(s, _)| *s == state) {
                out.push((state, kind));
            }
        }
    }
    out
}

/// Unit `m5-allowance-per-party` (§10.5, line 924): emission stops after n_A
/// chunk frames for the ek sender and n_B for the ek receiver, for every row
/// of the §10.5 table and both loss classes, read by the reader.
pub fn m5_allowance_per_party() {
    for row in allowance_rows() {
        for (class, (na, nb)) in [("20%", row.a20), ("40%", row.a40)] {
            let p = params(na, nb, healing_cadence(), row.payload);
            let what = format!("{} {class}: the ek sender's allowance {}", row.profile, na);
            // The ek sender at KeysSampled emits HDR (no CT1 has arrived).
            let mut b = party_in(BraidState::KeysSampled, 3, &pair("allowance sender"));
            for i in 0..na {
                let o = ok(
                    call0(&b, &p, 0, ev_slot()),
                    &format!("{what}: chunk {}", i + 1),
                );
                send_chunk(&o, &what);
                apply(o, &mut b);
            }
            let what_stop = format!("{what}: chunk {} is refused", na + 1);
            let o = ok(call0(&b, &p, 0, ev_slot()), &what_stop);
            assert_kinds_set(&o, &[], &what_stop);
            assert_eq!(
                o.hot.allowance_used, na,
                "{what_stop}: the count stays at n_A"
            );

            let what = format!(
                "{} {class}: the ek receiver's allowance {}",
                row.profile, nb
            );
            let mut b = party_in(BraidState::Ct1Sampled, 3, &pair("allowance receiver"));
            for i in 0..nb {
                let o = ok(
                    call0(&b, &p, 0, ev_slot()),
                    &format!("{what}: chunk {}", i + 1),
                );
                send_chunk(&o, &what);
                apply(o, &mut b);
            }
            let what_stop = format!("{what}: chunk {} is refused", nb + 1);
            let o = ok(call0(&b, &p, 0, ev_slot()), &what_stop);
            assert_kinds_set(&o, &[], &what_stop);
            assert_eq!(
                o.hot.allowance_used, nb,
                "{what_stop}: the count stays at n_B"
            );
        }
    }
}

/// Unit `m5-refill` (line 936): with the allowance used up, no chunk until
/// the cadence count of further user-body frames, then a new allowance of
/// the same size.
pub fn m5_refill() {
    let cadence = healing_cadence();
    let p = params(3, 3, cadence, 206);
    let mut b = party_in(BraidState::KeysSampled, 3, &pair("refill"));
    for i in 0..3 {
        let o = ok(
            call0(&b, &p, 0, ev_slot()),
            &format!("refill: the allowance's chunk {}", i + 1),
        );
        apply(o, &mut b);
    }
    assert_eq!(b.hot.allowance_used, 3, "the allowance is used up");
    let what = "refill: the used-up allowance sends nothing";
    let o = ok(call0(&b, &p, 0, ev_slot()), what);
    assert_kinds_set(&o, &[], what);
    assert_eq!(o.hot.allowance_used, 3, "{what}: the count holds");
    // One frame short of the cadence: still nothing.
    for _ in 1..cadence {
        b.hot = braid::note_user_frame_sent(b.hot, true);
    }
    assert_eq!(
        b.hot.user_frames,
        cadence - 1,
        "user frames count toward the cadence"
    );
    let what = "refill: one frame short sends nothing";
    let o = ok(call0(&b, &p, 0, ev_slot()), what);
    assert_kinds_set(&o, &[], what);
    // The cadence-th frame: a new allowance of the same size.
    b.hot = braid::note_user_frame_sent(b.hot, true);
    // A frame without a user body does not count toward the refill.
    let before = b.hot;
    b.hot = braid::note_user_frame_sent(b.hot, false);
    assert_eq!(b.hot, before, "a non-user frame changes nothing");
    let what = "refill: the cadence met, a new allowance of the same size";
    let o = ok(call0(&b, &p, 0, ev_slot()), what);
    send_chunk(&o, what);
    assert_eq!(
        o.hot.allowance_used, 1,
        "{what}: the new allowance starts spending"
    );
    assert_eq!(
        o.hot.refill_user_frames, 0,
        "{what}: the refill count is reset"
    );
}

/// Unit `m5-acks-do-not-count` (line 936): owed ACKs sealed do not change
/// `allowance_used` — every transition and Late row that owes an ACK leaves
/// the counter where it was; only SLOTs spend it.
pub fn m5_acks_do_not_count() {
    let p = default_params();
    let e = 3u64;
    let cases: Vec<(BraidState, BraidEventKind)> = vec![
        (BraidState::KeysSampled, BraidEventKind::Ct1Star),
        (BraidState::HeaderSent, BraidEventKind::Ct1Star),
        (BraidState::Ct1Received, BraidEventKind::LateCt1),
    ];
    for (state, kind) in cases {
        let f = pair("acks do not count");
        let mut b = party_in(state, e, &f);
        let in_hot = b.hot;
        let ev = match kind {
            BraidEventKind::Ct1Star => ev_done(e, ObjectKind::Ct1, &f.encap.ct1),
            BraidEventKind::LateCt1 => ev_late(e, ObjectKind::Ct1),
        };
        let what = format!("{state:?} e={e}: the owed ACK costs no allowance");
        let o = ok(call0(&b, &p, 0, ev), &what);
        assert!(!owed(&o).is_empty(), "{what}: an ACK is owed here");
        assert_eq!(
            o.hot.allowance_used, in_hot.allowance_used,
            "{what}: allowance_used is untouched"
        );
        apply(o, &mut b);
    }
    // And after owing, the next SLOT spends exactly one.
    let f = pair("acks do not count slot");
    let mut b = party_in(BraidState::Ct1Received, e, &f);
    let what = "Ct1Received: Late(CT1, e) owes, the next SLOT spends one";
    let o = ok(call0(&b, &p, 0, ev_late(e, ObjectKind::Ct1)), what);
    apply(o, &mut b);
    let o = ok(call0(&b, &p, 0, ev_slot()), what);
    send_chunk(&o, what);
    assert_eq!(o.hot.allowance_used, 1, "{what}");
}

enum BraidEventKind {
    Ct1Star,
    LateCt1,
}

/// Unit `m5-chunk-payload-length-rule` (line 975, R7-17, e03, e17b): the
/// sender's payload is `min(P, max(32, object_len))`; the HDR object is one
/// chunk of its full length on every profile; the CT2 object is one chunk
/// where P reaches its length and two equal chunks on MeshCore.
pub fn m5_chunk_payload_length_rule() {
    let ps = profile_payloads();
    assert_eq!(ps.len(), 5, "the §12 table lists five carriers");
    // The payload rule, every profile against a sweep of object lengths.
    for p in &ps {
        for len in [1usize, 31, 32, 33, 96, 160, 249, 250, 960, 1152, 16_384] {
            let want = (*p).min(len.max(32));
            assert_eq!(
                payload_len(*p, len),
                want,
                "payload_len({p}, {len}) = min(P, max(32, object_len)) (line 975)"
            );
        }
    }
    // The k column of the §10.5 table agrees with ceil over the parsed values
    // (the payload by the test's own statement of the line 975 rule).
    for row in allowance_rows() {
        for (i, kind) in [
            ObjectKind::Hdr,
            ObjectKind::Ek,
            ObjectKind::Ct1,
            ObjectKind::Ct2,
        ]
        .into_iter()
        .enumerate()
        {
            let payload = row.payload.min(object_len(kind).max(32));
            let k = object_len(kind).div_ceil(payload);
            assert_eq!(
                k,
                row.k[i],
                "{}: k of {kind:?} is ceil({} / {payload}) (§10.5)",
                row.profile,
                object_len(kind)
            );
        }
    }
    // The HDR object is one chunk of its full length on every profile.
    for p in &ps {
        assert_eq!(
            payload_len(*p, object_len(ObjectKind::Hdr)),
            object_len(ObjectKind::Hdr),
            "HDR goes as one short chunk, never padded to P (line 975, Decision v0.3)"
        );
    }
    // The CT2 object: one chunk where P reaches its length, two equal chunks
    // on MeshCore (P = 155 < 160).
    let meshcore = allowance_rows()
        .iter()
        .find(|r| r.profile == "MeshCore")
        .expect("the MeshCore row")
        .payload;
    let ct2_len = object_len(ObjectKind::Ct2);
    assert!(
        ct2_len > meshcore,
        "CT2 ({ct2_len}) exceeds the MeshCore payload"
    );
    let object: Vec<u8> = (0..ct2_len).map(|i| (i % 251) as u8).collect();
    // The payload by the test's own statement of the line 975 rule (the
    // machine's `payload_len` is pinned in this unit's sweep above).
    let pl = meshcore.min(ct2_len.max(32));
    let mut tx = Transport::new();
    let id = own_object_id(3, ObjectKind::Ct2);
    let mut rx = Transport::new();
    let mut completed = None;
    for index in 0..2u8 {
        let chunk = tx
            .chunk_at(id, &object, pl, index)
            .unwrap_or_else(|e| panic!("chunk_at({index}): {e:?}"));
        // Both chunks carry the same payload length: the last is padded.
        let payload_start = 6;
        assert_eq!(
            chunk.len() - payload_start,
            pl,
            "chunk {index} is a full payload (zero-padded last chunk)"
        );
        match rx.push(&chunk) {
            Ok(Pushed::Completed(obj)) => completed = Some(obj.to_vec()),
            Ok(_) => assert_eq!(
                index, 0,
                "chunk {index}: a one-chunk object must complete at index 0"
            ),
            Err(id) => panic!("chunk {index}: {id:?}"),
        }
    }
    assert_eq!(
        completed.as_deref(),
        Some(&object[..]),
        "two equal chunks rebuild the CT2 object (R7-17, e17b)"
    );
    // Where P reaches the CT2 length it is a single chunk.
    let meshtastic = allowance_rows()
        .iter()
        .find(|r| r.profile == "Meshtastic")
        .expect("the Meshtastic row")
        .payload;
    assert_eq!(
        payload_len(meshtastic, ct2_len),
        ct2_len,
        "CT2 is one chunk on Meshtastic (P = {meshtastic})"
    );
}

/// Unit `m5-reassembler-per-session-max-two` (line 979 item 1): a Transport
/// holds at most two objects in progress; a chunk of a third is C-07 and the
/// two in progress are kept.
pub fn m5_reassembler_per_session_max_two() {
    let object_a: Vec<u8> = (0..96).map(|i| (i % 13) as u8).collect();
    let object_b: Vec<u8> = (0..96).map(|i| (i % 17) as u8).collect();
    let object_c: Vec<u8> = (0..96).map(|i| (i % 19) as u8).collect();
    let (id_a, id_b, id_c) = (0x0100u16, 0x0101, 0x0102);
    let mut t = Transport::new();
    let a1 = chunk_bytes(id_a, 2, 0, 96, &object_a[..48]);
    let b1 = chunk_bytes(id_b, 2, 0, 96, &object_b[..48]);
    let c1 = chunk_bytes(id_c, 2, 0, 96, &object_c[..48]);
    assert!(
        matches!(t.push(&a1), Ok(Pushed::Incomplete)),
        "the first object opens"
    );
    assert!(
        matches!(t.push(&b1), Ok(Pushed::Incomplete)),
        "the second object opens"
    );
    let what = "a chunk of a third object";
    match t.push(&c1) {
        Err(FailureId::C07) => {}
        Err(id) => panic!("{what}: C-07, got {id:?}"),
        Ok(_) => panic!("{what}: C-07, got an accepted chunk"),
    }
    // The two in progress are kept: both complete with their second chunk.
    let a2 = chunk_bytes(id_a, 2, 1, 96, &object_a[48..]);
    let b2 = chunk_bytes(id_b, 2, 1, 96, &object_b[48..]);
    match t.push(&a2) {
        Ok(Pushed::Completed(got)) => assert_eq!(got, &object_a[..], "object A kept and completed"),
        Ok(_) => panic!("object A completes with its second chunk"),
        Err(id) => panic!("object A completes, got {id:?}"),
    }
    match t.push(&b2) {
        Ok(Pushed::Completed(got)) => assert_eq!(got, &object_b[..], "object B kept and completed"),
        Ok(_) => panic!("object B completes with its second chunk"),
        Err(id) => panic!("object B completes, got {id:?}"),
    }
}

/// Unit `m5-transport-never-panics` (N22): 10,000 seeded random chunk
/// headers and payloads offered to a `Transport` in each of the eleven Braid
/// states never panic, return a §13 C-0x row or an accepted chunk, and a
/// well-formed chunk of a new object is accepted while the cap allows.
pub fn m5_transport_never_panics() {
    let ids = c_ids();
    assert_eq!(ids.len(), 8, "the §13 table holds C-01 to C-08");
    let f = pair("transport never panics");
    let states = [
        BraidState::KeysUnsampled,
        BraidState::KeysSampled,
        BraidState::HeaderSent,
        BraidState::Ct1Received,
        BraidState::EkSentCt1Received,
        BraidState::NoHeaderReceived,
        BraidState::HeaderReceived,
        BraidState::Ct1Sampled,
        BraidState::Ct1Acknowledged,
        BraidState::EkReceivedCt1Sampled,
        BraidState::Ct2Sampled,
    ];
    let colds: Vec<(BraidState, cairn_core::braid::BraidCold)> =
        states.iter().map(|&s| (s, cold_in(s, 3, &f))).collect();
    assert_eq!(colds.len(), 11, "eleven states");
    let mut rng = Prng(0x5eed_u64);
    let mut t = Transport::new();
    for i in 0..10_000u32 {
        let object_id = rng.next() as u16;
        let k = rng.below(70) as u8;
        let index = rng.below(256) as u8;
        let object_len = (rng.below(17_000)) as u16;
        let plen = rng.below(256) as usize;
        let payload: Vec<u8> = (0..plen).map(|_| rng.next() as u8).collect();
        let chunk = chunk_bytes(object_id, k, index, object_len, &payload);
        let header = match catch_unwind(AssertUnwindSafe(|| check_header(&chunk))) {
            Ok(h) => h,
            Err(_) => panic!("round {i}: check_header panicked (R9)"),
        };
        if let Ok(header) = header {
            for (state, cold) in &colds {
                match catch_unwind(AssertUnwindSafe(|| classify(cold, &header))) {
                    Ok(_) => {}
                    Err(_) => panic!("round {i} {state:?}: classify panicked (R9)"),
                }
            }
            // The verdict is converted to an owned value inside the closure:
            // `Pushed::Completed` borrows the transport, which cannot escape
            // `catch_unwind`.
            let verdict = match catch_unwind(AssertUnwindSafe(|| match t.push(&chunk) {
                Ok(Pushed::Completed(obj)) => Ok(Some(obj.len())),
                Ok(_) => Ok(None),
                Err(id) => Err(id),
            })) {
                Ok(v) => v,
                Err(_) => panic!("round {i}: push panicked (R9)"),
            };
            match verdict {
                Ok(_) => {}
                Err(id) => assert!(
                    ids.contains(&id.as_str().to_string()),
                    "round {i}: a C-0x row, got {id:?}"
                ),
            }
        }
    }
    // A well-formed chunk of a new object is accepted (until the per-session
    // cap, which `m5-reassembler-per-session-max-two` pins): one fresh
    // Transport per state, one chunk per state.
    for (state, kind) in incoming_states() {
        let mut t = Transport::new();
        let len = object_len(kind).min(200);
        let payload = payload_len(206, len);
        let chunk = chunk_bytes(
            own_object_id(3, kind),
            1,
            0,
            len as u16,
            &vec![0xabu8; payload],
        );
        let what = format!("{state:?}: a well-formed chunk of {kind:?} is accepted");
        match t.push(&chunk) {
            Ok(Pushed::Completed(_)) | Ok(Pushed::Incomplete) => {}
            Ok(_) => panic!("{what}: a duplicate/late verdict for a new object"),
            Err(id) => panic!("{what}: got {id:?}"),
        }
    }
}

/// Unit `m5-lost-chunk-recovered-by-parity` (line 908, R6; the review's e02):
/// with one EK data chunk lost, parity chunks complete the object.
pub fn m5_lost_chunk_recovered_by_parity() {
    let meshcore = allowance_rows()
        .iter()
        .find(|r| r.profile == "MeshCore")
        .expect("the MeshCore row")
        .payload;
    let object: Vec<u8> = (0..object_len(ObjectKind::Ek))
        .map(|i| (i % 253) as u8)
        .collect();
    // The payload by the test's own statement of the line 975 rule (the
    // machine's `payload_len` is pinned separately in this unit's sweep).
    let pl = meshcore.min(object.len().max(32));
    let k = object.len().div_ceil(pl);
    assert_eq!(k, 8, "the §10.5 table: EK is 8 chunks on MeshCore");
    let mut tx = Transport::new();
    let mut rx = Transport::new();
    let id = own_object_id(3, ObjectKind::Ek);
    let lost = 3usize; // one data chunk, lost by the network
    for index in 0..k as u8 {
        if index as usize == lost {
            continue;
        }
        let chunk = tx
            .chunk_at(id, &object, pl, index)
            .unwrap_or_else(|e| panic!("data chunk {index}: {e:?}"));
        match rx.push(&chunk) {
            Ok(Pushed::Incomplete) => {}
            Ok(Pushed::Completed(_)) => {
                panic!("data chunk {index}: k - 1 data chunks must not complete (R6)")
            }
            Ok(_) => panic!("data chunk {index}: unexpected duplicate/late verdict"),
            Err(id) => panic!("data chunk {index}: {id:?}"),
        }
    }
    // k - 1 data chunks are not enough (R6: never from fewer than k).
    let parity = tx
        .chunk_at(id, &object, pl, k as u8)
        .unwrap_or_else(|e| panic!("parity chunk: {e:?}"));
    match rx.push(&parity) {
        Ok(Pushed::Completed(got)) => {
            assert_eq!(got, &object[..], "k distinct chunks rebuild the object")
        }
        Ok(_) => panic!("the parity chunk completes the object: an early verdict"),
        Err(id) => panic!("the parity chunk completes the object, got {id:?}"),
    }
}

/// Unit `m5-hostile-chunks-and-acks-never-panic` (e13): 10,000 seeded random
/// chunks and ACKs in every state never panic and change state only through
/// a row of the §10.3 table.
pub fn m5_hostile_chunks_and_acks_never_panic() {
    let (sender_rows, receiver_rows) = ten_three_tables();
    let f = pair("hostile");
    let states = [
        BraidState::KeysUnsampled,
        BraidState::KeysSampled,
        BraidState::HeaderSent,
        BraidState::Ct1Received,
        BraidState::EkSentCt1Received,
        BraidState::NoHeaderReceived,
        BraidState::HeaderReceived,
        BraidState::Ct1Sampled,
        BraidState::Ct1Acknowledged,
        BraidState::EkReceivedCt1Sampled,
        BraidState::Ct2Sampled,
    ];
    let mut rng = Prng(0xd15ea5e_u64);
    let mut garbage = vec![0u8; 600];
    for i in 0..10_000u32 {
        let state = states[rng.below(11) as usize];
        let e = 3u64;
        let b = party_in(state, e, &f);
        let what = format!("round {i}: {state:?} e={e}");
        for g in garbage.iter_mut() {
            *g = rng.next() as u8;
        }
        let ev = match rng.below(6) {
            0 => ev_slot(),
            1 => ev_due(),
            2 => ev_ack(e + rng.below(3) - 1, random_kind(&mut rng)),
            3 => ev_abs(e + rng.below(3) - 1),
            4 => {
                let n = rng.below(300) as usize;
                ev_done(e + rng.below(3) - 1, random_kind(&mut rng), &garbage[..n])
            }
            _ => match rng.below(4) {
                0 => ev_inc(e + rng.below(3) - 1, random_kind(&mut rng)),
                1 => ev_late(e + rng.below(3) - 1, random_kind(&mut rng)),
                2 => ev_dup(e + rng.below(3) - 1, random_kind(&mut rng)),
                _ => ev_done(
                    e + rng.below(3) - 1,
                    random_kind(&mut rng),
                    &garbage[..rng.below(64) as usize],
                ),
            },
        };
        let desc = match &ev {
            BraidEvent::Slot => EvDesc::Slot,
            BraidEvent::Due => EvDesc::Due,
            BraidEvent::Ack { kind, .. } => EvDesc::Ack(*kind),
            BraidEvent::Absorbed { .. } => EvDesc::Absorbed,
            BraidEvent::Chunk { outcome, .. } => match outcome {
                Pushed::Incomplete | Pushed::Completed(_) => EvDesc::Chunk,
                Pushed::Late => EvDesc::Late,
                Pushed::Duplicate => EvDesc::Duplicate,
            },
        };
        let is_duplicate = matches!(desc, EvDesc::Duplicate);
        let outcome = call_no_panic(&b, &default_params(), rng.below(3) as usize, ev, &what);
        let o = outcome.unwrap_or_else(|e| panic!("{what}: an error, {e:?}"));
        if let Some(next) = o.state {
            row_allows(&sender_rows, &receiver_rows, state, &desc, next, &what);
        }
        // A duplicated chunk (C-08) never changes state: it is accepted
        // without effect.
        if is_duplicate {
            assert!(o.state.is_none(), "{what}: a duplicate changes nothing");
        }
    }
}

fn random_kind(rng: &mut Prng) -> ObjectKind {
    match rng.below(4) {
        0 => ObjectKind::Hdr,
        1 => ObjectKind::Ek,
        2 => ObjectKind::Ct1,
        _ => ObjectKind::Ct2,
    }
}

/// The shape of an event, for the "state changes only through a row" check
/// (`row_allows`): computed before the event is moved into the call.
#[derive(Clone, Copy)]
enum EvDesc {
    Slot,
    Due,
    Ack(ObjectKind),
    Absorbed,
    Chunk,
    Late,
    Duplicate,
}

/// Does a §10.3 row of the state's table take an event of this shape to
/// `next`? The hostile unit's "state changes only through a row" check.
fn row_allows(
    sender_rows: &[spec::Row],
    receiver_rows: &[spec::Row],
    state: BraidState,
    ev: &EvDesc,
    next: BraidState,
    what: &str,
) {
    let rows: &[spec::Row] = match state {
        BraidState::KeysUnsampled
        | BraidState::KeysSampled
        | BraidState::HeaderSent
        | BraidState::Ct1Received
        | BraidState::EkSentCt1Received => sender_rows,
        _ => receiver_rows,
    };
    let state_name = name_of(state);
    let next_name = name_of(next);
    let matches = |cell: &str| -> bool {
        let cell = cell.trim();
        match ev {
            EvDesc::Slot => cell == "SLOT",
            EvDesc::Due => cell == "DUE",
            EvDesc::Ack(kind) => {
                let kind = match kind {
                    ObjectKind::Hdr => "HDR",
                    ObjectKind::Ek => "EK",
                    ObjectKind::Ct1 => "CT1",
                    ObjectKind::Ct2 => "CT2",
                };
                cell.starts_with("A(") && cell.contains(kind)
            }
            EvDesc::Absorbed => cell == "A(CT2, e) or ABS(e)",
            EvDesc::Late => cell.starts_with("Late("),
            EvDesc::Chunk => cell.starts_with("C(") || cell.starts_with("C*("),
            EvDesc::Duplicate => false, // duplicates never change state
        }
    };
    let allowed = rows.iter().any(|row| {
        row.cells[0] == state_name && matches(&row.cells[1]) && row.cells[4] == next_name
    });
    assert!(
        allowed,
        "{what}: no §10.3 row takes {state_name} on this event to {next_name}"
    );
}

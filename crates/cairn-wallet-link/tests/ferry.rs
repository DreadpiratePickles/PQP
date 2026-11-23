//! The ferry: pieces, reassembly, dedup, ack and retransmit, bounds.

mod support;

use cairn_wallet_link::ferry::{
    Ferry, FerryConfig, FerryError, FerryEvent, Tag, FERRY_VERSION, MAX_INCOMING, MAX_MESSAGE,
    MAX_OUTGOING, MAX_PIECES, MIN_BODY, PIECE_HEADER,
};
use proptest::prelude::*;
use support::XorShift;

const BODY: usize = 179;

fn ferry() -> Ferry {
    Ferry::new(FerryConfig::new(BODY), 1).unwrap()
}

/// Run `a` -> `b` (and acks back) with per-body loss `loss_pct`, duplicates
/// and reordering from `rng`, until `a` reports an event or `rounds` pass.
/// Returns what `b` delivered and `a`'s events.
fn run(
    a: &mut Ferry,
    b: &mut Ferry,
    rng: &mut XorShift,
    loss_pct: u64,
    rounds: u64,
) -> (Vec<Vec<u8>>, Vec<FerryEvent>) {
    let mut delivered = Vec::new();
    let mut events = Vec::new();
    for round in 0..rounds {
        let now = round * 1_000;
        let mut forward: Vec<Vec<u8>> = a.poll(now).into_iter().map(|o| o.body).collect();
        let mut extra = Vec::new();
        for body in &forward {
            if rng.below(10) == 0 {
                extra.push(body.clone());
            }
        }
        forward.extend(extra);
        // Reorder by a random rotation.
        if !forward.is_empty() {
            let k = rng.below(forward.len() as u64) as usize;
            forward.rotate_left(k);
        }
        for body in forward {
            if rng.below(100) < loss_pct {
                continue;
            }
            if let Ok(Some(m)) = b.on_body(&body, None, now) {
                delivered.push(m);
            }
        }
        for o in b.poll(now) {
            if rng.below(100) < loss_pct {
                continue;
            }
            let _ = a.on_body(&o.body, None, now);
        }
        events.extend(a.take_events());
        if !events.is_empty() && a.queued() == 0 {
            break;
        }
    }
    (delivered, events)
}

#[test]
fn lossless_one_message_each_size() {
    let mut rng = XorShift(7);
    for len in [1usize, 2, 168, 169, 170, 1000, 4096, MAX_MESSAGE] {
        let (mut a, mut b) = (ferry(), ferry());
        let payload = rng.bytes(len);
        let id = a.submit(&payload).unwrap();
        let (got, events) = run(&mut a, &mut b, &mut rng, 0, 400);
        assert_eq!(got, vec![payload], "len {len}");
        assert_eq!(events, vec![FerryEvent::Delivered(id)]);
        assert!(a.is_idle());
    }
}

#[test]
fn messages_arrive_in_order_once_under_loss() {
    for seed in 1..40u64 {
        let mut rng = XorShift(seed);
        let (mut a, mut b) = (ferry(), ferry());
        let payloads: Vec<Vec<u8>> = (0..MAX_OUTGOING)
            .map(|i| rng.bytes(1 + (i * 397) % 2000))
            .collect();
        for p in &payloads {
            a.submit(p).unwrap();
        }
        let mut got = Vec::new();
        let mut delivered_events = 0;
        for _ in 0..MAX_OUTGOING {
            let (d, e) = run(&mut a, &mut b, &mut rng, 30, 2_000);
            got.extend(d);
            assert!(
                e.iter().all(|e| matches!(e, FerryEvent::Delivered(_))),
                "{e:?}"
            );
            delivered_events += e.len();
            if a.queued() == 0 {
                break;
            }
        }
        // Late retransmissions after the last Delivered may still arrive.
        let (d, _) = run(&mut a, &mut b, &mut rng, 30, 50);
        got.extend(d);
        assert_eq!(got, payloads, "seed {seed}");
        assert_eq!(delivered_events, MAX_OUTGOING);
    }
}

#[test]
fn a_silent_peer_fails_the_message_after_max_transmissions() {
    let mut a = ferry();
    let id = a.submit(&[1, 2, 3]).unwrap();
    let cfg = a.config();
    let mut sends = 0;
    for round in 0..200u64 {
        sends += a.poll(round * cfg.rto_ms).len();
        let events = a.take_events();
        if !events.is_empty() {
            assert_eq!(events, vec![FerryEvent::Failed(id)]);
            assert_eq!(sends, usize::from(cfg.max_transmissions));
            assert_eq!(a.queued(), 0);
            return;
        }
    }
    panic!("never failed");
}

#[test]
fn unsent_bodies_go_out_again_without_using_a_transmission() {
    let mut a = ferry();
    a.submit(&[9; 400]).unwrap();
    let first = a.poll(0);
    assert_eq!(first.len(), 3);
    for o in &first {
        a.unsent(o.tag);
    }
    let again = a.poll(0);
    assert_eq!(again, first);
}

#[test]
fn bounds_are_enforced() {
    let mut a = ferry();
    assert_eq!(a.submit(&[]), Err(FerryError::BadPayload));
    assert_eq!(
        a.submit(&vec![0; MAX_MESSAGE + 1]),
        Err(FerryError::BadPayload)
    );
    for _ in 0..MAX_OUTGOING {
        a.submit(&[1]).unwrap();
    }
    assert_eq!(a.submit(&[1]), Err(FerryError::QueueFull));
    // A body limit so small that the largest message needs too many pieces.
    let mut small = Ferry::new(FerryConfig::new(MIN_BODY), 1).unwrap();
    assert_eq!(
        small.submit(&vec![0; (MIN_BODY - PIECE_HEADER) * MAX_PIECES + 1]),
        Err(FerryError::BadPayload)
    );
    assert_eq!(
        Ferry::new(FerryConfig::new(MIN_BODY - 1), 1).err(),
        Some(FerryError::BadConfig)
    );
}

fn piece(id: u64, index: u16, count: u16, data: &[u8]) -> Vec<u8> {
    let mut b = vec![FERRY_VERSION, 0x01];
    b.extend_from_slice(&id.to_be_bytes());
    b.extend_from_slice(&index.to_be_bytes());
    b.extend_from_slice(&count.to_be_bytes());
    b.extend_from_slice(data);
    b
}

#[test]
fn reassembly_is_bounded_and_never_evicts() {
    let mut b = ferry();
    for id in 0..MAX_INCOMING as u64 {
        assert_eq!(b.on_body(&piece(id, 0, 2, &[1]), None, 0), Ok(None));
    }
    assert_eq!(
        b.on_body(&piece(99, 0, 2, &[1]), None, 0),
        Err(FerryError::Busy)
    );
    // An idle message is dropped by poll after the idle limit.
    let idle = b.config().incoming_idle_ms;
    let _ = b.poll(idle);
    assert_eq!(b.receiving(), 0);
    assert_eq!(b.on_body(&piece(99, 0, 2, &[1]), None, idle), Ok(None));
}

#[test]
fn inconsistent_pieces_drop_the_message() {
    let mut b = ferry();
    assert_eq!(b.on_body(&piece(5, 0, 3, &[1]), None, 0), Ok(None));
    assert_eq!(
        b.on_body(&piece(5, 1, 4, &[1]), None, 0),
        Err(FerryError::Inconsistent)
    );
    assert_eq!(b.receiving(), 0);
    assert_eq!(b.on_body(&piece(6, 0, 2, &[1]), None, 0), Ok(None));
    assert_eq!(
        b.on_body(&piece(6, 0, 2, &[2]), None, 0),
        Err(FerryError::Inconsistent)
    );
    assert_eq!(b.receiving(), 0);
}

#[test]
fn a_delivered_message_is_never_delivered_again() {
    let mut b = ferry();
    let p = piece(7, 0, 1, b"hello");
    assert_eq!(b.on_body(&p, None, 0), Ok(Some(b"hello".to_vec())));
    for _ in 0..5 {
        assert_eq!(b.on_body(&p, None, 0), Ok(None));
    }
    // It answers Done for the retransmission.
    let acks = b.poll(0);
    assert_eq!(acks.len(), 1);
    assert_eq!(acks[0].tag, Tag::Ack { msg_id: 7 });
    assert_eq!(
        acks[0].body,
        [&[FERRY_VERSION, 0x03][..], &7u64.to_be_bytes()].concat()
    );
}

/// A receiver that lost the pieces it had acked (a reboot) gets them again:
/// the sender does not count a piece acked by a receiver that no longer
/// holds it and wait for a Done forever (ruling 15 of 2026-11-23).
#[test]
fn a_receiver_that_lost_its_pieces_gets_them_again() {
    let mut rng = XorShift(11);
    let payload = rng.bytes(3 * (BODY - PIECE_HEADER));
    let (mut a, mut b) = (ferry(), ferry());
    let id = a.submit(&payload).unwrap();
    let mut pieces = a.poll(0);
    assert_eq!(pieces.len(), 3);
    pieces.pop();
    for p in &pieces {
        assert_eq!(b.on_body(&p.body, None, 0), Ok(None));
    }
    for ack in b.poll(0) {
        a.on_body(&ack.body, None, 0).unwrap();
    }
    // `b` reboots: a new ferry with nothing held. Only the last piece is due.
    let mut b = ferry();
    let rto = a.config().rto_ms;
    let last = a.poll(rto);
    assert_eq!(last.len(), 1);
    assert_eq!(b.on_body(&last[0].body, None, rto), Ok(None));
    for ack in b.poll(rto) {
        a.on_body(&ack.body, None, rto).unwrap();
    }
    // The two pieces the new `b` lacks go out again, and the message arrives.
    let (got, events) = run(&mut a, &mut b, &mut rng, 0, 20);
    assert_eq!(got, vec![payload]);
    assert_eq!(events, vec![FerryEvent::Delivered(id)]);
}

/// A body received under another session than the ferry's is refused and
/// changes nothing: no delivery, no ack (ruling 14 of 2026-11-23).
#[test]
fn a_body_from_another_session_changes_nothing() {
    let mut b = ferry();
    let p = piece(3, 0, 1, b"hi");
    assert_eq!(b.on_body(&p, Some([0x22; 32]), 0), Err(FerryError::Stale));
    assert!(b.is_idle());
    assert!(b.poll(0).is_empty());
    assert_eq!(b.on_body(&p, None, 0), Ok(Some(b"hi".to_vec())));
    assert_eq!(b.poll(0).len(), 1);
}

#[test]
fn malformed_bodies_are_refused() {
    let mut b = ferry();
    let cases: Vec<Vec<u8>> = vec![
        vec![],
        vec![FERRY_VERSION],
        [&[0x02u8][..], &piece(1, 0, 1, &[9])[1..]].concat(),
        vec![FERRY_VERSION, 0x09, 0, 0, 0, 0, 0, 0, 0, 1],
        piece(1, 0, 1, &[]),
        piece(1, 1, 1, &[1]),
        piece(1, 0, 0, &[1]),
        piece(1, 0, (MAX_PIECES + 1) as u16, &[1]),
        piece(1, 0, 1, &[0; BODY]),
        // Ack with a padding bit set (count 1, bit 1).
        vec![FERRY_VERSION, 0x02, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0b10],
        // Ack bitmap of the wrong length.
        vec![FERRY_VERSION, 0x02, 0, 0, 0, 0, 0, 0, 0, 1, 0, 9, 0],
        // Done with trailing bytes, and a Done with a 4-byte id.
        vec![FERRY_VERSION, 0x03, 0, 0, 0, 0, 0, 0, 0, 1, 0],
        vec![FERRY_VERSION, 0x03, 0, 0, 0, 1],
    ];
    for c in cases {
        assert_eq!(b.on_body(&c, None, 0), Err(FerryError::Malformed), "{c:?}");
    }
    assert!(b.is_idle());
}

proptest! {
    /// Random bodies never panic and the receiver's memory stays bounded.
    #[test]
    fn random_bodies_never_panic(bodies in proptest::collection::vec(
        proptest::collection::vec(any::<u8>(), 0..200), 0..60))
    {
        let mut f = ferry();
        f.submit(&[1; 500]).unwrap();
        for (n, body) in bodies.iter().enumerate() {
            let mut body = body.clone();
            if body.len() > 1 && n % 2 == 0 {
                body[0] = FERRY_VERSION;
                body[1] = 1 + (body[1] % 3);
            }
            let _ = f.on_body(&body, None, n as u64);
            let _ = f.poll(n as u64 * 1_000);
            prop_assert!(f.receiving() <= MAX_INCOMING);
        }
    }

    /// Any payload survives 25% loss with duplicates and reordering, once.
    #[test]
    fn any_payload_survives_loss(len in 1usize..6000, seed in 1u64..u64::MAX) {
        let mut rng = XorShift(seed);
        let (mut a, mut b) = (ferry(), ferry());
        let payload = rng.bytes(len);
        let id = a.submit(&payload).unwrap();
        let (mut got, events) = run(&mut a, &mut b, &mut rng, 25, 5_000);
        let (late, _) = run(&mut a, &mut b, &mut rng, 25, 20);
        got.extend(late);
        prop_assert_eq!(got, vec![payload]);
        prop_assert_eq!(events, vec![FerryEvent::Delivered(id)]);
    }
}

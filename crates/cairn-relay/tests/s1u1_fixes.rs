//! Tests for the fixes of the S1-U1 build review (S1B-7, S1B-8).
#![forbid(unsafe_code)]

use cairn_mailbox::wire;
use cairn_mailbox::{Transport, TransportError};
use cairn_relay::link::KEPT_EXCHANGES;
use cairn_relay::{InProcessLink, MemStore, Policy, Relay, SharedRelay};
use std::sync::{Arc, Mutex};

struct Ids(u64);
impl cairn_relay::IdSource for Ids {
    fn draw_id(&mut self) -> [u8; 16] {
        self.0 += 1;
        let mut id = [0u8; 16];
        id[8..].copy_from_slice(&self.0.to_be_bytes());
        id
    }
}

fn relay() -> SharedRelay {
    let relay = Arc::new(Mutex::new(Relay::new(MemStore::new(), Box::new(Ids(0)))));
    relay.lock().unwrap().set_policy(Policy::default());
    relay
}

/// S1B-7: the in-process link keeps a bounded log, the newest entries, in order.
#[test]
fn the_in_process_link_keeps_only_the_last_exchanges() {
    let mut link = InProcessLink::new(relay());
    let total = KEPT_EXCHANGES + 40;
    for i in 0..total {
        // An unknown operation: answered SIZE, nothing changes.
        let request = vec![0x7F, (i % 251) as u8];
        let _ = link.exchange(&request);
    }
    assert_eq!(link.requests().len(), KEPT_EXCHANGES);
    assert_eq!(link.responses().len(), KEPT_EXCHANGES);
    let first_kept = total - KEPT_EXCHANGES;
    assert_eq!(link.requests()[0], vec![0x7F, (first_kept % 251) as u8]);
    assert_eq!(
        link.requests()[KEPT_EXCHANGES - 1],
        vec![0x7F, ((total - 1) % 251) as u8]
    );
}

/// S1B-7: a lost request is still logged, within the same bound.
#[test]
fn a_lost_request_is_logged_within_the_bound() {
    let mut link = InProcessLink::new(relay());
    link.lose_next_request();
    assert_eq!(link.exchange(&[0x7F]), Err(TransportError::Lost));
    assert_eq!(link.requests(), &[vec![0x7F]]);
    assert!(link.responses().is_empty());
}

/// S1B-8: CREATE finds a queue by its receive verifier whatever its place among
/// the queues; the repeat of a request is answered as before (C3, C4).
#[test]
fn create_still_finds_each_queue_by_its_receive_verifier() {
    let relay = relay();
    let mut link = InProcessLink::new(relay);
    let create = |tag: u8| {
        wire::create_request(&wire::CreateFields {
            recv_verifier: [tag; 32],
            send_verifier: [tag ^ 0x55; 32],
            cell_len: 212,
            quota_cells: 8,
            retention_s: 86_400,
            lifetime_s: 86_400,
            token: Vec::new(),
        })
        .unwrap()
    };
    let mut first = Vec::new();
    for tag in 1..=5u8 {
        first.push(link.exchange(&create(tag)).unwrap());
    }
    for (index, tag) in (1..=5u8).enumerate() {
        // The same request again: the same queue, so the same answer.
        assert_eq!(link.exchange(&create(tag)).unwrap(), first[index]);
    }
    // A request with another send verifier for a known receive verifier: CONFLICT.
    let conflicting = wire::create_request(&wire::CreateFields {
        recv_verifier: [3; 32],
        send_verifier: [0xEE; 32],
        cell_len: 212,
        quota_cells: 8,
        retention_s: 86_400,
        lifetime_s: 86_400,
        token: Vec::new(),
    })
    .unwrap();
    assert_eq!(
        link.exchange(&conflicting).unwrap(),
        vec![wire::ST_CONFLICT]
    );
}

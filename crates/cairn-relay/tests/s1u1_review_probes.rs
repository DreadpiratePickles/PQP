//! Review probes for plan unit S1-U1 (stages/03_verify/output/s1_build_review.md).
//! Written by the reviewer, not by the builder or the oracle session.
//!
//! 1. A seeded fuzz of `Relay::handle` with random and mutated requests: no
//!    panic; a refused request (any error status, STORED dup 1, DONE 0, CELLS,
//!    a CREATED repeat) changes no state; the queue invariants always hold.
//! 2. Capability separation: send capability only cannot FETCH or DELETE,
//!    receive capability only cannot PUT.
//! 3. Quota never evicts; a sequence number is never reused after a DELETE.
#![forbid(unsafe_code)]

use cairn_mailbox::wire::{self, CreateFields};
use cairn_mailbox::{cell_digest, recv_verifier, seal_cell, send_verifier, CellKeys, QueueShape};
use cairn_primitives::SecretBytes;
use cairn_relay::{IdSource, MemStore, QueueRecord, Relay};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

struct Counter(u64);

impl IdSource for Counter {
    fn draw_id(&mut self) -> [u8; 16] {
        self.0 += 1;
        let mut id = [0u8; 16];
        id[8..].copy_from_slice(&self.0.to_be_bytes());
        id
    }
}

struct Q {
    recv_id: [u8; 16],
    recv_cap: [u8; 32],
    keys: CellKeys,
    shape: QueueShape,
}

fn create(relay: &mut Relay<MemStore>, tag: u8, quota: u16) -> Q {
    let recv_cap = [tag; 32];
    let keys = CellKeys::derive(&SecretBytes::new([tag ^ 0xA5; 32])).expect("derive");
    let request = wire::create_request(&CreateFields {
        recv_verifier: recv_verifier(&SecretBytes::new(recv_cap)),
        send_verifier: send_verifier(keys.send_cap()),
        cell_len: 212,
        quota_cells: quota,
        retention_s: 100,
        lifetime_s: 100,
        token: Vec::new(),
    })
    .expect("encodable");
    let answer = relay.handle(&request).expect("answer");
    assert_eq!(answer[0], wire::ST_CREATED);
    Q {
        recv_id: answer[1..17].try_into().expect("16"),
        recv_cap,
        keys,
        shape: QueueShape {
            send_id: answer[17..33].try_into().expect("16"),
            cell_len: 212,
        },
    }
}

fn frame(n: u16) -> Vec<u8> {
    let mut f: Vec<u8> = (0..40).map(|i| (i as u8).wrapping_mul(3)).collect();
    f[0] = (n >> 8) as u8;
    f[1] = n as u8;
    f
}

fn put_req(q: &Q, cap: &[u8; 32], cell: &[u8]) -> Vec<u8> {
    wire::put_request(&q.shape.send_id, cap, cell)
}

fn invariants(queues: &[QueueRecord]) {
    for q in queues {
        assert!(q.cells.len() <= usize::from(q.quota_cells), "over quota");
        for w in q.cells.windows(2) {
            assert!(w[0].seq < w[1].seq, "seqs not increasing");
        }
        if let Some(last) = q.cells.last() {
            assert!(q.next_seq > last.seq, "next_seq not above the held cells");
        }
        let mut digests: Vec<_> = q.cells.iter().map(|c| c.digest).collect();
        digests.sort_unstable();
        digests.dedup();
        assert_eq!(digests.len(), q.cells.len(), "a digest stored twice");
        for c in &q.cells {
            assert_eq!(c.digest, cell_digest(&c.cell));
            assert_eq!(c.cell.len(), usize::from(q.cell_len));
        }
    }
}

fn mutate(rng: &mut Rng, input: &[u8]) -> Vec<u8> {
    let mut out = input.to_vec();
    match rng.below(6) {
        0 if !out.is_empty() => {
            let at = rng.below(out.len() as u64) as usize;
            out[at] ^= 1 << rng.below(8);
        }
        1 if !out.is_empty() => {
            let at = rng.below(out.len() as u64) as usize;
            out[at] = rng.next() as u8;
        }
        2 => {
            let keep = rng.below(out.len() as u64 + 1) as usize;
            out.truncate(keep);
        }
        3 => {
            let extra = rng.below(300) as usize;
            out.extend(rng.bytes(extra));
        }
        4 if out.len() > 49 => {
            // a count or length byte
            let at = [49usize, 57, 77, 66, 68][rng.below(5) as usize].min(out.len() - 1);
            out[at] = rng.next() as u8;
        }
        _ => {
            if !out.is_empty() {
                out[0] = rng.next() as u8;
            }
        }
    }
    out
}

#[test]
fn review_fuzz_relay_requests_no_panic_and_refusals_change_nothing() {
    let mut relay = Relay::new(MemStore::new(), Box::new(Counter(0)));
    let a = create(&mut relay, 1, 6);
    let b = create(&mut relay, 2, 1024);
    let mut valid: Vec<Vec<u8>> = Vec::new();
    for n in 0..8u16 {
        for q in [&a, &b] {
            let cell = seal_cell(&q.keys, &q.shape, &frame(n)).expect("seal");
            let req = put_req(q, q.keys.send_cap().expose(), &cell);
            // Queue `a` (quota 6) fills up: QUOTA from its seventh cell on.
            let want = if q.recv_id == a.recv_id && n >= 6 {
                wire::ST_QUOTA
            } else {
                wire::ST_STORED
            };
            assert_eq!(relay.handle(&req).expect("answer")[0], want);
            valid.push(req);
            let mut del = Vec::new();
            del.push(wire::OP_DELETE);
            del.extend_from_slice(&q.recv_id);
            del.extend_from_slice(&q.recv_cap);
            del.push(1);
            del.extend_from_slice(&(u64::from(n) + 1).to_be_bytes());
            del.extend_from_slice(&cell_digest(&cell));
            valid.push(del);
        }
    }
    for q in [&a, &b] {
        valid.push(wire::fetch_request(&q.recv_id, &q.recv_cap, 0, 16));
        valid.push(wire::fetch_request(&q.recv_id, &q.recv_cap, 3, 2));
    }
    valid.push(
        wire::create_request(&CreateFields {
            recv_verifier: recv_verifier(&SecretBytes::new([1; 32])),
            send_verifier: send_verifier(a.keys.send_cap()),
            cell_len: 212,
            quota_cells: 6,
            retention_s: 100,
            lifetime_s: 100,
            token: vec![7; 5],
        })
        .expect("encodable"),
    );
    let mut rng = Rng(0x00_E1A7);
    let (mut changed, mut refused) = (0u32, 0u32);
    for i in 0..6_000u32 {
        let request = if i % 4 == 0 {
            let n = rng.below(400) as usize;
            rng.bytes(n)
        } else {
            let base = valid[rng.below(valid.len() as u64) as usize].clone();
            if rng.below(5) == 0 {
                base
            } else {
                mutate(&mut rng, &base)
            }
        };
        let before = relay.store().snapshot();
        let commits = relay.store().commit_count();
        let answer = relay.handle(&request).expect("no crash armed");
        let after = relay.store().snapshot();
        invariants(&after);
        let status = *answer.first().expect("an answer has a status");
        let new_queue = after.len() > before.len();
        let changes_allowed = match status {
            wire::ST_STORED => answer.get(1) == Some(&0),
            wire::ST_DONE => answer.get(1).is_some_and(|n| *n > 0),
            wire::ST_CREATED => new_queue,
            _ => false,
        };
        if changes_allowed {
            changed += 1;
            assert_eq!(
                relay.store().commit_count(),
                commits + 1,
                "one commit per change"
            );
            assert_ne!(
                before, after,
                "an answer that claims a change changed nothing"
            );
        } else {
            refused += 1;
            assert_eq!(before, after, "status {status:#x} changed the store");
            assert_eq!(relay.store().commit_count(), commits);
        }
    }
    assert!(
        changed > 20 && refused > 1000,
        "fuzz did too little ({changed}, {refused})"
    );
}

#[test]
fn review_capabilities_are_not_interchangeable() {
    let mut relay = Relay::new(MemStore::new(), Box::new(Counter(0)));
    let q = create(&mut relay, 9, 16);
    let cell = seal_cell(&q.keys, &q.shape, &frame(1)).expect("seal");
    // Receive capability (and its id) used to PUT: NOQUEUE.
    let as_recv = wire::put_request(&q.recv_id, &q.recv_cap, &cell);
    assert_eq!(
        relay.handle(&as_recv).expect("answer"),
        vec![wire::ST_NOQUEUE]
    );
    let recv_cap_on_send_id = put_req(&q, &q.recv_cap, &cell);
    assert_eq!(
        relay.handle(&recv_cap_on_send_id).expect("answer"),
        vec![wire::ST_NOQUEUE]
    );
    // Store one cell legitimately.
    let ok = put_req(&q, q.keys.send_cap().expose(), &cell);
    assert_eq!(relay.handle(&ok).expect("answer"), vec![wire::ST_STORED, 0]);
    // Send capability used to FETCH or DELETE, by either id: NOQUEUE.
    let send_cap = *q.keys.send_cap().expose();
    for id in [q.recv_id, q.shape.send_id] {
        let fetch = wire::fetch_request(&id, &send_cap, 0, 16);
        assert_eq!(
            relay.handle(&fetch).expect("answer"),
            vec![wire::ST_NOQUEUE]
        );
        let del = wire::delete_request(&id, &send_cap, &[(1, cell_digest(&cell))]).expect("del");
        assert_eq!(relay.handle(&del).expect("answer"), vec![wire::ST_NOQUEUE]);
    }
    assert_eq!(relay.store().snapshot()[0].cells.len(), 1);
}

#[test]
fn review_quota_never_evicts_and_seq_is_never_reused() {
    let mut relay = Relay::new(MemStore::new(), Box::new(Counter(0)));
    let q = create(&mut relay, 4, 2);
    let cap = *q.keys.send_cap().expose();
    let c: Vec<Vec<u8>> = (0..4u16)
        .map(|n| seal_cell(&q.keys, &q.shape, &frame(n)).expect("seal"))
        .collect();
    assert_eq!(
        relay.handle(&put_req(&q, &cap, &c[0])).expect("a"),
        vec![wire::ST_STORED, 0]
    );
    assert_eq!(
        relay.handle(&put_req(&q, &cap, &c[1])).expect("a"),
        vec![wire::ST_STORED, 0]
    );
    assert_eq!(
        relay.handle(&put_req(&q, &cap, &c[2])).expect("a"),
        vec![wire::ST_QUOTA]
    );
    // A duplicate at quota is still STORED dup 1 (draft 4.3: P3 before P4).
    assert_eq!(
        relay.handle(&put_req(&q, &cap, &c[1])).expect("a"),
        vec![wire::ST_STORED, 1]
    );
    let seqs: Vec<u64> = relay.store().snapshot()[0]
        .cells
        .iter()
        .map(|x| x.seq)
        .collect();
    assert_eq!(seqs, vec![1, 2], "nothing evicted");
    // Delete seq 2, put again: seq 3, not 2.
    let del = wire::delete_request(&q.recv_id, &q.recv_cap, &[(2, cell_digest(&c[1]))]).expect("d");
    assert_eq!(relay.handle(&del).expect("a"), vec![wire::ST_DONE, 1]);
    assert_eq!(
        relay.handle(&put_req(&q, &cap, &c[1])).expect("a"),
        vec![wire::ST_STORED, 0]
    );
    let seqs: Vec<u64> = relay.store().snapshot()[0]
        .cells
        .iter()
        .map(|x| x.seq)
        .collect();
    assert_eq!(seqs, vec![1, 3], "a deleted sequence number is not reused");
    // DELETE with the right seq and a wrong digest erases nothing.
    let wrong =
        wire::delete_request(&q.recv_id, &q.recv_cap, &[(3, cell_digest(&c[0]))]).expect("d");
    assert_eq!(relay.handle(&wrong).expect("a"), vec![wire::ST_DONE, 0]);
    assert_eq!(relay.store().snapshot()[0].cells.len(), 2);
}

/// Mutant r11: a commit whose second change fails leaves nothing of the
/// first (`Store::commit`: "every change atomically and durably, or none").
#[test]
fn review_memstore_commit_is_all_or_nothing() {
    use cairn_relay::{Change, Store, StoreError};
    let mut relay = Relay::new(MemStore::new(), Box::new(Counter(0)));
    let q = create(&mut relay, 6, 8);
    let cap = *q.keys.send_cap().expose();
    for n in 0..2u16 {
        let cell = seal_cell(&q.keys, &q.shape, &frame(n)).expect("seal");
        assert_eq!(
            relay.handle(&put_req(&q, &cap, &cell)).expect("a"),
            vec![wire::ST_STORED, 0]
        );
    }
    let before = relay.store().snapshot();
    let commits = relay.store().commit_count();
    let result = relay.store_mut().commit(vec![
        Change::EraseCell {
            recv_id: q.recv_id,
            seq: 1,
        },
        Change::EraseCell {
            recv_id: q.recv_id,
            seq: 99,
        },
    ]);
    assert_eq!(result, Err(StoreError::Failed));
    assert_eq!(
        relay.store().snapshot(),
        before,
        "a failed commit changed the store"
    );
    assert_eq!(relay.store().commit_count(), commits);
}

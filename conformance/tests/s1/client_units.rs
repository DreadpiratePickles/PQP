//! Units of the queue client (draft 4.6, plan unit S1-U1 "Delete and pass rule"),
//! against the real in-memory relay over the in-process transport, with a
//! scripted fake for "offer this frame to the core" (`support::ScriptCore`), so
//! none of them depends on the node.
#![allow(clippy::too_many_lines)]

use cairn_mailbox::{
    put_frame, CellKeys, ClientError, CycleEnd, PutError, PutOutcome, QueueClient, QueueShape,
    RecvQueue,
};
use cairn_primitives::SecretBytes;
use cairn_relay::{CrashPoint, SharedRelay, Store};

use crate::support::*;

const CL: u16 = 212;
const SESSION: u32 = 7;

struct Rig {
    relay: SharedRelay,
    w: Wire,
    q: Q,
    log: EvLog,
}

impl Rig {
    fn new(cell_len: u16, quota: u16) -> Rig {
        let mut f = Fx::new();
        let q = f.queue(1, cell_len, quota);
        Rig {
            relay: share(f.r),
            w: f.w,
            q,
            log: new_log(),
        }
    }

    fn keys(&self) -> CellKeys {
        CellKeys::derive(&SecretBytes::new(self.q.ind.queue_secret)).expect("derive")
    }

    fn shape(&self) -> QueueShape {
        QueueShape {
            send_id: self.q.send_id,
            cell_len: self.q.cell_len,
        }
    }

    fn client(&self, max_cells: u8) -> QueueClient {
        QueueClient::new(
            RecvQueue {
                session: SESSION,
                recv_id: self.q.recv_id,
                recv_cap: SecretBytes::new(self.q.recv_cap),
                keys: self.keys(),
                shape: self.shape(),
            },
            max_cells,
        )
    }

    fn tap(&self) -> Tap {
        Tap::new(&self.relay, &self.log)
    }

    /// Puts a cell straight into the relay (what a sender's PUT does), whatever its content.
    fn put_raw(&self, cell: &[u8]) -> Resp {
        let request = self.w.put_bytes(&self.q.send_id, &self.q.send_cap(), cell);
        let answer = self.relay.lock().unwrap().handle(&request).expect("answer");
        self.w.parse(&answer, self.q.cell_len as usize)
    }

    /// An honest cell for frame number `n` (independent construction), put into the relay.
    fn put_n(&self, n: u16) -> (Vec<u8>, Vec<u8>) {
        let f = frame(n, 40);
        let cell = self
            .q
            .ind
            .cell(&self.q.send_id, self.q.cell_len as usize, &f);
        assert_eq!(self.put_raw(&cell), Resp::Stored { dup: 0 });
        (f, cell)
    }

    fn held(&self) -> Vec<(u64, [u8; 32])> {
        let g = self.relay.lock().unwrap();
        g.store()
            .find_by_recv_id(&self.q.recv_id)
            .unwrap()
            .cells
            .iter()
            .map(|c| (c.seq, c.digest))
            .collect()
    }

    fn requests(&self, op: u8) -> Vec<Vec<u8>> {
        self.log
            .borrow()
            .iter()
            .filter_map(|e| match e {
                Ev::Request { op: o, bytes } if *o == op => Some(bytes.clone()),
                _ => None,
            })
            .collect()
    }

    fn ops(&self) -> Vec<u8> {
        self.log
            .borrow()
            .iter()
            .filter_map(|e| {
                if let Ev::Request { op, .. } = e {
                    Some(*op)
                } else {
                    None
                }
            })
            .collect()
    }
}

fn position(log: &EvLog, pred: impl Fn(&Ev) -> bool) -> Vec<usize> {
    log.borrow()
        .iter()
        .enumerate()
        .filter(|(_, e)| pred(e))
        .map(|(i, _)| i)
        .collect()
}

/// The delete rule's order: every DELETE comes after the offer of every frame it names.
fn assert_deletes_follow_their_offers(rig: &Rig, cells: &[(Vec<u8>, Vec<u8>)]) {
    let by_digest: Vec<([u8; 32], &Vec<u8>)> =
        cells.iter().map(|(f, c)| (digest_of(c), f)).collect();
    let delete_op = rig.w.delete.op();
    for at in position(
        &rig.log,
        |e| matches!(e, Ev::Request { op, .. } if *op == delete_op),
    ) {
        let Ev::Request { bytes, .. } = rig.log.borrow()[at].clone() else {
            unreachable!()
        };
        for (_, digest) in rig.w.delete_entries(&bytes) {
            let frame = by_digest
                .iter()
                .find(|(d, _)| *d == digest)
                .map(|(_, f)| (*f).clone());
            let Some(frame) = frame else { continue };
            let offered = position(&rig.log, |e| e == &Ev::Offer(frame.clone()));
            assert!(
                offered.iter().any(|o| *o < at),
                "a DELETE named a cell whose frame had not been offered to the core yet"
            );
        }
    }
}

pub fn s1_client_deletes_a_cell_only_after_its_frame_was_accepted() {
    let rig = Rig::new(CL, 16);
    let cells: Vec<_> = (1..=3).map(|n| rig.put_n(n)).collect();
    let mut core = ScriptCore::new(&rig.log);
    for (f, _) in &cells {
        core.accept(f);
    }
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.end, CycleEnd::Drained);
    assert_eq!(report.deleted, 3);
    assert!(rig.held().is_empty(), "every accepted cell is gone");
    assert_eq!(
        core.offers,
        cells.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>(),
        "offered in sequence order, once each"
    );
    assert_deletes_follow_their_offers(&rig, &cells);
    for (_, cell) in &cells {
        assert!(
            client.deleted_set_contains(&digest_of(cell)),
            "the digest of a cell deleted after Accepted"
        );
    }
}

pub fn s1_client_never_deletes_on_notag_and_accepts_at_a_later_cycle() {
    let rig = Rig::new(CL, 16);
    let cells: Vec<_> = (1..=2).map(|n| rig.put_n(n)).collect();
    let mut core = ScriptCore::new(&rig.log);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::Drained, 0));
    assert_eq!(rig.held().len(), 2, "NoTag keeps the cell");
    assert!(
        rig.requests(rig.w.delete.op()).is_empty(),
        "no DELETE on NoTag"
    );
    // The frame becomes acceptable (a frame ahead of the window, a RESYNC later): the cell is still there.
    core.accept(&cells[0].0);
    assert_eq!(client.poll(&mut link, &mut core).expect("poll").deleted, 1);
    assert_eq!(rig.held(), vec![(2, digest_of(&cells[1].1))]);
    core.accept(&cells[1].0);
    assert_eq!(client.poll(&mut link, &mut core).expect("poll").deleted, 1);
    assert!(rig.held().is_empty());
    assert_deletes_follow_their_offers(&rig, &cells);
}

pub fn s1_client_never_deletes_on_kept() {
    let rig = Rig::new(CL, 16);
    let cells: Vec<_> = (1..=2).map(|n| rig.put_n(n)).collect();
    let mut core = ScriptCore::new(&rig.log);
    for (f, _) in &cells {
        core.keep(f);
    }
    let mut link = rig.tap();
    let mut client = rig.client(16);
    for _ in 0..3 {
        let report = client.poll(&mut link, &mut core).expect("poll");
        assert_eq!(report.deleted, 0);
        assert_eq!(rig.held().len(), 2, "Kept keeps the cell");
    }
    assert!(
        rig.requests(rig.w.delete.op()).is_empty(),
        "no DELETE on Kept"
    );
}

pub fn s1_client_not_committed_ends_the_cycle_after_deleting_only_what_was_eligible() {
    let rig = Rig::new(CL, 16);
    // seq 1: a cell the envelope refuses (damaged); seq 2: accepted; seq 3: not committed; seq 4: acceptable.
    let honest = rig.q.ind.cell(&rig.q.send_id, CL as usize, &frame(900, 40));
    let mut damaged = honest.clone();
    damaged[5] ^= 1;
    assert_eq!(rig.put_raw(&damaged), Resp::Stored { dup: 0 });
    let c2 = rig.put_n(2);
    let c3 = rig.put_n(3);
    let c4 = rig.put_n(4);
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c2.0);
    core.refuse_commit(&c3.0);
    core.accept(&c4.0);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.end, CycleEnd::NotCommitted);
    assert_eq!(
        report.deleted, 2,
        "the refused envelope and the accepted frame"
    );
    assert_eq!(
        core.offers,
        vec![c2.0.clone(), c3.0.clone()],
        "nothing after the NotCommitted frame is offered, no pass"
    );
    assert_eq!(
        rig.held(),
        vec![(3, digest_of(&c3.1)), (4, digest_of(&c4.1))]
    );
    assert_eq!(
        rig.ops(),
        vec![rig.w.fetch.op(), rig.w.delete.op()],
        "FETCH, DELETE, and the cycle ends"
    );
    // At a later poll, once the commit works, the rest goes through.
    core.lift_refusal(&c3.0);
    core.accept(&c3.0);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.end, CycleEnd::Drained);
    assert!(rig.held().is_empty());
    assert_deletes_follow_their_offers(&rig, &[c2, c3, c4]);
}

pub fn s1_client_not_committed_first_deletes_nothing_and_sends_no_empty_delete() {
    let rig = Rig::new(CL, 16);
    let c1 = rig.put_n(1);
    let c2 = rig.put_n(2);
    let mut core = ScriptCore::new(&rig.log);
    core.refuse_commit(&c1.0);
    core.accept(&c2.0);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::NotCommitted, 0));
    assert_eq!(core.offers, vec![c1.0.clone()]);
    assert_eq!(rig.held().len(), 2);
    assert_eq!(
        rig.ops(),
        vec![rig.w.fetch.op()],
        "an empty list sends no DELETE"
    );
}

pub fn s1_client_deletes_envelope_refused_cells_and_never_offers_them() {
    let rig = Rig::new(CL, 16);
    let ind = &rig.q.ind;
    let good = frame(1, 40);
    let honest = ind.cell(&rig.q.send_id, CL as usize, &good);
    // E-02: a flipped byte; E-02: sealed under another send_id; E-03: a dirty padding byte; E-03: frame_len 20.
    let mut flipped = ind.cell(&rig.q.send_id, CL as usize, &frame(2, 40));
    flipped[100] ^= 1;
    let mut other_id = rig.q.send_id;
    other_id[0] ^= 1;
    let other_queue = ind.cell(&other_id, CL as usize, &frame(3, 40));
    let body = CL as usize - 28;
    let mut dirty = plain(40, &frame(4, 40), body);
    *dirty.last_mut().unwrap() = 9;
    let e03_pad = ind.forge(
        CL as usize,
        CL,
        &rig.q.send_id,
        ind.nonce_for(&frame(4, 40)),
        &dirty,
    );
    let short = frame(5, 20);
    let e03_len = ind.forge(
        CL as usize,
        CL,
        &rig.q.send_id,
        ind.nonce_for(&short),
        &plain(20, &short, body),
    );
    for bad in [&flipped, &other_queue, &e03_pad, &e03_len] {
        assert_eq!(rig.put_raw(bad), Resp::Stored { dup: 0 });
    }
    assert_eq!(rig.put_raw(&honest), Resp::Stored { dup: 0 });
    // The honest frame is NoTag: kept. The four refused cells are deleted regardless.
    let mut core = ScriptCore::new(&rig.log);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.envelope_refused, 4);
    assert_eq!(report.deleted, 4);
    assert_eq!(
        core.offers,
        vec![good.clone()],
        "only the cell that opened is offered; an E-row delivers nothing"
    );
    assert_eq!(rig.held(), vec![(5, digest_of(&honest))]);
    // Run again with the honest frame accepted: now the queue empties.
    core.accept(&good);
    client.poll(&mut link, &mut core).expect("poll");
    assert!(rig.held().is_empty());
}

/// Decision for the controller: draft 8.3 Q-06 says a CELLS answer with a cell of the wrong
/// length closes the link and acts on nothing, so E-01 (draft 8.2) cannot be reached through
/// a well-formed answer. The client treats it as a bad response: nothing offered, nothing deleted.
pub fn s1_client_a_wrong_length_cell_in_an_answer_is_not_acted_on() {
    let rig = Rig::new(CL, 16);
    let good = rig.q.ind.cell(&rig.q.send_id, CL as usize, &frame(1, 40));
    let short = good[..CL as usize - 1].to_vec();
    let mut link = Scripted {
        answers: vec![Ok(rig.w.cells_bytes(&[(1, good.clone()), (2, short)]))],
        requests: vec![],
    };
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&frame(1, 40));
    let mut client = rig.client(16);
    assert_eq!(
        client.poll(&mut link, &mut core),
        Err(ClientError::BadResponse)
    );
    assert!(
        core.offers.is_empty(),
        "nothing in a refused answer is offered"
    );
    assert_eq!(link.requests.len(), 1, "no DELETE, no second FETCH");
}

pub fn s1_client_deleted_digest_set_deletes_a_reput_cell_without_offering_it() {
    let rig = Rig::new(CL, 16);
    let c1 = rig.put_n(1);
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c1.0);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    assert_eq!(client.poll(&mut link, &mut core).expect("poll").deleted, 1);
    assert_eq!(core.times_offered(&c1.0), 1);
    // The sender re-puts the identical cell (deterministic): the relay stores it again.
    assert_eq!(rig.put_raw(&c1.1), Resp::Stored { dup: 0 });
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.deleted, 1, "deleted from the set");
    assert_eq!(core.times_offered(&c1.0), 1, "and not offered again");
    assert!(rig.held().is_empty());
}

pub fn s1_client_deleted_digest_set_holds_the_last_n_digests() {
    let w = Wire::read();
    let n = w.deleted_set_size;
    let rig = Rig::new(CL, (n + 20) as u16);
    let cells: Vec<_> = (0..=n as u16).map(|i| rig.put_n(i)).collect();
    let mut core = ScriptCore::new(&rig.log);
    for (f, _) in &cells {
        core.accept(f);
    }
    let mut link = rig.tap();
    let mut client = rig.client(w.fetch_max_cells);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.deleted, n + 1);
    assert!(rig.held().is_empty());
    assert_eq!(client.deleted_set_len(), n, "the last {n} digests only");
    assert!(
        !client.deleted_set_contains(&digest_of(&cells[0].1)),
        "the oldest digest fell out"
    );
    assert!(client.deleted_set_contains(&digest_of(&cells[1].1)));
    assert!(client.deleted_set_contains(&digest_of(&cells[n].1)));
    // A re-put of the oldest is offered again (and the fake core finds no tag: kept); the newest is not offered.
    rig.put_raw(&cells[0].1);
    rig.put_raw(&cells[n].1);
    client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(core.times_offered(&cells[0].0), 2, "offered again");
    assert_eq!(core.times_offered(&cells[n].0), 1, "not offered again");
    assert_eq!(
        rig.held().len(),
        1,
        "the oldest stays (NoTag), the newest was deleted without an offer"
    );
}

pub fn s1_client_deleted_digest_set_is_ram_only() {
    let rig = Rig::new(CL, 16);
    let c1 = rig.put_n(1);
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c1.0);
    let mut link = rig.tap();
    rig.client(16).poll(&mut link, &mut core).expect("poll");
    // A new client (a reboot) has an empty set: a re-put cell is offered again, found no tag, and kept.
    assert_eq!(rig.put_raw(&c1.1), Resp::Stored { dup: 0 });
    let mut rebooted = rig.client(16);
    assert!(!rebooted.deleted_set_contains(&digest_of(&c1.1)));
    let report = rebooted.poll(&mut link, &mut core).expect("poll");
    assert_eq!(core.times_offered(&c1.0), 2);
    assert_eq!(report.deleted, 0, "NoTag never deletes");
    assert_eq!(rig.held().len(), 1);
}

/// A reordering: the frames arrive in the reverse of the order the core accepts them. Each pass makes one
/// frame acceptable; passes re-offer only the kept frames, in sequence order, while the last pass made progress.
pub fn s1_client_passes_reoffer_kept_frames_while_a_pass_makes_progress() {
    let rig = Rig::new(CL, 16);
    let (c3, c2, c1) = (rig.put_n(3), rig.put_n(2), rig.put_n(1)); // seq 1, 2, 3
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c1.0);
    core.accept_after(&c2.0, &c1.0);
    core.accept_after(&c3.0, &c2.0);
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::Drained, 3));
    let expected: Vec<Vec<u8>> = vec![
        c3.0.clone(),
        c2.0.clone(),
        c1.0.clone(), // pass 1: only the last is accepted
        c3.0.clone(),
        c2.0.clone(), // pass 2: the kept two; c2 is accepted
        c3.0.clone(), // pass 3: c3
    ];
    assert_eq!(core.offers, expected);
    assert!(rig.held().is_empty());
    assert_eq!(
        rig.requests(rig.w.delete.op()).len(),
        1,
        "one DELETE for the page, after the passes"
    );
    assert_deletes_follow_their_offers(&rig, &[c1, c2, c3]);
}

pub fn s1_client_passes_stop_when_a_pass_makes_no_progress() {
    let rig = Rig::new(CL, 16);
    let (c2, c1, c3) = (rig.put_n(2), rig.put_n(1), rig.put_n(3)); // seq 1, 2, 3
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c1.0);
    core.accept_after(&c3.0, &c2.0); // c2 is never accepted, so c3 never is
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!(report.deleted, 1);
    let expected = vec![
        c2.0.clone(),
        c1.0.clone(),
        c3.0.clone(),
        c2.0.clone(),
        c3.0.clone(),
    ];
    assert_eq!(
        core.offers, expected,
        "pass 1 made progress, pass 2 made none, no pass 3"
    );
    assert_eq!(
        rig.held(),
        vec![(1, digest_of(&c2.1)), (3, digest_of(&c3.1))]
    );
}

/// The passes are bounded by `max_cells` (draft 4.6 step 5): a page of `max_cells` cells in the worst order
/// is accepted in at most that many passes, and no more offers are made.
pub fn s1_client_passes_never_exceed_max_cells() {
    for max_cells in [2u8, 3, 5] {
        let rig = Rig::new(CL, 16);
        let n = max_cells as u16;
        let cells: Vec<_> = (1..=n).rev().map(|i| rig.put_n(i)).collect(); // seq 1 holds frame n, ...
        let mut core = ScriptCore::new(&rig.log);
        let by_n: Vec<&(Vec<u8>, Vec<u8>)> = cells.iter().rev().collect(); // frame 1 first
        core.accept(&by_n[0].0);
        for i in 1..by_n.len() {
            core.accept_after(&by_n[i].0, &by_n[i - 1].0);
        }
        let mut link = rig.tap();
        let mut client = rig.client(max_cells);
        let report = client.poll(&mut link, &mut core).expect("poll");
        assert_eq!(report.deleted, max_cells as usize, "max_cells {max_cells}");
        let k = max_cells as usize;
        assert_eq!(
            core.offers.len(),
            k * (k + 1) / 2,
            "passes of k, k-1, ..., 1 offers (max_cells {max_cells})"
        );
        assert!(rig.held().is_empty());
    }
}

/// Paging with `after_seq`, and cells kept across cycles until their predecessors come (draft 4.6 steps 2, 5).
pub fn s1_client_pages_with_after_seq_and_keeps_cells_across_cycles() {
    let rig = Rig::new(CL, 16);
    let (c3, c2, c1) = (rig.put_n(3), rig.put_n(2), rig.put_n(1)); // seq 1, 2, 3
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&c1.0);
    core.accept_after(&c2.0, &c1.0);
    core.accept_after(&c3.0, &c2.0);
    let mut link = rig.tap();
    let mut client = rig.client(2);
    // Cycle 1: page [seq 1, 2] finds no tag; page [seq 3] is accepted and deleted.
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::Drained, 1));
    assert_eq!(
        rig.held(),
        vec![(1, digest_of(&c3.1)), (2, digest_of(&c2.1))]
    );
    let afters: Vec<u64> = rig
        .requests(rig.w.fetch.op())
        .iter()
        .map(|r| rig.w.fetch_after_seq(r))
        .collect();
    assert_eq!(
        afters,
        vec![0, 2, 3],
        "after_seq is the highest number of the previous page; the last page is empty"
    );
    // Cycle 2: the kept cells are fetched again and now go through.
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::Drained, 2));
    assert!(rig.held().is_empty());
    assert_deletes_follow_their_offers(&rig, &[c1, c2, c3]);
}

pub fn s1_client_does_not_fetch_a_session_the_node_does_not_serve() {
    let rig = Rig::new(CL, 16);
    let cells: Vec<_> = (1..=2).map(|n| rig.put_n(n)).collect();
    let mut core = ScriptCore::new(&rig.log);
    for (f, _) in &cells {
        core.accept(f);
    }
    core.served = false;
    let mut link = rig.tap();
    let mut client = rig.client(16);
    let report = client.poll(&mut link, &mut core).expect("poll");
    assert_eq!((report.end, report.deleted), (CycleEnd::NotServed, 0));
    assert!(
        rig.ops().is_empty(),
        "not a single request is sent for an unserved session"
    );
    assert!(core.offers.is_empty());
    assert_eq!(rig.held().len(), 2, "none of its cells is deleted");
    core.served = true;
    assert_eq!(client.poll(&mut link, &mut core).expect("poll").deleted, 2);
    assert!(rig.held().is_empty());
}

pub fn s1_client_never_puts_a_frame_longer_than_the_cell_allows() {
    let rig = Rig::new(CL, 16);
    let keys = rig.keys();
    let shape = rig.shape();
    let max = CL as usize - rig.w.cell_overhead;
    let mut link = rig.tap();
    for len in [max + 1, max + 2, 3 * CL as usize, 10_000] {
        let f = frame(1, len);
        assert_eq!(
            put_frame(&mut link, &shape, &keys, &f),
            Err(PutError::FrameTooLong),
            "{len} bytes"
        );
    }
    for len in [0usize, 1, rig.w.min_frame - 1] {
        let f = frame(1, len.max(2));
        assert_eq!(
            put_frame(&mut link, &shape, &keys, &f[..len]),
            Err(PutError::FrameTooShort),
            "{len} bytes"
        );
    }
    assert!(rig.ops().is_empty(), "no request was sent for any of them");
    assert!(rig.held().is_empty());
    // The boundaries are put.
    for len in [rig.w.min_frame, max] {
        assert_eq!(
            put_frame(&mut link, &shape, &keys, &frame(len as u16, len)),
            Ok(PutOutcome::Stored { dup: false })
        );
    }
    assert_eq!(rig.held().len(), 2);
}

pub fn s1_client_put_reports_duplicate_quota_and_noqueue() {
    let rig = Rig::new(CL, 2);
    let keys = rig.keys();
    let shape = rig.shape();
    let mut link = rig.tap();
    let f1 = frame(1, 50);
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &f1),
        Ok(PutOutcome::Stored { dup: false })
    );
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &f1),
        Ok(PutOutcome::Stored { dup: true }),
        "the same frame makes the same cell"
    );
    assert_eq!(rig.held().len(), 1);
    assert_eq!(
        rig.held()[0].1,
        digest_of(&rig.q.ind.cell(&rig.q.send_id, CL as usize, &f1)),
        "the stored cell is the R7-C10 cell"
    );
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &frame(2, 50)),
        Ok(PutOutcome::Stored { dup: false })
    );
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &frame(3, 50)),
        Ok(PutOutcome::Quota)
    );
    assert_eq!(rig.held().len(), 2, "QUOTA stores nothing");
    let mut unknown = shape;
    unknown.send_id[0] ^= 1;
    assert_eq!(
        put_frame(&mut link, &unknown, &keys, &frame(4, 50)),
        Ok(PutOutcome::NoQueue)
    );
}

pub fn s1_client_a_link_failure_on_fetch_acts_on_nothing() {
    for lose_request in [true, false] {
        let rig = Rig::new(CL, 16);
        let c1 = rig.put_n(1);
        let mut core = ScriptCore::new(&rig.log);
        core.accept(&c1.0);
        let mut link = if lose_request {
            rig.tap().lose_request_at(0)
        } else {
            rig.tap().lose_response_at(0)
        };
        let mut client = rig.client(16);
        assert_eq!(client.poll(&mut link, &mut core), Err(ClientError::Link));
        assert!(core.offers.is_empty());
        assert_eq!(rig.held().len(), 1);
        // The next poll over a working link goes through.
        assert_eq!(client.poll(&mut link, &mut core).expect("poll").deleted, 1);
        assert!(rig.held().is_empty());
    }
}

/// The DELETE's answer is lost: the relay erased the cells, the client reports a link failure, and nothing
/// is offered twice or erased that should not be. The DELETE's request is lost: nothing is erased by that
/// poll, and a cell whose frame was never accepted (here a NoTag one) is never among the erased.
pub fn s1_client_a_lost_delete_never_loses_or_over_deletes() {
    // The DELETE is the second request of the cycle (FETCH, then DELETE).
    let rig = Rig::new(CL, 16);
    let cells: Vec<_> = (1..=2).map(|n| rig.put_n(n)).collect();
    let mut core = ScriptCore::new(&rig.log);
    for (f, _) in &cells {
        core.accept(f);
    }
    let mut link = rig.tap().lose_response_at(1);
    let mut client = rig.client(16);
    assert_eq!(client.poll(&mut link, &mut core), Err(ClientError::Link));
    assert!(rig.held().is_empty(), "the relay handled the DELETE");
    assert_eq!(core.offers.len(), 2);
    assert_eq!(
        client.poll(&mut link, &mut core).expect("poll").end,
        CycleEnd::Drained
    );
    assert_eq!(core.offers.len(), 2, "nothing is offered twice");

    let rig = Rig::new(CL, 16);
    let a = rig.put_n(1);
    let b = rig.put_n(2);
    let never = rig.put_n(3);
    let mut core = ScriptCore::new(&rig.log);
    core.accept(&a.0);
    core.accept(&b.0);
    let mut link = rig.tap().lose_request_at(1);
    let mut client = rig.client(16);
    assert_eq!(client.poll(&mut link, &mut core), Err(ClientError::Link));
    assert_eq!(rig.held().len(), 3, "the lost request erased nothing");
    let _ = client.poll(&mut link, &mut core);
    let held = rig.held();
    assert!(
        held.contains(&(3, digest_of(&never.1))),
        "a NoTag cell is never deleted"
    );
    for (_, d) in held {
        assert!([digest_of(&a.1), digest_of(&b.1), digest_of(&never.1)].contains(&d));
    }
}

pub fn s1_client_put_retry_after_a_relay_crash_stores_the_cell_once() {
    let rig = Rig::new(CL, 16);
    let keys = rig.keys();
    let shape = rig.shape();
    let mut link = rig.tap();
    let f = frame(1, 50);
    rig.relay
        .lock()
        .unwrap()
        .store_mut()
        .arm_crash(CrashPoint::AfterCommit);
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &f),
        Err(PutError::Link),
        "no answer: the relay died after its commit"
    );
    assert_eq!(rig.held().len(), 1, "the cell was committed");
    rig.relay.lock().unwrap().restart();
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &f),
        Ok(PutOutcome::Stored { dup: true }),
        "the retry is a duplicate"
    );
    assert_eq!(rig.held().len(), 1);
    // And a crash before the commit: nothing stored, the retry stores it.
    let g = frame(2, 50);
    rig.relay
        .lock()
        .unwrap()
        .store_mut()
        .arm_crash(CrashPoint::BeforeCommit);
    assert_eq!(put_frame(&mut link, &shape, &keys, &g), Err(PutError::Link));
    assert_eq!(rig.held().len(), 1);
    rig.relay.lock().unwrap().restart();
    assert_eq!(
        put_frame(&mut link, &shape, &keys, &g),
        Ok(PutOutcome::Stored { dup: false })
    );
    assert_eq!(rig.held().len(), 2);
}

// ---------------------------------------------------------------------- the transport

pub fn s1_transport_carries_one_request_and_one_response() {
    let rig = Rig::new(CL, 16);
    let mut link = InProcessLinkProbe::new(&rig);
    let request = rig.w.fetch_bytes(&rig.q.recv_id, &rig.q.recv_cap, 0, 4);
    let answer = link.exchange(&request).expect("answer");
    assert_eq!(
        rig.w.parse(&answer, CL as usize),
        Resp::Cells { cells: vec![] }
    );
    assert_eq!(link.inner.requests(), &[request.clone()]);
    assert_eq!(link.inner.responses(), &[answer.clone()]);
    // Several requests, in order.
    let cell = rig.q.cell(1, 40);
    let put = rig.w.put_bytes(&rig.q.send_id, &rig.q.send_cap(), &cell);
    link.exchange(&put).expect("answer");
    assert_eq!(link.inner.requests().len(), 2);
    assert_eq!(link.inner.requests()[1], put);
}

pub fn s1_transport_loses_requests_and_responses_on_demand() {
    use cairn_mailbox::TransportError;
    let rig = Rig::new(CL, 16);
    let mut link = InProcessLinkProbe::new(&rig);
    let cell = rig.q.cell(1, 40);
    let put = rig.w.put_bytes(&rig.q.send_id, &rig.q.send_cap(), &cell);
    link.inner.lose_next_request();
    assert_eq!(link.exchange(&put), Err(TransportError::Lost));
    assert!(
        rig.held().is_empty(),
        "a lost request never reached the relay"
    );
    link.inner.lose_next_response();
    assert_eq!(link.exchange(&put), Err(TransportError::Lost));
    assert_eq!(
        rig.held().len(),
        1,
        "a lost response: the relay handled the request"
    );
    assert_eq!(
        rig.w
            .parse(&link.exchange(&put).expect("answer"), CL as usize),
        Resp::Stored { dup: 1 },
        "faults are one-shot"
    );
    assert_eq!(
        link.inner.requests().len(),
        3,
        "lost requests are logged too"
    );
    // A crashed relay gives the client no answer: a link failure.
    rig.relay
        .lock()
        .unwrap()
        .store_mut()
        .arm_crash(CrashPoint::BeforeCommit);
    let other = rig
        .w
        .put_bytes(&rig.q.send_id, &rig.q.send_cap(), &rig.q.cell(2, 40));
    assert_eq!(link.exchange(&other), Err(TransportError::Lost));
    assert_eq!(
        link.exchange(&other),
        Err(TransportError::Lost),
        "still dead until restarted"
    );
    rig.relay.lock().unwrap().restart();
    assert_eq!(
        rig.w
            .parse(&link.exchange(&other).expect("answer"), CL as usize),
        Resp::Stored { dup: 0 }
    );
}

/// A bare in-process link over the rig's relay.
struct InProcessLinkProbe {
    inner: cairn_relay::InProcessLink,
}

impl InProcessLinkProbe {
    fn new(rig: &Rig) -> Self {
        InProcessLinkProbe {
            inner: cairn_relay::InProcessLink::new(rig.relay.clone()),
        }
    }
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, cairn_mailbox::TransportError> {
        use cairn_mailbox::Transport;
        self.inner.exchange(request)
    }
}

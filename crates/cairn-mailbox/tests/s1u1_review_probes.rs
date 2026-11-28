//! Review probes for plan unit S1-U1 (stages/03_verify/output/s1_build_review.md).
//! Written by the reviewer, not by the builder or the oracle session.
//!
//! 1. A seeded fuzz of `wire::parse_response` (random and mutated answers):
//!    no panic, and every `Ok` has exactly the length its status gives.
//! 2. A seeded fuzz of `QueueClient::poll` against a malicious relay and a core
//!    that answers random dispositions: no panic, and every DELETE entry the
//!    client sends names a cell that the envelope refuses or whose frame the
//!    core returned `Accepted` for (the delete rule of draft 4.6).
//! 3. Small deterministic probes of the delete rule.
#![forbid(unsafe_code)]

use std::collections::HashSet;

use cairn_core::node::Disposition;
use cairn_mailbox::wire::{self, Response};
use cairn_mailbox::{
    cell_digest, open_cell, seal_cell, CellKeys, ClientError, CoreSink, CycleEnd, QueueClient,
    QueueShape, RecvQueue, Transport, TransportError,
};
use cairn_primitives::SecretBytes;

/// splitmix64: a small seeded stream, so every run is the same.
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

fn mutate(rng: &mut Rng, input: &[u8]) -> Vec<u8> {
    let mut out = input.to_vec();
    match rng.below(5) {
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
            let extra = rng.below(40) as usize;
            out.extend(rng.bytes(extra));
        }
        _ => {
            if !out.is_empty() {
                out[0] = rng.next() as u8;
            }
        }
    }
    out
}

const SECRET: [u8; 32] = [0x5A; 32];
const RECV_CAP: [u8; 32] = [0x3C; 32];
const SHAPE: QueueShape = QueueShape {
    send_id: [0x11; 16],
    cell_len: wire::MIN_CELL_LEN,
};

fn keys() -> CellKeys {
    CellKeys::derive(&SecretBytes::new(SECRET)).expect("derive")
}

fn frame(n: u16, len: usize) -> Vec<u8> {
    let mut out: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(13)).collect();
    out[0] = (n >> 8) as u8;
    out[1] = n as u8;
    out
}

fn cells_answer(cells: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![wire::ST_CELLS, 0, 0, 0, 1, 0, 0, 0, 0, cells.len() as u8];
    for (seq, cell) in cells {
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(cell);
    }
    out
}

// ---------------------------------------------------------------- 1. the parser

#[test]
fn review_parse_response_never_panics_and_ok_has_the_exact_length() {
    let mut rng = Rng(0x5331_5531);
    let cell_lens = [0u16, 1, 27, 28, 212, 263, 1000];
    let k = keys();
    let valid: Vec<Vec<u8>> = vec![
        vec![wire::ST_STORED, 0],
        vec![wire::ST_STORED, 1],
        vec![wire::ST_DONE, 3],
        vec![wire::ST_NOQUEUE],
        vec![wire::ST_RATE, 0, 0, 0, 9],
        {
            let mut c = vec![wire::ST_CREATED];
            c.extend(rng.bytes(48));
            c
        },
        cells_answer(&[(1, seal_cell(&k, &SHAPE, &frame(1, 40)).expect("seal"))]),
        cells_answer(&[]),
    ];
    let mut oks = 0u32;
    for i in 0..20_000u32 {
        let cell_len = cell_lens[(i as usize) % cell_lens.len()];
        let input = if i % 3 == 0 {
            let n = rng.below(600) as usize;
            rng.bytes(n)
        } else {
            let base = &valid[rng.below(valid.len() as u64) as usize];
            let mut m = mutate(&mut rng, base);
            if rng.below(4) == 0 {
                m = mutate(&mut rng, &m);
            }
            m
        };
        if let Ok(response) = wire::parse_response(&input, cell_len) {
            oks += 1;
            let want = match &response {
                Response::Created { .. } => wire::CREATED_LEN,
                Response::Stored { .. } | Response::Done { .. } => 2,
                Response::Cells { cells, .. } => {
                    assert!(cells.len() <= usize::from(wire::MAX_PAGE));
                    for (_, c) in cells {
                        assert_eq!(c.len(), usize::from(cell_len));
                    }
                    wire::CELLS_FIXED_LEN + cells.len() * (8 + usize::from(cell_len))
                }
                Response::Rate { .. } => 5,
                _ => 1,
            };
            assert_eq!(input.len(), want, "accepted an answer of the wrong length");
        }
    }
    assert!(
        oks > 100,
        "the fuzz reached too few well-formed answers ({oks})"
    );
}

// ---------------------------------------------------------------- 2. the client

/// A relay that lies: random pages from a pool of valid and damaged cells,
/// mutated answers, wrong statuses, random DONE counts.
struct EvilRelay {
    rng: Rng,
    pool: Vec<Vec<u8>>,
    /// Every DELETE entry the client sent.
    deleted: Vec<(u64, [u8; 32])>,
    /// Every cell the relay showed the client, by digest, as actually sent.
    shown: std::collections::HashMap<[u8; 32], Vec<u8>>,
}

impl Transport for EvilRelay {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        if self.rng.below(40) == 0 {
            return Err(TransportError::Lost);
        }
        match request.first() {
            Some(&wire::OP_FETCH) => {
                assert_eq!(request.len(), wire::FETCH_LEN, "client sent a bad FETCH");
                let after = u64::from_be_bytes(request[49..57].try_into().expect("8"));
                let max = request[57];
                assert!((1..=wire::MAX_PAGE).contains(&max));
                // Often an empty page, so cycles end.
                if self.rng.below(3) == 0 {
                    return Ok(cells_answer(&[]));
                }
                let count = self.rng.below(u64::from(max) + 1) as usize;
                let mut seq = after;
                let mut cells = Vec::new();
                for _ in 0..count {
                    seq = seq.saturating_add(1 + self.rng.below(3));
                    let cell = self.pool[self.rng.below(self.pool.len() as u64) as usize].clone();
                    cells.push((seq, cell));
                }
                let answer = cells_answer(&cells);
                let sent = match self.rng.below(10) {
                    0 => mutate(&mut self.rng, &answer),
                    1 => vec![wire::ST_DONE, 0],
                    2 => {
                        // seq not above after_seq
                        let mut bad = cells.clone();
                        if let Some(first) = bad.first_mut() {
                            first.0 = after;
                        }
                        cells_answer(&bad)
                    }
                    _ => answer,
                };
                if let Ok(Response::Cells { cells, .. }) =
                    wire::parse_response(&sent, SHAPE.cell_len)
                {
                    for (_, c) in cells {
                        self.shown.insert(cell_digest(&c), c);
                    }
                }
                Ok(sent)
            }
            Some(&wire::OP_DELETE) => {
                let count = usize::from(request[49]);
                assert!(
                    (1..=16).contains(&count),
                    "client sent DELETE count {count}"
                );
                assert_eq!(request.len(), 50 + 40 * count, "client sent a bad DELETE");
                for e in request[50..].chunks(40) {
                    let seq = u64::from_be_bytes(e[..8].try_into().expect("8"));
                    self.deleted.push((seq, e[8..].try_into().expect("32")));
                }
                let n = self.rng.below(count as u64 + 2) as u8;
                Ok(match self.rng.below(8) {
                    0 => mutate(&mut self.rng, &[wire::ST_DONE, n]),
                    1 => vec![wire::ST_BUSY],
                    _ => vec![wire::ST_DONE, n],
                })
            }
            _ => panic!("client sent an unexpected request"),
        }
    }
}

struct RandomCore {
    rng: Rng,
    accepted_frames: HashSet<Vec<u8>>,
    offers: u64,
}

impl CoreSink for RandomCore {
    fn serves(&self, _session: u32) -> bool {
        true
    }
    fn offer(&mut self, _session: u32, frame: &[u8]) -> Disposition {
        self.offers += 1;
        let d = match self.rng.below(10) {
            0..=3 => Disposition::Accepted,
            4..=6 => Disposition::NoTag,
            7 | 8 => Disposition::Kept,
            _ => Disposition::NotCommitted,
        };
        if d == Disposition::Accepted {
            self.accepted_frames.insert(frame.to_vec());
        }
        d
    }
}

fn client() -> QueueClient {
    QueueClient::new(
        RecvQueue {
            session: 7,
            recv_id: [0x22; 16],
            recv_cap: SecretBytes::new(RECV_CAP),
            keys: keys(),
            shape: SHAPE,
        },
        wire::MAX_PAGE,
    )
}

#[test]
fn review_fuzz_client_against_an_evil_relay_keeps_the_delete_rule() {
    let k = keys();
    let mut pool = Vec::new();
    let mut good: Vec<(Vec<u8>, Vec<u8>)> = Vec::new(); // (cell, frame)
    for n in 0..24u16 {
        let len = 21 + usize::from(n) * 7 % 160;
        let f = frame(n, len);
        let c = seal_cell(&k, &SHAPE, &f).expect("seal");
        good.push((c.clone(), f));
        pool.push(c);
    }
    let mut rng = Rng(0xE71E);
    for _ in 0..8 {
        let base = pool[rng.below(24) as usize].clone();
        pool.push(
            mutate(&mut rng, &base)
                .into_iter()
                .chain(std::iter::repeat(0))
                .take(212)
                .collect(),
        );
    }
    pool.push(rng.bytes(212));
    let (mut total_deletes, mut total_offers) = (0usize, 0u64);
    for round in 0..400u64 {
        let mut relay = EvilRelay {
            rng: Rng(0x1000 + round),
            pool: pool.clone(),
            deleted: Vec::new(),
            shown: std::collections::HashMap::new(),
        };
        let mut core = RandomCore {
            rng: Rng(0x2000 + round),
            accepted_frames: HashSet::new(),
            offers: 0,
        };
        let mut c = client();
        for _ in 0..12 {
            let _ = c.poll(&mut relay, &mut core);
        }
        total_deletes += relay.deleted.len();
        total_offers += core.offers;
        let accepted_cells: HashSet<[u8; 32]> = good
            .iter()
            .filter(|(_, f)| core.accepted_frames.contains(f))
            .map(|(c, _)| cell_digest(c))
            .collect();
        for (seq, digest) in &relay.deleted {
            let cell = relay
                .shown
                .get(digest)
                .unwrap_or_else(|| panic!("round {round}: deleted a cell never shown"));
            let refused = open_cell(&k, &SHAPE, cell).is_err();
            assert!(
                refused || accepted_cells.contains(digest),
                "round {round}: DELETE of seq {seq} whose frame was never Accepted"
            );
        }
    }
    eprintln!("fuzz: {total_offers} offers, {total_deletes} DELETE entries checked");
    assert!(
        total_deletes > 500 && total_offers > 1000,
        "the fuzz did too little"
    );
}

// ---------------------------------------------------------------- 3. small probes

/// A relay with fixed cells that records every request.
struct Fixed {
    cells: Vec<(u64, Vec<u8>)>,
    requests: Vec<Vec<u8>>,
    lose_deletes: bool,
}

impl Transport for Fixed {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        self.requests.push(request.to_vec());
        match request.first() {
            Some(&wire::OP_FETCH) => {
                let after = u64::from_be_bytes(request[49..57].try_into().expect("8"));
                let max = usize::from(request[57]);
                let page: Vec<(u64, Vec<u8>)> = self
                    .cells
                    .iter()
                    .filter(|(s, _)| *s > after)
                    .take(max)
                    .cloned()
                    .collect();
                Ok(cells_answer(&page))
            }
            Some(&wire::OP_DELETE) => {
                if self.lose_deletes {
                    return Err(TransportError::Lost);
                }
                let mut n = 0u8;
                for e in request[50..].chunks(40) {
                    let seq = u64::from_be_bytes(e[..8].try_into().expect("8"));
                    let before = self.cells.len();
                    self.cells
                        .retain(|(s, c)| !(*s == seq && cell_digest(c).as_slice() == &e[8..]));
                    n += u8::from(self.cells.len() < before);
                }
                Ok(vec![wire::ST_DONE, n])
            }
            _ => Ok(vec![wire::ST_SIZE]),
        }
    }
}

/// A core that accepts only the frames it is told to.
struct Picky {
    accept: HashSet<Vec<u8>>,
    offered: Vec<Vec<u8>>,
}

impl CoreSink for Picky {
    fn serves(&self, _session: u32) -> bool {
        true
    }
    fn offer(&mut self, _session: u32, frame: &[u8]) -> Disposition {
        self.offered.push(frame.to_vec());
        if self.accept.remove(frame) {
            Disposition::Accepted
        } else {
            Disposition::NoTag
        }
    }
}

#[test]
fn review_forty_kept_cells_do_not_starve_a_newer_one() {
    let k = keys();
    let mut cells: Vec<(u64, Vec<u8>)> = (0..40u16)
        .map(|n| {
            (
                u64::from(n) + 1,
                seal_cell(&k, &SHAPE, &frame(n, 30)).expect("seal"),
            )
        })
        .collect();
    let newest = frame(999, 30);
    cells.push((41, seal_cell(&k, &SHAPE, &newest).expect("seal")));
    let mut relay = Fixed {
        cells,
        requests: Vec::new(),
        lose_deletes: false,
    };
    let mut core = Picky {
        accept: [newest.clone()].into_iter().collect(),
        offered: Vec::new(),
    };
    let report = client().poll(&mut relay, &mut core).expect("poll");
    assert_eq!(report.end, CycleEnd::Drained);
    assert_eq!(
        report.deleted, 1,
        "the newest cell, behind 40 kept ones, is reached"
    );
    assert_eq!(relay.cells.len(), 40, "the 40 NoTag cells stay");
}

#[test]
fn review_a_lost_delete_never_turns_into_a_later_delete_of_a_notag_cell() {
    let k = keys();
    let a = frame(1, 30);
    let b = frame(2, 30);
    let mut relay = Fixed {
        cells: vec![
            (1, seal_cell(&k, &SHAPE, &a).expect("seal")),
            (2, seal_cell(&k, &SHAPE, &b).expect("seal")),
        ],
        requests: Vec::new(),
        lose_deletes: true,
    };
    let mut core = Picky {
        accept: [a.clone()].into_iter().collect(),
        offered: Vec::new(),
    };
    let mut c = client();
    assert_eq!(c.poll(&mut relay, &mut core), Err(ClientError::Link));
    assert_eq!(c.deleted_set_len(), 0, "the set is filled only on DONE");
    relay.lose_deletes = false;
    // Next cycle: `a` is now NoTag at the core (already consumed) and `b` too.
    let report = c.poll(&mut relay, &mut core).expect("poll");
    assert_eq!(
        report.deleted, 0,
        "nothing deleted on NoTag after a lost DELETE"
    );
    assert_eq!(relay.cells.len(), 2, "both cells stay as residue");
}

#[test]
fn review_not_committed_deletes_only_what_came_before_it() {
    struct Script(Vec<Disposition>);
    impl CoreSink for Script {
        fn serves(&self, _session: u32) -> bool {
            true
        }
        fn offer(&mut self, _session: u32, _frame: &[u8]) -> Disposition {
            if self.0.is_empty() {
                Disposition::NoTag
            } else {
                self.0.remove(0)
            }
        }
    }
    let k = keys();
    let mut damaged = seal_cell(&k, &SHAPE, &frame(9, 30)).expect("seal");
    damaged[20] ^= 1;
    let cells = vec![
        (1, seal_cell(&k, &SHAPE, &frame(1, 30)).expect("seal")),
        (2, damaged),
        (3, seal_cell(&k, &SHAPE, &frame(3, 30)).expect("seal")),
        (4, seal_cell(&k, &SHAPE, &frame(4, 30)).expect("seal")),
    ];
    let mut relay = Fixed {
        cells,
        requests: Vec::new(),
        lose_deletes: false,
    };
    let mut core = Script(vec![
        Disposition::Accepted,
        Disposition::NotCommitted,
        Disposition::Accepted,
    ]);
    let report = client().poll(&mut relay, &mut core).expect("poll");
    assert_eq!(report.end, CycleEnd::NotCommitted);
    let left: Vec<u64> = relay.cells.iter().map(|(s, _)| *s).collect();
    assert_eq!(
        left,
        vec![3, 4],
        "seq 1 (Accepted) and 2 (E-02) deleted; 3 and 4 kept"
    );
    let fetches = relay
        .requests
        .iter()
        .filter(|r| r[0] == wire::OP_FETCH)
        .count();
    assert_eq!(fetches, 1, "the cycle ends after NotCommitted");
}

// ---------------------------------------------------------------- 4. gaps the mutation pass found

/// A relay that gives one fixed FETCH answer and one fixed DELETE answer.
struct Canned {
    fetch: Vec<u8>,
    done: Vec<u8>,
    deletes: usize,
}

impl Transport for Canned {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        match request.first() {
            Some(&wire::OP_FETCH) => Ok(std::mem::replace(&mut self.fetch, cells_answer(&[]))),
            Some(&wire::OP_DELETE) => {
                self.deletes += 1;
                Ok(self.done.clone())
            }
            _ => Ok(vec![wire::ST_SIZE]),
        }
    }
}

struct AcceptAll(u32);

impl CoreSink for AcceptAll {
    fn serves(&self, _session: u32) -> bool {
        true
    }
    fn offer(&mut self, _session: u32, _frame: &[u8]) -> Disposition {
        self.0 += 1;
        Disposition::Accepted
    }
}

fn client_with(max_cells: u8) -> QueueClient {
    QueueClient::new(
        RecvQueue {
            session: 7,
            recv_id: [0x22; 16],
            recv_cap: SecretBytes::new(RECV_CAP),
            keys: keys(),
            shape: SHAPE,
        },
        max_cells,
    )
}

/// Mutant m12: draft 8.3 Q-06, a sequence number not above `after_seq` or not
/// strictly increasing. Nothing in such an answer is offered or deleted.
#[test]
fn review_q06_a_repeated_or_non_rising_seq_is_not_acted_on() {
    let k = keys();
    let a = seal_cell(&k, &SHAPE, &frame(1, 30)).expect("seal");
    let b = seal_cell(&k, &SHAPE, &frame(2, 30)).expect("seal");
    for page in [
        vec![(0u64, a.clone())],
        vec![(5, a.clone()), (5, b.clone())],
        vec![(5, a.clone()), (4, b.clone())],
    ] {
        let mut relay = Canned {
            fetch: cells_answer(&page),
            done: vec![wire::ST_DONE, 1],
            deletes: 0,
        };
        let mut core = AcceptAll(0);
        assert_eq!(
            client_with(16).poll(&mut relay, &mut core),
            Err(ClientError::BadResponse)
        );
        assert_eq!((core.0, relay.deletes), (0, 0), "acted on a Q-06 answer");
    }
}

/// Mutant m13: a page of more cells than this client's `max_cells` (here 2).
#[test]
fn review_q06_a_page_above_max_cells_is_not_acted_on() {
    let k = keys();
    let page: Vec<(u64, Vec<u8>)> = (1..=3u16)
        .map(|n| {
            (
                u64::from(n),
                seal_cell(&k, &SHAPE, &frame(n, 30)).expect("seal"),
            )
        })
        .collect();
    let mut relay = Canned {
        fetch: cells_answer(&page),
        done: vec![wire::ST_DONE, 3],
        deletes: 0,
    };
    let mut core = AcceptAll(0);
    assert_eq!(
        client_with(2).poll(&mut relay, &mut core),
        Err(ClientError::BadResponse)
    );
    assert_eq!((core.0, relay.deletes), (0, 0));
}

/// Mutant m14: a DONE that claims more erased cells than were named is a bad
/// response, and the digests are not added to the deleted-digest set.
#[test]
fn review_a_done_above_the_count_is_a_bad_response() {
    let k = keys();
    let a = seal_cell(&k, &SHAPE, &frame(1, 30)).expect("seal");
    let mut relay = Canned {
        fetch: cells_answer(&[(1, a.clone())]),
        done: vec![wire::ST_DONE, 2],
        deletes: 0,
    };
    let mut core = AcceptAll(0);
    let mut c = client_with(16);
    assert_eq!(c.poll(&mut relay, &mut core), Err(ClientError::BadResponse));
    assert!(!c.deleted_set_contains(&cell_digest(&a)));
}

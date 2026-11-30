//! S1B-13: a reversed FETCH page is refused, and nothing on it is offered or deleted.
//!
//! `pages_reversed` is counted in the transport before the client parses the page.
//! The accept run has no per-cycle event for `ClientError::BadResponse`, nor for
//! that page's offers and deletes, so this drives `QueueClient::poll` (Q-06,
//! `crates/cairn-mailbox/src/client.rs`, the strictly-increasing sequence check).
#![forbid(unsafe_code)]

use cairn_core::node::Disposition;
use cairn_mailbox::wire::{self, OP_DELETE, OP_FETCH, ST_CELLS, ST_DONE};
use cairn_mailbox::{
    seal_cell, CellKeys, ClientError, CoreSink, QueueClient, QueueShape, RecvQueue, Transport,
    TransportError,
};
use cairn_primitives::SecretBytes;

const SECRET: [u8; 32] = [0x5A; 32];
const RECV_CAP: [u8; 32] = [0x3C; 32];
const SHAPE: QueueShape = QueueShape {
    send_id: [0x11; 16],
    cell_len: wire::MIN_CELL_LEN,
};

fn keys() -> CellKeys {
    CellKeys::derive(&SecretBytes::new(SECRET)).expect("derive")
}

fn frame(n: u16) -> Vec<u8> {
    let mut out: Vec<u8> = (0..cairn_mailbox::MIN_FRAME_LEN)
        .map(|i| (i as u8).wrapping_mul(13))
        .collect();
    out[0] = (n >> 8) as u8;
    out[1] = n as u8;
    out
}

/// A cells answer: status, remaining seconds, expired total, count, then each
/// sequence number and cell. The lengths are the ones `wire::parse_response` reads.
fn cells_answer(cells: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![ST_CELLS, 0, 0, 0, 1, 0, 0, 0, 0, cells.len() as u8];
    for (seq, cell) in cells {
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(cell);
    }
    out
}

/// One FETCH page, then an empty page. A DELETE is counted and answered DONE.
struct Canned {
    fetch: Vec<u8>,
    done: Vec<u8>,
    deletes: usize,
}

impl Transport for Canned {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        match request.first() {
            Some(&OP_FETCH) => Ok(std::mem::replace(&mut self.fetch, cells_answer(&[]))),
            Some(&OP_DELETE) => {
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

fn client() -> QueueClient {
    QueueClient::new(
        RecvQueue {
            session: 7,
            recv_id: [0x22; 16],
            recv_cap: SecretBytes::new(RECV_CAP),
            keys: keys(),
            shape: SHAPE,
        },
        16,
    )
}

fn poll(page: Vec<(u64, Vec<u8>)>) -> (Result<(), ClientError>, u32, usize) {
    let mut relay = Canned {
        fetch: cells_answer(&page),
        done: vec![ST_DONE, page.len() as u8],
        deletes: 0,
    };
    let mut core = AcceptAll(0);
    let result = client().poll(&mut relay, &mut core).map(|_| ());
    (result, core.0, relay.deletes)
}

/// A page whose sequence numbers descend is the reversal the chaos relay applies.
/// The client returns `BadResponse` and neither offers nor deletes. The same
/// cells in ascending order are offered and deleted.
#[test]
fn s1b13_reversed_page_is_refused_and_acted_on_by_nothing() {
    let k = keys();
    let a = seal_cell(&k, &SHAPE, &frame(1)).expect("seal");
    let b = seal_cell(&k, &SHAPE, &frame(2)).expect("seal");
    let (result, offers, deletes) = poll(vec![(5, a.clone()), (4, b.clone())]);
    assert_eq!(result, Err(ClientError::BadResponse));
    assert_eq!(
        (offers, deletes),
        (0, 0),
        "a reversed page was offered or deleted"
    );
    let (result, offers, deletes) = poll(vec![(4, a), (5, b)]);
    assert_eq!(result, Ok(()), "the same page in order was refused");
    assert_eq!(
        (offers, deletes),
        (2, 1),
        "the in-order page was not offered and deleted"
    );
}

//! The minimal queue client of plan unit S1-U1 (draft sections 4.2 and 4.6).
//! Skeleton.

use crate::cell::{CellKeys, QueueShape};
use crate::transport::Transport;
use cairn_core::node::Disposition;
use cairn_primitives::SecretBytes;

/// What the node offers the client: whether it serves a session, and the
/// receive path of one frame.
pub trait CoreSink {
    /// True while the node serves the session: Paired or Pending in the core;
    /// not halted; not unavailable after a read error (draft section 4.6 step 1).
    fn serves(&self, session: u32) -> bool;
    /// Offers one frame to the core's carrier entry point and returns the
    /// frame's disposition (plan unit S1-U1a).
    fn offer(&mut self, session: u32, frame: &[u8]) -> Disposition;
}

/// A queue this node fetches from, with what the harness installed for it
/// (control messages and descriptors come in S1-U3).
#[derive(Debug)]
pub struct RecvQueue {
    /// Opaque to the client: handed back to `CoreSink`.
    pub session: u32,
    pub recv_id: [u8; 16],
    pub recv_cap: SecretBytes<32>,
    pub keys: CellKeys,
    pub shape: QueueShape,
}

/// How a fetch cycle ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CycleEnd {
    /// A FETCH returned 0 cells.
    Drained,
    /// A frame came back `NotCommitted`: the eligible cells were deleted and
    /// the cycle ended (draft section 4.6 step 4).
    NotCommitted,
    /// The node does not serve the session: nothing was sent.
    NotServed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CycleReport {
    pub end: CycleEnd,
    /// Cells the relay confirmed erased (DONE) in this cycle.
    pub deleted: usize,
    /// Cells refused by an E-row in this cycle.
    pub envelope_refused: usize,
}

/// Why a poll or put stopped without a complete result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientError {
    NotImplemented,
    /// The transport lost a request or its response.
    Link,
    /// A response that is malformed or does not answer the request (Q-01, Q-06).
    BadResponse,
}

/// One receive queue's client state: its queue, the fetch bound `max_cells`
/// (1 to 16) and the RAM deleted-digest set (draft section 4.6 step 3).
#[derive(Debug)]
pub struct QueueClient {
    queue: RecvQueue,
    max_cells: u8,
}

impl QueueClient {
    #[must_use]
    pub fn new(queue: RecvQueue, max_cells: u8) -> Self {
        QueueClient { queue, max_cells }
    }

    /// One fetch cycle (draft section 4.6, steps 1 to 7).
    ///
    /// # Errors
    /// Not implemented in the skeleton.
    pub fn poll(
        &mut self,
        _link: &mut dyn Transport,
        _core: &mut dyn CoreSink,
    ) -> Result<CycleReport, ClientError> {
        let _ = (&self.queue, self.max_cells);
        Err(ClientError::NotImplemented)
    }

    /// Whether the digest is in the deleted-digest set. Placeholder: false.
    #[must_use]
    pub fn deleted_set_contains(&self, _digest: &[u8; 32]) -> bool {
        false
    }

    /// Size of the deleted-digest set. Placeholder: 0.
    #[must_use]
    pub fn deleted_set_len(&self) -> usize {
        0
    }
}

/// What a PUT came to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PutOutcome {
    /// STORED; `dup` is true when the relay already held the cell.
    Stored { dup: bool },
    /// NOQUEUE (Q-02).
    NoQueue,
    /// QUOTA (Q-03): the frame stays with the sender.
    Quota,
    /// RATE or BUSY (Q-04): back off.
    Backoff,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PutError {
    NotImplemented,
    /// Longer than `cell_len - 30`: never put (draft section 3.3). No request sent.
    FrameTooLong,
    /// Shorter than 21 bytes. No request sent.
    FrameTooShort,
    Link,
    BadResponse,
}

/// Seals `frame` into the queue named by `send_id`/`keys`/`cell_len` and puts it.
///
/// # Errors
/// Not implemented in the skeleton.
pub fn put_frame(
    _link: &mut dyn Transport,
    _shape: &QueueShape,
    _keys: &CellKeys,
    _frame: &[u8],
) -> Result<PutOutcome, PutError> {
    Err(PutError::NotImplemented)
}

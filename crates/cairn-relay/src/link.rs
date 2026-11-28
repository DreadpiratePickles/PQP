//! The in-process transport of plan unit S1-U1: a pair of byte queues in one
//! process, for tests and the host harness only. It is not a network
//! transport, carries no link (draft section 5) and is never built into a node
//! image. Skeleton.

use crate::relay::Relay;
use crate::store::MemStore;
use cairn_mailbox::{Transport, TransportError};
use std::sync::{Arc, Mutex};

/// A relay shared by every link and by the harness.
pub type SharedRelay = Arc<Mutex<Relay<MemStore>>>;

/// One client's end. Each `exchange` pushes the request to the relay's queue,
/// lets the relay handle it, and pops its response from the other queue.
pub struct InProcessLink {
    relay: SharedRelay,
    requests: Vec<Vec<u8>>,
    responses: Vec<Vec<u8>>,
}

impl InProcessLink {
    #[must_use]
    pub fn new(relay: SharedRelay) -> Self {
        InProcessLink {
            relay,
            requests: Vec::new(),
            responses: Vec::new(),
        }
    }

    /// The next request is lost before it reaches the relay: the relay does
    /// not see it and the client gets `TransportError::Lost`. Placeholder.
    pub fn lose_next_request(&mut self) {}

    /// The next response is lost after the relay handled the request: the
    /// relay's state changed and the client gets `TransportError::Lost`. Placeholder.
    pub fn lose_next_response(&mut self) {}

    /// Every request the client gave this link, in order, lost ones included.
    #[must_use]
    pub fn requests(&self) -> &[Vec<u8>] {
        &self.requests
    }

    /// Every response the relay produced for this link, in order, lost ones included.
    #[must_use]
    pub fn responses(&self) -> &[Vec<u8>] {
        &self.responses
    }
}

impl Transport for InProcessLink {
    fn exchange(&mut self, _request: &[u8]) -> Result<Vec<u8>, TransportError> {
        let _ = &self.relay;
        Err(TransportError::NotImplemented)
    }
}

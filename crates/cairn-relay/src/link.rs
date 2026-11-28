//! The in-process transport of plan unit S1-U1: a pair of byte queues in one
//! process, for tests and the host harness only. It is not a network
//! transport, carries no link (draft section 5) and is never built into a node
//! image.
//!
//! Experimental: do not rely on this for safety.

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
    lose_request: bool,
    lose_response: bool,
}

impl InProcessLink {
    #[must_use]
    pub fn new(relay: SharedRelay) -> Self {
        InProcessLink {
            relay,
            requests: Vec::new(),
            responses: Vec::new(),
            lose_request: false,
            lose_response: false,
        }
    }

    /// The next request is lost before it reaches the relay: the relay does
    /// not see it and the client gets `TransportError::Lost`. One-shot.
    pub fn lose_next_request(&mut self) {
        self.lose_request = true;
    }

    /// The next response is lost after the relay handled the request: the
    /// relay's state changed and the client gets `TransportError::Lost`. One-shot.
    pub fn lose_next_response(&mut self) {
        self.lose_response = true;
    }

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
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        self.requests.push(request.to_vec());
        if std::mem::take(&mut self.lose_request) {
            return Err(TransportError::Lost);
        }
        let answer = {
            let mut relay = self.relay.lock().map_err(|_| TransportError::Lost)?;
            // A crashed relay gives no answer.
            relay.handle(request).map_err(|_| TransportError::Lost)?
        };
        self.responses.push(answer.clone());
        if std::mem::take(&mut self.lose_response) {
            return Err(TransportError::Lost);
        }
        Ok(answer)
    }
}

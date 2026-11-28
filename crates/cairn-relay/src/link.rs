//! The in-process transport of plan unit S1-U1: a pair of byte queues in one
//! process, for tests and the host harness only. It is not a network
//! transport, carries no link (draft section 5) and is never built into a node
//! image.
//!
//! Experimental: do not rely on this for safety.

use crate::relay::Relay;
use crate::store::MemStore;
use cairn_mailbox::{Transport, TransportError, Zeroize};
use std::sync::{Arc, Mutex};

/// The most requests, and the most responses, a link keeps for a test to
/// read (the oracle units read at most three). The oldest is wiped and dropped
/// first: a request carries `send_cap` or `recv_cap` in the clear and a
/// response carries cells, so the log must not grow with the run.
pub const KEPT_EXCHANGES: usize = 64;

/// A relay shared by every link and by the harness.
pub type SharedRelay = Arc<Mutex<Relay<MemStore>>>;

/// One client's end. Each `exchange` pushes the request to the relay's queue,
/// lets the relay handle it, and pops its response from the other queue.
///
/// A test device: with no link handshake yet, every request crosses it in the
/// clear, capabilities included. It keeps the last [`KEPT_EXCHANGES`] requests
/// and responses for tests to read, and wipes what it keeps when it is dropped.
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

    /// The last [`KEPT_EXCHANGES`] requests the client gave this link, oldest
    /// first, lost ones included.
    #[must_use]
    pub fn requests(&self) -> &[Vec<u8>] {
        &self.requests
    }

    /// The last [`KEPT_EXCHANGES`] responses the relay produced for this link,
    /// oldest first, lost ones included.
    #[must_use]
    pub fn responses(&self) -> &[Vec<u8>] {
        &self.responses
    }
}

/// Appends `item`, wiping and dropping the oldest entry beyond [`KEPT_EXCHANGES`].
fn keep(log: &mut Vec<Vec<u8>>, item: Vec<u8>) {
    if log.len() >= KEPT_EXCHANGES {
        let mut oldest = log.remove(0);
        oldest.zeroize();
    }
    log.push(item);
}

impl Drop for InProcessLink {
    fn drop(&mut self) {
        for entry in self.requests.iter_mut().chain(self.responses.iter_mut()) {
            entry.zeroize();
        }
    }
}

impl Transport for InProcessLink {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        keep(&mut self.requests, request.to_vec());
        if std::mem::take(&mut self.lose_request) {
            return Err(TransportError::Lost);
        }
        let answer = {
            let mut relay = self.relay.lock().map_err(|_| TransportError::Lost)?;
            // A crashed relay gives no answer.
            relay.handle(request).map_err(|_| TransportError::Lost)?
        };
        keep(&mut self.responses, answer.clone());
        if std::mem::take(&mut self.lose_response) {
            return Err(TransportError::Lost);
        }
        Ok(answer)
    }
}

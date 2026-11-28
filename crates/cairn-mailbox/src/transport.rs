//! The transport the client talks through. It owns no socket (plan section 1).

use alloc::vec::Vec;

/// A link failure: the request may or may not have reached the relay and no
/// response arrived. The client acts on nothing it did not receive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TransportError {
    NotImplemented,
    Lost,
}

/// One request, one response (draft section 4: every request has exactly one
/// response). Synchronous and sans-I/O on the client's side: the client holds
/// a `&mut dyn Transport` for the length of a call.
pub trait Transport {
    /// # Errors
    /// `TransportError::Lost` when no response arrived.
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError>;
}

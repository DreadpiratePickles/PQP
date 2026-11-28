//! The relay: the four requests of plan unit S1-U1, each with the ordered
//! checks of draft section 4.3. Skeleton.

use crate::store::Store;

/// The relay's creation policy (draft section 4.3, CREATE step 4 and step 5).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Policy {
    /// The most `quota_cells` the relay grants; a larger request is lowered,
    /// never raised, and CREATED says so.
    pub max_quota_cells: u16,
    /// The policy refuses a new queue: REFUSED.
    pub refuse_create: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            max_quota_cells: u16::MAX,
            refuse_create: false,
        }
    }
}

/// Where the relay's `recv_id` and `send_id` come from (draft section 4.3:
/// 16 bytes each, drawn independently). The test supplies a counter.
pub trait IdSource {
    fn draw_id(&mut self) -> [u8; 16];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RelayError {
    NotImplemented,
    /// The relay died (crash injection) and gives no answer until `restart`.
    Crashed,
}

pub struct Relay<S: Store> {
    store: S,
    ids: Box<dyn IdSource + Send>,
    policy: Policy,
}

impl<S: Store> Relay<S> {
    #[must_use]
    pub fn new(store: S, ids: Box<dyn IdSource + Send>) -> Self {
        Relay {
            store,
            ids,
            policy: Policy::default(),
        }
    }

    pub fn set_policy(&mut self, policy: Policy) {
        self.policy = policy;
    }

    /// Brings a crashed relay back, reading everything from the store.
    /// Placeholder: does nothing until built.
    pub fn restart(&mut self) {
        let _ = (&self.ids, &self.policy);
    }

    #[must_use]
    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// Handles one request (draft section 4.3) and returns its response
    /// (section 4.4), or `Crashed` when the relay died before answering.
    ///
    /// # Errors
    /// Not implemented in the skeleton.
    pub fn handle(&mut self, _request: &[u8]) -> Result<Vec<u8>, RelayError> {
        Err(RelayError::NotImplemented)
    }
}

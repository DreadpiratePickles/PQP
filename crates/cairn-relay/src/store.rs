//! The relay's store: commit before acknowledge (draft section 4.3). Skeleton.

/// A CREATE request as sent (not as granted), kept so an equal repeat is
/// answered CREATED whatever the relay's policy is now (draft section 4.3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CreateRequest {
    pub send_verifier: [u8; 32],
    pub cell_len: u16,
    pub quota_cells: u16,
    pub retention_s: u32,
    pub lifetime_s: u32,
    pub token: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StoredCell {
    pub seq: u64,
    /// SHA-256 of `cell`.
    pub digest: [u8; 32],
    pub cell: Vec<u8>,
}

/// One queue as the store holds it. `quota_cells`, `retention_s` and
/// `lifetime_s` are the granted values; `requested` is the request as sent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QueueRecord {
    pub recv_id: [u8; 16],
    pub send_id: [u8; 16],
    pub recv_verifier: [u8; 32],
    pub send_verifier: [u8; 32],
    pub cell_len: u16,
    pub quota_cells: u16,
    pub retention_s: u32,
    pub lifetime_s: u32,
    pub requested: CreateRequest,
    /// The sequence number the next stored cell takes. Starts at 1; never
    /// decreases, so a number is never reused after a delete.
    pub next_seq: u64,
    /// Held cells, in increasing `seq`.
    pub cells: Vec<StoredCell>,
}

/// One atomic step of a commit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Change {
    CreateQueue(QueueRecord),
    /// Appends the cell and sets `next_seq` to `cell.seq + 1`.
    AppendCell {
        recv_id: [u8; 16],
        cell: StoredCell,
    },
    EraseCell {
        recv_id: [u8; 16],
        seq: u64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StoreError {
    NotImplemented,
    /// The store refused cleanly: nothing changed. The relay answers BUSY.
    Failed,
    /// The relay process died at this commit (crash injection). `committed`
    /// says whether the changes reached the store before it died.
    Crashed {
        committed: bool,
    },
}

/// Where an armed crash strikes the next commit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrashPoint {
    /// Nothing is committed and the relay dies without answering.
    BeforeCommit,
    /// The changes are committed and the relay dies before answering.
    AfterCommit,
}

pub trait Store {
    fn find_by_recv_id(&self, id: &[u8; 16]) -> Option<&QueueRecord>;
    fn find_by_send_id(&self, id: &[u8; 16]) -> Option<&QueueRecord>;
    fn find_by_recv_verifier(&self, verifier: &[u8; 32]) -> Option<&QueueRecord>;
    /// Applies every change atomically and durably, or none of them.
    ///
    /// # Errors
    /// `StoreError::Failed` with nothing changed, or `StoreError::Crashed`.
    fn commit(&mut self, changes: Vec<Change>) -> Result<(), StoreError>;
}

/// The in-memory store, with crash and failure injection for tests.
#[derive(Debug, Default)]
pub struct MemStore {
    queues: Vec<QueueRecord>,
}

impl MemStore {
    #[must_use]
    pub fn new() -> Self {
        MemStore::default()
    }

    /// The next `commit` fails cleanly with `StoreError::Failed`, changing
    /// nothing. Placeholder: does nothing until built.
    pub fn fail_next_commit(&mut self) {}

    /// Arms a crash for the next `commit`. Placeholder: does nothing until built.
    pub fn arm_crash(&mut self, _point: CrashPoint) {}

    /// Commits that reached the store. Placeholder: 0.
    #[must_use]
    pub fn commit_count(&self) -> u64 {
        0
    }

    /// Every queue, in creation order. Placeholder: empty until built.
    #[must_use]
    pub fn snapshot(&self) -> Vec<QueueRecord> {
        self.queues.clone()
    }
}

impl Store for MemStore {
    fn find_by_recv_id(&self, _id: &[u8; 16]) -> Option<&QueueRecord> {
        None
    }

    fn find_by_send_id(&self, _id: &[u8; 16]) -> Option<&QueueRecord> {
        None
    }

    fn find_by_recv_verifier(&self, _verifier: &[u8; 32]) -> Option<&QueueRecord> {
        None
    }

    fn commit(&mut self, _changes: Vec<Change>) -> Result<(), StoreError> {
        Err(StoreError::NotImplemented)
    }
}

//! Counts the core emits for tests. Task 17's harness uses the same names.
//!
//! Digests are SHA-256 of the bytes named. They are not keys.
//!
//! What the session emits today: `TagLookup` once per frame that reaches the
//! tag table; `AeadTrial` once per AEAD-Open that is run; `BlockEntered` when
//! a send enters a block, naming that block; `Sealed` for every message frame
//! sealed, whether or not its commit then succeeds; `Sealed` with `resync`
//! set for every fresh RESYNC seal (not a byte-identical retransmission of the
//! kept frame), with `counter` the block announced, the resync entry's digest
//! and the frame's, also whether or not its commit then succeeds; `Opened` for
//! every message frame accepted, after its commit. RESYNC frames emit no
//! `Opened` yet, and `RecordSealed` belongs to the store, which has no hook.

use crate::Dir;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuditEvent {
    Sealed {
        session: [u8; 32],
        dir: Dir,
        epoch: u32,
        counter: u32,
        resync: bool,
        entry_digest: [u8; 32],
        frame_digest: [u8; 32],
    },
    Opened {
        session: [u8; 32],
        dir: Dir,
        epoch: u32,
        counter: u32,
        resync: bool,
        reopen_of_kept: bool,
        entry_digest: [u8; 32],
    },
    AeadTrial,
    TagLookup,
    RecordSealed {
        record_id: u16,
        generation: u64,
        key_digest: [u8; 32],
        ciphertext_digest: [u8; 32],
    },
    BlockEntered {
        session: [u8; 32],
        dir: Dir,
        epoch: u32,
        block: u32,
    },
}

pub trait Audit {
    fn event(&mut self, e: AuditEvent);

    /// `false` lets the core skip the two SHA-256 computations of a `Sealed`
    /// or `Opened` event, which is then not emitted.
    fn wants_digests(&self) -> bool {
        true
    }
}

/// Discards every event.
pub struct NoAudit;

impl Audit for NoAudit {
    fn event(&mut self, _event: AuditEvent) {}

    fn wants_digests(&self) -> bool {
        false
    }
}

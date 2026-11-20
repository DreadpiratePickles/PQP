//! Counts the core emits for tests. Task 17's harness uses the same names.
//!
//! Digests are SHA-256 of the bytes named. They are not keys.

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
}

/// Discards every event.
pub struct NoAudit;

impl Audit for NoAudit {
    fn event(&mut self, _event: AuditEvent) {}
}

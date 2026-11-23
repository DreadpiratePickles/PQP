#![no_std]
#![forbid(unsafe_code)]
//! Sans-I/O checkpoint-gossip client for the Cairn key registry (`registry/` at the
//! repository root). Unaudited, never deployed, local anvil only.
//!
//! The registry contract is an append-only log. It verifies no signature (ML-DSA-65 on
//! chain costs far more than the gas target), so anyone can append an entry for any
//! identity. This crate makes forged entries useless and detects split views:
//!
//! - an identity is `identity_fp` of spec §5, a hash of its two public keys;
//! - every entry carries `sig_ed25519 || sig_mldsa65` over a message bound to the
//!   deployment, and [`resolve`] ignores every entry that does not verify, then takes
//!   the top of the contiguous valid versions in any log order (tombstone terminal,
//!   two hashes for one version refused);
//! - the contract keeps `head = SHA-256(label || head || entry)` and a count; the client
//!   recomputes it, compares checkpoints from independent, authenticated sources, and
//!   refuses everything once it sees one count with two heads
//!   ([`RegistryError::Conflict`]).
//!
//! Every failure is an error with no partial result. Nothing here is a security claim.

extern crate alloc;

mod client;
mod entry;
mod error;

pub use client::{Client, Config, ConflictEvidence, SourceId, MAX_CONFLICT_HISTORY};
pub use entry::{
    bundle_hash, entry_message, next_head, resolve, verify_entry, Checkpoint, IdentityKey,
    KeyStatus, LogEntry, RegistryId, GENESIS_HEAD, IDENTITY_PK_LEN, IDENTITY_SUITE,
    IDENTITY_VERSION, LABEL_BUNDLE, LABEL_ENTRY, LABEL_FP_IDENTITY, LABEL_HEAD,
    MAX_SIGNATURE_BYTES, SIGNATURE_LEN, TOMBSTONE,
};
pub use error::RegistryError;

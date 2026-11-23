#![no_std]
#![forbid(unsafe_code)]
//! State store of specification §8.
//!
//! Session state is stored only as ciphertext under wrapping keys that move
//! forward on every commit. The previous wrapping key is destroyed after the
//! new record is written, so a power loss at any step leaves one loadable
//! generation and no earlier key. Hot and cold plaintexts are opaque bytes;
//! this crate does not interpret chains, ratchets or Braid state.
//!
//! Nothing here touches a radio, a clock or an operating-system random source.
//! Randomness enters only through the [`CheckedEntropy`] the caller passes.

extern crate alloc;

mod boot;
mod commit;
pub mod keyring;
pub mod medium;
/// The in-memory medium and its operation log: a test instrument that keeps
/// every programmed byte. Compiled only with the `test-util` feature, which a
/// firmware build turns off (`default-features = false`).
#[cfg(feature = "test-util")]
pub mod mem;
pub mod record;
mod wipe;

pub use boot::KeptMedium;
pub use commit::Store;
pub use keyring::KEY_SLOT_LEN;
pub use medium::{
    BootReport, Medium, MediumError, RecordSlot, SecretSettings, SessionStatus, SessionTable,
    SlotAddr, StoreError, MAX_SESSIONS,
};
pub use record::RECORD_HEADER_LEN;

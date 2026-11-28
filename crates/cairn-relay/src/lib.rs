#![forbid(unsafe_code)]
//! Experimental self-hosted relay of the Cairn internet slice (plan unit
//! S1-U1). Host only.
//!
//! **Skeleton: not built yet; no security claim.** Every function that needs
//! behaviour returns a "not implemented" error; the few that return no
//! `Result` are placeholders, each documented in place. The API target is in
//! `stages/02_build/loop/s1/progress.md`.

pub mod link;
pub mod relay;
pub mod store;

pub use link::{InProcessLink, SharedRelay};
pub use relay::{IdSource, Policy, Relay, RelayError};
pub use store::{
    Change, CrashPoint, CreateRequest, MemStore, QueueRecord, Store, StoreError, StoredCell,
};

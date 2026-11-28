#![no_std]
#![forbid(unsafe_code)]
//! Experimental mailbox client of the Cairn internet slice (plan unit S1-U1).
//!
//! **Skeleton: not built yet; no security claim.** Every function that needs
//! behaviour returns a "not implemented" error; the few that return no
//! `Result` are placeholders, each documented in place. The API target is in
//! `stages/02_build/loop/s1/progress.md`.

extern crate alloc;

pub mod cell;
pub mod client;
pub mod transport;

pub use cell::{
    cell_digest, open_cell, recv_verifier, seal_cell, send_verifier, CellKeys, DeriveError,
    OpenError, QueueShape, SealError,
};
pub use client::{
    put_frame, ClientError, CoreSink, CycleEnd, CycleReport, PutError, PutOutcome, QueueClient,
    RecvQueue,
};
pub use transport::{Transport, TransportError};

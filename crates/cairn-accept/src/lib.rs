#![forbid(unsafe_code)]
//! Conversation driver, invariant checker and scenario generator for the
//! Cairn node (host only). See `README.md`.

pub mod checker;
pub mod driver;
pub mod scenario;

pub use checker::{check, Event, Violation};
pub use driver::{
    pairing_mode, run, run_faulted, run_with, stays_connected, Drain, DrainFault, LinkFault, Mode,
    Outcome, Stats,
};
pub use scenario::{generate, Cell, Scenario, Step};

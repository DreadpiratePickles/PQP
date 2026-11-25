#![forbid(unsafe_code)]
//! Conversation driver, invariant checker and scenario generator for the
//! Cairn node (host only). See `README.md`.

pub mod checker;
pub mod driver;
pub mod limits;
pub mod overtaken;
pub mod scenario;

pub use checker::{check, Event, Violation};
pub use driver::{
    classify_run, pairing_mode, run, run_with, Drain, DrainFault, Mode, Outcome, Stats,
};
pub use limits::Limits;
pub use overtaken::{classify, overtaken, Class, NotOvertaken, Seal, Trace};
pub use scenario::{generate, Cell, Scenario, Step};

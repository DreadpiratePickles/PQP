#![forbid(unsafe_code)]
//! Conversation driver, invariant checker and scenario generator for the
//! Cairn node (host only). See `README.md`.

pub mod checker;
pub mod driver;
pub mod mailbox;
pub mod scenario;

pub use checker::{check, Event, Violation};
pub use driver::{
    pairing_mode, run, run_carrier, run_faulted, run_mailbox_faulted, run_with, stays_connected,
    Carrier, Drain, DrainFault, LinkFault, MailboxFault, Mode, Outcome, Stats,
};
pub use mailbox::{HeldCell, RelayChaos};
pub use scenario::{generate, generate_capped, Cell, Scenario, Step};

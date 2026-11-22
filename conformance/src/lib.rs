//! Conformance tests for the Cairn wire specification.
//!
//! Every size, label and failure ID a test needs is read from the frozen
//! specification through [`spec`], never typed here.
#![forbid(unsafe_code)]

pub mod record_bounds;
pub mod spec;

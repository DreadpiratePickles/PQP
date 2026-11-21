//! The M1 reviewer's experiments, part 1, compiled as they were written.
//!
//! `review/m1_review_m1.rs` is a byte-for-byte copy of
//! `stages/03_verify/output/experiments/m1_review_m1.rs`. It is included as a
//! module so it needs no edit to pass the formatting and lint gates. Each
//! experiment asserts that a defect of the M1 review is PRESENT, so an
//! experiment fails once its finding is fixed. That failure is the wanted
//! result; the assertions are not to be edited.
#![forbid(unsafe_code)]

#[rustfmt::skip]
#[allow(clippy::all)]
#[path = "review/m1_review_m1.rs"]
mod experiments;

// ---------------------------------------------------------------------------
// FALLIBLE-READS SWITCH. The next line compiles this whole target out. Delete
// it in the same change that makes the store's `Medium` reads return
// `Result` (stages/02_build/loop/m1_rulings/API.md).
#![cfg(any())]
// ---------------------------------------------------------------------------
#![forbid(unsafe_code)]
//! Conformance units of R7-22 (ii) and of R7-21's "every read succeeded":
//! a medium read error is not a lost record, not an invalid slot and not an
//! erased slot. Written against the fallible `Medium` reads and the
//! `MemMedium::fail_reads` fault injection proposed in
//! `stages/02_build/loop/m1_rulings/API.md`; the present trait cannot report
//! a read error, so this target is compiled out by the line above. Its
//! checklist is `stages/02_build/loop/m1_rulings_reads/checklist.json`, every
//! unit `blocked` until then.

#[path = "m1_rulings/common.rs"]
mod common;
#[path = "m1_rulings_reads/r7_22_reads.rs"]
mod r7_22_reads;
#[path = "m1_rulings_reads/support.rs"]
mod support;

#[test]
fn m1_read_error_is_not_s01() {
    r7_22_reads::m1_read_error_is_not_s01()
}

#[test]
fn m1_key_ring_read_error_stops_node_destroys_nothing() {
    r7_22_reads::m1_key_ring_read_error_stops_node_destroys_nothing()
}

#[test]
fn m1_unreadable_slot_is_not_invalid() {
    r7_22_reads::m1_unreadable_slot_is_not_invalid()
}

#[test]
fn m1_read_error_blocks_format_recovery() {
    r7_22_reads::m1_read_error_blocks_format_recovery()
}

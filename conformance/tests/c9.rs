#![forbid(unsafe_code)]
//! The C9 units: the persistent outbox of plan unit U6 (`cairn-delivery`),
//! designed in `stages/00_design/output/u6_outbox_design.md` and proposed as
//! ruling R7-C9 there. The outbox is the holder of ruling R7-37: it keeps a
//! message on its own flash region, commits it before the core is asked for a
//! frame (O1), commits the frames before it hands them to the carrier (O2),
//! and after a power loss re-releases those frames byte-identically instead of
//! asking the core again, so the receiver delivers each message once (§7.4
//! line 581, M2 line 613).
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `c9/units.rs`. The M3
//! fixtures (`m3/support.rs`) are reused read-only through `#[path]` for the
//! specification's constants and the epoch-0 key derivations; the file is not
//! changed.
//!
//! Does not compile until `crates/cairn-delivery` exists with the API of
//! section 9.1 of the design note and `conformance/Cargo.toml` names it
//! (section 9.3). Not in `make verify`; every unit is `pending`.

#[path = "m3/support.rs"]
#[allow(unused_imports)]
mod support;
#[path = "c9/units.rs"]
mod units;

#[test]
fn c9_accept_commits_before_the_core_is_asked() {
    units::c9_accept_commits_before_the_core_is_asked()
}

#[test]
fn c9_power_loss_at_every_write_boundary() {
    units::c9_power_loss_at_every_write_boundary()
}

#[test]
fn c9_no_body_sent_twice_as_two_messages() {
    units::c9_no_body_sent_twice_as_two_messages()
}

#[test]
fn c9_capped_session_keeps_the_body_and_sends_it_after_recovery() {
    units::c9_capped_session_keeps_the_body_and_sends_it_after_recovery()
}

#[test]
fn c9_full_outbox_refuses_and_loses_nothing() {
    units::c9_full_outbox_refuses_and_loses_nothing()
}

#[test]
fn c9_retry_timing_obeys_its_bound() {
    units::c9_retry_timing_obeys_its_bound()
}

#[test]
fn c9_cancelled_and_delivered_entries_are_erased() {
    units::c9_cancelled_and_delivered_entries_are_erased()
}

#[test]
fn c9_reboot_resumes_every_pending_entry_exactly_once() {
    units::c9_reboot_resumes_every_pending_entry_exactly_once()
}

#[test]
fn c9_ended_session_shows_not_sent_and_keeps_the_body() {
    units::c9_ended_session_shows_not_sent_and_keeps_the_body()
}

#[test]
fn c9_a_region_that_is_not_an_outbox_is_refused() {
    units::c9_a_region_that_is_not_an_outbox_is_refused()
}

#![forbid(unsafe_code)]
//! The C8 units: proposed ruling R7-C8 (authenticated per-session
//! capabilities; plan unit U5, finding F3), designed in
//! `stages/00_design/output/u5_capabilities_design.md`, with the v0.4 draft
//! text in `docs/spec-drafts/v0.4/capabilities.md` (§7.8).
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `c8/units.rs`. The units drive
//! `Node`s through the public API that exists today, and read the new failure
//! rows through the `Debug` form of `Output::Status` (`Capability(K02)` and
//! so on), so this target compiles before the build and every unit fails at
//! run time until it is done. Not in `make verify`.

#[path = "c8/units.rs"]
mod units;

#[test]
fn c8_sender_uses_floor_before_statement() {
    units::c8_sender_uses_floor_before_statement()
}

#[test]
fn c8_mismatched_profiles_deliver_or_fail_loudly() {
    units::c8_mismatched_profiles_deliver_or_fail_loudly()
}

#[test]
fn c8_no_body_above_peer_stated_maximum() {
    units::c8_no_body_above_peer_stated_maximum()
}

#[test]
fn c8_replayed_statement_is_refused() {
    units::c8_replayed_statement_is_refused()
}

#[test]
fn c8_older_statement_is_refused() {
    units::c8_older_statement_is_refused()
}

#[test]
fn c8_incompatible_version_is_explicit_error() {
    units::c8_incompatible_version_is_explicit_error()
}

#[test]
fn c8_statement_survives_reboot() {
    units::c8_statement_survives_reboot()
}

#[test]
fn c8_lost_statement_is_resent() {
    units::c8_lost_statement_is_resent()
}

#[test]
fn c8_oversize_frame_is_loud() {
    units::c8_oversize_frame_is_loud()
}

#[test]
fn c8_invalid_statement_is_refused() {
    units::c8_invalid_statement_is_refused()
}

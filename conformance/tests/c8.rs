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
//! run time until it is done. Not in `make verify`. Round 2 (oracle review
//! `stages/03_verify/output/c8_oracle_review.md`) adds ten units, five of
//! them the review's probes adopted. The new API of design section 10 is
//! tested by the separate target `c8_api.rs`. Round 3 (the delta review,
//! C8O-17 to C8O-25) adds five units, four of them at the session level in
//! `c8/session.rs`.

#[path = "c8/units.rs"]
mod units;

// Round 3: the session-level units (`c8/session.rs`, a child of `units`)
// reuse the F0, M3, M4a and M4b fixtures read-only, as `m4b.rs` does; most
// of their items are unused here.
#[path = "f0/support.rs"]
#[allow(dead_code, unused_imports)]
mod f0s;
#[path = "m4b/limit.rs"]
#[allow(dead_code, unused_imports)]
mod limit;
#[path = "m3/support.rs"]
#[allow(dead_code, unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(dead_code, unused_imports)]
mod m4as;

#[test]
fn c8_no_user_body_before_the_exchange() {
    units::c8_no_user_body_before_the_exchange()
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

#[test]
fn c8_statements_leave_only_at_tick() {
    units::c8_statements_leave_only_at_tick()
}

#[test]
fn c8_version_checked_before_length() {
    units::c8_version_checked_before_length()
}

#[test]
fn c8_k_rows_erase_the_entry() {
    units::c8_k_rows_erase_the_entry()
}

#[test]
fn c8_resend_interval_doubles_to_ceiling() {
    units::c8_resend_interval_doubles_to_ceiling()
}

#[test]
fn c8_k_rows_counted() {
    units::c8_k_rows_counted()
}

#[test]
fn c8_refused_statement_acknowledges_nothing() {
    units::c8_refused_statement_acknowledges_nothing()
}

#[test]
fn c8_acknowledged_rollback_moves_own_generation() {
    units::c8_acknowledged_rollback_moves_own_generation()
}

#[test]
fn c8_store_rollback_is_healed() {
    units::c8_store_rollback_is_healed()
}

#[test]
fn c8_refused_long_frame_makes_statement_due() {
    units::c8_refused_long_frame_makes_statement_due()
}

#[test]
fn c8_old_build_peer_is_never_delivered() {
    units::c8_old_build_peer_is_never_delivered()
}

#[test]
fn c8_gated_send_makes_statement_due() {
    units::c8_gated_send_makes_statement_due()
}

#[test]
fn c8_impossible_capability_state_does_not_decode() {
    units::session::c8_impossible_capability_state_does_not_decode()
}

#[test]
fn c8_halting_data_rk_statement_still_halts() {
    units::session::c8_halting_data_rk_statement_still_halts()
}

#[test]
fn c8_statement_in_data_rk_through_the_exchange() {
    units::session::c8_statement_in_data_rk_through_the_exchange()
}

#[test]
fn c8_capped_session_holds_its_statement() {
    units::session::c8_capped_session_holds_its_statement()
}

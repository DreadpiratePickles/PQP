#![forbid(unsafe_code)]
//! The S1-U1a units: the receive disposition of plan unit S1-U1a
//! (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`), draft
//! `docs/spec-drafts/v0.4/internet-slice.md` §1.3, review finding S1D-4 and
//! check (a) of `stages/03_verify/output/s1_draft_review.md`.
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `s1a/units.rs`, the fixtures
//! in `s1a/support.rs`. The new call is named only in `s1a/api.rs`, so this
//! target does not compile until the build adds it (as `c8_api.rs` did). Not
//! in `make verify`. The F0, M3 and M4a fixtures are reused read-only, as
//! `c8.rs` does; most of their items are unused here.

#[path = "s1a/api.rs"]
mod api;
#[path = "f0/support.rs"]
#[allow(dead_code, unused_imports)]
mod f0s;
#[path = "m3/support.rs"]
#[allow(dead_code, unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(dead_code, unused_imports)]
mod m4as;
#[path = "s1a/support.rs"]
mod support;
#[path = "s1a/units.rs"]
mod units;

#[test]
fn s1a_four_dispositions() {
    units::s1a_four_dispositions()
}

#[test]
fn s1a_accepted_data() {
    units::s1a_accepted_data()
}

#[test]
fn s1a_accepted_data_rk() {
    units::s1a_accepted_data_rk()
}

#[test]
fn s1a_accepted_resync_and_reopen() {
    units::s1a_accepted_resync_and_reopen()
}

#[test]
fn s1a_pending_promoted() {
    units::s1a_pending_promoted()
}

#[test]
fn s1a_no_tag_rows() {
    units::s1a_no_tag_rows()
}

#[test]
fn s1a_m04_kept() {
    units::s1a_m04_kept()
}

#[test]
fn s1a_k04_kept() {
    units::s1a_k04_kept()
}

#[test]
fn s1a_chunk_and_ack() {
    units::s1a_chunk_and_ack()
}

#[test]
fn s1a_erasing_m_rows_accepted() {
    units::s1a_erasing_m_rows_accepted()
}

#[test]
fn s1a_k_rows_on_receive() {
    units::s1a_k_rows_on_receive()
}

#[test]
fn s1a_halting_frame_accepted() {
    units::s1a_halting_frame_accepted()
}

#[test]
fn s1a_emission_failure_is_accepted() {
    units::s1a_emission_failure_is_accepted()
}

#[test]
fn s1a_promotion_commit_failure_is_accepted() {
    units::s1a_promotion_commit_failure_is_accepted()
}

#[test]
fn s1a_halt_mirror_failure_is_accepted() {
    units::s1a_halt_mirror_failure_is_accepted()
}

#[test]
fn s1a_refused_receipt_commit() {
    units::s1a_refused_receipt_commit()
}

#[test]
fn s1a_failed_receipt_commit() {
    units::s1a_failed_receipt_commit()
}

#[test]
fn s1a_stopped_store() {
    units::s1a_stopped_store()
}

#[test]
fn s1a_power_loss_data() {
    units::s1a_power_loss_data()
}

#[test]
fn s1a_power_loss_promotion() {
    units::s1a_power_loss_promotion()
}

#[test]
fn s1a_power_loss_data_rk() {
    units::s1a_power_loss_data_rk()
}

#[test]
fn s1a_power_loss_resync() {
    units::s1a_power_loss_resync()
}

#[test]
fn s1a_power_loss_halt() {
    units::s1a_power_loss_halt()
}

#[test]
fn s1a_power_loss_erasing() {
    units::s1a_power_loss_erasing()
}

#[test]
fn s1a_no_tag_and_kept_change_nothing() {
    units::s1a_no_tag_and_kept_change_nothing()
}

#[test]
fn s1a_one_disposition_per_frame() {
    units::s1a_one_disposition_per_frame()
}

#[test]
fn s1a_fuzz_no_panic() {
    units::s1a_fuzz_no_panic()
}

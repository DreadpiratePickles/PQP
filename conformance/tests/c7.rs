#![forbid(unsafe_code)]
//! The C7 units: ruling R7-C7 of `stages/00_design/output/revision7_rulings.md`
//! (proposal C7 of `docs/spec/proposals/v0.4-simplification.md`). Line 604 is
//! read with w = max(b, r + 1), so a RESYNC overtaken by message frames of
//! its own block is still accepted. The nine units the ruling names, the unit
//! for its amended item 3 (`c7-rule-g-ignores-older-report`, oracle review
//! C7O-1), the unit that owns fault A16
//! (`c7-lookahead-kept-when-entry-0-overtaken`), and the reorder search the ruling asks the M3 liveness search to gain
//! (`c7-cap-liveness-reorder-small`; the M3 search itself is frozen under
//! `ORACLE_m3`, so the search is a new one beside it, `c7/search.rs`).
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `c7/*.rs`. The M3 fixtures
//! (`m3/support.rs`) and the M3 reference model (`m3/model.rs`) are reused
//! read-only through `#[path]`; neither file is changed. Not in `make
//! verify`: the units that encode new behaviour are red until C7 is built.

#[path = "m3/model.rs"]
mod model;
#[path = "c7/search.rs"]
mod search;
#[path = "m3/support.rs"]
mod support;
#[path = "c7/units.rs"]
mod units;

#[test]
fn c7_resync_after_data_of_its_block_is_accepted() {
    units::c7_resync_after_data_of_its_block_is_accepted()
}

#[test]
fn c7_late_resync_moves_no_position() {
    units::c7_late_resync_moves_no_position()
}

#[test]
fn c7_older_report_changes_nothing() {
    units::c7_older_report_changes_nothing()
}

#[test]
fn c7_rule_g_ignores_older_report() {
    units::c7_rule_g_ignores_older_report()
}

#[test]
fn c7_lookahead_kept_when_entry_0_overtaken() {
    units::c7_lookahead_kept_when_entry_0_overtaken()
}

#[test]
fn c7_late_resync_plaintext_delivered_once() {
    units::c7_late_resync_plaintext_delivered_once()
}

#[test]
fn c7_resync_before_its_block_is_recognised_once() {
    units::c7_resync_before_its_block_is_recognised_once()
}

#[test]
fn c7_resync_later_than_its_block_is_not_recognised() {
    units::c7_resync_later_than_its_block_is_not_recognised()
}

#[test]
fn c7_late_resync_after_reboot() {
    units::c7_late_resync_after_reboot()
}

#[test]
fn c7_two_carriers_interleaved_deliver() {
    units::c7_two_carriers_interleaved_deliver()
}

#[test]
fn c7_capped_sender_recovers_under_swap() {
    units::c7_capped_sender_recovers_under_swap()
}

#[test]
fn c7_cap_liveness_reorder_small() {
    search::c7_cap_liveness_reorder_small()
}

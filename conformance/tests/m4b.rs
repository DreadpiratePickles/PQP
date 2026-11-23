#![forbid(unsafe_code)]
//! The M4b units (classical ratchet part 2: session wiring, retention, LIMIT,
//! halts, and the rulings Part 3 units moved to M4) of the Phase 1 rebuild
//! plan of 2026-11-21, Section 4.3: the 52 units that are not M4a's, plus two
//! units of this oracle: `m4-release-not-reported-for-halting-frame` (case
//! (vii) of `m3-release-is-reported-to-caller`) and
//! `m4-wrong-turn-parity-record-is-s02` (M4a ruling 11 at the codec and
//! `load`). Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `m4b/*.rs`. The F0, M3 and
//! M4a fixtures are reused read-only. Not in `make verify`: the units are red
//! until M3, M4a and M4b Stage D.

#[path = "m4b/epochs.rs"]
mod epochs;
#[path = "f0/support.rs"]
#[allow(unused_imports)]
mod f0s;
#[path = "m4b/halt.rs"]
mod halt;
#[path = "m4b/limit.rs"]
mod limit;
#[path = "m4b/liveness.rs"]
mod liveness;
#[path = "m3/support.rs"]
#[allow(unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(unused_imports)]
mod m4as;
#[path = "m4b/property.rs"]
mod property;
#[path = "m4b/retention.rs"]
mod retention;
#[path = "m4b/rows.rs"]
mod rows;
#[path = "m4b/rules.rs"]
mod rules;

#[test]
fn m4_s9_2_rows_through_session() {
    rows::m4_s9_2_rows_through_session()
}

#[test]
fn m4_s9_2_ratchet_02_c0() {
    rows::m4_s9_2_ratchet_02_c0()
}

#[test]
fn m4_s9_2_ratchet_05_c0() {
    rows::m4_s9_2_ratchet_05_c0()
}

#[test]
fn m4_s9_2_ratchet_09_c0() {
    rows::m4_s9_2_ratchet_09_c0()
}

#[test]
fn m4_s9_2_ratchet_10_c0() {
    rows::m4_s9_2_ratchet_10_c0()
}

#[test]
fn m4_s9_2_ratchet_11_c0() {
    rows::m4_s9_2_ratchet_11_c0()
}

#[test]
fn m4_s9_2_ratchet_17_c0() {
    rows::m4_s9_2_ratchet_17_c0()
}

#[test]
fn m4_s9_2_ratchet_18_c0() {
    rows::m4_s9_2_ratchet_18_c0()
}

#[test]
fn m4_s9_2_ratchet_19_c0() {
    rows::m4_s9_2_ratchet_19_c0()
}

#[test]
fn m4_s13_r_01() {
    rows::m4_s13_r_01()
}

#[test]
fn m4_s13_r_02() {
    rows::m4_s13_r_02()
}

#[test]
fn m4_s13_r_03() {
    rows::m4_s13_r_03()
}

#[test]
fn m4_s13_r_04() {
    rows::m4_s13_r_04()
}

#[test]
fn m4_five_derivations() {
    rules::m4_five_derivations()
}

#[test]
fn m4_cadence_a() {
    rules::m4_cadence_a()
}

#[test]
fn m4_cadence_a_ignores_resync() {
    rules::m4_cadence_a_ignores_resync()
}

#[test]
fn m4_cadence_count_in_hot_record_zero_at_epoch_change() {
    rules::m4_cadence_count_in_hot_record_zero_at_epoch_change()
}

#[test]
fn m4_proposer_reads_next_epoch_early() {
    rules::m4_proposer_reads_next_epoch_early()
}

#[test]
fn m4_own_secret_kept_until_next_proposal() {
    rules::m4_own_secret_kept_until_next_proposal()
}

#[test]
fn m4_rk_erased_in_step_commit() {
    rules::m4_rk_erased_in_step_commit()
}

#[test]
fn m4_step_commit_writes_cold_once() {
    rules::m4_step_commit_writes_cold_once()
}

#[test]
fn m4_retention_across_epochs() {
    retention::m4_retention_across_epochs()
}

#[test]
fn m4_retained_entries_count_toward_skipped_cap() {
    retention::m4_retained_entries_count_toward_skipped_cap()
}

#[test]
fn m4_retention_ends_at_64_or_next_step() {
    retention::m4_retention_ends_at_64_or_next_step()
}

#[test]
fn m4_retention_count_starts_with_first_frame_and_is_stored() {
    retention::m4_retention_count_starts_with_first_frame_and_is_stored()
}

#[test]
fn m4_rsk_erased_with_chain() {
    retention::m4_rsk_erased_with_chain()
}

#[test]
fn m4_limit_holds_from_stored_position() {
    limit::m4_limit_holds_from_stored_position()
}

#[test]
fn m4_limit_refuses_data_chunk_ack() {
    limit::m4_limit_refuses_data_chunk_ack()
}

#[test]
fn m4_body_limit_is_uniform() {
    limit::m4_body_limit_is_uniform()
}

#[test]
fn m4_long_body_refused_without_state_change() {
    limit::m4_long_body_refused_without_state_change()
}

#[test]
fn m4_limit_ends_only_by_chain_replacement_read_from_view() {
    limit::m4_limit_ends_only_by_chain_replacement_read_from_view()
}

#[test]
fn m4_limit_level_allows_proposal_sends() {
    limit::m4_limit_level_allows_proposal_sends()
}

#[test]
fn m4_release_by_chain_replacement_is_reported() {
    limit::m4_release_by_chain_replacement_is_reported()
}

#[test]
fn m4_halt_survives_reboot() {
    halt::m4_halt_survives_reboot()
}

#[test]
fn m4_halting_frame_not_delivered_after_reboot() {
    halt::m4_halting_frame_not_delivered_after_reboot()
}

#[test]
fn m4_release_not_reported_for_halting_frame() {
    halt::m4_release_not_reported_for_halting_frame()
}

#[test]
fn m4_wrong_turn_parity_record_is_s02() {
    halt::m4_wrong_turn_parity_record_is_s02()
}

#[test]
fn m3_reply_fresh_when_last_report_is_another_epoch() {
    epochs::m3_reply_fresh_when_last_report_is_another_epoch()
}

#[test]
fn m3_resync_sealed_under_named_epoch() {
    epochs::m3_resync_sealed_under_named_epoch()
}

#[test]
fn m3_window_per_live_chain() {
    epochs::m3_window_per_live_chain()
}

#[test]
fn m3_retained_chain_has_no_resync_window() {
    epochs::m3_retained_chain_has_no_resync_window()
}

#[test]
fn m3_no_boot_resync_after_chain_replaced() {
    epochs::m3_no_boot_resync_after_chain_replaced()
}

#[test]
fn m3_a_resets_with_sending_epoch() {
    epochs::m3_a_resets_with_sending_epoch()
}

#[test]
fn m3_epoch_change_before_ack_fields() {
    epochs::m3_epoch_change_before_ack_fields()
}

#[test]
fn m3_rule_c_watches_acknowledged_chain() {
    epochs::m3_rule_c_watches_acknowledged_chain()
}

#[test]
fn m3_rule_c_with_ahead_chain_held() {
    epochs::m3_rule_c_with_ahead_chain_held()
}

#[test]
fn m3_rule_g_fires_on_older_ack_epoch() {
    epochs::m3_rule_g_fires_on_older_ack_epoch()
}

#[test]
fn m3_new_epoch_loss_is_bounded() {
    epochs::m3_new_epoch_loss_is_bounded()
}

#[test]
fn m4_receive_chains_within_cs_minus_1_to_plus_1() {
    property::m4_receive_chains_within_cs_minus_1_to_plus_1()
}

#[test]
fn m4_at_most_three_receive_chains() {
    property::m4_at_most_three_receive_chains()
}

#[test]
fn m4_proposal_released_only_after_commit() {
    property::m4_proposal_released_only_after_commit()
}

#[test]
fn m4_reboot_after_step_keeps_session() {
    property::m4_reboot_after_step_keeps_session()
}

#[test]
fn m4_power_loss_at_every_mutation() {
    property::m4_power_loss_at_every_mutation()
}

#[test]
fn m3_cap_liveness_across_step() {
    liveness::m3_cap_liveness_across_step()
}

/// The depth-8 run of `m3-cap-liveness-across-step`: not a checklist unit and
/// not in the default gate (about 12 GB). Stage E runs it with `--ignored`.
#[test]
#[ignore = "depth-8 evidence run for Stage E; about 12 GB"]
fn m3_cap_liveness_across_step_depth8() {
    liveness::m3_cap_liveness_across_step_depth8()
}

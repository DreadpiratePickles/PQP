#![forbid(unsafe_code)]
//! The M3 units (resync, §7.6, rulings Part 3) of the Phase 1 rebuild plan of
//! 2026-11-21, Section 4.2: the 69 units listed there plus
//! `m3-rule-b-at-every-block-start` (the S1 finding, `origin/s1/rule-b`
//! 1bacee9) and `m3-extreme-values-never-panic` (the Stage C review of
//! 2026-11-23, fix 1). Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `m3/*.rs`. Not in `make
//! verify`: the units are red until F0 and M3 Stage D.
//!
//! Parked (see `stages/02_build/loop/m3/progress.md`): the heap-scan test
//! `m3_refused_body_leaves_no_marker` belongs in the protected
//! `tests/m2_heap_scan.rs`; its body is in progress.md.

#[path = "m3/boot.rs"]
mod boot;
#[path = "m3/cap.rs"]
mod cap;
#[path = "m3/limiter.rs"]
mod limiter;
#[path = "m3/liveness.rs"]
mod liveness;
#[path = "m3/model.rs"]
mod model;
#[path = "m3/property.rs"]
mod property;
#[path = "m3/receiver.rs"]
mod receiver;
#[path = "m3/sender.rs"]
mod sender;
#[path = "m3/session.rs"]
mod session;
#[path = "m3/support.rs"]
mod support;

#[test]
fn m3_never_announces_block_zero() {
    sender::m3_never_announces_block_zero()
}

#[test]
fn m3_mid_block_skips_to_next() {
    sender::m3_mid_block_skips_to_next()
}

#[test]
fn m3_fresh_resync_at_announced_block_moves_on() {
    sender::m3_fresh_resync_at_announced_block_moves_on()
}

#[test]
fn m3_capped_is_derived_from_stored_state() {
    sender::m3_capped_is_derived_from_stored_state()
}

#[test]
fn m3_flag_iff_block_at_or_past_a_plus_240() {
    sender::m3_flag_iff_block_at_or_past_a_plus_240()
}

#[test]
fn m3_first_resync_of_capped_period_at_most_a_plus_240() {
    sender::m3_first_resync_of_capped_period_at_most_a_plus_240()
}

#[test]
fn m3_fresh_resync_headroom() {
    sender::m3_fresh_resync_headroom()
}

#[test]
fn m3_capped_fresh_only_c_e_f_with_news() {
    sender::m3_capped_fresh_only_c_e_f_with_news()
}

#[test]
fn m3_no_resync_at_2_pow_19() {
    sender::m3_no_resync_at_2_pow_19()
}

#[test]
fn m3_one_resync_serves_several_rules() {
    sender::m3_one_resync_serves_several_rules()
}

#[test]
fn m3_rule_b_not_at_block_zero() {
    sender::m3_rule_b_not_at_block_zero()
}

#[test]
fn m3_on_receipt_raises_a_only_for_current_epoch() {
    sender::m3_on_receipt_raises_a_only_for_current_epoch()
}

#[test]
fn m3_rule_b_at_every_block_start() {
    sender::m3_rule_b_at_every_block_start()
}

#[test]
fn m3_entry_derivation() {
    receiver::m3_entry_derivation()
}

#[test]
fn m3_window_bounds() {
    receiver::m3_window_bounds()
}

#[test]
fn m3_window_stops_at_last_block() {
    receiver::m3_window_stops_at_last_block()
}

#[test]
fn m3_receiver_after_two_resyncs() {
    receiver::m3_receiver_after_two_resyncs()
}

#[test]
fn m3_resync_plaintext_must_match_entry() {
    receiver::m3_resync_plaintext_must_match_entry()
}

#[test]
fn m3_jump_walk_bound() {
    receiver::m3_jump_walk_bound()
}

#[test]
fn m3_late_frame_does_not_drop_kept_entry() {
    receiver::m3_late_frame_does_not_drop_kept_entry()
}

#[test]
fn m3_kept_entry_dropped_by_frame_at_or_after_its_block() {
    receiver::m3_kept_entry_dropped_by_frame_at_or_after_its_block()
}

#[test]
fn m3_limiter_schedule() {
    limiter::m3_limiter_schedule()
}

#[test]
fn m3_timer_anomalies() {
    limiter::m3_timer_anomalies()
}

#[test]
fn m3_timer_two_backward_steps() {
    limiter::m3_timer_two_backward_steps()
}

#[test]
fn m3_limiter_resets_on_other_frame() {
    limiter::m3_limiter_resets_on_other_frame()
}

#[test]
fn m3_limiter_ram_only() {
    limiter::m3_limiter_ram_only()
}

#[test]
fn m3_s13_m_07() {
    session::m3_s13_m_07()
}

#[test]
fn m3_rule_a_boot() {
    session::m3_rule_a_boot()
}

#[test]
fn m3_rule_b_quiet_block() {
    session::m3_rule_b_quiet_block()
}

#[test]
fn m3_rule_c_report_stale() {
    session::m3_rule_c_report_stale()
}

#[test]
fn m3_rule_d_hello() {
    session::m3_rule_d_hello()
}

#[test]
fn m3_rule_e_capped() {
    session::m3_rule_e_capped()
}

#[test]
fn m3_rule_f_reply() {
    session::m3_rule_f_reply()
}

#[test]
fn m3_rule_f_reply_stale_report_is_fresh() {
    sender::m3_rule_f_reply_stale_report_is_fresh()
}

#[test]
fn m3_rule_g_peer_behind() {
    session::m3_rule_g_peer_behind()
}

#[test]
fn m3_rule_g_at_announced_block_retransmits() {
    session::m3_rule_g_at_announced_block_retransmits()
}

#[test]
fn m3_rule_g_retransmits_once_per_peer_resync() {
    session::m3_rule_g_retransmits_once_per_peer_resync()
}

#[test]
fn m3_rule_g_acts_once_in_its_block() {
    session::m3_rule_g_acts_once_in_its_block()
}

#[test]
fn m3_kept_entry_reopens_and_changes_nothing() {
    session::m3_kept_entry_reopens_and_changes_nothing()
}

#[test]
fn m3_on_receipt_jump_and_skipped() {
    session::m3_on_receipt_jump_and_skipped()
}

#[test]
fn m3_older_resync_finds_no_tag() {
    session::m3_older_resync_finds_no_tag()
}

#[test]
fn m3_reply_fresh_or_retransmit() {
    session::m3_reply_fresh_or_retransmit()
}

#[test]
fn m3_reply_after_message_frame_is_fresh() {
    session::m3_reply_after_message_frame_is_fresh()
}

#[test]
fn m3_reply_fresh_when_flag_state_changed() {
    session::m3_reply_fresh_when_flag_state_changed()
}

#[test]
fn m3_resync_seal_commits_lease_announced_and_frame() {
    session::m3_resync_seal_commits_lease_announced_and_frame()
}

#[test]
fn m3_identical_retransmission_is_same_bytes() {
    session::m3_identical_retransmission_is_same_bytes()
}

#[test]
fn m3_dropped_resync_consumes_its_entry() {
    session::m3_dropped_resync_consumes_its_entry()
}

#[test]
fn m3_resync_released_only_after_commit() {
    session::m3_resync_released_only_after_commit()
}

#[test]
fn m3_failed_legacy_capped_resync_is_never_retransmitted() {
    session::m3_failed_legacy_capped_resync_is_never_retransmitted()
}

#[test]
fn m3_failed_emission_commit_still_delivers_body() {
    session::m3_failed_emission_commit_still_delivers_body()
}

#[test]
fn m3_resync_seal_and_open_audited() {
    session::m3_resync_seal_and_open_audited()
}

#[test]
fn m3_junk_resync_frame_derives_nothing() {
    session::m3_junk_resync_frame_derives_nothing()
}

#[test]
fn m3_extreme_values_never_panic() {
    session::m3_extreme_values_never_panic()
}

#[test]
fn m3_unknown_frame_does_not_rebuild_the_window() {
    session::m3_unknown_frame_does_not_rebuild_the_window()
}

#[test]
fn m3_kept_block_stored_as_number() {
    session::m3_kept_block_stored_as_number()
}

#[test]
fn m3_boot_resync_sealed_at_load() {
    boot::m3_boot_resync_sealed_at_load()
}

#[test]
fn m3_boot_resync_only_for_a_chain_sealed_in_before_boot() {
    boot::m3_boot_resync_only_for_a_chain_sealed_in_before_boot()
}

#[test]
fn m3_capped_boot_seals_nothing() {
    boot::m3_capped_boot_seals_nothing()
}

#[test]
fn m3_capped_load_leaves_retransmission_to_poll() {
    boot::m3_capped_load_leaves_retransmission_to_poll()
}

#[test]
fn m3_deferred_boot_resync_sealed_on_release() {
    boot::m3_deferred_boot_resync_sealed_on_release()
}

#[test]
fn m3_resync_state_stored_and_restored() {
    boot::m3_resync_state_stored_and_restored()
}

#[test]
fn m3_rule_c_survives_reboot() {
    boot::m3_rule_c_survives_reboot()
}

#[test]
fn m3_capped_state_reported_at_boot() {
    boot::m3_capped_state_reported_at_boot()
}

#[test]
fn m3_send_cap() {
    cap::m3_send_cap()
}

#[test]
fn m3_capped_flag_on_every_resync_while_capped() {
    cap::m3_capped_flag_on_every_resync_while_capped()
}

#[test]
fn m3_capped_retransmits_latest_byte_identical() {
    cap::m3_capped_retransmits_latest_byte_identical()
}

#[test]
fn m3_capped_send_refused_without_state_change() {
    cap::m3_capped_send_refused_without_state_change()
}

#[test]
fn m3_core_holds_no_message_queue() {
    cap::m3_core_holds_no_message_queue()
}

#[test]
fn m3_release_is_reported_to_caller() {
    cap::m3_release_is_reported_to_caller()
}

#[test]
fn m3_cap_liveness_exhaustive_small() {
    liveness::m3_cap_liveness_exhaustive_small()
}

#[test]
fn m3_cap_liveness_trace_replay() {
    liveness::m3_cap_liveness_trace_replay()
}

#[test]
fn m3_both_capped_many_boots_then_contact_recovers() {
    property::m3_both_capped_many_boots_then_contact_recovers()
}

#[test]
fn m3_one_way_link_spends_at_most_rule_c_and_f() {
    property::m3_one_way_link_spends_at_most_rule_c_and_f()
}

#[test]
fn m3_resync_entry_single_use() {
    property::m3_resync_entry_single_use()
}

#[test]
fn m3_claim_1_assertion() {
    property::m3_claim_1_assertion()
}

#[test]
fn m3_power_loss_at_every_mutation() {
    property::m3_power_loss_at_every_mutation()
}

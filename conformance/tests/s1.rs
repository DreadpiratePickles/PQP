#![forbid(unsafe_code)]
//! The S1-U1 units: the thinnest end-to-end internet path (plan unit S1-U1,
//! `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`; ruling R7-C10;
//! draft `docs/spec-drafts/v0.4/internet-slice.md` sections 3, 4.2 to 4.4 and 4.6).
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `s1/cell_units.rs` (the cell envelope),
//! `s1/relay_units.rs` (the relay) and `s1/client_units.rs` (the queue client and the
//! in-process transport), the fixtures in `s1/support.rs`, and the API target as
//! signatures in `s1/api.rs`. Not in `make verify`. Every size, op code, status code,
//! limit and label is read from the draft or the ruling through
//! `cairn_conformance::spec`; the known answers are in
//! `crates/cairn-mailbox/tests/vectors/cell_vectors.txt`.

#[path = "s1/api.rs"]
#[allow(dead_code)]
mod api;
#[path = "s1/cell_units.rs"]
mod cell_units;
#[path = "s1/client_units.rs"]
mod client_units;
#[path = "s1/relay_units.rs"]
mod relay_units;
#[path = "s1/support.rs"]
mod support;

#[test]
fn s1_cell_derivations_known_answers() {
    cell_units::s1_cell_derivations_known_answers()
}

#[test]
fn s1_cell_derivations_use_the_ruling_labels() {
    cell_units::s1_cell_derivations_use_the_ruling_labels()
}

#[test]
fn s1_cell_known_answers_at_212_and_a_larger_length() {
    cell_units::s1_cell_known_answers_at_212_and_a_larger_length()
}

#[test]
fn s1_cell_matches_the_independent_construction() {
    cell_units::s1_cell_matches_the_independent_construction()
}

#[test]
fn s1_cell_round_trip_at_every_frame_length() {
    cell_units::s1_cell_round_trip_at_every_frame_length()
}

#[test]
fn s1_cell_e01_wrong_length() {
    cell_units::s1_cell_e01_wrong_length()
}

#[test]
fn s1_cell_e02_every_byte_position_flipped() {
    cell_units::s1_cell_e02_every_byte_position_flipped()
}

#[test]
fn s1_cell_e02_other_send_id_cell_len_or_secret() {
    cell_units::s1_cell_e02_other_send_id_cell_len_or_secret()
}

#[test]
fn s1_cell_e03_frame_len_below_the_minimum() {
    cell_units::s1_cell_e03_frame_len_below_the_minimum()
}

#[test]
fn s1_cell_e03_frame_len_above_the_maximum() {
    cell_units::s1_cell_e03_frame_len_above_the_maximum()
}

#[test]
fn s1_cell_e03_a_nonzero_padding_byte() {
    cell_units::s1_cell_e03_a_nonzero_padding_byte()
}

#[test]
fn s1_cell_open_checks_in_order() {
    cell_units::s1_cell_open_checks_in_order()
}

#[test]
fn s1_cell_open_does_not_recheck_the_nonce() {
    cell_units::s1_cell_open_does_not_recheck_the_nonce()
}

#[test]
fn s1_cell_is_deterministic() {
    cell_units::s1_cell_is_deterministic()
}

#[test]
fn s1_cell_of_one_queue_opens_whatever_announced_it() {
    cell_units::s1_cell_of_one_queue_opens_whatever_announced_it()
}

#[test]
fn s1_cell_verifiers_are_separate_domains() {
    cell_units::s1_cell_verifiers_are_separate_domains()
}

#[test]
fn s1_cell_seal_refuses_what_it_must_not_put() {
    cell_units::s1_cell_seal_refuses_what_it_must_not_put()
}

#[test]
fn s1_cell_digest_is_sha256_of_the_cell() {
    cell_units::s1_cell_digest_is_sha256_of_the_cell()
}

#[test]
fn s1_relay_any_request_unknown_operation_is_size() {
    relay_units::s1_relay_any_request_unknown_operation_is_size()
}

#[test]
fn s1_relay_any_request_shorter_than_its_fixed_part_is_size() {
    relay_units::s1_relay_any_request_shorter_than_its_fixed_part_is_size()
}

#[test]
fn s1_relay_create_makes_a_queue_and_answers_created() {
    relay_units::s1_relay_create_makes_a_queue_and_answers_created()
}

#[test]
fn s1_relay_create_ids_are_independent_draws() {
    relay_units::s1_relay_create_ids_are_independent_draws()
}

#[test]
fn s1_relay_create_c1_token_and_length() {
    relay_units::s1_relay_create_c1_token_and_length()
}

#[test]
fn s1_relay_create_c2_field_ranges() {
    relay_units::s1_relay_create_c2_field_ranges()
}

#[test]
fn s1_relay_create_c2_comes_before_c3() {
    relay_units::s1_relay_create_c2_comes_before_c3()
}

#[test]
fn s1_relay_create_c3_equal_repeat_is_created_again() {
    relay_units::s1_relay_create_c3_equal_repeat_is_created_again()
}

#[test]
fn s1_relay_create_c3_repeat_after_a_policy_change_is_created() {
    relay_units::s1_relay_create_c3_repeat_after_a_policy_change_is_created()
}

#[test]
fn s1_relay_create_c3_a_different_request_for_the_same_queue_is_conflict() {
    relay_units::s1_relay_create_c3_a_different_request_for_the_same_queue_is_conflict()
}

#[test]
fn s1_relay_create_c3_comes_before_c4() {
    relay_units::s1_relay_create_c3_comes_before_c4()
}

#[test]
fn s1_relay_create_c4_policy_refusal() {
    relay_units::s1_relay_create_c4_policy_refusal()
}

#[test]
fn s1_relay_create_c5_policy_may_lower_the_quota_never_raise_it() {
    relay_units::s1_relay_create_c5_policy_may_lower_the_quota_never_raise_it()
}

#[test]
fn s1_relay_create_store_failure_is_busy_and_creates_nothing() {
    relay_units::s1_relay_create_store_failure_is_busy_and_creates_nothing()
}

#[test]
fn s1_relay_put_then_fetch_returns_it() {
    relay_units::s1_relay_put_then_fetch_returns_it()
}

#[test]
fn s1_relay_put_p1_unknown_or_wrong_capability_is_noqueue() {
    relay_units::s1_relay_put_p1_unknown_or_wrong_capability_is_noqueue()
}

#[test]
fn s1_relay_put_noqueue_comes_before_size() {
    relay_units::s1_relay_put_noqueue_comes_before_size()
}

#[test]
fn s1_relay_put_p2_wrong_cell_length_is_size() {
    relay_units::s1_relay_put_p2_wrong_cell_length_is_size()
}

#[test]
fn s1_relay_put_p3_the_same_cell_twice_is_stored_once() {
    relay_units::s1_relay_put_p3_the_same_cell_twice_is_stored_once()
}

#[test]
fn s1_relay_put_p3_comes_before_p4() {
    relay_units::s1_relay_put_p3_comes_before_p4()
}

#[test]
fn s1_relay_put_p4_quota_and_nothing_is_evicted() {
    relay_units::s1_relay_put_p4_quota_and_nothing_is_evicted()
}

#[test]
fn s1_relay_put_p5_sequence_numbers_strictly_increase_from_the_first() {
    relay_units::s1_relay_put_p5_sequence_numbers_strictly_increase_from_the_first()
}

#[test]
fn s1_relay_put_sequence_numbers_are_never_reused_after_a_delete() {
    relay_units::s1_relay_put_sequence_numbers_are_never_reused_after_a_delete()
}

#[test]
fn s1_relay_put_store_failure_is_busy_and_stores_nothing() {
    relay_units::s1_relay_put_store_failure_is_busy_and_stores_nothing()
}

#[test]
fn s1_relay_fetch_f1_size_checks() {
    relay_units::s1_relay_fetch_f1_size_checks()
}

#[test]
fn s1_relay_fetch_f2_unknown_or_wrong_capability_is_noqueue() {
    relay_units::s1_relay_fetch_f2_unknown_or_wrong_capability_is_noqueue()
}

#[test]
fn s1_relay_fetch_does_not_delete() {
    relay_units::s1_relay_fetch_does_not_delete()
}

#[test]
fn s1_relay_fetch_after_seq_skips_lower_cells() {
    relay_units::s1_relay_fetch_after_seq_skips_lower_cells()
}

#[test]
fn s1_relay_fetch_pages_and_terminates() {
    relay_units::s1_relay_fetch_pages_and_terminates()
}

#[test]
fn s1_relay_fetch_returns_the_lowest_first() {
    relay_units::s1_relay_fetch_returns_the_lowest_first()
}

#[test]
fn s1_relay_delete_d1_size_checks() {
    relay_units::s1_relay_delete_d1_size_checks()
}

#[test]
fn s1_relay_delete_d2_unknown_or_wrong_capability_is_noqueue() {
    relay_units::s1_relay_delete_d2_unknown_or_wrong_capability_is_noqueue()
}

#[test]
fn s1_relay_delete_needs_the_matching_seq_and_digest() {
    relay_units::s1_relay_delete_needs_the_matching_seq_and_digest()
}

#[test]
fn s1_relay_delete_ignores_unknown_entries_and_counts_the_erased() {
    relay_units::s1_relay_delete_ignores_unknown_entries_and_counts_the_erased()
}

#[test]
fn s1_relay_delete_commits_before_it_answers_and_failure_is_busy() {
    relay_units::s1_relay_delete_commits_before_it_answers_and_failure_is_busy()
}

#[test]
fn s1_relay_crash_between_create_and_its_answer() {
    relay_units::s1_relay_crash_between_create_and_its_answer()
}

#[test]
fn s1_relay_crash_between_put_and_its_answer() {
    relay_units::s1_relay_crash_between_put_and_its_answer()
}

#[test]
fn s1_relay_crash_between_delete_and_its_answer() {
    relay_units::s1_relay_crash_between_delete_and_its_answer()
}

#[test]
fn s1_relay_a_crash_never_acknowledges_what_it_did_not_commit() {
    relay_units::s1_relay_a_crash_never_acknowledges_what_it_did_not_commit()
}

#[test]
fn s1_relay_create_c3_compares_as_requested_not_as_granted() {
    relay_units::s1_relay_create_c3_compares_as_requested_not_as_granted()
}

#[test]
fn s1_relay_verifier_domains_are_separate() {
    relay_units::s1_relay_verifier_domains_are_separate()
}

#[test]
fn s1_client_deletes_a_cell_only_after_its_frame_was_accepted() {
    client_units::s1_client_deletes_a_cell_only_after_its_frame_was_accepted()
}

#[test]
fn s1_client_never_deletes_on_notag_and_accepts_at_a_later_cycle() {
    client_units::s1_client_never_deletes_on_notag_and_accepts_at_a_later_cycle()
}

#[test]
fn s1_client_never_deletes_on_kept() {
    client_units::s1_client_never_deletes_on_kept()
}

#[test]
fn s1_client_not_committed_ends_the_cycle_after_deleting_only_what_was_eligible() {
    client_units::s1_client_not_committed_ends_the_cycle_after_deleting_only_what_was_eligible()
}

#[test]
fn s1_client_not_committed_first_deletes_nothing_and_sends_no_empty_delete() {
    client_units::s1_client_not_committed_first_deletes_nothing_and_sends_no_empty_delete()
}

#[test]
fn s1_client_deletes_envelope_refused_cells_and_never_offers_them() {
    client_units::s1_client_deletes_envelope_refused_cells_and_never_offers_them()
}

#[test]
fn s1_client_a_wrong_length_cell_in_an_answer_is_not_acted_on() {
    client_units::s1_client_a_wrong_length_cell_in_an_answer_is_not_acted_on()
}

#[test]
fn s1_client_deleted_digest_set_deletes_a_reput_cell_without_offering_it() {
    client_units::s1_client_deleted_digest_set_deletes_a_reput_cell_without_offering_it()
}

#[test]
fn s1_client_deleted_digest_set_holds_the_last_n_digests() {
    client_units::s1_client_deleted_digest_set_holds_the_last_n_digests()
}

#[test]
fn s1_client_deleted_digest_set_is_ram_only() {
    client_units::s1_client_deleted_digest_set_is_ram_only()
}

#[test]
fn s1_client_passes_reoffer_kept_frames_while_a_pass_makes_progress() {
    client_units::s1_client_passes_reoffer_kept_frames_while_a_pass_makes_progress()
}

#[test]
fn s1_client_passes_stop_when_a_pass_makes_no_progress() {
    client_units::s1_client_passes_stop_when_a_pass_makes_no_progress()
}

#[test]
fn s1_client_passes_never_exceed_max_cells() {
    client_units::s1_client_passes_never_exceed_max_cells()
}

#[test]
fn s1_client_pages_with_after_seq_and_keeps_cells_across_cycles() {
    client_units::s1_client_pages_with_after_seq_and_keeps_cells_across_cycles()
}

#[test]
fn s1_client_does_not_fetch_a_session_the_node_does_not_serve() {
    client_units::s1_client_does_not_fetch_a_session_the_node_does_not_serve()
}

#[test]
fn s1_client_never_puts_a_frame_longer_than_the_cell_allows() {
    client_units::s1_client_never_puts_a_frame_longer_than_the_cell_allows()
}

#[test]
fn s1_client_put_reports_duplicate_quota_and_noqueue() {
    client_units::s1_client_put_reports_duplicate_quota_and_noqueue()
}

#[test]
fn s1_client_a_link_failure_on_fetch_acts_on_nothing() {
    client_units::s1_client_a_link_failure_on_fetch_acts_on_nothing()
}

#[test]
fn s1_client_a_lost_delete_never_loses_or_over_deletes() {
    client_units::s1_client_a_lost_delete_never_loses_or_over_deletes()
}

#[test]
fn s1_client_put_retry_after_a_relay_crash_stores_the_cell_once() {
    client_units::s1_client_put_retry_after_a_relay_crash_stores_the_cell_once()
}

#[test]
fn s1_transport_carries_one_request_and_one_response() {
    client_units::s1_transport_carries_one_request_and_one_response()
}

#[test]
fn s1_transport_loses_requests_and_responses_on_demand() {
    client_units::s1_transport_loses_requests_and_responses_on_demand()
}

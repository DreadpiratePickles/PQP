#![forbid(unsafe_code)]
//! The M5a units (the pure Braid machine of §10 with its §11 transport
//! binding, machine level only) of the Phase 1 rebuild plan of 2026-11-21,
//! Section 4.4: the 20 ek-sending rows and 25 ek-receiving rows of §10.3
//! (lines 841 to 892) and 35 machine and transport rule units, 80 in all.
//! Row units call `braid::on_event` directly; nothing here goes through
//! `Session` (that is M5b). Each test is a one-line wrapper so `--exact
//! <name>` selects it (`conformance/README.md`); the bodies are in
//! `m5a/*.rs`. Not in `make verify`: the units are red until M5a Stage D.

#[path = "m5a/machine.rs"]
mod machine;
#[path = "m5a/receiver_rows.rs"]
mod receiver_rows;
#[path = "m5a/sender_rows.rs"]
mod sender_rows;
#[path = "m5a/support.rs"]
mod support;
#[path = "m5a/transport.rs"]
mod transport;

#[test]
fn m5_s10_3_sender_01() {
    sender_rows::m5_s10_3_sender_01()
}

#[test]
fn m5_s10_3_sender_02() {
    sender_rows::m5_s10_3_sender_02()
}

#[test]
fn m5_s10_3_sender_03() {
    sender_rows::m5_s10_3_sender_03()
}

#[test]
fn m5_s10_3_sender_04() {
    sender_rows::m5_s10_3_sender_04()
}

#[test]
fn m5_s10_3_sender_05() {
    sender_rows::m5_s10_3_sender_05()
}

#[test]
fn m5_s10_3_sender_06() {
    sender_rows::m5_s10_3_sender_06()
}

#[test]
fn m5_s10_3_sender_07() {
    sender_rows::m5_s10_3_sender_07()
}

#[test]
fn m5_s10_3_sender_08() {
    sender_rows::m5_s10_3_sender_08()
}

#[test]
fn m5_s10_3_sender_09() {
    sender_rows::m5_s10_3_sender_09()
}

#[test]
fn m5_s10_3_sender_10() {
    sender_rows::m5_s10_3_sender_10()
}

#[test]
fn m5_s10_3_sender_11() {
    sender_rows::m5_s10_3_sender_11()
}

#[test]
fn m5_s10_3_sender_12() {
    sender_rows::m5_s10_3_sender_12()
}

#[test]
fn m5_s10_3_sender_13() {
    sender_rows::m5_s10_3_sender_13()
}

#[test]
fn m5_s10_3_sender_14() {
    sender_rows::m5_s10_3_sender_14()
}

#[test]
fn m5_s10_3_sender_15() {
    sender_rows::m5_s10_3_sender_15()
}

#[test]
fn m5_s10_3_sender_16() {
    sender_rows::m5_s10_3_sender_16()
}

#[test]
fn m5_s10_3_sender_17() {
    sender_rows::m5_s10_3_sender_17()
}

#[test]
fn m5_s10_3_sender_18() {
    sender_rows::m5_s10_3_sender_18()
}

#[test]
fn m5_s10_3_sender_19() {
    sender_rows::m5_s10_3_sender_19()
}

#[test]
fn m5_s10_3_sender_20() {
    sender_rows::m5_s10_3_sender_20()
}

#[test]
fn m5_s10_3_receiver_01() {
    receiver_rows::m5_s10_3_receiver_01()
}

#[test]
fn m5_s10_3_receiver_02() {
    receiver_rows::m5_s10_3_receiver_02()
}

#[test]
fn m5_s10_3_receiver_03() {
    receiver_rows::m5_s10_3_receiver_03()
}

#[test]
fn m5_s10_3_receiver_04() {
    receiver_rows::m5_s10_3_receiver_04()
}

#[test]
fn m5_s10_3_receiver_05() {
    receiver_rows::m5_s10_3_receiver_05()
}

#[test]
fn m5_s10_3_receiver_06() {
    receiver_rows::m5_s10_3_receiver_06()
}

#[test]
fn m5_s10_3_receiver_07() {
    receiver_rows::m5_s10_3_receiver_07()
}

#[test]
fn m5_s10_3_receiver_08() {
    receiver_rows::m5_s10_3_receiver_08()
}

#[test]
fn m5_s10_3_receiver_09() {
    receiver_rows::m5_s10_3_receiver_09()
}

#[test]
fn m5_s10_3_receiver_10() {
    receiver_rows::m5_s10_3_receiver_10()
}

#[test]
fn m5_s10_3_receiver_11() {
    receiver_rows::m5_s10_3_receiver_11()
}

#[test]
fn m5_s10_3_receiver_12() {
    receiver_rows::m5_s10_3_receiver_12()
}

#[test]
fn m5_s10_3_receiver_13() {
    receiver_rows::m5_s10_3_receiver_13()
}

#[test]
fn m5_s10_3_receiver_14() {
    receiver_rows::m5_s10_3_receiver_14()
}

#[test]
fn m5_s10_3_receiver_15() {
    receiver_rows::m5_s10_3_receiver_15()
}

#[test]
fn m5_s10_3_receiver_16() {
    receiver_rows::m5_s10_3_receiver_16()
}

#[test]
fn m5_s10_3_receiver_17() {
    receiver_rows::m5_s10_3_receiver_17()
}

#[test]
fn m5_s10_3_receiver_18() {
    receiver_rows::m5_s10_3_receiver_18()
}

#[test]
fn m5_s10_3_receiver_19() {
    receiver_rows::m5_s10_3_receiver_19()
}

#[test]
fn m5_s10_3_receiver_20() {
    receiver_rows::m5_s10_3_receiver_20()
}

#[test]
fn m5_s10_3_receiver_21() {
    receiver_rows::m5_s10_3_receiver_21()
}

#[test]
fn m5_s10_3_receiver_22() {
    receiver_rows::m5_s10_3_receiver_22()
}

#[test]
fn m5_s10_3_receiver_23() {
    receiver_rows::m5_s10_3_receiver_23()
}

#[test]
fn m5_s10_3_receiver_24() {
    receiver_rows::m5_s10_3_receiver_24()
}

#[test]
fn m5_s10_3_receiver_25() {
    receiver_rows::m5_s10_3_receiver_25()
}

#[test]
fn m5_object_id() {
    machine::m5_object_id()
}

#[test]
fn m5_object_sizes_equal_frames() {
    machine::m5_object_sizes_equal_frames()
}

#[test]
fn m5_header_is_library_pk1() {
    machine::m5_header_is_library_pk1()
}

#[test]
fn m5_update_into_temporary_commits_only_on_pass() {
    machine::m5_update_into_temporary_commits_only_on_pass()
}

#[test]
fn m5_output_key_kdf() {
    machine::m5_output_key_kdf()
}

#[test]
fn m5_confirmed_rules() {
    machine::m5_confirmed_rules()
}

#[test]
fn m5_dk_erased_at_transition_5() {
    machine::m5_dk_erased_at_transition_5()
}

#[test]
fn m5_encaps_secret_erased_at_encaps2() {
    machine::m5_encaps_secret_erased_at_encaps2()
}

#[test]
fn m5_b_init_erased_at_init() {
    machine::m5_b_init_erased_at_init()
}

#[test]
fn m5_due_after_cadence_of_user_frames() {
    machine::m5_due_after_cadence_of_user_frames()
}

#[test]
fn m5_emission_restarts_after_last_index() {
    machine::m5_emission_restarts_after_last_index()
}

#[test]
fn m5_epoch_wrap_halts() {
    machine::m5_epoch_wrap_halts()
}

#[test]
fn m5_epoch_wrap_changes_nothing_else() {
    machine::m5_epoch_wrap_changes_nothing_else()
}

#[test]
fn m5_transition_7_only_at_slot() {
    machine::m5_transition_7_only_at_slot()
}

#[test]
fn m5_header_received_retries_after_rng_failure() {
    machine::m5_header_received_retries_after_rng_failure()
}

#[test]
fn m5_no_new_epoch_at_queue_length_two() {
    machine::m5_no_new_epoch_at_queue_length_two()
}

#[test]
fn m5_due_stays_pending_at_queue_length_two() {
    machine::m5_due_stays_pending_at_queue_length_two()
}

#[test]
fn m5_transition_7_waits_at_queue_length_two() {
    machine::m5_transition_7_waits_at_queue_length_two()
}

#[test]
fn m5_queue_two_and_rng_failed_shows_no_error() {
    machine::m5_queue_two_and_rng_failed_shows_no_error()
}

#[test]
fn m5_halt_order_at_transition_5() {
    machine::m5_halt_order_at_transition_5()
}

#[test]
fn m5_transition_7_with_full_queue_is_none_not_halt() {
    machine::m5_transition_7_with_full_queue_is_none_not_halt()
}

#[test]
fn m5_late_without_row_is_b01() {
    machine::m5_late_without_row_is_b01()
}

#[test]
fn m5_braid_info_strings_match_pinned_text() {
    machine::m5_braid_info_strings_match_pinned_text()
}

#[test]
fn m5_due_rng_failed_shows_error() {
    machine::m5_due_rng_failed_shows_error()
}

#[test]
fn m5_slot_rng_failed_shows_error() {
    machine::m5_slot_rng_failed_shows_error()
}

#[test]
fn m5_one_epoch_lossless() {
    machine::m5_one_epoch_lossless()
}

#[test]
fn m5_two_epochs_alternate_roles() {
    machine::m5_two_epochs_alternate_roles()
}

#[test]
fn m5_allowance_per_party() {
    transport::m5_allowance_per_party()
}

#[test]
fn m5_refill() {
    transport::m5_refill()
}

#[test]
fn m5_acks_do_not_count() {
    transport::m5_acks_do_not_count()
}

#[test]
fn m5_chunk_payload_length_rule() {
    transport::m5_chunk_payload_length_rule()
}

#[test]
fn m5_reassembler_per_session_max_two() {
    transport::m5_reassembler_per_session_max_two()
}

#[test]
fn m5_transport_never_panics() {
    transport::m5_transport_never_panics()
}

#[test]
fn m5_lost_chunk_recovered_by_parity() {
    transport::m5_lost_chunk_recovered_by_parity()
}

#[test]
fn m5_hostile_chunks_and_acks_never_panic() {
    transport::m5_hostile_chunks_and_acks_never_panic()
}

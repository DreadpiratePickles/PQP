#![forbid(unsafe_code)]
//! The M4a units (the pure classical ratchet machine, §9) of the Phase 1
//! rebuild plan of 2026-11-21, Section 4.3: the 21 §9.2 rows and 16 rule
//! units, 37 in all, each through `cairn_core::ratchet::on_event` or
//! `turn_holder`. Each test is a one-line wrapper so `--exact <name>` selects
//! it (`conformance/README.md`); the bodies are in `m4a/*.rs`. Not in
//! `make verify`: the units are red until M4a Stage D.

#[path = "m4a/limit.rs"]
mod limit;
#[path = "m4a/rows.rs"]
mod rows;
#[path = "m4a/rules.rs"]
mod rules;
#[path = "m4a/support.rs"]
mod support;

#[test]
fn m4_s9_2_ratchet_01() {
    rows::m4_s9_2_ratchet_01()
}

#[test]
fn m4_s9_2_ratchet_02() {
    rows::m4_s9_2_ratchet_02()
}

#[test]
fn m4_s9_2_ratchet_03() {
    rows::m4_s9_2_ratchet_03()
}

#[test]
fn m4_s9_2_ratchet_04() {
    rows::m4_s9_2_ratchet_04()
}

#[test]
fn m4_s9_2_ratchet_05() {
    rows::m4_s9_2_ratchet_05()
}

#[test]
fn m4_s9_2_ratchet_06() {
    rows::m4_s9_2_ratchet_06()
}

#[test]
fn m4_s9_2_ratchet_07() {
    rows::m4_s9_2_ratchet_07()
}

#[test]
fn m4_s9_2_ratchet_08() {
    rows::m4_s9_2_ratchet_08()
}

#[test]
fn m4_s9_2_ratchet_09() {
    rows::m4_s9_2_ratchet_09()
}

#[test]
fn m4_s9_2_ratchet_10() {
    rows::m4_s9_2_ratchet_10()
}

#[test]
fn m4_s9_2_ratchet_11() {
    rows::m4_s9_2_ratchet_11()
}

#[test]
fn m4_s9_2_ratchet_12() {
    rows::m4_s9_2_ratchet_12()
}

#[test]
fn m4_s9_2_ratchet_13() {
    rows::m4_s9_2_ratchet_13()
}

#[test]
fn m4_s9_2_ratchet_14() {
    rows::m4_s9_2_ratchet_14()
}

#[test]
fn m4_s9_2_ratchet_15() {
    rows::m4_s9_2_ratchet_15()
}

#[test]
fn m4_s9_2_ratchet_16() {
    rows::m4_s9_2_ratchet_16()
}

#[test]
fn m4_s9_2_ratchet_17() {
    rows::m4_s9_2_ratchet_17()
}

#[test]
fn m4_s9_2_ratchet_18() {
    rows::m4_s9_2_ratchet_18()
}

#[test]
fn m4_s9_2_ratchet_19() {
    rows::m4_s9_2_ratchet_19()
}

#[test]
fn m4_s9_2_ratchet_20() {
    rows::m4_s9_2_ratchet_20()
}

#[test]
fn m4_s9_2_ratchet_21() {
    rows::m4_s9_2_ratchet_21()
}

#[test]
fn m4_step_context_and_components() {
    rules::m4_step_context_and_components()
}

#[test]
fn m4_turn_by_parity() {
    rules::m4_turn_by_parity()
}

#[test]
fn m4_zero_dh_rejects() {
    rules::m4_zero_dh_rejects()
}

#[test]
fn m4_absorb_oldest_only_when_confirmed() {
    rules::m4_absorb_oldest_only_when_confirmed()
}

#[test]
fn m4_pops_at_same_step_both_sides() {
    rules::m4_pops_at_same_step_both_sides()
}

#[test]
fn m4_cadence_b() {
    rules::m4_cadence_b()
}

#[test]
fn m4_proposal_repeats_until_answered() {
    rules::m4_proposal_repeats_until_answered()
}

#[test]
fn m4_limit_forces_proposal() {
    limit::m4_limit_forces_proposal()
}

#[test]
fn m4_epoch_limit_no_proposal() {
    rules::m4_epoch_limit_no_proposal()
}

#[test]
fn m4_epoch_limit_proposal_halts() {
    rules::m4_epoch_limit_proposal_halts()
}

#[test]
fn m4_no_overflow_on_epoch_u32_max() {
    rules::m4_no_overflow_on_epoch_u32_max()
}

#[test]
fn m4_r04_emits_show_error() {
    rules::m4_r04_emits_show_error()
}

#[test]
fn m4_limit_proposer_still_repeats() {
    limit::m4_limit_proposer_still_repeats()
}

#[test]
fn m4_limit_wait_refuses() {
    limit::m4_limit_wait_refuses()
}

#[test]
fn m4_limit_turn_rng_failed_sends_nothing() {
    limit::m4_limit_turn_rng_failed_sends_nothing()
}

#[test]
fn m4_send_never_switches() {
    rules::m4_send_never_switches()
}

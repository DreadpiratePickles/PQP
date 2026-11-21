#![forbid(unsafe_code)]
//! Milestone M1 (§8 state store). Each test is a one-line wrapper so
//! `--exact <name>` selects it. See `conformance/README.md`.

#[path = "m1/suite.rs"]
mod suite;

#[test]
fn m1_slot_codec_and_check() {
    suite::m1_slot_codec_and_check()
}
#[test]
fn m1_record_codec() {
    suite::m1_record_codec()
}
#[test]
fn m1_torn_slot_is_invalid() {
    suite::m1_torn_slot_is_invalid()
}
#[test]
fn m1_ratchet_ordinary() {
    suite::m1_ratchet_ordinary()
}
#[test]
fn m1_ratchet_reseed() {
    suite::m1_ratchet_reseed()
}
#[test]
fn m1_reseed_falls_back_when_entropy_fails() {
    suite::m1_reseed_falls_back_when_entropy_fails()
}
#[test]
fn m1_cold_key() {
    suite::m1_cold_key()
}
#[test]
fn m1_commit_order() {
    suite::m1_commit_order()
}
#[test]
fn m1_new_slot_in_other_sector() {
    suite::m1_new_slot_in_other_sector()
}
#[test]
fn m1_loaded_record_never_overwritten() {
    suite::m1_loaded_record_never_overwritten()
}
#[test]
fn m1_boot_loads_highest_loadable() {
    suite::m1_boot_loads_highest_loadable()
}
#[test]
fn m1_boot_commits_before_anything_else() {
    suite::m1_boot_commits_before_anything_else()
}
#[test]
fn m1_boot_destroys_lower_and_invalid_slots() {
    suite::m1_boot_destroys_lower_and_invalid_slots()
}
#[test]
fn m1_boot_destroys_unlisted_records() {
    suite::m1_boot_destroys_unlisted_records()
}
#[test]
fn m1_create_order_and_cleanup() {
    suite::m1_create_order_and_cleanup()
}
#[test]
fn m1_delete_order() {
    suite::m1_delete_order()
}
#[test]
fn m1_global_commit_always_reseeds() {
    suite::m1_global_commit_always_reseeds()
}
#[test]
fn m1_s13_s_01() {
    suite::m1_s13_s_01()
}
#[test]
fn m1_s13_s_02() {
    suite::m1_s13_s_02()
}
#[test]
fn m1_s13_s_03() {
    suite::m1_s13_s_03()
}
#[test]
fn m1_s13_s_04() {
    suite::m1_s13_s_04()
}
#[test]
fn power_loss_at_every_mutation() {
    suite::power_loss_at_every_mutation()
}
#[test]
fn destroyed_keys_are_not_in_the_dump() {
    suite::destroyed_keys_are_not_in_the_dump()
}

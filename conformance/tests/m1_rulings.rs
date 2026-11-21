#![forbid(unsafe_code)]
//! Conformance units of `stages/00_design/output/revision7_rulings.md`, part 1
//! (the state store, §8): rulings R7-19 to R7-23, with the defaults of R7-20
//! and R7-21 that are built until the owner decides. Each test is a one-line
//! wrapper so `--exact <name>` selects it (`conformance/README.md`).
//!
//! Not written, by the rulings file:
//! - `m1-lost-session-keys-destroyed`: marked "not to be written" (R7-20 waits
//!   for the owner).
//! - `m6-replace-at-contact-limit-fails-p12`, `m6-replacement-uses-a-free-index`
//!   (R7-34): pairing does not exist yet (milestone 6).
//!
//! Written and ignored, because the store's public API cannot express a read
//! error (see `m1_rulings/needs_api.rs` for the API addition):
//! `m1_read_error_is_not_s01`, `m1_key_ring_read_error_stops_node_destroys_nothing`,
//! `m1_unreadable_slot_is_not_invalid`.

#[path = "m1_rulings/needs_api.rs"]
mod needs_api;
#[path = "m1_rulings/r7_19.rs"]
mod r7_19;
#[path = "m1_rulings/r7_20.rs"]
mod r7_20;
#[path = "m1_rulings/r7_21.rs"]
mod r7_21;
#[path = "m1_rulings/r7_22.rs"]
mod r7_22;
#[path = "m1_rulings/r7_23.rs"]
mod r7_23;
#[path = "m1_rulings/support.rs"]
mod support;

#[test]
fn m1_create_only_at_unlisted_index() {
    r7_19::m1_create_only_at_unlisted_index()
}

#[test]
fn m1_create_destroys_stale_slots_first() {
    r7_19::m1_create_destroys_stale_slots_first()
}

#[test]
fn m1_new_session_ratchet_rooted_on_fresh_key() {
    r7_19::m1_new_session_ratchet_rooted_on_fresh_key()
}

#[test]
fn m1_identical_duplicate_slot_is_one() {
    r7_19::m1_identical_duplicate_slot_is_one()
}

#[test]
fn m1_conflicting_keys_same_generation_is_s01() {
    r7_19::m1_conflicting_keys_same_generation_is_s01()
}

#[test]
fn m1_lost_session_is_inert() {
    r7_20::m1_lost_session_is_inert()
}

#[test]
fn m1_lost_row_stays_listed() {
    r7_20::m1_lost_row_stays_listed()
}

#[test]
fn m1_lost_is_determined_again_at_every_boot() {
    r7_20::m1_lost_is_determined_again_at_every_boot()
}

#[test]
fn m1_lost_material_destroyed_only_by_delete_or_replace() {
    r7_20::m1_lost_material_destroyed_only_by_delete_or_replace()
}

#[test]
fn m1_unknown_record_version_is_unavailable() {
    r7_20::m1_unknown_record_version_is_unavailable()
}

#[test]
fn m1_interrupted_format_recovers() {
    r7_21::m1_interrupted_format_recovers()
}

#[test]
fn m1_global_s01_with_session_keys_destroys_nothing() {
    r7_21::m1_global_s01_with_session_keys_destroys_nothing()
}

#[test]
fn m1_unreadable_noise_does_not_wipe() {
    r7_21::m1_unreadable_noise_does_not_wipe()
}

#[test]
fn m1_s04_is_per_session() {
    r7_22::m1_s04_is_per_session()
}

#[test]
fn m1_global_boot_commit_failure_stops_node() {
    r7_22::m1_global_boot_commit_failure_stops_node()
}

#[test]
#[ignore = "needs API: Medium reads that report MediumError::Io, and MemMedium::fail_reads"]
fn m1_read_error_is_not_s01() {
    needs_api::m1_read_error_is_not_s01()
}

#[test]
#[ignore = "needs API: Medium reads that report MediumError::Io, and MemMedium::fail_reads"]
fn m1_key_ring_read_error_stops_node_destroys_nothing() {
    needs_api::m1_key_ring_read_error_stops_node_destroys_nothing()
}

#[test]
#[ignore = "needs API: Medium reads that report MediumError::Io, and MemMedium::fail_reads"]
fn m1_unreadable_slot_is_not_invalid() {
    needs_api::m1_unreadable_slot_is_not_invalid()
}

#[test]
fn m1_generation_limit_is_s01() {
    r7_22::m1_generation_limit_is_s01()
}

#[test]
fn m1_cold_counter_unique_per_cold_key() {
    r7_23::m1_cold_counter_unique_per_cold_key()
}

#[test]
fn m1_failed_commit_stops_store_until_boot() {
    r7_23::m1_failed_commit_stops_store_until_boot()
}

#[test]
fn m1_no_second_write_under_one_generation_key() {
    r7_23::m1_no_second_write_under_one_generation_key()
}

#[test]
fn m1_boot_slot_prefers_third_sector() {
    r7_23::m1_boot_slot_prefers_third_sector()
}

#[test]
fn m1_boot_commit_succeeds_on_two_sector_ring_after_interrupted_commit() {
    r7_23::m1_boot_commit_succeeds_on_two_sector_ring_after_interrupted_commit()
}

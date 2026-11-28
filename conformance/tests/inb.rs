#![forbid(unsafe_code)]

//! The I-U1 units: the core of receipt-durable delivery (ruling R7-C11,
//! draft `docs/spec-drafts/v0.4/inbox.md` §8.6, design note
//! `stages/00_design/output/inbox_design.md` section 11.1).
//!
//! Each test is a one-line wrapper so `--exact <name>` selects it
//! (`conformance/README.md`); the bodies are in `inb/receipt.rs`,
//! `inb/signal.rs` and `inb/config.rs`, the fixtures in `inb/support.rs`.
//! The new API is named only in `inb/api.rs`, so this target does not
//! compile until the build adds it (as `s1a/api.rs` did). Not in
//! `make verify`. The F0, M3, M4a and S1a fixtures are reused read-only;
//! most of their items are unused here. The map from these names to the
//! note's unit names is in `stages/02_build/loop/inb/progress.md`.

/// The s1a fixtures read the receive call through `api`; this shim gives it
/// for any node type (the s1a `Twin` is not used here).
mod api {
    pub use cairn_core::node::Disposition;
    use cairn_core::node::{Node, Output};
    use cairn_primitives::Entropy;
    use cairn_store::Medium;

    pub fn receive<M: Medium, E: Entropy>(
        node: &mut Node<M, E>,
        frame: &[u8],
    ) -> (Vec<Output>, Option<Disposition>) {
        let (outputs, disposition) = node.on_carrier_with_disposition(frame);
        (outputs, Some(disposition))
    }

    pub fn name(disposition: Disposition) -> &'static str {
        match disposition {
            Disposition::Accepted => "Accepted",
            Disposition::NoTag => "NoTag",
            Disposition::Kept => "Kept",
            Disposition::NotCommitted => "NotCommitted",
        }
    }
}
#[path = "inb/config.rs"]
mod config;
#[path = "f0/support.rs"]
#[allow(dead_code, unused_imports)]
mod f0s;
#[path = "inb/api.rs"]
mod inbox;
#[path = "m3/support.rs"]
#[allow(dead_code, unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(dead_code, unused_imports)]
mod m4as;
#[path = "inb/receipt.rs"]
mod receipt;
#[path = "s1a/support.rs"]
#[allow(dead_code, unused_imports)]
mod s1as;
#[path = "inb/signal.rs"]
mod signal;
#[path = "inb/support.rs"]
mod support;

#[test]
fn inb_received_after_commit() {
    receipt::inb_received_after_commit();
    support::report("inb_received_after_commit");
}

#[test]
fn inb_cut_every_receipt_step() {
    receipt::inb_cut_every_receipt_step();
    support::report("inb_cut_every_receipt_step");
}

#[test]
fn inb_destroy_io_releases_after_reboot() {
    receipt::inb_destroy_io_releases_after_reboot();
    support::report("inb_destroy_io_releases_after_reboot");
}

#[test]
fn inb_refused_receipt_leaves_no_body() {
    receipt::inb_refused_receipt_leaves_no_body();
    support::report("inb_refused_receipt_leaves_no_body");
}

#[test]
fn inb_two_receipts_in_a_row() {
    receipt::inb_two_receipts_in_a_row();
    support::report("inb_two_receipts_in_a_row");
}

#[test]
fn inb_ids_unique() {
    receipt::inb_ids_unique();
    support::report("inb_ids_unique");
}

#[test]
fn inb_only_user_bodies_enter() {
    receipt::inb_only_user_bodies_enter();
    support::report("inb_only_user_bodies_enter");
}

#[test]
fn inb_budget_refuses_before_commit() {
    receipt::inb_budget_refuses_before_commit();
    support::report("inb_budget_refuses_before_commit");
}

#[test]
fn inb_record_bound_per_profile() {
    receipt::inb_record_bound_per_profile();
    support::report("inb_record_bound_per_profile");
}

#[test]
fn inb_unkept_refuses_before_trial() {
    signal::inb_unkept_refuses_before_trial();
    support::report("inb_unkept_refuses_before_trial");
}

#[test]
fn inb_unkept_moves_nothing() {
    signal::inb_unkept_moves_nothing();
    support::report("inb_unkept_moves_nothing");
}

#[test]
fn inb_unkept_collision_tries_others() {
    signal::inb_unkept_collision_tries_others();
    support::report("inb_unkept_collision_tries_others");
}

#[test]
fn inb_unkept_not_removed_by_commits() {
    signal::inb_unkept_not_removed_by_commits();
    support::report("inb_unkept_not_removed_by_commits");
}

#[test]
fn inb_kept_commits_nothing() {
    signal::inb_kept_commits_nothing();
    support::report("inb_kept_commits_nothing");
}

#[test]
fn inb_kept_then_next_commit_removes() {
    signal::inb_kept_then_next_commit_removes();
    support::report("inb_kept_then_next_commit_removes");
}

#[test]
fn inb_kept_then_tick_removes() {
    signal::inb_kept_then_tick_removes();
    support::report("inb_kept_then_tick_removes");
}

#[test]
fn inb_kept_wrong_or_stale_id() {
    signal::inb_kept_wrong_or_stale_id();
    support::report("inb_kept_wrong_or_stale_id");
}

#[test]
fn inb_cut_between_kept_and_removal() {
    signal::inb_cut_between_kept_and_removal();
    support::report("inb_cut_between_kept_and_removal");
}

#[test]
fn inb_cut_every_removal_step() {
    signal::inb_cut_every_removal_step();
    support::report("inb_cut_every_removal_step");
}

#[test]
fn inb_send_removal_poisons() {
    signal::inb_send_removal_poisons();
    support::report("inb_send_removal_poisons");
}

#[test]
fn inb_never_kept_two_boots() {
    signal::inb_never_kept_two_boots();
    support::report("inb_never_kept_two_boots");
}

#[test]
fn inb_boot_then_carrier_without_tick() {
    signal::inb_boot_then_carrier_without_tick();
    support::report("inb_boot_then_carrier_without_tick");
}

#[test]
fn inb_boot_second_power_loss() {
    signal::inb_boot_second_power_loss();
    support::report("inb_boot_second_power_loss");
}

#[test]
fn inb_tick_removal_every_state() {
    signal::inb_tick_removal_every_state();
    support::report("inb_tick_removal_every_state");
}

#[test]
fn inb_ram_halt_keeps_body() {
    signal::inb_ram_halt_keeps_body();
    support::report("inb_ram_halt_keeps_body");
}

#[test]
fn inb_erase_refused_retried() {
    signal::inb_erase_refused_retried();
    support::report("inb_erase_refused_retried");
}

#[test]
fn inb_platform_store_cut() {
    signal::inb_platform_store_cut();
    support::report("inb_platform_store_cut");
}

#[test]
fn inb_mailbox_keep_between_offers() {
    signal::inb_mailbox_keep_between_offers();
    support::report("inb_mailbox_keep_between_offers");
}

#[test]
fn inb_residue_cell_core() {
    signal::inb_residue_cell_core();
    support::report("inb_residue_cell_core");
}

#[test]
fn inb_removed_body_is_gone() {
    signal::inb_removed_body_is_gone();
    support::report("inb_removed_body_is_gone");
}

#[test]
fn inb_accept_no_loss() {
    signal::inb_accept_no_loss();
    support::report("inb_accept_no_loss");
}

#[test]
fn inb_off_by_default_is_unchanged() {
    config::inb_off_by_default_is_unchanged();
    support::report("inb_off_by_default_is_unchanged");
}

#[test]
fn inb_api_shape() {
    config::inb_api_shape();
    support::report("inb_api_shape");
}

#[test]
fn inb_h04_config_refused_before_store_access() {
    config::inb_h04_config_refused_before_store_access();
    support::report("inb_h04_config_refused_before_store_access");
}

#[test]
fn inb_config_change_keeps_the_body() {
    config::inb_config_change_keeps_the_body();
    support::report("inb_config_change_keeps_the_body");
}

#[test]
fn inb_inbox_off_releases_held_record() {
    config::inb_inbox_off_releases_held_record();
    support::report("inb_inbox_off_releases_held_record");
}

#[test]
fn inb_second_body_never_overwrites() {
    config::inb_second_body_never_overwrites();
    support::report("inb_second_body_never_overwrites");
}

#[test]
fn inb_session_deleted() {
    config::inb_session_deleted();
    support::report("inb_session_deleted");
}

#[test]
fn inb_wrapper_strict() {
    config::inb_wrapper_strict();
    support::report("inb_wrapper_strict");
}

#[test]
fn inb_old_build_reads_0x83() {
    config::inb_old_build_reads_0x83();
    support::report("inb_old_build_reads_0x83");
}

#[test]
fn inb_fuzz_no_panic() {
    config::inb_fuzz_no_panic();
    support::report("inb_fuzz_no_panic");
}

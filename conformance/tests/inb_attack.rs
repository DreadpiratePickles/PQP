#![forbid(unsafe_code)]

//! ATK-INB: adversarial robustness units for receipt-durable delivery
//! (ruling R7-C11, draft `docs/spec-drafts/v0.4/inbox.md` §8.6), written by
//! a test author who does not implement. A failing unit is a finding against
//! the code under test, not a unit to weaken. Each test is a one-line
//! wrapper so `--exact <name>` selects it; the bodies are in
//! `inb_attack/*.rs`.
//!
//! The areas:
//! - `wrapper`: structured fuzz of the 0x83 record wrapper (review finding
//!   INB-R-6, `stages/03_verify/output/inbox_build_review.md`): every value
//!   of `len`, every truncation, every tag byte, field extremes, and a seeded
//!   fuzz of a fitting wrapper with corrupt inner bytes.
//! - `held`: frames under a tag the session holds (H-05): replayed,
//!   reordered, offered after `kept`, offered after a discard.
//! - `cuts`: power cuts at every mutation of a receipt and of the removal
//!   after `kept`, followed through reboots with a platform ledger.
//! - `kept`: misuse of `Node::kept`.
//! - `budget`: the byte budget's edges (H-01) and a node at `MAX_SESSIONS`.
//!
//! The frozen fixtures under `inb/`, `f0/`, `m3/`, `m4a/` and `s1a/` are
//! included read-only. Sizes and codes are read from the inbox draft (through
//! `inb/support.rs` `Draft`), the capabilities draft (`K`) and the code's
//! constants, never typed here. Seeds and bodies are arbitrary test bytes.

/// The s1a fixtures read the receive call through `api` (as in `inb.rs`).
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
#[path = "f0/support.rs"]
#[allow(unused_imports)]
mod f0s;
#[path = "inb/api.rs"]
#[allow(dead_code)]
mod inbox;
#[path = "m3/support.rs"]
#[allow(unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(unused_imports)]
mod m4as;
#[path = "s1a/support.rs"]
#[allow(unused_imports)]
mod s1as;
#[path = "inb/support.rs"]
mod support;

#[path = "inb_attack/budget.rs"]
mod budget;
#[path = "inb_attack/common.rs"]
mod common;
#[path = "inb_attack/cuts.rs"]
mod cuts;
#[path = "inb_attack/held.rs"]
mod held;
#[path = "inb_attack/kept.rs"]
mod kept;
#[path = "inb_attack/wrapper.rs"]
mod wrapper;

// ------------------------------------------------------------ 1. wrapper

#[test]
fn atk_wrapper_len_every_value() {
    wrapper::len_every_value();
}

#[test]
fn atk_wrapper_truncated_and_extended() {
    wrapper::truncated_and_extended();
}

#[test]
fn atk_wrapper_tag_every_byte() {
    wrapper::tag_every_byte();
}

#[test]
fn atk_wrapper_field_extremes() {
    wrapper::field_extremes();
}

#[test]
fn atk_wrapper_structured_fuzz() {
    wrapper::structured_fuzz();
}

// ------------------------------------------------------------ 2. held tags

#[test]
fn atk_held_tag_frames_while_unmarked() {
    held::frames_while_unmarked();
}

#[test]
fn atk_held_tag_replay_and_reorder() {
    held::replay_and_reorder();
}

#[test]
fn atk_held_tag_after_kept() {
    held::after_kept();
}

#[test]
fn atk_held_tag_after_discard() {
    held::after_discard();
}

// ------------------------------------------------------------ 3. cuts

#[test]
fn atk_cut_receipt_then_chain() {
    cuts::receipt_then_chain();
}

#[test]
fn atk_cut_tick_removal_then_chain() {
    cuts::tick_removal_then_chain();
}

#[test]
fn atk_cut_next_receipt_removal() {
    cuts::next_receipt_removal();
}

#[test]
fn atk_cut_removal_then_boot_cut() {
    cuts::removal_then_boot_cut();
}

#[test]
fn atk_cut_delete_with_unmarked() {
    cuts::delete_with_unmarked();
}

// ------------------------------------------------------------ 4. kept

#[test]
fn atk_kept_every_wrong_id() {
    kept::every_wrong_id();
}

#[test]
fn atk_kept_twice_and_stale() {
    kept::twice_and_stale();
}

#[test]
fn atk_kept_before_receipt() {
    kept::before_receipt();
}

#[test]
fn atk_kept_after_delete() {
    kept::after_delete();
}

// ------------------------------------------------------------ 5. budget

#[test]
fn atk_budget_exact_and_one_over() {
    budget::exact_and_one_over();
}

#[test]
fn atk_budget_smallest_and_largest_figure() {
    budget::smallest_and_largest_figure();
}

#[test]
fn atk_budget_empty_content() {
    budget::empty_content();
}

#[test]
fn atk_max_sessions_all_hold() {
    budget::max_sessions_all_hold();
}

#[test]
fn atk_max_sessions_delete_all_unmarked() {
    budget::max_sessions_delete_all_unmarked();
}

#![forbid(unsafe_code)]

//! INB-EDGE: edge cases of the receipt-durable inbox (ruling R7-C11) where a
//! body could be delivered twice, lost with no status, or given the wrong
//! status. A failing unit is a finding against the code under test.
//!
//! The 23 units in `inb_attack` are not repeated. The frozen fixtures under
//! `inb/`, `f0/`, `m3/`, `m4a/` and `s1a/` are included read-only. Sizes come
//! from those fixtures, never from memory. Seeds and bodies are arbitrary
//! test bytes.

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

#[path = "inb_attack/common.rs"]
#[allow(dead_code)]
mod common;

#[path = "inb_edge/refusal.rs"]
mod refusal;
#[path = "inb_edge/release.rs"]
mod release;

#[test]
fn edge_cut_receipt_then_releasing_boot() {
    release::cut_receipt_then_releasing_boot();
}

#[test]
fn edge_refused_delete_keeps_row_and_body() {
    refusal::refused_delete_keeps_row_and_body();
}

#[test]
fn edge_delete_after_removal_shows_nothing() {
    refusal::delete_after_removal_shows_nothing();
}

#[test]
fn edge_poisoned_delete_shows_nothing() {
    refusal::poisoned_delete_shows_nothing();
}

#[test]
fn edge_ram_halt_marked_delete_shows_nothing() {
    refusal::ram_halt_marked_delete_shows_nothing();
}

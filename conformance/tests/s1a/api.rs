//! The API target of plan unit S1-U1a (the receive disposition, draft
//! `docs/spec-drafts/v0.4/internet-slice.md` §1.3). This is the only file of
//! the `s1a` target that names the new API, so the target does not compile
//! until the build exists (as `c8_api.rs` and F0 did before theirs):
//!
//! ```text
//! // cairn_core::node
//! #[derive(Clone, Copy, PartialEq, Eq, Debug)]
//! pub enum Disposition { Accepted, NoTag, Kept, NotCommitted }
//!
//! impl<M: Medium, E: Entropy> Node<M, E> {
//!     pub fn on_carrier_with_disposition(&mut self, frame: &[u8]) -> (Vec<Output>, Disposition);
//! }
//! ```
//!
//! `Node::on_carrier` keeps its signature and behaviour; every unit compares
//! the new call's outputs with `on_carrier`'s on an identical twin node.
//! `receive` returns `Some` always: the oracle session's harness check ran a
//! temporary copy of this file that returned `None` (today's `on_carrier`,
//! no disposition), so that the fixtures could be run before the build.

pub use cairn_core::node::Disposition;
use cairn_core::node::Output;

use crate::support::N;

/// The new call on `node`: its outputs and the frame's disposition.
pub fn receive(node: &mut N, frame: &[u8]) -> (Vec<Output>, Option<Disposition>) {
    let (outputs, disposition) = node.on_carrier_with_disposition(frame);
    (outputs, Some(disposition))
}

/// Every variant, by an exhaustive match: a fifth variant, or
/// `#[non_exhaustive]`, fails to compile here.
pub fn name(disposition: Disposition) -> &'static str {
    match disposition {
        Disposition::Accepted => "Accepted",
        Disposition::NoTag => "NoTag",
        Disposition::Kept => "Kept",
        Disposition::NotCommitted => "NotCommitted",
    }
}

/// The four values, in the draft's table order.
pub const ALL: [Disposition; 4] = [
    Disposition::Accepted,
    Disposition::NoTag,
    Disposition::Kept,
    Disposition::NotCommitted,
];

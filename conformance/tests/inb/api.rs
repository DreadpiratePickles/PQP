//! The API target of the inbox core unit I-U1 (ruling R7-C11, draft
//! `docs/spec-drafts/v0.4/inbox.md` §8.6, design note
//! `stages/00_design/output/inbox_design.md` sections 5.1 to 5.5 and 11.2
//! step 5). This is the only file of the `inb` target that names the new
//! API, so the target does not compile until the build exists (as
//! `s1a/api.rs` and `c8_api.rs` did before theirs):
//!
//! ```text
//! // cairn_core::node
//! #[derive(Clone, Copy, PartialEq, Eq, Debug)]
//! pub struct InboxConfig { pub record_plaintext_bytes: u32 }
//! impl Default for InboxConfig  // v0.3 line 687's hot-record bound
//! pub struct NodeConfig { /* every field of today */ pub inbox: Option<InboxConfig> }
//! // NodeConfig::new(profile).inbox == None
//!
//! pub const INBOX_ID_LEN: usize;           // the draft's §8.6.2 Total
//! #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
//! pub struct InboxId(pub [u8; INBOX_ID_LEN]); // th || dir || epoch BE || counter BE
//!
//! #[derive(Clone, Copy, PartialEq, Eq, Debug)]
//! pub enum KeptReport { Marked, NotHeld }
//!
//! pub enum Output { /* today's five */, Received { peer: Fingerprint, id: InboxId, body: Vec<u8> } }
//! pub enum Status  { /* today's */, Unkept /* H-05 */, NotHeld /* H-01 */, InboxDiscarded /* §8.6.6 */ }
//!
//! impl<M: Medium, E: Entropy> Node<M, E> {
//!     pub fn kept(&mut self, id: InboxId) -> KeptReport;   // commits nothing
//! }
//! // cairn_core::error
//! pub enum CoreError { /* today's */, InboxConfig }        // H-04, from Node::boot
//! ```
//!
//! `received` returns the id as bytes; `kept` takes bytes and builds the id
//! with `InboxId(bytes)`. The oracle session's harness check ran a temporary
//! copy of this file that mapped each call onto today's node (inbox off,
//! `Output::Deliver` read in place of `Received`, an empty id, `kept` and the
//! three statuses `None`), so that the fixtures could be run before the build.

use cairn_core::error::CoreError;
use cairn_core::node::{InboxConfig, InboxId, KeptReport, NodeConfig, Output, Status};
use cairn_core::{Fingerprint, Profile};

use crate::support::N;

/// `true` in this file; `false` in the harness check's stand-in.
pub const BUILT: bool = true;

/// One `Output::Received`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rel {
    pub peer: Fingerprint,
    pub id: Vec<u8>,
    pub body: Vec<u8>,
}

/// `profile` with the inbox on at its default slot figure.
pub fn on(profile: Profile) -> NodeConfig {
    let mut config = NodeConfig::new(profile);
    config.inbox = Some(InboxConfig::default());
    config
}

/// `profile` with the inbox on and `record_plaintext_bytes` declared.
pub fn on_with(profile: Profile, record_plaintext_bytes: u32) -> NodeConfig {
    let mut config = NodeConfig::new(profile);
    config.inbox = Some(InboxConfig {
        record_plaintext_bytes,
    });
    config
}

/// The inbox field of `config`: `None` when off, the slot figure when on.
pub fn inbox_of(config: &NodeConfig) -> Option<u32> {
    config.inbox.map(|inbox| inbox.record_plaintext_bytes)
}

/// The default slot figure.
pub fn default_bytes() -> Option<u32> {
    Some(InboxConfig::default().record_plaintext_bytes)
}

/// Every `Received` of `out`, in order.
pub fn received(out: &[Output]) -> Vec<Rel> {
    out.iter()
        .filter_map(|o| match o {
            Output::Received { peer, id, body } => Some(Rel {
                peer: *peer,
                id: id.0.to_vec(),
                body: body.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// `Node::kept`: `Some(true)` for `Marked`, `Some(false)` for `NotHeld`.
/// An id of the wrong length cannot be built and is reported `NotHeld`
/// without a call (the type makes it unrepresentable).
pub fn kept(node: &mut N, id: &[u8]) -> Option<bool> {
    let Ok(bytes) = <[u8; cairn_core::node::INBOX_ID_LEN]>::try_from(id) else {
        return Some(false);
    };
    Some(match node.kept(InboxId(bytes)) {
        KeptReport::Marked => true,
        KeptReport::NotHeld => false,
    })
}

/// The length of the id type, from the code.
pub fn id_type_len() -> usize {
    cairn_core::node::INBOX_ID_LEN
}

/// H-05's status.
pub fn unkept() -> Option<Status> {
    Some(Status::Unkept)
}

/// H-01's status.
pub fn not_held() -> Option<Status> {
    Some(Status::NotHeld)
}

/// §8.6.6: an unmarked body discarded by a deletion or a replacement. Named
/// for the API target; no unit pins it (progress.md finding F2).
#[allow(dead_code)]
pub fn discarded() -> Option<Status> {
    Some(Status::InboxDiscarded)
}

/// H-04's refusal from `Node::boot`.
pub fn is_config_refusal(error: &CoreError) -> bool {
    matches!(error, CoreError::InboxConfig)
}

/// Every variant of `Output`, by an exhaustive match: a seventh variant, or
/// `#[non_exhaustive]`, fails to compile here.
pub fn name(output: &Output) -> &'static str {
    match output {
        Output::Carrier { .. } => "Carrier",
        Output::Deliver { .. } => "Deliver",
        Output::Status { .. } => "Status",
        Output::PairingLink(_) => "PairingLink",
        Output::Controller(_) => "Controller",
        Output::Received { .. } => "Received",
    }
}

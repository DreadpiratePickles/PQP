//! Review gap test S1A-2 (b): a refusal after AEAD-Open, before any commit,
//! is `Kept` and writes nothing (`stages/03_verify/output/s1a_review.md`).
//!
//! No valid state reaches that path, so the `test-hooks` flag
//! `TEST_REFUSE_AFTER_OPEN` forces it. The flag is process-wide, so this file
//! holds exactly one test: no other test of this binary can have a frame
//! consume it.
#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

mod node_support;

use core::sync::atomic::Ordering;

use cairn_core::node::{Disposition, Status};
use cairn_core::session::TEST_REFUSE_AFTER_OPEN;
use node_support::*;

/// A user message to R is refused after it opened and before any commit:
/// `Kept`, nothing written, nothing delivered, and the entry is intact, so
/// the same frame offered again is `Accepted` and delivered once.
#[test]
fn a_refusal_after_open_and_before_any_commit_is_kept_and_writes_nothing() {
    let (mut i, mut r) = pair();
    let sent = frames(&i.send(&fp(2), b"after the refusal").unwrap());
    assert_eq!(sent.len(), 1, "premise: one frame");
    let frame = &sent[0];

    TEST_REFUSE_AFTER_OPEN.store(true, Ordering::SeqCst);
    let before = r.medium().mutations();
    let (out, disposition) = r.on_carrier_with_disposition(frame);
    assert!(
        !TEST_REFUSE_AFTER_OPEN.load(Ordering::SeqCst),
        "premise: the hook fired on this frame"
    );
    assert_eq!(disposition, Disposition::Kept, "a rolled-back refusal");
    assert_eq!(r.medium().mutations(), before, "nothing was written");
    assert!(delivered(&out).is_empty(), "nothing was delivered");
    assert!(
        !statuses(&out)
            .iter()
            .any(|(_, status)| *status == Status::StoreError),
        "no store error: no commit was tried"
    );

    let (out, disposition) = r.on_carrier_with_disposition(frame);
    assert_eq!(disposition, Disposition::Accepted, "the entry was kept");
    assert_eq!(delivered(&out).len(), 1, "delivered once");
}

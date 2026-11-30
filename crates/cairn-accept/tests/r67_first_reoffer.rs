//! R67-1: the acceptance audit records a Kept first re-offer
//! (ruling of 2026-11-29, `stages/00_design/output/decisions.md`).
//! `note_reoffer` is the seam the driver will call. It is not in this
//! tree yet.
#![forbid(unsafe_code)]

use cairn_accept::mailbox::{classify, CutRecord, FinalOffer, HeldClass, HeldFrame};
use cairn_core::node::Disposition;

fn fresh() -> CutRecord {
    CutRecord {
        index: 0,
        first_reoffer: None,
    }
}

/// A held frame the core has not accepted, cut at `record`.
fn held(record: CutRecord) -> HeldFrame {
    HeldFrame {
        queue: 0,
        seq: 0,
        cell_digest: [0; 32],
        frame: None,
        accepted: false,
        cut: Some(record),
        reput: false,
        rebooted_before_reput: false,
    }
}

#[test]
fn r67_kept_first_is_recorded() {
    let mut record = fresh();
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::Kept);
    assert_eq!(record.first_reoffer, Some(FinalOffer::Other));
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::NoTag);
    assert_eq!(
        record.first_reoffer,
        Some(FinalOffer::Other),
        "a later NoTag does not replace a Kept first re-offer"
    );
}

#[test]
fn r67_not_committed_leaves_open() {
    let mut record = fresh();
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::NotCommitted);
    assert_eq!(record.first_reoffer, None);
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::NoTag);
    assert_eq!(record.first_reoffer, Some(FinalOffer::NoTag));
}

#[test]
fn r67_accepted_and_notag_first() {
    let mut accepted = fresh();
    cairn_accept::mailbox::note_reoffer(&mut accepted, Disposition::Accepted);
    assert_eq!(accepted.first_reoffer, Some(FinalOffer::Accepted));
    let mut notag = fresh();
    cairn_accept::mailbox::note_reoffer(&mut notag, Disposition::NoTag);
    assert_eq!(notag.first_reoffer, Some(FinalOffer::NoTag));
}

#[test]
fn r67_kept_then_notag_is_not_lost_at_commit() {
    let mut record = fresh();
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::Kept);
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::NoTag);
    let class = classify(&held(record), Some(FinalOffer::NoTag));
    assert_eq!(
        class,
        HeldClass::NeverAccepted,
        "Kept then an end NoTag is a violation, not LostAtCommit"
    );
}

#[test]
fn r67_notag_first_is_lost_at_commit() {
    let mut record = fresh();
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::NoTag);
    let class = classify(&held(record), Some(FinalOffer::NoTag));
    assert_eq!(class, HeldClass::LostAtCommit);
}

#[test]
fn r67_kept_then_end_accepted_is_not_reoffered() {
    let mut record = fresh();
    cairn_accept::mailbox::note_reoffer(&mut record, Disposition::Kept);
    assert_eq!(record.first_reoffer, Some(FinalOffer::Other));
    let class = classify(&held(record), Some(FinalOffer::Accepted));
    assert_eq!(class, HeldClass::NotReoffered);
}

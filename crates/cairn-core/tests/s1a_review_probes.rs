//! Review probes for plan unit S1-U1a (the receive disposition, draft
//! `docs/spec-drafts/v0.4/internet-slice.md` §1.3). Written by the
//! independent review (`stages/03_verify/output/s1a_review.md`), not by the
//! build. A probe that passes is a regression test; a probe that shows a
//! defect is `#[ignore]`d with the reason and the finding it belongs to.
//!
//! The property the mailbox client relies on: `Accepted` is never returned
//! for a frame whose receipt is not durably committed.
#![forbid(unsafe_code)]

mod node_support;

use cairn_core::node::{Disposition, Node, Output, Status};
use cairn_core::Role;
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, KEY_SLOT_LEN};
use node_support::*;

/// The frames I releases for R in `sends` user sends after `pair()`, in
/// order. `pair()` is deterministic (fixed seeds, sequential entropy), so a
/// fresh pair's R accepts the same frames.
fn stream(sends: usize) -> Vec<Vec<u8>> {
    let (mut i, _r) = pair();
    let mut out = Vec::new();
    for n in 0..sends {
        let body = format!("probe message {n}");
        match i.send(&fp(2), body.as_bytes()) {
            Ok(sent) => out.extend(frames(&sent)),
            Err(_) => break,
        }
    }
    out
}

/// A fresh R that took the first `k` frames of `frames`.
fn r_after(frames: &[Vec<u8>], k: usize) -> N {
    let (_i, mut r) = pair();
    for frame in &frames[..k] {
        let (_, d) = r.on_carrier_with_disposition(frame);
        assert_eq!(d, Disposition::Accepted, "premise: the stream is accepted");
    }
    r
}

/// Probe P1 (review task 3, the dangerous direction). For each frame of a
/// 32-send conversation (the ratchet proposal at the 33rd frame of the epoch
/// included), power is lost at every mutation of R's receive, plain and torn.
/// Then, before the reboot, the next frame meets the stopped store; then R
/// reboots and both frames are offered again. Asserted: a call that returned
/// `Accepted` left its entry consumed after the reboot; a frame at the stopped
/// store is never `Accepted` and delivers nothing; that next frame is still
/// acceptable after the reboot; no body is delivered twice.
#[test]
fn p1_accepted_is_durable_at_every_cut_of_a_conversation() {
    let frames = stream(32);
    assert!(
        frames.len() >= 31,
        "premise: the stream reaches the proposal"
    );
    let mut cases = 0usize;
    let mut accepted_cuts = 0usize;
    let mut lost = Vec::new();
    for k in 0..frames.len() {
        let total = {
            let mut r = r_after(&frames, k);
            let start = r.medium().mutations();
            let (_, d) = r.on_carrier_with_disposition(&frames[k]);
            assert_eq!(d, Disposition::Accepted, "frame {k} uncut");
            r.medium().mutations() - start
        };
        assert!(total > 0, "frame {k} commits");
        for n in 0..total {
            for torn in [false, true] {
                cases += 1;
                let case = format!("frame {k}, cut {n} of {total}, torn {torn}");
                let mut r = r_after(&frames, k);
                let at = r.medium().mutations() + n;
                r.medium_mut().fail_at(at, torn);
                let (out, d) = r.on_carrier_with_disposition(&frames[k]);
                let first = delivered(&out).len();
                assert_ne!(d, Disposition::NoTag, "{case}");
                assert_ne!(d, Disposition::Kept, "{case}");
                // The store is stopped (power is gone): the next frame.
                let next = frames.get(k + 1);
                if let Some(next) = next {
                    let (out2, d2) = r.on_carrier_with_disposition(next);
                    assert_ne!(
                        d2,
                        Disposition::Accepted,
                        "{case}: a frame at the stopped store is not Accepted"
                    );
                    assert!(delivered(&out2).is_empty(), "{case}: stopped store");
                }
                let (mut r, _) = reboot(r, 90_000);
                let before = r.medium().mutations();
                let (out3, _) = r.on_carrier_with_disposition(&frames[k]);
                let again = delivered(&out3).len();
                let consumed = again == 0 && r.medium().mutations() == before;
                assert!(first + again <= 1, "{case}: delivered at most once");
                if d == Disposition::Accepted {
                    accepted_cuts += 1;
                    assert!(consumed, "{case}: Accepted, so consumed after reboot");
                }
                if first + again == 0 {
                    lost.push(case.clone());
                }
                if let Some(next) = next {
                    let (out4, d4) = r.on_carrier_with_disposition(next);
                    assert_eq!(
                        d4,
                        Disposition::Accepted,
                        "{case}: the next frame is still acceptable after the reboot"
                    );
                    assert_eq!(delivered(&out4).len(), 1, "{case}: and delivered");
                }
            }
        }
    }
    println!(
        "P1: {} frames, {cases} cuts, {accepted_cuts} Accepted cuts; never delivered: {}",
        frames.len(),
        lost.len()
    );
}

/// A medium whose next `destroy_key_slot` fails with `Io`, power on.
struct DestroyFails {
    inner: MemMedium,
    armed: bool,
}

impl Medium for DestroyFails {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        if self.armed {
            self.armed = false;
            return Err(MediumError::Io);
        }
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

type D = Node<DestroyFails, SeqEntropy>;

/// I and an R on a `DestroyFails` medium, Paired, exchange done; one user
/// message from I to R, not yet delivered.
fn destroy_setup() -> (D, Vec<u8>) {
    let (mut i, _) = boot(medium(), 1);
    let r_medium = DestroyFails {
        inner: medium(),
        armed: false,
    };
    let (mut r, _) = D::boot(r_medium, SeqEntropy { next: 1_000 }, config()).unwrap();
    let hello = i
        .install_session(seed(Role::I, 1, 2), cairn_core::node::InstallStatus::Paired)
        .unwrap();
    r.install_session(
        seed(Role::R, 1, 2),
        cairn_core::node::InstallStatus::Pending,
    )
    .unwrap();
    for frame in frames(&hello) {
        r.on_carrier(&frame);
    }
    complete_exchange(&mut i, &mut r, 0);
    let sent = i.send(&fp(2), b"destroy step fails").unwrap();
    let frame = frames(&sent).pop().expect("one frame");
    (r, frame)
}

fn reboot_d(r: D) -> D {
    let mut medium = r.into_medium();
    medium.armed = false;
    medium.inner = medium.inner.reboot();
    D::boot(medium, SeqEntropy { next: 70_000 }, config())
        .unwrap()
        .0
}

fn shows_store_error(out: &[Output]) -> bool {
    statuses(out)
        .iter()
        .any(|(_, status)| *status == Status::StoreError)
}

/// Probe P2 (review finding S1A-1, passing part). The receipt commit fails at
/// the destruction of the old key slot with power on: the call is not
/// `Accepted`, shows StoreError and delivers nothing, so the mailbox client
/// keeps the cell. After a reboot the new state is the stored one and the
/// frame finds no tag: the relay's copy can no longer be opened.
#[test]
fn p2_destroy_failure_is_not_accepted() {
    let (mut r, frame) = destroy_setup();
    r.medium_mut().armed = true;
    let (out, d) = r.on_carrier_with_disposition(&frame);
    assert_eq!(d, Disposition::NotCommitted, "outputs {out:?}");
    assert!(shows_store_error(&out), "StoreError shown: {out:?}");
    assert!(delivered(&out).is_empty(), "nothing delivered");
    let mut r = reboot_d(r);
    let (out, d) = r.on_carrier_with_disposition(&frame);
    assert_eq!(d, Disposition::NoTag, "after the reboot: {out:?}");
    assert!(delivered(&out).is_empty());
}

/// Probe P3 (review finding S1A-1, the defect). The same case asks that the
/// body be delivered once across the reboot. It is not: the commit reached
/// its commit point, reported failure, released nothing, and the next boot
/// loads the state in which the entry is consumed. The message is lost with
/// the device powered throughout. Pre-existing (store commit order and
/// commit-before-release), not introduced by S1-U1a.
#[test]
#[ignore = "S1A-1: a destroy-step failure with power on loses the message (pre-existing; owner/controller decision)"]
fn p3_destroy_failure_delivers_once_across_reboot() {
    let (mut r, frame) = destroy_setup();
    r.medium_mut().armed = true;
    let (out, _) = r.on_carrier_with_disposition(&frame);
    let first = delivered(&out).len();
    let mut r = reboot_d(r);
    let (out, _) = r.on_carrier_with_disposition(&frame);
    assert_eq!(
        first + delivered(&out).len(),
        1,
        "the message is delivered exactly once across the reboot"
    );
}

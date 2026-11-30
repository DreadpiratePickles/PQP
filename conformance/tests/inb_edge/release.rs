//! Invariant 1, the gap the receipt grid does not close.
//!
//! `atk_cut_receipt_then_chain` cuts every mutation of a receipt and then
//! boots clean. `inb_boot_second_power_loss` cuts the boot of a body whose
//! receipt returned. Neither cuts the boot that releases a body left by a
//! cut receipt. This unit does that second cut, plain and torn, at every
//! mutation of that boot, then a clean boot.
//!
//! Exactly one of these is true: the body has been released under its id
//! and its frame is no longer accepted, or nothing was released and the
//! frame is accepted again. Never both, never neither. A repeated release
//! of the same id is the same message. A `Deliver`, a second id, or an
//! `InboxDiscarded` on this path is a failure.

use cairn_core::node::{Disposition, Status};

use crate::common::{count_for, held_content, Ledger};
use crate::inbox;
use crate::support::{Dev, PROFILE};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);

const BODY: &[u8] = b"edge cut body";

fn open() -> Dev {
    Dev::open_i(inbox::on(PROFILE), 1)
}

/// One receipt cut, then either a clean boot (the record holds no body, so
/// this boot is not a release) or a cut of the releasing boot at `boot_cut`.
fn cell(frame: &[u8], k: u64, torn_k: bool, steps: u64, boot_cut: Option<(u64, bool, u64)>) {
    let what = match boot_cut {
        None => format!("receipt cut at {k} of {steps} (torn {torn_k}), clean boot"),
        Some((j, torn_j, boot_steps)) => format!(
            "receipt cut at {k} of {steps} (torn {torn_k}), boot cut at {j} of {boot_steps} \
             (torn {torn_j})"
        ),
    };
    let mut dev = open();
    let id = dev.id_at(0, 0, 1);
    let peer = dev.peer(0);
    let mut ledger = Ledger::default();
    let m = dev.mutations();
    dev.flash.fail_at(m + k, torn_k);
    let got = dev.offer(frame);
    ledger.note(&got, &format!("{what}: the cut receipt"));
    if got.disposition == ACCEPTED {
        assert!(
            got.received.len() == 1 && got.received[0].id == id,
            "{what}: expected an Accepted receipt to release the body under its id"
        );
    } else {
        assert!(
            got.received.is_empty(),
            "{what}: expected no release from a receipt that did not return; got {:?}",
            got.disposition
        );
    }
    dev.power_off();
    if let Some((j, torn_j, boot_steps)) = boot_cut {
        if boot_steps > 0 {
            let m = dev.mutations();
            dev.flash.fail_at(m + j, torn_j);
        }
        if let Ok(first) = dev.try_boot() {
            assert_eq!(
                count_for(&first.out, peer, Status::InboxDiscarded),
                0,
                "{what}: a cut boot is not a discard, got {:?}",
                first.out
            );
            ledger.note(&first, &format!("{what}: the cut boot"));
        }
        dev.power_off();
    }
    let still = held_content(&dev, 0);
    let boot = dev.boot();
    assert_eq!(
        count_for(&boot.out, peer, Status::InboxDiscarded),
        0,
        "{what}: the clean boot is not a discard, got {:?}",
        boot.out
    );
    ledger.note(&boot, &format!("{what}: the clean boot"));
    match &still {
        Some(content) => assert!(
            boot.received.len() == 1 && &boot.received[0].body == content,
            "{what}: expected the clean boot to release the body its record holds, once; got {} \
             releases",
            boot.received.len()
        ),
        None => assert!(
            boot.received.is_empty(),
            "{what}: expected no release from a record that holds no body; got {:?}",
            boot.received
                .iter()
                .map(|rel| rel.body.clone())
                .collect::<Vec<_>>()
        ),
    }
    let released_before = ledger.id_of(BODY).is_some();
    let again = dev.offer(frame);
    if released_before {
        assert!(
            again.disposition != ACCEPTED && again.received.is_empty(),
            "{what}: expected the frame refused once the body was released (never both); got {:?}",
            again.disposition
        );
    } else {
        assert!(
            again.disposition == ACCEPTED
                && again.received.len() == 1
                && again.received[0].id == id,
            "{what}: expected the frame accepted again when nothing was released (never \
             neither); got {:?}",
            again.disposition
        );
    }
    ledger.note(&again, &format!("{what}: the frame offered again"));
    assert_eq!(
        ledger.id_of(BODY),
        Some(&id),
        "{what}: expected the body under its one id"
    );
}

pub fn cut_receipt_then_releasing_boot() {
    let mut dry = open();
    let frame = dry.user(1, BODY);
    let start = dry.mutations();
    let got = dry.offer(&frame);
    assert_eq!(
        got.disposition, ACCEPTED,
        "premise: the uncut receipt is accepted"
    );
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the receipt mutates");
    let mut runs = 0usize;
    let mut nested = 0usize;
    for k in 0..steps {
        for torn_k in [false, true] {
            let mut probe = open();
            let m = probe.mutations();
            probe.flash.fail_at(m + k, torn_k);
            probe.offer(&frame);
            probe.power_off();
            let held = held_content(&probe, 0).is_some();
            let boot_steps = if held {
                let from = probe.mutations();
                probe.boot();
                probe.mutations() - from
            } else {
                0
            };
            drop(probe);
            if !held {
                runs += 1;
                cell(&frame, k, torn_k, steps, None);
                continue;
            }
            let n = boot_steps.max(1);
            for j in 0..n {
                for torn_j in [false, true] {
                    if boot_steps == 0 && torn_j {
                        continue;
                    }
                    runs += 1;
                    nested += 1;
                    cell(&frame, k, torn_k, steps, Some((j, torn_j, boot_steps)));
                }
            }
        }
    }
    assert!(runs > 0, "premise: at least one cut ran");
    assert!(
        nested > 0,
        "premise: at least one receipt cut left a body for the releasing boot"
    );
    println!(
        "edge_cut_receipt_then_releasing_boot: {steps} receipt mutations, {runs} cuts, {nested} \
         of them a second cut of the releasing boot"
    );
}

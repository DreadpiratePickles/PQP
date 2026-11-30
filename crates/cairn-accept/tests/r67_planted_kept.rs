//! DR-2 (RED): the driver's call of `note_reoffer` (ruling R67-1), end to end.
//! No honest run produces a first `Kept`, so reverting that call passes every
//! test that exists. This file names the planted fault that produces the case.
//!
//! `cairn_accept::driver::MailboxFault::FirstReofferKeptThenDropped` — "R67
//! plant: at a cut frame's FIRST re-offer after the reboot, the harness
//! answers `Kept` instead of offering it to the core, and every later offer
//! of that frame is answered `NoTag` without offering it (the frame is
//! dropped for good, though the cut consumed nothing)." The same shape as
//! `NeverReofferCut`: every cut frame, at that frame's first re-offer. With
//! R67-1 the audit classifies such a cell `NeverAccepted`
//! (`Violation::CellNeverAccepted`). The old rule would excuse it as
//! `LostAtCommit`. Only a cut frame can be `LostAtCommit`, so a faulted run
//! classifies none that way.
//!
//! The variant is not in the driver yet. This file fails to compile on it.
#![forbid(unsafe_code)]

use cairn_accept::mailbox::HeldClass;
use cairn_accept::{
    generate, run_carrier, run_mailbox_faulted, Carrier, Cell, MailboxFault, Violation,
};

/// The `internet-basic` cell (as `internet_audit.rs` and `internet_basic.rs`).
const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

/// Seeds F1 to F5 count over (`s1u1_review_probes.rs`).
const SEEDS: std::ops::Range<u64> = 900_000..900_200;

/// The plant over the internet-basic scenarios. At least one seed must show
/// `CellNeverAccepted`, and no seed may class a planted cell `LostAtCommit`.
#[test]
fn r67_plant_kept_then_dropped_is_caught() {
    let mut caught = 0u32;
    let mut excused = Vec::new();
    for seed in SEEDS {
        let faulted = run_mailbox_faulted(
            &generate(seed, CELL),
            false,
            MailboxFault::FirstReofferKeptThenDropped,
        );
        if faulted
            .violations
            .iter()
            .any(|v| matches!(v, Violation::CellNeverAccepted { .. }))
        {
            caught += 1;
        }
        if faulted
            .held
            .iter()
            .any(|cell| cell.class == HeldClass::LostAtCommit)
        {
            excused.push(seed);
        }
    }
    assert!(
        excused.is_empty(),
        "caught {caught} of 200; planted cells classed lost at commit on seeds {excused:?}"
    );
    assert!(caught > 0, "caught {caught} of 200");
}

/// The same seeds with no fault: no violation, as the honest internet-basic runs.
#[test]
fn r67_plant_honest_control() {
    for seed in SEEDS {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
    }
}

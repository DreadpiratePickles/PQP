//! The end audit of the cell `internet-basic` against planted faults F1 to F5
//! of the S1-U1 build review (`stages/03_verify/output/s1_build_review.md`,
//! findings S1B-1 and S1B-4), and the honest run against the same audit.
//! Seeds are the held-out range (base seed 900000) and were found by running
//! them.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run_carrier, run_mailbox_faulted, Carrier, Cell, MailboxFault};

const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

fn assert_fails(fault: MailboxFault, seeds: &[u64]) {
    for &seed in seeds {
        let scenario = generate(seed, CELL);
        let honest = run_carrier(&scenario, false, Carrier::Mailbox);
        assert_eq!(honest.violations, vec![], "seed {seed} honest");
        let faulted = run_mailbox_faulted(&scenario, false, fault);
        assert!(
            !faulted.violations.is_empty(),
            "seed {seed} {fault:?}: the audit saw nothing"
        );
    }
}

/// F1: a frame that met a power cut is never offered to the core again. It
/// loses messages the core would still accept.
#[test]
fn f1_a_cut_frame_never_offered_again_fails_the_cell() {
    assert_fails(
        MailboxFault::NeverReofferCut,
        &[900001, 900002, 900006, 900010, 900011, 900012],
    );
}

/// F2: the first accepted frame after each reboot is reported `Kept`, so its
/// cell is never deleted.
#[test]
fn f2_a_client_that_never_deletes_an_accepted_cell_fails_the_cell() {
    assert_fails(
        MailboxFault::KeepFirstAcceptedAfterReboot,
        &[900000, 900001, 900002, 900003, 900004, 900005],
    );
}

/// F3: the core drops the first frame offered after a reboot for good.
#[test]
fn f3_the_core_dropping_a_frame_after_a_reboot_fails_the_cell() {
    assert_fails(
        MailboxFault::CoreDropsFirstAfterReboot,
        &[900000, 900003, 900004],
    );
}

/// F4: as F3 but never the cut frame.
#[test]
fn f4_the_core_dropping_an_uncut_frame_fails_the_cell() {
    assert_fails(
        MailboxFault::CoreDropsFirstNonCutAfterReboot,
        &[900000, 900001, 900002],
    );
}

/// F5: a cut reported as `Accepted` deletes a cell that was never accepted.
#[test]
fn f5_a_cut_reported_accepted_fails_the_cell() {
    assert_fails(MailboxFault::CutReportedAccepted, &[900001, 900002, 900005]);
}

/// The honest run, on seeds of the held-out range and the first seeds, has no
/// violation and lost messages only at the last step of a receipt's commit.
#[test]
fn the_honest_run_has_no_violation_and_reports_its_lost_at_commit_count() {
    let mut lost = 0usize;
    for seed in [
        1u64, 2, 3, 900000, 900001, 900002, 900003, 900050, 900100, 900199,
    ] {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
        lost += outcome.held.iter().filter(|h| h.in_doubt).count();
    }
    assert!(lost > 0, "no message lost at a commit on these seeds");
}

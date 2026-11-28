//! The end audit of the cell `internet-basic` against planted faults F1 to F5
//! of the S1-U1 build review (`stages/03_verify/output/s1_build_review.md`,
//! findings S1B-1 and S1B-4), and the honest run against the same audit.
//! Seeds are the held-out range (base seed 900000) and were found by running
//! them.
#![forbid(unsafe_code)]

use cairn_accept::mailbox::{classify, CutRecord, FinalOffer, HeldClass, HeldFrame};
use cairn_accept::{
    generate, run_carrier, run_mailbox_faulted, Carrier, Cell, MailboxFault, Violation,
};

const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

fn assert_fails(fault: MailboxFault, seeds: &[u64], wanted: fn(&Violation) -> bool) {
    for &seed in seeds {
        let scenario = generate(seed, CELL);
        let honest = run_carrier(&scenario, false, Carrier::Mailbox);
        assert_eq!(honest.violations, vec![], "seed {seed} honest");
        let faulted = run_mailbox_faulted(&scenario, false, fault);
        assert!(
            faulted.violations.iter().any(wanted),
            "seed {seed} {fault:?}: {:?}",
            faulted.violations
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
        |v| matches!(v, Violation::CellNotReoffered { .. }),
    );
}

/// F2: the first accepted frame after each reboot is reported `Kept`, so its
/// cell is never deleted.
#[test]
fn f2_a_client_that_never_deletes_an_accepted_cell_fails_the_cell() {
    assert_fails(
        MailboxFault::KeepFirstAcceptedAfterReboot,
        &[900000, 900001, 900002, 900003, 900004, 900005],
        |v| matches!(v, Violation::CellNeverDeleted { .. }),
    );
}

/// F3: the core drops the first frame offered after a reboot for good. Caught on
/// 181 of the 200 seeds 900000 to 900199 (136 before the audit changed); the
/// other 19 hold no cell the honest run does not hold (the dropped frame was
/// one a cut had already lost). Seeds pinned here are caught ones.
#[test]
fn f3_the_core_dropping_a_frame_after_a_reboot_fails_the_cell() {
    assert_fails(
        MailboxFault::CoreDropsFirstAfterReboot,
        &[900000, 900001, 900002, 900003, 900004, 900006, 900008],
        |v| {
            matches!(
                v,
                Violation::CellNotReoffered { .. } | Violation::CellNeverAccepted { .. }
            )
        },
    );
}

/// F4: as F3 but never the cut frame.
#[test]
fn f4_the_core_dropping_an_uncut_frame_fails_the_cell() {
    assert_fails(
        MailboxFault::CoreDropsFirstNonCutAfterReboot,
        &[900000, 900001, 900002],
        |v| {
            matches!(
                v,
                Violation::CellNotReoffered { .. } | Violation::CellNeverAccepted { .. }
            )
        },
    );
}

/// F5: a cut reported as `Accepted` deletes a cell that was never accepted.
#[test]
fn f5_a_cut_reported_accepted_fails_the_cell() {
    assert_fails(
        MailboxFault::CutReportedAccepted,
        &[900001, 900002, 900005],
        |v| matches!(v, Violation::CellDeletedUnaccepted { .. }),
    );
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

/// F1 on the held-out seed the delta review found the old audit missed (S1B-5):
/// the frame was still acceptable after the reboot, the client never offered it
/// again, and the end audit excused it as lost at a commit.
#[test]
fn f1_is_caught_on_seed_900115_where_the_old_audit_missed_it() {
    assert_fails(MailboxFault::NeverReofferCut, &[900115], |v| {
        matches!(v, Violation::CellNotReoffered { .. })
    });
}

/// G1 (delta review, S1B-5): a frame whose offer met a cut at mutation index 2
/// or later is never offered again. On a commit longer than three mutations
/// that frame is still acceptable, so skipping it loses a message the core
/// would take. Seeds: the ones the old audit did not catch (900115, 900349,
/// 900401, 900486, 900563) and the two it did (900075, 900174).
#[test]
fn g1_skipping_a_frame_cut_at_index_two_or_later_fails_the_cell() {
    assert_fails(
        MailboxFault::NeverReofferCutLate,
        &[900075, 900115, 900174, 900349, 900401, 900486, 900563],
        |v| matches!(v, Violation::CellNotReoffered { .. }),
    );
}

/// G2 (delta review, S1B-6): the sender puts every deleted cell once more and
/// the reader's client never keeps its deleted-digest set. No reader reboot
/// separates the delete from the re-put, so no copy is excused.
#[test]
fn g2_a_client_that_never_keeps_its_deleted_set_fails_the_cell() {
    assert_fails(
        MailboxFault::ReputEveryAndForgetSet,
        &[900000, 900001, 900002, 900003, 900004],
        |v| matches!(v, Violation::CellNeverDeleted { .. }),
    );
}

/// The honest run on the seeds the planted faults above use.
#[test]
fn the_honest_run_is_clean_on_the_seeds_of_g1_g2_and_f1() {
    for seed in [
        900000u64, 900001, 900002, 900003, 900004, 900075, 900115, 900174, 900349, 900401, 900486,
        900563,
    ] {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
    }
}

/// A held frame: `cut` is the first re-offer's answer after a cut, `None` for no cut
/// on record; `Some(None)` is a cut whose frame was never offered again.
fn held(
    accepted: bool,
    cut: Option<Option<FinalOffer>>,
    reput: bool,
    rebooted_before_reput: bool,
) -> HeldFrame {
    HeldFrame {
        queue: 0,
        seq: 1,
        cell_digest: [0; 32],
        frame: Some(vec![0; 40]),
        accepted,
        cut: cut.map(|first_reoffer| CutRecord {
            index: 2,
            first_reoffer,
        }),
        reput,
        rebooted_before_reput,
    }
}

/// S1B-5 and S1B-6 changed this rule: the class of a cut frame comes from the
/// core's answer at its first re-offer, not from a mutation index, and a re-put
/// copy is excused only after a reader reboot.
#[test]
fn the_audit_rule_sorts_each_held_cell() {
    use FinalOffer::{Accepted, NoTag, Other};
    let c = |h, f| classify(&h, f);
    // An accepted frame's cell must have been deleted, unless it is a re-put
    // copy that arrived after the reader rebooted.
    assert_eq!(
        c(held(true, None, false, true), None),
        HeldClass::NeverDeleted
    );
    assert_eq!(
        c(held(true, None, true, false), None),
        HeldClass::NeverDeleted
    );
    assert_eq!(
        c(held(true, None, true, true), None),
        HeldClass::RePutResidue
    );
    // A never-accepted cell is excused only when the core said NoTag at the
    // first re-offer after the cut and says NoTag still.
    assert_eq!(
        c(held(false, Some(Some(NoTag)), false, false), Some(NoTag)),
        HeldClass::LostAtCommit
    );
    // A cut frame never offered again is a violation whatever the answer now.
    assert_eq!(
        c(held(false, Some(None), false, false), Some(NoTag)),
        HeldClass::NotReoffered
    );
    // No cut on record: no excuse.
    assert_eq!(
        c(held(false, None, false, false), Some(NoTag)),
        HeldClass::NeverAccepted
    );
    assert_eq!(
        c(held(false, Some(Some(NoTag)), false, false), Some(Other)),
        HeldClass::NeverAccepted
    );
    assert_eq!(
        c(held(false, Some(Some(NoTag)), false, false), None),
        HeldClass::NeverAccepted
    );
    // A frame the core takes at the end was skipped by the client.
    assert_eq!(
        c(held(false, Some(Some(NoTag)), false, false), Some(Accepted)),
        HeldClass::NotReoffered
    );
    assert_eq!(
        c(held(false, None, false, false), Some(Accepted)),
        HeldClass::NotReoffered
    );
}

/// S1B-6: honest conversations reach the re-put excuse (a sender that put a
/// deleted cell again, the reader rebooted since the delete) with no violation,
/// and none of them is a copy the reader had no reboot to forget.
#[test]
fn the_honest_run_reaches_the_reput_excuse_and_the_first_reoffer_rule() {
    let (mut reput, mut lost_after_first_reoffer) = (0usize, 0usize);
    for seed in 1..=50u64 {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
        reput += outcome
            .held
            .iter()
            .filter(|h| h.class == HeldClass::RePutResidue)
            .count();
        lost_after_first_reoffer += outcome
            .held
            .iter()
            .filter(|h| h.class == HeldClass::LostAtCommit)
            .count();
    }
    assert!(reput > 0, "no honest conversation re-put a cell");
    assert!(lost_after_first_reoffer > 0, "no frame lost at a commit");
}

/// S1B-13: in a seeded minority of conversations the relay reverses the cells
/// of a FETCH page (the client refuses it), serves a page without its lowest
/// cell (the core sees that cell after higher ones) and handles a PUT twice.
/// An honest client survives all three with every invariant and no violation.
#[test]
fn the_honest_run_survives_a_relay_that_reorders_pages_and_duplicates_puts() {
    let mut total = cairn_accept::RelayChaos::default();
    let mut conversations_with_chaos = 0u32;
    for seed in 1..=50u64 {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
        let c = outcome.relay_chaos;
        total.pages_reversed += c.pages_reversed;
        total.pages_held_back += c.pages_held_back;
        total.puts_duplicated += c.puts_duplicated;
        conversations_with_chaos += u32::from(c != cairn_accept::RelayChaos::default());
    }
    assert!(total.pages_reversed > 0, "{total:?}");
    assert!(total.pages_held_back > 0, "{total:?}");
    assert!(total.puts_duplicated > 0, "{total:?}");
    // A minority: not every conversation.
    assert!(
        conversations_with_chaos < 50 && conversations_with_chaos > 0,
        "{conversations_with_chaos} of 50"
    );
}

//! Review probes for plan unit S1-U1 (stages/03_verify/output/s1_build_review.md).
//! Written by the reviewer, not by the builder or the oracle session.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run_carrier, Carrier, Cell, Event};

const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

/// Finding S1B-2: an "in doubt" cell is a lost message. On seeds 1 to 40 every
/// conversation with an in-doubt cell delivered fewer messages than it sent,
/// and the shortfall matches the in-doubt count. Kept as a passing regression
/// test of that accounting: if it ever stops holding, the class has changed
/// meaning and the audit must be looked at again.
#[test]
fn review_in_doubt_cells_are_undelivered_messages() {
    let (mut doubt, mut missing) = (0u64, 0u64);
    for seed in 1..=40u64 {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        let in_doubt = outcome.held.iter().filter(|h| h.in_doubt).count() as u64;
        let sent = outcome
            .events
            .iter()
            .filter(|e| matches!(e, Event::Sent { .. }))
            .count() as u64;
        let delivered = outcome
            .events
            .iter()
            .filter(|e| matches!(e, Event::Delivered { .. }))
            .count() as u64;
        doubt += in_doubt;
        missing += sent.saturating_sub(delivered);
        if in_doubt == 0 {
            assert_eq!(sent, delivered, "seed {seed}: a loss with no in-doubt cell");
        }
    }
    assert!(doubt > 0, "no in-doubt cell on seeds 1 to 40");
    // Within one: a held frame can be a RESYNC rather than a message.
    assert!(
        missing + 1 >= doubt && missing <= doubt,
        "in doubt {doubt}, messages not delivered {missing}"
    );
}

/// Finding S1B-2: the plan's pass rule says a held cell whose frame was never
/// accepted is a violation. With the builder's in-doubt class removed from the
/// count, the honest cell fails. Ignored: it shows the gap between the plan's
/// audit and the built one; it does not pass today.
#[test]
#[ignore = "S1B-2: the honest mailbox cell holds never-accepted cells (lost messages) that the plan's audit counts as violations"]
fn review_plan_audit_no_never_accepted_cell_at_the_end() {
    for seed in 1..=40u64 {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        for held in &outcome.held {
            assert!(
                held.accepted,
                "seed {seed}: held cell {held:?} was never accepted"
            );
        }
    }
}

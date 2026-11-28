//! The acceptance cell `internet-basic` (plan unit S1-U1): the conversations of
//! the existing cells over a relay and the queue client instead of the
//! `cairn-sim` channel. Written before the carrier option, so these fail until
//! it exists. The cell's specification is "Acceptance cell `internet-basic`" in
//! `stages/02_build/loop/s1/progress.md`.
#![forbid(unsafe_code)]

use cairn_accept::{
    check, generate, run, run_carrier, run_mailbox_faulted, Carrier, Cell, Event, MailboxFault,
    Violation,
};

/// The cell of the plan: no loss, independent (the relay does not lose frames).
const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

/// How many seeds the unit tests run; the binary runs the cell's 200.
const SEEDS: u64 = 40;

#[test]
fn the_sim_carrier_is_todays_behaviour() {
    for seed in [1u64, 2, 3] {
        let scenario = generate(seed, CELL);
        let a = run(&scenario, true);
        let b = run_carrier(&scenario, true, Carrier::Sim);
        assert_eq!(a.events, b.events, "seed {seed}");
        assert_eq!(a.log, b.log, "seed {seed}");
    }
}

#[test]
fn the_mailbox_cell_has_no_violation() {
    for seed in 1..=SEEDS {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        assert_eq!(outcome.violations, vec![], "seed {seed}");
        assert!(outcome.stats.sent > 0, "seed {seed}");
        assert!(outcome.stats.delivered > 0, "seed {seed}");
    }
}

#[test]
fn the_mailbox_cell_delivers_both_probes_and_steps_the_ratchet() {
    let mut stepped = 0;
    for seed in 1..=SEEDS {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        let probes = outcome
            .events
            .iter()
            .filter(|e| matches!(e, Event::ProbeSent { .. }))
            .count();
        assert_eq!(probes, 2, "seed {seed}: one probe each way");
        stepped += u64::from(outcome.stats.steps > 0);
    }
    assert!(stepped > 0, "no conversation of the cell stepped the ratchet");
}

#[test]
fn the_mailbox_cell_is_deterministic_for_its_seed() {
    let scenario = generate(7, CELL);
    let a = run_carrier(&scenario, true, Carrier::Mailbox);
    let b = run_carrier(&scenario, true, Carrier::Mailbox);
    assert_eq!(a.events, b.events);
    assert_eq!(a.log, b.log);
    assert_eq!(a.held, b.held);
}

/// The end audit: every cell the relay still holds has a frame the core accepted.
#[test]
fn every_held_cell_at_the_end_was_accepted() {
    for seed in 1..=SEEDS {
        let outcome = run_carrier(&generate(seed, CELL), false, Carrier::Mailbox);
        for held in &outcome.held {
            assert!(
                held.accepted,
                "seed {seed}: queue {} seq {} held and never accepted",
                held.queue, held.seq
            );
        }
    }
}

#[test]
fn a_held_cell_whose_frame_was_never_accepted_is_a_violation() {
    let stream = [
        Event::MailboxHeld {
            queue: 1,
            accepted: false,
        },
        Event::MailboxHeld {
            queue: 0,
            accepted: true,
        },
    ];
    assert_eq!(
        check(&stream),
        vec![Violation::CellNeverAccepted { queue: 1 }]
    );
}

/// The delete rule seen from the relay: a cell that is gone must have had its
/// frame accepted.
#[test]
fn a_deleted_cell_whose_frame_was_never_accepted_is_a_violation() {
    let stream = [Event::MailboxGoneUnaccepted { queue: 0 }];
    assert_eq!(
        check(&stream),
        vec![Violation::CellDeletedUnaccepted { queue: 0 }]
    );
}

/// Planted fault: the client sends DELETE for a page before it offers it. It
/// bites when a power loss falls inside a receive: the frame is lost, its cell
/// is gone and it was never accepted.
#[test]
fn deleting_before_the_commit_fails_the_cell() {
    let mut failing = Vec::new();
    for seed in 1..=200u64 {
        let scenario = generate(seed, CELL);
        let honest = run_carrier(&scenario, false, Carrier::Mailbox);
        assert_eq!(honest.violations, vec![], "seed {seed} honest");
        let faulted = run_mailbox_faulted(&scenario, false, MailboxFault::DeleteBeforeCommit);
        if !faulted.violations.is_empty() {
            failing.push(seed);
        }
    }
    assert!(
        !failing.is_empty(),
        "no seed of 1..=200 is hurt by DeleteBeforeCommit"
    );
}

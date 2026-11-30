//! U11 (RED): an acceptance cell in which a sender reaches the send cap and
//! recovers. No cell today gets there (a conversation is 20 to 120 messages;
//! the cap needs about 7,650 frames).
//!
//! The seam does not exist yet. This file fails to compile on this name and
//! on nothing else:
//!
//! `cairn_accept::scenario::generate_capped(seed: u64) -> cairn_accept::Scenario`
//!
//! What that function must build: a conversation in which one side keeps
//! sending while every frame of the other side is lost, until its sends are
//! refused at the cap; then the link carries frames both ways again and the
//! conversation goes on. The generator plans no power loss. How it expresses
//! the one-way outage (a new `Step`, or a loss model) is the implementer's
//! choice. The two tests under this header call only `generate_capped` and
//! `run`. The review tests further down build their own steps.
//!
//! The cap has to be released by the conversation, not by a reboot standing
//! in for it. `stats.reboots` counts every reboot. `stats.power_losses`
//! counts only a reboot while a power loss is armed. The drain's reply to a
//! refused probe send reboots both nodes without arming a loss, so those two
//! fields differ. With no power loss planned they are equal, and both zero,
//! only when that stand-in did not run.
#![forbid(unsafe_code)]

use cairn_accept::checker::Event;
use cairn_accept::scenario::{generate_capped, Step, CAPPED_SENDS};
use cairn_accept::{generate, run, Cell, Scenario};

/// The honest cell the control compares against.
const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

/// Seeds 1 to 8. One capped run measured about one second on the test profile
/// (opt-level 2), so the eight stay inside the review's half-minute budget.
const SEEDS: [u64; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The capped cell: no violation, the cap was reached, every accepted send
/// is delivered once, and no reboot stood in for the release.
#[test]
fn a_capped_sender_recovers_without_a_stand_in_reboot() {
    for seed in SEEDS {
        let outcome = run(&cairn_accept::scenario::generate_capped(seed), false);
        assert!(
            outcome.violations.is_empty(),
            "seed {seed}: {:?}",
            outcome.violations
        );
        assert!(
            outcome.stats.capped > 0,
            "seed {seed}: the cap was never reached"
        );
        assert_eq!(
            outcome.stats.delivered, outcome.stats.sent,
            "seed {seed}: sent {} delivered {}",
            outcome.stats.sent, outcome.stats.delivered
        );
        assert_eq!(
            outcome.stats.power_losses, 0,
            "seed {seed}: generate_capped plans no power loss"
        );
        assert_eq!(
            outcome.stats.reboots, outcome.stats.power_losses,
            "seed {seed}: reboots {} are not the planned power losses {}",
            outcome.stats.reboots, outcome.stats.power_losses
        );
    }
}

/// The same seeds on today's generator: the cell does not reach the cap.
#[test]
fn today_cell_does_not_reach_the_cap() {
    for seed in SEEDS {
        let outcome = run(&generate(seed, CELL), false);
        assert_eq!(outcome.stats.capped, 0, "seed {seed}");
    }
}

/// Loss and duplicate rate of [`generate_capped`], with no steps yet.
fn capped_carrier(seed: u64) -> Scenario {
    let mut scenario = generate_capped(seed);
    scenario.steps.clear();
    scenario
}

/// R reaches the cap the same way I does: `Outage { lost_from: 0 }` while R
/// sends [`CAPPED_SENDS`] messages, then a short two-way tail. No reboot, the
/// cap is reached, and every accepted body is delivered.
#[test]
fn the_capped_role_can_be_r() {
    let mut scenario = capped_carrier(3);
    for n in 0..6 {
        scenario.steps.push(Step::Send {
            side: (n % 2) as u8,
            len: 16,
        });
    }
    scenario.steps.push(Step::Outage { lost_from: 0 });
    for _ in 0..CAPPED_SENDS {
        scenario.steps.push(Step::Send { side: 1, len: 16 });
    }
    for n in 0..12 {
        scenario.steps.push(Step::Send {
            side: (n % 2) as u8,
            len: 16,
        });
    }
    let outcome = run(&scenario, false);
    assert!(outcome.violations.is_empty(), "{:?}", outcome.violations);
    assert_eq!(outcome.stats.capped, 149, "capped {}", outcome.stats.capped);
    assert_eq!(
        outcome.stats.delivered, outcome.stats.sent,
        "sent {} delivered {}",
        outcome.stats.sent, outcome.stats.delivered
    );
    assert_eq!(outcome.stats.power_losses, 0);
    assert_eq!(outcome.stats.reboots, 0);
    assert_eq!(outcome.stats.drain_rounds, 1);
    assert_eq!(outcome.stats.probe_wait_ms, 1_000);
    let mut accepted = std::collections::HashSet::new();
    let mut delivered = std::collections::HashSet::new();
    for event in &outcome.events {
        match event {
            Event::Sent { from, body } | Event::ProbeSent { from, body } => {
                accepted.insert((*from, body.clone()));
            }
            Event::Delivered { to, body } => {
                delivered.insert((1 - (to & 1), body.clone()));
            }
            _ => {}
        }
    }
    assert!(
        accepted.is_subset(&delivered),
        "an accepted body was never delivered"
    );
}

/// An outage followed by too few sends to reach the cap. The driver ends it
/// when the steps run out, and the drain then carries both ways.
#[test]
fn an_outage_ends_with_the_steps_when_the_cap_is_never_reached() {
    let mut scenario = capped_carrier(11);
    scenario.duplicate_ppm = 0;
    scenario.steps = vec![
        Step::Send { side: 0, len: 16 },
        Step::Send { side: 1, len: 16 },
        Step::Outage { lost_from: 1 },
        Step::Send { side: 0, len: 16 },
        Step::Send { side: 0, len: 16 },
    ];
    let outcome = run(&scenario, false);
    assert!(outcome.violations.is_empty(), "{:?}", outcome.violations);
    assert_eq!(outcome.stats.capped, 0);
    assert_eq!(outcome.stats.delivered, outcome.stats.sent);
    assert_eq!(outcome.stats.reboots, 0);
    assert_eq!(outcome.stats.power_losses, 0);
    assert_eq!(outcome.stats.probe_wait_ms, 1_000);
}

/// R's send while its frames are dropped is accepted by R and never arrives.
/// The checker does not report it: a lost user message is not a violation
/// class. I's sends in the same outage are delivered.
#[test]
fn a_send_from_the_silenced_side_is_accepted_and_never_delivered() {
    let mut scenario = capped_carrier(12);
    scenario.duplicate_ppm = 0;
    scenario.steps = vec![
        Step::Send { side: 0, len: 16 },
        Step::Send { side: 1, len: 16 },
        Step::Outage { lost_from: 1 },
        Step::Send { side: 0, len: 16 },
        Step::Send { side: 1, len: 16 },
        Step::Send { side: 0, len: 16 },
    ];
    let outcome = run(&scenario, false);
    assert!(outcome.violations.is_empty(), "{:?}", outcome.violations);
    assert_eq!(outcome.stats.capped, 0);
    assert_eq!(outcome.stats.sent, outcome.stats.delivered + 1);
    let silenced = outcome
        .events
        .iter()
        .find_map(|event| match event {
            Event::Sent { from: 1, body } if body.starts_with(b"R#0001") => Some(body.clone()),
            _ => None,
        })
        .expect("R's send during the outage was accepted");
    assert!(outcome
        .events
        .iter()
        .all(|event| { !matches!(event, Event::Delivered { body, .. } if body == &silenced) }));
}

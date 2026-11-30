//! U11, review of `Stats::arrived_unread`: what `u11_arrived_unread.rs` leaves
//! unpinned. No existing test is edited.
#![forbid(unsafe_code)]

use cairn_accept::scenario::Step;
use cairn_accept::{
    generate, generate_capped, generate_lost_boot_resync, run, run_strict, Cell, Event, Scenario,
    Violation,
};

fn cell(loss_pct: u32, bursty: bool) -> Cell {
    Cell { loss_pct, bursty }
}

/// No channel loss, no duplicates, no power loss, with these steps.
fn lossless(seed: u64, steps: Vec<Step>) -> Scenario {
    let mut scenario = generate_capped(seed);
    scenario.duplicate_ppm = 0;
    scenario.steps = steps;
    scenario
}

fn send(side: u8) -> Step {
    Step::Send { side, len: 16 }
}

fn unread_violations(violations: &[Violation]) -> Vec<(u8, usize)> {
    violations
        .iter()
        .filter_map(|violation| match violation {
            Violation::ArrivedUnread { from, count } => Some((*from, *count)),
            _ => None,
        })
        .collect()
}

fn text(body: &[u8]) -> String {
    String::from_utf8_lossy(body)
        .trim_end_matches('~')
        .trim_end()
        .to_string()
}

/// Pins the figures on the status page, one conversation at a time: the four
/// conversations at 40% bursty loss (165 in all), the two at 20% bursty (25)
/// and the one at 20% independent.
#[test]
fn the_published_figures_per_seed() {
    let cases = [
        (4011, cell(40, true), 65),
        (4016, cell(40, true), 29),
        (4020, cell(40, true), 57),
        (4021, cell(40, true), 14),
        (2018, cell(20, true), 9),
        (2027, cell(20, true), 16),
        (1045, cell(20, false), 1),
    ];
    for (seed, cell, want) in cases {
        let outcome = run(&generate(seed, cell), false);
        assert_eq!(outcome.stats.arrived_unread, want, "seed {seed}");
        assert_eq!(outcome.violations, vec![], "seed {seed}");
    }
}

/// Pins what the one message of seed 1045 is, as traced. It is not a lost
/// boot RESYNC: R's second boot RESYNC (block 2) and the message R#0003 are in
/// flight together, the message is handed to I first and is not opened, I
/// opens the RESYNC next, and R's next message is delivered.
#[test]
fn seed_1045_is_a_message_that_overtook_its_boot_resync() {
    let outcome = run(&generate(1045, cell(20, false)), false);
    let events = &outcome.events;
    let at = events
        .iter()
        .position(|e| matches!(e, Event::Sent { from: 1, body } if text(body) == "R#0003"))
        .expect("R#0003 accepted");
    assert!(
        events[..at].iter().rev().any(|e| matches!(
            e,
            Event::ResyncSealed {
                node: 1,
                block: 2,
                ..
            }
        )),
        "R sealed the RESYNC for block 2 before the message"
    );
    // I's calls after the send: the first opens nothing, the second the RESYNC.
    let calls: Vec<Option<bool>> = events[at..]
        .split(|e| matches!(e, Event::Call { .. }))
        .skip(1)
        .take(2)
        .map(|inside| {
            inside.iter().find_map(|e| match e {
                Event::Opened {
                    node: 0, resync, ..
                } => Some(*resync),
                _ => None,
            })
        })
        .collect();
    assert_eq!(calls, vec![None, Some(true)]);
    let delivered = |name: &str| {
        events
            .iter()
            .any(|e| matches!(e, Event::Delivered { to: 0, body } if text(body) == name))
    };
    assert!(!delivered("R#0003"));
    assert!(delivered("R#0004"), "the direction is not dead");
}

/// A message whose frame meets a power cut in its receipt is lost and is not
/// counted (the exclusion). Without it this conversation would count one.
#[test]
fn a_message_cut_at_its_receipt_is_not_counted() {
    let scenario = lossless(
        31,
        vec![
            send(0),
            send(1),
            Step::PowerLoss {
                side: 1,
                after: 0,
                torn: false,
            },
            send(0),
            send(0),
        ],
    );
    let outcome = run(&scenario, false);
    assert_eq!(outcome.stats.power_losses, 1, "premise: the cut struck");
    assert_eq!(
        outcome.stats.delivered + 1,
        outcome.stats.sent,
        "premise: one accepted message was lost"
    );
    assert_eq!(outcome.stats.arrived_unread, 0);
    assert_eq!(
        unread_violations(&run_strict(&scenario, false).violations),
        vec![]
    );
}

/// Every frame handed over twice: a delivered message's duplicate, which the
/// peer cannot open again, is not counted.
#[test]
fn duplicates_of_delivered_messages_are_not_counted() {
    let mut scenario = lossless(32, (0..40).map(|m| send(m % 2)).collect());
    scenario.duplicate_ppm = 1_000_000;
    let outcome = run(&scenario, false);
    assert_eq!(outcome.stats.delivered, outcome.stats.sent, "premise");
    assert_eq!(outcome.stats.arrived_unread, 0);
}

/// Both directions lose a boot RESYNC: `run_strict` gives side 0 first, then
/// side 1, and the two counts add up to the stats field.
#[test]
fn run_strict_orders_side_zero_first() {
    let mut steps = vec![send(0), send(1), send(0), send(1)];
    for side in [1u8, 0] {
        steps.push(Step::Reboot {
            side,
            lose_boot_resync: false,
        });
        steps.push(Step::Reboot {
            side,
            lose_boot_resync: true,
        });
        steps.extend((0..6).map(|_| send(side)));
    }
    let outcome = run_strict(&lossless(33, steps), false);
    let got = unread_violations(&outcome.violations);
    assert_eq!(
        got.iter().map(|v| v.0).collect::<Vec<_>>(),
        vec![0, 1],
        "{got:?}"
    );
    assert_eq!(got[0].1 + got[1].1, outcome.stats.arrived_unread);
}

/// `run_strict` is `run` with the `ArrivedUnread` entries appended: the same
/// events, log, stats, held cells and other violations.
#[test]
fn run_strict_changes_nothing_else() {
    let seeds = (4000..4020).chain([4021]);
    for seed in seeds {
        let scenario = generate(seed, cell(40, true));
        let plain = run(&scenario, true);
        let strict = run_strict(&scenario, true);
        assert_eq!(plain.events, strict.events, "seed {seed}");
        assert_eq!(plain.log, strict.log, "seed {seed}");
        assert_eq!(plain.stats, strict.stats, "seed {seed}");
        assert_eq!(plain.held, strict.held, "seed {seed}");
        assert!(
            strict.violations.starts_with(&plain.violations),
            "seed {seed}"
        );
        assert!(
            strict.violations[plain.violations.len()..]
                .iter()
                .all(|v| matches!(v, Violation::ArrivedUnread { .. })),
            "seed {seed}"
        );
    }
}

/// The planted loss drops exactly one RESYNC, before the drain, and no
/// conversation of the gate's generator drops one.
#[test]
fn only_the_planted_scenario_loses_a_resync() {
    let lost = |log: &[String]| {
        log.iter()
            .enumerate()
            .filter(|(_, line)| line.contains("boot RESYNC is lost"))
            .map(|(at, _)| at)
            .collect::<Vec<_>>()
    };
    for seed in [1u64, 2, 3] {
        let outcome = run(&generate_lost_boot_resync(seed), true);
        let drain = outcome
            .log
            .iter()
            .position(|line| line.starts_with("-- drain"))
            .expect("a drain");
        let at = lost(&outcome.log);
        assert_eq!(at.len(), 1, "seed {seed}");
        assert!(at[0] < drain, "seed {seed}");
    }
    for seed in 4000..4010u64 {
        let outcome = run(&generate(seed, cell(40, true)), true);
        assert!(lost(&outcome.log).is_empty(), "seed {seed}");
    }
}

/// `Step::Reboot` is a power cycle with no armed fault and "does not count in
/// `Stats::power_losses`" (`scenario.rs`). Here a fault is armed far in the
/// future and has not struck when the step runs.
#[test]
fn a_step_reboot_is_not_a_power_loss_while_a_fault_is_armed() {
    let scenario = lossless(
        34,
        vec![
            send(0),
            send(1),
            Step::PowerLoss {
                side: 1,
                after: 10_000,
                torn: false,
            },
            Step::Reboot {
                side: 1,
                lose_boot_resync: false,
            },
            send(0),
        ],
    );
    let outcome = run(&scenario, false);
    assert_eq!(outcome.stats.reboots, 1, "premise: only the step rebooted");
    assert_eq!(outcome.stats.power_losses, 0);
}

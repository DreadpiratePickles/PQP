//! U11 drain: a conversation finishes without a reboot standing in for a
//! refused probe send.
//!
//! Seeds 3110, 4199 and 1007 reboot only for an injected power loss.
//! 3110 and 4199 also heal in 2 drain rounds: the armed reboot happens
//! after the lossless channels are installed, so its boot RESYNC is kept.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run, Cell, Outcome};

/// Loss 40, independent. The drain's first reboot loses I's boot RESYNC.
const INDEPENDENT_40: Cell = Cell {
    loss_pct: 40,
    bursty: false,
};

/// Loss 40, bursty. 4199 is the same shape as 3110; 1007 lost its boot
/// RESYNC in the lossy part, so it still takes the full drain.
const BURSTY_40: Cell = Cell {
    loss_pct: 40,
    bursty: true,
};

fn run_seed(seed: u64, cell: Cell) -> Outcome {
    run(&generate(seed, cell), false)
}

/// No violation, every reboot is an injected power loss, and 3110 and 4199
/// heal in the drain rounds.
#[test]
fn every_reboot_is_an_injected_power_loss() {
    let runs = [
        (3110, INDEPENDENT_40, true),
        (4199, BURSTY_40, true),
        (1007, BURSTY_40, false),
    ];
    let mut failures = Vec::new();
    for (seed, cell, heals_in_drain) in runs {
        let outcome = run_seed(seed, cell);
        if !outcome.violations.is_empty() {
            failures.push(format!("seed {seed}: violations {:?}", outcome.violations));
        }
        if outcome.stats.reboots != outcome.stats.power_losses {
            failures.push(format!(
                "seed {seed}: reboots {} power_losses {}",
                outcome.stats.reboots, outcome.stats.power_losses
            ));
        }
        if heals_in_drain && outcome.stats.drain_rounds != 2 {
            failures.push(format!(
                "seed {seed}: drain_rounds {} (the lossless channels heal it in 2)",
                outcome.stats.drain_rounds
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The same three seeds still end with no violation. The probes get out
/// because the boot RESYNC is kept (3110 and 4199) or the probe phase waits
/// (1007), not because a refused send reboots the nodes.
#[test]
fn the_three_seeds_end_with_no_violation() {
    for (seed, cell) in [(3110, INDEPENDENT_40), (4199, BURSTY_40), (1007, BURSTY_40)] {
        let outcome = run_seed(seed, cell);
        assert!(
            outcome.violations.is_empty(),
            "seed {seed}: {:?}",
            outcome.violations
        );
    }
}

/// The four lossy smoke cells (`accept-smoke`: 200 seeds from bases 1000,
/// 2000, 3000 and 4000). The first 40 of each: every reboot is an injected
/// power loss. A review run of all 200 of each cell was the same.
#[test]
fn lossy_smoke_cells_reboot_only_on_power_loss() {
    let cells = [
        (
            Cell {
                loss_pct: 20,
                bursty: false,
            },
            1000u64,
        ),
        (
            Cell {
                loss_pct: 20,
                bursty: true,
            },
            2000,
        ),
        (
            Cell {
                loss_pct: 40,
                bursty: false,
            },
            3000,
        ),
        (
            Cell {
                loss_pct: 40,
                bursty: true,
            },
            4000,
        ),
    ];
    let mut failures = Vec::new();
    for (cell, base) in cells {
        for seed in base..base + 40 {
            let outcome = run_seed(seed, cell);
            if outcome.stats.reboots != outcome.stats.power_losses {
                failures.push(format!(
                    "seed {seed} {cell:?}: reboots {} power_losses {}",
                    outcome.stats.reboots, outcome.stats.power_losses
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Seeds 1005047 (loss 20, independent) and 3002023 (loss 40, independent)
/// were the two conversations in violation in a run of 10,000 fresh
/// conversations per cell on the harness before the drain fix, from base
/// seeds 1000000 and 3000000. Both were `ProbeNotDelivered { from: 1 }`;
/// with the fix the drain heals them in a few rounds.
#[test]
fn open_gate_stalls_heal_in_a_few_drain_rounds() {
    let runs = [
        (
            1005047u64,
            Cell {
                loss_pct: 20,
                bursty: false,
            },
            2u64,
        ),
        (
            3002023,
            Cell {
                loss_pct: 40,
                bursty: false,
            },
            3,
        ),
    ];
    let mut failures = Vec::new();
    for (seed, cell, rounds_at_most) in runs {
        let outcome = run_seed(seed, cell);
        if !outcome.violations.is_empty() {
            failures.push(format!("seed {seed}: violations {:?}", outcome.violations));
        }
        if outcome.stats.delivered != outcome.stats.sent {
            failures.push(format!(
                "seed {seed}: delivered {} sent {}",
                outcome.stats.delivered, outcome.stats.sent
            ));
        }
        if outcome.stats.reboots != outcome.stats.power_losses {
            failures.push(format!(
                "seed {seed}: reboots {} power_losses {}",
                outcome.stats.reboots, outcome.stats.power_losses
            ));
        }
        if outcome.stats.drain_rounds > rounds_at_most {
            failures.push(format!(
                "seed {seed}: drain_rounds {} above {rounds_at_most}",
                outcome.stats.drain_rounds
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

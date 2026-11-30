//! U11 drain: a conversation finishes without a reboot standing in for a
//! refused probe send.
//!
//! On the committed harness the probe phase reboots both nodes every third
//! round when a send is refused. That reboot is not an injected power loss,
//! so `stats.reboots` is greater than `stats.power_losses`. Seeds 3110 and
//! 4199 also run all 128 drain rounds, because the drain reboots any armed
//! node before it installs the lossless channels and the boot RESYNC is lost.
//! Both become equalities once the drain is fixed: every reboot is an
//! injected power loss, and those two seeds heal in 2 drain rounds.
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
/// heal in the drain rounds. Fails on the committed harness.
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

/// The same three seeds deliver on the committed harness. The crutch is what
/// gets the probes out; this test stays green until that is removed, and the
/// test above is what goes red.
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

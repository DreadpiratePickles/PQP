//! U11 drain: the run reports how long the probe phase waited.
//!
//! `Stats.probe_wait_ms` does not exist yet. This file fails to compile on
//! that field and on nothing else. The field is the node time from the start
//! of the drain's probe phase until both probes were sent, and the bound
//! when a probe was never sent.
//!
//! The public harness cannot build a conversation whose probe stays unsent
//! for that whole bound (see the card report). This file does not add a seam
//! for that case.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run, Cell, Outcome};

/// One minute of node time. Seeds the order fix heals wait no longer than this.
const QUICK_MS: u64 = 60_000;

/// The probe phase's bound: 45 minutes of node time.
const BOUND_MS: u64 = 45 * 60_000;

fn run_seed(seed: u64, cell: Cell) -> Outcome {
    run(&generate(seed, cell), false)
}

fn probe_wait(outcome: &Outcome) -> u64 {
    outcome.stats.probe_wait_ms
}

/// 3110 and 4199 send both probes within a minute. 1007, whose boot RESYNC
/// was lost in the lossy part, waits past a minute and finishes inside the
/// bound, with no violation. The measured wait was 1,760 s; the range is
/// what is pinned.
#[test]
fn probe_phase_wait_is_inside_its_bound() {
    for (seed, bursty) in [(3110, false), (4199, true)] {
        let outcome = run_seed(
            seed,
            Cell {
                loss_pct: 40,
                bursty,
            },
        );
        let wait = probe_wait(&outcome);
        assert!(
            outcome.violations.is_empty(),
            "seed {seed}: {:?}",
            outcome.violations
        );
        assert!(
            wait <= QUICK_MS,
            "seed {seed}: probe_wait_ms {wait} is past {QUICK_MS}"
        );
    }
    let outcome = run_seed(
        1007,
        Cell {
            loss_pct: 40,
            bursty: true,
        },
    );
    let wait = probe_wait(&outcome);
    assert!(
        outcome.violations.is_empty(),
        "seed 1007: {:?}",
        outcome.violations
    );
    assert!(
        QUICK_MS < wait && wait <= BOUND_MS,
        "seed 1007: probe_wait_ms {wait} is not inside ({QUICK_MS}, {BOUND_MS}]"
    );
}

//! Smoke runs of the driver, and the failing cases `accept` found.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run, Cell};

fn smoke(cell: Cell, base: u64, n: u64) {
    for seed in base..base + n {
        let outcome = run(&generate(seed, cell), false);
        assert!(
            outcome.violations.is_empty(),
            "seed {seed} {cell:?}: {:?}",
            outcome.violations
        );
        assert!(outcome.stats.sent > 0);
    }
}

#[test]
fn twenty_conversations_without_loss_are_clean() {
    smoke(
        Cell {
            loss_pct: 0,
            bursty: false,
        },
        1,
        20,
    );
}

/// Seeds 1..=20 of this cell; `accept` over seeds 1..=50 was also clean. The
/// failures that other seeds show are the ignored tests below.
#[test]
fn twenty_conversations_at_20_percent_loss_are_clean() {
    smoke(
        Cell {
            loss_pct: 20,
            bursty: false,
        },
        1,
        20,
    );
}

#[test]
fn a_conversation_is_deterministic_for_its_seed() {
    let cell = Cell {
        loss_pct: 20,
        bursty: true,
    };
    let a = run(&generate(42, cell), true);
    let b = run(&generate(42, cell), true);
    assert_eq!(a.events, b.events);
    assert_eq!(a.log, b.log);
}

fn must_be_clean(seed: u64, loss_pct: u32, bursty: bool) {
    let outcome = run(&generate(seed, Cell { loss_pct, bursty }), false);
    assert!(outcome.violations.is_empty(), "{:?}", outcome.violations);
}

// Finding (see the report of 2026-11-22): after a power loss the rebooted
// node's boot RESYNC can be lost; its frames in the new block then match no
// tag at the peer, nothing in the node recovers the direction while the peer
// keeps sending, and a lossless drain does not heal it. The probe from R is
// never delivered although both sessions are Paired and nothing is capped.
#[test]
#[ignore = "real finding: R to I direction stays dead after a lost boot RESYNC"]
fn probe_not_delivered_seed_5048_loss20_independent() {
    must_be_clean(5048, 20, false);
}

#[test]
#[ignore = "real finding: see probe_not_delivered_seed_5048_loss20_independent"]
fn probe_not_delivered_seed_5000_loss20_bursty() {
    must_be_clean(5000, 20, true);
}

#[test]
#[ignore = "real finding: see probe_not_delivered_seed_5048_loss20_independent"]
fn probe_not_delivered_seed_5201_loss40_independent() {
    must_be_clean(5201, 40, false);
}

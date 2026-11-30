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
//! choice. The tests below call only `generate_capped` and `run`.
//!
//! The cap has to be released by the conversation, not by a reboot standing
//! in for it. `stats.reboots` counts every reboot. `stats.power_losses`
//! counts only a reboot while a power loss is armed. The drain's reply to a
//! refused probe send reboots both nodes without arming a loss, so those two
//! fields differ. With no power loss planned they are equal, and both zero,
//! only when that stand-in did not run.
#![forbid(unsafe_code)]

use cairn_accept::{generate, run, Cell};

/// The honest cell the control compares against.
const CELL: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

/// Three seeds. A stand-in of 256 one-sided sends on this harness took 59 ms
/// (opt-level 2), so three runs of about 7,650 frames stay under two minutes
/// once `generate_capped` exists.
const SEEDS: [u64; 3] = [1, 2, 3];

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

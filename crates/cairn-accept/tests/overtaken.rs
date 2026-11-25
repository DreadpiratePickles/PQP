//! The class `OvertakenResync` (ruling of 2026-11-25, M7-F1, item 6): given to
//! the pinned seed, and not given when any one of its three conditions fails.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use cairn_accept::{
    classify, classify_run, generate, overtaken, run, run_with, Cell, Class, Drain, DrainFault,
    Event, Limits, NotOvertaken, Outcome, Scenario, Seal, Trace, Violation,
};

const SEED: u64 = 4008;

fn scenario(seed: u64) -> Scenario {
    let cell = Cell {
        loss_pct: 40,
        bursty: true,
    };
    generate(seed, cell)
}

fn failed() -> Outcome {
    let outcome = run(&scenario(SEED), false);
    assert_eq!(
        outcome.violations,
        vec![Violation::ProbeNotDelivered { from: 0 }]
    );
    outcome
}

fn in_order() -> Drain {
    Drain {
        in_order: true,
        fault: None,
    }
}

fn faulty(in_order: bool, fault: DrainFault) -> Drain {
    Drain {
        in_order,
        fault: Some(fault),
    }
}

fn is_overtaken(class: &Class) -> bool {
    matches!(class, Class::OvertakenResync(_))
}

// ---- the pinned seed -------------------------------------------------------

/// Replaces `probe_not_delivered_seed_4008_loss40_bursty` of `smoke.rs` (an
/// ignored test that asked for a clean run): R's RESYNCs of blocks 3 to 6 all
/// arrive after a message of their block, as the M7 review found.
#[test]
fn seed_4008_is_overtaken_resync() {
    let resync = |block| Seal {
        node: 1,
        epoch: 0,
        block,
        resync: true,
    };
    assert_eq!(
        classify_run(&scenario(SEED), &failed()),
        Class::OvertakenResync((3..=6).map(resync).collect())
    );
}

/// The strict outcome of the seed: the checker still reports it.
#[test]
fn seed_4008_is_a_violation_under_strict() {
    let (status, out) = accept(&["--strict"]);
    assert_eq!(status, Some(1), "{out}");
    assert!(
        out.contains(
            "VIOLATION seed 4008 cell loss=40 bursty=true: [ProbeNotDelivered { from: 0 }]"
        ),
        "{out}"
    );
    assert!(out.contains("1 conversations with violations, 0 overtaken"));
}

#[test]
fn a_clean_conversation_is_clean() {
    let outcome = run(&scenario(4007), false);
    assert_eq!(classify_run(&scenario(4007), &outcome), Class::Clean);
}

// ---- (a) only ProbeNotDelivered -------------------------------------------

#[test]
fn another_violation_beside_the_lost_probe_is_a_violation() {
    let others = [
        Violation::DeliverBeforeCommit { to: 0 },
        Violation::ProbeUnsent { from: 1 },
        Violation::SessionHalted { node: 0 },
        Violation::NeverStepped { epoch: 0 },
        Violation::Livelock,
        Violation::EpochWentBack { node: 1 },
        Violation::Oversize(1),
        Violation::UncheckedSend,
        Violation::BootFailed { node: 1 },
    ];
    for other in others {
        for at in [0, 1] {
            let mut outcome = failed();
            outcome.violations.insert(at, other.clone());
            assert_eq!(
                classify_run(&scenario(SEED), &outcome),
                Class::Violation(NotOvertaken::OtherViolation),
                "{other:?}"
            );
        }
    }
}

// ---- (b) a RESYNC was overtaken -------------------------------------------

/// R's RESYNCs are dropped in the drain: the same probe is lost, (a) and (c)
/// hold, and no RESYNC arrived, so none was overtaken.
#[test]
fn a_lost_probe_without_an_overtaken_resync_is_a_violation() {
    let outcome = run_with(
        &scenario(SEED),
        false,
        faulty(false, DrainFault::DropResyncsFrom(1)),
    );
    assert_eq!(
        outcome.violations,
        vec![Violation::ProbeNotDelivered { from: 0 }]
    );
    let rerun = run_with(&scenario(SEED), false, in_order());
    assert_eq!(rerun.violations, vec![]);
    assert_eq!(rerun.before_drain, outcome.before_drain);
    assert_eq!(
        classify(&outcome, || rerun),
        Class::Violation(NotOvertaken::NoOvertakenResync { probe_from: 0 })
    );
}

/// A direction that is silently dead in the drain stays a violation, on the
/// pinned seed and on a clean one, whether or not the rerun has the fault.
#[test]
fn a_dead_direction_is_a_violation() {
    for seed in [SEED, 4007] {
        for from in [0, 1] {
            let fault = DrainFault::DropFrom(from);
            let outcome = run_with(&scenario(seed), false, faulty(false, fault));
            assert!(!outcome.violations.is_empty());
            for drain in [in_order(), faulty(true, fault)] {
                let rerun = run_with(&scenario(seed), false, drain);
                let class = classify(&outcome, || rerun);
                assert!(
                    matches!(class, Class::Violation(_)),
                    "seed {seed} from {from}: {class:?}"
                );
            }
        }
    }
}

const D: u8 = 1;
const S: u8 = 0;

fn seal(node: u8, resync: bool, epoch: u32, block: u32) -> Seal {
    Seal {
        node,
        epoch,
        block,
        resync,
    }
}

fn sealed(seal: Seal, id: u8) -> Trace {
    Trace::Sealed {
        seal,
        digest: [id; 32],
    }
}

fn arrived(to: u8, id: u8, opened: bool) -> Trace {
    Trace::Arrived {
        to,
        digest: [id; 32],
        opened,
    }
}

/// D's RESYNC of block 3 (frame 1) arrives after D's message of block 3
/// (frame 2); S's message (frame 3) reaches D and is not opened.
fn trace() -> Vec<Trace> {
    vec![
        Trace::DrainStart,
        sealed(seal(D, true, 0, 3), 1),
        sealed(seal(D, false, 0, 3), 2),
        arrived(S, 2, true),
        arrived(S, 1, false),
        sealed(seal(S, false, 0, 9), 3),
        arrived(D, 3, false),
    ]
}

fn found(trace: &[Trace]) -> Vec<Seal> {
    overtaken(trace, S)
}

#[test]
fn a_resync_behind_a_message_of_its_block_or_later_is_overtaken() {
    assert_eq!(found(&trace()), vec![seal(D, true, 0, 3)]);
    let mut later = trace();
    later[2] = sealed(seal(D, false, 0, 4), 2);
    assert_eq!(found(&later), vec![seal(D, true, 0, 3)]);
}

#[test]
fn a_resync_that_was_not_overtaken_is_not_counted() {
    let cases: Vec<(&str, usize, Trace)> = vec![
        ("an earlier block", 2, sealed(seal(D, false, 0, 2), 2)),
        ("another chain", 2, sealed(seal(D, false, 1, 3), 2)),
        ("another RESYNC", 2, sealed(seal(D, true, 0, 3), 2)),
        (
            "the other side's message",
            2,
            sealed(seal(S, false, 0, 3), 2),
        ),
        ("message not accepted", 3, arrived(S, 2, false)),
        ("message came back to D", 3, arrived(D, 2, true)),
        ("RESYNC opened", 4, arrived(S, 1, true)),
        ("RESYNC never arrived", 4, arrived(S, 7, false)),
        ("RESYNC came back to D", 4, arrived(D, 1, false)),
        ("a RESYNC of S", 1, sealed(seal(S, true, 0, 3), 1)),
        ("S's message never reached D", 6, arrived(S, 3, false)),
        ("D heard S", 6, arrived(D, 3, true)),
    ];
    for (what, at, item) in cases {
        let mut changed = trace();
        changed[at] = item;
        assert_eq!(found(&changed), vec![], "{what}");
    }
    let mut first = trace();
    first.swap(3, 4);
    assert_eq!(found(&first), vec![], "RESYNC first");
    let mut older = trace();
    older.swap(1, 2);
    assert_eq!(found(&older), vec![], "message sealed before the RESYNC");
    let mut again = trace();
    again.push(arrived(S, 1, true));
    assert_eq!(found(&again), vec![], "a later copy opened");
    let mut before = trace();
    before.insert(0, arrived(S, 1, true));
    assert_eq!(found(&before), vec![], "an earlier copy opened");
    let mut lossy = trace();
    lossy.swap(0, 1);
    assert_eq!(found(&lossy), vec![], "RESYNC sealed before the drain");
    assert_eq!(found(&trace()[1..]), vec![], "no drain");
    assert_eq!(overtaken(&trace(), D), vec![], "the other probe");
}

/// With both probes lost, both directions must show an overtaken RESYNC.
#[test]
fn every_lost_probe_needs_its_own_overtaken_resync() {
    let mut outcome = failed();
    outcome
        .violations
        .push(Violation::ProbeNotDelivered { from: 1 });
    assert_eq!(
        classify_run(&scenario(SEED), &outcome),
        Class::Violation(NotOvertaken::NoOvertakenResync { probe_from: 1 })
    );
}

// ---- (c) the same run, its drain in order, is clean -------------------------

#[test]
fn a_rerun_that_fails_in_order_too_is_a_violation() {
    // R's direction is dead in the rerun's drain only: the prefix is the same.
    let rerun = run_with(
        &scenario(SEED),
        false,
        faulty(true, DrainFault::DropResyncsFrom(1)),
    );
    assert!(!rerun.violations.is_empty());
    let violations = rerun.violations.clone();
    let outcome = failed();
    assert_eq!(rerun.before_drain, outcome.before_drain);
    assert_eq!(
        classify(&outcome, || rerun),
        Class::Violation(NotOvertaken::InOrderFails(violations))
    );
    // The same run again, reordered, fails as it did.
    assert!(!is_overtaken(&classify(&outcome, failed)));
}

#[test]
fn a_rerun_with_another_prefix_is_a_violation() {
    let differs = Class::Violation(NotOvertaken::PrefixDiffers);
    // Another seed, clean.
    let other = run_with(&scenario(4007), false, in_order());
    assert_eq!(other.violations, vec![]);
    assert_eq!(classify(&failed(), || other), differs);
    // The same seed without its last step, clean.
    let mut shorter = scenario(SEED);
    shorter.steps.pop();
    let other = run_with(&shorter, false, in_order());
    assert_eq!(other.violations, vec![]);
    assert_eq!(classify(&failed(), || other), differs);
    // No prefix on either side proves nothing.
    let mut outcome = failed();
    outcome.before_drain = None;
    let mut rerun = run_with(&scenario(SEED), false, in_order());
    assert_eq!(rerun.violations, vec![]);
    rerun.before_drain = None;
    assert_eq!(classify(&outcome, || rerun), differs);
}

/// The digest is of the run up to the drain: the drain's order does not change
/// it, and anything before the drain does.
#[test]
fn the_prefix_digest_covers_the_run_up_to_the_drain() {
    let digest = |scenario: &Scenario, drain| {
        let outcome = run_with(scenario, false, drain);
        let at = outcome.trace.iter().position(|t| *t == Trace::DrainStart);
        assert!(outcome.before_drain.is_some());
        (outcome.before_drain, outcome.trace[..at.unwrap()].to_vec())
    };
    let base = digest(&scenario(SEED), Drain::default());
    assert_eq!(digest(&scenario(SEED), in_order()), base);
    let mut seeds = BTreeSet::new();
    for seed in 4000..4010 {
        let here = digest(&scenario(seed), Drain::default()).0;
        assert_eq!(here, digest(&scenario(seed), in_order()).0);
        assert!(seeds.insert(here));
    }
    // One byte more in one body, and the channel's losses alone.
    let mut longer = scenario(SEED);
    let step = longer.steps.iter_mut().find_map(|step| match step {
        cairn_accept::Step::Send { len, .. } => Some(len),
        cairn_accept::Step::PowerLoss { .. } => None,
    });
    *step.unwrap() += 1;
    assert_ne!(digest(&longer, Drain::default()).0, base.0);
    let mut quieter = scenario(SEED);
    quieter.duplicate_ppm = 0;
    assert_ne!(digest(&quieter, Drain::default()).0, base.0);
}

/// The class is given after the run: the events, the violations and the drain
/// of the judged run are those of `run`, and the drain it fails is the full
/// 128 rounds.
#[test]
fn the_judged_run_is_unchanged() {
    let outcome = failed();
    assert_eq!(outcome.violations, cairn_accept::check(&outcome.events));
    assert_eq!(outcome.stats.drain_rounds, 128);
    assert!(outcome.events.contains(&Event::DrainEnd));
}

// ---- the limits and the command line ---------------------------------------

fn set(seeds: &[u64]) -> BTreeSet<u64> {
    seeds.iter().copied().collect()
}

#[test]
fn the_limits_are_independent_and_fail_closed() {
    let none = Limits::default();
    assert!(none.broken(&set(&[]), 200).is_empty());
    assert!(!none.broken(&set(&[7]), 200).is_empty());

    let pinned = Limits {
        expected: Some(set(&[7])),
        max_percent: None,
    };
    assert!(pinned.broken(&set(&[7]), 1).is_empty());
    assert!(!pinned.broken(&set(&[]), 200).is_empty(), "missing seed");
    assert!(!pinned.broken(&set(&[7, 8]), 200).is_empty(), "extra seed");
    assert!(!pinned.broken(&set(&[8]), 200).is_empty(), "other seed");
    let empty = Limits {
        expected: Some(set(&[])),
        max_percent: None,
    };
    assert!(empty.broken(&set(&[]), 200).is_empty());
    assert!(!empty.broken(&set(&[7]), 200).is_empty());

    let percent = Limits {
        expected: None,
        max_percent: Some(1),
    };
    assert!(percent.broken(&set(&[7, 8]), 200).is_empty(), "exactly 1%");
    assert!(!percent.broken(&set(&[7, 8, 9]), 200).is_empty());
    assert!(!percent.broken(&set(&[7]), 99).is_empty());

    let both = Limits {
        expected: Some(set(&[7, 8])),
        max_percent: Some(1),
    };
    assert!(both.broken(&set(&[7, 8]), 200).is_empty());
    assert!(!both.broken(&set(&[7, 8]), 199).is_empty());
    assert!(!both.broken(&set(&[7]), 200).is_empty());
}

/// `accept` over seeds 4000 to 4009 of the 40% bursty cell.
fn accept(extra: &[&str]) -> (Option<i32>, String) {
    let mut args = vec!["--conversations", "10", "--base-seed", "4000"];
    args.extend(["--loss", "40", "--model", "bursty"]);
    args.extend(extra);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_accept"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    (out.status.code(), text)
}

#[test]
fn accept_prints_and_judges_the_class() {
    let (status, out) = accept(&["--expect-overtaken", "4008"]);
    assert_eq!(status, Some(0), "{out}");
    assert!(
        out.contains("OVERTAKEN seed 4008 cell loss=40 bursty=true"),
        "{out}"
    );
    assert!(out.contains("0 conversations with violations, 1 overtaken"));
    for (extra, want) in [
        (&[][..], 1),
        (&["--expect-overtaken", "none"], 1),
        (&["--expect-overtaken", "4008,4009"], 1),
        (&["--expect-overtaken", "4009"], 1),
        (&["--max-overtaken-percent", "9"], 1),
        (&["--max-overtaken-percent", "10"], 0),
        (
            &["--max-overtaken-percent", "9", "--expect-overtaken", "4008"],
            1,
        ),
        (&["--strict", "--max-overtaken-percent", "100"], 1),
        (&["--strict", "--expect-overtaken", "none"], 1),
        (&["--expect-overtaken"], 2),
        (&["--expect-overtaken", "--strict"], 2),
        (&["--expect-overtaken", "4008,"], 2),
        (&["--max-overtaken-percent", "x"], 2),
        (&["--max-overtaken-percent", "101"], 2),
        (&["--max-overtaken", "10"], 2),
    ] {
        let (status, out) = accept(extra);
        assert_eq!(status, Some(want), "{extra:?}: {out}");
    }
}

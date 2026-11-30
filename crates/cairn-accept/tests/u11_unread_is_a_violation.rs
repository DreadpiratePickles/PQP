//! U11 (RED): a message that reached the peer and was never read is a
//! violation of every run, not only of `run_strict`, and the runner never
//! passes it. Owner's reviewer, 2026-11-30: exit 0 clean; exit 3 when the only
//! violations are never-read cases that are all on the known list; exit 1 for
//! anything else. "No flag turns this off, and exit 3 is never read as a
//! pass."
//!
//! Library: `run`, `run_with` and `run_faulted` report
//! `Violation::ArrivedUnread { from, class, count }` after every other
//! violation, side 0 first, dead direction before overtaken RESYNC. New names
//! this file asks for: `UnreadClass`, the `class` field,
//! `Stats::arrived_unread_overtaken`, `UnreadCase`, `unread_outcome` and
//! `DrainFault::LoseBootResync`.
#![forbid(unsafe_code)]

use std::process::{Command, Output};

use cairn_accept::scenario::Step;
use cairn_accept::{
    generate, generate_capped, generate_lost_boot_resync, run, run_faulted, run_strict, run_with,
    unread_outcome, Cell, Drain, DrainFault, Outcome, Scenario, UnreadCase, UnreadClass, Violation,
};

fn cell(loss_pct: u32, bursty: bool) -> Cell {
    Cell { loss_pct, bursty }
}

fn run_seed(seed: u64, loss_pct: u32, bursty: bool) -> Outcome {
    run(&generate(seed, cell(loss_pct, bursty)), false)
}

fn dead(from: u8, count: usize) -> Violation {
    Violation::ArrivedUnread {
        from,
        class: UnreadClass::DeadDirection,
        count,
    }
}

fn overtaken(from: u8, count: usize) -> Violation {
    Violation::ArrivedUnread {
        from,
        class: UnreadClass::OvertakenResync,
        count,
    }
}

/// The summed never-read count per sending side, `None` if any entry is of
/// another kind.
fn unread_by_side(violations: &[Violation]) -> Option<[usize; 2]> {
    let mut by = [0usize; 2];
    for violation in violations {
        match violation {
            Violation::ArrivedUnread { from, count, .. } => by[usize::from(*from & 1)] += count,
            _ => return None,
        }
    }
    Some(by)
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

/// Pins the planted lost boot RESYNC: `run` returns exactly one violation,
/// from side 1, dead direction, whose count is `stats.arrived_unread`, with
/// none of it overtaken; `run_with`, `run_faulted` and `run_strict` return the
/// same. Also pins the order: side 0 before side 1, and all after every other
/// violation.
/// Fails today: it does not compile (new names), and `run` reports nothing.
#[test]
fn run_reports_a_planted_lost_boot_resync() {
    for (seed, count) in [(1u64, 53usize), (2, 51), (3, 47)] {
        let scenario = generate_lost_boot_resync(seed);
        let outcome = run(&scenario, false);
        assert_eq!(outcome.stats.arrived_unread, count, "seed {seed}");
        assert_eq!(outcome.stats.arrived_unread_overtaken, 0, "seed {seed}");
        let want = vec![dead(1, count)];
        assert_eq!(outcome.violations, want, "seed {seed}: run");
        let with = run_with(&scenario, false, Drain::default());
        assert_eq!(with.violations, want, "seed {seed}: run_with");
        let faulted = run_faulted(&scenario, false, Drain::default(), None);
        assert_eq!(faulted.violations, want, "seed {seed}: run_faulted");
        let strict = run_strict(&scenario, false);
        assert_eq!(strict.violations, want, "seed {seed}: run_strict");
    }

    // Both directions lose a boot RESYNC.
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
    let outcome = run(&lossless(33, steps), false);
    let sides: Vec<u8> = outcome
        .violations
        .iter()
        .filter_map(|v| match v {
            Violation::ArrivedUnread { from, .. } => Some(*from),
            _ => None,
        })
        .collect();
    assert_eq!(sides, vec![0, 1], "{:?}", outcome.violations);

    // Another violation first: a drain fault on a seed with a count.
    let drain = Drain {
        fault: Some(DrainFault::DropResyncsFrom(1)),
    };
    let faulted = run_with(&generate(4086, cell(40, true)), false, drain);
    let first_unread = faulted
        .violations
        .iter()
        .position(|v| matches!(v, Violation::ArrivedUnread { .. }))
        .unwrap_or_else(|| panic!("no ArrivedUnread: {:?}", faulted.violations));
    assert!(
        faulted.violations[..first_unread].contains(&Violation::ProbeNotDelivered { from: 0 }),
        "{:?}",
        faulted.violations
    );
    let tail = unread_by_side(&faulted.violations[first_unread..])
        .unwrap_or_else(|| panic!("another kind after it: {:?}", faulted.violations));
    assert_eq!(tail[0] + tail[1], faulted.stats.arrived_unread);
}

/// The expected failures of the first 50 conversations of each lossy smoke
/// cell (base seeds 1000, 2000, 3000, 4000). 4011, 4016, 4020 and 4021 are at
/// 40% bursty loss, 2018 and 2027 at 20% bursty, 1045 at 20% independent; the
/// cell at 40% independent has none. 4011 is a dead direction. 1045 is the
/// other class: its one message overtook its own boot RESYNC on the
/// reordering channel and the direction was never dead. For 4016, 4020,
/// 4021, 2018 and 2027 only the side and the total are pinned: the split by
/// class gets pinned once the implementer's classes exist. This test runs
/// only these seeds; the runner's own output over the cells is what shows
/// there are no others.
/// Fails today: it does not compile, and `run` reports nothing.
#[test]
fn the_known_failures_of_the_smoke_cells() {
    assert_eq!(run_seed(4011, 40, true).violations, vec![dead(0, 65)]);
    let race = run_seed(1045, 20, false);
    assert_eq!(race.violations, vec![overtaken(1, 1)]);
    assert_eq!(race.stats.arrived_unread_overtaken, 1);
    assert_eq!(race.stats.arrived_unread, 1);

    for (seed, loss_pct, bursty, from, count) in [
        (4016u64, 40u32, true, 0usize, 29usize),
        (4020, 40, true, 0, 57),
        (4021, 40, true, 1, 14),
        (2018, 20, true, 1, 9),
        (2027, 20, true, 1, 16),
    ] {
        let outcome = run_seed(seed, loss_pct, bursty);
        let mut want = [0; 2];
        want[from] = count;
        assert_eq!(
            unread_by_side(&outcome.violations),
            Some(want),
            "seed {seed}: {:?}",
            outcome.violations
        );
    }
}

/// Pins that nothing is reported where the count is 0: two lossless
/// conversations and three lossy ones.
/// Today the assertions hold; the file does not compile.
#[test]
fn a_clean_conversation_stays_clean() {
    let outcomes = [
        run(
            &lossless(21, vec![send(0), send(1), send(0), send(1)]),
            false,
        ),
        run(&lossless(23, vec![send(1), send(0), send(1)]), false),
        run_seed(1000, 20, false),
        run_seed(3000, 40, false),
        run_seed(4008, 40, true),
    ];
    for (n, outcome) in outcomes.iter().enumerate() {
        assert_eq!(outcome.stats.arrived_unread, 0, "case {n}");
        assert_eq!(outcome.stats.arrived_unread_overtaken, 0, "case {n}");
        assert_eq!(outcome.violations, vec![], "case {n}");
    }
}

/// Pins the two conversations of the 10,000-per-cell run, 1005047 (loss 20,
/// independent) and 3002023 (loss 40, independent), as expected failures: the
/// old drain lost the boot RESYNC of its own reboot of an armed node.
/// `DrainFault::LoseBootResync` loses exactly those frames. Each run holds a
/// dead-direction entry with a count above 0 and nothing but `ArrivedUnread`
/// and `ProbeNotDelivered`. The exact counts get pinned in the review.
/// Fails today: the fault does not exist.
#[test]
fn the_two_seeds_of_the_10_000_run_are_reported() {
    for (seed, loss_pct) in [(1005047u64, 20u32), (3002023, 40)] {
        let scenario = generate(seed, cell(loss_pct, false));
        let drain = Drain {
            fault: Some(DrainFault::LoseBootResync),
        };
        let with = run_with(&scenario, false, drain);
        let faulted = run_faulted(&scenario, false, drain, None);
        assert_eq!(with.violations, faulted.violations, "seed {seed}");
        assert!(
            with.violations.iter().any(|v| matches!(
                v,
                Violation::ArrivedUnread {
                    class: UnreadClass::DeadDirection,
                    count,
                    ..
                } if *count > 0
            )),
            "seed {seed}: {:?}",
            with.violations
        );
        assert!(
            with.violations.iter().all(|v| matches!(
                v,
                Violation::ArrivedUnread { .. } | Violation::ProbeNotDelivered { .. }
            )),
            "seed {seed}: {:?}",
            with.violations
        );
    }
}

fn accept(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_accept"))
        .args(args)
        .output()
        .expect("run accept")
}

fn one_conversation(seed: &str, extra: &[&str]) -> Output {
    let mut args = vec![
        "--conversations",
        "1",
        "--base-seed",
        seed,
        "--loss",
        "40",
        "--model",
        "bursty",
    ];
    args.extend_from_slice(extra);
    accept(&args)
}

fn unread_line(messages: usize, conversations: usize) -> String {
    format!(
        "  arrived unread: {messages} messages in {conversations} conversations (send returned Ok, \
         the frame reached the peer, never delivered; a violation)"
    )
}

/// Pins a known case at the runner: exit 3, the case printed as known, the
/// summary line, and the open-ruling line last.
/// Fails today: exit 0 (and the file does not compile).
#[test]
fn the_runner_exits_3_on_a_known_case() {
    let output = one_conversation("4011", &[]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(3), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    let case = "UNREAD loss=40% model=bursty seed=4011 from=I class=dead-direction count=65 known";
    assert_eq!(
        lines.iter().filter(|l| l.starts_with("UNREAD ")).count(),
        1,
        "{text}"
    );
    assert!(lines.contains(&case), "{text}");
    assert!(lines.contains(&unread_line(65, 1).as_str()), "{text}");
    assert!(text.contains("1 conversations with violations"), "{text}");
    assert!(!text.contains("KNOWN CASE NOT SEEN"), "{text}");
    assert_eq!(
        lines.last().copied(),
        Some("OPEN OWNER RULING: silent loss, 65 messages in 1 conversations"),
        "{text}"
    );
}

const KNOWN: &str = "\
# the known never-read cases

loss=40 model=bursty seed=4011 from=I class=dead-direction count=65
loss=40 model=bursty seed=4021 from=R class=overtaken-resync count=1
";

const LISTED_4011: &str = "loss=40 model=bursty seed=4011 from=I class=dead-direction count=65";
const LISTED_4021: &str = "loss=40 model=bursty seed=4021 from=R class=overtaken-resync count=1";

fn case(seed: u64, from: u8, class: UnreadClass, count: usize) -> UnreadCase {
    UnreadCase {
        seed,
        from,
        class,
        count,
    }
}

fn the_two_listed() -> Vec<UnreadCase> {
    vec![
        case(4011, 0, UnreadClass::DeadDirection, 65),
        case(4021, 1, UnreadClass::OvertakenResync, 1),
    ]
}

/// The exit code and the lines, sorted, for the cell at 40% bursty loss.
fn decide(cases: &[UnreadCase], other: bool, seeds: std::ops::Range<u64>) -> (i32, Vec<String>) {
    let (code, mut lines) = unread_outcome(cases, other, KNOWN, 40, true, seeds);
    lines.sort();
    (code, lines)
}

fn unread(rest: &str, verdict: &str) -> String {
    format!("UNREAD loss=40% model=bursty {rest} {verdict}")
}

fn not_seen(listed: &str) -> String {
    format!("KNOWN CASE NOT SEEN: {listed}")
}

/// Pins the decision where it lives, since the runner has no flag for a
/// planted scenario: every field of a case must match a listed line (comments
/// and empty lines ignored); a listed case of the range that did not occur
/// fails the run; one outside the range, or of another cell, is ignored; any
/// other violation is exit 1 whatever the list says; nothing at all is 0.
/// Fails today: `unread_outcome` does not exist.
#[test]
fn the_runner_exits_1_on_an_unknown_case() {
    let all = 4000..4050;
    let known_i = unread("seed=4011 from=I class=dead-direction count=65", "known");
    let known_r = unread("seed=4021 from=R class=overtaken-resync count=1", "known");

    // All known.
    let (code, lines) = decide(&the_two_listed(), false, all.clone());
    assert_eq!(code, 3, "{lines:?}");
    assert_eq!(lines, vec![known_i.clone(), known_r.clone()]);

    // A count off by one: new, and the listed case did not occur.
    let mut cases = the_two_listed();
    cases[0].count = 66;
    let (code, lines) = decide(&cases, false, all.clone());
    assert_eq!(code, 1, "{lines:?}");
    let new_i = unread("seed=4011 from=I class=dead-direction count=66", "NEW");
    assert!(lines.contains(&new_i), "{lines:?}");
    assert!(lines.contains(&not_seen(LISTED_4011)), "{lines:?}");

    // The other side or the other class is another case.
    for wrong in [
        case(4011, 1, UnreadClass::DeadDirection, 65),
        case(4011, 0, UnreadClass::OvertakenResync, 65),
    ] {
        let other_listed = case(4021, 1, UnreadClass::OvertakenResync, 1);
        let (code, lines) = decide(&[wrong, other_listed], false, all.clone());
        assert_eq!(code, 1, "{lines:?}");
        assert!(lines.iter().any(|l| l.ends_with(" NEW")), "{lines:?}");
    }

    // A seed that is not listed.
    let mut cases = the_two_listed();
    cases.push(case(4020, 0, UnreadClass::DeadDirection, 57));
    let (code, lines) = decide(&cases, false, all.clone());
    assert_eq!(code, 1, "{lines:?}");
    assert!(
        lines.contains(&unread(
            "seed=4020 from=I class=dead-direction count=57",
            "NEW"
        )),
        "{lines:?}"
    );

    // A listed case of the range is absent.
    let (code, lines) = decide(&the_two_listed()[..1], false, all.clone());
    assert_eq!(code, 1, "{lines:?}");
    assert_eq!(lines, vec![not_seen(LISTED_4021), known_i.clone()]);

    // A listed case outside the range is ignored, the end excluded.
    let (code, lines) = decide(&the_two_listed()[..1], false, 4000..4021);
    assert_eq!(code, 3, "{lines:?}");
    assert_eq!(lines, vec![known_i.clone()]);

    // Another cell's lines are not this cell's.
    let (code, lines) = unread_outcome(&[], false, KNOWN, 20, true, all.clone());
    assert_eq!(code, 0, "{lines:?}");
    let (code, lines) = unread_outcome(&[], false, KNOWN, 40, false, all.clone());
    assert_eq!(code, 0, "{lines:?}");

    // Any other violation is 1.
    let (code, _) = decide(&the_two_listed(), true, all.clone());
    assert_eq!(code, 1);
    let (code, _) = decide(&[], true, 5000..5001);
    assert_eq!(code, 1);

    // No case and nothing listed in the range.
    let (code, lines) = decide(&[], false, 5000..5001);
    assert_eq!(code, 0);
    assert_eq!(lines, Vec::<String>::new());
}

/// Pins a clean cell: exit 0, no case line and no open-ruling line.
/// Today the exit code and the absences hold; the line still ends "counted,
/// not a violation", and the file does not compile.
#[test]
fn a_clean_cell_exits_0() {
    let output = one_conversation("4008", &[]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(!text.contains("UNREAD "), "{text}");
    assert!(!text.contains("KNOWN CASE NOT SEEN"), "{text}");
    assert!(!text.contains("OPEN OWNER RULING"), "{text}");
    assert!(text.lines().any(|l| l == unread_line(0, 0)), "{text}");
}

/// Pins that there is no flag: `--strict-unread` is a usage error, exit 2,
/// like any unknown argument.
/// Fails today: the flag is accepted (and the file does not compile).
#[test]
fn strict_unread_is_no_longer_a_flag() {
    for seed in ["4008", "4011"] {
        let output = one_conversation(seed, &["--strict-unread"]);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "seed {seed}: {errors}");
        assert!(errors.contains("usage: accept"), "{errors}");
        assert!(!errors.contains("--strict-unread"), "{errors}");
    }
}

/// Pins that an unknown suite is a usage error. No real suite runs in a test.
/// Today the assertions hold (`--suite` is unknown); the file does not
/// compile.
#[test]
fn the_suite_exit_line() {
    let output = accept(&["--suite", "nothing-like-this"]);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{errors}");
    assert!(errors.contains("usage: accept"), "{errors}");
}

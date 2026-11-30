//! U11-STRICT review: edge cases of the runner's decision and of one cell.
//! No existing test is edited.
#![forbid(unsafe_code)]

use std::process::{Command, Output};

use cairn_accept::{unread_outcome, UnreadCase, UnreadClass};

const LINE: &str = "loss=40 model=bursty seed=10 from=I class=dead-direction count=5";

fn case(seed: u64, from: u8, class: UnreadClass, count: usize) -> UnreadCase {
    UnreadCase {
        seed,
        from,
        class,
        count,
    }
}

/// The case `LINE` lists.
fn listed() -> UnreadCase {
    case(10, 0, UnreadClass::DeadDirection, 5)
}

/// The decision for the cell at 40% bursty loss, seeds 10 to 19.
fn decide(cases: &[UnreadCase], other: bool, known: &str) -> (i32, Vec<String>) {
    unread_outcome(cases, other, known, 40, true, 10..20)
}

fn verdicts(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .map(|l| l.rsplit(' ').next().unwrap_or_default())
        .collect()
}

/// With an empty list a case is new: exit 1, never 3 or 0.
#[test]
fn an_empty_list_makes_every_case_new() {
    let (code, lines) = decide(&[listed()], false, "");
    assert_eq!(code, 1, "{lines:?}");
    assert_eq!(verdicts(&lines), ["NEW"]);
}

/// Comments, empty lines and surrounding spaces are not part of a case.
#[test]
fn comments_blank_lines_and_spaces_are_ignored() {
    let known = format!("# a comment\n\n   \n  {LINE}   \n  # another\n");
    let (code, lines) = decide(&[listed()], false, &known);
    assert_eq!(code, 3, "{lines:?}");
    assert_eq!(verdicts(&lines), ["known"]);
}

/// A line that is not a whole case never makes a case known: exit 1 with a
/// list-error line, with or without a case in the run.
#[test]
fn a_line_that_does_not_parse_fails_the_cell() {
    let bad = [
        "loss=40 model=bursty seed=10 from=I class=dead-direction",
        "loss=40 model=bursty seed=10 from=I class=dead-direction count=5 count=5",
        "loss=40 model=bursty seed=10 from=I class=other count=5",
        "loss=40 model=bursty seed=10 from=I class=dead-direction count=five",
        "loss=40 model=bursty seed=10 from=I class=dead-direction count=-5",
        "loss=40 model=bursty seed=10 from=X class=dead-direction count=5",
        "loss=40% model=bursty seed=10 from=I class=dead-direction count=5",
        "loss=40 model=burst seed=10 from=I class=dead-direction count=5",
        "loss=40 model=bursty seed=10 from=I class=dead-direction count=5 x=1",
    ];
    for line in bad {
        for cases in [Vec::new(), vec![listed()]] {
            let (code, lines) = decide(&cases, false, line);
            assert_eq!(code, 1, "{line:?}: {lines:?}");
            assert!(
                lines.iter().any(|l| l.starts_with("KNOWN LIST ERROR: ")),
                "{line:?}: {lines:?}"
            );
            if !cases.is_empty() {
                assert!(
                    lines.iter().any(|l| l.ends_with(" NEW")),
                    "{line:?}: {lines:?}"
                );
            }
        }
    }
}

/// A listed count of 0 matches no case: it is "not seen", exit 1.
#[test]
fn a_listed_count_of_zero_is_not_seen() {
    let zero = "loss=40 model=bursty seed=10 from=I class=dead-direction count=0";
    let (code, lines) = decide(&[], false, zero);
    assert_eq!(code, 1, "{lines:?}");
    assert_eq!(lines, [format!("KNOWN CASE NOT SEEN: {zero}")]);
}

/// A line of another loss or model is not this cell's: it neither makes a
/// case known nor is missed.
#[test]
fn another_cells_lines_do_not_count() {
    for other in [
        "loss=20 model=bursty seed=10 from=I class=dead-direction count=5",
        "loss=40 model=independent seed=10 from=I class=dead-direction count=5",
    ] {
        let (code, lines) = decide(&[listed()], false, other);
        assert_eq!(code, 1, "{lines:?}");
        assert_eq!(verdicts(&lines), ["NEW"], "{lines:?}");
        assert_eq!(decide(&[], false, other), (0, Vec::new()));
    }
}

/// The range's first seed is in it, one past the last is not.
#[test]
fn the_edges_of_the_seed_range() {
    let line =
        |seed| format!("loss=40 model=bursty seed={seed} from=I class=dead-direction count=5");
    for (seed, code) in [(9u64, 0), (10, 1), (19, 1), (20, 0)] {
        let (got, lines) = decide(&[], false, &line(seed));
        assert_eq!(got, code, "seed {seed}: {lines:?}");
    }
}

/// Two classes of one seed and side, one listed: one known, one new, exit 1.
#[test]
fn a_second_class_not_listed_is_new() {
    let over = case(10, 0, UnreadClass::OvertakenResync, 1);
    let (code, lines) = decide(&[listed(), over], false, LINE);
    assert_eq!(code, 1, "{lines:?}");
    assert_eq!(verdicts(&lines), ["known", "NEW"]);
}

/// The list is exact: two lines of one cell with the same seed, side and
/// class are a list error naming the later one, whether their counts are
/// equal or not, and the cell exits 1. The same seed, side and class in
/// another cell is not a duplicate.
#[test]
fn a_line_listed_twice_is_a_list_error() {
    let error = |line: &str| format!("KNOWN LIST ERROR: {line}");

    // The identical line twice, with and without the case in the run, and
    // when the seed is outside the range.
    let twice = format!("{LINE}\n{LINE}\n");
    for cases in [vec![listed()], Vec::new()] {
        let (code, lines) = decide(&cases, false, &twice);
        assert_eq!(code, 1, "{lines:?}");
        assert!(lines.contains(&error(LINE)), "{lines:?}");
    }
    let (code, lines) = unread_outcome(&[], false, &twice, 40, true, 90..91);
    assert_eq!(code, 1, "{lines:?}");
    assert_eq!(lines, [error(LINE)]);

    // Another count: the later line is the error, in either order.
    let six = "loss=40 model=bursty seed=10 from=I class=dead-direction count=6";
    for (first, later) in [(LINE, six), (six, LINE)] {
        let (code, lines) = decide(&[listed()], false, &format!("{first}\n{later}\n"));
        assert_eq!(code, 1, "{lines:?}");
        assert!(lines.contains(&error(later)), "{lines:?}");
        assert!(!lines.contains(&error(first)), "{lines:?}");
    }

    // Controls: the same seed, side and class in another cell, and the same
    // seed with another side or class in this cell.
    for other in [
        "loss=20 model=bursty seed=10 from=I class=dead-direction count=5",
        "loss=40 model=independent seed=10 from=I class=dead-direction count=5",
    ] {
        let (code, lines) = decide(&[listed()], false, &format!("{LINE}\n{other}\n"));
        assert_eq!(code, 3, "{lines:?}");
    }
    let two_classes = format!(
        "{LINE}\nloss=40 model=bursty seed=10 from=I class=overtaken-resync count=1\n\
         loss=40 model=bursty seed=10 from=R class=dead-direction count=5\n"
    );
    let cases = [
        listed(),
        case(10, 0, UnreadClass::OvertakenResync, 1),
        case(10, 1, UnreadClass::DeadDirection, 5),
    ];
    let (code, lines) = decide(&cases, false, &two_classes);
    assert_eq!(code, 3, "{lines:?}");
}

/// Any other violation is exit 1 even with every case known, and with no case.
#[test]
fn another_violation_beats_a_known_list() {
    assert_eq!(decide(&[listed()], true, LINE).0, 1);
    assert_eq!(decide(&[], true, "").0, 1);
}

fn accept(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_accept"))
        .args(args)
        .output()
        .expect("run accept")
}

fn bursty_40(base: &str, conversations: &str) -> (Option<i32>, Vec<String>) {
    let output = accept(&[
        "--conversations",
        conversations,
        "--base-seed",
        base,
        "--loss",
        "40",
        "--model",
        "bursty",
    ]);
    let lines = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    (output.status.code(), lines)
}

/// A range with clean seeds and one known seed: exit 3, only that seed's
/// cases printed, in the order cell, arrived unread, ratchet, probe wait,
/// cases, and the open-ruling line exactly last.
#[test]
fn a_known_seed_among_clean_ones_exits_3() {
    let (code, lines) = bursty_40("4008", "4");
    assert_eq!(code, Some(3), "{lines:?}");
    let at = |head: &str| {
        lines
            .iter()
            .position(|l| l.starts_with(head))
            .unwrap_or_else(|| panic!("no {head:?}: {lines:?}"))
    };
    let order = [
        at("cell loss=40% model=bursty: 4 conversations"),
        at("  arrived unread: 65 messages in 1 conversations"),
        at("  ratchet: "),
        at("  probe wait: "),
        at("UNREAD "),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{lines:?}");
    let cases: Vec<&String> = lines.iter().filter(|l| l.starts_with("UNREAD ")).collect();
    assert_eq!(cases.len(), 2, "{lines:?}");
    assert!(cases
        .iter()
        .all(|l| l.contains(" seed=4011 ") && l.ends_with(" known")));
    assert_eq!(
        lines.last().map(String::as_str),
        Some("OPEN OWNER RULING: silent loss, 65 messages in 1 conversations")
    );
}

/// One seed short of the listed one: exit 0, nothing missed, no ruling line.
#[test]
fn a_range_that_stops_before_a_listed_seed_is_clean() {
    let (code, lines) = bursty_40("4008", "3");
    assert_eq!(code, Some(0), "{lines:?}");
    for absent in ["UNREAD ", "KNOWN CASE NOT SEEN", "OPEN OWNER RULING"] {
        assert!(!lines.iter().any(|l| l.contains(absent)), "{lines:?}");
    }
}

/// A listed seed as the first of its range.
#[test]
fn a_listed_seed_first_in_the_range_is_known() {
    let (code, lines) = bursty_40("4016", "1");
    assert_eq!(code, Some(3), "{lines:?}");
    assert_eq!(
        lines.last().map(String::as_str),
        Some("OPEN OWNER RULING: silent loss, 29 messages in 1 conversations")
    );
}

/// An exit-1 run with never-read cases: seed 4011 at 20% bursty loss, whose
/// cases are listed only for the 40% cell. Both are `NEW`, the conversation's
/// `VIOLATION` line is printed, the open-ruling line is there and is followed,
/// as the very last line, by the statement that exit 1 has another cause.
#[test]
fn an_exit_1_run_does_not_end_on_the_open_ruling() {
    let output = accept(&[
        "--conversations",
        "1",
        "--base-seed",
        "4011",
        "--loss",
        "20",
        "--model",
        "bursty",
    ]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    let cases: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("UNREAD "))
        .collect();
    assert_eq!(
        cases,
        [
            "UNREAD loss=20% model=bursty seed=4011 from=I class=dead-direction count=64 NEW",
            "UNREAD loss=20% model=bursty seed=4011 from=I class=overtaken-resync count=1 NEW",
        ],
        "{text}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("VIOLATION seed 4011 cell loss=20 bursty=true: ")),
        "{text}"
    );
    let tail = &lines[lines.len() - 2..];
    assert_eq!(
        tail[0], "OPEN OWNER RULING: silent loss, 65 messages in 1 conversations",
        "{text}"
    );
    assert!(tail[1].starts_with("NOT THE OPEN RULING:"), "{text}");

    // An exit-3 run does not carry that line.
    let (code, known) = bursty_40("4011", "1");
    assert_eq!(code, Some(3), "{known:?}");
    assert!(
        !known.iter().any(|l| l.starts_with("NOT THE OPEN RULING")),
        "{known:?}"
    );
}

/// The mailbox cell takes no count: exit 0, its own line, no case.
#[test]
fn the_mailbox_cell_is_unchanged() {
    let output = accept(&[
        "--cell",
        "internet-basic",
        "--conversations",
        "2",
        "--base-seed",
        "1",
    ]);
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(text
        .lines()
        .any(|l| l == "  arrived unread: not counted on the mailbox carrier"));
    assert!(!text.contains("UNREAD ") && !text.contains("OPEN OWNER"));
}

/// Anything that is not exactly one cell or one suite is a usage error; there
/// is no argument that leaves the class out.
#[test]
fn mixed_or_incomplete_arguments_are_usage_errors() {
    for args in [
        &["--suite"][..],
        &["--suite", "smoke", "--conversations", "1"],
        &["--conversations", "1", "--suite", "smoke"],
        &["--suite", "smoke", "--suite", "accept"],
        &["--cell", "internet-basic", "--conversations", "1"],
        &[
            "--conversations",
            "1",
            "--base-seed",
            "4011",
            "--loss",
            "40",
            "--model",
            "bursty",
            "--strict-unread",
        ],
    ] {
        let output = accept(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

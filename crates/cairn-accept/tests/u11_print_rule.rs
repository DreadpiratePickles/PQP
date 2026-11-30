//! U11 (RED): which failing conversations the runner prints. A conversation
//! with any violation other than a never-read case is always printed, whatever
//! was printed before; one whose violations are all never-read cases keeps the
//! limit of ten lines, since each of its cases has its own `UNREAD` line.
//! Asks for `violation_line_is_printed(already_printed, violations)`, exported
//! from the crate root.
#![forbid(unsafe_code)]

use cairn_accept::{violation_line_is_printed, UnreadClass, Violation};
use cairn_core::Dir;

fn unread(from: u8, class: UnreadClass, count: usize) -> Violation {
    Violation::ArrivedUnread { from, class, count }
}

/// A safety class: one resync entry sealed two different frames.
fn reused() -> Violation {
    Violation::ResyncEntryReused {
        node: 0,
        dir: Dir::I2R,
        epoch: 0,
        block: 3,
    }
}

/// Another kind, a body delivered twice (a safety class too).
fn twice() -> Violation {
    Violation::DeliveredTwice {
        to: 1,
        body: b"a".to_vec(),
    }
}

/// A violation that is not a never-read case is printed at 0, at 10 and at
/// 1,000 lines already printed.
#[test]
fn another_violation_is_always_printed() {
    for violations in [vec![reused()], vec![twice()]] {
        for printed in [0, 10, 1_000] {
            assert!(
                violation_line_is_printed(printed, &violations),
                "{printed}: {violations:?}"
            );
        }
    }
}

/// Never-read cases only, of either class or both: printed while fewer than
/// ten lines were printed, not from ten on.
#[test]
fn never_read_cases_alone_stop_at_ten_lines() {
    let sets = [
        vec![unread(0, UnreadClass::DeadDirection, 5)],
        vec![unread(1, UnreadClass::OvertakenResync, 1)],
        vec![
            unread(0, UnreadClass::DeadDirection, 5),
            unread(0, UnreadClass::OvertakenResync, 1),
        ],
    ];
    for violations in sets {
        for (printed, want) in [(0, true), (9, true), (10, false), (11, false)] {
            assert_eq!(
                violation_line_is_printed(printed, &violations),
                want,
                "{printed}: {violations:?}"
            );
        }
    }
}

/// A never-read case beside another violation is printed whatever came
/// before, in either order of the entries.
#[test]
fn a_never_read_case_beside_another_violation_is_always_printed() {
    let case = unread(0, UnreadClass::DeadDirection, 5);
    for violations in [
        vec![reused(), case.clone()],
        vec![case.clone(), twice()],
        vec![Violation::ProbeNotDelivered { from: 1 }, case],
    ] {
        for printed in [10, 1_000] {
            assert!(
                violation_line_is_printed(printed, &violations),
                "{printed}: {violations:?}"
            );
        }
    }
}

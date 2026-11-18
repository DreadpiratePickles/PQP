//! Tests of the specification table reader. Every later conformance test trusts
//! it, so it must read the right table or panic naming what was asked for.
//!
//! Literals below are values a human can check by eye in
//! `docs/spec/cairn-wire-v0.3.md`; the line they were read from is in a comment.

use cairn_conformance::spec::{self, Spec};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::process::Command;

const SPEC_TEXT: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The message of the panic raised by `f`, or a test failure if it did not panic.
fn panic_message<R>(f: impl FnOnce() -> R) -> String {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(_) => panic!("expected a panic, but the call returned"),
        Err(payload) => match payload.downcast::<String>() {
            Ok(text) => *text,
            Err(payload) => match payload.downcast::<&str>() {
                Ok(text) => (*text).to_string(),
                Err(_) => panic!("panic payload is not text"),
            },
        },
    }
}

fn run_python(args: &[&str]) -> String {
    let output = Command::new("python3.11")
        .args(args)
        .current_dir(repo_root())
        .output()
        .expect("python3.11 must be installed to run this test");
    assert!(
        output.status.success(),
        "python3.11 {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("python output is UTF-8")
}

#[test]
fn frame_total_of_message_equals_sum_of_fields() {
    let fields = spec::frame_fields("message");
    let sum: usize = fields.iter().map(|(_, bytes)| bytes).sum();
    assert_eq!(sum, spec::frame_total("message"));
    // Spec lines 477 to 480 and 482: type 1, tag 4, ciphertext 0, aead_tag 16; Total: 21.
    let expected = [("type", 1), ("tag", 4), ("ciphertext", 0), ("aead_tag", 16)];
    let got: Vec<(&str, usize)> = fields.iter().map(|(n, b)| (n.as_str(), *b)).collect();
    assert_eq!(got, expected);
    assert_eq!(spec::frame_total("message"), 21);
}

#[test]
fn every_frame_table_total_equals_its_fields() {
    let titles = spec::frame_titles();
    // Independent count of the frame headings in the raw file.
    let headings = SPEC_TEXT
        .lines()
        .filter(|l| {
            l.starts_with('#')
                && l.trim_start_matches('#')
                    .trim_start()
                    .starts_with("Frame: ")
        })
        .count();
    assert!(headings > 0, "the specification has no frame headings");
    assert_eq!(
        titles.len(),
        headings,
        "frame_titles missed or invented a frame table"
    );
    for title in titles {
        let sum: usize = spec::frame_fields(&title).iter().map(|(_, b)| b).sum();
        assert_eq!(sum, spec::frame_total(&title), "Frame: {title}");
    }
}

#[test]
fn labels_match_check_spec_py() {
    // check_spec.py has no function that returns the registry, so this runs its
    // own parser (section finder, table reader and label tokenizer) over §3
    // and compares the result with the reader.
    let script = "\
import pathlib, sys
sys.path.insert(0, 'scripts')
import check_spec
lines = pathlib.Path(sys.argv[1]).read_text(encoding='utf-8').splitlines()
lo, hi = check_spec._sections(lines)[3]
i = lo
while i < hi:
    if check_spec._is_table_line(lines[i]):
        rows, i = check_spec._table_at(lines, i)
        for _, cells in rows[1:]:
            for label, ok in check_spec._labels(cells[0] if cells else ''):
                assert ok, label
                print(label)
    else:
        i += 1
";
    let out = run_python(&["-c", script, "docs/spec/cairn-wire-v0.3.md"]);
    let mut theirs: Vec<String> = out.lines().map(str::to_string).collect();
    let mut ours = spec::labels();
    assert!(!ours.is_empty());
    assert_eq!(ours.len(), theirs.len(), "label count differs");
    ours.sort();
    theirs.sort();
    assert_eq!(ours, theirs);
    let mut unique = ours.clone();
    unique.dedup();
    assert_eq!(unique.len(), ours.len(), "duplicate label in the registry");
}

#[test]
fn failure_ids_are_unique_and_grouped() {
    let ids = spec::failure_ids();
    assert!(!ids.is_empty());
    let mut seen = std::collections::HashSet::new();
    for id in &ids {
        assert!(seen.insert(id.clone()), "duplicate failure ID {id}");
    }
    // Shape LETTERS-NN; one contiguous group per prefix, numbered 01, 02, ... in order.
    let mut groups: Vec<(String, usize)> = Vec::new();
    for id in &ids {
        let (prefix, number) = id
            .split_once('-')
            .unwrap_or_else(|| panic!("ID {id} has no dash"));
        assert!(
            !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_uppercase()),
            "ID {id}"
        );
        assert_eq!(number.len(), 2, "ID {id}");
        let n: usize = number.parse().unwrap_or_else(|_| panic!("ID {id} number"));
        match groups.last_mut() {
            Some((last, count)) if last == prefix => {
                assert_eq!(n, *count + 1, "ID {id} is out of sequence");
                *count = n;
            }
            _ => {
                assert!(
                    groups.iter().all(|(p, _)| p != prefix),
                    "group {prefix} is split"
                );
                assert_eq!(n, 1, "group {prefix} must start at 01");
                groups.push((prefix.to_string(), n));
            }
        }
    }
}

#[test]
fn state_rows_of_9_2_have_five_cells() {
    let rows = spec::state_rows("9.2", 0);
    assert!(rows.len() > 1);
    let lines: Vec<&str> = SPEC_TEXT.lines().collect();
    for row in &rows {
        assert_eq!(row.cells.len(), 5, "line {}", row.line);
        let text = lines[row.line - 1];
        assert!(
            text.contains(&row.cells[0]),
            "line {} does not hold {:?}",
            row.line,
            row.cells[0]
        );
    }
    // Spec line 753 is the last row of the table.
    let last = rows.last().expect("rows are not empty");
    assert_eq!(last.line, 753);
    assert_eq!(last.cells[0], "Halted");
    assert_eq!(last.cells[4], "Halted");
}

#[test]
fn state_rows_panics_when_section_has_fewer_tables() {
    let message = panic_message(|| spec::state_rows("9.2", 1));
    assert!(message.contains("9.2"), "{message}");
    let message = panic_message(|| spec::state_rows("99.9", 0));
    assert!(message.contains("99.9"), "{message}");
}

#[test]
fn unknown_title_panics_with_the_title_in_the_message() {
    let title = "no such frame zz";
    assert!(panic_message(|| spec::frame_fields(title)).contains(title));
    assert!(panic_message(|| spec::frame_total(title)).contains(title));
    assert!(
        panic_message(|| spec::suite_constant("no such constant zz"))
            .contains("no such constant zz")
    );
    assert!(
        panic_message(|| spec::table_after("No such heading zz")).contains("No such heading zz")
    );
}

#[test]
fn suite_constant_and_table_after_read_the_right_rows() {
    // Spec line 34 and line 52.
    assert_eq!(
        spec::suite_constant("X-Wing encapsulation key"),
        "1216 bytes"
    );
    assert!(spec::suite_constant("Frame overhead").starts_with("21 bytes"));
    // Spec lines 234 to 242: nine controller message types, the first KEY_REPORT with a 1216-byte body.
    let rows = spec::table_after("Controller message types");
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0].line, 234);
    assert_eq!(rows[0].cells[1], "KEY_REPORT");
    assert_eq!(rows[0].cells[4], "1216");
    assert_eq!(
        spec::table_header_after("Controller message types")[1],
        "Name"
    );
}

#[test]
fn state_row_counts_match_gen_checklist() {
    // (milestone, section, table index, table name in gen_checklist's unit ids)
    let cases = [
        ("m4", "9.2", 0, "ratchet"),
        ("m5", "10.3", 0, "sender"),
        ("m5", "10.3", 1, "receiver"),
        ("m6", "6.4", 0, "initiator"),
        ("m6", "6.4", 1, "responder"),
    ];
    for (milestone, section, index, name) in cases {
        let out = run_python(&["scripts/gen_checklist.py", milestone]);
        let needle = format!("\"{milestone}-s{section}-{name}-");
        let units = out.matches(&needle).count();
        assert!(
            units > 0,
            "gen_checklist printed no {name} units for {milestone}"
        );
        assert_eq!(
            spec::state_rows(section, index).len(),
            units,
            "§{section} {name}"
        );
    }
}

// Behaviour on malformed input, against synthetic text.

#[test]
fn missing_total_line_panics() {
    let text = "## §7 X\n\n#### Frame: a\n\n| Field | Bytes | Description |\n|---|---|---|\n| x | 1 | y |\n\nNot a total\n";
    let message = panic_message(|| Spec::parse(text).frame_total("a"));
    assert!(message.contains("Total"), "{message}");
}

#[test]
fn non_numeric_bytes_cell_panics() {
    let text = "## §7 X\n\n#### Frame: a\n\n| Field | Bytes | Description |\n|---|---|---|\n| x | many | y |\n\nTotal: 1\n";
    let message = panic_message(|| Spec::parse(text).frame_fields("a"));
    assert!(message.contains("many"), "{message}");
}

#[test]
fn dash_only_row_in_a_body_is_data_and_a_heading_one_ends_the_section() {
    let text = "# Doc\n\n### §9.2 S\n\n| State | Event | Guard | Action | Next |\n|---|---|---|---|---|\n| - | - | - | - | - |\n| a | b | c | d | e |\n\n# Next\n\n| State | Event | Guard | Action | Next |\n|---|---|---|---|---|\n| z | z | z | z | z |\n";
    let doc = Spec::parse(text);
    let rows = doc.state_rows("9.2", 0);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].cells, ["-", "-", "-", "-", "-"]);
    assert_eq!(rows[0].line, 7);
    assert!(panic_message(|| doc.state_rows("9.2", 1)).contains("9.2"));
}

#[test]
fn backticked_labels_and_missing_tables_are_handled() {
    let text =
        "## §3 L\n\n| Label | Used in |\n|---|---|\n| `cairn/v1/a` | x |\n| cairn/v1/b | y |\n";
    assert_eq!(Spec::parse(text).labels(), ["cairn/v1/a", "cairn/v1/b"]);
    assert!(panic_message(|| Spec::parse("## §3 L\n\nno table\n").labels()).contains("§3"));
    assert!(panic_message(|| Spec::parse("# nothing\n").failure_ids()).contains("§13"));
}

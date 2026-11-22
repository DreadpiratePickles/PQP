//! Tests of the F0 readers in `cairn_conformance::record_bounds` against the
//! frozen specification, and of their failure behaviour on altered text.
//! (Rebuild plan 2026-11-21, Section 2 Stage A item 3; the plan's
//! `tests/spec_reader.rs` is protected, so these tests live here.)
#![forbid(unsafe_code)]

use std::panic::{catch_unwind, AssertUnwindSafe};

use cairn_conformance::record_bounds::{
    braid_info_suffixes, braid_info_suffixes_in, braid_last_index, braid_last_index_in,
    record_bounds, RecordBounds,
};
use cairn_conformance::spec;

const TEXT: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

fn panics<T>(f: impl FnOnce() -> T) -> bool {
    catch_unwind(AssertUnwindSafe(f)).is_err()
}

#[test]
fn record_bounds_reads_the_section_8_bullet() {
    let b = record_bounds();
    assert!(TEXT
        .lines()
        .nth(b.line - 1)
        .unwrap()
        .starts_with("- **Record size bound"));
    // Internal consistency the reader already enforces, restated so that a
    // reader change that drops the check is caught here.
    assert_eq!(
        b.send_chains * b.send_chain + b.recv_chains * b.recv_chain + b.skipped_total + b.status,
        b.hot_total
    );
    assert_eq!(b.skipped_rows * b.skipped_row, b.skipped_total);
    // The skipped row is an entry plus epoch and counter (§8); the entry is
    // the "message entry" frame of §7.2.
    assert_eq!(b.skipped_row, spec::frame_total("message entry") + 4 + 4);
    // The four object terms are the §10.2 object tables.
    let objects: Vec<usize> = [
        "Braid HDR object",
        "Braid EK object",
        "Braid CT1 object",
        "Braid CT2 object",
    ]
    .iter()
    .map(|t| spec::frame_total(t))
    .collect();
    assert_eq!(b.cold_terms.len(), 8, "{:?}", b.cold_terms);
    assert_eq!(b.cold_terms[1..5], objects[..]);
    // "about 7.3 KB in all" covers the terms that carry a byte count.
    assert!(b.cold_terms.iter().sum::<usize>() <= b.cold_about);
}

#[test]
fn record_bounds_refuses_altered_text() {
    let line = record_bounds().line;
    let lines: Vec<&str> = TEXT.lines().collect();
    let without: String = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i + 1 != line)
        .map(|(_, l)| format!("{l}\n"))
        .collect();
    assert!(panics(|| RecordBounds::parse(&without)), "missing bullet");
    let twice = format!("{TEXT}\n{}\n", lines[line - 1]);
    assert!(panics(|| RecordBounds::parse(&twice)), "two bullets");
    let wrong_sum = TEXT.replace("(2 x 1,700 + 3 x 1,616", "(2 x 1,701 + 3 x 1,616");
    assert!(
        panics(|| RecordBounds::parse(&wrong_sum)),
        "sum disagrees with prose"
    );
    let wrong_total = TEXT.replace("at most 11,932 bytes", "at most 11,933 bytes");
    assert!(
        panics(|| RecordBounds::parse(&wrong_total)),
        "terms do not add up"
    );
}

#[test]
fn braid_last_index_reads_section_10_5() {
    let last = braid_last_index();
    let line = TEXT
        .lines()
        .find(|l| l.contains("rateless up to index "))
        .unwrap();
    assert!(line.contains(&format!("up to index {last};")));
    let changed = TEXT.replace("after index 254", "after index 253");
    assert!(
        panics(|| braid_last_index_in(&changed)),
        "two different indexes"
    );
    let gone = TEXT.replace("rateless up to index ", "rateless up to ");
    assert!(panics(|| braid_last_index_in(&gone)), "no bullet");
}

#[test]
fn braid_info_suffixes_read_the_label_registry() {
    let suffixes = braid_info_suffixes();
    assert_eq!(suffixes.len(), 4, "{suffixes:?}");
    assert!(suffixes.iter().all(|s| s.starts_with(':')), "{suffixes:?}");
    assert!(spec::labels()
        .iter()
        .any(|l| l.starts_with("cairn/v1/braid_")));
    let gone = TEXT.replace("| `cairn/v1/braid_", "| `cairn/v1/brayd_");
    assert!(panics(|| braid_info_suffixes_in(&gone)), "no row");
}

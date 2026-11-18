//! Stricter helpers for the phase 1 tests. `common/mod.rs` is protected, so the
//! stricter checks live here and in `phase1_*.rs`. Not a test target itself.
#![allow(dead_code)]

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

pub fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/vectors")
}

pub fn unhex(v: &Value) -> Vec<u8> {
    hex::decode(v.as_str().expect("hex string")).expect("valid hex")
}

pub fn arr<const N: usize>(v: &Value) -> [u8; N] {
    unhex(v).try_into().expect("expected length")
}

/// True when the row's "File SHA-256" column (the fourth data column) holds exactly
/// `digest` in backticks. `common::load_vectors` accepts a digest found anywhere in the
/// row, so the "Upstream SHA-256" column would satisfy it too; this does not.
pub fn file_sha_column_is(row: &str, digest: &str) -> bool {
    let cols: Vec<&str> = row.split('|').map(str::trim).collect();
    // ["", file, source, retrieved, file sha, upstream sha, how, ""]
    cols.len() >= 7 && cols[4] == format!("`{digest}`")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Reads a vector file; asserts its hash is in the File SHA-256 column of its own
/// `SOURCE.md` row and on a line of `protected.sha256` (for this path); parses JSON.
pub fn load_vectors_strict(name: &str) -> Value {
    let bytes = std::fs::read(vectors_dir().join(name)).expect("vector file readable");
    let digest = sha256_hex(&bytes);
    let source = std::fs::read_to_string(vectors_dir().join("SOURCE.md")).expect("SOURCE.md");
    let rows: Vec<&str> = source
        .lines()
        .filter(|l| l.starts_with(&format!("| `{name}`")))
        .collect();
    assert_eq!(rows.len(), 1, "{name}: expected exactly one SOURCE.md row");
    assert!(
        file_sha_column_is(rows[0], &digest),
        "{name}: SHA-256 {digest} is not in the File SHA-256 column"
    );
    let manifest = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../protected.sha256"),
    )
    .expect("protected.sha256");
    let want = format!("{digest}  crates/cairn-primitives/tests/vectors/{name}");
    assert!(
        manifest.lines().any(|l| l == want),
        "{name}: not listed in protected.sha256 with its current hash"
    );
    serde_json::from_slice(&bytes).expect("vector file is JSON")
}

/// The sizes a specification section 2 Value cell states: the integers before the first
/// ` bytes`, separated by `, `. Any other form panics naming the row and the cell; the
/// same rule as `suite_sizes` in `conformance/src/spec.rs`.
pub fn parse_value_cell_sizes(label: &str, cell: &str) -> Vec<usize> {
    let cell = cell.trim();
    let (list, _) = cell
        .split_once(" bytes")
        .unwrap_or_else(|| panic!("section 2 row {label:?}: value cell has no ` bytes`: {cell:?}"));
    list.split(", ")
        .map(|n| {
            if (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) {
                n.parse().expect("1 to 9 digits")
            } else {
                panic!("section 2 row {label:?}: token {n:?} is not a size in value cell {cell:?}")
            }
        })
        .collect()
}

/// Sizes in the Value cell of the one section 2 row whose line starts with `| {label}`.
pub fn spec_row_numbers(label: &str) -> Vec<usize> {
    let spec = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/spec/cairn-wire-v0.3.md"
    ))
    .expect("specification readable");
    let prefix = format!("| {label}");
    let rows: Vec<&str> = spec.lines().filter(|l| l.starts_with(&prefix)).collect();
    if rows.len() != 1 {
        panic!(
            "expected exactly one row starting with {prefix:?}, found {}",
            rows.len()
        );
    }
    let cell = rows[0]
        .split('|')
        .nth(2)
        .unwrap_or_else(|| panic!("section 2 row {label:?} has no value cell"));
    parse_value_cell_sizes(label, cell)
}

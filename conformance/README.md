# cairn-conformance

Conformance tests for the frozen wire specification (`docs/spec/cairn-wire-v0.3.md`).
This package is outside the repository's cargo workspace, because a milestone's
tests fail until that milestone is built and must not break `cargo test --workspace`.
It has its own `Cargo.lock`, and path dependencies on the four workspace crates.

## Constants come from the specification

A test never types a size, label or failure ID. It reads it through
`src/spec.rs`, which parses the specification file (embedded with `include_str!`)
and panics, naming what was asked for, on anything unexpected: an unknown title,
a missing table, a Bytes cell that is not a number, an absent `Total:` line.
`tests/spec_reader.rs` tests the reader itself. State tables are counted from 0:
`state_rows("10.3", 1)` is the second state table of §10.3.

## Layout rule

One integration test file per milestone, `tests/<m>.rs`, declaring modules under
`tests/<m>/`. `cargo test --test <m>` then selects exactly one milestone.
Unit test names are the checklist's `test` field (`scripts/gen_checklist.py`).

## Make targets

- `make conformance`: all conformance tests; `make conformance MILESTONE=m1`: one milestone. The exit status is cargo's.
- `make conformance-done`: the reader's tests, then, by exact name, every checklist unit whose status is `done`. A named test that did not run and pass is a failure.
- `make conformance-list MILESTONE=m1`: one line per unit of the milestone (`pass`, `not-implemented`, `fail`, `missing`) and the counts; exit 0 only if no unit is missing.

`make verify` runs only the formatting check and `--test spec_reader`.

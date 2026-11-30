# Existing tests changed by the second U11 merge candidate

Written on 2026-11-30 by the team's tester for the range `2dcfa80..54ca828` (`P=QP` as pushed at 03:31, to the candidate on `pqp/u11-work`). The tester is a session of the same model family as the build, so this is **not a cross-family review**. The tester also **wrote most of the test changes listed here**, so this page is a list, not an independent check of them. By git and reading only; no test was run for this page.

## Existing test files changed

"Existing" means the file was at `2dcfa80`. Five files; no test is removed or renamed; no inline test in a source file is added or changed (`crates/cairn-core/src`, `crates/cairn-accept/src`).

In each STRICTER row the old assertion was "the run's violation list is empty" and the new one is "the list equals exactly these entries"; every other assertion of the test is unchanged. "Dead" and "overtaken" are the two never-read classes.

| File, test | Change | Verdict | Reason |
|---|---|---|---|
| `crates/cairn-accept/tests/smoke.rs`, `probe_not_delivered_seed_5000_loss20_bursty` | now: R dead 7 | STRICTER | the new class is pinned exactly; nothing else allowed |
| `crates/cairn-accept/tests/checker_resync_and_calls.rs`, `seed_2058_bursty_20_reuses_no_resync_entry` | now: I overtaken 1 | STRICTER | same; a reused resync entry would still fail it |
| `crates/cairn-accept/tests/link_exchange.rs`, `a_stay_connected_conversation_has_no_k09_refusal_and_its_first_send_is_accepted` | now: seed 1045 (20%) R overtaken 1, seed 1056 (40%) R dead 16, every other conversation empty | STRICTER | same, over every connected conversation of two cells |
| `crates/cairn-accept/tests/u5_review_probes.rs`, `part_early_conversations_at_40_percent_loss_complete_and_their_k09_cost` | now (40% bursty): 4079 I dead 42, I overtaken 1, R dead 31, R overtaken 1; 4086 I dead 54; 4095 R dead 4; 4127 I overtaken 1; 4158 I dead 19; 4166 R dead 24; 4175 I dead 28; every other conversation empty | STRICTER | same |
| `crates/cairn-accept/tests/c7_delivers.rs`, `seeds_of_faults_a03_and_a16_deliver_under_strict` | now: seed 4050 I dead 2; the other listed seeds empty | STRICTER | same |
| `crates/cairn-accept/tests/c7_delivers.rs`, doc of that test | comment | SAME | says seed 4050 does not deliver every message |
| `crates/cairn-accept/tests/smoke.rs`, comment above seed 5048 | comment | SAME | says which of the three seeds must be clean; tests 5048 and 5201 unchanged |
| `crates/cairn-accept/tests/u5_review_probes.rs`, file header | comment | SAME | says what the file now asserts |

What STRICTER means here, plainly: at `2dcfa80` the checker could not report a never-read message, so these runs passed with that loss unseen. Now it is named and its size fixed. Read as text, the new assertion does accept entries where the old one demanded none: this one class, at these counts, and no other. They are expected failures of the open silent-loss finding, not clean results.

**The comment-only commit `18429a0`** touches six files. Three are the existing files above (`c7_delivers.rs`, `smoke.rs`, `u5_review_probes.rs`); three are files new in this range (`u11_arrived_unread.rs`, `u11_unread_is_a_violation.rs`, `u11_wait_report.rs`). A filter of its whole diff for changed lines that are not comments returns nothing.

**Safety assertions.** No safety assertion is weakened or removed: no counter, entry or key reuse; nothing delivered twice; commit before release; deliver-nothing. Each STRICTER assertion is an equality on the whole violation list, so each of those classes still fails the test. `crates/cairn-accept/src/checker.rs` has no line removed in the range, and no test is removed.

## New test files

| File (under `crates/`) | Tests | What it pins |
|---|---|---|
| `cairn-core/tests/inb_discard_owed_bound.rs` | 4 | the bound of the list of owed discards and a poisoned replacing install |
| `cairn-core/tests/inb_discard_owed_bound_review.rs` | 5 | edge cases of that bound: refusal only when a discard would be made, nothing lost at a full list |
| `cairn-accept/tests/u11_arrived_unread.rs` | 6 | the count of messages that reached the peer and were never read |
| `cairn-accept/tests/u11_arrived_unread_review.rs` | 8 | the count's edges: per-seed figures, a cut receipt, duplicates, `Step::Reboot` |
| `cairn-accept/tests/u11_unread_is_a_violation.rs` | 11 | the class as a violation of every run, its two classes, the runner's exit codes |
| `cairn-accept/tests/u11_unread_review.rs` | 15 | the known-list decision, one cell's output, a duplicate list line, the end of an exit-1 run |
| `cairn-accept/tests/u11_print_rule.rs` | 3 | which failing conversations the runner prints |
| `cairn-accept/tests/u11_wait_report.rs` | 5 | the probe-wait line of every cell |
| `cairn-accept/tests/u11_wait_report_review.rs` | 5 | that line's edges; one test reads the runner's source text, not its behaviour |
| `cairn-accept/tests/u11_capped_in_the_runner.rs` | 3 | the capped cell in the runner (`--cell capped`, no loss arguments) |

Two of the capped cell's tests (`the_runner_runs_a_capped_cell`, `the_capped_cell_matches_the_library`) fail before the capped build and pass after it; both are in this candidate.

Some of these **new** tests compare with less than the whole violation list (a filter, a sum, stats or events only), so a safety violation could pass those particular tests unnoticed. None of them replaces an earlier assertion.

Beside tests, `crates/cairn-core/Cargo.toml` changes in a comment only.

## Protected and frozen files

`git diff --name-only 2dcfa80 54ca828 -- <path>`, one command per path, printed **nothing** for each of:

- `protected.sha256`
- `docs/spec`
- `:(glob)**/tests/vectors/**`
- `conformance`
- `conformance-pairing`
- `stages/00_design/output/threat_model.md` and `model/expected.json` (the other files the manifest names outside those folders)

The manifest at `54ca828` names the wire specification, the threat model, `model/expected.json` and vector files of `crates/cairn-primitives`; all are covered above. Hashes were not recomputed and `scripts/check_protected.py` was not run for this page.

## Maintainer's note

Added by the maintainer when the page was committed. After the tester wrote it, the candidate's code commit became `a92b45b`: one commit after `54ca828` that changes comment lines of the Makefile and no test file. `P=QP` moved from `2dcfa80` to `b0bcf55` by a docs-only fast-forward. Neither changes the list above. Tests that are on the lane `pqp/u11-see` beyond the candidate (three further tests of the capped cell, one of them failing on purpose) are not part of this candidate and not on this page.

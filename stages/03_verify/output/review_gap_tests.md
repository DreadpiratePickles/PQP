# Review gap tests: C8B-2, C8B-7 to C8B-12, S1A-2, S1A-3

This is an AI test-writing session. It wrote none of the code under test and changes no behaviour. It makes no security claim.

Every mutant below was re-created by hand from the reviews' tables, applied alone, and the file was restored with `git checkout -- <file>`. "Survives the existing suites" was checked by running the whole `cairn-core` suite (features `pairing,test-hooks`) without the new tests; the conformance targets were not re-run for it, and the reviews report the same survival there. "Fails on the mutant" is the new test run against the mutant.

## Table

| Id | Mutant | New test (file) | Fails on the mutant | Passes on the real code |
|---|---|---|---|---|
| C8B-2 | a frame accepted twice after a power loss (entry erased only after the receipt commit) | `promotion_is_idempotent_when_the_table_commit_is_lost` (`crates/cairn-core/tests/node.rs`, strengthened) | yes (the old version also failed on this mutant, but only through its table-lost counter) | yes |
| S1A-2 X02 | `Untried` gives `Accepted` | `after_error_maps_every_stage_of_the_receipt_commit` (unit, `src/node/carrier.rs`); `a_refusal_after_open_and_before_any_commit_is_kept_and_writes_nothing` (`tests/s1a_hook_gap_tests.rs`) | yes, both | yes |
| S1A-2 X05 | `Untried` gives `NotCommitted` | the same two tests | yes, both | yes |
| S1A-2 X19 | `Receipt::staged` starts at `Done` | `a_fresh_staged_receipt_has_tried_no_commit` (unit, `src/session/receive.rs`); the hook test | yes, both | yes |
| S1A-3 | a build that reports `NotCommitted` for a cut after the receipt commit (probe mutants: promotion table commit, halt mirror) | `a_cut_after_the_promoting_receipt_commit_is_accepted`, `..._data_rk_receipt_commit_...`, `..._halting_receipt_commit_...` (`tests/s1a_gap_tests.rs`) | yes for both probe mutants (promotion and DATA_RK tests fail on the first, the halt test on the second) | yes |
| C8B-10 M12 | peer `chunk_payload` ignored in `limits` | `the_chunk_limit_is_the_least_of_both_sides_payloads` (`tests/u5_gap_tests.rs`) | yes | yes |
| C8B-12 M19 | stored peer fields accepted with no peer generation | `a_stored_peer_state_that_no_build_writes_does_not_decode` (`tests/u5_gap_tests.rs`) | yes | yes |
| C8B-12 M70 | stored peer fields not range-checked | same test | yes | yes |
| C8B-12 (beside M70) | fragmentation clause of the stored peer state dropped | same test | yes | yes |
| C8B-11 M26 | older K-08 statement counted as accepted | `an_older_k08_statement_that_asks_for_an_answer_is_not_answered` | yes | yes |
| C8B-11 M37 | answer given without acceptance | same test | yes | yes |
| C8B-12 M79 | empty user message not counted as M-06 | `an_empty_user_message_is_counted_as_an_invalid_plaintext` | yes | yes |
| C8B-8 M67 | committed RESYNCs dropped when the statement's commit fails | `a_poll_whose_statement_commit_fails_still_releases_the_committed_resync` | yes | yes |
| C8B-9 M69 | no K-04 at `Session::on_frame` | `the_session_api_refuses_an_oversize_frame_under_a_held_tag_as_k04` | yes | yes |
| C8B-7 M59 | mirror while §6.2 framing is in force | none | not killed | not applicable |

All nine mutants of the C8B-7 to C8B-12 list survived the existing `cairn-core` suite before the new tests, and all are killed now except M59. S1A-4 is the wording fix only (draft `internet-slice.md` §1.3, one sentence).

## Not killed

- **M59 (C8B-7).** The mirror only differs from the real code when `link_peer` is set while the §6.2 framing is still in force. `link_peer` is set only by a successful save of a pairing run, and both machines go to Done in the same step as that save (R: `CommitOk` gives Done; I: the save is the last effect), which puts the §12 framing in force. A new PAIR_START clears both together. A failed save sets no `link_peer`. So no input reaches the difference by reading `wiring.rs` and the machines; it looks equivalent in practice. To kill it, a test would need a machine state that is saved and then Failed, or a test-only way to set `link_peer` without the framing.
- **S1A-3 probe mutants** are also killed by the frozen check (a) units, which use a refused commit with power on. The new tests add the power-cut view; I could not build a mutant that depends on a power cut alone (the store has no "stopped" accessor to key a mutant on).
- **C8B-9 second point** (a K-06 statement that released no frames drops its notices at the session API) and **C8B-12** (statement body freed without zeroing) are not mutants and have no test here.

## The C8B-2 change

In `promotion_is_idempotent_when_the_table_commit_is_lost` the line that re-fed the first frame after the reboot and checked `delivered(...).is_empty()` was replaced by a call to `on_carrier_with_disposition` with the same frame. Nothing was removed: the `delivered` assertion is kept on the re-fed outputs. Added: before the re-feed, the test reads whether R already holds I's statement (the receipt commit was taken). If it does, the copy must be `NoTag`, must write nothing to the medium, and must output nothing, so a frame accepted twice after a power loss fails with its own message. If it does not (the cut came before the receipt commit), the copy must be `Accepted`, the first acceptance. This is stronger because a statement is never delivered, which made the old count blind; now the second acceptance is seen directly. The `table_lost` counter and the rest are unchanged.

## Source changes outside `#[cfg(test)]`

Behind the existing `test-hooks` feature only (nothing changes with it off), for S1A-2 (b):

- `crates/cairn-core/src/session/hooks.rs`: a public `AtomicBool` static `TEST_REFUSE_AFTER_OPEN` (about 6 lines with its comment).
- `crates/cairn-core/src/session.rs`: a two-line `pub use` of it.
- `crates/cairn-core/src/session/receive.rs`: 4 lines in `receive_inner` right after the undo point: while the flag is set, clear it and return `Reject(M07)`.

About 14 lines in all. No oracle-hashed file was touched. The flag is process-wide, so `s1a_hook_gap_tests.rs` holds one test only. `#[cfg(test)]` unit tests were added in `src/node/carrier.rs` and `src/session/receive.rs`.

## Gates

| Command | Exit | Result |
|---|---|---|
| `cargo fmt --check` | 0 | clean |
| `cargo clippy -p cairn-core --all-targets --features pairing,test-hooks --locked -- -D warnings` | 0 | clean (only the vendored FrodoKEM crate's existing warnings) |
| `shasum -a 256 -c stages/02_build/loop/<m>/oracle.sha256` for c7, c8, c9, f0, m3, m4a, m4b, s1a | 0 each | all OK |
| `make conformance-done` | 0 | m3 76, m4a 37, m4b 54, s1a 27 done tests pass (and the earlier milestones) |
| `make verify` (once, in the background) | 2 | stopped at `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan` (debug build): `m7_loaded_rows_keep_no_secret_of_each_other` fails, freed blocks holding S_0, B_init and x_0 |
| every `make verify` line after that one, run one by one | 0 each | release `m2_heap_scan`, m1 targets, the three riscv builds, both `cargo deny` runs, the three remaining clippy lines, and the six Python checks |

The `m2_heap_scan` failure is not caused by this work: with the four `crates/cairn-core/src` files restored to `origin/P=QP` (no hook, no unit tests) the same test fails the same way, three runs out of three, in this worktree. It is a debug-build heap scan that depends on allocator behaviour; the release run passes. I did not investigate it. The gate is therefore not green here and is reported as failed, not claimed.

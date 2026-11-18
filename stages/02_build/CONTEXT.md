# Stage: 02_build

## Objective
Implement the specification as `no_std` Rust crates, tests first, until the gate command passes.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `docs/spec/` | 3 | frozen specification | yes | the section for the unit |
| `docs/superpowers/plans/` | 3 | task plan | yes | the current task |
| `CLAUDE.md` | 0 | global constraints | yes | Global Constraints |

## Process
1. Write the failing test and confirm it fails for the expected reason.
2. Implement the smallest change that passes it.
3. Run `make verify` before every commit.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `crates/` | Rust workspace members | 03_verify |
| `model/` | proof files | 03_verify |

## Verify
`make verify` exits 0.

## Approval
Feature branches may be pushed to the private repository `PQP` after the secret scan passes (owner's instruction of 2026-11-17, see `CLAUDE.md`). Merging to `main`, making the repository public, publication, release, spending and radio transmission need Bobby; so does any install not covered by his pre-approval. Vector files, the frozen spec and existing tests are protected.

## Failure Behavior
The same failure three times in a row stops the task as "Blocked: needs a human", with evidence preserved. A needed change to a protected file stops the task.

## Loop
Kind: build-down.
Oracle: for unit U of milestone M, in this order: `python3.11 scripts/check_protected.py --require-core protected.sha256`; `cargo test --manifest-path conformance/Cargo.toml --locked --test <M> -- --exact <test of U>`; the same for every unit already done in M and every earlier milestone (`make conformance-done`); `make verify`; from Task 15 on, `make accept-smoke`. Green means every command exits 0. Green is not acceptance.
Oracle protection: the runner, not the worker, decides. (1) It reads the protected set from the controlling checkout (`stages/02_build/loop/protected_paths.txt` plus every test file that exists at the kept commit) and stops the loop if the worker's commit modifies, deletes or renames any of them, or adds a file outside the mutable list and the narrow list of places a new test may go. (2) It runs the oracle in a scratch tree made from the worker's commit with every protected path checked out again from the kept commit, read-only, so an edited test cannot vote; after the oracle's commands it checks that those paths are still unchanged, because the code under test runs inside the oracle. (3) It pins the kept commit by SHA in its own state and moves it only from that SHA; it runs its own git commands with hooks, file-system monitors and external diff tools disabled. (4) It refuses to start if `protected.sha256` does not hash to `trusted_manifest_sha256` in its configuration or if a protected path differs between the trusted baseline and the kept commit. A unit's test must be seen to run and pass by name; zero tests run is a failure. Worker sessions also run with Edit and Write denied on the protected globs; that is a second layer, not the protection. Limit: worker and runner are the same operating-system user, so this detects tampering through the worker's commits and through the oracle run; it does not sandbox a worker that writes into the controlling checkout by absolute path.
Held-out check: Task 18's conversation suite and Task 19's planted-fault checks, kept in a checkout the worker's worktree does not contain and run only by the Phase 1 verifier.
Unit per iteration: one checklist unit (one specification row or rule).
Revises against: the unit's entry, and the evidence file of the unit's last failed iteration (failing command, exit status, first 60 lines of output).
Mutable / protected: mutable are `crates/cairn-store/src/**`, `crates/cairn-core/src/**`, new files under `crates/cairn-store/tests/` and `crates/cairn-core/tests/`, and the two crates' `README.md`. Everything else is protected; public signatures in the milestone skeleton may not change.
Isolation: a fresh clone per iteration, outside the repository folder, with its own git directory (a linked worktree would share refs, hooks and configuration with the controlling repository); `loop/<M>/kept` lives in the controlling repository, cut from the milestone baseline commit; each iteration works in the clone on its own branch `loop/<M>/<unit>-<n>` cut from kept. The runner never runs git inside a repository the worker has touched (its configuration could execute there): it fetches that branch from the controlling side with only the file transport allowed, then deletes the clone. Worker and oracle have separate build caches. A failed iteration's branch is left as evidence and never merged. Nothing in the loop pushes, installs, or touches `main`.
Worker / judge: worker is the standard tier, one fresh session per iteration: a headless session the runner starts (`run`), or, while the command line cannot start one, a standard-tier subagent that the controlling session starts in the clone the runner prepared (`prepare`, then `judge`). There is no model judge.
Runner: `scripts/loop_runner.py`. It picks the unit and makes the clone; it starts the worker with an argument array (`run`), or hands the unit and the clone to the controlling session (`prepare`) and takes the committed result back (`judge`). In both forms it alone enforces every stop below, keeps or leaves each iteration, and writes all state. A completion message from the worker is ignored.
State: `stages/02_build/loop/<M>/checklist.json`, `progress.md` (appended by the worker: what it tried and learned), `results.tsv` (appended by the runner: iteration, unit, kept or not, first failing command, first error line, seconds, commit), `evidence/`, and the commits. Read first, updated last.
Context: fresh per iteration with that handoff. A unit is small and the state files carry everything the next one needs; one long session would carry forty units of stale context.
Stop: checklist empty and oracle green; budget per milestone of `2 x units + 5` iterations, 8 hours of wall time, 40 minutes and `--max-budget-usd 4` per iteration (with `prepare` and `judge` the runner cannot kill the worker or cap its cost: an iteration judged after its 40 minutes is left, never kept, and the cost cap does not apply) (the owner sets these in `config.json`; the runner refuses to start without all four); no unit done in 5 consecutive iterations; the same unit failing the same command with the same first error line 3 times in a row; a protected path changed; the worker writes `BLOCKED.md`.
On stop: `kept` is the best-so-far and is never moved back; the runner prints the stop reason and the path of `results.tsv`; the controller reports to the owner. A stop other than "checklist empty" is "Blocked: needs a human".
Single-pass baseline: measured once, on Task 9, by `loop_runner.py baseline`: one standard-tier session given the whole milestone and the same oracle, in a second worktree, capped at what the loop spent. Result and the keep-or-retire decision go to `stages/02_build/output/loop_baseline.md`. If the single pass reaches the same green at lower cost, later milestones use it with the same runner-side protection and oracle.

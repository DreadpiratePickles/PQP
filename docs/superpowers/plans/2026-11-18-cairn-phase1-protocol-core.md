# Cairn Phase 1: Protocol Core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Tasks 9 to 15 run their implementation step through the build-down loop of Task 2, not through a free-running agent.

**Goal:** Paired messaging between two simulated nodes on a computer, implementing the frozen wire specification section by section, proven by a protected conformance suite, JSON test vectors and 10,000 simulated conversations per loss cell with no dead session and no reuse of a key, tag entry or counter.

**Architecture:** Two new `no_std` crates beside the Phase 0 ones. `cairn-store` implements specification §8 over a small storage-medium trait, with an in-memory medium that can lose power at any step. `cairn-core` holds the protocol as state machines that do no input or output: each takes an event and returns effects, and one function commits the store and only then releases frames and deliveries (§7.3 step 4, §7.4 step 7). A host-only crate `cairn-accept` drives two nodes over `cairn-sim` and checks the invariants. The conformance tests live in a package outside the workspace so that `make verify` stays green while units are still pending.

**Tech Stack:** Rust 1.99.1 (`no_std`, `forbid(unsafe_code)`); the Phase 0 crates; `libcrux-ml-kem` =0.0.11 with feature `incremental` (spike of 2026-11-18); a SHA3-256, an Ed25519 and an ML-DSA-65 verification library chosen in Task 6 behind the dependency gate; `python3.11` for deterministic scripts; ProVerif 2.05; the `claude` command line (2.1.321 on the build machine) as the loop's worker process.

**Spec:** `docs/spec/cairn-wire-v0.3.md` (frozen, revision 5; revision 6 is Task 1), cited below as §n. Requirements R1 to R12: `docs/roadmap.md`. Threat model: `stages/00_design/output/threat_model.md`. The Braid itself: Signal's ML-KEM Braid specification, <https://signal.org/docs/specifications/mlkembraid/> (revision 1), read at implementation time with its SHA-256 recorded; Signal's code is never read into this repository (AGPL-3.0).

## Global Constraints

- Everything in `CLAUDE.md` "Global Constraints" applies unchanged: toolchain 1.99.1; every crate except `cairn-sim` and `cairn-accept` is `#![no_std]` and builds for `riscv32imac-unknown-none-elf` (R11); `#![forbid(unsafe_code)]`; dependency licences MIT, Apache-2.0 or BSD-3-Clause only (R12); one line of justification per dependency in the owning crate's `README.md`; no panic and no partial output on any input (R9); `python3.11`, never `python`; explicit files in every commit, never `git add .`.
- **No constant is typed from memory.** Code constants that the specification fixes (sizes, counts, caps, labels, type codes, failure IDs, allowances) are checked by conformance tests that parse the frozen specification file (`conformance/src/spec.rs`, Task 8). This plan names constants by section and never restates their values; where a number appears here it is this plan's own decision and says so.
- **Protected files.** The frozen specification, the threat model, `model/expected.json`, every file under any `tests/vectors/`, every existing test, `conformance/**` once reviewed, `protected.sha256`, `Makefile`, `deny.toml`, `rust-toolchain.toml`, `scripts/**`, every `Cargo.toml` and `Cargo.lock`. A worker may add test files; it may not edit or delete a protected file. A needed change stops the task as "Blocked: needs a human".
- **When a fix would change a signature or a behaviour that an existing test pins,** add the new function beside the old one and move callers to it; do not edit the test. If that is not possible, stop as Blocked and name the test.
- A dependency, its version and its features are decisions. An implementer may not add, swap or re-version a crate; a crate that does not build or fails its vectors stops the task for the controller.
- Sans-I/O rule: no module of `cairn-core` except `node.rs` touches the store, the entropy source or a clock, and `node.rs` releases a frame or a delivery only after the commit that records it has succeeded.
- Secrets are held in `SecretBytes` or a type that zeroizes on drop, are never `Clone`, `Debug` or `Copy`, and are compared in constant time.
- Model tier is set explicitly on every agent. Standard tier: loop workers, Tasks 2, 3, 4, 5, 6, 8, 16, 17, and the oracle authors of Tasks 10, 12 and 15. Deep tier: Tasks 1 and 7, the oracle authors of Tasks 9, 11, 13 and 14, Task 18, and every review. Tier names map to models in `stages/02_build/loop/config.json`, never in a script.
- Nothing in this phase transmits on a radio, opens a network connection from a test, merges to `main`, publishes or spends. Feature branches are pushed only by `make push-check && git push` (Task 2).

## Review Focus

1. **A message longer than the carrier allows.** §7.1 bounds a DATA body by the carrier's largest frame (§12) but §13 has no row for the sending side. Expected: `Node::send` returns `CoreError::BodyTooLong` (and `BodyEmpty` for a zero-length body), sends nothing, changes no state. Test in Task 15.
2. **Typing while the link is down.** §7.6 says a capped sender queues messages; the specification gives the queue no bound. Expected: the queue holds at most `NodeConfig::max_queued` bodies and the next `send` returns `CoreError::QueueFull`; nothing is dropped silently. Test in Task 15.
3. **A pairing link that delivers bytes in pieces.** §6.2 defines records, not how a stream splits them. Expected: `Node::on_pairing_link` gives the same result for any split of the same bytes, never buffers more than the flight it expects next, and rejects on the 4-byte length before buffering (P-05). Test in Task 14.
4. **A carrier frame longer than the profile's largest frame.** §13 M-01 covers short frames only. Expected: silent reject before any tag lookup or AEAD trial, with no allocation proportional to the input. Test in Task 10.
5. **A clock that stops, jumps or wraps.** §7.6 uses the node's monotonic timer for the reply rate only. Expected: `Node::tick` with an equal, smaller or wrapped value never panics, never allows more replies than the §7.6 schedule, and never blocks a reply for longer than the schedule's longest interval. Test in Task 11.

## Task order

Task 0 is the owner's. Tasks 2, 3, 4, 5, 6, 7 and 8 are independent of each other and of Task 1 (Task 8's Makefile lines follow Task 2's), and all finish before any loop runs. Then Tasks 9 to 15 in order (each consumes the one before); Task 13 also needs Task 1, Task 14 needs decisions D2 and D5 of Task 0. Task 16 grows with each milestone and closes after Task 15. Tasks 17 and 18 need Task 15's `Node`; Task 18's author never sees Task 17's seeds and the implementers never see Task 18. Task 19 is last.

## File structure

| Path | Responsibility |
|---|---|
| `crates/cairn-primitives/src/{hash,sig,mlkem768_inc}.rs` | SHA-256 and SHA3-256, signature verification, incremental ML-KEM-768 (Task 6) |
| `crates/cairn-store/src/{lib,medium,record,keyring,commit,boot,mem}.rs` | §8: medium trait, record and slot codecs, key ratchet, commit, boot, in-memory medium |
| `crates/cairn-core/src/labels.rs`, `error.rs`, `profile.rs` | §3 labels, §13 failure IDs, §12 profiles |
| `crates/cairn-core/src/combine.rs` | §4.2 |
| `crates/cairn-core/src/frame.rs` | §7.1 frame and plaintext codecs |
| `crates/cairn-core/src/chain.rs`, `skipped.rs` | §7.2, §7.5 |
| `crates/cairn-core/src/resync.rs` | §7.6 |
| `crates/cairn-core/src/ratchet.rs` | §9 |
| `crates/cairn-core/src/braid/{auth,sender,receiver,transport}.rs` | §10, §11 binding |
| `crates/cairn-core/src/cert.rs`, `controller.rs`, `pairing/{flights,derive,initiator,responder}.rs` | §5, §6 |
| `crates/cairn-core/src/session.rs`, `codec.rs`, `node.rs`, `audit.rs` | one session; hot and cold record bytes; the node; the audit hook |
| `conformance/` (own `[workspace]`) | one test per specification row or rule, parsing constants from the frozen file |
| `crates/cairn-accept/` (host only) | conversation driver, invariant checker, visible suite, measurements, vector generator |
| `scripts/loop_runner.py`, `scripts/gen_checklist.py`, `scripts/r7_budget.py`, `scripts/vector_check.py` | loop runner; unit checklist from the specification's tables; §10.5 arithmetic; independent re-derivation of vectors |
| `stages/02_build/loop/` | loop configuration, per-milestone checklist, progress log, results table, evidence |

No file exceeds 400 lines without a stated reason; a state machine whose table is longer is split by state group.

## Milestone procedure (Tasks 9 to 15)

Each milestone task has the same six steps; the task gives only what differs.

- **Step A, skeleton and oracle (single pass; not the implementer).** The oracle author reads the cited sections and this task's Interfaces, then writes: the public skeleton in the crate (every function body returns `Err(..::NotImplemented)`), the conformance tests under `conformance/tests/<milestone>/` (layout rule in Task 8), and the checklist `stages/02_build/loop/<milestone>/checklist.json`. Table units come from `python3.11 scripts/gen_checklist.py <milestone>`, which reads the state tables and §13 rows from the frozen file; rule units are the ones this task lists. One test per unit, named `<unit id in snake case>`; a row test asserts the row's action and next state from the row's state, event and guard, and a reject test also asserts that the store is unchanged and nothing is delivered. Skeleton rules added 2026-11-18 after the deep-tier review of the runner, because a worker can change anything in a mutable file: (1) each crate root `lib.rs` holds only the crate attributes, the `mod` lines and re-exports, and is protected; (2) every public type that a conformance test compares, prints or pattern-matches is defined with its derives in a skeleton file that holds no behaviour, and those files are listed for Step C to protect; (3) a conformance test calls no macro exported by the crates under test and compares only through core types or the derived implementations in protected files; (4) the checklist's `test` field is the bare test name of the layout rule in Task 8.
- **Step B, red.** `make conformance-list MILESTONE=<m>` shows every unit test failing with `NotImplemented` and nothing else; `make verify` exits 0.
- **Step C, oracle review (deep tier, different session).** The reviewer compares each test with its specification row and returns PASS or a list of wrong, missing or vacuous tests to `stages/03_verify/output/<milestone>_oracle_review.md`. The reviewer also checks the four skeleton rules of Step A. After PASS the controller adds the files to the trusted protected set (Task 2), including the crate roots and the type-definition files in `stages/02_build/loop/protected_paths.txt`.
- **Step D, build-down loop.** `python3.11 scripts/loop_runner.py run --milestone <m>`, or, while the headless command line cannot start a worker, `prepare` and `judge` with a standard-tier subagent as the worker (`stages/02_build/loop/README.md`). The `## Loop` contract below governs it.
- **Step E, milestone review (deep tier, different session).** Input: the specification sections, the diff `baseline..kept`, the results table. It runs `make verify` and `make conformance MILESTONE=<m>`, reads for R9 (panics, partial output), erasure (R3, R10) and secrets in errors or logs, and writes `stages/03_verify/output/<milestone>_review.md` with PASS, FAIL or BLOCKED.
- **Step F, land.** The controller merges `loop/<m>/kept` into `phase1-core` (fast-forward), commits the milestone's checklist with its final statuses (so `make conformance-done` re-runs its units during later milestones), updates `docs/status.md`, runs `make push-check && git push origin phase1-core`.

## Loop

This section is installed verbatim into `stages/02_build/CONTEXT.md` by Task 2.

```markdown
## Loop
Kind: build-down.
Oracle: for unit U of milestone M, in this order: `python3.11 scripts/check_protected.py --require-core protected.sha256`; `cargo test --manifest-path conformance/Cargo.toml --locked --test <M> -- --exact <the test of every unit already done in M, then the test of U>`, a command the runner builds itself from its own checklist (the copy of the checklist inside the scratch tree is the trusted one and shows no done unit) and runs in one call, each name being seen to run and pass by name; `make conformance-done` for every earlier milestone (their checklists are committed with their final statuses when the milestone closes); `make verify`; from Task 15 on, `make accept-smoke`. Green means every command exits 0. Command 1 runs in the scratch tree after every protected path was restored from the kept commit, so it cannot fail there and is not protection there; it guards the controlling checkout at the start of a run. Green is not acceptance.
Oracle protection: the runner, not the worker, decides. (1) It reads the protected set from the controlling checkout (`stages/02_build/loop/protected_paths.txt`, the configuration's `protected_extra_globs` which name the two crate roots `crates/cairn-store/src/lib.rs` and `crates/cairn-core/src/lib.rs` that hold `#![no_std]` and `#![forbid(unsafe_code)]`, plus every test file that exists at the kept commit; a protected path wins over a mutable glob that also matches it) and stops the loop if the worker's commit modifies, deletes or renames any of them, or adds a file outside the mutable list and the narrow list of places a new test may go. (2) It runs the oracle in a scratch tree made from the worker's commit with every protected path checked out again from the kept commit, read-only, so an edited test cannot vote; after the oracle's commands it checks that those paths are still unchanged without running git in the scratch tree (the code under test could rewrite its `.git`): it hashes each protected file against the object ids listed from the controlling repository, checks modes and links, and refuses any file that is in neither the kept nor the worker's commit, is not under a mutable glob and is not configured build output. An error in that check is the same stop. (3) It pins the kept commit by SHA in its own state and moves it only from that SHA; it runs its own git commands with hooks, file-system monitors, external diff tools and the global and system git configuration disabled. (4) It refuses to start if `protected.sha256` does not hash to `trusted_manifest_sha256` in its configuration or if a protected path differs between the trusted baseline and the kept commit. (5) Before the oracle it applies a source check to every file the worker's commit adds or changes: `extern crate std` (any spelling) and any inner attribute `#![` are refused, and a new test crate may not use `std::process`, `process::exit`, `process::abort` or `libc`; a hit is a failed iteration named `source-check`. This check is a tripwire against the plausible routes to std and to a forged test result, not a proof. (6) It compares the controlling checkout's HEAD and tracked changes and the hashes of its own configuration, protected list, worker prompt, manifest and scripts against the values recorded when the loop started, checked before each iteration, before judging and again after the oracle; a difference is a security stop. The command-line entry point needs `--expect-config-sha256`, so the configuration cannot be swapped unnoticed. (7) A security stop (protected path changed, changed during the oracle, the integrity check, `kept` moved, a cargo configuration found above the scratch tree or a changed `$CARGO_HOME` configuration) is written to the state, is refused by `run`, `prepare` and `judge`, and is cleared only by `clear-stop --reason`, which records the reason and the time in `results.tsv`; `--reset-stops` clears only the counters. A unit's test must be seen to run and pass by name (the line `test <name> ... ok` with exactly that name); zero tests run is a failure. Worker sessions also run with Edit and Write denied on the protected globs; that is a second layer, not the protection. Limit: worker, oracle and runner are the same operating-system user and there is no operating-system sandbox. The tripwires above (snapshot, tamper check without git, scratch root outside the repository, refusal of cargo configuration above it, a fixed `$CARGO_HOME` configuration, no global git configuration, an empty build cache for the final oracle) detect the plausible routes of a worker or of code under test; they do not stop a deliberate same-user attacker who avoids every one of them.
Held-out check: Task 18's conversation suite and Task 19's planted-fault checks, kept in a checkout the worker's worktree does not contain and run only by the Phase 1 verifier.
Unit per iteration: one checklist unit (one specification row or rule).
Revises against: the unit's entry, and the evidence file of the unit's last failed iteration (failing command, exit status, first 60 lines of output).
Mutable / protected: mutable are `crates/cairn-store/src/**`, `crates/cairn-core/src/**`, new files under `crates/cairn-store/tests/` and `crates/cairn-core/tests/`, and the two crates' `README.md`. Everything else is protected; public signatures in the milestone skeleton may not change.
Isolation: a fresh clone per iteration at its own path `<loop_clone>-<unit>-<n>`, outside the repository folder, with its own git directory (a linked worktree would share refs, hooks and configuration with the controlling repository); it is built under a random sibling name and renamed into place only after the runner's own `clone`, `checkout` and `config` commands have finished, so nothing the runner runs executes in a directory an earlier worker could know, and a path that already exists at the final name is a stop, never a delete. `loop/<M>/kept` lives in the controlling repository, cut from the milestone baseline commit; each iteration works in the clone on its own branch `loop/<M>/<unit>-<n>` cut from kept. The runner never runs git inside a repository the worker has touched (its configuration could execute there): it fetches that branch from the controlling side with only the file transport allowed, then deletes the clone. The oracle runs in a scratch tree under the runner's `scratch_root`, outside the repository and the clones. Worker and oracle have separate build caches; each iteration's oracle keeps the persistent oracle cache, but the final "checklist empty" oracle builds in an empty cache inside the scratch root, so a poisoned cache cannot carry a milestone to its end. A failed iteration's branch is left as evidence and never merged. Nothing in the loop pushes, installs, or touches `main`.
Worker / judge: worker is the standard tier, one fresh session per iteration: a headless session the runner starts (`run`), or, while the command line cannot start one, a standard-tier subagent that the controlling session starts in the clone the runner prepared (`prepare`, then `judge`). There is no model judge.
Runner: `scripts/loop_runner.py`. It picks the unit and makes the clone; it starts the worker with an argument array (`run`), or hands the unit and the clone to the controlling session (`prepare`) and takes the committed result back (`judge`). In both forms it alone enforces every stop below, keeps or leaves each iteration, and writes all state. A completion message from the worker is ignored.
State: `stages/02_build/loop/<M>/checklist.json`, `progress.md` (appended by the worker: what it tried and learned), `results.tsv` (appended by the runner: iteration, unit, kept or not, first failing command, first error line, seconds, commit), `evidence/`, and the commits. Read first, updated last.
Context: fresh per iteration with that handoff. A unit is small and the state files carry everything the next one needs; one long session would carry forty units of stale context.
Stop: checklist empty and oracle green; budget per milestone of `2 x units + 5` iterations, 8 hours of wall time, 40 minutes and `--max-budget-usd 4` per iteration (with `prepare` and `judge` the runner cannot kill the worker or cap its cost: an iteration judged after its 40 minutes is left, never kept, and the cost cap does not apply) (the owner sets these in `config.json`; the runner refuses to start without all four); no unit done in 5 consecutive iterations; the same unit failing the same command with the same first error line 3 times in a row (the first line that looks like an error, with the scratch tree path replaced by `<tree>`, so a path that changes every iteration cannot hide a repeat); a protected path changed; the worker writes `BLOCKED.md`.
On stop: `kept` is the best-so-far and is never moved back; the runner prints the stop reason and the path of `results.tsv`; the controller reports to the owner. A stop other than "checklist empty" is "Blocked: needs a human".
Single-pass baseline: measured once, on Task 9, by `loop_runner.py baseline`: one standard-tier session given the whole milestone and the same oracle, in a second worktree, capped at what the loop spent. Result and the keep-or-retire decision go to `stages/02_build/output/loop_baseline.md`. If the single pass reaches the same green at lower cost, later milestones use it with the same runner-side protection and oracle.
```

---

### Task 0: The owner's decisions

**Files:**
- Modify: `stages/00_design/output/decisions.md` (append one dated entry per decision, with who decided)
- Modify: `docs/phase1-prerequisites.md` (tick the gates decided)

No code. Each line blocks the tasks named.

- [x] **D1: ratify specification revision 5.** Closed on 2026-11-18: pull request 1 (Phase 0) was merged to `main` as commit `57d1bd5`, which the controlling session records as the owner's approval of revision 5 (`decisions.md`).
- [x] **D2: FrodoKEM-1344 and the no-standard-library rule.** Decided by the owner on 2026-11-18: option 1, keep it on the node through the patched copy of the pinned crate (`decisions.md`, "FrodoKEM option decided by the owner"). The suite and the specification are unchanged; Task 6 Step 7 follows option 1. Phase 3 carries the two conditions (heap fits, allocation failure fails closed).
- [ ] **D3: correct the Braid header hash in a revision 6** (the only maintained library carries `SHA3-256(ek_vector || ek_seed)`; §10.2 and §10.3 say the other order; `decisions.md`, "Incremental ML-KEM", 2026-11-18). Blocks Task 13.
- [ ] **D4: licence scope for `libcrux-ml-kem`.** Its lock file reaches `libloading` (ISC) through a build path that exists only under `cfg(valgrind_ct_test)`. Choose a scoped exception for that one crate, as was done for `unicode-ident`, or a target-scoped licence check. Blocks Task 6.
- [ ] **D5: signature libraries.** §5 and §6.4 make the node verify an Ed25519 and an ML-DSA-65 signature at pairing and at CERT_INSTALL; the roadmap's dependency table names neither. Approve the candidates Task 6 puts through the dependency gate. Blocks Task 14.
- [ ] **D6: execution approach and the loop's budget numbers** (the `## Loop` section's Stop line), and when to start, given the weekly usage limit.
- [ ] **D7 (carried, not blocking):** a static FrodoKEM key in device certificates (`decisions.md`, "Decision for the owner").

### Task 1: Specification revision 6

**Files:**
- Modify: `docs/spec/cairn-wire-v0.3.md` (new revision; protected, so only under D3 and only by this task)
- Modify: `protected.sha256`, `stages/00_design/output/decisions.md`, `model/README.md` (revision note)
- Create: `stages/03_verify/output/spec_r6_review.md`

Single pass with a human gate: an author (deep tier), a separate reviewer (deep tier), then the owner. Loop check: no oracle beyond the lint and a reviewer, so no loop.

- [ ] **Step 1: Write the revision.** Changes, and nothing else: (a) §10.2, §10.3 (rows that compare with `hek`) and §2: `hek` is the second half of the pinned library's 64-byte header, `SHA3-256(ek_vector || ek_seed)`, which is the hash FIPS 203 takes over its encapsulation key; state that this differs from the Braid text and why (Encaps1 needs that hash); (b) §10.1 and §15.2: record the spike's verified facts (header, vector and ciphertext part sizes, that `ct1 || ct2` is a standard ML-KEM-768 ciphertext, the Encaps1 state size, that the feature builds without the standard library) and close the gate; (c) §8 record size bound: the Encaps1 state size now sourced; (d) Minor 9: cite `kat.rs` and FIPS 203 Table 3 for the ML-KEM sizes; (e) Minor 10: the threat-model cell the final review flagged; (f) whatever D2 decided, exactly as §15.3 "FrodoKEM" prescribes if FrodoKEM leaves the suite; (g) a gap this plan found: §6.4 sends the hello over the pairing link after Done but §6.2 defines only flight records there, so state how a §7 frame is delimited on the pairing link (the fast link record of §12 is the obvious choice); (h) a "Changes in revision 6" section.
- [ ] **Step 2: Lint.** `python3.11 scripts/check_spec.py docs/spec` exits 0.
- [ ] **Step 3: Review.** The reviewer checks every changed sentence against `spikes/incremental-mlkem/RESULT.md` and the fetched Braid text, and checks that no on-air size, state row or derivation changed other than the `hek` input order (and D2's consequences). Verdict PASS or the list of faults.
- [ ] **Step 4: Model.** If D2 changed the suite, drop or change P2c as §15.3 says and run `make model`; otherwise state in `model/README.md` that `healing.pv` does not model `hek` (check by reading it) and that no query changed.
- [ ] **Step 5: Owner approves; then** update `protected.sha256` with the new hashes and commit the specification, manifest, decisions entry and review together.

### Task 2: Mechanical protection, the loop runner and the push gate

**Files:**
- Create: `scripts/loop_runner.py`, `scripts/tests/test_loop_runner.py`, `scripts/gen_checklist.py`, `scripts/tests/test_gen_checklist.py`
- Create: `stages/02_build/loop/config.json`, `stages/02_build/loop/protected_paths.txt`, `stages/02_build/loop/worker_prompt.md`, `stages/02_build/loop/worker_settings.json`
- Modify: `scripts/check_protected.py`, `scripts/tests/test_check_protected.py` (add tests only), `stages/02_build/CONTEXT.md`, `Makefile`, `.gitleaks.toml`

**Interfaces:**
- Produces: `python3.11 scripts/loop_runner.py {check-config | run --milestone M | status --milestone M | baseline --milestone M}`; exit 0 only when the checklist is empty and the oracle is green; exit 3 on any other stop, with the reason on the last line.
- Produces: `python3.11 scripts/gen_checklist.py <milestone>` printing checklist JSON: `{"milestone", "baseline", "units": [{"id", "spec", "spec_line", "test", "deps", "status", "iterations", "kept_commit"}]}`, `status` one of `pending`, `done`, `blocked`.
- Produces: `make push-check` (runs `gitleaks detect --no-banner` and exits with its status), `make conformance`, `make conformance-done`, `make conformance-list`, `make accept-smoke`, `make accept` (the last two are filled in by Task 17 and until then print "not built yet" and exit 1).
- `config.json` keys: `worker_model`, `worker_command` (argument array), `permission_mode`, `max_iterations_factor`, `max_iterations_extra`, `milestone_wall_s`, `iteration_timeout_s`, `iteration_usd`, `no_progress_iterations`, `same_failure_iterations`, `trusted_baseline_commit`, `trusted_manifest_sha256`, `loop_clone`, `oracle_commands`, `regression_commands`, `unit_test_ran_pattern`, `test_globs`, `mutable_globs`, `new_test_globs`.

- [x] **Step 1: Write the failing runner tests** in `scripts/tests/test_loop_runner.py`, each against a temporary git repository with a fake worker (a script named in `worker_command`) and a fake oracle:
  - `test_keeps_iteration_when_oracle_green` asserts `kept` advanced, the unit is `done`, one `results.tsv` row.
  - `test_leaves_iteration_when_oracle_red` asserts `kept` unchanged, branch `loop/M/<unit>-1` exists, evidence file written.
  - `test_stops_when_worker_edits_protected_file` (fake worker changes a listed path and makes the oracle pass) asserts exit 3, reason `protected path changed`, `kept` unchanged.
  - `test_oracle_runs_with_trusted_copies` (fake worker rewrites an existing test to pass and the runner is told not to stop) asserts the scratch tree's copy equals the baseline's.
  - `test_stops_on_same_failure_three_times`, `test_stops_on_no_progress`, `test_stops_on_iteration_budget`, `test_stops_on_wall_time`, `test_kills_worker_at_iteration_timeout`, `test_blocked_file_stops`.
  - `test_refuses_to_start_without_budget_numbers` and `test_refuses_to_start_when_manifest_hash_differs`.
  - `test_worker_started_with_argument_array` asserts no shell and that a prompt containing `$(touch x)` creates no file.
  - `test_never_pushes` asserts the runner's command log contains no `push`.
- [x] **Step 2: Run** `python3.11 scripts/run_py_tests.py`; expected: the new tests fail with `ModuleNotFoundError: loop_runner`.
- [x] **Step 3: Implement `scripts/loop_runner.py`** to the `## Loop` contract. Standard library only; every subprocess is an argument array; all state written with write-then-rename.
- [x] **Step 4: `gen_checklist.py`.** Tests first: `test_rows_of_6_4_initiator_match_spec_table` (count equals the number of rows the lint's own table parser returns for that table), `test_every_failure_row_of_13_has_a_unit`, `test_unit_ids_are_unique_and_stable` (two runs print identical bytes). Units are named `<milestone>-s<section>-<table>-<row number>`; reuse `scripts/check_spec.py`'s table functions by import, do not copy them.
- [x] **Step 5: Harden `check_protected.py`** (final review N-1, N-3). New tests: `test_nul_in_manifest_path_is_bad_path` (no traceback, exit 1), `test_required_entries_cannot_be_removed` (deleting the specification, threat model or `model/expected.json` line gives code `required_missing`), `test_empty_manifest_fails`. Required entries are a constant in the script.
- [x] **Step 6: Push gate and secret scan** (Minor 6). Anchor the `.gitleaks.toml` allowlist regex at both ends; document in `README.md` that a push is `make push-check && git push` and that the scan is never piped (the `push-check` target and `.gitleaksignore` exist since 2026-11-18, after a pipe hid two false positives; `decisions.md`); add a test that `make push-check` exits non-zero on a planted fake key in a scratch repository.
- [x] **Step 7: Install the `## Loop` section** into `stages/02_build/CONTEXT.md`, write `worker_prompt.md` (the unit, the mutable and protected lists, "Blocked: needs a human" as an allowed outcome written to `BLOCKED.md`, commit explicit files) and `worker_settings.json` (deny Edit and Write on the protected globs, deny `git push`, deny network tools).
- [ ] **Step 8: Prove the budget flag.** (Tried 2026-11-18: the command line could not authenticate from the shell, so this is open; `stages/02_build/output/loop_setup.md` lists it with the other steps before a first loop run.) Run one worker whose prompt is "reply OK" with `--max-budget-usd 0.01` and record in `stages/02_build/output/loop_setup.md` whether the command line stopped it. If the flag has no effect under the owner's plan, say so there and in the contract: the iteration count and the two time limits are then the whole budget.
- [x] **Step 9:** `make verify` exits 0. Commit the files listed above.

Done 2026-11-18 except Step 8 (commits `e057e2f` to `98e0fb1`). Three changes from this task's first wording, by ruling after review: the worker runs in a fresh clone per iteration, not a worktree; new test files may be added only as `.rs` files directly in the two crates' `tests/` folders; the runner is three modules (`loop_runner.py`, `loop_git.py`, `loop_state.py`). Reviewed at the standard tier; a deep-tier review of the runner is a gate before the first loop run.

### Task 3: Scripts and gate fixes carried from Phase 0

**Files:**
- Modify: `scripts/check_spec.py`, `scripts/check_model.py`, `Makefile`, `research_notes/Quantum safe LoRa messaging/lora_constraints.md` (line 49 only)
- Create: `scripts/r7_budget.py`, `scripts/tests/test_r7_budget.py`; new test files beside the existing ones in `scripts/tests/`

- [x] **Step 1 (T2a): specification lint.** New tests in `scripts/tests/test_check_spec_phase1.py`: regression tests `test_backticked_label_is_found`, `test_r01_is_not_r1` and `test_heading_without_space_before_section_sign` (cases that had no test), and two for defects the final review listed: `test_h1_after_section_15_ends_section_15` (today a later H1 stays inside §15 and inherits its exemptions) and `test_dash_only_data_row_is_kept` (today a dash-only row in a table body is dropped as if it were the separator). Make them pass without changing an existing test. (Corrected 2026-11-18: the first wording of this step took the two defects for the wanted behaviour.)
- [x] **Step 2 (T3): model results.** New tests: `test_results_written_only_on_match` (a mismatching run leaves `model/results.txt` untouched and writes `target/model/results.txt`), `test_plain_boolean_expected_is_rejected`. Change `run` accordingly and remove the plain-boolean path from `compare()`.
- [x] **Step 3: `scripts/r7_budget.py`.** `python3.11 scripts/r7_budget.py docs/spec/cairn-wire-v0.3.md` recomputes the §10.5 table from the §10.5 formula with `math.comb`, taking object sizes from the §10.2 frame totals and P from §12, compares every cell with the table in the file, prints one line per profile and exits 1 on any difference. Tests: `test_table_matches_formula_for_every_profile`, `test_changed_cell_is_reported` (fixture with one altered budget).
- [x] **Step 4: gate lines.** Add to `verify`: `python3.11 scripts/r7_budget.py docs/spec/cairn-wire-v0.3.md`; `cargo clippy -p cairn-primitives --all-targets --features pairing-frodo --locked -- -D warnings` (Minor 7; drop this line if D2 removes the feature); a check that the bare-metal dependency graph contains no `frodo` crate (`cargo tree --target riscv32imac-unknown-none-elf -e normal,build --workspace --exclude cairn-sim` piped to a `python3.11` one-file checker, never `grep` in a shell pipeline whose exit status is lost).
- [x] **Step 5 (Minor 12):** replace the absolute scratch path with a relative description.
- [x] **Step 6:** `make verify` exits 0. Commit.

### Task 4: `cairn-airtime` and `cairn-sim` fixes

**Files:**
- Modify: `crates/cairn-airtime/src/lib.rs`, `crates/cairn-sim/src/lib.rs`, both `README.md` and `Cargo.toml` (exact version pins, Minor 8)
- Create: `crates/cairn-airtime/tests/sweep.rs`, `crates/cairn-sim/tests/phase1.rs`

**Interfaces:**
- Produces: `Channel::try_new(config: ChannelConfig) -> Result<Channel, ConfigError>` (rejects any ppm field above 1,000,000); `Channel::send_checked(&mut self, frame: Vec<u8>) -> Result<(), Oversize>` (an oversize frame is refused, not counted as lost); `pub const BURSTY_20: LossModel` and `BURSTY_40: LossModel`, Gilbert-Elliott with a mean lost run of 4 frames like `BURSTY_16` and stationary loss of 20% and 40% (this plan's arithmetic: `good_to_bad_ppm` 62,500 and 166,667 with `bad_to_good_ppm` 250,000).
- Decision of this plan: the Reticulum, fast-link and QR profiles are simulated with `radio: None` (no PHY limit, no airtime). Reticulum fragments at its own link layer, so its airtime is out of scope in Phase 1; `crates/cairn-sim/README.md` and `decisions.md` say so.

- [x] **Step 1: failing tests.** `sweep.rs`: `every_valid_setting_is_ok` (all valid sf, bw, cr, header and CRC flags, lengths 0 to 255), `crc_off_and_implicit_header_match_formula`, `duty_cycle_above_one_million_ppm_is_rejected`. `phase1.rs`: `try_new_rejects_ppm_above_one_million`, `send_checked_refuses_oversize`, `reorder_bound_holds_for_32_seeds_with_loss`, `loss_rate_within_tolerance_for_32_seeds` (20% and 40%, independent and the two new burst models), `bursty_models_have_mean_run_of_four`.
- [x] **Step 2: run** `cargo test -p cairn-airtime -p cairn-sim --locked`; expected: compile errors for the missing items.
- [x] **Step 3: implement.** Add the new functions beside `new` and `send`; pin `rand_chacha` and the dev-dependencies exactly.
- [x] **Step 4:** `make verify` exits 0. Commit.

### Task 5: `cairn-chunk` fixes

**Files:**
- Modify: `crates/cairn-chunk/src/lib.rs`, `README.md`, `Cargo.toml` (exact pins)
- Create: `crates/cairn-chunk/tests/phase1.rs`

**Interfaces:**
- Produces: `ChunkError::Internal` (rebuild failure, T6); `Chunker::chunk_at(&mut self, index: u8) -> Result<Vec<u8>, ChunkError>` (any index the §11 header allows, deterministic, so emission can restart at index 0 as §10.5 says; resolves Minors 3 and 5 without touching `next_chunk`).

- [x] **Step 1: failing tests:** `chunk_at_matches_next_chunk_for_every_index`, `chunk_at_after_last_index_restarts_identically`, `chunk_at_invalid_index_is_error`, `rebuild_failure_is_internal_not_inconsistent_header`, `header_property_test_reaches_validation` (at least half of generated headers pass validation).
- [x] **Step 2: run; expected** compile errors. **Step 3: implement**, caching the code matrix per `k` and moving payloads instead of cloning. **Step 4:** `make verify` exits 0. Commit.

Done 2026-11-18 (commits `e498166`, `480a739`, `611a48b`). One change from this step's wording, by ruling: the reassembler does not keep a decoder between rebuilds, because the erasure library's instance holds an internal cache of up to 254 decode matrices and keeping it broke the crate's stated memory bound; the chunker keeps its parity shards.

### Task 6: Primitives for Phase 1

**Files:**
- Modify: `crates/cairn-primitives/Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/aead.rs`, `src/mlkem_impl.rs`, `src/xwing.rs`, `README.md`, `tests/vectors/SOURCE.md` (append rows only), `deny.toml` (only as D4 decided), `protected.sha256` (append new vector files)
- Create: `src/hash.rs`, `src/sig.rs`, `src/mlkem768_inc.rs`, `tests/phase1_kat.rs`, `tests/phase1_negative.rs`, new files under `tests/vectors/` with their extraction scripts
- Create: `stages/00_design/output/dependency_gate_signatures.md`

**Interfaces (Produces):**
```rust
pub mod hash {
    pub fn sha256(parts: &[&[u8]]) -> [u8; 32];
    pub fn sha3_256(parts: &[&[u8]]) -> [u8; 32];
}
pub mod sig {
    pub const ED25519_PK_LEN: usize; pub const ED25519_SIG_LEN: usize;
    pub const MLDSA65_PK_LEN: usize; pub const MLDSA65_SIG_LEN: usize;
    pub fn ed25519_verify(pk: &[u8; ED25519_PK_LEN], msg: &[u8], sig: &[u8; ED25519_SIG_LEN]) -> Result<(), PrimError>;
    pub fn mldsa65_verify(pk: &[u8; MLDSA65_PK_LEN], msg: &[u8], sig: &[u8; MLDSA65_SIG_LEN]) -> Result<(), PrimError>; // empty context string, §5
}
pub mod mlkem768_inc {            // libcrux-ml-kem =0.0.11, default-features = false, features ["mlkem768", "incremental"]
    pub const HEADER_LEN: usize; pub const EK_VECTOR_LEN: usize; pub const CT1_LEN: usize; pub const CT2_LEN: usize;
    pub const KEYGEN_SEED_LEN: usize; pub const ENCAPS_SEED_LEN: usize; pub const DK_LEN: usize; pub const ENCAPS_STATE_LEN: usize;
    pub struct DecapsKey(/* the standard-form key of DK_LEN bytes */);   // to_bytes, from_bytes
    pub struct EncapsState(/* ENCAPS_STATE_LEN bytes */);                // to_bytes, from_bytes
    pub fn keygen_derand(seed: &SecretBytes<KEYGEN_SEED_LEN>) -> Result<(DecapsKey, [u8; HEADER_LEN], [u8; EK_VECTOR_LEN]), PrimError>;
    pub fn validate_ek(header: &[u8; HEADER_LEN], ek_vector: &[u8; EK_VECTOR_LEN]) -> Result<(), PrimError>;
    pub fn encaps1_derand(header: &[u8; HEADER_LEN], m: &SecretBytes<ENCAPS_SEED_LEN>) -> Result<([u8; CT1_LEN], EncapsState, SecretBytes<32>), PrimError>;
    pub fn encaps2(state: &EncapsState, header: &[u8; HEADER_LEN], ek_vector: &[u8; EK_VECTOR_LEN]) -> Result<[u8; CT2_LEN], PrimError>;   // runs validate_ek(header, ek_vector) first; amended 2026-11-18 after review: the first signature could not refuse a swapped vector
    pub fn decaps(dk: &DecapsKey, ct1: &[u8; CT1_LEN], ct2: &[u8; CT2_LEN]) -> SecretBytes<32>;
}
// beside the existing functions, in xwing, mlkem1024 (and the FrodoKEM module if D2 keeps it on the node):
pub const KEYGEN_SEED_LEN: usize; pub const ENCAPS_SEED_LEN: usize;
pub fn keygen_derand(seed: &SecretBytes<KEYGEN_SEED_LEN>) -> Result<(DecapsKey, [u8; PK_LEN]), PrimError>;
pub fn encaps_derand(pk: &[u8; PK_LEN], seed: &SecretBytes<ENCAPS_SEED_LEN>) -> Result<([u8; CT_LEN], SecretBytes<32>), PrimError>;
pub fn aead::try_seal(key: &SecretBytes<32>, nonce: &[u8; 12], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, PrimError>;
```
Every length constant is taken from the pinned crate's own constants, and a test compares it with the specification's §2 row through the cited primary source; the `*_SEED_LEN` values are the §6.5 "UNSOURCED" draw lengths and are recorded in the Task 16 pairing vectors.

- [ ] **Step 1: dependency gate for signatures (D5).** For an Ed25519 and an ML-DSA-65 verification crate (candidates: `ed25519-dalek`, RustCrypto `ml-dsa`; read version, licence, publish date and features from crates.io, not from memory) and for SHA3-256 (candidates: RustCrypto `sha3`, `libcrux-sha3`, which the incremental crate already brings in): show a `default-features = false` build for `riscv32imac-unknown-none-elf`, `cargo deny` licences, and known-answer vectors from primary sources (RFC 8032 section 7.1; Wycheproof `ed25519_test.json`; NIST ACVP `ML-DSA-sigVer-FIPS204`; NIST SHA-3 example values or ACVP `SHA3-256`). Write the result to `dependency_gate_signatures.md`. A failing candidate stops the task for the controller.
- [ ] **Step 2: vectors.** Download each file from its primary source into a scratch folder, produce the committed subset with a script under `tests/vectors/extract/`, append its row to `SOURCE.md` and its hash to `protected.sha256`.
- [ ] **Step 3: failing tests** in `tests/phase1_kat.rs` and `phase1_negative.rs`:
  - the seven tests of `spikes/incremental-mlkem/tests/kat.rs`, moved here against `mlkem768_inc`, plus `acvp_encapsulation_key_check_cases_match_validate_ek` and `header_hash_is_sha3_of_vector_then_seed`;
  - `sha256_matches_nist_examples`, `sha3_256_matches_nist_examples`;
  - `ed25519_rfc8032_vectors`, `ed25519_wycheproof_invalid_cases_reject`, `mldsa65_acvp_sigver_cases` (valid and invalid);
  - `derand_keygen_and_encaps_match_existing_kats` for X-Wing (draft vectors) and ML-KEM-1024 (ACVP);
  - `try_seal_matches_rfc8452` and `try_seal_error_is_not_empty_output`;
  - `secret_key_check_failure_has_its_own_error` (`PrimError::InvalidSecretKey`) and stricter copies of the weak vacuity guards the final review named in `kat.rs` and `common/mod.rs`, as new tests.
- [ ] **Step 4: run** `cargo test -p cairn-primitives --locked`; expected: compile errors for the missing modules.
- [ ] **Step 5: implement.** `mlkem768_inc` stores the decapsulation key in the standard `DK_LEN` form (the size §8's record bound assumes) and validates the header and vector before `encaps2`'s result is used; map the library's unnameable error to `PrimError` at each call site; record in `README.md` that `KeyPairBytes::from_seed` contains an `unwrap` that the fixed input length cannot trigger (read the source at the pinned version and cite the line). `#[doc(hidden)]` on `aead::seal` and on `from_expanded_bytes`. Existing `keygen` and `encaps` become "draw, then call the derandomised function".
- [ ] **Step 6: one entropy check, one site (T7).** Add to `make verify` a `python3.11` checker (`scripts/check_entropy_sites.py`, with tests) that finds exactly one non-test `impl ... Entropy for` under `crates/*/src` (`CheckedEntropy`) and, once `cairn-core` exists, exactly one non-test call of `CheckedEntropy::new` (in `cairn-core/src/node.rs`).
- [ ] **Step 7: FrodoKEM, as D2 decided.** Option 1 (on the node): copy `spikes/frodo-nostd/frodo-kem-rs-patched/` to `vendor/frodo-kem-rs-nostd/` with its licence files and the diff beside it, point the dependency at it by path, make `pairing-frodo` a `no_std` plus `alloc` feature, add it to the bare-metal gate line, and add the derandomised functions; the wrapper returns the shared secret only and never the decrypted message (advisory `GHSA-9p4m-92ff-mw8p`), with a test `frodo_wrapper_exposes_no_message` that fails to compile against a message accessor (a `compile_fail` doc test). The copied crate is the one stated exception to "forbid unsafe in every crate"; `CLAUDE.md` gains that sentence only with the owner's approval. Option 2 (on the phone): the feature stays host-only and gains the derandomised functions. Option 3 (out of the suite): remove the feature, its test's use and the dependency (the vector file is protected and stays unless the owner approves its deletion).
- [ ] **Step 8:** `make verify` exits 0. Commit.

### Task 7: Model follow-ups

**Files:**
- Create: `model/healing_queue.pv`, `model/expected_phase1.json`
- Modify: `Makefile` (target `model-phase1`), `model/README.md`

Single pass, deep tier, reviewed by a second deep-tier session. No existing model file, query or `model/expected.json` entry changes.

- [ ] **Step 1:** model two consecutive Braid epochs with the §9.1 absorb queue as a queue (the "absorb the oldest" flag, not an explicit epoch number, §10.6 modelling note), with queries H1a and H1b for messages after the second absorption, the controls H2 and H2b expected false, and a reachability check expected false. If it does not terminate within the run budget, name `e_abs` explicitly and state the weakening in `model/README.md`.
- [ ] **Step 2:** `make model-phase1` runs `scripts/check_model.py run` on the new file against `expected_phase1.json` and exits 0; commit its results file. The role-mixed pairing results of 2026-11-18 are already committed (`model/results_roles.txt`).

### Task 8: Conformance package and the specification table reader

**Files:**
- Create: `conformance/Cargo.toml` (own `[workspace]`, `publish = false`, path dependencies on the workspace crates, exact pins), `conformance/Cargo.lock`, `conformance/src/{lib,spec}.rs`, `conformance/tests/spec_reader.rs`
- Modify: `Makefile` (the three conformance targets of Task 2 now run it)

**Interfaces:**
- Produces, in `conformance/src/spec.rs`, all reading `include_str!("../../docs/spec/cairn-wire-v0.3.md")`:
```rust
pub struct Row { pub line: usize, pub cells: Vec<String> }
pub fn frame_fields(title: &str) -> Vec<(String, usize)>;     // "Frame: <title>" table: field name and bytes
pub fn frame_total(title: &str) -> usize;                      // its "Total:" line
pub fn suite_constant(row: &str) -> String;                    // §2 table: the Value cell of the row whose Constant cell is `row`
pub fn labels() -> Vec<String>;                                // §3 registry
pub fn failure_ids() -> Vec<String>;                           // §13 IDs in order
pub fn state_rows(section: &str, table: usize) -> Vec<Row>;    // the n-th state table of a section (§6.4, §9.2, §10.3)
pub fn table_after(heading: &str) -> Vec<Row>;                 // any other table (§10.5, §12, controller message types)
```
- Layout rule for every milestone: one integration test file `conformance/tests/<m>.rs` that declares modules under `conformance/tests/<m>/`, so `--test <m>` selects a milestone. Each unit's `#[test]` function is defined at the root of `<m>.rs` under exactly the unit's test name, as a one-line wrapper around a plain `pub fn` of the same name in a module; the test runner's `--exact` filter matches the full path, so a test defined inside a module is not selected by its bare name. (Amended 2026-11-18 after the Task 8 review; `conformance/README.md` has the example.)

Single pass, standard tier, deep review (every later test trusts this reader).

- [ ] **Step 1: failing tests** in `conformance/tests/spec_reader.rs`, each against a row a human can check by eye in the frozen file: `frame_total_of_message_equals_sum_of_fields`, `every_frame_table_total_equals_its_fields` (all "Frame:" tables), `labels_match_check_spec_py` (run `python3.11 scripts/check_spec.py --list-labels` if it exists, otherwise compare with a count taken from the registry table's row count), `failure_ids_are_unique_and_grouped`, `state_rows_of_9_2_have_five_cells`, `unknown_title_panics_with_the_title_in_the_message`.
- [ ] **Step 2: run** `cargo test --manifest-path conformance/Cargo.toml --locked`; expected: compile errors. **Step 3: implement.** **Step 4:** the same command exits 0 and `make verify` exits 0. Commit.

---

### Task 9: `cairn-store` (§8) — milestone M1

**Files:**
- Create: `crates/cairn-store/Cargo.toml`, `README.md`, `src/{lib,medium,record,keyring,commit,boot,mem}.rs`
- Create: `conformance/tests/m1.rs`, `conformance/tests/m1/*.rs`

**Interfaces:**
- Consumes: `cairn_primitives::{aead::try_seal, aead::open, hkdf_extract_sha256, hkdf_expand_sha256, hash::sha256, SecretBytes, CheckedEntropy, Entropy}`; `conformance::spec` (Task 8).
- Produces:
```rust
pub const KEY_SLOT_LEN: usize;      // §8 "Frame: wrap key slot" total
pub const RECORD_HEADER_LEN: usize; // §8 "Frame: state record" total, less the tag
pub const MAX_SESSIONS: usize;      // §2 contact limit
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub struct SlotAddr { pub sector: u16, pub index: u16 }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum RecordSlot { A, B }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum MediumError { PowerLoss, NoErasedLocation, Io }
pub trait Medium {
    fn key_slots(&self) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>;                       // every programmed location, valid or not
    fn write_key_slot(&mut self, bytes: &[u8; KEY_SLOT_LEN], not_in_sector_of: Option<SlotAddr>) -> Result<SlotAddr, MediumError>;
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError>;          // §8 "Destroying a key slot"
    fn record_ids(&self) -> Vec<u16>;
    fn read_record(&self, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>>;
    fn write_record(&mut self, record_id: u16, slot: RecordSlot, bytes: &[u8]) -> Result<(), MediumError>; // erases the slot first
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError>;
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum SessionStatus { Pending, Paired, Halted, Lost }
#[derive(Clone, PartialEq, Eq, Debug)] pub struct SessionTable { pub entries: [Option<([u8; 32], SessionStatus)>; MAX_SESSIONS], pub settings: Vec<u8> }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum StoreError { NotImplemented, Medium(MediumError), Lost /* S-01 */, Parse /* S-02 */, BootCommit /* S-04 */, NoSuchSession, SessionExists, Entropy }
pub struct BootReport { pub lost_sessions: Vec<u8>, pub destroyed_unlisted: Vec<u16> }
pub struct Store<M: Medium> { /* private */ }
impl<M: Medium> Store<M> {
    pub fn format<E: Entropy>(medium: M, rng: &mut CheckedEntropy<E>) -> Result<Self, StoreError>;            // first boot: global record
    pub fn boot<E: Entropy>(medium: M, rng: &mut CheckedEntropy<E>) -> Result<(Self, BootReport), StoreError>; // §8 boot steps 1 to 3
    pub fn table(&self) -> &SessionTable;
    pub fn commit_table<E: Entropy>(&mut self, table: &SessionTable, rng: &mut CheckedEntropy<E>) -> Result<(), StoreError>;
    pub fn create_session<E: Entropy>(&mut self, s: u8, fp: [u8; 32], status: SessionStatus, hot: &[u8], cold: &[u8], rng: &mut CheckedEntropy<E>) -> Result<(), StoreError>;
    pub fn load_session(&self, s: u8) -> Result<(Vec<u8>, Vec<u8>), StoreError>;                                // (hot, cold) plaintext
    pub fn commit_session<E: Entropy>(&mut self, s: u8, hot: &[u8], cold: Option<&[u8]>, reseed: Option<&mut CheckedEntropy<E>>) -> Result<(), StoreError>;
    pub fn delete_session<E: Entropy>(&mut self, s: u8, rng: &mut CheckedEntropy<E>) -> Result<(), StoreError>;
    pub fn into_medium(self) -> M;
}
pub mod mem {
    pub struct MemMedium { /* private */ }
    impl MemMedium {
        pub fn new(sectors: u16, slots_per_sector: u16) -> Self;
        pub fn fail_at(&mut self, nth_mutation: u64, torn: bool);  // that mutation and every later one returns PowerLoss; torn writes half of it
        pub fn mutations(&self) -> u64;
        pub fn op_log(&self) -> &[MemOp];                          // order of slot and record writes and destroys
        pub fn dump(&self) -> Vec<u8>;                              // every byte still readable, including superseded records
        pub fn reboot(self) -> Self;                                // clears the fault, keeps the bytes
    }
}
```
`reseed: None` is the ordinary ratchet; `Some` is a reseeding commit and falls back to the ordinary one if the draw fails (§8 key ratchet). The store treats hot and cold contents as opaque bytes; `cairn-core/src/codec.rs` owns their layout.

Tiers: oracle author deep, worker standard.

**Units.** Table units: the S-rows of §13. Rule units, each one test unless said:
`m1-record-codec` (§8 "Frame: state record", AAD and nonce), `m1-slot-codec-and-check`, `m1-torn-slot-is-invalid`, `m1-ratchet-ordinary`, `m1-ratchet-reseed`, `m1-reseed-falls-back-when-entropy-fails`, `m1-cold-key`, `m1-commit-order` (the `op_log` shows the four commit steps in §8's order, with the cold record between slot and hot record when it changes), `m1-new-slot-in-other-sector`, `m1-loaded-record-never-overwritten`, `m1-boot-loads-highest-loadable` (including the double power loss of rereview R7), `m1-boot-commits-before-anything-else`, `m1-boot-destroys-lower-and-invalid-slots`, `m1-boot-destroys-unlisted-records`, `m1-create-order-and-cleanup` (P-15), `m1-delete-order`, `m1-global-commit-always-reseeds`.

- [ ] **Step A.** Exemplar test, the pattern for every size constant in this plan:
```rust
#[test]
fn m1_slot_codec_and_check() {
    assert_eq!(cairn_store::KEY_SLOT_LEN, spec::frame_total("wrap key slot"));
    let slot = keyring::encode_slot(3, 7, &SecretBytes::new([0x5a; 32]));
    let fields = spec::frame_fields("wrap key slot");            // record_id, generation, wrap_key, check
    assert_eq!(&slot[..fields[0].1], &3u16.to_be_bytes());
    let mut bad = slot; bad[KEY_SLOT_LEN - 1] ^= 1;
    assert!(keyring::decode_slot(&bad).is_none());
}
```
- [ ] **Step A, the two property tests that are this milestone's reason to exist** (written by the oracle author, protected, run in the loop's regression and in `make verify` once green):
  - `power_loss_at_every_mutation`: for a scripted sequence (format, create two sessions, 40 commits with and without cold changes and reseeds, delete one session, boot), for every mutation index n and for `torn` false and true: `fail_at(n, torn)`, run until `PowerLoss`, `reboot`, `boot`. Assert: boot succeeds; each session loads either the state of its last completed commit or the one being committed; no session is `Lost`; and across the whole run no (record_id, generation) was ever sealed with two different plaintexts (audit through `op_log`).
  - `destroyed_keys_are_not_in_the_dump` (R10): after every commit, no wrapping key of a generation below the loaded one occurs anywhere in `dump()`, and no superseded record in `dump()` opens under any key slot present in `dump()`.
- [ ] **Steps B to F** as the milestone procedure. In Step D also run `loop_runner.py baseline --milestone M1` once the loop has finished (the single-pass comparison).

### Task 10: Core foundations and the message chain (§3, §4.2, §7.1 to §7.5, §12, §13) — milestone M2

**Files:**
- Create: `crates/cairn-core/Cargo.toml`, `README.md`, `src/{lib,labels,error,profile,combine,frame,chain,skipped,codec,session,audit}.rs`; `conformance/tests/m2/*.rs`

**Interfaces:**
- Consumes: Task 6, Task 9.
- Produces:
```rust
pub type Fingerprint = [u8; 32];
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Role { I, R }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Dir { I2R, R2I }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum FailureId { /* one variant per §13 row, e.g. M01 */ }
impl FailureId { pub fn as_str(self) -> &'static str; /* "M-01" */ }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CoreError { NotImplemented, Reject(FailureId), Store(StoreError), Prim(PrimError), BodyEmpty, BodyTooLong, QueueFull, UnknownPeer, Halted, Pending, Capped }
pub struct Profile { pub name: &'static str, pub max_frame: usize, pub chunk_payload: usize, pub allowance_20: (u16, u16), pub allowance_40: (u16, u16), pub has_phy: bool, pub chunk_gap_ms: u32, pub chunk_burst: u8 }   // the last two are §12's pacing and burst, applied by whoever offers SLOT
pub const MESHTASTIC: Profile; pub const MESHCORE: Profile; pub const RETICULUM: Profile; pub const FAST_LINK: Profile;   // §12 and §10.5
pub struct Component<'a> { pub name: &'a str, pub ss: &'a [u8], pub ct: &'a [u8], pub pk: &'a [u8] }
pub fn combine(label: &str, suite: u8, fp_i: &Fingerprint, fp_r: &Fingerprint, th: &[u8; 32], ctx: &[u8], components: &[Component<'_>]) -> Result<SecretBytes<32>, CoreError>;
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum FrameType { Data, DataRk, Chunk, Ack, Resync }
pub enum Plain { Data { body: Vec<u8> }, DataRk { ratchet_pk: [u8; 32], absorb: bool, body: Vec<u8> }, Chunk { chunk: Vec<u8> }, Ack { object_id: u16 }, Resync(ResyncFields) }
pub struct ResyncFields { pub epoch: u32, pub block: u32, pub ack_epoch: u32, pub ack_block: u32, pub capped: bool }
impl Plain { pub fn frame_type(&self) -> FrameType; pub fn encode(&self) -> Vec<u8>; pub fn parse(ty: FrameType, bytes: &[u8]) -> Result<Plain, FailureId>; }
pub struct Entry { /* key, nonce, tag: §7.2 "Frame: message entry"; zeroizes */ }
impl Entry { pub fn tag(&self) -> [u8; 4]; }
pub fn seal_frame(entry: Entry, plain: &Plain) -> Result<Vec<u8>, CoreError>;                    // consumes the entry
pub fn open_frame(candidates: &[&Entry], frame: &[u8]) -> Result<(usize, FrameType, Vec<u8>), FailureId>;  // index of the entry that opened
pub struct SendChain { /* epoch, block, index, unused entries, next block key, send_lease */ }
impl SendChain {
    pub fn new(epoch: u32, chain_key: SecretBytes<32>) -> Self;
    pub fn position(&self) -> (u32, u32, u8);                      // epoch, block j, index i
    pub fn next_entry(&mut self) -> Result<(Entry, bool), CoreError>; // bool: this call entered a new block (lease must be written first, §7.3 step 2)
    pub fn skip_to_next_block(&mut self) -> Result<(), CoreError>;  // lease resume and RESYNC, §7.5, §7.6
    pub fn send_lease(&self) -> u32;
}
pub struct RecvChain { /* epoch, b, entries of b, BK_(b+1); in RAM: entries of b+1, BK_(b+2) */ }
impl RecvChain {
    pub fn new(epoch: u32, chain_key: SecretBytes<32>) -> Self;
    pub fn current_block(&self) -> u32;
    pub fn tags(&self) -> Vec<([u8; 4], EntryRef)>;
    pub fn peek(&self, r: EntryRef) -> Option<&Entry>;
    pub fn take(&mut self, r: EntryRef, skipped: &mut Skipped) -> Result<Entry, CoreError>;  // advances b on a b+1 hit, moves leftovers to skipped
    pub fn jump_to(&mut self, block: u32, skipped: &mut Skipped) -> Result<(), CoreError>;   // RESYNC only, §7.6
}
pub struct Skipped { /* at most the §2 window per contact; evicts lowest counter of oldest epoch */ }
pub trait Audit { fn event(&mut self, e: AuditEvent); }           // feature "audit" only; AuditEvent is the enum listed in Task 17, defined in full by this task's skeleton
pub fn fast_link_record(frame: &[u8]) -> Result<Vec<u8>, CoreError>;        // §12 "Frame: fast link record"
pub fn split_fast_link(stream: &[u8]) -> Result<(Vec<&[u8]>, usize), CoreError>;  // whole frames and bytes consumed
```
`codec.rs` serializes hot and cold state by hand (no serialization dependency), version byte first, and its size test asserts the §8 record size bound terms that this milestone owns. `session.rs` in this milestone is the epoch-0 session built from a fixture `SessionSeed { role, s_0, th, fp_i, fp_r }`, enough to send and receive DATA over a `Store<MemMedium>`; later milestones extend it.

Tiers: oracle author standard, oracle review deep, worker standard.

**Units.** Table units: M-01 to M-06, M-08 to M-10 of §13. Rule units:
`m2-labels-equal-registry` (the constants equal `spec::labels()` as a set), `m2-failure-ids-equal-table`, `m2-profiles-equal-tables` (§12 and §10.5), `m2-frame-overhead` (R1: for every frame type, sealed length minus plaintext length equals `spec::frame_total("message")`), `m2-combine-layout` (the IKM bytes for a three-component call equal a hand-built LP concatenation), `m2-combine-rejects` (the three §4.2 reject cases), one codec unit per plaintext frame of §7.1, `m2-fast-link-record`, `m2-block-derivation`, `m2-block-key-erased-on-entry`, `m2-entry-erased-when-used`, `m2-counter-maximum`, `m2-lease-written-before-block`, `m2-commit-before-transmit`, `m2-four-candidates-then-reject-keeps-entries`, `m2-commit-before-deliver`, `m2-lookahead-two-blocks`, `m2-jump-cap-no-hashing-on-unauthenticated`, `m2-skipped-cap-and-eviction-order`, `m2-stored-versus-derived`, `m2-lease-resume-skips-rest-of-block`, `m2-replayed-frame-finds-no-tag`, and Review Focus 4: `m2-overlong-frame-rejected-before-lookup` (a frame one byte longer than `profile.max_frame` causes zero tag lookups and zero AEAD trials, counted through `Audit`).

- [ ] **Steps A to F** as the milestone procedure.

### Task 11: Resync (§7.6) — milestone M3

**Files:**
- Create: `crates/cairn-core/src/resync.rs`; `conformance/tests/m3/*.rs`
- Modify (loop): `session.rs`, `codec.rs`

**Interfaces:**
- Produces:
```rust
pub fn resync_entry(rsk: &SecretBytes<32>, block: u32) -> Entry;
pub struct ResyncSend { /* A, last report L, last RESYNC frame bytes, capped flag, per-block rule (g) latch */ }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum ResyncRule { Boot, QuietBlock, ReportStale, Hello, Capped, Reply, PeerBehind }   // rules (a) to (g)
impl ResyncSend {
    pub fn due(&self, at_block_start: bool, heard_peer_since_block_start: bool, recv_block: u32) -> Option<ResyncRule>;
    pub fn may_enter(&self, block: u32, for_fresh_resync: bool) -> bool;   // send cap and its headroom
    pub fn on_peer_ack(&mut self, ack_epoch: u32, ack_block: u32, sending_epoch: u32);
}
pub struct ResyncWindow { /* floor w, tags of resync entries up to the window's reach, kept last entry */ }
impl ResyncWindow {
    pub fn tags(&self) -> Vec<([u8; 4], u32)>;
    pub fn accept(&mut self, block: u32) -> ResyncAccept;               // Fresh, RetransmissionOfKept, or Unknown
    pub fn drop_kept(&mut self);                                         // on any non-RESYNC frame from the peer
}
pub struct ReplyLimiter { /* RAM only */ }
impl ReplyLimiter { pub fn new() -> Self; pub fn allow(&mut self, monotonic_ms: u64) -> bool; pub fn reset(&mut self); }
```
Tiers: oracle author deep, worker standard.

**Units.** Table unit: M-07. Rule units: `m3-entry-derivation`, `m3-never-announces-block-zero`, `m3-mid-block-skips-to-next`, one unit per rule (a) to (g), `m3-send-cap`, `m3-capped-flag-on-every-resync-while-capped`, `m3-capped-retransmits-latest-byte-identical`, `m3-fresh-resync-headroom`, `m3-window-bounds`, `m3-kept-entry-reopens-and-changes-nothing`, `m3-kept-entry-dropped-on-other-frame`, `m3-on-receipt-jump-and-skipped`, `m3-on-receipt-raises-a-only-for-current-epoch`, `m3-older-resync-finds-no-tag`, `m3-reply-fresh-or-retransmit`, `m3-limiter-schedule` (the reply times of §7.6 in order, then the hourly regime), `m3-limiter-resets-on-other-frame`, `m3-limiter-ram-only` (restarts at boot), `m3-claim-1-assertion` (a property test: under any loss pattern from `cairn-sim`, no RESYNC a sender emits lies outside the receiver's window), and Review Focus 5: `m3-timer-anomalies` (`allow` with repeated, decreasing and wrapping `monotonic_ms` never panics and never grants more replies in any window than the schedule).

- [ ] **Steps A to F** as the milestone procedure.

### Task 12: Classical ratchet (§9, §7.5 retention) — milestone M4

**Files:**
- Create: `crates/cairn-core/src/ratchet.rs`; `conformance/tests/m4/*.rs`
- Modify (loop): `session.rs`, `codec.rs`

**Interfaces:**
- Produces:
```rust
pub struct EpochKeys { pub rk: SecretBytes<32>, pub ck_i2r: SecretBytes<32>, pub ck_r2i: SecretBytes<32>, pub rsk_i2r: SecretBytes<32>, pub rsk_r2i: SecretBytes<32> }
pub fn epoch_keys(s_c: SecretBytes<32>) -> EpochKeys;                                           // consumes S_c
pub fn step(rk_c: SecretBytes<32>, dh: &SecretBytes<32>, x_next: &[u8; 32], x_c: &[u8; 32], absorbed: Option<(&SecretBytes<32>, u64)>,
            fp_i: &Fingerprint, fp_r: &Fingerprint, th: &[u8; 32], next_epoch: u32) -> Result<SecretBytes<32>, CoreError>;  // S_(c+1)
pub struct AbsorbQueue { /* ordered (braid_epoch, key, confirmed) */ }
impl AbsorbQueue { pub fn push(&mut self, epoch: u64, key: SecretBytes<32>, confirmed: bool); pub fn confirm(&mut self, epoch: u64); pub fn oldest_confirmed(&self) -> bool; pub fn pop(&mut self) -> Option<(u64, SecretBytes<32>)>; pub fn len(&self) -> usize; }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum RatchetState { Wait, Turn, Proposing, Halted }
pub enum RatchetEvent<'a> { Send, RxData { epoch: u32 }, RxProposal { epoch: u32, x: &'a [u8; 32], absorb: bool }, Limit }
pub enum RatchetEffect { SendData { epoch: u32 }, SendProposal { epoch: u32, x: [u8; 32], absorb: bool }, NewEpoch(EpochKeys, u32), Deliver, Halt(FailureId), Refuse }
pub struct Ratchet { /* cs, state, x secrets, stored X_c and absorb, frames sent in epoch */ }
impl Ratchet { pub fn on_event<E: Entropy>(&mut self, ev: RatchetEvent<'_>, queue: &mut AbsorbQueue, rng: Option<&mut CheckedEntropy<E>>) -> Result<Vec<RatchetEffect>, CoreError>; pub fn state(&self) -> RatchetState; }
```
`rng: None` means the RNG test failed (§6.5): the Turn row sends DATA instead of proposing (R-04).

Tiers: oracle author standard, oracle review deep, worker standard.

**Units.** Table units: every row of the §9.2 table (rows that name epoch c-1 also get a c = 0 variant asserting they do not apply, review2 N29), R-01 to R-04. Rule units: `m4-five-derivations`, `m4-step-context-and-components`, `m4-turn-by-parity`, `m4-zero-dh-rejects`, `m4-absorb-oldest-only-when-confirmed`, `m4-pops-at-same-step-both-sides`, `m4-cadence-a` and `m4-cadence-b` (§9.1), `m4-proposal-repeats-until-answered`, `m4-proposer-reads-next-epoch-early`, `m4-own-secret-kept-until-next-proposal`, `m4-rk-erased-in-step-commit`, `m4-retention-across-epochs` (§7.5), `m4-retained-entries-count-toward-skipped-cap`, `m4-limit-forces-proposal`.

- [ ] **Steps A to F** as the milestone procedure.

### Task 13: ML-KEM Braid over `cairn-chunk` (§10, §11) — milestone M5

Needs Task 1 (revision 6) and Task 6.

**Files:**
- Create: `crates/cairn-core/src/braid/{mod,auth,sender,receiver,transport}.rs`; `conformance/tests/m5/*.rs`; `docs/spec/refs/mlkembraid.sha256` (URL, retrieval date and SHA-256 of the Braid specification as fetched)
- Modify (loop): `session.rs`, `codec.rs`

**Interfaces:**
- Consumes: `mlkem768_inc`, `cairn_chunk::{Chunker, Reassembler}`, `AbsorbQueue`, `Profile`.
- Produces:
```rust
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum ObjectKind { Hdr, Ek, Ct1, Ct2 }
pub fn object_id(epoch: u64, kind: ObjectKind) -> u16;                       // §10.2
pub struct Authenticator { /* root and MAC keys of the Braid authenticator */ }
impl Authenticator {
    pub fn init(b_init: SecretBytes<32>) -> Self;                             // consumes B_init, §10.1
    pub fn updated(&self, epoch: u64, key: &SecretBytes<32>) -> Authenticator;   // into a temporary; the caller commits it (§10.3, deviation 5)
    pub fn mac_hdr(&self, epoch: u64, header: &[u8]) -> [u8; 32];
    pub fn mac_ct(&self, epoch: u64, ct: &[u8]) -> [u8; 32];
    pub fn verify_hdr(&self, epoch: u64, header: &[u8], mac: &[u8; 32]) -> bool;  // constant time
    pub fn verify_ct(&self, epoch: u64, ct: &[u8], mac: &[u8; 32]) -> bool;
}
pub fn kdf_ok(ss: &SecretBytes<32>, epoch: u64) -> SecretBytes<32>;
pub enum BraidEvent<'a> { Slot, Due, Chunk { epoch: u64, kind: ObjectKind, chunk: &'a [u8] }, Ack { epoch: u64, kind: ObjectKind }, Absorbed { epoch: u64 } }
pub enum BraidEffect { SendChunk(Vec<u8>), SendAck(u16), OutputKey { epoch: u64, key: SecretBytes<32>, confirmed: bool }, Confirm { epoch: u64 }, EpochAdvanced, Halt(FailureId), ShowError }
pub struct Braid { /* role this epoch, state, epoch, objects for re-emission, allowance counters */ }
impl Braid {
    pub fn init(role: Role, b_init: SecretBytes<32>, profile: &Profile, busy_mesh: bool) -> Self;
    pub fn on_event<E: Entropy>(&mut self, ev: BraidEvent<'_>, rng: Option<&mut CheckedEntropy<E>>) -> Result<Vec<BraidEffect>, CoreError>;
    pub fn note_user_frame_sent(&mut self);          // cadence and refill counters, §10.5
    pub fn state_name(&self) -> &'static str;        // the §10.3 state names
}
```
The KDF and MAC definitions (`KDF_AUTH`, `KDF_OK`, `MacHdr`, `MacCt`, their info strings from `PROTOCOL_INFO`, §10.1) are implemented from the Braid specification's text, fetched in Step A, never from Signal's code.

Tiers: oracle author deep, worker standard, review deep.

**Units.** Table units: every row of both §10.3 tables; B-01 to B-05; C-01 to C-08. Rule units: `m5-object-id`, `m5-object-sizes-equal-frames` (§10.2 totals through `spec::frame_total`), `m5-header-is-library-pk1` (revision 6), `m5-update-into-temporary-commits-only-on-pass`, `m5-output-key-kdf`, `m5-confirmed-rules` (§10.4), `m5-dk-erased-at-transition-5`, `m5-encaps-secret-erased-at-encaps2`, `m5-b-init-erased-at-init`, `m5-due-after-cadence-of-user-frames` (counting DATA and non-empty DATA_RK, §10.5), `m5-emission-restarts-after-last-index`, `m5-allowance-per-party` and `m5-refill` (values through `spec` from the §10.5 table, both loss classes), `m5-acks-do-not-count`, `m5-chunk-payload-length-rule` (§11), `m5-braid-object-checks` (C-06, which also closes Phase 0's Minor 4), `m5-reassembler-per-session-max-two`, `m5-chunk-pushed-only-if-expected`, `m5-late-chunk-not-pushed-and-reacks`, `m5-discard-on-epoch-advance-and-halt`, `m5-reassembler-empty-after-reboot`, `m5-epoch-wrap-halts`, `m5-halt-halts-the-session`, and `m5-one-epoch-lossless` and `m5-two-epochs-alternate-roles` (two `Braid` values wired back to back).

- [ ] **Step A, also:** record as §16 `braid_transition` vectors with `external_kat` naming `libcrux-ml-kem` 0.0.11 the facts §10.1 lists (header and vector sizes and contents, ciphertext part sizes, that `ct1 || ct2` decapsulates under standard ML-KEM-768), taken from the Task 6 tests.
- [ ] **Steps A to F** as the milestone procedure.

### Task 14: Certificates and pairing (§5, §6) — milestone M6

Needs D2 and D5. If D2 moved FrodoKEM off the node or out of the suite, this task follows revision 6's flights and components, not the ones named here.

**Files:**
- Create: `crates/cairn-core/src/cert.rs`, `controller.rs`, `pairing/{mod,flights,derive,initiator,responder}.rs`; `conformance/tests/m6/*.rs`; `conformance/src/phone.rs` (test-only issuer that signs certificates; signing keys never enter `crates/`)
- Modify (loop): `session.rs`, `codec.rs`

**Interfaces:**
- Produces:
```rust
pub struct RadioCard<'a> { /* borrowed fields of §5 "Frame: radio card" */ }
pub struct Certificate<'a> { /* borrowed fields of §5 "Frame: device certificate" */ }
pub fn parse_and_verify_certificate(bytes: &[u8]) -> Result<Certificate<'_>, FailureId>;     // the §5 checks in §5's order; P-01 to P-04
pub fn identity_fingerprint(identity_pk: &[u8]) -> Fingerprint;
pub fn device_fingerprint(card: &[u8]) -> Fingerprint;
pub enum ControllerMsg { KeyReport(Vec<u8>), CertInstall(Vec<u8>), PairStart { mode: Mode, os: SecretBytes<32>, phone_entropy: SecretBytes<32> }, PeerCert(Vec<u8>), PeerVerdict(Verdict), SasShow(u32), UserVerdict(UserVerdict), Result(PairResult), DeleteSession(Fingerprint) }
impl ControllerMsg { pub fn parse_from_phone(bytes: &[u8]) -> Result<ControllerMsg, FailureId>; pub fn encode(&self) -> Vec<u8>; }   // P-11, direction included
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Mode { Optical, Sas }
pub struct PairingDraws { /* PRK_rng and the draw index */ }
impl PairingDraws { pub fn new(phone_entropy: &SecretBytes<32>, node_entropy: SecretBytes<32>) -> Self; pub fn draw<const L: usize>(&mut self, index: u32) -> SecretBytes<L>; }   // §6.5 table; an index is never reused
pub struct Derived { pub th: [u8; 32], pub conf_i: [u8; 32], pub conf_r: [u8; 32], pub s_0: SecretBytes<32>, pub b_init: SecretBytes<32> }   // RK0 and K_conf never leave derive.rs
pub fn transcript_hash(flight1: &[u8], flight2: &[u8], flight3_head: &[u8]) -> [u8; 32];
pub fn sas(flight1: &[u8], flight2: &[u8], n_i: &[u8; 32], n_r: &[u8; 32]) -> u32;
pub enum PairEvent<'a> { Start(ControllerMsg), Flight(&'a [u8]), Bad, Cancel, PeerOk { replace: bool }, PeerNo, SasOk, SasNo, RngFail }
pub enum PairEffect { SendFlight(Vec<u8>), ToPhone(ControllerMsg), SavePending(NewSession), SavePaired(NewSession), EraseOldSession(Fingerprint), SendHello, Fail(FailureId) }
pub struct Initiator { /* §6.4 state */ }  pub struct Responder { /* §6.4 state */ }
impl Initiator { pub fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect>; pub fn state_name(&self) -> &'static str; }
impl Responder { pub fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect>; pub fn state_name(&self) -> &'static str; }
pub struct PairContext<'a> { pub own_cert: &'a [u8], pub own_static: &'a xwing::DecapsKey, pub sessions_held: usize, pub holds_session_with: &'a dyn Fn(&Fingerprint) -> bool, pub known_bad: &'a [[u8; 32]], pub rng_ok: bool }
pub struct NewSession { pub role: Role, pub fp_i: Fingerprint, pub fp_r: Fingerprint, pub th: [u8; 32], pub trust: Mode, pub s_0: SecretBytes<32>, pub b_init: SecretBytes<32>, pub x_0: Option<SecretBytes<32>>, pub rk0_r: [u8; 32] }
```
Tiers: oracle author deep, worker standard, review deep.

**Units.** Table units: every row of the two §6.4 tables; P-01 to P-15. Rule units: `m6-identity-and-device-fingerprints`, `m6-certificate-check-order`, `m6-controller-codec` (every type's body length through `spec`, unknown type, wrong length, wrong direction), `m6-provisioning` (KEY_REPORT, CERT_INSTALL, P-13 keeps the previous certificate), one codec unit per flight with its total through `spec::frame_total`, `m6-length-checked-before-buffering`, `m6-draw-table` (each device's draws by index and length; a skipped draw's index is not reused), `m6-transcript-and-components-order`, `m6-confirmation-labels-differ-by-role` (a reflected code fails), `m6-sas-over-flights-1-and-2-only` (changing flight 3 changes `th` and not the SAS), `m6-sas-commit-opens`, `m6-optical-zero-fields` (P-09), `m6-erasure-list` (after Done, Pending or Failed the pairing object holds none of the values §6.3 lists; checked through a test-only `holds_secret_material()`), `m6-own-key-and-known-bad` (P-06), `m6-replace-guard` (P-12, including the contact limit with Pending sessions counted), `m6-pending-saved-before-flight-4`, `m6-pending-sends-nothing-and-accepts`, `m6-promotion-in-same-commit-as-first-frame`, `m6-hello-is-resync-of-block-1`, `m6-flight-4-lost` (I Failed, R Pending, R never sends), `m6-s1-delayed-hello-still-promotes` and `m6-node-never-deletes-pending-by-clock` (the revision 4 S1 scenario), `m6-replace-erases-old-only-at-done-or-promotion`, `m6-both-modes-end-to-end`, and Review Focus 3: `m6-pairing-link-any-split` (a property test over every split of the four flights into pieces; the buffered byte count never exceeds the expected flight's size).

- [ ] **Steps A to F** as the milestone procedure.

### Task 15: The node (§6.1, §7.3, §7.4, §8, §11 caps, §6.5 RNG scope) — milestone M7

**Files:**
- Create: `crates/cairn-core/src/node.rs`; `conformance/tests/m7/*.rs`
- Modify (loop): `session.rs`, `codec.rs`, `audit.rs`

**Interfaces:**
- Produces, and from here on frozen for Tasks 16 to 19:
```rust
pub struct NodeConfig { pub profile: Profile, pub busy_mesh: bool, pub max_queued: usize }   // max_queued is this plan's decision, default 32
pub enum Output {
    Carrier { peer: Fingerprint, frame: Vec<u8> },
    PairingLink(Vec<u8>),
    Controller(Vec<u8>),
    Deliver { peer: Fingerprint, body: Vec<u8> },
    Status { peer: Option<Fingerprint>, status: Status },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Status { WaitingForPeer, RePairInPerson, SessionLost, RngError, StoreError, PairingFailed(FailureId), Paired, Pending }
pub struct Diagnostics { pub rejected_m04: u64, pub dropped_m06: u64, pub refills: u64, pub equal_tag_candidates: u64 }
pub struct Node<M: Medium, E: Entropy> { /* private */ }
impl<M: Medium, E: Entropy> Node<M, E> {
    pub fn boot(medium: M, entropy: E, config: NodeConfig) -> Result<(Self, Vec<Output>), CoreError>;   // the one CheckedEntropy::new; §8 boot; lease resume; rule (a) RESYNCs
    pub fn on_carrier(&mut self, frame: &[u8]) -> Vec<Output>;
    pub fn on_pairing_link(&mut self, bytes: &[u8]) -> Vec<Output>;
    pub fn on_controller(&mut self, bytes: &[u8]) -> Vec<Output>;
    pub fn send(&mut self, peer: &Fingerprint, body: &[u8]) -> Result<Vec<Output>, CoreError>;
    pub fn slot(&mut self, peer: &Fingerprint) -> Vec<Output>;            // the SLOT event: at most one CHUNK frame
    pub fn request_healing(&mut self, peer: &Fingerprint) -> Vec<Output>; // the user's DUE
    pub fn tick(&mut self, monotonic_ms: u64) -> Vec<Output>;             // reply limiter and capped retransmission pacing only
    pub fn sessions(&self) -> Vec<(Fingerprint, SessionStatus)>;
    pub fn diagnostics(&self, peer: &Fingerprint) -> Option<Diagnostics>;
    pub fn into_medium(self) -> M;                                        // power loss: RAM gone, storage kept
    #[cfg(feature = "audit")] pub fn set_audit(&mut self, audit: Box<dyn Audit>);
}
```
Tiers: oracle author standard, oracle review deep, worker standard, review deep.

**Units.** Rule units: `m7-first-boot-formats-and-generates-static-key-after-rng-test`, `m7-boot-resumes-at-lease-and-sends-boot-resync`, `m7-boot-commit-failure-blocks-session` (S-04), `m7-lost-session-is-marked-and-reported` (S-01, S-02), `m7-tag-table-is-union-over-contacts`, `m7-frame-for-nobody-costs-no-aead` (with the contact limit of sessions loaded, a random frame causes zero AEAD trials), `m7-contact-limit`, `m7-delete-session` (P-14 and the §8 deletion order, reassembler discarded), `m7-global-reassembly-cap` (C-07), `m7-rng-startup-test-at-every-boot`, `m7-rng-failure-scope` (§6.5: pairing, proposals and Braid key generation blocked and shown; sending and receiving under existing keys continue), `m7-outputs-only-after-commit` (with `fail_at` on every mutation of one `send` and one `on_carrier`, no `Carrier` or `Deliver` output precedes its commit; M-08, M-09), `m7-halted-session-sends-and-accepts-nothing`, `m7-two-nodes-pair-and-talk` (optical and sas, over an in-memory pairing link, then 500 messages each way with three ratchet steps and one Braid epoch, lossless), `m7-state-copy-then-epoch-heals` (R4, §14: copy both media, complete one Braid epoch and the classical step that absorbs it, and show that nodes booted from the copies open none of the frames sent afterwards, in each direction), and Review Focus 1 and 2: `m7-body-empty-and-too-long`, `m7-capped-queue-is-bounded`.

- [ ] **Steps A to F** as the milestone procedure. After Step F the `NotImplemented` variants are deleted from `StoreError` and `CoreError` in one controller commit; `make verify` and `make conformance` must still exit 0.

---

### Task 16: §16 test vectors

**Files:**
- Create: `crates/cairn-accept/Cargo.toml`, `src/bin/gen_vectors.rs`, `src/vectors.rs`; `crates/cairn-core/tests/vectors/{s4_combine,s5_fingerprint,s5_certificate,s6_pairing,s7_message_entry,s7_frame_seal,s7_frame_open,s7_resync,s8_store_record,s9_ratchet_step,s10_braid_transition,s11_chunk}.json`, `SOURCE.md`
- Create: `scripts/vector_check.py`, `scripts/tests/test_vector_check.py`, `scripts/vector_schema.json` (the §16 schema, extracted from the frozen file by the script, not retyped)
- Modify: `Makefile` (`verify` gains the two vector lines), `protected.sha256`

**Interfaces:**
- Consumes: the public functions of Tasks 9 to 15.
- Produces: `cargo run -p cairn-accept --bin gen_vectors -- <out dir>` (deterministic: two runs give identical bytes); `python3.11 scripts/vector_check.py crates/cairn-core/tests/vectors` exits 0.

Single pass, standard tier, deep review. The vectors are produced by the implementation, so on their own they prove nothing; two things make them evidence.

- [ ] **Step 1: failing tests** `scripts/tests/test_vector_check.py`: `test_schema_is_the_one_in_the_spec`, `test_every_failure_row_has_a_vector` (the set of `failure_id` values over all files equals the §13 IDs), `test_required_inputs_and_outputs_per_kind` (the §16 table), `test_altered_output_is_caught`.
- [ ] **Step 2: independent re-derivation.** `vector_check.py`, written from the specification by an agent that has not read `crates/cairn-core/src`, recomputes with the Python standard library only (`hashlib`, `hmac`): every `combine` output from its inputs (§4.2), fingerprints (§5), `th`, `th12`, the confirmation codes and the SAS (§6.3), block keys and entries (§7.2), resync entries (§7.6), the store key ratchet, cold key and slot check (§8), and the five per-epoch keys and `S_(c+1)` from a given dh output (§9.1). A mismatch is a finding against the code or the specification, never fixed in the checker to match.
- [ ] **Step 3: generate, check, protect.** Run the generator, run the checker, add every file's hash to `protected.sha256`, add a Rust test `vectors_replay` in `crates/cairn-core/tests/` that feeds every vector back through the public functions. Pairing vectors record every §6.5 draw with its index and length.
- [ ] **Step 4:** `make verify` exits 0. Commit.

### Task 17: Conversation harness, invariants and the visible acceptance suite

**Files:**
- Create: `crates/cairn-accept/src/{lib,driver,scenario,checker,measure}.rs`, `src/bin/accept.rs`, `tests/{checker_sensitivity,smoke}.rs`, `README.md`
- Create: `stages/02_build/output/phase1_measurements.md`
- Modify: `Makefile` (`accept-smoke`, `accept`)

**Interfaces:**
- Consumes: `Node`, `Output`, `Audit`, `MemMedium`, `cairn_sim::{Channel, ChannelConfig, LossModel, BURSTY_20, BURSTY_40}`.
- Produces:
```rust
pub enum AuditEvent {                      // defined in cairn-core/src/audit.rs under feature "audit"
    Sealed { session: [u8; 32], dir: Dir, epoch: u32, counter: u32, resync: bool, entry_digest: [u8; 32], frame_digest: [u8; 32] },
    Opened { session: [u8; 32], dir: Dir, epoch: u32, counter: u32, resync: bool, reopen_of_kept: bool, entry_digest: [u8; 32] },
    AeadTrial, TagLookup,
    RecordSealed { record_id: u16, generation: u64, key_digest: [u8; 32], ciphertext_digest: [u8; 32] },
    BlockEntered { session: [u8; 32], dir: Dir, epoch: u32, block: u32 },
}
pub struct Scenario { pub seed: u64, pub loss: LossModel, pub profile: Profile, pub mode: Mode, pub messages: Vec<Step> }
pub enum Step { Send { from: Role, len: usize }, Reboot { who: Role, fail_at_mutation: Option<u64>, torn: bool }, Partition { frames: u32 }, OneWay { from: Role, frames: u32 }, Heal, Advance { ms: u64 } }
pub fn generate(seed: u64, cell: Cell) -> Scenario;          // Cell: loss 20 or 40, Independent or Bursty
pub fn run(scenario: &Scenario) -> Outcome;                   // Outcome { violations: Vec<Violation>, stats: Stats }
```
- `cargo run --release -p cairn-accept --bin accept -- --cell 20-independent --conversations 10000 --base-seed <n> --jobs 8 --out target/accept/<cell>.json`; exit 0 only with zero violations.

**What "a conversation" is (this plan's decision).** Two nodes paired over a lossless in-memory pairing link (the pairing itself is part of each conversation, half optical, half sas), then a seeded script over the lossy channel: 70% short (20 to 120 messages in total), 25% medium (250 to 700, enough for ratchet steps and at least one Braid epoch), 5% long (1,500 to 3,000); each with seeded reboots (half of them with power lost at a random store mutation, half of those torn), partitions, one-way spells, duplicates and reordering from `cairn-sim`, and SLOT offers interleaved by the driver under the profile's §12 pacing and burst rule (the node has no clock, so the driver is the scheduler); then a drain with loss off, and a probe message each way. Profiles are spread evenly over Meshtastic, MeshCore and Reticulum. "10,000 conversations at 20% and 40% loss, independent and bursty" is read as four cells of 10,000 each.

**Invariants the checker enforces (a violation fails the cell):**
1. No (session, direction, epoch, counter) is sealed twice, across reboots included (R5).
2. No entry digest is sealed for two different frames; no message entry is opened twice; a resync entry opens again only as the kept entry's byte-identical retransmission and then delivers nothing (R5, M2).
3. No (record_id, generation) and no wrapping-key digest seals two different record ciphertexts (§8).
4. Every delivered body was sent once by the peer under the same session and is delivered at most once (M2).
5. No session is Halted or Lost at any point, and after the drain neither side is capped and both probes are delivered ("no dead session").
6. No sender enters a block outside the bound of §7.6 claim (1).
7. `Channel::oversize()` is zero and every send used `send_checked`.
8. No `Carrier` or `Deliver` output precedes the commit that records it.

Two distinct entries whose 4-byte tags happen to be equal are not a reuse (§7.4 says tags are not guaranteed distinct); they are counted and reported.

- [ ] **Step 1: checker sensitivity first** (`tests/checker_sensitivity.rs`): for each invariant, a hand-built event stream that breaks it and an assertion that the checker reports exactly that violation, plus one clean stream that reports none. Run; expected: compile errors.
- [ ] **Step 2: implement** the checker, the driver and the scenario generator. `tests/smoke.rs`: `smoke_200_conversations_per_cell` (seeds fixed in the file), which is `make accept-smoke`.
- [ ] **Step 3: measurements**, each a function in `measure.rs` and a table in `phase1_measurements.md`, none of them a pass or fail gate except where the specification says so:
  - a whole Braid epoch per carrier profile under independent loss at 20% and 40% with lossy acknowledgements: the share of epochs completed within the §10.5 allowances, against the 0.95 of R7 (a miss is a finding against §10.5 or §12, as §15.3 says, not a code change);
  - the same under `BURSTY_20` and `BURSTY_40`: the smallest allowances that reach 0.95 (R7's "burst loss needs more");
  - resync liveness (§15.3): partition, dropping relay, one-way link and repeated reboot; time and frames from "one copy gets through" to "no longer capped"; recovery latency when replies are lost, including the hourly regime;
  - the unsourced values (review T2): how often the reply limiter's doubling delays a genuine recovery and by how much; the distribution of time from RESULT pending to promotion when the hello travels by carrier, against the 10-minute prompt;
  - the full healing cost per 200 messages including allowances, ACKs, overshoot, RESYNC and DATA_RK bytes, in frames and in airtime from `cairn-airtime` (§12 "Amortised cost").
- [ ] **Step 4: run the four cells** with `make accept`; record seeds, wall time, the result files' hashes and the counts in `phase1_measurements.md`. A violation is debugged with the superpowers systematic-debugging skill and fixed through a new conformance unit and the loop, never by changing the checker or the seed.
- [ ] **Step 5:** `make verify` exits 0. Commit.

### Task 18: Held-out suite

**Files:** in a separate clone outside the repository folder and outside the loop worktree, on branch `phase1-heldout`, which is not pushed until Task 19 has finished. Its path is given only to this task's author and to the Phase 1 verifier.

Single pass, deep tier, written from the specification, `crates/cairn-accept`'s public interface and the `Node` interface of Task 15; the author does not read `crates/cairn-core/src` and none of its work is shown to an implementer or a loop worker.

- [ ] **Step 1:** a second scenario generator with its own distributions (different length mix, reboot and partition placement biased to block boundaries, lease boundaries, the first frame after a ratchet step and the middle of a Braid object), its own seeds, and 2,500 conversations per cell.
- [ ] **Step 2:** two checkers the visible suite does not have: an erasure probe (after each reboot, the bytes of `MemMedium::dump()` plus the node's serialized state contain no entry digest preimage that the audit log shows as used; R3, R10) and a state-copy probe (copy both media at a random point, let a Braid epoch complete, and check that the copied state can no longer open frames sent afterwards; R4, as far as a test can show it).
- [ ] **Step 3:** a list of five planted faults for Task 19, each a one-line change to `cairn-core` or `cairn-store` with the invariant expected to catch it (for example: skip the erase of a used entry; hand the frame to the carrier before the commit; resume at the current block instead of the leased one; reuse a wrapping-key generation after boot; accept a fifth AEAD candidate).

### Task 19: Phase 1 exit

**Files:**
- Create: `stages/03_verify/output/phase1_final_review.md`, `stages/03_verify/output/phase1_verdict.md`
- Modify: `docs/status.md`, `docs/roadmap.md` (status line), `README.md` ("What has not run")

- [ ] **Step 1: whole-branch review** (deep tier, a session that wrote nothing in this phase): the diff of `phase1-core` against `phase0-foundations`, against the specification and R1 to R12.
- [ ] **Step 2: exit verification** (a different session again), on a fresh clone: `make verify`, `make conformance`, `make accept`, `make model` and `make model-phase1`, each with exit status and time; then the held-out suite from its own clone; then each planted fault of Task 18 on a scratch copy, showing the named invariant catches it; then a search of the tree for `NotImplemented`, `todo!`, `unimplemented!`, `unwrap()` and `expect(` outside tests. Verdict PASS, FAIL or BLOCKED with evidence.
- [ ] **Step 3: the record.** `docs/status.md` and the README say what ran and what did not (nothing on a radio, nothing audited, §8 still provisional, liveness measured not proven); the wiki project page and log are updated (stage 05).
- [ ] **Step 4: human gate.** The owner reads the verdict. Merging, publication and any security claim stay his.

**Phase 1 is done when:** the four acceptance cells report zero violations over 10,000 conversations each; the held-out suite reports zero; every §13 row has a conformance test and a vector; `make verify`, `make conformance` and both model targets exit 0 on a fresh clone; and an independent verifier has written PASS.

## Prerequisites carried from Phase 0

Every item of `docs/phase1-prerequisites.md`, with where it lands.

| Item | Where |
|---|---|
| Incremental ML-KEM library spike | Done 2026-11-18 (`decisions.md`, `spikes/incremental-mlkem/`); productionised in Task 6; the header-hash finding is D3 and Task 1 |
| FrodoKEM-1344 without the standard library | Spike done 2026-11-18 (`decisions.md`, `spikes/frodo-nostd/`); D2; Task 6 Step 7; Task 1 if the suite changes |
| Owner ratifies revision 5 | D1 |
| Mechanical protection stronger than the manifest | Task 2 |
| §8 provisional | Task 9 implements it as written; measuring flash cost is deferred to Phase 3, as §8 says |
| Role-mixed pairing models, longer budget | Done 2026-11-18 (`model/results_roles.txt`, `model/README.md`) |
| Absorb queue with a second Braid epoch | Task 7 |
| Whole healing epoch under burst loss; committed script of the §10.5 formula | Task 3 Step 3 (script); Task 17 Step 3 (measurement) |
| One `CheckedEntropy`, one site | Task 6 Step 6; Task 15 (`Node::boot`) |
| `oversize()` asserted, or `send` fallible; Reticulum profile | Task 4; Task 17 invariant 7 |
| One reassembler per authenticated session | Task 13 |
| Hold back part of the conversation suite | Task 18 |
| T4 | Task 4 |
| T5 | Task 4 |
| T2a | Task 3 Step 1 |
| T6 | Task 5 |
| T7 | Task 6 Steps 3, 5 and 6 |
| T2 (unsourced values; S1 scenario) | Task 17 Step 3; Task 14 (`m6-s1-*`) |
| T3 | Task 3 Step 2 |
| Minor 3, Minor 5 | Task 5 (`chunk_at`) |
| Minor 4 | Task 13 (`m5-braid-object-checks`) |
| Minor 6 | Task 2 Step 6 |
| Minor 7 | Task 3 Step 4 |
| Minor 8 | Tasks 4 and 5 |
| Minor 9, Minor 10 | Task 1 |
| Minor 12 | Task 3 Step 5 |
| N-1, N-3 | Task 2 Step 5 |
| Bare-metal negative check for `pairing-frodo` | Task 3 Step 4 |

**Deferred, explicitly:** measuring the §8 flash rewrite cost, RNG test parameters, memory for the contact limit of sessions, FrodoKEM time on the target and whole-image rollback (all Phase 3, as the specification assigns them); the phone side of the controller link beyond a test fixture (Phase 4); introductions, cold contact, revocation distribution and groups (Phase 2, §15.1); the reviewer's optional capped-sender mitigation of §7.6 (not adopted by the specification; Task 17 measures the latency that would justify reopening it).

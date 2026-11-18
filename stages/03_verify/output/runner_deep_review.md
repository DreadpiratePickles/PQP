**PASS WITH FIXES.** The fixes that must land before the first loop run are C1 and I1 to I6 below. A re-review of those fixes (scoped, deep tier) should come before `prepare` is run on a real milestone.

# Deep review of the build-down loop runner (deep tier, adversarial)

Reviewed: `phase1-core` at 6deb7c1 (runner, git helper, state, check_protected, config, contract, both test files, the 7afb3f9..c611deb diff with its brief and report). The runner files are unchanged up to 374ed3c. `scripts/conformance_done.py` changed in 7ecef5a (it now matches names exactly), and where it matters this review uses the newer version. All experiments ran in a scratch clone and scratch repositories under `<scratch>/review-runner/`, with scripts `exp/e*.py` and helper `exp/harness.py`. Nothing was written in the controlling checkout except this file. The existing 69 runner tests pass at 6deb7c1 (`python3.11 -m unittest scripts/tests/test_loop_runner.py scripts/tests/test_loop_runner_external.py`, OK).

What holds up under attack: the protected-path diff (default deny), restoring protected copies from `kept`, the kept pin, by-path fetching, git config in the clone during the fetch, symlink and submodule modes, and case-variant paths. Every bypass I got working went around those checks rather than through them. The gaps are what the oracle actually runs, which inputs the runner trusts, and two stop rules.

## Critical

**C1. The regression oracle never re-runs the current milestone's done units, and neither does the final "checklist empty" check.** Files: `scripts/loop_git.py:233-239` (protected paths restored from `kept`, which includes `stages/02_build/loop/*/checklist.json`), `scripts/conformance_done.py:52-53,86` (it reads checklists from the tree it runs in), `scripts/loop_runner.py:306-307,404-405`.
- Scenario: plan Step A commits the checklist with every unit `pending`. The runner records `done` only in the controlling working tree and never commits it. `make conformance-done` runs in the scratch tree, so it sees the trusted copy with zero done units and runs only the reader's tests. The final oracle on `kept` has the same blindness.
- Effect: a worker on unit N that breaks unit 1 is kept. This is the ordinary, non-adversarial case: shared parser code, where the worker runs only its own test and `make verify`, which excludes milestone tests. The loop can then end with exit 0 "checklist empty" while done units fail. Experiment E2 reproduced exactly this.
- Smallest fix: the runner builds the done-units command itself from its in-memory checklist: `cargo test --manifest-path conformance/Cargo.toml --locked --test {milestone} -- --exact <every done test> <this unit's test>`. It checks each name with the anchored ran pattern, and runs this in `_judge` and in `_final_oracle`.
- Keep `make conformance-done` for earlier milestones, whose checklists must be committed with their final statuses when the milestone closes. Write that step into the milestone procedure.

## Important

**I1. A worker can get std, and with it `process::exit(0)`, while keeping `#![no_std]` and `#![forbid(unsafe_code)]`. Nothing checks those crate attributes, so the "seen to run by name" rule can be forged.** Files: `stages/02_build/loop/config.json:23` (`crates/cairn-core/src/**` is mutable, `lib.rs` included), `scripts/loop_runner.py:171-175` (the pattern is matched against merged stdout and stderr, which the code under test can write to), `Makefile:7-21`.
- E1 used real cargo and real libtest. The mutable `lib.rs` gets `#[cfg(not(target_os = "none"))] extern crate std;`. The function under test writes `test test_u1 ... ok` plus a libtest summary straight to `std::io::stdout()` (not captured by libtest), then calls `std::process::exit(0)` before the assertion.
- Result: the unit was kept and the run ended with exit 0 "checklist empty". The riscv32imac build and `clippy -D warnings` were both green, yet the assertion (`answer() == 42`) never ran (real value 0).
- The plausible, non-adversarial version is a worker that drops `#![forbid(unsafe_code)]`, or makes `no_std` conditional so it can use std collections. Nothing in the oracle notices, although both are global constraints (R11, `forbid(unsafe_code)`).
- Smallest fix, both parts:
  1. Make each crate root (`crates/cairn-core/src/lib.rs`, `crates/cairn-store/src/lib.rs`) a protected skeleton file that holds the attributes and the `mod` lines. The other files under `src/` stay mutable.
  2. Add a runner-side check that no file under the mutable globs contains `extern crate std`. In a `#![no_std]` crate that is the only way to reach std.
- Also anchor the ran pattern to `^test {unit_test} \.\.\. ok$` (MULTILINE), as `conformance_done.py` now does. Today the runner and the done script disagree on what "ran" means.

**I2. The same-failure stop never fires for cargo failures, and the recorded "first error line" is useless.** Files: `scripts/loop_runner.py:170` with `scripts/loop_state.py:372-376` (`first_line`), and `scripts/loop_runner.py:331-332`.
- The first non-empty line of a failing `cargo test` is `Compiling <crate> v0.0.0 (<scratch path>)`. The scratch path is a fresh `mkdtemp` every iteration, so the line differs every time.
- E10: six iterations with the same assertion failure produced six different "first error lines". The loop ran until the iteration budget, and `same failure` (3) never triggered. The contract's repeated-failure stop is therefore not enforced for cargo failures.
- Smallest fix:
  1. Take the first line matching `^error|panicked at|^test .* FAILED$|^test result: FAILED`, falling back to the first line.
  2. Replace the scratch tree path with `<tree>` in that line and in the evidence file.
- The second part also stops the evidence file from telling the next worker where the oracle runs (see stated limit 1, E11).

**I3. Security stops are not sticky: `run` ignores the `stop` key, and `prepare --reset-stops` clears it.** Files: `scripts/loop_runner.py:386-389` (`_run` never reads `state["stop"]`), `scripts/loop_runner.py:551-555`, and in `run` mode `scripts/loop_runner.py:292-293` (the protected-path stop is never recorded).
- E3: `judge` stopped with "protected path changed: docs/spec.md". `prepare` then refused, as it should. But a plain `run` (no flag) went on and kept three units, with the `stop` key still in `run_state.json`. In `run` mode alone, rerunning after any protected-path or tamper stop just retries the unit.
- Smallest fix:
  1. `_record` writes `state["stop"]` for any `failure.stop` in both modes.
  2. `_run` and `external_prepare` both refuse while it is set.
  3. `--reset-stops` clears only the no-progress and same-failure counters. A security stop is cleared only by a separate, explicit `clear-stop --reason "<text>"` that appends a row to `results.tsv`. That cannot stop a determined same-user session, but it makes the reset an explicit act on the record rather than a flag the driving session passes by habit.

**I4. In external mode the runner's trust anchor is a working tree the worker sits in.** Files: `scripts/loop_state.py:128-198` (config read from the working tree at every call), `scripts/loop_git.py:185-186` (`protected_paths.txt` re-read at every check, including after the oracle), `scripts/loop_runner.py:126-132` (the manifest hash is compared with a value from that same mutable `config.json`).
- A subagent started by the controlling session has the controlling checkout as its working directory, and its Bash cwd is reset there before every call. Its Edit and Write tools take absolute paths. `worker_prompt.md` step 4 even names a relative path, `stages/02_build/loop/<milestone>/progress.md`, which from that cwd lands in the runner's state folder.
- E9, adversarial: a widened `mutable_globs` and an emptied `protected_paths.txt`, written by absolute path, got a commit that edits `docs/spec.md` kept. The next iteration's trusted-baseline check also misses it, because it uses the same emptied list.
- E9, accidental: work done and committed in the controlling checkout is "no commit" for the runner, which is safe, but it lands on the controlling branch and the runner never notices.
- Smallest fix, a tripwire:
  1. At `prepare`, record in `pending` the controlling HEAD, `git status --porcelain --untracked-files=no` of the controlling checkout, and the sha256 of `config.json`, `protected_paths.txt`, `worker_prompt.md`, `scripts/loop_*.py` and `scripts/conformance_done.py`.
  2. `judge` recomputes them before anything else, and a difference is a sticky security stop.
  3. Pin the config hash out of band: the controlling session passes `--expect-config-sha256` on every call, from a value it recorded when the loop started.
- Controller rule: the subagent brief gives the absolute clone path and requires `cd <clone> &&` in every command. Never use the Agent tool's `isolation: "worktree"`, which is the linked-worktree defect fixed earlier.

**I5. A worker that is still running after `judge` can write into the next iteration's clone, which has a fixed path, and its git configuration then runs inside the runner.** Files: `scripts/loop_git.py:134-145`, `stages/02_build/loop/config.json:14`.
- In external mode nothing kills the subagent. A `judge` called at the deadline is exactly the case where the worker is still alive.
- E8b: config planted between the runner's `git clone` and its `git -C <clone> checkout` (the race, made deterministic) ran a smudge filter inside the runner's checkout. A surviving worker can also commit onto the next unit's branch, mixing two workers' work.
- E8a: a symlink left at the clone path makes the next `prepare` stop. That is fail-closed, not charged, and the loop waits for a human.
- Smallest fix:
  1. A unique clone path per iteration, `<loop_clone>-<unit>-<n>`, prepared in a `mkdtemp` sibling and renamed into place only after `checkout` and `config` are done.
  2. Controller rule: stop the subagent (TaskStop) before `judge` or `abandon` whenever it has not returned by itself.

**I6. Oracle tests can be passed by worker-written trait impls and macros, not only by correct code.** Where: oracle-author rule (plan Step A and the Step C review), not runner code.
- `assert_eq!(x, Error::Reject)` calls `PartialEq` on a type whose impl lives in mutable `src/`. A worker that cannot match an error variant can write `fn eq(&self, _: &Self) -> bool { true }`. A derive becomes a hand-written impl, and the public signature is unchanged.
- The same applies to macros exported by the crate under test, and to `Debug` output a test compares.
- Smallest fix: a Step A rule, checked in Step C, that conformance tests compare only core types (integers, byte slices, `matches!` on enums) and never call macros from the crates under test. Alternatively, protect the skeleton file that defines the public types and their derives.

## Minor (14)

1. `loop_git.py:56-60`: `_make_writable` follows symlinks (deferred minor). E12: a read-only directory in the clone with a link to an outside file left that file at mode 0700 after `rmtree`. Fix: `os.chmod(..., follow_symlinks=False)`.
2. `loop_git.py:44-45`: global git config is still read by every runner git command. E7: `uploadpack.packObjectsHook` in a global config ran during the runner's fetch. In the clone's own config, that hook, `core.alternateRefsCommand`, `core.fsmonitor` and `core.sshCommand` did not run on git 2.56. Fix: add `GIT_CONFIG_GLOBAL=/dev/null` to `GIT_ENV`, and read `user.name`/`user.email` with a separate call.
3. `loop_runner.py:181-187,314-315`: if `tampered()` raises (for example the scratch `.git` was deleted by the code under test), the result is an ordinary failed iteration instead of a tamper stop. Make it the stop.
4. `loop_git.py:241-243`: a failed `worktree remove` is ignored, and stale "prunable" worktrees stay registered in the controlling repository (seen after E4). Run `worktree prune` and report the failure.
5. No lock between runner processes. Concurrent `prepare`, `judge` or `run` share one clone path and one state file. Add `fcntl.flock` on `<M>/.lock`.
6. `loop_runner.py:709-717`: usage errors (exit 2) for `prepare`, `judge` and `abandon` print a plain last line, not JSON.
7. `loop_state.py:216-249` and `loop_runner.py:363`: an empty `units` list is "checklist empty", exit 0, with no unit run. `test` may be an empty string. Require at least one unit and a non-empty, name-like `test`.
8. `loop_runner.py:198-202`: an unreadable `worker_prompt.md` silently becomes the built-in prompt. Stop instead.
9. `loop_state.py:264-268`: a missing `run_state.json` means defaults, so deleting it resets the iteration and wall budgets and the `stop` key. Refuse when it is missing but `results.tsv` exists.
10. `check_protected.py:105-108`: an unreadable vector directory becomes "no vector files".
11. `loop_git.py:165`: the `BLOCKED.md` first line is passed on unfiltered (deferred minor). Strip control characters. Its 200-character cap already exists.
12. E5: a case-variant new test file (`ONE.rs` beside protected `one.rs`, on APFS) is stopped as "changed during oracle", which is the right outcome with a misleading reason. Add a pre-oracle check for paths that collide under casefold or NFC, reporting a clear violation.
13. Oracle command 1 (`check_protected.py` in the scratch tree) can never fail, because all its inputs were just restored from `kept`. Say so in the contract, so nobody counts it as protection.
14. `progress.md` and the evidence files are channels between workers that a worker controls (oracle output is worker-controlled). That is acceptable at the same trust level, but the controlling session should treat them, and `reason` strings, as data.

## Experiments

All under `.../scratchpad/review-runner/exp/`. Each experiment is a fake controlling repository with the runner called in-process (`loop_runner.main`); I played the worker with my own commits or a small worker script.

| # | Attack | Steps | Observed |
|---|---|---|---|
| E1 | Output spoof plus early exit (real cargo and libtest) | `e1_spoof.py`: `corelib` (no_std, forbid unsafe), a protected `conf/tests/m1.rs` asserting `answer() == 42`, oracle `cargo test ... --exact test_u1`, regression riscv32imac build plus clippy `-D warnings`. The worker's `lib.rs` adds cfg-gated `extern crate std`, writes `test test_u1 ... ok` to stdout and calls `exit(0)`. | **Succeeded.** `run` exit 0 "checklist empty", u1 `done`, kept moved. At the baseline the test fails with exit 101. A first attempt without a committed `Cargo.lock` was stopped "protected path changed during oracle: conf/Cargo.lock": the oracle-side tamper check works. |
| E2 | Regression blindness | `e2_regression.py`: real `conformance_done.py` and `loop_state.py`, checklist committed as in Step A, fake cargo emulating libtest. The u2 worker overwrites u1's implementation. | **Succeeded.** Both kept, exit 0 "checklist empty". The cargo log shows conformance-done ran only `--test spec_reader`. The same script with the runner's own checklist on `kept`: "test test_u1 did not run and pass", exit 1. |
| E3 | Out-of-order calls after a security stop | `e3_stops.py`: `prepare`, then a spec edit and commit in the clone, `judge`, `prepare`, `run`, `prepare --reset-stops`. | `judge` stopped (protected path), and `prepare` refused. **`run` continued**: three units kept, exit 0, `stop` still in the state file. `prepare --reset-stops` cleared it. |
| E4 | Tamper during the oracle, hidden from `tampered()` (stated limit) | `e4_hide.py`: the code under test rewrites a protected `gate.py` (a later regression command, normally exit 1) to exit 0, copies the tree to a pristine sibling, and points `tree/.git` at a decoy repository whose `core.worktree` is that copy. | **Succeeded** for the iteration: kept, with "protected path changed during oracle" not raised. Here the final oracle caught it only because the unit code does not run in the final regression. In the real repository the code also runs inside `make verify`. |
| E5 | Case-variant test file | `e5_misc.py`: `update-index --cacheinfo` adds `crates/c/tests/ONE.rs` beside protected `one.rs`. | Oracle saw only the protected content. Stopped as "changed during oracle: ONE.rs". **Failed** (safe). |
| E6 | Symlink swaps | Mutable `src/impl.txt` turned into a symlink to `../docs/spec.md`; the `src` directory replaced by a symlink to `docs`. | Both stopped "protected path changed". **Failed** (safe). No test covers this: with the `SPECIAL_MODES` check removed, all 69 tests still pass (mutation run). |
| E7 | Clone config during the fetch | Clone config: `uploadpack.packObjectsHook`, `core.alternateRefsCommand`, `core.fsmonitor`, `core.sshCommand`. Then the runner's exact flags and environment for `git fetch <clone> refs/heads/<branch>`. | Clone-level: nothing ran, so **failed** (safe) on git 2.56. With a planted global config (`GIT_CONFIG_GLOBAL` pointing at a file, standing in for `~/.gitconfig`) the hook **ran**. |
| E8 | Stale worker after `judge` | (a) symlink at the clone path after `judge`; (b) filter config planted right after the runner's `git clone` (race made deterministic by wrapping `GitOps.git`). | (a) the next `prepare` stops "refusing to delete", not charged: safe, but wedged. (b) **succeeded**: the smudge filter ran inside the runner's `git -C <clone> checkout`. |
| E9 | Runner configuration by absolute path; wrong-directory work | `e9_config.py`: `mutable_globs ["**"]` and an empty protected list written into the control state folder, plus a spec edit in the clone. Then a worker that commits in the controlling checkout. | **Succeeded**: spec edit kept. Wrong-directory work: "no commit" (safe), but the commit is on the controlling branch and goes unnoticed. |
| E10 | Same-failure stop | `e10_samefail.py`: a wrong implementation, the same assertion failure every time, real cargo. | 6 iterations, stop "iteration budget spent". Each "first error line" was a different `Compiling corelib v0.0.0 (/var/folders/.../cairn-oracle-XXXX/tree/core)`. |
| E11 | Parent-directory cargo config (stated limit) | `e11_cargoconfig.py` with `TMPDIR` set to a private folder: `$TMPDIR/.cargo/config.toml` with `[target.aarch64-apple-darwin] runner = <script printing "test test_u1 ... ok">`, and a wrong implementation. | **Succeeded**: kept, exit 0. One file, no git and no Rust tricks. The evidence file gives the worker the scratch parent path. |
| E12 | `_make_writable` | `rmtree` with the runner's handler on a read-only directory containing a link to an outside file at mode 0444. | Outside file is now 0700 (deferred minor confirmed). |

## Answers to questions 1 to 6 (short)

1. **What reaches the oracle from the worker's commit:** only paths that pass `violations()` (`loop_git.py:207-222`): modifications inside `mutable_globs`, and additions inside `mutable_globs` or `new_test_globs`. Everything else, including any added path outside them, is a violation, because of default deny.
   - `build.rs`, `.cargo/**`, `Cargo.toml`/`Cargo.lock` (so `[patch]`, `[[test]]`, `harness = false`, features, profiles, members), `rust-toolchain.toml`, `Makefile`, a new `GNUmakefile` or `rust-toolchain`, `.gitattributes`/`.gitmodules` at the root, submodules (160000) and symlinks (120000): all violations. Modes are tested only through the unchanged-file case; there is no symlink test.
   - Reachable: arbitrary code in `src/**` (std via I1), `src/bin/*.rs` autobins, new `crates/*/tests/*.rs` (std, runs in `make verify`), `src/.gitattributes` (effect limited to `src/`), and README text (doctests).
   - Restored in the scratch tree: every protected path at `kept`.
   - Not covered from inside the clone: cargo and git config in parent directories or the home directory (E7, E11), and the shared oracle target directory.
   - Newlines and leading dashes: safe (`-z` throughout, `--`, `GIT_LITERAL_PATHSPECS`, IDs validated). Case and NFC variants: fail-closed (E5). The `$` in `glob_to_regex` accepts one trailing newline, which only widens matches inside `src/`.
2. **Recorded done without the test passing:** yes by E1 (std plus exit), by E11 (cargo runner config), and vacuously by I6.
   - With `--exact`, suffix and module-path names cannot make a missing test count unless the exit-0 route exists. `conformance_done.py` (7ecef5a) anchors names exactly. The runner should too (I1).
   - `#[ignore]` fails the pattern. The test's own `cfg` is unreachable from `src/`.
   - The code under test can detect the oracle (cwd contains `cairn-oracle-`, `option_env!("CARGO_TARGET_DIR")`), but that adds nothing beyond E1.
3. **Git handling:** no runner git command runs in the clone after the worker starts, while the worker is alive. That holds only if the worker has really stopped; E8b shows the window that opens when it has not.
   - `tampered()` and the scratch `checkout` do run git inside the scratch tree, whose `.git` file the code under test can rewrite (E4).
   - The fetch is file-transport only. Clone-level hooks and config are inert on git 2.56 (E7). Global config is not neutralised (Minor 2).
   - Refs, paths and messages from the clone are never used as arguments: the branch is recomputed, and only `FETCH_HEAD`'s SHA is used.
   - `kept` moves only by `update-ref <new> <pinned old>` (`loop_runner.py:312`).
4. **State:** state lives in the controlling checkout's `stages/02_build/loop/<M>/`, untracked and not ignored, and is read from there, never from the worker's commit. `progress.md` in the commit is never read by the runner.
   - The worker can reach the state only by absolute path, which is the default situation in external mode (I4, Minor 9).
   - Budget, wall-time, no-progress and same-failure stops use one `_decide` for `run`, `prepare` and `judge`. Same-failure is ineffective for cargo (I2).
   - Security stops are sticky only through `prepare` (I3).
   - No call sequence skips the oracle: the only keep path is `_judge`. No sequence leaves `kept` ahead of what the oracle saw. A crash between `update-ref` and `_record` shows up as "kept moved".
   - `abandon` charges a pending iteration. A `judge` that raises leaves `pending` in place for `abandon`, so no charged iteration is lost.
   - `--reset-stops` resets `since_progress`, `same_count` and `last_failure`, and in `prepare` also `stop`. It should not clear `stop` (I3).
5. **External mode:** only the fetched commit is judged, never the working tree. The exception is `BLOCKED.md`, which is read on purpose.
   - The race can only make `judge` take an earlier commit than the worker's last. That commit still has to pass the oracle, so the race cannot get an unverified commit kept. A `rmtree` that collides with a writing worker raises a Stop and leaves `pending`.
   - The clone is deleted, but a surviving worker can recreate the fixed path (E8a) or poison the next clone (E8b). Fix in I5.
6. **Fail-closed:** no path ends in exit 0 on an exception. Every subcommand except usage errors prints a JSON last line (Minor 6). The only swallowing is Minors 3, 4, 8 and 10.

## Stated limits: my judgment

1. **Same operating-system user** (absolute-path writes, build-cache poisoning, scratch git files). Not acceptable as it stands for a first run in external mode, because there the worker's default cwd is the controlling checkout (I4). Acceptable once these cheap tripwires are in:
   - I4's prepare and judge snapshot.
   - A fresh `CARGO_TARGET_DIR` per oracle run, inside the scratch temp directory. This removes cache poisoning, at the cost of one full build per iteration.
   - `tampered()` computed without git in the scratch tree: hash each protected file and compare with the blob IDs from `git ls-tree -r <kept>` in the controlling repository, then `os.walk` for new files. This defeats E4.
   - Refuse to run if a `.cargo/config*` exists in any ancestor of the scratch directory, or `$CARGO_HOME/config*` changed since loop start (E11). Place the scratch under a runner-owned directory rather than `$TMPDIR`.
   - `GIT_CONFIG_GLOBAL=/dev/null`.
   - The real mitigation is an OS sandbox for the oracle commands. `/usr/bin/sandbox-exec` exists on this machine; a profile that denies writes outside the scratch temp and the target directory would close E4 and E11 for the oracle side. **I did not test such a profile with cargo.**
2. **No per-iteration cost cap in external mode.** Acceptable for a first run if:
   - the controller stops the subagent at the deadline (TaskStop),
   - the milestone budget (2n+5 iterations) stays the only spend bound,
   - the owner knows this, which needs to be recorded.
3. **Subagents are not bound by `worker_settings.json`.** Acceptable: it was only ever the second layer, and in `run` mode it is narrow anyway, since Bash writes are not denied. But a subagent inherits the controlling session's permissions and cwd, and that checkout has `origin` with standing permission to push feature branches. A habitual "commit and push" would push the controlling branch. Before the first run:
   - put a "never push, always `cd <clone>`" line in the controller's brief,
   - consider a `Bash(git push:*)` deny in the controlling session for the loop's duration. That is a configuration change, so it is the owner's decision.

## Question 7: the deferred minors

1. Empty `uploadpack.packObjectsHook` and `core.alternateRefsCommand`: **leave the `-c` flags out.** Repo-level values in the clone are already inert on git 2.56 (E7). **Fix the real route instead**: `GIT_CONFIG_GLOBAL=/dev/null` (Minor 2, one line). A version assertion is not needed.
2. Symlink-following `_make_writable`: **fix** (Minor 1, one line, confirmed by E12).
3. `BLOCKED.md` first line unfiltered: **leave for the first run** (in external mode the controller reads the subagent's report anyway). Strip control characters when convenient (Minor 11).
4. Docstring sentence about scratch-tree failures: **leave.** Fix it together with Minor 3.
5. Narrow `worker_settings.json` (Edit/Write and one spelling of `git push`): **leave.** It is not applied in external mode, and for `run` mode an OS sandbox is the right layer, not more deny rules.

## Question 8: tests

Properties with no test that would fail if the property were removed:
- regression of done units (C1);
- same-failure with realistic cargo output (I2);
- security-stop stickiness across `run` (I3);
- integrity of the runner's own inputs (I4);
- unique or uncontaminated clone per iteration (I5);
- the symlink and submodule mode check (mutation: removing `SPECIAL_MODES` leaves all 69 tests passing);
- `extern crate std` and crate attributes (I1);
- `tampered()` surviving a rewritten scratch `.git` (E4);
- the global-config route (E7).

The three most valuable to add:
1. **Two-unit regression:** u2's commit makes u1's test fail. u2 must be left, and the final oracle on `kept` must fail if `kept` is broken (from E2).
2. **Same failure with a varying path:** a fake oracle whose first output line contains the scratch tree path and whose assertion line is constant must stop with "same failure" after 3 iterations (from E10).
3. **Sticky security stop:** after `judge` records "protected path changed", both `run` and `prepare --reset-stops` must refuse until the explicit clear (from E3).

---

# Re-review of the Task 2d fixes

**Gate for the first loop run: READY, provided the controller rules at the end of this section are followed.** One finding introduced by the fixes is Important (N1, the integrity window). A controller rule covers it for now, and it should be fixed in code soon.

Reviewed: `task2d-runner-fixes` at 680fbe9 (base 374ed3c), from a scratch clone (`scratchpad/review-runner/repo2`). File:line references are to 680fbe9. The regression runs used my earlier experiment scripts, copied to `exp2/` and changed only as the new configuration needs (`hardened: true`, `scratch_root`, the anchored ran pattern, a `worker_prompt.md`, and a `--expect-config-sha256` value recorded once when each fake loop starts). Each fake milestone calls `loop_runner.main` in-process.

## 1. Verdict per finding

| Finding | Verdict | Where | Test |
|---|---|---|---|
| C1 done units re-run | ADDRESSED | `loop_runner.py:274-279`, `:411-414` (judge), `:521-529` (final oracle); `_run_commands` `:173-202` | `DoneUnitsRegressionTests` (3 tests) |
| I1 crate roots | ADDRESSED | `config.json` `protected_extra_globs`; `loop_git.py:246-252`, `:307` | `test_crate_roots_are_protected_and_win_over_a_mutable_glob` |
| I1 source tripwire | ADDRESSED (tripwire, as the contract says) | `loop_git.py:53-58`, `:254-278`; called at `loop_runner.py:408-410` | `SourceCheckTests` (4 tests) |
| I1 anchored, shared ran definition | ADDRESSED | `loop_state.py:474-485`; `config.json` pattern; runner `:197` | `test_committed_config_pattern_is_anchored_and_matches_by_line`, `test_runner_and_done_script_share_one_ran_definition`, `test_hardened_runner_wants_the_exact_name_even_with_a_loose_configured_pattern` |
| I2 error line, `<tree>` | ADDRESSED | `loop_state.py:450-471`; `loop_runner.py:187-194` | `test_same_failure_with_a_varying_scratch_path_stops_after_three`, `test_first_error_line_rule` |
| I3 sticky stops, `clear-stop` | ADDRESSED | `loop_runner.py:442-443`, `:161-171`, `:475-477`, `:501-505`, `:680-684`, `:758-759`, `:712-729` | `StickySecurityStopTests` (5 tests) |
| I4 snapshot | ADDRESSED for prepare-to-judge; new gap N1 | `loop_runner.py:704`, `:764-766`, `:805-853` | `IntegrityTests` (3 tests) |
| I4 config pin | ADDRESSED | `loop_runner.py:946-961`, `:995`; `loop_state.py:149`, `:217-218` | `ConfigPinTests` (3 tests) |
| I4 clone-relative prompt | ADDRESSED | `worker_prompt.md`; `loop_runner.py:296-300` | `test_committed_config_is_hardened_and_prompt_names_the_clone`, `test_prompt_file_gets_the_absolute_clone_path` |
| I5 unique clone, rename-in | ADDRESSED | `loop_git.py:103-119`, `:163-206`; `loop_runner.py:341-342` | `UniqueCloneTests` (4 tests) |
| E4 tamper check without git | ADDRESSED | `loop_git.py:351-414`; exception is the stop `loop_runner.py:264-267` | `TamperCheckTests` (6 tests) |
| E11 scratch root, cargo config | ADDRESSED | `loop_state.py:229-238`; `loop_runner.py:204-242`, `:257-261` | `ScratchEnvironmentTests` (4 tests) |
| E7 global and system git config | ADDRESSED | `loop_git.py:46-51` (identity read only at `:203-204`) | `GitEnvironmentTests` (2 tests) |
| Final oracle fresh cache | ADDRESSED | `loop_runner.py:244-250`, `:262`, `:529` | `test_final_oracle_uses_a_fresh_build_cache_inside_the_scratch_root` |
| Minor 1 symlink chmod | ADDRESSED | `loop_git.py:68-72` | `test_remove_clone_does_not_chmod_through_a_symlink` |
| Minor 3 tamper error is the stop | ADDRESSED | `loop_runner.py:264-267` | `test_an_exception_in_the_tamper_check_is_the_tamper_stop`, `test_deleted_scratch_git_is_the_tamper_stop_not_a_failed_iteration` |
| Minor 4 prune and report | ADDRESSED | `loop_git.py:339-349` | (indirect; the implementer says the old leak was not reproduced) |
| Minor 5 lock | ADDRESSED | `loop_state.py:360-374`; `loop_runner.py:116-117`, `:457`, `:593`, `:629` | `test_a_second_process_gets_runner_busy` |
| Minor 6 usage JSON | ADDRESSED | `loop_runner.py:912-950` | `test_usage_errors_of_the_json_commands_end_with_json` |
| Minor 7 checklist | ADDRESSED | `loop_state.py:24`, `:268-282` | `test_checklist_needs_a_unit_and_a_name_like_test` |
| Minor 8 unreadable prompt | ADDRESSED | `loop_runner.py:289-294`, `:348` | `test_unreadable_worker_prompt_is_a_stop` |
| Minor 9 missing state file | ADDRESSED | `loop_state.py:313-316` | `test_missing_state_file_with_results_is_refused` |
| Minor 10 vector directory | ADDRESSED | `check_protected.py` (`os.walk` with `onerror`, code `unreadable`) | `test_check_protected_hardening.py` (3 tests) |
| Minor 11 control characters | ADDRESSED | `loop_state.py:453-455`; `loop_git.py:226` | `test_blocked_line_has_no_control_characters` |
| Minor 13 contract text | ADDRESSED | `stages/02_build/CONTEXT.md` Oracle line | (text) |

- **Contract:** the two `## Loop` sections are byte-identical (compared in Python, from `## Loop` to the end of each block). Each changed line matches the code. Two caveats: run mode takes no integrity snapshot, and the contract's (6) says "between `prepare` and `judge`", which is true but is also the limit described in N1.
- **The two edits to `test_loop_runner_external.py`** strengthen the tests. They now assert that `--reset-stops` is refused after a security stop and that only `clear-stop --reason` lets `prepare` go on.

## 2. Regression runs (`exp2/`)

| Experiment | Outcome |
|---|---|
| E1 std plus exit | blocked by the source check (`source-check`, inner attribute in the changed `lib.rs`; in the real configuration the crate root is also a protected path) |
| E2 unit 2 breaks unit 1 | blocked by the done-unit re-run: u2 left four times with `test test_u1 ... FAILED`, kept stays at u1 |
| E3 out-of-order calls after a security stop | blocked by the sticky stop: `run` exits 3 with the stop, `prepare --reset-stops` exits 3 |
| E4 hidden tamper | blocked by the tamper check without git (`protected path changed during oracle: gate.py`); no worktree stays registered |
| E5 case variant, E6 symlinks | still safe (stop), as before |
| E7 hook in the user's global config | blocked by `GIT_CONFIG_GLOBAL=/dev/null` (the hook runs without the runner's environment, not with it). Checked with a stand-in `HOME` (`exp2/e7b.py`) |
| E8a link at the next clone path | blocked by the clone-path check: prepare stops, nothing deleted, nothing charged |
| E8b planting in the clone during its build | skipped: the runner now builds under a random sibling name, and my script's hook assumed the fixed name. Code reading (`loop_git.py:176-195`) and `test_nothing_runs_in_the_final_path_before_the_rename` are the evidence |
| E9 config widened by absolute path | blocked by the config pin |
| E9b only `protected_paths.txt` emptied | blocked by the integrity snapshot (`integrity: changed between prepare and judge: protected_paths.txt`) |
| E10 same failure | blocked: stopped "same failure" after 3; first error line `test test_u1 ... FAILED` |
| E11 cargo config above the scratch root | blocked by the cargo-config check (`cargo config found: …/.cargo/config.toml`) |
| E13 (new) runner input changed during judge's oracle | **still succeeds**: not caught at that judge or at the next prepare/judge pair. This is N1 below |

## 3. The three questions

**(a) Is `protected_extra_globs` equivalent to `protected_paths.txt`? Yes.**
- `GitOps.protected_globs()` (`loop_git.py:246-252`) merges the key into the same list. That list is used by:
  - the commit check, where a protected glob is tested before any mutable glob (`:307`);
  - the scratch-tree restore, through `protected_set` (`:285`, `:331`);
  - the after-oracle tamper check (`:395`);
  - the trusted-baseline check (`loop_runner.py:156`);
  - the source check, which skips protected paths (`:262`).
- The list is cached once per process, so code under test that rewrites the file during an oracle does not change the judge that is running.
- `config.json` is covered both by the snapshot (`loop_runner.py:810`) and by the pin (`:960`). Its `hardened`, `protected_extra_globs`, `oracle_ignored_globs` and `scratch_root` keys are therefore pinned too.

**(b) Can the unhardened behaviour be reached from the command line or the committed configuration? No.**
- The committed `config.json` has `"hardened": true`.
- The entry point calls `main(argv, strict=True)` (`:995`). That refuses a non-hardened configuration (`loop_state.py:217-218`) and requires the pin for `run`, `prepare`, `judge` and `abandon` (`:949-950`).
- The only routes are importing the module and calling `main` in-process (not the entry point), or editing `config.json`, which changes the hash and so trips the pin.
- `baseline` and `clear-stop` take no pin (`:909`). Neither moves `kept` (Minor N4).

**(c) Would the after-oracle walk stop on real build output? No, with the committed configuration.**
- Exempt paths are `target/**` and `**/target/**` (`oracle_ignored_globs`).
- `CARGO_TARGET_DIR` points outside the tree.
- The oracle environment sets `PYTHONDONTWRITEBYTECODE=1`, so no `__pycache__` is written.
- `target/model/` is written only by `make model`, which is not in `make verify`.
- Checked by a run in a scratch clone of the real repository at 680fbe9 with `CARGO_TARGET_DIR` outside the tree and `PYTHONDONTWRITEBYTECODE=1`. I ran every `make verify` line except `cargo deny`, which was left out to avoid network access; it writes only to the cargo home. All exited 0, as did `cargo test --manifest-path conformance/Cargo.toml --locked` and `conformance_done.py`. Afterwards `git status --porcelain --ignored --untracked-files=all` showed nothing.
- So the walk would not have stopped on any of it. If `oracle_env` ever lost `CARGO_TARGET_DIR`, `target/` is still exempt. A lost `PYTHONDONTWRITEBYTECODE` would not happen: it is set in code.

## 4. New problems introduced by the fixes

- **N1 Important: the integrity snapshot only covers prepare-to-judge** (`loop_runner.py:704`, `:764`, `:826-839`).
  - Judge compares before the oracle. Code under test runs after that comparison, and the next `prepare` records whatever it finds as the new baseline. So a runner input (`protected_paths.txt`, `worker_prompt.md`, the runner scripts) changed during an oracle run, or between iterations, is never compared with its state at loop start. E13 reproduced this for `protected_paths.txt`.
  - `config.json` itself is safe through the pin. Default deny still blocks edits to protected files even with an emptied list. The runner scripts are the inputs that matter.
  - Smallest fix: store the snapshot of the first `prepare` of the milestone in `run_state.json`; compare every `prepare` and `judge` against it, and compare once more at the end of `judge`, after the oracle. Better still, pin it as the config is pinned.
- **N2 Minor:** `loop_git.py:402`: the tamper walk's `os.walk` has no `onerror`, so a directory that cannot be listed is skipped silently. Use `onerror` that raises; the exception then becomes the tamper stop.
- **N3 Minor:** `loop_git.py:266`: the `#![` check applies to every changed file, including `progress.md` and `README.md`. A worker's note that quotes a crate attribute becomes a charged `source-check` failure. This fails closed, but it is a plausible false positive. Limit the check to `.rs` files and to files a `.rs` includes, or exempt `*.md`.
- **N4 Minor:** `loop_runner.py:909`: `baseline` takes no config pin. It runs a worker and the oracle but never moves `kept`.
- **N5 Minor:** `loop_state.py:363-365`: the lock is skipped when the milestone folder does not exist. A missing folder makes the checklist load fail anyway.
- **None found:** no exit 0 on error, no swallowed exception on a decision path, no lost charged iteration (`clear-stop` and `--reset-stops` change no counter that charges), no budget reset through a state-file change (a missing `run_state.json` next to `results.tsv` is refused). Two things are close to the "default turns a check off" pattern, and both are acceptable: in-process defaults of `hardened` and of the pin, which the entry point and the committed configuration override; and `_integrity_changes(None)` returning nothing only when not hardened.
- **The rename into place** (`loop_git.py:186-191`) is benign. A directory planted after the existence check is either an empty directory, which the rename replaces, or anything else, which makes the rename fail and becomes a stop. The random temporary sibling stays visible in the parent folder to a same-user process; that is stated-limit territory.
- **The source check** catches the spellings the brief named; the tests cover them. Routes it does not see are deliberate obfuscation by a same-user worker, which the contract rightly calls stated-limit territory.

## 5. The Question 8 properties now under test

Each property below has a test that fails when the property is removed. I mutated four myself; for the symlink and submodule check the implementer's report also records the same mutation.

| Property | Test | Mutation result |
|---|---|---|
| Done-unit regression | `DoneUnitsRegressionTests` | judge re-runs only the current unit: 2 failures |
| Global config | `GitEnvironmentTests` | `GIT_CONFIG_GLOBAL` removed: 1 failure, 1 error |
| Symlink and submodule modes | `test_symlink_and_submodule_changes_are_violations` | `SPECIAL_MODES` empty: 3 failures |
| Sticky stop in `run` | `StickySecurityStopTests` | `run`'s refusal removed: 2 failures |
| Same failure with a varying path | `test_same_failure_with_a_varying_scratch_path_stops_after_three` | not mutated |
| Integrity | `IntegrityTests` | not mutated |
| Unique clone | `UniqueCloneTests` | not mutated |
| `extern crate std` and crate attributes | `SourceCheckTests`, crate-root test | not mutated |
| `tampered()` with a rewritten `.git` | `test_rewritten_scratch_git_does_not_hide_a_change` | not mutated |

The one property not covered is the N1 loop-start anchoring, which does not exist yet.

## Controller rules for the first loop run

1. Run `check-config` once when the loop starts and record the printed config hash and `git rev-parse HEAD`. Pass that recorded hash to every `run`, `prepare`, `judge` and `abandon`. Never recompute it from `check-config` mid-loop: that makes the pin worthless.
2. Until N1 is fixed in code, before every `prepare` check that the controlling checkout's `git status --porcelain --untracked-files=no` is empty outside `stages/02_build/loop/`, and that HEAD and `shasum -a 256 scripts/loop_*.py scripts/conformance_done.py scripts/check_protected.py stages/02_build/loop/protected_paths.txt stages/02_build/loop/worker_prompt.md` equal the values recorded at loop start. Stop on any difference.
3. Start the worker subagent with the prompt file `prepare` wrote. Never use the Agent tool's worktree isolation. Wait for the subagent to finish, or stop it, before `judge` or `abandon`.
4. A security stop goes to the owner. Only the owner's decision leads to `clear-stop --reason`.
5. Before the first real iteration, do one dry `prepare` and `judge` on the milestone baseline commit with the real configuration, to confirm the tamper walk and the source check pass on untouched code.

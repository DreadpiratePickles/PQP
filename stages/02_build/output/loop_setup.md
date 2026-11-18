# Loop setup record

State of the build-down loop's machinery on 2026-11-18. Nothing here has driven a real worker yet.

## What exists

- Runner: `scripts/loop_runner.py`, `scripts/loop_git.py`, `scripts/loop_state.py` (subcommands `check-config`, `run`, `status`, `baseline`), 44 tests in `scripts/tests/test_loop_runner.py` using real temporary repositories with a fake worker and a fake oracle.
- Checklist generator: `scripts/gen_checklist.py` (units from the specification's state tables and section 13).
- Configuration: `stages/02_build/loop/config.json`, `protected_paths.txt`, `worker_prompt.md`, `worker_settings.json`. The contract is the `## Loop` section of `stages/02_build/CONTEXT.md`.
- `python3.11 scripts/loop_runner.py check-config` exits 3 on purpose: `trusted_baseline_commit` and `trusted_manifest_sha256` are empty until the first milestone's oracle has been reviewed.

## Reviews so far

Standard-tier reviews only: one adversarial review and two scoped re-reviews of the runner, one review and one re-review of the rest. They found and the implementers fixed: a worker in a linked worktree could move the kept branch and plant hooks; new files in test folders would have run inside the oracle; configuration in the worker's clone could execute inside the runner's own git commands (a smudge filter and a URL rewrite were both reproduced); leftover child processes; a unit passing with zero tests run. A deep-tier review of the runner is a gate before the first loop run.

## Plan Task 2 Step 8: the budget flag is NOT proven

Tried once on 2026-11-18 from a scratch folder:

`claude -p "Reply with the single word OK." --model sonnet --max-budget-usd 0.01`

Result: exit 1 after 1.2 s, output `Failed to authenticate: OAuth session expired and could not be refreshed`. The command line could not start a headless session from this shell, so whether `--max-budget-usd` stops a session under the owner's plan is unknown. Until it is shown, the iteration count and the two time limits are the whole budget, as the contract says.

## Before the first loop run

1. The owner signs the `claude` command line in again (an interactive `claude`, then its login command); then repeat the Step 8 check and record the result here.
2. Decide how a headless worker session should treat the machine-wide instructions and hooks: the global instruction file tells every session to read the methodology and to log to the wiki, and a Stop hook blocks a session from ending until the wiki log has changed. A loop worker should do neither. Candidates: the command line's minimal mode, or a settings file for workers that disables those hooks. Not tested.
3. Check that `worker_settings.json`'s deny rules are honoured by the command line (edit of a protected file refused, `git push` refused).
4. Deep-tier review of the runner's protection, with the stated limits in mind: worker and runner are the same operating-system user, so a worker that writes into the controlling checkout by absolute path, poisons the oracle's build cache, or alters the scratch tree's git files from inside the oracle run is not prevented. An operating-system sandbox for the worker and the oracle would close that; none is built.
5. Fill `trusted_baseline_commit` and `trusted_manifest_sha256` in `config.json` after the first milestone's oracle review (plan milestone procedure, Step C).

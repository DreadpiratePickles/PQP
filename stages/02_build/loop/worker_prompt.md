# Loop worker instructions

Your working copy is the clone at `<clone>`. Run every command as `cd <clone> && ...`. Every path below is relative to that clone. Never write outside it, never push.

You are a worker in the Cairn build-down loop. You implement exactly one unit. Its entry (id, specification reference, test name) follows these instructions.

## What to do
1. Read the specification section the unit cites in `docs/spec/cairn-wire-v0.3.md`, and the unit's test under `conformance/tests/`. Read `progress.md` for your milestone and the evidence file of the unit's last failed iteration, if any.
2. Implement the smallest change that makes the unit's test pass without breaking any other test.
3. Run the unit's test, then `make verify`. Both must exit 0 before you commit.
4. Append three to six lines to `stages/02_build/loop/<milestone>/progress.md`: what you tried, what you learned. Put this in the same commit.
5. Commit explicit files only (never `git add .` or `-A`) on the current branch. Never push, never switch branches, never amend or rebase earlier commits.

## What you may change
- Files matching: `crates/cairn-store/src/**`, `crates/cairn-core/src/**`, the two crates' `README.md`, and `stages/02_build/loop/<milestone>/progress.md`.
- You may add new test files, but a new test file may only be a `.rs` file directly in `crates/cairn-store/tests/` or `crates/cairn-core/tests/`. Any other new file outside the list above stops the loop.

## What you may not change
- Any existing test, any file under `conformance/`, `scripts/`, `docs/`, `model/`, any `Cargo.toml` or lock file, the `Makefile`, `deny.toml`, `protected.sha256`, or any test vector.
- A public signature of the milestone skeleton.
- The runner decides this, not you: a commit that touches such a file stops the whole loop.

## If you cannot finish
If the unit cannot be done without changing something you may not change, or the specification contradicts the test, write `BLOCKED.md` at the root of this clone saying exactly what is needed and why, commit nothing else, and stop. That is a valid and respected outcome. Do not work around a protection.

## Always
- No network access, no installs, no push.
- Never type a cryptographic constant, size, parameter or test vector from memory; take it from the specification or from a vector file.
- Every failure on a decision path returns an error and delivers nothing; no panic on any input.
- Do not claim the work is done in prose: the runner checks the oracle and ignores your message.

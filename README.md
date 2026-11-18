# Cairn

A plan and early workspace for a quantum-safe messaging core for LoRa mesh networks, so that two people who paired in person can exchange messages whose content stays secret from someone recording traffic today.

## What has not run

- No protocol code exists. The only crate is an empty `cairn-airtime` placeholder.
- Nothing has been on a radio.
- Nothing has been audited, by anyone.
- "Cairn" is a working name.

Do not rely on this for security. See `docs/roadmap.md` for the plan and `reports/Quantum safe LoRa messaging.md` for the design draft.

## Gate

`make verify` runs formatting, clippy, tests, the bare-metal build, and the licence and advisory check.

## Protected files

`protected.sha256` (in `shasum -a 256` format) lists the frozen specification, the threat model, `model/expected.json` and every test-vector data file under `crates/cairn-primitives/tests/vectors/`. `make verify` runs `scripts/check_protected.py`, which fails on a changed or missing listed file and on a vector data file that is not listed. Changing a listed file means changing `protected.sha256` in the same commit; a reviewer looks for exactly that pair. The manifest is a convention a worker could also edit, so it is a tripwire for a reviewer and not yet a lock; stronger protection (branch protection or file permissions) is a Phase 1 prerequisite (`docs/phase1-prerequisites.md`).

## Licence

Apache-2.0 OR MIT, at your option. See `LICENSE-APACHE` and `LICENSE-MIT`.

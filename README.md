# Cairn

A plan, a frozen wire specification, a symbolic model and four small building-block crates for a quantum-safe messaging core for LoRa mesh networks, so that two people who paired in person can exchange messages whose content stays secret from someone recording traffic today.

## What exists

- The wire specification `docs/spec/cairn-wire-v0.3.md`, frozen at revision 5 (section 8, the state store, is provisional), and the threat model in `stages/00_design/output/threat_model.md`.
- A ProVerif model of pairing, the message layer and healing in `model/`; what its results do and do not show is bounded in `model/README.md`.
- Five crates: `cairn-airtime` (Semtech airtime formula), `cairn-sim` (seeded lossy-channel simulator, host only), `cairn-chunk` (erasure-coded chunking), `cairn-primitives` (fail-closed wrappers over vetted libraries, with known-answer tests) and `cairn-store` (the §8 state store: wrapping-key ratchet, commit order and boot). All but `cairn-sim` build for bare metal.
- The specification lint, a hash manifest of frozen files, and the gate below.
- Phase 0 is complete and has had a final whole-branch review (`stages/03_verify/output/phase0_final_review.md`); `docs/status.md` says where things stand.

## What has not run

- No pairing, message layer or healing code exists. The state store is implemented and tested; it has not been reviewed, and it has not been on a device.
- Nothing has been on a radio.
- Nothing has been audited, by anyone.
- The model's results are bounds on a symbolic model under perfect cryptography, not a proof of the system; see `model/README.md`.
- "Cairn" is a working name.

Do not rely on this for security. See `docs/roadmap.md` for the plan and `reports/Quantum safe LoRa messaging.md` for the design draft.

## Gate

`make verify` runs formatting, clippy, the workspace tests, the FrodoKEM feature test, the bare-metal build of every crate but the simulator, the licence, advisory, ban and source check over all features, the Python tests (failing if there are none), the specification lint and the frozen-file hash check. `make model` runs ProVerif separately (about 17 minutes) and is not part of `make verify`.

## Protected files

`protected.sha256` (in `shasum -a 256` format) lists the frozen specification, the threat model, `model/expected.json` and every test-vector data file under `crates/cairn-primitives/tests/vectors/`. `make verify` runs `scripts/check_protected.py`, which fails on a changed or missing listed file and on a vector data file that is not listed. Changing a listed file means changing `protected.sha256` in the same commit; a reviewer looks for exactly that pair. The manifest is a convention a worker could also edit, so it is a tripwire for a reviewer and not yet a lock; stronger protection (branch protection or file permissions) is a Phase 1 prerequisite (`docs/phase1-prerequisites.md`).

## Pushing

A push is `make push-check && git push ...`. The secret scan's own exit status decides: never pipe `make push-check` (or `gitleaks`) through another command, because a pipe hides the scan's status. A finding that was read and judged not to be a secret is listed by fingerprint, with the reason above it, in `.gitleaksignore`; the allowlist in `.gitleaks.toml` covers only the JSON test vectors directly in `crates/cairn-primitives/tests/vectors/`.

## Licence

Apache-2.0 OR MIT, at your option. See `LICENSE-APACHE` and `LICENSE-MIT`.

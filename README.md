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

## Licence

Apache-2.0 OR MIT, at your option. See `LICENSE-APACHE` and `LICENSE-MIT`.

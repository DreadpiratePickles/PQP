# Cairn

Working name for a quantum-safe messaging core for LoRa mesh networks. Rust, `no_std`, no radio code yet. The design is `reports/Quantum safe LoRa messaging.md`; requirements R1 to R12 and decisions are in `docs/roadmap.md`. The workspace follows the security-tool method (one stage, one job); see `CONTEXT.md`.

## Global Constraints

- Toolchain pinned to Rust 1.99.1; every crate except `cairn-sim` is `#![no_std]` and builds for `riscv32imac-unknown-none-elf` (R11).
- `#![forbid(unsafe_code)]` in every crate. The vendored FrodoKEM crate is included: the configuration Cairn builds (`frodo1344shake`, no AES and no OpenSSL) carries `forbid(unsafe_code)`. Those other features still contain `unsafe` and must not be enabled (decision of 2026-11-20 in `stages/00_design/output/decisions.md`).
- Licence of this repository: Apache-2.0 OR MIT. Allowed dependency licences: MIT, Apache-2.0, BSD-3-Clause. Any other licence fails the gate (R12). Do not copy code from Signal's repositories (AGPL-3.0).
- One line of justification per dependency in the owning crate's `README.md`.
- Every failure on a decision path returns an error and delivers nothing: no panic on any input, no partial output (R9).
- Never type a cryptographic size, parameter or test vector from memory. Copy it from the cited primary source and record the source URL and SHA-256 beside it.
- Vector files under any `tests/vectors/` directory, the frozen specification and existing tests are protected: a worker may add tests and may not edit or delete these. A needed change stops the task as "Blocked: needs a human".
- Interpreter is `python3.11`, never `python`.
- No radio transmission and no network access from tests. The owner instructed on 2026-11-17 that work is pushed to the private GitHub repository `PQP` (remote `origin`): feature branches may be pushed once the secret scan passes. Merging to `main`, making the repository public, publishing, releases, spending and any security claim remain the owner's decisions. Installs need the owner's approval (he pre-approved those needed to finish Phase 0 on 2026-11-17; see `stages/00_design/output/decisions.md`).
- Commit explicit files only; never `git add .`.
- Model tier is set explicitly on every agent: standard tier for Tasks 1 and 4 to 7; deep tier for Tasks 2 and 3 and for every review.

## Navigation

| To do | Go to |
|---|---|
| Stage routing and table | `CONTEXT.md` |
| Stage contracts | `stages/NN_name/CONTEXT.md` |
| Requirements and decisions | `docs/roadmap.md` |
| Design draft | `reports/Quantum safe LoRa messaging.md` |
| Specification (frozen at Phase 0 end) | `docs/spec/` |
| Code | `crates/` |
| Gate | `make verify` |

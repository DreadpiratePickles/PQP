# Cairn

Working name for a quantum-safe messaging core for LoRa mesh networks. Rust, `no_std`, no radio code yet. The design is `reports/Quantum safe LoRa messaging.md`; requirements R1 to R12 and decisions are in `docs/roadmap.md`. The workspace follows the security-tool method (one stage, one job); see `CONTEXT.md`.

## Global Constraints

- Toolchain pinned to Rust 1.99.1; every crate except `cairn-sim` is `#![no_std]` and builds for `riscv32imac-unknown-none-elf` (R11).
- `#![forbid(unsafe_code)]` in every crate. The vendored FrodoKEM crate is included: the configuration Cairn builds (`frodo1344shake`, no AES and no OpenSSL) carries `forbid(unsafe_code)`. Those other features still contain `unsafe` and must not be enabled (decision of 2026-11-20 in `stages/00_design/output/decisions.md`). Exceptions outside the workspace: the host-only conformance test `conformance/tests/m2_heap_scan.rs` holds an `unsafe` global allocator, which inspects a block before it is freed and never after (controller's ruling of 2026-11-21, reversible by the owner); the host-only package `conformance-pairing/` holds one test file with a verbatim copy of that allocator, to scan the pairing machines (ruling of 2026-11-26 in `stages/00_design/output/decisions.md`, reversible by the owner).
- Licence of this repository: Apache-2.0 OR MIT. Allowed dependency licences: MIT, Apache-2.0, BSD-3-Clause. Any other licence fails the gate (R12). Do not copy code from Signal's repositories (AGPL-3.0).
- One line of justification per dependency in the owning crate's `README.md`.
- Every failure on a decision path returns an error and delivers nothing: no panic on any input, no partial output (R9).
- Never type a cryptographic size, parameter or test vector from memory. Copy it from the cited primary source and record the source URL and SHA-256 beside it.
- Vector files under any `tests/vectors/` directory and the frozen specification are owner-only: no agent edits or deletes them, and a needed change stops the task as "Blocked: needs a human". Existing tests, protected test files included, may be retired or adjusted only when a named replacement test exists or a recorded ruling changes the expected behaviour. Every such change is listed with a one-line reason in the pull request, and the slice review sees the diff. No change may weaken a safety assertion: no counter, entry or key reuse, nothing delivered twice, commit before release, R9 deliver-nothing. Owner's standing grant of 2026-11-22, recorded in `stages/00_design/output/decisions.md`.
- Interpreter is `python3.11`, never `python`.
- No radio transmission and no network access from tests. The owner instructed on 2026-11-17 that work is pushed to the private GitHub repository `PQP` (remote `origin`): feature branches may be pushed once the secret scan passes. The repository was made public on the owner's instruction of 2026-11-21. The same day he gave a standing grant: push every work branch as soon as it has commits, merge verified work, and merge the working pull request into `main` at checkpoints when the gate is green and the status pages are true (`docs/sessions/2026-11-21-maintainer-takeover.md`). Force pushes, releases, publishing crates, spending and any security claim remain the owner's decisions. Development tools the gate or the model targets need may be installed without asking, and each install is recorded in the session log (owner's standing permission of 2026-11-21; see `stages/00_design/output/decisions.md`). A new crate in the dependency tree is still a dependency decision.
- Commit explicit files only; never `git add .`.
- Model tier is set explicitly on every agent, by the reasoning the task needs: deep tier for oracles, reviews, plans and security-sensitive implementation; standard tier for mechanical work (gate runs, checklists, hash comparisons, documentation edits). At most six agents at once.
- Rulings on points the frozen specification leaves open are in `stages/00_design/output/revision7_rulings.md`; code and tests follow them.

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
| Resume after a pause (owner says "resume") | docs/RESUME.md, then the latest status block |

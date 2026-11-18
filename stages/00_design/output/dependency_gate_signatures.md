# Dependency gate: signature verification and SHA-3 crates (decision D5, plan Task 6 Step 1)

Date: 2026-11-18. Toolchain: rustc 1.99.1, cargo-deny 0.21.0. Versions, licences and dates were read from the crates.io API
(`https://crates.io/api/v1/crates/<name>`, fetched 2026-11-18), not from memory. Raw JSON and logs are in the controller's scratch
folder, not committed.

## Gate lines

Each candidate was built in its own throwaway crate (`#![no_std]`, own `[workspace]`, copy of the root `rust-toolchain.toml`) with
`default-features = false`:

- Build: `cargo build --lib --target riscv32imac-unknown-none-elf`
- Licences, advisories, sources, bans: `cargo deny --manifest-path Cargo.toml --config <root deny.toml> check licenses advisories bans sources`
  (root `deny.toml` as of this task: the three allowed licences, the `unicode-ident` exception and the one `libloading` exception of decision D4)
- Known answers from primary sources: a throwaway test crate (`std`, not a shipped target) read the raw primary-source files; the same
  vectors become `tests/phase1_kat.rs` in Step 3.

## Table

| Candidate | Version (newest release) | Licence | Published | Features used | Newest is pre-release? | Bare-metal build (exit) | `cargo deny` (exit) | Known answers | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| `ed25519-dalek` | 3.0.0 (stable; 3.0.0-rc.1 was 2026-06-18) | BSD-3-Clause | 2026-07-06 | `default-features = false`, `zeroize`; uses `curve25519-dalek` 5.0.0 and `sha2` 0.11 already in the tree | No | 0 | 0 (advisories, bans, licences, sources ok) | Wycheproof `ed25519_test.json` (210 cases) with `verify_strict`: all valid cases accepted (117), all 64 invalid cases rejected (the truncated, compressed and garbage-suffixed signatures never reach the verifier in this harness, which wants a 64-byte array); of the 29 "acceptable" cases, 8 small-order-public-key cases rejected, 21 mixed-order-public-key cases accepted. RFC 8032 section 7.1 comes in Step 3. | PASS |
| `ml-dsa` (RustCrypto) | 0.1.2 (stable; 0.1.0 was 2026-05-17, 0.1.2 is 2026-10-31) | Apache-2.0 OR MIT | 2026-10-31 | `default-features = false`, `zeroize` (no `alloc`, no `getrandom`, no `pkcs8`) | No | 0 | 0 | NIST ACVP `ML-DSA-sigVer-FIPS204`, ML-DSA-65: 30 internal-interface cases (6 valid) and 15 external pure cases (3 valid under a non-empty context) all as expected; Wycheproof `mldsa_65_verify_test.json`: 210 cases (79 valid, 131 invalid) all as expected with the empty context. | PASS |
| `sha3` (RustCrypto) | 0.12.0 (stable; 0.10.9 is a 2026-04-19 backport) | MIT OR Apache-2.0 | 2026-05-15 | `default-features = false` (no `alloc`, no `oid`) | No | 0 | 0 | NIST ACVP `SHA3-256-2.0` AFT: 151 byte-aligned messages equal the expected digest. | PASS |
| `libcrux-sha3` | 0.0.11 (stable; 0.0.11-pre.1 the day before) | Apache-2.0 | 2026-10-07 | `default-features = false`; public `libcrux_sha3::sha256(&[u8])` (one-shot only; a list of parts must be concatenated first) | No | 0 | **1: advisories FAILED** | not run (gate line failed) | FAIL, not chosen |

## What decides

- `sha3` 0.12.0, `ed25519-dalek` 3.0.0 and `ml-dsa` 0.1.2 each pass every gate line and are normal releases; they are adopted.
- `libcrux-sha3` is preferred by the brief only if it passes. It does not: `RUSTSEC-2026-0173` ("`proc-macro-error2` is unmaintained", no safe
  upgrade) is reported against the tree `libcrux-sha3 -> libcrux-intrinsics -> core-models -> hax-lib -> hax-lib-macros -> proc-macro-error2`.
  It also offers no streaming SHA3-256, which the `parts: &[&[u8]]` interface wants.

## Finding that blocks the rest of Task 6 (needs a decision, not a substitute)

`libcrux-ml-kem` =0.0.11 (the incremental ML-KEM library of the specification and of the spike) has the same dependency chain: its tree
contains `libcrux-sha3` and `libcrux-intrinsics`, so `cargo deny check advisories` reports `RUSTSEC-2026-0173` there too. The incremental ML-KEM
spike ran only the licences, bans and sources lines (RESULT.md check 1b), never advisories. The workspace's `make verify` runs
`cargo deny --locked --all-features check licenses advisories bans sources`, so adding `libcrux-ml-kem` to `cairn-primitives` makes the gate
fail until `deny.toml` carries an advisory exception, which the task brief says not to add without asking. `proc-macro-error2` is a
procedural-macro helper (build time only; the advisory is "unmaintained", not a vulnerability), reached through `hax-lib-macros`.

**Resolved 2026-11-18** by the controlling session on the owner's behalf: option (a), an `ignore` of `RUSTSEC-2026-0173` by ID in `deny.toml` (commit "build(deny): scoped ignore ..."); `cargo deny --all-features check licenses advisories bans sources` exits 0 with it and exits 1 without it. The spike never ran the advisories check. The options were: (a) an `ignore` entry for `RUSTSEC-2026-0173` in `deny.toml`, with the reason and the chain, like the
`unicode-ident` and `libloading` entries; (b) wait for a libcrux release that drops the dependency (none exists: 0.0.11 is the newest); (c) another
incremental ML-KEM library (none with vectors was found by the spike).

## `rand` in the bare-metal graph

`rand` 0.10.4 is linked into the shipped bare-metal graph of `cairn-primitives`: `libcrux-ml-kem` enables the default feature of `libcrux-traits`, which depends on `rand` (and `libcrux-sha3` reaches it the same way). `getrandom` is not in that graph, so no operating-system random source is linked. Command: `cargo tree -e normal --target riscv32imac-unknown-none-elf -p cairn-primitives --locked -i rand` (shows `rand v0.10.4` under `libcrux-traits`), and `cargo tree -e normal --target riscv32imac-unknown-none-elf -p cairn-primitives --locked | grep -c getrandom` prints 0 (run 2026-11-18, fix round 1 of Task 6).

## Not checked

- Execution on the target (compile only for `riscv32imac-unknown-none-elf`); constant-time behaviour and side channels of every candidate.
- The combined dependency graph of all adopted crates together with `libcrux-ml-kem` and the vendored FrodoKEM crate (each candidate was checked alone;
  the real `cairn-primitives` build and `cargo deny` run come with the implementation).
- RFC 8032 section 7.1 vectors: since passed (`tests/phase1_kat.rs`, `ed25519_rfc8032_vectors`, 5 of 5, run through the real wrapper); ML-DSA `preHash` interface cases (the node uses the pure interface with the empty context, section 5).
- That ACVP has no valid ML-DSA-65 case with an empty context in the external pure group (only tcId 39, expected invalid): the valid empty-context
  cases for the committed test therefore come from Wycheproof, in addition to the ACVP cases (a deviation from "prefer ACVP sigVer", recorded in the task report).

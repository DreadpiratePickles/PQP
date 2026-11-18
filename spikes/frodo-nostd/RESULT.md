# Spike result: FrodoKEM-1344-SHAKE under `no_std`

Date: 2026-11-17. Toolchain: rustc/cargo 1.99.1 (root `rust-toolchain.toml` copied here). Target: `riscv32imac-unknown-none-elf`. All crates.io facts below come from the crates.io API (`https://crates.io/api/v1/crates/...`) and GitHub API fetched on 2026-11-17; raw JSON is in `evidence/`. Nothing in the repository outside `spikes/frodo-nostd/` was touched. This document gives evidence only; it does not choose among options 1 to 3.

## Answer

Yes, FrodoKEM-1344-SHAKE can run under `no_std` + `alloc` today, three ways, and all three produced the committed known-answer result on the host. (a) `crypto-pq` 1.0.1 builds `no_std` for riscv as published (`default-features = false`, features `frodokem` + `hazmat`), zero dependencies, pure Rust, licence passes `deny.toml`; cost: it is two months old, 52 downloads, no audit, and on bare metal its OS-entropy calls fail by design so the caller must use its `hazmat` (caller-supplied randomness) API. (b) `oqs-native-frodokem` 0.16.0 (MIT, pure Rust port of liboqs, caller-supplied RNG trait) builds as published; cost: published 7 days ago, 15 downloads. (c) A patched copy of `frodo-kem-rs` 0.9.2 (the crate Cairn uses today) builds `no_std` + `alloc` for riscv with a 5-file change (+82/-142 lines, mostly one rewrite of two `std`-only lookup tables). The unpatched `frodo-kem-rs` 0.9.2 does not build. The upstream sibling `frodo-kem` 0.1.0 (RustCrypto) builds with a 2-line manifest patch but is affected by a published decapsulation-oracle advisory (fixed only in `frodo-kem-rs` 0.9.2); it should not be used as is. Host heap peaks are about 65 to 153 KB per operation, so the matrix A is never materialised. Not measured: speed on target, constant-time behaviour, behaviour on an actual RISC-V or ESP32-S3 core.

## 1. Why `frodo-kem-rs` 0.9.2 needs std

Reproduction (throwaway crate `repro/`, own `[workspace]`, `#![no_std]` lib depending on `frodo-kem-rs =0.9.2`, `default-features = false`, `features = ["frodo1344shake"]`):

```
cd spikes/frodo-nostd/repro && cargo build --target riscv32imac-unknown-none-elf     # exit 101
error[E0463]: can't find crate for `std`
   --> thiserror-2.0.21/src/lib.rs:277:1   |  277 | extern crate std;
   --> thiserror-2.0.21/src/lib.rs:279:1   |  279 | extern crate std as core;
error: could not compile `thiserror` (lib) due to 2 previous errors
```

Causes, from reading `~/.cargo/registry/src/*/frodo-kem-rs-0.9.2/`:

1. `Cargo.toml` declares `thiserror = "2.0"` with default features (thiserror's default is `std`). A dependent cannot turn a transitive dependency's default features off, so the published crate cannot build without std. This is the failure above.
2. The crate itself has no `#![no_std]` (`src/lib.rs` has none), so even with thiserror fixed it would still link against std.
3. Counting `std::` path uses in non-test code (49 total, in `lib.rs` 23, `hazmat/models.rs` 21, `hazmat/traits.rs` 5):
   - Pure re-exports with identical `core` paths (`marker::PhantomData` 2, `fmt::*` 19, `str::FromStr` 1, `mem::take` 2, `slice::from_raw_parts_mut` 9, `cmp::min` 2): trivially replaceable.
   - `ptr::null_mut` 6: only inside the optional `openssl-*` feature code (FFI to libcrypto); not compiled with our features.
   - `sync::LazyLock` 4 + `collections::HashMap` 4: genuinely std-only; used by `impl Display for Algorithm` and `impl FromStr for Algorithm` (`lib.rs` around lines 550 to 680) to map algorithm to name.
   - Not present: no OS randomness (RNG is a generic `rand_core::CryptoRng` argument), no threads, no `std::io`, no `std::error::Error` impl beyond what thiserror generates.
   - Also implicit std prelude items: `Vec`, `vec!`, `Box`, `String`, `format!` (about 60 sites). These need `alloc`, not std. Everything on the hot path is `Vec<u16>`/`Vec<u8>`; there are no big fixed stack arrays.
4. Dependencies (all compile for riscv, as shown by the build getting past them): `ctutils`, `hybrid-array`, `kem`, `rand_core` 0.10, `serdect`, `shake`, `zeroize`; optional `aes`, `hex`, `serde`, `openssl-sys`. Only `thiserror` blocks.
5. The crate contains `unsafe` (u16 buffer to u8 reinterpretation via `from_raw_parts_mut`, 12 sites outside tests; the openssl FFI). Cairn's own crates forbid unsafe; dependencies are not covered by that rule, but it is a fact for the reviewer.

## 2. Other releases and successors

crates.io searches: `q=frodo` (33 results) and `q=frodokem` (17 results); candidates examined, plus `safe-frodo` (does not exist: `crate safe-frodo does not exist`) and `frodo-kem` (exists, RustCrypto/KEMs).

| Crate | Version, published | Licence | Downloads (total) | no_std | Pure Rust / FFI | deny.toml licences | Built for riscv, default features off |
|---|---|---|---|---|---|---|---|
| `frodo-kem-rs` | 0.9.2, 2026-11-05 (15 releases since 2024-10-29) | Apache-2.0 OR MIT | 12,574 | No (see item 1) | Pure Rust (optional openssl FFI feature) | ok | FAIL (thiserror std) |
| `frodo-kem` (RustCrypto/KEMs) | 0.1.0, 2026-04-28 | Apache-2.0 OR MIT | 3,426 | Source is `#![no_std]` + alloc (changelog: "Preliminary `no_std` support", PR #238) but manifest keeps `subtle` and `thiserror` default features | Pure Rust | ok | FAIL as published (`subtle` 2.6.1 `extern crate std`); OK with 2-line manifest patch (`evidence/frodo-kem-0.1.0-manifest.diff`) |
| `crypto-pq` | 1.0.1, 2026-10-26 (1.0.0 on 2026-10-23; repo created 2026-09-06) | Apache-2.0 OR MIT | 52 | Yes, `#![no_std]` + alloc, zero dependencies | Pure Rust; `deny(unsafe_code)` with `allow` in `ct.rs`, `rng.rs`, `cpu/x86_64.rs`, ARM code | ok | OK as published |
| `oqs-native-frodokem` | 0.16.0, 2026-11-10 (only release) | MIT | 15 | Yes (`std` is a default feature; off it is core + alloc) | Pure Rust port of liboqs reference code; `unsafe_code = "deny"` | ok | OK as published |
| `frodo-kem-rs` patched copy (this spike) | 0.9.2 + patch | Apache-2.0 OR MIT | n/a | Yes after patch | Pure Rust | ok | OK (item 3) |
| `pqcrypto-frodo` | 0.4.11, 2022-04-14 | MIT OR Apache-2.0 | 32,694 | `std` default feature; with it off the build still fails | C (PQClean) via `cc` | ok for the Rust crate; vendored C licences not checked | FAIL: `getrandom` 0.3.4 "target is not supported" (stopped after one attempt, since a C toolchain for riscv would also be needed) |
| `oqs` / `oqs-sys` | 0.11.0, 2025-05-01 | MIT OR Apache-2.0 | 228,262 | `std` default; needs liboqs (C, cmake) | C FFI | ok for the Rust crate; liboqs not checked | NOT BUILT (needs cmake and a riscv C toolchain; no system packages installed) |
| `safe-oqs` 0.10.0 (2024-07-02), `tectonic-oqs` 0.11.2, `fcrypt-oqs` 0.11.2 | various | MIT/Apache | 6,568 / 1,188 / 47 | liboqs bindings | C FFI | not checked | NOT BUILT |
| `tectonic-bedrock` | 0.8.0, 2026-11-13 | MIT OR Apache-2.0 | 1,728 | its `frodo` feature is `dep:frodo-kem-rs` | wraps frodo-kem-rs | n/a | NOT BUILT (inherits item 1) |
| other search hits (`chalamet_pir*`, `pqc-binary-format`, `multi-key`, `qnsi`, non-crypto name matches) | n/a | n/a | n/a | not FrodoKEM implementations in the listing; not opened | n/a | n/a | not examined |

Licence check commands, run per candidate in its spike directory (spike crate given its own `license` field so it does not count as unlicensed):
`cargo deny --exclude-dev --config ../../../deny.toml check licenses` gave `licenses ok`, exit 0, for `cand_patched`, `cand_crypto-pq`, `cand_oqs-native`, `cand_frodo-kem`. Transitive licences for the patched copy via `cargo metadata`: all `MIT`/`Apache-2.0` combinations, plus `unicode-ident` (`Unicode-3.0`, already covered by the scoped exception in `deny.toml`; reached through proc macros `thiserror-impl`, `syn`, `quote`, `proc-macro2`).

Builds (each `cd spikes/frodo-nostd/<dir> && cargo build --target riscv32imac-unknown-none-elf`, a `#![no_std] + #![forbid(unsafe_code)]` lib calling the real FrodoKEM-1344-SHAKE decapsulate):
- `cand_crypto-pq` (crypto-pq =1.0.1, features `frodokem`,`hazmat`): `Finished`, exit 0.
- `cand_oqs-native` (=0.16.0 x3 crates): `Finished`, exit 0.
- `cand_patched` (path dep on `frodo-kem-rs-patched`): `Finished`, exit 0, also with `--release`.
- `cand_frodo-kem` with the patched manifest: `Finished`, exit 0.
- Unpatched `frodo-kem-rs`, unpatched `frodo-kem`: exit 101 (errors above).

Known-answer test on the host for each working candidate (`cargo test --release --test kat_and_heap -- --nocapture --test-threads=1`, in each `cand_*` dir; all read `../../../crates/cairn-primitives/tests/vectors/frodokem1344_shake_kat.json` by relative path, never copied or edited; the file holds one case, `count = 0`):
- Sizes asserted against the values in the existing test (`tests/frodo_kat.rs`, from Table A.5 of the FrodoKEM proposal): pk 21,520, sk 43,088, ct 21,696, ss 32, for the patched copy, `crypto-pq` (pk/ct/ss; sk length 43,088 read from the KAT) and `oqs-native-frodokem`.
- Decapsulating the KAT ciphertext with the KAT secret key reproduces the KAT shared secret: PASS for `frodo-kem-rs` patched, `crypto-pq`, `oqs-native-frodokem`, patched `frodo-kem` (the last without heap test).
- Public key derived from the KAT secret key equals the KAT public key: PASS for patched `frodo-kem-rs`, patched `frodo-kem`, `crypto-pq`. (`oqs-native-frodokem` has no such API; not checked there.)
- Implicit rejection (one flipped ciphertext byte gives a different secret, no error) and wrong-length ciphertext returns an error: PASS in all four.
- Round trip of keygen from a seed, encapsulate, decapsulate: PASS for patched `frodo-kem-rs`, `crypto-pq`, `oqs-native-frodokem`.
- Only one of the 100 upstream KAT records is committed, so this is a one-record check, same as the existing Cairn test.

Candidate-specific notes:
- `crypto-pq`: randomness comes only from the OS (`getrandom`, `getentropy`, ...). On bare metal "every operation that draws randomness fails with `Error::RngFailure`" (crate docs). The `hazmat` feature gives `generate_kem_key_pair(alg, seed)` (seed 112 bytes: s 32 || seedSE 64 || z 16, from `src/frodokem.rs` `seed_size()`) and `encapsulate(pk, randomness)` (96 bytes), the crate calls the feature "for test vectors only". `import_private_key` for FrodoKEM runs a pairwise test that itself needs OS randomness (`import_raw` -> `checked()` -> `consistent()` -> `encapsulate()`), so on bare metal a stored secret key cannot be re-imported; a key generated in the same session via `hazmat` works. Decapsulation needs no randomness. `import_private_key` also rejects secrets outside the sampling range and checks pkh (a stronger input check than the others).
- `oqs-native-frodokem`: takes a `&mut dyn RandomGenerating` argument (an own trait, from `oqs-native-domain`), so a hardware RNG can be plugged in without a feature switch. Names use non-Rust-standard casing (`OQSNativeFrodoKEM`). Decapsulate takes `(ciphertext, secret_key_bytes)` as raw bytes with exact length checks.
- `frodo-kem` 0.1.0: `decapsulate()` returns the recovered message mu' even for a rejected ciphertext (source: `src/hazmat/traits.rs` around line 350 to 420 builds `mu_prime` from `g2_in` unconditionally). GitHub advisory `GHSA-9p4m-92ff-mw8p` (published 2026-11-05, medium, repo `mikelodder7/frodoKem`): "`decapsulate()` returns the decryption of rejected ciphertexts, enabling secret-key recovery", affected `<= 0.1.0`, patched `0.9.2`. The `frodo-kem-rs` 0.9.2 changelog says an application that ignores the returned message (or uses only the shared secret) is not affected. Cairn's existing test already passes that message through `let (ss, _msg)`.

## 3. Port size: patched `frodo-kem-rs` 0.9.2

Local copy: `spikes/frodo-nostd/frodo-kem-rs-patched/` (licence files `LICENSE-APACHE`, `LICENSE-MIT` kept; the original `.cargo/config.toml` kept). Diff against the registry source: `evidence/frodo-kem-rs-0.9.2-nostd.diff` (made with `diff -ru`). Produced by script (kept in the session scratchpad, not in the repo) plus two hand fixes (`Box` import, `core::cmp::min`).

Size: 5 files, +82 / -142 lines:

| File | + / - | What changed |
|---|---|---|
| `Cargo.toml` | +1 | `thiserror` gets `default-features = false` |
| `src/lib.rs` | about +60 / -120 | `#![no_std]`; `extern crate alloc` (+ `#[cfg(test)] extern crate std`); `std::` to `core::` paths; the two `LazyLock<HashMap>` tables in `Display` and `FromStr for Algorithm` replaced by a local `Vec<(Algorithm, String)>` built per call and searched linearly |
| `src/hazmat/models.rs` | 40 lines | `std::` to `core::`; `alloc::{boxed::Box, vec, vec::Vec}` imports |
| `src/hazmat/traits.rs` | 12 lines | same, `alloc::{format, string::String, vec, vec::Vec}`, `std::cmp::min` to `core::cmp::min` |
| `src/kem.rs` | 2 lines | `alloc::vec` import |

No change to any algorithm code. The `serde`, `hex` and `openssl-*` features were not built or patched (the openssl FFI code still says `std::ptr`-style paths that were converted textually, but is not compiled and not checked). The crate's own test modules were not run (they need many dev-dependencies and `std`); only `#[cfg(test)]` support was kept compile-neutral. Time spent: well within the time box (one build-error round, two small fixes).

Commands and results:
```
cd spikes/frodo-nostd/cand_patched
cargo build --target riscv32imac-unknown-none-elf            # Finished, exit 0 (2 unused-import warnings)
cargo build --release --target riscv32imac-unknown-none-elf  # Finished, exit 0
cargo test --release --test kat_and_heap -- --nocapture --test-threads=1
  test kat_decapsulation_and_pk_of_sk ... ok ; test sizes ... ok ; test heap_per_operation ... ok ; 3 passed, 0 failed
```
The riscv dependency tree (`cargo tree --target riscv32imac-unknown-none-elf -e normal`): `base16ct`, `cfg-if`, `cmov`, `crypto-common`, `ctutils`, `digest`, `hybrid-array`, `keccak`, `kem`, `rand_core` 0.10.1, `serdect`, `shake`, `sponge-cursor`, `thiserror` 2.0.21 (+ `thiserror-impl`, `syn` 3, `quote`, `proc-macro2`, `unicode-ident` at build time), `typenum`, `zeroize`, `serde`/`serde_core` (pulled by `serdect`; they compile for riscv).

Result: it works on the host and compiles for the bare-metal target; it has never been executed on a RISC-V core.

## 4. Resource facts (host measurements, release build, x86/arm host; not the target)

Sizes (all from the crate's `params()`/accessors, matched against the existing test's Table A.5 values): public key 21,520 B, secret key 43,088 B, ciphertext 21,696 B, shared secret 32 B; key seed 112 B and encapsulation randomness 96 B (patched `frodo-kem-rs` `params()`: `key_seed_length` 112, `message_length` 32, `salt_length` 64).

Peak heap above the live baseline, counting global allocator (`tests/kat_and_heap.rs` in each `cand_*` dir, single-threaded; the keygen figure includes the key pair that is returned and so stays live; baselines were 4 to 90 KB of previously-live objects):

| Implementation | keygen | encapsulate | decapsulate |
|---|---|---|---|
| `frodo-kem-rs` 0.9.2 patched | 131,938 B | 108,448 B | 129,888 B |
| `crypto-pq` 1.0.1 | 107,600 B | 86,368 B | 64,640 B |
| `oqs-native-frodokem` 0.16.0 | 150,736 B | 98,016 B | 152,544 B |

(An earlier run with parallel test threads gave inflated, invalid numbers; the table is from `--test-threads=1`.) The figures are heap only, 64-bit host; 32-bit RISC-V pointers change only the small bookkeeping, not the `Vec<u16>` sizes. The secret key alone is 43,088 B and the public key 21,520 B, so about 64 KB of any total is the keys themselves when both are resident.

Matrix A: none of the three materialises it (that would be 1344 x 1344 x 2 B = 3,612,672 B). All generate rows from seedA in small batches:
- `frodo-kem-rs`: `FrodoShake::expand_a_rows` (`src/hazmat/models.rs`, near line 1258) squeezes SHAKE128 one row at a time into a 1,344-entry `Vec<u16>`; callers are `mul_add_as_plus_e_from_seed` and `mul_add_sa_plus_e_from_seed` (`src/hazmat/traits.rs`, lines 560 and 606), used by keygen, encapsulate and decapsulate. The trait default `expand_a_rows` does allocate `n*n` u16, but the SHAKE implementation overrides it.
- `crypto-pq`: `Matrix::rows` -> `shake_rows` (`src/frodokem.rs`, line 277 area), 8 rows per batch (`const ROWS: usize = 8`), used by `mul_add_as` and `mul_add_sa`; the row buffer is 8 x 1344 x 2 = 21,504 B on the heap; `Sponges` state is 8 x 25 x 8 = 1,600 B on the stack.
- `oqs-native-frodokem`: `MatrixGeneration::forEachRow` (`src/MatrixGeneration.rs`, line 27), one row (`Vec<u16>` of n) at a time.

Stack: no large fixed arrays in `frodo-kem-rs` (all `vec!`); `crypto-pq` largest is the 1,600 B `Sponges` (SHAKE) and a 2,688 B AES block array (not used by the SHAKE variant). Measured: each operation was run in a std thread with a given stack size (`examples/stack.rs`, release build) and all three implementations succeeded at the smallest size tried, 16 KB, for keygen, encapsulate and decapsulate. 16 KB is also the OS minimum thread stack here, so the true figure is at most 16 KB and not resolved further. This is a host upper bound, not a target measurement.

ESP32-S3 RAM figures: not stated; no primary source was fetched (downloading the Espressif datasheet PDF was not within the permitted actions).

## 5. Cost of an unmaintained or self-patched FrodoKEM

- `frodo-kem-rs` (repo `mikelodder7/frodoKem`, single author, 5 stars, 0 open issues, last push 2026-11-05, same day as 0.9.2): not unmaintained at present; 15 releases in 13 months. No issue or pull request about `no_std` in that repo (GitHub issue search `no_std OR no-std OR nostd`: 3 hits, all dependabot bumps). Its own README says the implementation "has never been independently audited"; `CONFORMANCE.md` is a self-review, "not an ISO certification or an independent security audit". The same release contains a security fix (decapsulation oracle, advisory `GHSA-9p4m-92ff-mw8p`), so the decapsulation path has had a recent critical-class defect.
- `frodo-kem` (RustCrypto/KEMs): active repo (126 stars, pushed 2026-11-17), `no_std` work merged as PR #238 (2026-02), `0.1.0` released 2026-04-28; no release containing the 0.9.2 oracle fix was found by crates.io on 2026-11-17 (latest is 0.1.0). Affected by the advisory.
- `crypto-pq` (repo `crypterial/crypto-pq`, 2 stars, 0 open issues, created 2026-09-06, last push 2026-11-16): too new to judge maintenance; no audit found in README or crate docs (it states valgrind-based constant-time checks on x86-64 in CI and DIT mode on ARM64, which is not RISC-V). `SECURITY.md` fetch returned nothing.
- `oqs-native-frodokem` (repo `DeveloperBeau/liboqs-rust`, 0 stars, created 2026-10-23): no audit found; states it is independent of the Open Quantum Safe project.
- Self-patching `frodo-kem-rs`: Cairn would own a fork: it must re-apply the 5-file patch on every upstream release (upstream shipped 5 releases between 2026-06-23 and 2026-11-05), re-verify KATs, and carry the "never audited" status plus its own changes. The patch touches no algorithm code. Upstreaming the `thiserror`/`core`/`alloc` change is possible in principle; no upstream response was sought (not asked, not tested).
- Published audits for any of the FrodoKEM Rust crates: none found.

## What was NOT checked

- Constant-time behaviour or any side channel of any implementation (including the patched copy and `crypto-pq`'s claims). Only `frodo-kem-rs` decapsulation source was read, for the oracle fix.
- Speed (cycles or time) on any target, including host timing; ESP32-S3 or RISC-V execution at all (no emulator was run); flash/code size of the rlib or linked image; actual RAM on the chip.
- Behaviour when the allocator fails (out of memory): with an `alloc` build a failed allocation calls the global handler (abort or panic), which conflicts with requirement R9 ("no panic on any input") unless the target heap is sized and an alloc-error policy is chosen; not tested.
- The other 99 upstream KAT records; the AES variants; the optional `serde`, `openssl-*` features; the crates' own test suites; Cairn-side integration (`cairn-primitives` feature layout, `forbid(unsafe_code)` interplay, `make verify`).
- C-based options (`oqs`, `pqcrypto-frodo` beyond one failed build, `*-oqs-sys`) on a riscv C toolchain; vendored C licences.
- Whether the 100-KAT upstream file matches for the patched crate, or against the ISO/IEC 18033-2 Amd 2 text itself.
- Wire format equivalence between implementations beyond the single KAT record and sizes (interoperability of keys and ciphertexts between `crypto-pq` and others on random inputs was not cross-tested).

## Open risks

1. `alloc` is required by every candidate (no heap-free build exists). 65 to 153 KB host heap per operation plus 64 KB for keys is a large part of a small MCU's RAM; whether it fits is unconfirmed.
2. All candidates are unaudited; the only established one (`frodo-kem-rs`) has a single maintainer and just fixed a key-recovery oracle; the two natively no_std crates are weeks to months old with very few users.
3. `crypto-pq` on bare metal: RNG calls fail by design; the usable path is the `hazmat` API, which the crate labels test-only, and key re-import cannot work without OS entropy. `oqs-native-frodokem` avoids this with a pluggable RNG trait.
4. Pairing keys of 21.5 KB / 21.7 KB ciphertext over LoRa: unchanged by this spike (message size is an option-2/3 consideration, not tested here).
5. A fork of `frodo-kem-rs` carries a maintenance duty (see item 5) and `Display` allocates per call after the patch.
6. Results here are a single-record KAT on the host; no negative-KAT or fuzzing was run.

## Files

- `RESULT.md` (this file)
- `repro/` (failing riscv build of unpatched `frodo-kem-rs`)
- `cand_crypto-pq/`, `cand_oqs-native/`, `cand_patched/`, `cand_frodo-kem/`, `cand_pqcrypto-frodo/` (throwaway crates with `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `tests/kat_and_heap.rs`, `examples/stack.rs`)
- `frodo-kem-rs-patched/` (patched 0.9.2 copy), `frodo-kem-patched/` (0.1.0 with 2-line manifest patch)
- `evidence/` (crates.io metadata and dependency JSON, the two diffs)
- `rust-toolchain.toml` (copied from the root)
- Build directories (`target/`) were deleted to save disk; rebuild with the commands above.

## Note added by the controlling session (2026-11-18)

Before committing, `frodo-kem-patched/` (a copy of RustCrypto `frodo-kem` 0.1.0, which is affected by advisory `GHSA-9p4m-92ff-mw8p`), `cand_frodo-kem/` and `cand_pqcrypto-frodo/` were removed from this folder so the repository does not carry a copy of the affected crate. Their results above stand as reported by the spike; the manifest patch is kept as `evidence/frodo-kem-0.1.0-manifest.diff`. The controlling session rebuilt `cand_patched` for `riscv32imac-unknown-none-elf` (release, exit 0) and re-ran `cargo test --release --test kat_and_heap -- --test-threads=1` (3 passed) on 2026-11-18.

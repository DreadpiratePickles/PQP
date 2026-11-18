# Spike: incremental ML-KEM-768 (libcrux-ml-kem) for the Braid, 2026-11-17

**Verdict: PARTIAL, leaning PASS for the library, with two open items.**
The crate builds without std for `riscv32imac-unknown-none-elf` on Rust 1.99.1 and passes every independent
known-answer check that exists for it (NIST ACVP, RustCrypto `ml-kem` 0.3.4). Not satisfied or not settled:
(1) `cargo deny` as configured FAILS on one ISC-licensed crate that is never built for any real target (see check 1);
(2) no second implementation of the *incremental* construction with published vectors exists, so the
incremental split itself is checked only through what reduces to standard ML-KEM-768 (the spec's r4 rule allows that).
**Spec finding:** `pk1[32..64]` is `SHA3-256(ek_vector || ek_seed)` (FIPS 203 byte order), NOT the spec's `SHA3-256(ek_seed || ek_vector)`.

Tested version: `libcrux-ml-kem` **=0.0.11**, the latest release on crates.io (checked 2026-11-17) and the version the spec names.
Lock checksum `4ceed00367748ec0b545bc4a7b0521f8c9fd476d02484340f0a95b0f45f828cd`.
Features used: `default-features = false, features = ["mlkem768", "incremental"]`. Spike toolchain: copy of root `rust-toolchain.toml` (1.99.1).

## Results

| # | Check | Command (cwd `spikes/incremental-mlkem`) | Exit | Evidence |
|---|---|---|---|---|
| 1a | Crate facts | crates.io API + `~/.cargo/registry/src/.../libcrux-ml-kem-0.0.11/Cargo.toml` | 0 | v0.0.11 published 2026-10-07; licence Apache-2.0; repo https://github.com/cryspen/libcrux; `incremental` feature exists (`incremental = []`); edition 2021; **no `rust-version` (MSRV) declared**; 4,809,451 total / 2,356,489 recent downloads (0.0.11 alone: 208,028); releases 0.0.6 (2026-01-22), 0.0.7 (02-12), 0.0.8 (03-19), 0.0.9 (05-13), 0.0.10 (07-15), 0.0.11 (10-07): a release every 1 to 2 months, so maintained. Pre-1.0 (0.0.x): no API stability promise. No version yanked. |
| 1b | Licences of dependency tree | `cargo metadata` + `cargo deny --manifest-path Cargo.toml --config ../../deny.toml check licenses bans sources` | **4** | Result as is: `bans ok, licenses FAILED, sources ok`. The single rejection is `libloading 0.8.9` (ISC), path libcrux-ml-kem -> libcrux-secrets 0.0.7 -> `crabgrind` 0.3.1 (build-dep) -> bindgen -> clang-sys -> libloading. In libcrux-secrets that dependency is under `[target."cfg(valgrind_ct_test)".dependencies.crabgrind]`, a cfg that is off in any normal build. `cargo tree --target riscv32imac-unknown-none-elf -e normal,build` shows no crabgrind. With `--target riscv32imac-unknown-none-elf --exclude-dev` the same command exits **0** (`bans ok, licenses ok, sources ok`). All other crates are Apache-2.0, MIT or MIT/Apache-2.0 (libcrux-* all Apache-2.0; hax-lib and core-models Apache-2.0; bindgen BSD-3-Clause). `deny.toml` NOT edited. A decision for the owner: scope `cargo deny` with `--target`, or add a scoped exception, as was done for unicode-ident. |
| 2 | Bare-metal build | `cargo build --manifest-path Cargo.toml --lib --target riscv32imac-unknown-none-elf --locked` (after deleting the target dir); also `--release` | 0 / 0 | `Finished dev profile` and `Finished release profile`. Spike is `#![no_std]` + `#![forbid(unsafe_code)]`. `alloc` is NOT needed: the `alloc` feature (which pulls `extern crate alloc` and the `Box<dyn Keys>` API) is not enabled (`cargo tree -e features`: only `incremental` and `mlkem768`). `libc` and `rand` 0.10 compile in as dependencies of libcrux-platform / libcrux-traits and build fine on the target. |
| 3 | API and sizes | read from `src/mlkem.rs` (macro `impl_incr_key_size!`), `src/mlkem768.rs`, `src/ind_cca/incremental/types.rs`; test `sizes_match_spec_table` | 0 | See API section. pk1 64, pk2 1152, ct1 960, ct2 128 asserted against spec section 10.2 (lines 787-818: header 64, ek_vector 1152, ct1 960, ct2 128). Also: shared secret 32, key pair 7392, encaps state 2080, compressed key 2400 (printed by the test). |
| 4a | Keygen vs ACVP (10 ML-KEM-768 cases) | `cargo test --locked` (`keygen_acvp_header_and_vector`) | 0 | See pk1 finding. All 10: `pk2 == ek[0..1152]`, `pk1[0..32] == ek[1152..1184]`, and the compressed key pair equals the ACVP `dk` (2400 B). |
| 4b | Encaps with explicit randomness vs ACVP (5 cases) | `encaps_acvp_explicit_randomness` | 0 | `encapsulate1` takes `randomness: [u8; 32]`. With ACVP `m`: `ct1 \|\| ct2 == ACVP c` (1088 B) and shared secret `== ACVP k` in 5 of 5. |
| 4c | Cross-implementation, ACVP decaps, RustCrypto | `decaps_acvp_through_incremental_decaps`, `cross_incremental_encaps_to_rustcrypto_decaps`, `cross_rustcrypto_encaps_to_incremental_decaps` | 0 | ACVP decapsulation (10 cases) through `decapsulate_compressed_key` (takes the standard 2400-byte dk, ct split 960/128): 10 of 10 equal ACVP `k`. Incremental encaps -> RustCrypto `ml-kem` 0.3.4 `decapsulate` under the dk from the same seed: 10 of 10 secrets equal, so **ct1 \|\| ct2 decapsulates under standard ML-KEM-768 (recorded: yes)**. RustCrypto encaps -> incremental `decapsulate_incremental_key` (ct split 960/128): 10 of 10 equal. |
| 4d | Second incremental implementation with published vectors | GitHub API search (read-only, no code copied) | - | None found with vectors. `signalapp/SparsePostQuantumRatchet` (AGPL-3.0, pushed 2026-11-12): its `src/incremental_mlkem768.rs` wraps libcrux, tests are behavioural (orchestrator, scka), no KAT files in the tree listing, so not independent. `dpasirst/spqr-rust` (BSD-3-Clause, 0 stars, a "clean" SPQR re-implementation): depends on `libcrux-ml-kem` 0.0.8 `incremental`, no vectors. `MarlonJD/MLKEMNativeSwift` (MIT, 2 stars, created 2026-05-04): pure Swift ML-KEM-768 with its own incremental Braid API (64 / 1152 / 960+128), the only independent code found; its README claims deterministic vectors but the repo tree lists no vector file. Could be run as a second implementation (not done here). Spec text at signal.org/docs/specifications/mlkembraid was read for the hek definition only. |
| 5 | Negative checks | `negative_flip_ct2_and_pk2` | 0 | Flipped ct2 byte: concatenation differs from ACVP `c`; decaps of flipped ct2 and of flipped ct1 give a secret different from the encapsulated one (implicit rejection); flipped pk2 byte: `validate_pk_bytes` returns an error and an independent SHA3-256 of the tampered key differs from pk1's hash; 63-byte pk1 and 1151-byte pk2 return errors, no panic. |
| 6 | Constrained-target notes | source reading + asm | - | See notes below. |

Full test run: `cargo test --locked` -> exit 0, `7 passed; 0 failed` (tests/kat.rs).

## Exact incremental API (libcrux-ml-kem 0.0.11, `libcrux_ml_kem::mlkem768::incremental`, feature `incremental`)

Const fns: `pk1_len() = 64`, `pk2_len() = 1152`, `key_pair_len() = 7392`, `key_pair_compressed_len() = 2400` (`COMPRESSED_KEYPAIR_LEN`), `encaps_state_len() = 2080`, `shared_secret_size() = 32`.
Types: `Ciphertext1 { pub value: [u8; 960] }`, `Ciphertext2 { pub value: [u8; 128] }`, `PublicKey1` (seed 32 + hash 32; `TryFrom<&[u8]>` accepts `len >= 64`, reads the first 64), `KeyPairBytes`, `KeyPairCompressedBytes`.
- `KeyPairBytes::from_seed(randomness: [u8; 64]) -> Self`; seed is ML-KEM `d || z` (ACVP-confirmed). Layout of `as_ref()` (7392 B): pk1 (64) | pk2 (1152) | sk vector | matrix (unpacked, per the size formula in source: 64 + 1152 + 3*16*32+32 + 3*3*16*32). `.pk1() -> &[u8; 64]`, `.pk2() -> &[u8; 1152]`, `.to_bytes()`. Free fns `generate_key_pair(seed, &mut [u8]) -> Result<(), Error>`, `pk1(&[u8; key_pair_len])`, `pk2(..)`.
- `KeyPairCompressedBytes::from_seed([u8; 64])`: 2400 B, equal to the standard FIPS 203 dk (ACVP-confirmed); `.sk()`, `.pk1()`, `.pk2()`.
- `validate_pk_bytes(pk1: &[u8], pk2: &[u8]) -> Result<(), Error>`: lengths 64 and 1152, recomputes `H(t || rho)` and compares to pk1[32..64], then checks the coefficient range of t.
- `encapsulate1(pk1: &[u8], randomness: [u8; 32], state: &mut [u8], shared_secret: &mut [u8]) -> Result<Ciphertext1, Error>`. `state` is 2080 B (`r_as_ntt` 1536 + `error2` 512 + randomness 32), `shared_secret` 32 B. Does not call validate_pk; the caller must.
- `encapsulate2(state: &[u8; 2080], public_key_part: &[u8; 1152]) -> Ciphertext2`. Takes only pk2, not the header; infallible.
- `decapsulate_incremental_key(private_key: &[u8], ct1: &Ciphertext1, ct2: &Ciphertext2) -> Result<[u8; 32], Error>` (takes the 7392-byte `KeyPairBytes`); `decapsulate_compressed_key(&[u8; 2400], &Ct1, &Ct2) -> [u8; 32]`.
- With feature `rand` there is `rand::encapsulate1(.., rng, ..)`; without `alloc` the `alloc::*` Box API is absent.
- `Error { InvalidInputLength, InvalidOutputLength, InvalidPublicKey, InsufficientRandomness }`. **The enum is not nameable downstream**: it is imported by a private `use` inside the macro and `ind_cca` is a private module, so callers can only see it as an opaque `Debug` value. The spike wrapper maps it to its own error enum (call-site only; the library's cause is lost). Also `KeyPairBytes::from_seed` calls `.unwrap()` internally on an internal result (cannot fail for the fixed lengths, per the code, but it is a panic site on a decision path to review under R9).

## Finding 4a: what pk1 contains (settled by test, 10 of 10 cases)

- `pk1[0..32]` = `rho`, the matrix seed = last 32 bytes of the FIPS 203 ek (`ek[1152..1184]`).
- `pk2` (1152 B) = the t vector = first 1152 bytes of the FIPS 203 ek (`ek[0..1152]`).
- `pk1[32..64]` = `SHA3-256(ek)` with ek in FIPS 203 byte order = `SHA3-256(ek_vector || ek_seed)` (computed with RustCrypto `sha3` 0.12.0): matches in **10 of 10**. `SHA3-256(ek_seed || ek_vector)`, the order written in spec section 10.2 and in the Braid text ("hek: the SHA3-256 hash of ek_seed || ek_vector"), matches in **0 of 10**.
- Consequence for the spec: either the Braid header's `hek` must be defined as `SHA3-256(ek_vector || ek_seed)` for Cairn (and the section 6 / 10 integrity check `SHA3-256(ek_seed || ek_vector) == hek` rewritten the same way), or Cairn recomputes. Encaps1 needs the FIPS-order hash internally (ACVP `c` and `k` only match with it), so a header carrying the other order cannot be used with this crate as is. This is a wire-affecting spec correction for the owner and the next spec revision.

## Notes for a constrained target (read, not benchmarked)

- `unsafe`: crate root has `#![deny(unsafe_code)]` (not forbid). `#[allow(unsafe_code)]` blocks exist in the AVX2 and NEON instantiations and in the multiplexing code; they are behind `simd128` / `simd256` features and target cfgs and are not compiled in this build. `libcrux-platform` (runtime CPU detection via `libc` / `cpufeatures` on x86 and ARM) is only consulted when `simd128` or `simd256` is on; both are off here. The dependency tree still contains `libc`, `libcrux-platform`, `rand` 0.10 and `libcrux-intrinsics` even for riscv32.
- Heap: none without the `alloc` feature (not enabled).
- Stack: the API passes large arrays by value or by reference to caller buffers: key pair 7392 B, encaps state 2080 B, compressed key 2400 B; `KeyPairBytes::from_seed` returns 7392 B by value. In the release assembly of the spike's own wrapper the largest visible frames are 2032 B (`encaps1`, with a further ~2 KB adjustment) and 1152 B (`decaps`); frames of the library's own non-inlined functions were not measured. Treat peak stack as several KB to tens of KB and measure on target before relying on it. Unpacked polynomial matrix and vectors (9 + 6 ring elements of 512 B each in the portable path) are the dominant cost.
- Portable (non-SIMD) implementation is what runs on riscv32imac.

## NOT checked

- No run on real riscv hardware or an emulator: the check is compile-only for the target; all KAT runs are on the host (aarch64 macOS), portable code path (no simd features).
- Constant-time behaviour, side channels, the formal-verification claims of libcrux; `cargo geiger`; stack depth and code size measurement.
- Whether `decapsulate_incremental_key` (full key pair form) matches ACVP decapsulation vectors directly: ACVP decaps vectors carry only a standard dk, so they went through `decapsulate_compressed_key`; the full-pair path is covered by the cross-implementation tests (10 seeds) only. Which of the 10 ACVP decaps cases are implicit-rejection cases was not separated; all 10 pass.
- The 10 ACVP `encapsulationKeyCheck` cases (invalid keys) were not run against `validate_pk_bytes`.
- Equivalence of `encapsulate1` with a pk1 whose hash is wrong (it does not check; verified only by source reading).
- A run of the MarlonJD Swift implementation as a second incremental implementation; any Signal vectors (none found).
- ML-KEM-1024 / 512 (not needed).

## Open risks

1. Spec text for `hek` disagrees with the crate (finding above); must be fixed before wire vectors are frozen.
2. libcrux 0.0.x: pre-1.0, no MSRV, API churn (spec's earlier reading of the main branch vs the 0.0.11 tag); pin exactly and re-run this spike on every bump. `Error` is not nameable, wrappers cannot match on causes.
3. `cargo deny` fails on all-targets scan because of a `cfg(valgrind_ct_test)` dependency chain (ISC `libloading`); needs an owner decision (target-scoped deny or a scoped exception). Dependency tree is large (98 lock entries with dev-deps; hax-lib, bindgen and proc-macro crates at build time only).
4. No independent incremental-construction vectors: correctness of the split relies on equality with standard ML-KEM-768 outputs (ACVP and RustCrypto), which is strong for ct1 || ct2 and keys but does not test header/state handling by a second implementation.
5. `unsafe` exists in the crate under SIMD cfgs; `deny` rather than `forbid`. Panic sites (`unwrap`, `debug_assert!`) on the key-generation path exist; R9 needs a review if the Braid keygen is called with attacker-influenced input (it takes only a local seed).
6. Peak stack unmeasured.

## Files

`Cargo.toml` (own `[workspace]`, exact `=` pins), `Cargo.lock` (committed-ready), `rust-toolchain.toml` (copy of root), `.gitignore` (`target/`), `src/lib.rs` (wrapper), `tests/kat.rs` (7 tests; ACVP files read through `include_str!` from `../../../crates/cairn-primitives/tests/vectors/`, never copied or edited; SHA-256 `f09cfb86...6437` keygen and `76b93be2...8e2c` encapdecap, matching `SOURCE.md`), `RESULT.md`. Nothing downloaded; tests use no network. The `target/` directory (129 MB) is git-ignored.

# vendor/

Third-party code carried in the repository. Nothing here is written by this project.

## frodo-kem-rs-nostd

- What: `frodo-kem-rs` 0.9.2 from crates.io (<https://crates.io/crates/frodo-kem-rs>, published 2026-11-05), the FrodoKEM implementation
  used for FrodoKEM-1344-SHAKE in suite 1, with the five-file `no_std` plus `alloc` patch of the 2026-11-17 spike
  (`spikes/frodo-nostd/RESULT.md`, decision "FrodoKEM option decided by the owner", option 1).
- Upstream licence: Apache-2.0 OR MIT (`LICENSE-APACHE`, `LICENSE-MIT` are in the crate directory, unchanged).
- The patch: `frodo-kem-rs-0.9.2-nostd.diff` in this directory (`diff -ru` against the registry copy of 0.9.2),
  SHA-256 `742c9a2201ca4ef6baad0177b11921e54cd70b4f90fcf28c43a0fc8fc5f7a93f`. It touches five files: `Cargo.toml`, `src/hazmat/models.rs`,
  `src/hazmat/traits.rs`, `src/kem.rs` and `src/lib.rs`; no algorithm code.
- The directory `frodo-kem-rs-nostd/` started as that patched crate, byte for byte as in `spikes/frodo-nostd/frodo-kem-rs-patched/`.
  On 2026-11-20 the SHAKE and shared XOF writes that Cairn compiles were rewritten from `unsafe` pointer casts to a
  byte buffer and `u16::from_le_bytes` (decision in `stages/00_design/output/decisions.md`). The AES and OpenSSL
  features were not rewritten and still contain `unsafe`; Cairn does not enable them. **Do not reformat the crate
  and do not lint it with the workspace lints**: it is excluded from the workspace, and `make verify` does not run
  `rustfmt` or `clippy` on it. The configuration `frodo1344shake` (no AES, no OpenSSL) has `forbid(unsafe_code)` in `src/lib.rs`.
- Extra memory on that path is one temporary byte buffer the same size as the `u16` output (about 43 KB for the
  secret-and-error sample at FrodoKEM-1344, and one matrix row of 2,688 bytes inside `expand_a`). Pairing is rare.
  ESP32-S3 class parts have 512 KB of SRAM; the spike already estimated about 130 KB of heap for one operation, so
  the extra buffer fits. The reference known-answer test and the wrapper round trip pass after the rewrite
  (`cargo test -p cairn-primitives --features pairing-frodo --test frodo_kat --test phase1_frodo`).
- Miri: the component is not published for the pinned toolchain 1.99.1 (`rustup component add miri` reports it
  unavailable). A FrodoKEM-1344 run under an interpreter is also too large to treat as a routine check. When a
  toolchain that ships Miri can compile this crate (edition 2024), run
  `cargo miri test -p cairn-primitives --features pairing-frodo --test phase1_frodo frodo_derand_is_deterministic_and_round_trips`.
- Known facts: never independently audited, one maintainer (the crate's own README). Version 0.9.2 is the release that fixes advisory
  `GHSA-9p4m-92ff-mw8p` (decapsulation returned the decryption of rejected ciphertexts); `cairn-primitives` therefore returns the shared
  secret only and never the decrypted message.
- Used by `crates/cairn-primitives` behind the `pairing-frodo` feature, by path dependency.

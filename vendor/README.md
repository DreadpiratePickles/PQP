# vendor/

Third-party code carried in the repository. Nothing here is written by this project.

## frodo-kem-rs-nostd

- What: `frodo-kem-rs` 0.9.2 from crates.io (<https://crates.io/crates/frodo-kem-rs>, published 2026-11-05), the FrodoKEM implementation
  used for FrodoKEM-1344-SHAKE in suite 1, with the five-file `no_std` plus `alloc` patch of the 2026-11-17 spike
  (`spikes/frodo-nostd/RESULT.md`, decision "FrodoKEM option decided by the owner", option 1).
- Upstream licence: Apache-2.0 OR MIT (`LICENSE-APACHE`, `LICENSE-MIT` are in the crate directory, unchanged).
- The patch: `frodo-kem-rs-0.9.2-nostd.diff` in this directory (`diff -ru` against the registry copy of 0.9.2),
  SHA-256 `742c9a2201ca4ef6baad0177b11921e54cd70b4f90fcf28c43a0fc8fc5f7a93f`. It touches `Cargo.toml`, `src/error.rs`,
  `src/hazmat.rs`, `src/hazmat/models.rs`, `src/hazmat/traits.rs`, `src/kem.rs` and `src/lib.rs`; no algorithm code.
- The directory `frodo-kem-rs-nostd/` is the crate as patched, byte for byte as in `spikes/frodo-nostd/frodo-kem-rs-patched/`.
  It is third-party code carried unmodified apart from that diff. **Do not reformat it and do not lint it**: it is kept
  out of the workspace (`exclude` in the root `Cargo.toml`), so `[workspace.lints]` (including `unsafe_code = "forbid"`) does not apply
  to it, and `make verify` does not run `rustfmt` or `clippy` on it.
- It contains `unsafe` (reinterpretation of `u16` buffers, and the optional OpenSSL FFI that is not compiled here). It is the one
  stated exception to "forbid unsafe in every crate"; the sentence in `CLAUDE.md` is the owner's to add.
- Known facts: never independently audited, one maintainer (the crate's own README). Version 0.9.2 is the release that fixes advisory
  `GHSA-9p4m-92ff-mw8p` (decapsulation returned the decryption of rejected ciphertexts); `cairn-primitives` therefore returns the shared
  secret only and never the decrypted message.
- Used by `crates/cairn-primitives` behind the `pairing-frodo` feature, by path dependency.

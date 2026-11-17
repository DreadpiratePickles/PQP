# Decisions

## 2026-11-17: FrodoKEM pairing option (frodo-kem-rs 0.9.2)

Task 7 evaluated FrodoKEM as an optional pairing KEM behind the cargo feature
`pairing-frodo` of `cairn-primitives`.

Outcome: KEPT, as a feature only.

- Crate: `frodo-kem-rs` 0.9.2, licence Apache-2.0 OR MIT (allowed), published size
  53,752 bytes. Built with `default-features = false` and only `frodo976aes` and
  `frodo976shake`. The feature adds these crates to the build: `frodo-kem-rs`,
  `thiserror`, `serdect`, `base16ct`, `serde`, `serde_core`, and the proc-macro
  chain `thiserror-impl`, `syn`, `quote`, `proc-macro2`, `unicode-ident`
  (65 crates in the normal tree against 51 without it).
- Known-answer test: `tests/frodo_kat.rs` checks FrodoKEM-976-AES and
  FrodoKEM-976-SHAKE against the FrodoKEM team's reference KAT files
  (microsoft/PQCrypto-LWEKE `FrodoKEM/KAT`, record 0 of each; source URL and
  SHA-256 in `crates/cairn-primitives/tests/vectors/SOURCE.md`). It decapsulates
  the KAT ciphertext with the KAT secret key and compares the shared secret,
  checks that the public key derived from the secret key equals the KAT public
  key, and round-trips a deterministic encapsulation. It passes
  (`cargo test -p cairn-primitives --features pairing-frodo`).
- Excluded from the bare-metal build: `cargo build -p cairn-primitives --features
  pairing-frodo --target riscv32imac-unknown-none-elf` fails because `thiserror`
  needs `std` ("can't find crate for `std`"). The Makefile builds `cairn-primitives`
  for bare metal without the feature, and runs the frodo test on the host.
- Sizes for a LoRa budget, from the KAT record: FrodoKEM-976 public key 15,632
  bytes, ciphertext 15,792 bytes (this version of FrodoKEM appends a salt), shared secret 24
  bytes. ML-KEM-768 needs 1,184 and 1,088 bytes.
- Not evaluated: constant-time behaviour, side channels, stack use, speed. Only one
  KAT record per variant is committed (size limit); the upstream files hold 100.

For Bobby: whether FrodoKEM belongs in the design at all is yours. At about 15.6 KB
for each of key and ciphertext it is roughly 13 times the ML-KEM-768 sizes; the
feature exists so that choice can be made with a working, tested wrapper rather than
a guess.

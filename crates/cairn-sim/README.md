# cairn-sim

Seeded, deterministic simulator of a lossy LoRa channel: independent and Gilbert-Elliott burst loss, duplicates, bounded reordering and airtime accounting. Later crates test against it instead of a real radio. This is the one Cairn crate that uses the standard library.

- Loss is decided at `send`. Airtime is charged for every `send`, delivered or not, never for a duplicate.
- A frame whose carrier header plus length exceeds 255 bytes, or any frame when the radio parameters are invalid, counts as sent and lost with zero airtime; `oversize()` counts them.
- A caller MUST assert `oversize() == 0` after every run. An oversize frame is a caller bug that this crate counts and hides as an ordinary loss; a test that does not check the counter can measure a channel that loses everything.
- `Channel::try_new` is `new` that rejects any ppm field (loss, burst transition or duplicate) above 1,000,000 with `ConfigError::PpmOutOfRange`. `Channel::send_checked` is `send` that refuses an oversize frame with `Err(Oversize)`: it is not counted as sent or lost, draws no random numbers, and is counted by `oversize()`.
- `BURSTY_16`, `BURSTY_20` and `BURSTY_40` are Gilbert-Elliott models with mean lost run of 4 frames and stationary loss 1/6, 20% and 40% (g / (g + b), see the doc comments).
- `max_reorder` bounds how many later delivered frames may overtake any frame.

## Reticulum, fast-link and QR profiles

These profiles are simulated with `radio: None`: no 255-byte PHY limit and no airtime accounting. Reticulum fragments at its own link layer (its chunk frames are 276 bytes, 21 + 6 + 249, more than a LoRa PHY payload), so its airtime is out of scope in Phase 1. Only the LoRa profiles use `radio: Some(..)`.

## Dependencies

- `cairn-airtime` (path): the one time-on-air formula, so the simulator cannot disagree with the calculator.
- `rand_chacha` =0.10.0 (MIT OR Apache-2.0): ChaCha8 gives a seedable generator with a stable stream; its re-exported `rand_core` supplies `SeedableRng` and `Rng`, so no other rand crate is needed.
- `cairn-primitives` (path): SHA-256 for the test phone's identity fingerprint and revocation hash (`src/phone.rs`). `cairn-sim` does not depend on `cairn-core`.
- `ed25519-dalek` =3.0.0, no default features (BSD-3-Clause): Ed25519 signing for the test phone's certificates; already in the lock file through `cairn-primitives`, which only verifies.
- `ml-dsa` =0.1.2, no default features (Apache-2.0 OR MIT): deterministic ML-DSA-65 signing (FIPS 204 `KeyGen_internal` from a seed, empty context) for the test phone; already in the lock file through `cairn-primitives`.

## Test phone (`src/phone.rs`)

Host-only and for tests: it holds an identity (Ed25519 and ML-DSA-65 secret keys, deterministic from a `u64` seed through ChaCha8), builds radio cards and signs device certificates (§5), answers KEY_REPORT with CERT_INSTALL, and builds PAIR_START, PEER_VERDICT (expiry judged against a clock value the test passes), USER_VERDICT and DELETE_SESSION messages (§6.1). Its labels, sizes and message types are copied from the frozen specification with line numbers; `cairn-core`'s `tests/pairing_cert.rs` and `tests/pairing_controller.rs` check them against `cairn-core`'s own constants and parsers. No signing key exists in any other crate.

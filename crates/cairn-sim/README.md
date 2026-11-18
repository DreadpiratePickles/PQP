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

# cairn-sim

Seeded, deterministic simulator of a lossy LoRa channel: independent and Gilbert-Elliott burst loss, duplicates, bounded reordering and airtime accounting. Later crates test against it instead of a real radio. This is the one Cairn crate that uses the standard library.

- Loss is decided at `send`. Airtime is charged for every `send`, delivered or not, never for a duplicate.
- A frame whose carrier header plus length exceeds 255 bytes, or any frame when the radio parameters are invalid, counts as sent and lost with zero airtime; `oversize()` counts them.
- A caller MUST assert `oversize() == 0` after every run. An oversize frame is a caller bug that this crate counts and hides as an ordinary loss; a test that does not check the counter can measure a channel that loses everything.
- Limit: carriers whose frames exceed the 255-byte LoRa PHY limit cannot be simulated by this crate as it stands. The specification's Reticulum profile uses 276-byte chunk frames (21 + 6 + 249), so with `radio: Some(..)` every one of them would count as oversize and be lost with zero airtime. Simulating that profile needs link-layer fragmentation in the simulator or a revised profile.
- `max_reorder` bounds how many later delivered frames may overtake any frame.

## Dependencies

- `cairn-airtime` (path): the one time-on-air formula, so the simulator cannot disagree with the calculator.
- `rand_chacha` 0.10.0 (MIT OR Apache-2.0): ChaCha8 gives a seedable generator with a stable stream; its re-exported `rand_core` supplies `SeedableRng` and `Rng`, so no other rand crate is needed.

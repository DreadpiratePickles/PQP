# M7 slice "node/ratchet": progress

Branch `m7/node-ratchet`, from `2d44889`. Read this, then `legacy_removal.md`,
then the session log `docs/sessions/2026-11-25-m7-node-ratchet.md`.

## Constraints found while reading

- Frozen by hash (never edit): `conformance/tests/{f0,m3,m4a,m4b}**`, and in
  `cairn-core`: `Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/ratchet.rs`,
  `src/resync.rs`, `src/braid/{mod,auth}.rs`, `src/session/{state,notice}.rs`.
- `f0-store-touched-only-in-commit-and-node`: only `session/commit.rs` and
  `node.rs` may call the store (`node/*.rs` may call `commit_table`,
  `delete_session`, `supersede`, which the scan does not list).
- `f0-halted-never-cleared`: `halted: false` only in `session.rs` `establish*`
  functions and the decoder.

## Plan

- [x] table `legacy_removal.md`
- [x] A. `establish_full_as`, `load_served`, `on_frame_shared`, `holds_tag`
- [x] B. `Node` on the new API (boot, install, carrier, send, tick, sessions)
- [x] C. legacy calls behind `test-hooks`; removed items removed
- [x] D. new node tests: `node_ratchet.rs`, `node_refusals.rs`,
  `node_promotion.rs`, and one in `wiring_replace.rs`
- [x] E. cairn-accept: step count, violation, smoke (exit 2, M7-F1), demo
- [x] F. README, status, decisions; gates (table below)

## Order of writing

The node files were written before the new node tests, not after: the tests
could not compile against the old `Node` (`SessionRow`, `FullSeed`). In its
place each new behaviour was mutated out of the code and the tests seen to
fail (table in the session log).

## Gates to run at the end

`CARGO_TARGET_DIR=/Users/bobbymeher/Documents/PQP/target/m7-node`:
`cargo test` and `clippy` of `cairn-core` with `pairing` and with
`pairing,test-hooks`; `make conformance MILESTONE=f0|m3|m4a|m4b`;
`--test m2_heap_scan`; `make accept-smoke`; `make demo`; bare-metal builds;
the four `oracle.sha256`; `make verify` once, in the background.

## Open finding M7-F1 (not caused by this slice; needs a ruling)

`make accept-smoke` fails: cell 40% bursty, seed 4008, `ProbeNotDelivered`
from I; the other 799 conversations are clean. Cause: a RESYNC and the message
released with it leave together. If the radio swaps them, the message opens
first and moves b to its block; the RESYNC's entry is then at or below the
window floor (line 604) and is dropped (M-03). In the drain of this seed all
four of R's RESYNCs are swapped, so I never learns that it is two blocks ahead
(rule (g)) and R, which cannot open I's frames, never hears it. By the rules it
ends at the send cap (240 blocks), whose RESYNC travels alone (not tested). The frozen spec and
the M3 oracle fix this behaviour; the same script fails at `2d44889`
(`rule_b.rs`, ignored test). Neither the check, the drain nor the window was
changed. Options for a ruling: accept as latency and run the drain in order;
a node that spaces a RESYNC from its message; a v0.4 window that keeps the
entry of the current block's RESYNC until it is used.

Measured at `2d44889` (its own driver and checker): the same cell of
`accept-smoke` (200 conversations, seed 4000) also exits 1, with the same single
violation, seed 4008. The gate was red there before this slice.

Rate, measured: 1,000 conversations of the 40% bursty cell, seeds 50000 to
50999, same checker. `2d44889`: 8 conversations with `ProbeNotDelivered` (and
nothing else). This branch: 3 (50055, 50243, 50726; nothing else), all three
among the 8. Only seed 4008 was traced to its cause; that the three others have
the same cause is inferred from the same violation and not traced.

## Gates, run at c9b2016 (documents only changed afterwards)

| Gate | Exit | Result |
|---|---|---|
| clippy cairn-core: no feature, `pairing`, `pairing,test-hooks`; accept, wallet-link, sim | 0 | |
| cairn-core tests, `pairing` | 0 | 171 passed, 1 ignored |
| cairn-core tests, `pairing,test-hooks` | 0 | 255 passed, 2 ignored |
| bare-metal workspace; cairn-core `pairing` | 0 | |
| conformance f0, m3, m4a, m4b | 0 | 47, 76, 37, 54 passed (m4b 1 ignored) |
| `m2_heap_scan` | 0 | 5 passed |
| `oracle.sha256` f0, m3, m4a, m4b; `check_protected.py` | 0 | |
| `make accept-smoke` | **2** | 1 of 800, seed 4008, M7-F1 |
| `make demo` | 0 | |
| `make verify` at `72c5d5b` | 0 | run once |

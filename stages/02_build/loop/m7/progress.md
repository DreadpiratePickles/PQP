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
- [ ] E. cairn-accept: step count, violation, smoke, demo (written; run it)
- [ ] F. README, status, decisions (written); gates (below)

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

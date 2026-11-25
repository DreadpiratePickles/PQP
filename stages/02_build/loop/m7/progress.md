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
- [ ] A. `establish_full_as`, `load_served`, `on_frame_shared`, `holds_tag`
- [ ] B. `Node` on the new API (boot, install, carrier, send, tick, sessions)
- [ ] C. legacy calls behind `test-hooks`; removed items removed
- [ ] D. new node tests (task item 5)
- [ ] E. cairn-accept: step count, violation, smoke, demo
- [ ] F. README, status, decisions; gates

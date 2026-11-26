# M7: legacy session calls, callers and what happens to each

Made before any code change, at `2d44889` (2026-11-25), by reading every call
site (`grep` by name, then the line). "Frozen" means a file listed in an
`oracle.sha256` (f0, m3, m4a, m4b) or an existing protected conformance test
(`m2_heap_scan.rs`); neither is edited. "Unfrozen" is every other test.

| Item | Callers in `src` | Unfrozen tests | Frozen tests | Decision |
|---|---|---|---|---|
| `Session::establish` | none | `m2_support`, `epoch0`, `review_m2` | `f0/{codec,halt,support}`, `m3/support`, `m2_heap_scan` | stays, `test-hooks` only |
| `Session::establish_ratcheted` | none | `review_m2`, `kept_derivations` | `f0/support` | stays, `test-hooks` only |
| `Session::reload` | `node.rs` | `m2_support`, `review_m2`, `rule_b`, `m4b_session`, `m4b_review` | `m4b/halt`, `m2_heap_scan` | stays, `test-hooks` only |
| `Session::send` (legacy) | `node.rs` | `m2_support`, `m2_*`, `epoch0`, `review_m2*`, `kept_derivations`, `rule_b`, `m4b_session`, `m4b_review` | `f0/{commit,halt}`, `m2_heap_scan` | stays, `test-hooks` only |
| `Session::recv` (legacy) | none (its inner `receive` is the node's) | as `send` | `f0/{commit,halt}`, `m2_heap_scan` | stays, `test-hooks` only |
| `Session::take_resync` | `node.rs` (3) | `review_m2`, `review_m2_fix`, `rule_b`, `m2_send_and_state` | `f0/{commit,halt,resync}`, `m3/session` | stays, `test-hooks` only |
| `legacy_commit`, `legacy_point`, `defer`, field `deferred`, `Receipt::staged` and its branches | the calls above | none | none by name (reached by the calls above) | stay with them, `test-hooks` only |
| `SessionSeed` (type) | `node.rs`, `wiring.rs`, `pairing/mod.rs` | constructors above; `node_support`, `wiring_*`, `pairing_e2e`, wallet-link | constructors above | the type stays: `lib.rs` is frozen and re-exports it in every build. Nothing in a normal build takes or makes one |
| `Session::send_check` | `send_message`, legacy `send`, `node.rs` | none | none | kept (it is `send_message`'s step 1), no longer called by the node |
| `Session::set_status` | none | several | `m3/cap` | kept; not called by the node |
| `Session::expands`, `Session::tick`, `next_send_position`, `diagnostics`, `transcript_hash` | new API too | several | several | kept, not legacy |
| `Session::establish_with_status`, `Session::establish_as` | `node.rs` | none | none | **removed**; `establish_full_as` takes their place |
| `Session::mark_hello` | `node.rs` | none | none | **removed** (it was a no-op from M3) |
| `Session::candidate_count` | `node.rs` | none | none | **removed**; `holds_tag` takes its place |
| `Session::receive` (pub(crate)) | `node.rs`, `recv` | none | none | **removed**; its body is inside the gated `recv` |
| `pairing::LaterSecrets`, `NewSession::into_parts`, `From<NewSession> for SessionSeed` | `wiring.rs` | `pairing_e2e` | none | **removed**; `NewSession::take_seed` makes a `FullSeed` |

`test-hooks` is the only feature used. A normal build (bare metal, `cairn-accept`,
`cairn-wallet-link`) contains none of the gated items.

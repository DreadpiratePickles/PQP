# L3 measure: HSR-1 stale stack on Output pushes that are not built over wiped stack

Worktree: `wt-red` (branch `pqp/r67-audit`). Cargo target: `scratchpad/target-red`. Host: aarch64. Date: 2026-11-29.

No production code was edited. The only diff is an append to `conformance/tests/m2_heap_scan.rs` (after the boot unit) and an append to `conformance-pairing/tests/pairing_heap_scan.rs` (after the last existing unit). `cargo fmt --check` is clean for both manifests.

A unit that passes in every mode below is **not reproduced**. Nothing was forced to fail.

## Table

| Unit | (a) default `cargo test` | (b) `--release` | (c) `CARGO_INCREMENTAL=0` |
|---|---|---|---|
| `receive_outputs_keep_no_stale_stack_at_any_offset` | PASS | PASS | PASS |
| `send_outputs_keep_no_stale_stack_at_any_offset` | PASS | PASS | PASS |
| `tick_outputs_keep_no_stale_stack_at_any_offset` | PASS | PASS | PASS |
| `install_outputs_keep_no_stale_stack_at_any_offset` | PASS | PASS | PASS |
| `wiring_outputs_keep_no_stale_stack_at_any_offset` | PASS | PASS | PASS |

No failing shifts in any cell. **Not reproduced** for all five units, in all three modes.

Commands (from `wt-red`, `CARGO_TARGET_DIR` set as above, `--locked`, `--test-threads=1`):

- (a)(b)(c) for the four `m2_heap_scan` units: `cargo test --manifest-path conformance/Cargo.toml --test m2_heap_scan outputs_keep_no_stale_stack_at_any_offset -- --skip boot_status_outputs`, plus `--release` for (b), plus `CARGO_INCREMENTAL=0` for (c).
- (a)(b)(c) for the pairing unit: the same three with `--manifest-path conformance-pairing/Cargo.toml --test pairing_heap_scan wiring_outputs_keep_no_stale_stack_at_any_offset`.

Result lines:

- m2 (a): `ok. 4 passed; 0 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.13s` (binary `debug/deps/m2_heap_scan-5d053c0710330818`)
- m2 (b): `ok. 4 passed; 0 failed; 0 ignored; 0 measured; 22 filtered out; finished in 0.08s` (`Finished release profile [optimized]`)
- m2 (c): recompiled `cairn-core` and `cairn-conformance`, then `ok. 4 passed; ... finished in 0.13s` (binary `debug/deps/m2_heap_scan-128c8188b7ab2f7a`, distinct from the (a) binary)
- pairing (a): `ok. 1 passed; 0 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.77s` (binary `pairing_heap_scan-ad5f4be767e3ba06`)
- pairing (b): `ok. 1 passed; ... finished in 0.25s` (`Finished release profile [optimized]`)
- pairing (c): recompiled `frodo-kem-rs` and `cairn-conformance-pairing`, then `ok. 1 passed; ... finished in 0.56s` (binary `pairing_heap_scan-7db99176e70464cb`)

## What each unit ran

The plant is `leave_on_stack_at` for shifts `0..32`, the call runs inside `freed_blocks_holding`, and the returned outputs are dropped inside a second `freed_blocks_holding`. The m2 needle is `x_0` of run 0, the same bytes the boot unit plants (`run_secrets(0)`). The pairing file has no `leave_on_stack_at` in its copied allocator, so the append adds one and plants a non-secret marker `[0xA0 + n for n in 0..32]`, needling the first 16 bytes.

1. **receive.** Per shift: I installed Paired and R Pending; measure `r.on_carrier` of I's hello, which must contain an `Output::Status` (R's promotion; the fixtures reach this, and the assertion passed). Then the capability exchange and one 3-byte `send`; measure `r.on_carrier` of that frame, which must contain an `Output::Deliver` (assertion passed).
2. **send.** Per shift: `install_both` (hello settled, capability gate open), then `i.send` of a 2-byte body, which must contain an `Output::Carrier` (assertion passed).
3. **tick.** Per shift: hello settled onto R and the replies back to I, then `i.tick(0)`, which must contain an `Output::Carrier` or an `Output::Status` (assertion passed). This is before the capability exchange, so the release is I's owed statement.
4. **install.** Per shift: `i.install_session(run_seed(I, 0), Paired)`, which must contain an `Output::Status` (assertion passed). That return is `shown(peer, show)` plus, for a Paired initiator, the hello `Output::Carrier`.
5. **wiring.** Per shift: a fresh `party(81, 510_000)`, role I, `phone.pair_start` in optical mode, then `node.on_controller` of that PAIR_START. The outputs must contain an `Output::PairingLink`, `Output::Controller`, or `Output::Status` (assertion passed). PAIR_START goes through `drive` into `carry_one`, so the `Output::PairingLink` arm at `wiring.rs` `SendFlight` (the push near line 665) is on this path.

## Not reached, and why

- **K-04 / oversize, and a capability refusal.** `send` before the gate returns `CoreError` and no frame. An oversize frame is not built by any helper in `m2_heap_scan.rs`. No source change was made to reach them. The status half of unit 1 is the hello promotion, which the fixtures do reach.
- **Other `carry_one` arms and `status()` refusals** (`wiring.rs` near 311, 684, 700, 702, 706). One fresh PAIR_START does not take `SavePaired`'s Failed push, `SendHello`'s `PairingLink` plus `Carrier`, or `Fail`'s `status()`. A refusal `status()` needs a bad controller message or no role. The card asked for one controller step the fixtures reach. The later ceremony is reachable from `run()` in the same file; it was not given its own unit.

## Existing units, mode (a)

- `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`: `ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.58s`, on the mode-(a) binary `m2_heap_scan-5d053c0710330818` (the boot unit included).
- `cargo test --manifest-path conformance-pairing/Cargo.toml --locked --test pairing_heap_scan`: `ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.13s`, on the mode-(a) binary `pairing_heap_scan-ad5f4be767e3ba06` (the six secret-free pairing units included).

## Build note

`conformance/` and `conformance-pairing/` are their own workspaces. Each sets `[profile.test.package."*"]` and the package itself to `opt-level = 2` (`conformance/Cargo.toml` lines 39-43, `conformance-pairing/Cargo.toml` lines 26-30). Cargo's finish line still says `unoptimized + debuginfo`, because the base `[profile.test]` in those workspaces is the compiler default and the package override is what the units compile with. The full `m2_heap_scan` file, including the stepped-session units, finished in 1.58s, which is the optimised profile those manifests describe. Mode (b) printed `Finished release profile [optimized]`.

## Reading

These passes do not close the class. The same scanner, before the boot fix, missed the leak in the default incremental profile because the plant did not survive into the slot the `Output` was built in, and caught it under `CARGO_INCREMENTAL=0` and `--release`. Here all three modes pass at `on_carrier`, `send`, `tick`, `install_session`, and one PAIR_START. That is "not reproduced" at these calls under this codegen. It is not a measurement that the unused tail is wiped.

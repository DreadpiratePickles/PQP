# Heap scan, rows unit: finding HSR-1 (2026-11-28)

One AI debugging session wrote this. No human cryptographer has seen it, and
nothing here is a security claim. Branch `pqp/heap-scan-rows`, from
`origin/P=QP` at `ce46d81` (after pull requests 62 and 63). Toolchain rustc
1.99.1, host aarch64-apple-darwin. Placeholders: `T` = `cargo test
--manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`.

**Status: root cause established (class (b)); fixed on this branch (section 7); the wider class is open (section 9).**

## 1. Symptom

`T m7_loaded_rows_keep_no_secret_of_each_other` fails in the test profile with
`CARGO_INCREMENTAL=0` and passes in the default (incremental) test profile, in
`--release`, and in CI (`make verify`, Linux). The other 20 units pass in every
mode.

```
rows: freed blocks holding a copy: [("S_0", "before the drop", [256]), ("B_init", "before the drop", [256]), ("x_0", "before the drop", [256])]
```

Note: the conformance package's test profile is `opt-level = 2` for every
crate (`conformance/Cargo.toml`, N25), so "debug" here means opt-level 2 with
debug assertions, not opt-level 0.

## 2. Step 1, reproduction

| Command | Result |
|---|---|
| `CARGO_INCREMENTAL=0 T m7_loaded_rows…` (3 runs) | exit 101, 3 of 3, the message above |
| `T m7_loaded_rows…` (default) | exit 0 |
| `T --release m7_loaded_rows…` | exit 0 |
| `CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_CODEGEN_UNITS=256 T m7_loaded_rows…` | exit 101, same message |
| `CARGO_PROFILE_TEST_CODEGEN_UNITS=16 T m7_loaded_rows…` (incremental) | exit 0 |

So the number of codegen units is not the property that matters; incremental
compilation itself changes the code generated for the boot path (its
partitioning and inlining), and with it which stack slots the node's
temporaries use. `RUSTFLAGS=-C opt-level=1` was not tried: it rebuilds every
dependency and the codegen-unit runs already showed the result is a matter of
layout (section 5).

## 3. Step 2, the block

A temporary hook in the test's allocator (not committed; removed) captured,
for 256-byte blocks, a backtrace at allocation and at free, and dumped the
first freed block that held the needle.

- **Allocated** by `Vec<cairn_core::node::Output>::push` → `grow_one`, in
  `Node::load_rows` at `crates/cairn-core/src/node/rows.rs:82`
  (`outputs.push(shown(peer, Status::Pending))`), called from
  `Node::boot_with_audit` (`node.rs:301`, `node.load_rows(&mut outputs)`).
  It is the `outputs` vector `Node::boot` returns: capacity 4, 64 bytes per
  `Output`.
- **Freed** when the test's `scan_node` drops the outputs `boot` returned.
- **Contents** (`CARGO_INCREMENTAL=0`, the scan for `S_0` of run 0, needle at
  offset 40). Each 64-byte element is `Output::Status { peer: Some(fp),
  status: Pending }`: tag `02`, status `0a`, one padding byte, `Some` `01`,
  the 32-byte fingerprint (`61…`, `62…`, `63…`). The variant uses 36 bytes;
  bytes 36 to 63 belong to no field of it.

```
element 0  02 0a d7 01 61×32 | e5 ec f3 fa 21 28 2f 36 3d 44 4b 52 59 60 67 6e 75 7c 83 8a 91 98 9f a6 ad b4 bb c2
element 1  02 0a 00 01 62×32 | 01 00 00 00 e0 16 71 6b 01 00 00 00 59 60 67 6e 75 7c 83 8a 91 98 9f a6 ad b4 bb c2
element 2  02 0a 00 01 63×32 | (as element 1, with the same S_0 tail)
element 3  zeros (unused capacity)
```

`21 28 2f … 8a` is `S_0` of run 0 (`test_key(0x21)`, bytes 0 to 15), preceded
by the last 4 bytes of the previous copy (`e5 ec f3 fa`): the 28 unused bytes
of element 0 are a 28-byte window of the copies `leave_on_stack` planted.
Elements 1 and 2 hold 16 bytes of `S_0` (bytes 8 to 23) behind 12 bytes of
other stale stack.

## 4. Step 3, classification: (b)

The block never held a secret the code put there on purpose. `Output::Status`
is built in a stack slot and moved into the vector's buffer as a whole 64-byte
value; safe code writes only the variant's 36 bytes, so the move takes with it
whatever the slot held before: here the copies the test planted in the dead
stack below the call of `Node::boot`. The buffer is then freed unwiped by the
caller. Install already wipes the stack before its outputs are made
(`Node::install`, "the outputs made below have unused bytes of their own
(M7R-4)"); boot did not.

It is not (c): the block is the node's own `outputs` vector, the allocator only
zero-fills and reads, and with the planting disabled (`DBG_NOPLANT`, temporary)
the same block under `CARGO_INCREMENTAL=0` held no needle.

It is not only the test's planting. The same temporary hook, in the **default
incremental build with the planting disabled**, shows in all 9 scans the same
tails:

```
element 1  … 11 00 11 00 84 03 00 00 04 01 00 00 | a1 a8 af b6 bd c4 cb d2 | 00×8
element 2  … 11 00 11 00 84 03 00 00 04 01 00 00 | a2 a9 b0 b7 be c5 cc d3 | 00×8
element 0  … 11 00 11 00 84 03 00 00 04 01 00 00 | e1 32 00 c1 5b 44 66 37 e1 46 54 1c dc 24 d1 08
```

`a1 a8 … d2` is bytes 2 to 9 of `x_0` of row 0 (`test_key(0x93)`), in the
output of row 1; `a2 a9 … d3` is bytes 2 to 9 of `x_0` of row 1 (`test_key(0x94)`),
in the output of row 2. Nothing planted these: they are what loading the
previous row left on the stack. The scan's needle is 16 bytes, so these 8-byte
pieces are below what it can see. The 16 bytes of element 0 are of unknown
origin (they match no test key; whether they are key material was not
determined).

In `--release` (planting on) the tails hold 20 to 28 bytes of the planted
secret in every scan, at a phase that splits its first 16 bytes across the
element boundary, for example `75 7c 83 8a … e5 ec f3 fa 21 28 2f 36 3d 44 4b 52`
(bytes 12 to 31 then 0 to 7 of `S_0`).

## 5. Step 4, since when

Under `CARGO_INCREMENTAL=0`:

| Commit | Result |
|---|---|
| `ef0b6db` (before U5) | FAIL |
| `a8f190a` (pull request 56) | FAIL |
| `dc36298` (pull request 58) | FAIL |
| `1f66b56` (pull request 62) | FAIL |
| `ce46d81` (pull request 63) | FAIL |
| `0483deb` (the unit added, M7R-4 fix) | PASS (default build: PASS) |

Bisected along first parents: `80765eb` PASS, `3c00981` (pull request 50,
`pqp/u2-m7`) FAIL; inside that branch, `0483deb` PASS and its child `13edd55`
("fix(node): M7R-1 to M7R-3") FAIL with the same message. `13edd55` adds two
`bool` fields to `Row` and changes `rows.rs` by 8 lines, none of them on the
output path: it changed the frame layout of the boot path, not what is built.
The defect was present at `0483deb` too; there the planted copies did not line
up with a tail.

## 6. Step 5, why the other modes passed

The scan sees the defect only when a planted 32-byte copy places its first 16
bytes wholly inside the 28 unused bytes of an element. The copies repeat every
32 bytes, so that happens for 13 of the 32 possible alignments of the
temporary's slot relative to the plant, and the alignment is a property of the
frame layout: incremental or not, inlining, which slots are reused.

- Non-incremental test profile: an aligned window, found.
- Release: 20 to 28 bytes of each secret in the block, at a non-matching phase.
- Default incremental: the slot is overwritten by other locals before the
  push; what is left are 8-byte pieces of the previous row's real `x_0`.
- CI (Linux): not measured here; its layout differs again.

So the three passes are not evidence that the block is clean. The new unit of
section 7 (the fix) plants the copies at all 32 byte offsets: before the fix it fails in
the non-incremental profile (13 offsets) and in `--release` (13 other
offsets), and passes in the default build only because there the plant does
not survive to the slot.

## 7. Fix

**Test first** (`c01b49b`, `test(heap-scan)`): a new unit
`boot_status_outputs_keep_no_stale_stack_at_any_offset` in
`conformance/tests/m2_heap_scan.rs` (existing units unchanged). It installs the
three Pending rows, plants `x_0` of run 0 in the dead stack starting at each
of the 32 byte offsets (`leave_on_stack_at`), boots, and scans the boot and
the drop of its outputs. Before the fix: FAIL with `CARGO_INCREMENTAL=0`
(offsets 0 to 8 and 28 to 31) and FAIL in `--release` (offsets 12 to 24);
PASS in the default build (section 6). The rows unit is the failing test
under `CARGO_INCREMENTAL=0`. The scan's positive controls
(`m7_scan_finds_a_stale_copy_beside_a_wiped_secret`,
`outbox_scan_finds_a_dropped_body_copy`) pass unchanged, and the new unit's
red runs are the planted-leak check: the same scan finds this block.

**Fix** (`fa15b9b`, `fix(core)`): `crates/cairn-core/src/node/rows.rs` gains
`push_shown(outputs, peer, status)`, which calls `scrub_stack()` (the existing
16 KiB wipe of `session/place.rs`) and then an `#[inline(never)]`
`push_built` that builds the `Output::Status` and pushes it. Both are called
from one frame, so the value is built in a frame that lies in the bytes just
wiped, whatever earlier calls or the previous row's load left there. This is
the argument `Node::install` and `place::fresh` already rest on; it holds for
any layout as long as `push_built`'s frame is under 16 KiB. It is used for
every status output of `load_rows` (7 sites), `refuse_row`, `show`, and the
`RngError` of `Node::boot_with_audit` (`crates/cairn-core/src/node.rs`).
Diff: `rows.rs` +25 −8, `node.rs` +1 −4. No output, record or behaviour
changes: the same values are pushed in the same order. No file of an oracle
hash list is touched (`node.rs` and `node/rows.rs` are in none), so nothing is
re-hashed. Cost: one 16 KiB wipe per status output, at boot about one per
loaded row.

After the fix, the temporary hook shows the tails of the boot's outputs as
zeros (default build, no planting) or as pointer-sized values written by
`push_built`'s own frame (`CARGO_INCREMENTAL=0` and `--release`, planting on);
no byte of a planted or a row's secret in any of the 9 scans of each mode.
Those pointer values are heap or stack addresses, not secrets.

**Gate** (`verify` commit): `make verify` runs the heap scan a third time,
with `CARGO_INCREMENTAL=0` (one Makefile line). Measured on this host: about
13 s the first time (cairn crates and the test rebuilt without incremental
compilation), about 1.5 s per run once both builds are cached; each layout is
kept beside the other in `conformance/target`.

**Gate results**: see section 10.

## 8. What a device seized in the field could have given up

Bounded, and not overstated: the boot's output vector is freed right after
boot, and its tails carry whatever the dead stack held where the temporaries
were built. On this host, in the default build and with no planting, those
bytes included 8 of the 32 bytes of the previous row's `x_0` (R's pairing
secret, held until its first ratchet step) per loaded Pending row. A freed
heap block is readable until reused, by anyone who reads RAM. Whether the same
happens on the riscv32 target, with its own layout, was not measured (there
pointers are 4 bytes, so an `Output` is smaller and a `Status` leaves fewer
unused bytes, by reading of the type, not measured); a real
device has no planted stack, but what boot's frames overlap on a warm reset
(RAM keeps its contents) or what the preceding rows' decoding leaves is real.
No full key was observed in that block in a run without planting.

## 9. Open

- The class is wider than this block: every `Output` the node pushes after
  secret-handling work (`on_carrier`, `tick`, `send`, the wiring, and the one
  `StoreError` after `poll_resync` in `Node::install_scrubbed`) is built the same
  way outside `push_shown`, and `Status` leaves 28 unused bytes,
  `Carrier`/`Deliver` about 7. Not measured; the fix covers the boot path and
  `show`. Options: route every status push through `push_shown` (a wipe per
  output on the receive path), or give the caller a wrapper that wipes the
  vector's buffer on drop (an API change for every caller).
- The 16 unidentified bytes of element 0 in the default build before the fix.
- Pieces shorter than 16 bytes are below the scan's needle, so the default
  build's 8-byte pieces of `x_0` are seen only by the temporary hook, not by a
  committed unit.
- The riscv32 target's layout is not measured; CI's Linux layout is not
  instrumented.
- The holding is still by measurement plus the wiped-frame argument, as for
  `place.rs`: what a compiler does with absent bytes is its own choice.
- `cargo clippy` on the conformance package (not part of `make verify`) fails
  before and after this branch on two existing lints (`record_bounds.rs:260`,
  `m2_heap_scan.rs` `leave_on_stack`); the new code adds none.

## 10. Gates

At `51f782a` (fix and Makefile line), this host:

| Command | Exit | Result |
|---|---:|---|
| `CARGO_INCREMENTAL=0 T` | 0 | 22 passed (the rows unit and the new unit included) |
| `T` (default) | 0 | 22 passed |
| `T --release` | 0 | 22 passed |
| `cargo test -p cairn-core --features pairing,test-hooks --locked` | 0 | 318 passed, 0 failed |
| `make conformance-done` | 0 | reader tests; c7 12, c8 25, c9 23, f0 47, m1 23, m3 76, m4a 37, m4b 54, s1a 27 done units pass |
| `shasum -a 256 -c stages/02_build/loop/<m>/oracle.sha256` for c7, c8, c9, f0, m3, m4a, m4b, s1a | 0 each | OK |
| `make accept-smoke` | 0 | 4 cells of 200 conversations, 0 with violations |
| `cargo fmt --check`; `cargo fmt --manifest-path conformance/Cargo.toml --check` | 0; 0 | |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, and the `cairn-core` lines with `pairing` and `pairing,test-hooks` | 0 each | |
| `make verify` (default build) | 0 | includes the new `CARGO_INCREMENTAL=0` line |
| `CARGO_INCREMENTAL=0 make verify` | 0 | the whole gate in the non-incremental layout |

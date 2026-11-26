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

## Finding M7-F1 (not caused by this slice): fixed by ruling R7-C7

Fixed by ruling R7-C7 (`stages/00_design/output/revision7_rulings.md`), adopted
before the cryptographer's answer; built on branch `pqp/c7-build` against the
frozen C7 oracle (`stages/02_build/loop/c7/progress.md`). Built and reviewed by
AI sessions only, no human cryptographer. Line 604 is read with
w = max(b, r + 1), so a RESYNC overtaken by data of its own block is still
accepted (and moves no position), and rule (g) does not act on a report older
than the one already acted on. The `overtaken` classification of
`cairn-accept` is removed: every conversation either delivers or is a
violation. The record below is the finding as it stood before the ruling.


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

## Fixes after the review (2026-11-25)

The review is `stages/03_verify/output/m7_node_review.md` (FAIL, M7R-4). Scope:
decisions.md, "the M7 review, and M7-F1", items 1 and 3. Not reviewed yet; no
human cryptographer. Not touched: the receive window (M7-F1; later fixed by ruling R7-C7, above).

**M7R-4.** Test first, commit `fb0ac08`: `m7_` units of
`conformance/tests/m2_heap_scan.rs` (installed, stepped, replaced, loaded,
refused; both roles; a positive control; `0483deb` adds loaded rows). At `fb0ac08` the five fail in both
profiles on the 5,680-byte boxed state and nothing else. They leave copies of the secret in 32 KiB of dead
stack before an install or boot, as the pairing derivations do: without that the old code
also passed, because a direct install leaves too little on the stack. Fix:
`session/place.rs` (blank state made in its box over wiped stack, filled in
place), `S_0` and `B_init` read where they lie, `x_0` swapped into place, the
seed boxed from the effects queue on. `Node::install` wipes once more before
its frame: an early form of the loaded-rows unit found 28 bytes of `x_0` in
the unused bytes of a 64-byte output list (a `Vec<Output>`).

Measured, host aarch64. Probe of the review (scratch, not committed), 22
pairing runs and six direct installs, 32-byte copies:

| | before (2a497b6), test / release | after, test / release |
|---|---|---|
| freed heap blocks | 0 / 0 | 0 / 0 |
| live, optical pairing (`S_0`, `B_init`, `x_0`) | 4, 4, 3 / 5, 6, 2 | 0, 0, 1 / 0, 0, 1 |
| live, sas pairing | 7, 7, 5 / 4, 4, 3 | 0, 0, 1 / 0, 0, 1 |
| live after 600 more messages, optical | 4, 4, 2 / 5, 6, 1 | 0, 0, 0 / 0, 0, 0 |
| live after 600 more messages, sas | 7, 7, 4 / 4, 4, 2 | 0, 0, 0 / 0, 0, 0 |
| dead stack, worst after any flight, optical | 18, 17, 15 / 19, 21, 10 | 5, 7, 3 / 5, 5, 2 |
| dead stack, worst after any flight, sas | 30, 33, 27 / 14, 16, 14 | 3, 5, 3 / 2, 1, 2 |
| dead stack after a direct install, worst of the six | 1, 1, 5 / 1, 1, 5 | 0, 0, 0 / 0, 0, 0 |
| stack depth of an install | 30.6 KB / 30.1 KB | 17.7 KB / 17.7 KB |
| stack depth of a whole pairing | 66.1 KB / 66.7 KB | 65.9 KB / 66.3 KB |

The 1 live `x_0` is R's own until it is spent. A replacing pairing ends the same. Where flight 4 is dropped or
R's save fails, I keeps its one `S_0` and `B_init` in its running pairing
(legitimate: it waits for flight 4). What remains, not claimed away: the dead
stack rows above while a pairing runs (S_0 and B_init on both sides, until
later calls or the install overwrite them), copies shorter than the scan
(16 bytes in the units, 32 in the probe), registers, and the target.

The units also pass with `cairn-core` at opt-level 0, 1, "s" and "z". Mutants:
without the two wipes the units fail at 2 and in release; without only the one in `fresh`,
`loaded` and `rows` fail (not at opt-level 0). They do not tell `put` (absent
values written as a tag only) or the field-wise load from plain assignment, or
the wipe in `install` from none: those rest on the argument in the code.

**Not reachable from conformance.** `pairing` (its manifest and lock are
frozen): optical and sas pairing and the replacing store calls are measured by
the scratch probe only; the conformance unit replaces by deletion and a new
install. For the maintainer: enabling `pairing` there needs the owner.

**M7R-1.** `Row::promotion_owed`: set after the table commit, output once by the next `tick`
or successful `send` (at once in a receive), dropped with the row. Order is commit, then
output. **M7R-2.** `release_next_held` drops a held frame of a halted session.
**M7R-3.** `poll_row` shows `StoreError` for a refusal that wrote nothing, once
per row until a poll of it succeeds; a stopped store stays silent as before.
The three reproductions failed by assertion at 2a497b6 and now run with their
assertions unchanged; three tests added beside them.

**Rulings for the maintainer.** (1) M7R-1 keeps the outputs for a later call
instead of checking the send first, because a send can also fail at its own
commit. (2) "Once" in M7R-3 is per row, until a poll of that row succeeds.
(3) `scrub_stack` is 16 KiB, not the review's 64 KiB: it has to cover the frame of the blank
builder only (compile-time check: at least two states).

# C7 (a RESYNC overtaken by data of its own block, ruling R7-C7): oracle progress

Ruling: `stages/00_design/output/revision7_rulings.md`, section "R7-C7" (adopts proposal C7 of `docs/spec/proposals/v0.4-simplification.md`). Line 604 of `docs/spec/cairn-wire-v0.3.md` is read with w = max(b, r + 1); nothing else in §7.6 changes.
Branch `pqp/oracle-c7`, cut from `pqp/u2-m7` at `1a2391a82be658c26dbd539de7e15249ed2ad2b0` (the ruling's commit); that commit is the checklist baseline.
Written by an oracle session that does not implement. No `crates/` file, `conformance/src/` file, frozen specification, `tests/vectors/` file or existing test is changed. This oracle adds files only.

## What was written

- 10 units: the nine the ruling names, and `c7-cap-liveness-reorder-small`, the reorder search the ruling asks the M3 liveness search to gain. `conformance/tests/c7.rs` holds one-line wrappers; the bodies are in `conformance/tests/c7/units.rs` (the nine) and `conformance/tests/c7/search.rs` (the search).
- The M3 fixtures `m3/support.rs` and the M3 reference model `m3/model.rs` are reused read-only through `#[path]` (as M4b reuses M3's). Every constant comes from the specification through `support`; keys, entries and tags are derived by the test from §7.2, line 595 and §9.1. There are no known-answer values, so no script is needed.
- `rules.tsv` (10 rule units) and `checklist.json` (10 units, all `pending`), generated with
  `python3.11 scripts/gen_checklist.py m7 --baseline 1a2391a82be658c26dbd539de7e15249ed2ad2b0 --rules stages/02_build/loop/c7/rules.tsv`, with `milestone` then set to `c7`. The generator accepts only m1 to m7, and m7 adds no table units, so this gives exactly the rule units. No script was changed.
- `oracle_files.txt` (4 paths; `checklist.json` left out, as for M3) and `oracle.sha256`.

Run: `make conformance MILESTONE=c7` (or `cargo test --manifest-path conformance/Cargo.toml --locked --test c7`). `make verify` runs only the conformance formatting check and `spec_reader`, so it stays green; `make conformance-done` runs only `done` units, so the red units do not affect it.

## Units, and their state against the baseline

| Unit | Baseline | Why |
|---|---|---|
| `c7-resync-after-data-of-its-block-is-accepted` | fails | `WindowTags::build` at b = 1, r = 0 holds 256 tags, not 257: block b is missing |
| `c7-late-resync-moves-no-position` | fails | the overtaken RESYNC(2) at b = 2 is `Reject(M03)` |
| `c7-older-report-changes-nothing` | fails | the overtaken RESYNC(1) is `Reject(M03)` |
| `c7-late-resync-plaintext-delivered-once` | fails | the overtaken RESYNC(1) is `Reject(M03)` |
| `c7-resync-before-its-block-is-recognised-once` | passes | unchanged behaviour (item 4, kept entry, R7-29) |
| `c7-resync-later-than-its-block-is-not-recognised` | passes | unchanged behaviour (item 5) |
| `c7-late-resync-after-reboot` | fails | the window rebuilt at load does not hold `resync_entry(b)` |
| `c7-two-carriers-interleaved-deliver` | fails | the first copy of I's hello RESYNC(1), overtaken by DATA (1, 0), is `Reject(M03)` |
| `c7-capped-sender-recovers-under-swap` | fails | the overtaken rule (f) reply is `Reject(M03)`; R stays capped |
| `c7-cap-liveness-reorder-small` | fails | the implementation's window starts at 2 at b = 1, r = 0 (R7-C7: 1) |

## The reorder search

The M3 search (`m3/liveness.rs`, `m3/model.rs`) is frozen under `ORACLE_m3`, and its harness hard-codes line 604 as written in `World::deliver` and `World::alive`, so a late RESYNC is never offered there. `c7/search.rs` is a new bounded search beside it, with the structure of the M3 one: the scaled constants of R7-02, both headroom tops, the M3 start states plus four reached through overtaken RESYNCs, every move sequence of at most 7 moves from each, and 600 seeded walks to block 5 x cap with a reorder phase. It differs in three points: the window floor is the backend's (for the implementation, read from `WindowTags::build`, checked to be exactly the fresh blocks w ..= top plus k, with w = max(b, r + 1)); a late RESYNC is an offered move; and every state must recover both in order (R7-02) and through a relay that holds each RESYNC until the next message frame of its sender (the reorder move).

Measured at oracle time (opt-level 2): the reference model with the C7 window passes at both headroom tops, 625,069 exhaustive states and about 47,000 walk states each, about 20 s per run. The control (line 604 as written) fails from the fresh start, "reordered: a direction is dead", and passes the in-order check from the same state: the reorder move is what finds it. The coverage floors in `search.rs` are about half of the measured values.

## Check of the oracle against a prototype (not committed)

To check that the red units ask for the ruling and nothing else, the oracle session applied the smallest C7 change it could write to `crates/cairn-core/src/resync/receiver.rs` (w = max(b, r + 1) in `WindowTags::build` and in `on_resync`'s floor), ran the suites, and restored the file (`git diff` empty afterwards). Results with the prototype: all 10 C7 units pass (the search at about 20 s per backend and headroom). Five frozen M3 units fail, because they encode line 604 as written; the C7 build has to retire or adjust them under the owner's grant of 2026-11-22, each with a named replacement here:

| Frozen M3 unit | What it asserts | Replacement |
|---|---|---|
| `m3-window-bounds` | w = max(b, r) + 1: no fresh tag of block b at b 10, r 0 | `c7-resync-after-data-of-its-block-is-accepted` |
| `m3-window-stops-at-last-block` | at b = 2^19 - 3 exactly two tags | same unit (the window now holds b too: three) |
| `m3-jump-walk-bound` | `WindowTags::build` costs at most window + 1 derivations | the bound becomes window + 2 (257 fresh tags plus k; "one more 4-byte tag per live chain") |
| `m3-reply-after-message-frame-is-fresh` | "the lost reply is below X's floor now": an overtaken reply is M-03 | `c7-capped-sender-recovers-under-swap` (it is now accepted and releases) |
| `m3-cap-liveness-trace-replay` | the M3 model (old window) predicts M-03 for a late RESYNC that the sessions now accept | `c7-cap-liveness-reorder-small` (the replay needs the M3 model's window changed, a frozen file) |

`m3-cap-liveness-exhaustive-small` still passes with the prototype (its harness never offers a late RESYNC). With the prototype, conformance f0 (47), m1 (23), m2 (12), m4a (37) and m4b (54, 1 ignored) pass. In the workspace, 8 tests of `crates/cairn-accept/tests/overtaken.rs` fail: they pin the `overtaken` classification (seed 4008 counted as `overtaken`), which the ruling removes ("every conversation either delivers or is a violation"); the C7 build retires them with the classification.

Two mutations of the prototype, each run against the nine session and machine units: the floor ignoring r (w = max(b, 1)) fails 6 of them; a late RESYNC that leaves k unset fails 6 of them. The prototype was restored after each run.

## Oracle freeze

**`ORACLE_c7` = `45704d6`** ("oracle(c7): units for ruling R7-C7, a RESYNC overtaken by data of its own block", 2026-11-25, on `pqp/oracle-c7`). `oracle.sha256` holds the 4 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/c7/oracle.sha256` must pass at every later tip. Not yet reviewed: a slice review of this oracle comes before the C7 build, as for M3 (Stage C).

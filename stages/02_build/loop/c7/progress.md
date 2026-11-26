# C7 (a RESYNC overtaken by data of its own block, ruling R7-C7): oracle progress

Ruling: `stages/00_design/output/revision7_rulings.md`, section "R7-C7" (adopts proposal C7 of `docs/spec/proposals/v0.4-simplification.md`). Line 604 of `docs/spec/cairn-wire-v0.3.md` is read with w = max(b, r + 1); nothing else in §7.6 changes.
Branch `pqp/oracle-c7`, cut from `pqp/u2-m7` at `1a2391a82be658c26dbd539de7e15249ed2ad2b0` (the ruling's commit); that commit is the checklist baseline.
Written by an oracle session that does not implement. No `crates/` file, `conformance/src/` file, frozen specification, `tests/vectors/` file or existing test is changed. This oracle adds files only. Round 2 (below) adjusts frozen M3 units under the owner's grant, as the ruling directs.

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

## Round 2: the oracle review applied (2026-11-26)

Review: `stages/03_verify/output/c7_oracle_review.md` (ACCEPT WITH CHANGES, C7O-1 to C7O-9), applied as the ruling's paragraph "Oracle review (2026-11-26) and how it is applied" says. Branch `pqp/oracle-c7-r2`, cut from `origin/pqp/u2-m7` at `9a05615132a0d661a86b16776671184bcf64842d`, the new checklist baseline (11 units, regenerated as above). Still tests only: no file under `crates/*/src` is changed.

Prototypes used (scratch copies, never committed):
- **C** (receiver only): the round 1 prototype, w = max(b, r + 1) in `WindowTags::build` and in `on_resync`'s floor.
- **C+g**: C plus the rule (g) gate of item 3 in `session/window.rs` `accept_fresh_resync`: a report of the sending epoch older than A (read before `on_peer_ack`) is not acted on.

The smallest correct change is C+g, not C: `c7-rule-g-ignores-older-report` fails on C.

### New and changed C7 units

| Unit | Today (`9a05615`) | C | C+g |
|---|---|---|---|
| `c7-rule-g-ignores-older-report` (new, C7O-1) | fails (the late RESYNC is M-03) | fails: at A = 7, R at block 8 releases F on the older report 6 | passes |
| `c7-older-report-changes-nothing` (comment only, C7O-7: "not owed"; codec state because no frame sequence is known to reach it) | fails | passes | passes |
| the other nine | as in round 1 | pass | pass |

`c7/search.rs` has a scope note (C7O-9): epoch 0 and the pure functions only. The equal report (C7O-8) is the A = 6 case of `c7-older-report-changes-nothing`.

### Frozen M3 units adjusted (C7O-2 to C7O-5; owner's grant of 2026-11-22, reason R7-C7)

Recorded as erratum part 6 in `stages/02_build/loop/m3/progress.md`.

| File | Unit | Reason | Today | C+g |
|---|---|---|---|---|
| `conformance/tests/m3/model.rs` | `m3-cap-liveness-trace-replay`, `m3-cap-liveness-exhaustive-small` | the model's window (`World::deliver`, `World::alive`) is w = max(b, r + 1), so the replay runs against real sessions again | fail | pass |
| `conformance/tests/m3/receiver.rs` | `m3-window-bounds` | w = max(b, r + 1); b leaves the "no tag" list; b + 256 jump, M-03 at b + 257 kept | fails | passes |
| `conformance/tests/m3/receiver.rs` | `m3-window-stops-at-last-block` | three tags at b = 2^19 - 3 (b held); top 2^19 - 1 kept | fails | passes |
| `conformance/tests/m3/receiver.rs` | `m3-jump-walk-bound` | bound window + 2 (257 fresh tags and k), exactly at b 5, r 0, k 3 | fails | passes |
| `conformance/tests/m3/session.rs` | `m3-reply-after-message-frame-is-fresh` | the M-03 line for the overtaken first reply removed (now accepted: `c7-capped-sender-recovers-under-swap`); the G9 check kept | passes | passes |

All of M3 on today's code: 71 pass, these 5 fail. With C+g: 76 of 76 pass.

### Accept replacements (C7O-6)

`crates/cairn-accept/tests/c7_delivers.rs` replaces the eight tests of `crates/cairn-accept/tests/overtaken.rs`, which the C7 build retires with the class (the builder retires them, not this oracle):
- `seed_4008_delivers_under_strict`: seed 4008 (40 % bursty, base seed 4000), and the other nine seeds of that 10-run cell, deliver with no violation. **Fails now** (`ProbeNotDelivered { from: 0 }`); passes with C+g. It carries `#[ignore]` because `make verify` runs workspace tests; the C7 build removes the ignore (run it with `cargo test --release -p cairn-accept --test c7_delivers -- --ignored`).
- `seeds_of_faults_a03_and_a16_deliver_under_strict`: the seeds that A03 and A16 broke under the class (2116, 4050; 1175, 2022, 3038, 3068, 3069, 3094, 4013, 4084) deliver. Passes now and with C+g.

Both read the run's violations directly, so no classification can excuse a conversation. Measured against the faults (planted on C+g, scratch): **neither A03 nor A16 is a violation at the accept level**. The four `accept-smoke` cells under `--strict` give 0 violations in 800 conversations for A03, A16 and the clean C+g alike. With C7 a frame overtaken in the drain is accepted, so neither fault loses a message there. The ask "A03 and A16 are violations, not overtaken" therefore cannot be met by an accept test; it is not blocked by the class, which is gone. At the unit level:
- A03 (rule (g) at 4 blocks behind) fails `m3-rule-g-peer-behind`, `m3-cap-liveness-trace-replay` and `c7-rule-g-ignores-older-report`.
- A16 (look-ahead lost when entry 0 was overtaken) survives M3 (76 pass), C7 as of `f994704` (11 pass) and the accept smoke cells. See round 3.

## Round 3: the owner of fault A16 (2026-11-26)

Coordinator's ruling: the C7 milestone owns A16. New unit **`c7-lookahead-kept-when-entry-0-overtaken`** (`c7/units.rs`), named here as the owner of A16. It pins the §7.5 look-ahead after a frame is overtaken by data of its own block: Y recognises the message frames of blocks b and b + 1, and the unused entries of the block it left are skipped keys, each used once.
- Part 1, message frames only, unchanged by R7-C7: entry 0 of block 2 is overtaken by DATA (2, 3), and entry 0 of block 3 by (3, 1).
- Part 2, R7-C7: RESYNC(4) is overtaken by DATA (4, 0). RESYNC(5) and entry 0 of block 5 are both overtaken by DATA (5, 2).

| Code | Result |
|---|---|
| today (`9a05615`) | fails at part 2: RESYNC(4) after DATA (4, 0) is `Reject(M03)`. Part 1 passes: that behaviour is unchanged, and only the late RESYNC needs R7-C7 |
| C+g | passes |
| C+g with A16 | fails: a DATA frame of the look-ahead block 3 is `Reject(M03)` |

A16 planted on C+g against the other suites, run once:
- conformance m1 (23), m1_rulings (30), m1_rulings_reads (4), m2 (12), m2_constants (10) and m4b (54, 1 ignored) all pass: none catches it.
- cairn-core with default features: all pass.
- cairn-core with `pairing,audit,test-hooks`: **`m2_receive::lookahead_recognises_block_b_plus_1_and_nothing_beyond` fails**. It passes on C+g without A16, and it is the only failure under `--no-fail-fast`. Its file is gated on `test-hooks`, which `make verify` builds (`cargo test -p cairn-core --features pairing,test-hooks`), so the gate already saw A16; the M7 fix review had run only the accept cells against it.

## Oracle freeze

**`ORACLE_c7` = `e6ee488`** (`e6ee4884b1702b9af73b5025f3837dadc3e1e00d`, "oracle(c7): c7-lookahead-kept-when-entry-0-overtaken, the owner of fault A16", 2026-11-26, on `pqp/oracle-c7-r2`). It supersedes `f994704` (round 2), which superseded `45704d6`. Checklist 12 units. `oracle.sha256` holds the 5 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/c7/oracle.sha256` must pass at every later tip. `ORACLE_m3` = `31d0197` (erratum part 6; no M3 file changed after it).

## Controller, 2026-11-26: the ignore on the seed 4008 test is lifted

The C7 build (`pqp/c7-build`, `95afc60`) passes every C7, M3, M4a, M4b and F0 unit and `make accept-smoke` with 0 violations in all four cells. `seed_4008_delivers_under_strict` passes with `--include-ignored`. The controller removed its `#[ignore]`, the one change the oracle writer left for the build (C7O-6), and re-recorded the hash of `crates/cairn-accept/tests/c7_delivers.rs` in `oracle.sha256`. No assertion changed. Ruling R7-C7 item 2 was corrected the same day: an equal report still lets the reply rules act (the build's reading, the prototype's, and the review's C7O-8); only a strictly older one is ignored.

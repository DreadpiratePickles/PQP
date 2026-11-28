# C8 (authenticated per-session capabilities, proposed ruling R7-C8): oracle progress

Ruling: proposed R7-C8, the last section of `stages/00_design/output/u5_capabilities_design.md` (plan unit U5, finding F3). It is not yet recorded in `stages/00_design/output/revision7_rulings.md`; the controller records it. Draft text: `docs/spec-drafts/v0.4/capabilities.md` (§7.8). The frozen `docs/spec/cairn-wire-v0.3.md` is not edited.
Branch `pqp/u5-design`, cut from `origin/P=QP` at `3c00981`. The design commit `88e9cf64a3800964f6dca262b70896d713a87273` is the checklist baseline.
Written by a design and oracle session that does not implement. No `crates/` file, `conformance/src/` file, frozen specification, `tests/vectors/` file or existing test is changed. This oracle adds files only.

## What was written

- 10 units, the ones the design note's section 12 lists. `conformance/tests/c8.rs` holds one-line wrappers; the bodies are in `conformance/tests/c8/units.rs`.
- The units drive real `Node`s through public API that exists today (`Node::boot`, `install_session`, `send`, `on_carrier`, `tick`, `medium`, `into_medium`; `seal_frame`, `open_frame`). Two fixtures: `World` (two paired nodes; the test carries and drops frames) and `Solo` (one node; the test plays its peer and seals DATA frames under entries it derives from the seed by §7.2 and §9.1). Every session stays at classical epoch 0.
- The new failure rows are read through the `Debug` form of `Output::Status` (`Capability(K02)`; R7-C8 item 8, design note section 10). That keeps the target compiling before the build; the builder must keep the names `Status::Capability` and `K01` to `K08`.
- Constants: from the frozen text through `cairn_conformance::spec` (§7.1 frame totals and frame types, §7.2 entry layout and entries per block, §2 chunk payload length, §11 chunk header, §12 profile table for the floor) and from the draft's tables with the same reader ("Frame: application message", "Frame: capability statement", "Application types", §7.8.3 constants). Profile limits come from `cairn_core::{FAST_LINK, MESHTASTIC, RETICULUM}`, which `m2_profiles_equal_tables` pins to §12. Nothing is read from the code under test. There are no known-answer values, so no script is needed.
- `rules.tsv` (10 rule units) and `checklist.json` (10 units, all `pending`), generated with
  `python3.11 scripts/gen_checklist.py m7 --baseline 88e9cf64a3800964f6dca262b70896d713a87273 --rules stages/02_build/loop/c8/rules.tsv`, with `milestone` then set to `c8`, as for C7. No script was changed.
- `oracle_files.txt` (4 paths, the draft included because the units read its tables; `checklist.json` left out, as for M3 and C7) and `oracle.sha256`.

Run: `make conformance MILESTONE=c8` (or `cargo test --manifest-path conformance/Cargo.toml --locked --test c8`). `cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles with no warning. `make verify` does not build this target; `make conformance-done` runs only `done` units. `python3.11 scripts/conformance_done.py --list c8` at the oracle commit: pass 0, not-implemented 0, fail 10, missing 0.

## Units, and their state against the baseline

Each fails at the first assertion that asks for R7-C8 behaviour:

| Unit | Baseline | First failure |
|---|---|---|
| `c8-sender-uses-floor-before-statement` | fails | I sends a 128-byte body (floor limit 127) before R's statement: today `Ok` |
| `c8-mismatched-profiles-deliver-or-fail-loudly` | fails | same, fast link to Meshtastic; later in the unit, today's 65,480-byte send releases frames Meshtastic drops |
| `c8-no-body-above-peer-stated-maximum` | fails | R's forged statement is delivered to the user as a body |
| `c8-replayed-statement-is-refused` | fails | the same |
| `c8-older-statement-is-refused` | fails | the same |
| `c8-incompatible-version-is-explicit-error` | fails | a version-0x00 statement is delivered (R9) |
| `c8-statement-survives-reboot` | fails | after the exchange I sends 411 bytes to Reticulum: today `Ok` (no envelope, own limit) |
| `c8-lost-statement-is-resent` | fails | I's install releases no statement |
| `c8-oversize-frame-is-loud` | fails | R delivers `00 68 69` for the user message `hi`: no envelope |
| `c8-invalid-statement-is-refused` | fails | a 17-byte statement is delivered |

## Check of the harness (not committed)

There is no prototype of the build: it is too large for an oracle check (design note section 13). To check that the fixtures themselves work, a temporary probe unit ran against today's code and was removed (the committed files are byte-identical to the ones hashed): a forged DATA frame is accepted and delivered; a frame I releases is read back with the derived entries, before and after a reboot (lease skip); the statement encoder and decoder round-trip and put the fields at the draft's offsets; two nodes pump, reboot on the same and on a new profile and deliver; the readers give floor 182 / 128 / 155 (MeshCore), floor user limit 127, resend interval 60,000 ms, application types 0x00 and 0x01, version, `wants_ack` and fragmentation bit 0x01, RESYNC 0x05, chunk maximum 249; an oversize frame at a held tag is silent today. All passed.

What the probe cannot show: that the later assertions of each unit are reachable and correct once the build passes the first one. The oracle review should read them against the draft, and the builder reports any assertion it believes the draft does not support instead of changing it.

## Notes for the builder

- Section 13 of the design note lists the existing tests the build changes, by category. Each adjustment needs the reason "R7-C8" and the c8 unit that replaces the old expectation, in the pull request (owner's grant of 2026-11-22).
- (Round 1; superseded by round 2, below.) Unit `c8-lost-statement-is-resent` pinned the timing of draft §7.8.5: I's statement came in the install outputs after the hello; nothing before the interval; one resend at it; a reply at the next poll whatever the timer; nothing once both are acknowledged. R's clock in that unit is kept away from R's own resend time so that a reply and a resend never coincide.
- Unit `c8-oversize-frame-is-loud` pins "shown once per peer until a frame from it is accepted" for K-04.

## Oracle freeze

**`ORACLE_c8` = `5dc6687`** (`5dc66874027681eda025fdb3292bdcad09e3f59b`, "oracle(c8): units for proposed ruling R7-C8, authenticated per-session capabilities", 2026-11-26, on `pqp/u5-design`). Checklist 10 units, all `pending`. `oracle.sha256` holds the 4 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/c8/oracle.sha256` must pass at every later tip. Not yet reviewed: the oracle review comes before the build.

## Round 2: the oracle review (C8O-1 to C8O-16) applied (2026-11-26)

Review: `stages/03_verify/output/c8_oracle_review.md` (ACCEPT WITH CHANGES; 0 High, 6 Medium, 10 Low), with its five probes from `origin/pqp/review-c8-oracle` (`b268426`) merged first. The controller's rulings and how each finding was taken are in the design note's "Round 2" table. The ruling stays proposed.

- **Design commit `b29008e`** (`b29008e5b90119cef883a379556200fee6b08a20`) is the new checklist baseline.
- **Units.** There are 20 (section 12 of the design note). The first is renamed to `c8-no-user-body-before-the-exchange`, because the floor-before-statement rule became the exchange gate K-09. The review's five probes are adopted as units. Two of them, `c8-resend-interval-doubles-to-ceiling` and `c8-refused-statement-acknowledges-nothing`, are rebased on "statements leave only at tick" (C8O-16). Five more units are new: `c8-statements-leave-only-at-tick`, `c8-acknowledged-rollback-moves-own-generation`, `c8-store-rollback-is-healed`, `c8-refused-long-frame-makes-statement-due` and `c8-old-build-peer-is-never-delivered`. The floor is read from three fixed draft constants (C8O-7) and cross-checked against the §12 MeshCore row.
- **API target** `conformance/tests/c8_api.rs`: 5 tests. It is outside the checklist and compiles only once the API of design section 10 exists; the slice review runs it. It is listed in `oracle_files.txt`, which now has 5 paths.
- **Checklist.** It was regenerated with `python3.11 scripts/gen_checklist.py m7 --baseline b29008e5b90119cef883a379556200fee6b08a20 --rules stages/02_build/loop/c8/rules.tsv`, then `milestone` was set to `c8`. It has 20 units, all `pending`.

**Evidence.**
- Baseline: `python3.11 scripts/conformance_done.py --list c8` gives pass 0, not-implemented 0, fail 20, missing 0.
- Build check: `cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles with no warning. `cargo fmt --check` passes on the conformance package.
- Prototype: the reviewer's throwaway prototype, updated to the round-2 rules (scratchpad `c8proto`, never committed; no pairing or derivation change), was run with the committed files. Results: c8 20 passed, c8_api 5 passed, f0 47 passed, m4b 54 passed with 1 ignored.

**F0 and M4b adjusted** for R7-C8 (C8O-13). The units and their one-line reasons are in `stages/02_build/loop/f0/progress.md` ("Fifth oracle correction") and `stages/02_build/loop/m4b/progress.md` ("R7-C8 adjustment"). Against today's code F0 does not compile and M4b fails 52 of 54, so `make conformance-done` fails for those two milestones until the C8 build lands (design note section 13).

**Re-freeze: `ORACLE_c8` = `fca4fd9`** (`fca4fd9bef66a9807a9a35c9e5275a7d9a5967de`, "oracle(c8, f0, m4b): round 2, twenty units and the API target; F0 and M4b adjusted for R7-C8", on `pqp/u5-design`). It supersedes `5dc6687`. `oracle.sha256` holds the 5 paths and checks clean. The oracle is not yet re-reviewed.

## Round 3: the delta review (C8O-17 to C8O-25) applied (2026-11-27)

Review: "Delta review of round 2 (2026-11-26)" in `stages/03_verify/output/c8_oracle_review.md` (ACCEPT WITH CHANGES; 0 High, 1 Medium, 8 Low), with the controller's rulings for C8O-19, C8O-20 and C8O-23 (each fail closed) and the bounded pairing-link item. Branch `pqp/u5-round3`, cut from `origin/pqp/u5-base` (`2a3e468`). An earlier round 3 was lost before it was pushed; this one was redone from the review. The ruling stays proposed. The design note's "Round 3" table maps every finding.

**How round 3 was checked.** The scratchpad prototype the earlier rounds were checked against no longer exists (and, C8O-25, its round-2 code was the designer's own adaptation). Every round-3 change was checked only by compiling and by running against today's code, where every c8 unit is expected to fail at its first R7-C8 assertion, and does. No unit has been run against a build that implements R7-C8.

- **Design commit `4114122`** (`41141229103852f2393fdf3f8db2ab43487e6a28`) is the new checklist baseline.

**Units changed or added (one line each):**
- `c8-k-rows-erase-the-entry` (changed): adds K-09, a user message before any peer statement is accepted, whose entry is erased (C8O-18).
- `c8-k-rows-counted` (changed): adds K-09, counted once (C8O-18; kills the surviving mutant `k09_uncounted`).
- `c8-acknowledged-rollback-moves-own-generation` (changed): after R's generation 2 is accepted, a K-06 statement of generation 1 moves the own generation (to 10) and not the limits, and K-06 alone is shown (C8O-18; kills `heal_takes_older_fields`).
- `c8-gated-send-makes-statement-due` (new, `c8/units.rs`): a send refused by K-09 makes the owed statement due at the next tick, at most once per base resend gap (C8O-23 as ruled).
- `c8-impossible-capability-state-does-not-decode` (new, `c8/session.rs`): pins a fresh session's 28 stored bytes; own generation 0 or `acked` above own is S-02 at the codec and at `Session::load` (C8O-20 as ruled).
- `c8-halting-data-rk-statement-still-halts` (new, `c8/session.rs`): a halting DATA_RK (R-02) carrying a valid, a K-06 or a K-08 statement still halts; a K-03 one does not reach §9 (C8O-19 as ruled).
- `c8-statement-in-data-rk-through-the-exchange` (new, `c8/session.rs`): the real exchange through `Session::poll`, then a restatement as a DATA_RK repeating I's proposal; R steps on it, answers under epoch 1, and obeys the new limits (C8O-25; merge condition).
- `c8-capped-session-holds-its-statement` (new, `c8/session.rs`): a capped session holds a statement made due by K-06 and releases it at the first poll after the cap is released (C8O-25; merge condition).

The session-level units drive `Session::poll` where a node would tick (`Node::tick` calls it, design note section 10), on the F0 pairing, and reuse `f0/support.rs`, `m3/support.rs`, `m4a/support.rs` and `m4b/limit.rs` read-only; `c8.rs` includes them as `m4b.rs` does, and `oracle_files.txt` now lists them (10 paths). F0 is adjusted for C8O-17 and C8O-20 (`stages/02_build/loop/f0/progress.md`, "Round 3"). No M4b file changes.

**Not done as units, and why.** The pairing-link exchange (design note, "Exchange over the open pairing link") needs the `pairing` feature, which the conformance package does not build; a wiring test by the builder is a merge condition instead.

**Notes for the builder.** Statements leave from `Session::poll` (the units call it directly); a K-06 statement is reported by `on_frame` as `Err(Capability(K06))` after its commit; `acked` never exceeds the own generation (K-08 changes neither); a stored own generation 0 or `acked` above own is S-02. The three session-level C8O-19 and C8O-25 units are merge conditions for the slice review.

**Checklist.** Regenerated with `python3.11 scripts/gen_checklist.py m7 --baseline 41141229103852f2393fdf3f8db2ab43487e6a28 --rules stages/02_build/loop/c8/rules.tsv`, then `milestone` set to `c8`: 25 units, all `pending`.

**Evidence.**
- `cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles with no warning. `cargo fmt --check` passes on the conformance package. Against today's code all 25 units fail at an R7-C8 assertion.
- `python3.11 scripts/conformance_done.py --list c8`: pass 0, not-implemented 0, fail 25, missing 0.
- `c8_api.rs` is unchanged and still compiles only once the API of design section 10 exists.

**Re-freeze: `ORACLE_c8` = `336f4c4`** (`336f4c4efcc426f0d5f53e721d448d104210b1aa`, "oracle(c8, f0): round 3 re-freeze, twenty-five c8 units; F0 adjusted for C8O-17 and C8O-20", on `pqp/u5-round3`). It supersedes `fca4fd9`. `oracle.sha256` holds the 10 paths of `oracle_files.txt` and checks clean. `ORACLE_m4b` stays `fca4fd9` (no M4b file changed). The round-3 oracle is not yet reviewed.

## Build

Branch `pqp/c8-build` (U5 build session, 2026-11-27). Build commit `98c00d2` (capability statements, the exchange gate and the K-rows), then the merge of `origin/pqp/u5-round3` (`11b4d1c`) and the round-3 build.

**Round-3 build.** Statements leave through `Session::poll` (RESYNCs first, then the statement; `Node::tick` calls it once per row; the install hello uses the RESYNC part alone, and load releases nothing). A K-06 statement is reported by `on_frame` as `Err(Capability(K06))` after its commit, when its receipt released no frame. A stored own generation 0 in a full session, `acked` above own, or non-default capability bytes in a legacy session are S-02 at the codec and at load. K-08 moves neither the own generation nor `acked`. C8O-23: a K-09-refused send makes the owed statement due at the next tick, at most once per 60,000 ms since the last statement this rule made due.

**Units.** `python3.11 scripts/conformance_done.py --list c8`: pass 25, not-implemented 0, fail 0, missing 0. All 25 marked `done` in `checklist.json`. `c8_api.rs` 5 of 5, `f0` 47 of 47, `m4b` 54 passed with 1 ignored as before.

**Existing tests.** Adjusted per design note section 13, listed with reasons in `build_adjustments.md`. The F0 entries for `lib.rs`, `error.rs` and `session/state.rs` were re-hashed (`stages/02_build/loop/f0/progress.md`, "Build").

**Decisions the draft does not settle.** (1) When `poll` committed RESYNCs and the statement then fails, the RESYNCs are released and the statement stays due. (2) K-06 is returned as an error only when the receipt released no frame. (3) A legacy (epoch-0) session must store default capability bytes. (4) The wallet link sizes bodies for a peer of the same profile. (5) The pairing-link rule is kept per peer (the peer whose session the open link saved).

**Blocked: needs a human (the C9 oracle and `cairn-delivery`).** The U6 outbox (R7-C9, `56e5b1c`, already on the base) was not in the U5 design's or the oracle review's count of affected suites. Against this build, `cargo test --manifest-path conformance/Cargo.toml --test c9` fails 20 of 21 units, and `cargo test -p cairn-delivery` fails 8 tests (5 files), so `make verify` and `make conformance-done` fail. Two causes, both in frozen C9 text: (1) the C9 world ticks only I (`c9/units.rs::World::tick`), so R never answers I's statement and I's gate (K-09) never opens; statements leave only at the poll (`c8-statements-leave-only-at-tick`), so the build cannot answer in the receipt; (2) the C9 unit at `c9/units.rs` line 653 requires a body of `max_frame - 21 - 33` (179 on Meshtastic) to be delivered, while R7-C8 limits a user body to `min(max_frame - 54, peer max_body) - 1` (178), the type byte included. `OutboxConfig::new` (`cairn-delivery/src/lib.rs`) sizes `max_body` the same way. Neither the C9 oracle nor `cairn-delivery` was changed. A ruling is needed: re-freeze C9 with the exchange in its world and the R7-C8 limit, or amend R7-C8. The pairing-link rule was not built, because the brief puts it after a green gate.

**Blocker resolved (2026-11-27).** The controller ruled that R7-C8 stands. C9 was re-frozen for it (`ORACLE_c9` = `ebcbf8f`, merged from `origin/pqp/c9-refreeze`), and `cairn-delivery` was changed per that note (`stages/02_build/loop/c9/progress.md`, "Build after the R7-C8 re-freeze"). The pairing-link rule is built (`wiring_link_exchange.rs`, 2 of 2). Decisions (1), (2), (3) and (5) were accepted. (4) is accepted while the wallet link is parked and is noted as a limitation in `crates/cairn-wallet-link/README.md`.

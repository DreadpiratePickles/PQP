# M4b (classical ratchet part 2: session wiring, §9 at the session): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.1, 1.5, 1.6.4, 1.7, 1.9, 4.3 "Split", "M4b units" and "Additions"), and the M4b tracking list in `stages/02_build/loop/m4a/progress.md`.
Branch `oracle/m4b`, cut from `origin/oracle/m3-m4a` at `3ce8599568e2a8151a4e2b18463f486f61e029c2` (`ORACLE_f0` = `ORACLE_m3` = `ORACLE_m4a` = `9f05b87`); that commit is the checklist baseline. M3 and M4a are being built on `m3/build`, cut from the same commit.
Specification read: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`.
No existing test, `tests/vectors/` file, frozen spec, `conformance/src/` file or `crates/` file is edited. This oracle adds files only. Not frozen: Stage C comes next.

## Stage A: what was written

- 54 units: the 52 of 4.3 that are not M4a's, plus two units this oracle adds from the tracking list (`m4-release-not-reported-for-halting-frame`, `m4-wrong-turn-parity-record-is-s02`). Every unit is session level: it drives `Session` built by `establish_full` (or a record re-encoded through `codec::encode_state`) and observes frames, results, notices, `view()`, `tags()` and the stored records.
- `conformance/tests/m4b.rs` holds one-line wrappers. The bodies are in `conformance/tests/m4b/`:

| File | Units | Content |
|---|---|---|
| `rows.rs` | 13 | the 21 §9.2 rows through the session (`m4-s9.2-rows-through-session`), the eight c = 0 variants of rows 02, 05, 09, 10, 11, 17, 18, 19, and the §13 table units `m4-s13-r-01` to `-04` |
| `rules.rs` | 8 | the five derivations, cadence (a), the hot-record cadence count, the proposer's early read, own-secret lifetime, RK erasure, the cold write per step; shared `duo()` fixtures |
| `retention.rs` | 5 | retention across epochs, the shared skipped cap, the 64-frame end, the stored count, RSK erasure |
| `limit.rs` | 7 | LIMIT from the stored position, DATA/CHUNK/ACK refused, the uniform body limit, release by chain replacement |
| `halt.rs` | 4 | halt survives reboot, halting frame not delivered, case (vii), the wrong-turn-parity record |
| `epochs.rs` | 11 | the 11 per-epoch units of rulings Part 3 moved to M4 (G9 to G14, R7-31) |
| `property.rs` | 5 | receive-chain bounds, proposal released only after commit, reboot after a step, power loss at every mutation |
| `liveness.rs` | 1 | `m3-cap-liveness-across-step` (R7-02 third unit) |

- The F0, M3 and M4a fixtures are reused read-only, at the crate root as `f0s`, `m3s` and `m4as`. Expected values are the test's own: `S_(c+1)` through `m4as::own_step`, the five epoch values through `m4as::five` (labels parsed from §9.1, as in M4a), frames opened and sealed under keys the test derives. Inputs are arbitrary, not vectors.
- `rules.tsv` (50 rule units), `checklist.json` (54 units), `oracle_files.txt`.

Coverage of the M4b tracking list (`m4a/progress.md`):
- A. All 12 Part 3 units moved to M4 keep their ids: 11 in `epochs.rs`, `m3-cap-liveness-across-step` in `liveness.rs`; and `m4-rsk-erased-with-chain` in `retention.rs`.
- B. Case (vii) of `m3-release-is-reported-to-caller`: `m4-release-not-reported-for-halting-frame`. It is reachable in M4b (a capped `establish_full` session receiving a DATA_RK that halts by R-01, R-02 or R-03), so it does not go to M5. Each case has a control with the guards passing that does carry `CapReleased`.
- C. All 13 Part 4 units for M4b are present.
- D. The four §13 R- units; the S-02 wrong-turn-parity unit; and the rest of 4.3's session units.

Checklist commands (run from the repository root; the post-processing script lives in the session scratchpad and is not committed):

```sh
python3.11 scripts/gen_checklist.py m4 --baseline 3ce8599568e2a8151a4e2b18463f486f61e029c2 \
  --rules stages/02_build/loop/m4b/rules.tsv > "$SCRATCH/m4b_gen.json"
python3.11 -I "$SCRATCH/to_m4b.py" "$SCRATCH/m4b_gen.json" conformance/tests/m4b.rs \
  > stages/02_build/loop/m4b/checklist.json
```

`to_m4b.py` loads the JSON, drops the 21 units whose id is `m4-s9.2-ratchet-NN` (M4a's), keeps the four `m4-s13-r-` units, sets `"milestone": "m4b"`, asserts every dependency id is present, that 54 units remain and that each unit's test has a wrapper in `m4b.rs`, and prints with `indent=2, sort_keys=True`. `scripts/loop_state.py`'s `load_checklist` accepts the result.

## Deviations from the plan, and why

1. Target `conformance/tests/m4b.rs`, bodies in `conformance/tests/m4b/`, state in `stages/02_build/loop/m4b/` (plan 4.3 and the M4a tracking list: `m4.rs`, `m4/`, `loop/m4/`). Same reason as M4a's deviation 1: `scripts/conformance_done.py` requires the checklist's `milestone` to equal its folder and runs `--test <milestone>`. The two checklists together are 4.3's 89 units plus this oracle's two.
2. 54 units, not 52: the two added units of the tracking list (B and the S-02 note on M4a ruling 11).
3. Dependencies on M3 and M4a units (for example `m4-s9.2-ratchet-05`, `m3-rule-f-reply`) are named in the `rules.tsv` spec column, not as `deps`: `loop_state.py` requires every dependency to be in the same checklist. M4b Stage D starts after M3 and M4a are done.
4. `m4-wrong-turn-parity-record-is-s02` asserts S-02 at `decode_state` and at `load` only. The machine's own S-02 (M4a ruling 11) cannot be reached through the public API: `Session` state is private and `establish_full` always sets the right parity. M4a's `m4-turn-by-parity` covers the machine.
5. `m3-cap-liveness-across-step` searches every sequence of at most 7 moves from each of 21 start states, plus 1,500 seeded walks, not M3's depth 8 (controller's ruling on the Stage C review; the Stage A draft used depth 6). The depth-8 search is the separate unit `m3_cap_liveness_across_step_depth8`, `#[ignore]`d and not in the checklist, run once at Stage E as evidence (below).

## Oracle assumptions (for the reviewer)

- M3 behaviour is assumed throughout: the hello (rule (d)), the G8 boot RESYNC at `load`, rule (b) at a block start, and replies (rule (f)). The tests forward every frame a call releases, so a RESYNC M3 releases does not desynchronise them.
- After a switch the new sending chain may or may not be entered yet; a key is checked directly only if it is not entered, and the next send checks it either way.
- A receiver holds two blocks of a fresh ahead chain (G12).
- Block 2^19 - 1 offers exactly 32 DATA_RK repeats after a boot (line 589, and a RESYNC at a block start uses that block without skipping).
- Where R must not propose (cap and retention-boundary scenarios), R sends with no entropy source, so it falls back to DATA (R-04, M4a ruling 6).
- In Wait the stored `peer_x` is not checked: it holds a stale value with no safety meaning.
- Cold writes are counted as `WriteRecord` programs on record `cold_id(0)` in the medium op log, per call.
- Fragile routing: in `m4-five-derivations` the test-sealed epoch-1 frame is placed so no rule (b) RESYNC lands outside the window. If M3's rule (b) timing differs from G6, the unit fails at a forward, not at an assertion; that would be an oracle defect to report.
- The cap scenario never reaches R7-09's case where the newcomer is the oldest entry (still with the owner).
- The coverage floors of `m4-receive-chains-within-cs-minus-1-to-plus-1` and `m4-at-most-three-receive-chains` are estimates (no implementation to measure). Stage D prints the coverage; a missed floor is an oracle defect to report, never a reason to change the generator quietly.
- None of units 1 to 53 has run past its first send: the multi-frame flows are reasoned from the plan, spec and rulings, not executed. The writers checked their key models once on the baseline with temporary targets (since deleted): the test's epoch-0 RK, RSK, chain entries and frame opener match the stored records, and its `S_(c+1)` equals the existing `step`. Only `m3-cap-liveness-across-step`'s reference model and its four controls have run (reference passes at both headrooms; each control reports a violation).

## Rulings (owner-delegated, reversible; copied into `decisions.md`)

Session (rows):
1. `send_message` with `rng: None` is a failed RNG test (R-04): DATA plus `ShowError(RatchetRngFailed)`, the proposal stays due. Reversal: send DATA silently.
2. A halted session's `on_frame` returns `Err(Halted)`, `tags()` is empty and the store is unchanged, before and after a reboot (D-15). Reversal: accept M-03.
3. At c = 0 a frame under "epoch -1", or under the uncomputed epoch 1 in Wait or Turn, is M-03 and changes nothing; `on_event` at epochs 2^32 - 1 and 2^32 - 2 is `Err(Reject(M03))`, never a panic.
4. Late retention: when R computes S_2 while epoch 0 is still current, epoch 0 becomes retained only when I's first epoch-1 frame arrives, and that retention runs its full course. Reversal: erase the chain.
5. A receipt releases no message frame and no notice beyond owed RESYNCs. After R-04 the proposal stays due.

Rules and retention:
6. Frames under the retained epoch count toward the 64 (fail closed: old keys are held for less time). Reversal: count current-epoch frames only.
7. The stored retention count is 1 in the commit of the frame that made the epoch current (reset, then that frame's increment). Reversal: store one less.
8. The proposer's switch commit (Proposing/RX_D(c+1)) writes the cold record exactly once. Reversal: drop that assertion.
9. A reopened kept RESYNC writes nothing (no medium operation; records byte-equal, §7.4 step 7).

LIMIT and halt:
10. Turn at LIMIT with the RNG test failed returns `Ok(Released { frames: [], deliver: None, notices: [ShowError(RatchetRngFailed)] })` with nothing committed (R7-14 needs the indication; D-15 carries notices only in `Ok`). Reversal: `Err(Reject(M10))`.
11. The boot RESYNC at block 2^19 - 1 is sealed (G8; G3 forbids only blocks 2^19 and above). A second reboot of a Turn party then leaves (2^19, 0) and every send is M-10. Reversal: skip the boot RESYNC at the last block.
12. Capped versus Spent order at (2^19, 0) is not pinned: the tests keep a spent chain below the cap.
13. A halting receipt commit writes the hot record only (exactly one hot write, no cold write).
14. A body refused for length draws no entropy (R7-11 "before any state changes"; plan 1.7 step 2 before step 4).

Epochs:
15. R7-31 bound: with R's first 64 sends lost and then one send each way alternating, the first R message I receives is in block B + 4 or earlier, where B (= 2) is the block of R's first frame that gets through. Reversal: count from block 0, or another pattern.
16. G11's "sending block is 2 or more" is checked at acceptance.
17. A chain replacement releases nothing by itself (no F of the old chain, no deferred rule (a) or (g)); G14 erases every per-chain field, RAM included.

Properties and liveness:
18. The step model of `liveness.rs`: I goes Turn0, Proposing, Switched; R goes Wait0, Accepted. The sending chain is replaced with `resync::chain_replaced` (A = 0, G14) when R accepts and when I switches on its first epoch-1 frame; replacement clears the old chain's due boot RESYNC (G8) and the rule (g) RAM; rule (d) applies only to I's epoch-0 chain; the ahead chain gets a window when computed; a retained chain loses r, k and its window; the report is (current epoch, b); L counts only when F reports the current epoch; G11 is modelled as ack_block 0. Added check: a step that has begun completes.
19. Retention 64 is scaled to `S_RETAIN = 4`, as R7-02 scales the skipped keys.
20. Liveness depth 7 plus 1,500 walks, and a separate depth-8 evidence run (deviation 5; controller's ruling, superseding this oracle's depth 6).
21. Honest traffic accepts only M-03 and M-04 on receipt; any other error, or a halt, fails.
22. A committed `Sealed` audit event is one whose frame the call released; every released message frame must have one.
23. After a power loss the holder offers a failed send again, delivers a failed receipt again, and places a key that did not land again; M-03 is accepted only on a redelivery or a RESYNC.
24. "State before or state after" (B6) is compared by re-encoding the decoded stored records; in the "before" case the next send must still be the proposal (a failed commit does not use up the cadence).

Legacy code:
25. `ratchet/legacy.rs` is deleted in M4b (plan 4.3). `establish_ratcheted` and the legacy `send`/`recv` entry points stay, rebuilt on the M4a machine (plan 1.9, Q-4), so the F0 units that use them keep their assertions. Reversal: delete them too, and adjust the units listed below.

`view().limit` at c = 2^32 - 1 (the Stage A gap) is ruled by the controller at Stage C: see "Stage C fixes", item 3.

## Existing tests retired or adjusted

One adjustment, applied in the M4b freeze commit after the Stage C review (Stage C fixes, item 4):

- `conformance/tests/f0/commit.rs::f0_full_session_chunk_ack_not_implemented`. Its DATA_RK case expects `NotImplemented` from `on_frame` at an `establish_full` session (F0 ruling 8); M4b processes DATA_RK there (Wait/RX_P, row 03). Adjustment: remove the DATA_RK frame and keep the CHUNK and ACK cases with every assertion (they stay valid until M5). Replacements: `m4-s9.2-rows-through-session` (rows 03 and 04 through the session) and M4a's `m4-s9.2-ratchet-03`, `-08`, `-14` to `-16`. `ORACLE_f0` is re-hashed in the same commit. No safety assertion is weakened.

No unit is retired. Under ruling 25 nothing else changes: `Node` uses `establish_as` and no ratchet; the F0 halt units, `crates/cairn-core/tests/kept_derivations.rs` and `review_m2.rs` use `establish_ratcheted` and the legacy entry points, which stay. Only if the owner reverses ruling 25 would these need adjusting: `conformance/tests/f0/halt.rs` (the five units that use `halted_r()` or `ratcheted_pair()`), `kept_derivations.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it`, and `review_m2.rs::e9_unknown_tag_frame_changes_no_state`.

## Notes for the implementer

- Do not enforce the retained-plus-skipped cap in the decoder. F0's codec fixture holds 64 skipped rows plus 32 retained entries and must still decode; the cap is the session's, at insertion (line 586).
- Keep `Skipped::push` and `Skipped::tags`: `epoch0.rs::skipped_evicts_lowest_counter_of_oldest_epoch` uses them.
- The codec needs one more cross-record check: the turn parity (M4a ruling 11, Stage C note). `m4-wrong-turn-parity-record-is-s02` fails on it today.
- `m4-limit-holds-from-stored-position` and `m4-limit-ends-only-by-chain-replacement-read-from-view` fail on `Capped` today because the baseline's cap reads RAM A, not the stored A (G2). M3 fixes that.
- `resync::chain_replaced` is a placeholder (`acked: u32::MAX`); G14 needs A = 0, no a, no F, m = 0.

## Stage B results (2026-11-23, rerun after the Stage C fixes)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m4b --no-fail-fast` on the baseline plus this oracle, with the M3 erratum merged: 0 passed, 54 failed, 1 ignored (the depth-8 run). Wall time 137.3 s, almost all in `m3-cap-liveness-across-step` (its reference model and four controls at depth 7). `-- --list` prints the 54 checklist tests and the ignored depth-8 run. `make conformance-list MILESTONE=m4b`: pass 0, not-implemented 49, fail 5, missing 0. The build has no warnings, `cargo fmt --check` is clean, and clippy reports nothing in `tests/m4b*` (it still reports three `type_complexity` findings in the frozen `tests/m3/support.rs` and one in `src/record_bounds.rs`, neither touched here). The Stage A run (29.3 s at depth 6) gave the same statuses.

Every unit is red for the right reason: the behaviour is missing, not the test.
- 49 stop at the first `send_message` or `on_frame` on an `establish_full` session, which returns `NotImplemented` (F0 ruling 8).
- `m4-limit-holds-from-stored-position`, `m4-limit-refuses-data-chunk-ack` and `m4-limit-ends-only-by-chain-replacement-read-from-view` get `Capped` where M-10 is due: the baseline cap reads RAM A, not G2's stored A.
- `m4-wrong-turn-parity-record-is-s02`: the wrong-parity record decodes (`cross_check` has no parity check).
- `m3-cap-liveness-across-step`: the reference model and the four controls behave as they must; the unit then stops at the `resync::chain_replaced` placeholder.

The first failure line of each unit is below. A message ending in `...` is cut.

| Unit | Stage B | First failure (file:line, message) |
|---|---|---|
| `m4-s13-r-01` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s13-r-02` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s13-r-03` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s13-r-04` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-rows-through-session` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-02-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-05-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-09-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-10-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-11-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-17-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-18-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-s9.2-ratchet-19-c0` | not-implemented | `m3/support.rs:598` I's first message: NotImplemented |
| `m4-five-derivations` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-cadence-a` | not-implemented | `m3/support.rs:598` R in epoch 0: NotImplemented |
| `m4-cadence-a-ignores-resync` | not-implemented | `m3/support.rs:598` I sends: NotImplemented |
| `m4-cadence-count-in-hot-record-zero-at-epoch-change` | not-implemented | `m3/support.rs:598` R in epoch 0: NotImplemented |
| `m4-proposer-reads-next-epoch-early` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-own-secret-kept-until-next-proposal` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-rk-erased-in-step-commit` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-step-commit-writes-cold-once` | not-implemented | `m3/support.rs:598` I sends DATA: NotImplemented |
| `m4-retention-across-epochs` | not-implemented | `m3/support.rs:598` R in epoch 0: NotImplemented |
| `m4-retained-entries-count-toward-skipped-cap` | not-implemented | `m3/support.rs:598` R in epoch 0: NotImplemented |
| `m4-retention-ends-at-64-or-next-step` | not-implemented | `m3/support.rs:598` R in epoch 0: NotImplemented |
| `m4-retention-count-starts-with-first-frame-and-is-stored` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-rsk-erased-with-chain` | not-implemented | `m3/support.rs:598` I in epoch 0: send 1: NotImplemented |
| `m4-limit-holds-from-stored-position` | fail | `m3/support.rs:598` W: a send in block 2^19 - 2: Capped |
| `m4-limit-refuses-data-chunk-ack` | fail | `m4b/limit.rs:384` Wait at LIMIT (Rng): expected Err(Reject(M10)), got Err(Capped) |
| `m4-body-limit-is-uniform` | not-implemented | `m3/support.rs:598` Meshtastic: R, Wait at c = 0: the largest body: NotImplemented |
| `m4-long-body-refused-without-state-change` | not-implemented | `m3/support.rs:598` I's first send (the hello): NotImplemented |
| `m4-limit-ends-only-by-chain-replacement-read-from-view` | fail | `m4b/limit.rs:824` Wait at LIMIT: expected Err(Reject(M10)), got Err(Capped) |
| `m4-limit-level-allows-proposal-sends` | not-implemented | `m3/support.rs:598` I's first send (the hello): NotImplemented |
| `m4-release-by-chain-replacement-is-reported` | not-implemented | `m3/support.rs:598` (i): I's DATA 0: NotImplemented |
| `m4-halt-survives-reboot` | not-implemented | `m4b/halt.rs:165` assertion `left == right` failed: R01: the halting call's own result |
| `m4-halting-frame-not-delivered-after-reboot` | not-implemented | `m4b/halt.rs:293` assertion `left == right` failed: (a) R01 |
| `m4-release-not-reported-for-halting-frame` | not-implemented | `m3/support.rs:598` (a) control: Wait/RX_P(0) with the guards passing: NotImplemented |
| `m4-wrong-turn-parity-record-is-s02` | fail | `m4b/halt.rs:663` c = 0, Wait, I: the wrong turn parity decoded (ruling 11) |
| `m3-reply-fresh-when-last-report-is-another-epoch` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-resync-sealed-under-named-epoch` | not-implemented | `m3/support.rs:598` R's first send, under epoch 0: NotImplemented |
| `m3-window-per-live-chain` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-retained-chain-has-no-resync-window` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-no-boot-resync-after-chain-replaced` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-a-resets-with-sending-epoch` | not-implemented | `m3/support.rs:598` R's epoch-0 send: NotImplemented |
| `m3-epoch-change-before-ack-fields` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-rule-c-watches-acknowledged-chain` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-rule-c-with-ahead-chain-held` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-rule-g-fires-on-older-ack-epoch` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m3-new-epoch-loss-is-bounded` | not-implemented | `m3/support.rs:598` I's send before its proposal: NotImplemented |
| `m4-receive-chains-within-cs-minus-1-to-plus-1` | not-implemented | `f0/support.rs:178` run 0, move 4: I sends: NotImplemented |
| `m4-at-most-three-receive-chains` | not-implemented | `f0/support.rs:178` run 0, move 4: I sends: NotImplemented |
| `m4-proposal-released-only-after-commit` | not-implemented | `f0/support.rs:178` hello exchange: I sends: NotImplemented |
| `m4-reboot-after-step-keeps-session` | not-implemented | `f0/support.rs:178` I sends before the proposal: NotImplemented |
| `m4-power-loss-at-every-mutation` | not-implemented | `m4b/property.rs:1554` reference: I sends 1: NotImplemented |
| `m3-cap-liveness-across-step` | fail | `m4b/liveness.rs:2075` assertion `left == right` failed: G14: resync::chain_replaced() is A = 0, no a, no F, m = 0 |

## Stage C fixes (review of `6e8eb29`: FREEZE AFTER FIXES, 2026-11-23)

The controller's rulings, owner-delegated and reversible, are recorded in `stages/00_design/output/decisions.md` ("Stage C review of the M4b oracle").

**M3 erratum first.** The review found that M3's liveness search did not cover "depth 8 from each start": one seen-set was shared across start states, and states met at the depth limit were never expanded. The same review adjudicated five more M3 corrections. A third part fixed the script of `m3-power-loss-at-every-mutation`, which a reboot of Y broke. All of these are on `oracle/m3-erratum` (`ORACLE_m3` = `873bc15`, `stages/02_build/loop/m3/progress.md`), merged here.

1. **Liveness.**
   - `liveness.rs` gets the same per-state depth fix: `seen` maps a state to the fewest moves at which it was expanded, and a state reached in fewer moves is expanded again. It also gets the M3 rule (g) model fix: a seal no longer sets `g_block`, and `emit` sets it whenever rule (g) is owed.
   - Depth is 7. The reference model reaches 2,034,933 distinct states at both headrooms, in about 47 s per search and 4.5 GB resident. The floor is 1,017,000, about half. The controller's estimate of about 690,000 was made before the rule (g) fix.
   - All four controls still fail: BootInHeadroom in 22 and 25 moves, FrozenReply in 12, KeptDroppedByAnyFrame in 7, KeepAckedAtSwitch in 2.
   - The unit's red run is 131.5 s: the reference model and the controls, at two headrooms. Once green, the implementation's two searches add about 100 s.
   - The depth-8 run is `m3_cap_liveness_across_step_depth8`: `#[ignore]`, not a checklist unit, not in the default gate, state budget 40,000,000. It runs the reference model and then the implementation at both headrooms, with the same floors, since a depth-8 search covers every state of the depth-7 one. Stage E runs it once, with `cargo test --manifest-path conformance/Cargo.toml --locked --test m4b -- --ignored --exact m3_cap_liveness_across_step_depth8 --nocapture`, and records its output as evidence. It needs about 12 GB. Measured on the baseline (2026-11-23): the reference model reaches 7,598,312 distinct states at both headrooms, in about 186 to 191 s per search; the walk coverage equals the depth-7 run; the run then stops at the `resync::chain_replaced` placeholder (red for the right reason). Total 382 s, 13.7 GB resident.
2. **Parity.**
   - `m4-wrong-turn-parity-record-is-s02` now also covers `Session::reload`, the path `Node` uses. The control record reloads in its state. The wrong-parity record gives `Err(Reject(S02))` from `reload`, writes nothing, and does so at both boots, as `decode_state` and `load` already did.
   - **Path-ownership amendment to plan 5.2** (controller's ruling): M4b's Stage D may edit `crates/cairn-core/src/codec.rs`, but only `cross_check`, to add the turn-parity check (M4a ruling 11, Stage C note). The rest of the codec stays read-only for M4b, as the 5.2 row says.
3. **`view().limit` at c = 2^32 - 1.**
   - Row 13 of `m4-s9.2-rows-through-session` now asserts `!limit && !capped` at Turn with c = 2^32 - 1.
   - It then asserts `Err(EpochLimit)` with no state change, reboots, asserts `!limit && !capped` again, and asserts `Err(EpochLimit)` again with no state change.
   - Ruling: `EpochLimit` is final, and the caller stops offering messages. `view()` shows neither LIMIT nor the cap there.
4. **F0 adjustment applied.**
   - `conformance/tests/f0/commit.rs::f0_full_session_chunk_ack_not_implemented` loses its DATA_RK frame. The CHUNK and ACK cases keep every assertion. Its replacements are `m4-s9.2-rows-through-session` and M4a's rows 03, 08 and 14 to 16.
   - `ORACLE_f0` is re-hashed in the M4b freeze commit (`stages/02_build/loop/f0/progress.md`). The unit still passes on the baseline.
5. **Plan erratum (recorded, not edited).** Plan line 1169 says `m4-limit-refuses-data-chunk-ack` refuses DATA "(M-10) in Wait, Turn and Proposing". R7-33 governs:
   - in Turn, the SEND that finds LIMIT holding is the proposal (line 747);
   - in Proposing, each SEND repeats the proposal while entries remain;
   - every other frame that needs a message entry is refused.

   The unit follows R7-33. The plan text is not changed.

## Stage E acceptance list (controller's ruling, 2026-11-23)

These existing tests must pass unmodified after `ratchet/legacy.rs` is deleted. Under ruling 25, the legacy `send` and `recv` call the same M4a machine as the session and keep no copy of its decisions.

- `conformance/tests/f0/halt.rs`, the units that use `halted_r()` or `ratcheted_pair()`:
  - `f0_halt_by_frame_stored_in_consuming_commit`
  - `f0_halt_survives_reboot`
  - `f0_halting_commit_failure_is_ram_halt`
  - `f0_halted_session_contributes_no_tags`
  - `f0_halted_session_sends_and_accepts_nothing`

  The brief said "the 4 units"; a re-count of the file finds five, and all five are listed (fail closed). The rest of the file is unchanged too, since it is part of `ORACLE_f0`.
- `crates/cairn-core/tests/kept_derivations.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it`.
- `crates/cairn-core/tests/review_m2.rs::e9_unknown_tag_frame_changes_no_state`.
- `crates/cairn-core/tests/m2_send_and_state.rs`:
  - `m10_a_spent_chain_refuses_to_send_and_changes_nothing`
  - `m10_halted_lost_and_pending_refuse_to_send`
  - `m10_the_chain_stops_at_block_2_pow_19_without_changing`

Stage E checks this with `git diff ORACLE_m4b..<tip> -- <these files>`, which must be empty, and a passing run of each test by name.

## Freeze

**`ORACLE_m4b` = `8617111`** (`861711125aff54bb1c20c8909801a34820ca3b81`, "oracle(m4b, f0): frozen after review", 2026-11-23, on `oracle/m4b`). This follows the Stage C review (FREEZE AFTER FIXES) and its fixes. `oracle.sha256` holds the 10 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/m4b/oracle.sha256` must pass at every later tip.

The same commit re-froze F0: **`ORACLE_f0` = `8617111`** (23 paths), with the DATA_RK adjustment. `ORACLE_m3` = `873bc15` (the erratum, merged) and `ORACLE_m4a` = `9f05b87` are unchanged.

Plan 5.1 has the M4b part-b tag cut later, as a merge of `rebuild/base` once M3 lands. The controller re-checks this `oracle.sha256` then.

## Stage D (2026-11-24, branch `m4b/build-kimi`, base merge `3b452c3`)

Two workers: the first stopped part way (`e43314a`, work in progress). The second reviewed that source, reworked it (`40aec5f`) and deleted `ratchet/legacy.rs`.

### Checkpoint

Every run is a debug build on a machine at load 90 to 110 shared with a mutation sweep, so wall times are far above those of an idle machine.

| Milestone | Pass | Note |
|---|---|---|
| f0 | 47 of 47 | 1,257 s |
| m3 | 71 of 71 | 3,254 s |
| m4a | 37 of 37 | |
| m4b | 51 of 54 run and passing without the liveness unit | 2 blocked (`BLOCKED.md`); `m3-cap-liveness-across-step` is recorded below |
| cairn-core tests | pass | the three of `m4b_session.rs` included, rebuilt from clean artifacts |
| `m2_heap_scan` | 3 of 3 | |

`make conformance-list MILESTONE=m4b` did not finish: the liveness unit passes the script's 3,600 s limit at this load. Every other unit's status is in `gaming_checks.txt`. **Over budget for the controller (plan N25).**

### What was wrong in the first worker's source

Chains further ahead were dropped at an epoch advance; a RESYNC under an ahead chain advanced the epoch before the R7-08 checks, and an M-07 raised r on the wrong chain; a halt was applied after the epoch had advanced; the RAM resync state was not rolled back when a receive failed; a switch cleared only `boot_due`; the skipped cap did not count the retained chain; `expect` and indexing panic paths; `pending_cold` could write a stale cold record; the legacy `send` returned an empty frame at Turn/LIMIT with the RNG failed; freed heap slots held key bytes. `crates/cairn-core/tests/m4b_session.rs` (three tests) fails on that source and passes on this one.

### Choices that need a ruling

1. The cap of line 586 across skipped rows and the retained chain is enforced before each receipt commit (the 64 highest by epoch then counter stay). `Skipped::push` keeps R7-09 option 2.
2. Message candidates are tried by (epoch, counter) and window hits by (epoch, block) (R7-27).
3. Legacy `send` at Turn and LIMIT with the RNG failed returns `Reject(M10)`; a legacy R-06 halt returns `HaltedBy`.
4. A failed legacy commit leaves RAM ahead of the store with `cold_dirty` set, so the next commit writes both records.
5. The retention count is not raised for a session without a ratchet.
6. A capped sender gets `Capped` before `EpochLimit`; `EpochLimit` also holds at a spent chain.
7. A switch of the sending epoch resets every RAM field of `SendResyncRam`.
8. Gaming check 7's literal command fails in path dependencies; it was run with `--no-deps` and `--force-warn` for the two reported lints.

## M4b erratum (2026-11-24)

Raised by the M4b implementer (`BLOCKED.md` on local `m4b/build-kimi` at `e556f1a`; `origin/m4b/build-kimi` is three commits behind it). Decided by the oracle author, who did not write the implementation. The ruling, with spec lines and reversal, is in `stages/00_design/output/decisions.md` ("2026-11-24: M4b oracle erratum").

1. **`m3-no-boot-resync-after-chain-replaced`.** Oracle defect. The control's message is in block 241 and the reader's table stops at block 16. The control alone now uses `read_at_block`; no assertion changed.
2. **`m4-power-loss-at-every-mutation`.** Oracle defect. A receipt commit that fails at its key destruction delivers nothing (line 579, R7-23 (b)), and the boot loads a record without the entry, so no conforming implementation can deliver the body. A body may be missing only then, and its redelivery must be M-03. Tightened: the rule holds for every body, the set of fault points that lose a body must equal the fault-free conversation's receipt key destructions, and `dead` is `>` (a fault at the first mutation of a commit is now tried).

**Evidence.** In copies of the tree at `e556f1a` outside the repository, with only the two amended files replaced:

- **Unmutated:** both units pass. 904 runs (I 225 and R 227 mutations, plain and torn), 142 lose a body (71 receipts, plain and torn), 4 of them a last body; 511 s on a loaded machine.
- **Mutants, unit 1** (all fail): boot RESYNC kept due after the chain is replaced; the new chain's first frame at (1, 0); no deferred boot RESYNC in the control.
- **Mutants, unit 2** (all fail): two commits before delivery (a body lost at an earlier mutation, I 104); a failed key destruction ignored and the body delivered; a failed receipt commit delivered; a body dropped in epoch 3 with no fault; frames of a failed send commit released.
- **Survivor:** "no lease skip at load" passes unit 2, before and after this erratum by reasoning: commits precede every release (line 569), so the lease is a second barrier (line 589) and is not this unit's subject.
- **Baseline** (this branch): both units stay red, `NotImplemented`, at `m3/support.rs:598` (unchanged) and `m4b/property.rs:1659` (was `:1554` in the Stage B table).

`rules.tsv`, `checklist.json`, `oracle_files.txt` and `protected.sha256` are unchanged. `oracle.sha256` covers the same 10 paths.

**Erratum re-freeze: `ORACLE_m4b` = `eea9a14`** (`eea9a14a7884d89c3616c50b662516f35dc09284`, "oracle(m4b): erratum, control reader and bodies lost at key destruction", on `oracle/m4b-erratum`). It supersedes `8617111`. `oracle.sha256` covers the same 10 paths and checks clean. `ORACLE_f0` (`8617111`), `ORACLE_m3` (`873bc15`) and `ORACLE_m4a` (`9f05b87`) are unchanged.

## Stage D against the erratum (2026-11-24)

`oracle/m4b-erratum` (`1bde221`) is merged in `422b9d5`; the ten frozen paths and `oracle.sha256` are identical to `eea9a14`. The table of "Stage D, Checkpoint" above is the state before the erratum. No source change was needed for it.

| Run | Result |
|---|---|
| m4b, all but the liveness unit, rebuilt in an empty target directory | 53 of 53, 516 s; the power-loss unit ran 904 faults, 142 of which lost a body at its receipt's key destruction, 4 a last body |
| `m3-cap-liveness-across-step`, alone, depth 7 | pass, 3,768 s wall, 570 s CPU (load about 100); built from the same source and the same `liveness.rs` before the merge; the depth-8 run was not started |
| m4b in all | 54 of 54 |

`make conformance-list MILESTONE=m4b` still cannot finish at this load, because the liveness unit alone takes more than the script's 3,600 s limit. The controller decides (plan N25).

**"No lease skip at load" (`move_to_lease` does nothing).** Killed by `e17_boot_resumes_at_the_leased_block` (`tests/review_m2.rs`), `f4_the_lease_of_a_later_block_is_stored_before_the_block_is_entered` (`tests/m2_send_and_state.rs`) and `a_lost_boot_resync_heals_through_rules_b_and_g` (`tests/rule_b.rs`), all M2 tests in epoch 0 on the `reload` path. New: `reload_resumes_at_the_leased_block_in_every_epoch` (`tests/m4b_session.rs`), which adds a chain a step made; red on the mutant, green without it. Through `Session::load` the mutant was not seen: the boot RESYNC `load` seals skips to the next block itself. The f0 and m3 units whose names contain boot, lease, load or reboot pass on the mutant.

## Open at pause 2026-11-25

Paused by the owner. All work is committed on `m4b/build-kimi`; nothing is merged to `main` and no pull request is open.

**Finished, with the commit each ran at.** Since `40aec5f` the only change in `crates/*/src` is one comment in `ratchet/machine.rs` (`402ad8b`).

| Gate | Commit | Result |
|---|---|---|
| `make verify` | `1be0b90` (before the erratum merge) | exit 0 |
| m4b without the liveness unit | `422b9d5` (erratum merged) | 53 of 53 |
| `m3-cap-liveness-across-step`, depth 7, alone | binary of `40aec5f`'s source, before the merge (`liveness.rs` is unchanged by it) | pass |
| f0, m3 | source of `40aec5f`, before the merge | 47 of 47, 71 of 71 |
| m4a, `m2_heap_scan`, cairn-core tests, `make conformance-done` | `e556f1a`, before the merge | 37 of 37, 3 of 3, exit 0, exit 0 |
| `m4b_session` with the lease test | content of `2d89325` | 4 of 4 |
| Gaming checks 1, 1b, 3 to 6, acceptance-list diff | `402ad8b` plus the files of `2d89325` | pass |

**Not finished; claim nothing for these.**

- `make verify` at `2d89325`: stopped by the pause during `cargo test -p cairn-core --features pairing`. Until then 690 tests passed and none failed; the rest of the gate did not run. A later commit changes only this file.
- f0, m3, m4a, `m2_heap_scan` and `make conformance-done` were not rerun after the erratum merge.
- `make conformance-list MILESTONE=m4b` never finished: the liveness unit passes the script's 3,600 s limit at load 100. Ruling owed (plan N25).
- The ignored depth-8 run was never started. Stage E (independent review with mutation runs) has not been done. The choices listed above under "Choices that need a ruling" have no ruling.

**"No lease skip at load" is killed by** `e17_boot_resumes_at_the_leased_block` (`crates/cairn-core/tests/review_m2.rs`); also by `f4_the_lease_of_a_later_block_is_stored_before_the_block_is_entered`, `a_lost_boot_resync_heals_through_rules_b_and_g` and the new `reload_resumes_at_the_leased_block_in_every_epoch` (`crates/cairn-core/tests/m4b_session.rs`). It is not seen through `Session::load`.

**Remaining legacy references.** No `legacy.rs` file is left. Stale comments that still name one are in two F0-pinned files that this stage may not edit: `crates/cairn-core/src/ratchet.rs` (lines 6, 152) and `crates/cairn-core/src/resync.rs` (lines 6, 24). The legacy adapters of plan 1.9 (`establish`, `reload`, `send`, `recv`, `take_resync`, `legacy_commit`) stay on purpose until M6 moves the node.

**Commands still to run** (in the worktree, one target directory per tree; do not build a copy of the tree in the same one, cargo then reuses its artifacts):

```sh
export CARGO_TARGET_DIR=/Users/bobbymeher/Documents/PQP/target/m4b-wip/final
make verify
cargo test --manifest-path conformance/Cargo.toml --locked --test f0
cargo test --manifest-path conformance/Cargo.toml --locked --test m3
cargo test --manifest-path conformance/Cargo.toml --locked --test m4a
cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan
make conformance-done
cargo test --manifest-path conformance/Cargo.toml --locked --test m4b   # 54; about 30 minutes or more under load
```

## R7-C8 adjustment (2026-11-26, branch `pqp/u5-design`, by the U5 design and oracle session)

Under the owner's grant of 2026-11-22, with proposed ruling R7-C8 as the reason (`stages/00_design/output/u5_capabilities_design.md`; draft `docs/spec-drafts/v0.4/capabilities.md`, §7.8), on the controller's round-2 instruction for C8O-13. The controller records the ruling; until then it is proposed. R7-C8 does three things these units meet:
- it puts a one-byte application type before every full-session body;
- it refuses user messages until the capability exchange is done (K-09);
- it bounds a body by the peer's statement.

No unit is retired, and no assertion is removed or loosened. Each change is listed with its one-line reason.

**Fixture changes** (`m4b/limit.rs` unless noted):
- New `exchange`, `exchanged_store` and `full_pair`. These complete the exchange at setup. At the session level no call releases a statement (statements leave only at `Node::tick`), and a statement the test sealed under the peer's entries would take an entry the real peer then uses. So the fixture writes into each fresh store the state a finished exchange leaves: each side holds the other's generation-1 statement and `acked` is 1. It then commits, reloads, and checks that the load released nothing. No message entry is used, so no frame position, count or cadence of any unit moves. `pair_with`, `rules::duo`, `epochs::duo`, `property::nodes` and `rows::W::new` use it. Reason: the K-09 gate.
- New `user_body` puts the 0x00 type byte first (an empty DATA_RK body stays empty). `data_rk_under`, the new `data_under` and `data`, `rows::forge_rk`, `rows::forge_data` and `epochs::data_frame` use it, and the `m3s::data` and `f0s::data_under` calls in `halt.rs`, `retention.rs` and `rules.rs` switch to them. Reason: the envelope.
- `rows::open_from` now checks that a sealed body's type byte is 0x00 and returns the content. Reason: the envelope; this is a stricter check, not a looser one.

**Units with their own change:**
- `m4_body_limit_is_uniform`: `body_limit` is the R7-C8 formula `min(min(own.mf, peer.mf) - 54, peer.max_body) - 1`, with both sides stating the same profile, and the expected frame length gains the type byte. Kept: `BodyTooLong` at limit + 1, delivered once, within the largest frame. Added: the largest DATA_RK fills the frame exactly.
- `m4_long_body_refused_without_state_change`: the same new limit. Kept, in every state: `Err(BodyTooLong)`, no entropy drawn, and nothing changed (stored records, state, view, tags, writes). Kept for the halted case: `HaltedBy`, then `Halted`.
- `m4_limit_level_allows_proposal_sends`: the proposal's body is checked as `0x00 || held`. Kept: the `Capped` and M-10 refusals with nothing changed, `CapReleased` exactly once, and the same X and absorb on every repeat.

**Halt units (must not weaken):** R-01 to R-04, `m4_halt_survives_reboot`, `m4_halting_frame_not_delivered_after_reboot`, `m4_release_not_reported_for_halting_frame`, `ratchet_17/18/19_c0` and `m4_s9_2_rows_through_session`. In these, only the hand-sealed body gained its type byte. Kept: `Err(HaltedBy(Table(R0x)))`, one hot-only commit, the halt stored, the entry erased, nothing else applied, `view().halted`, an empty tag table, and `Halted` after reboots.

All other M4b units change only through the fixture.

**What the adjusted suite no longer covers.** Because of the fixture, no statement frame travels alongside ratchet traffic in M4b. The c8 units cover the exchange itself. A statement carried in DATA_RK, while Proposing or capped, is left to the C8 slice review (design note, section 12).

**State.** Against the C8 prototype (round-2 rules; scratchpad, never committed), `--test m4b` gives 54 passed, 1 ignored as before. Against today's code, 2 pass and 52 fail: every one of the 52 stops at the fixture's check that the record is codec version 3. `m4_wrong_turn_parity_record_is_s02` and `m3_cap_liveness_across_step` do not use the fixture. As in M3 erratum part 6, `make conformance-done` fails for M4b until the C8 build lands (design note section 13).

**Re-freeze: `ORACLE_m4b` = `fca4fd9`** (`fca4fd9bef66a9807a9a35c9e5275a7d9a5967de`, "oracle(c8, f0, m4b): round 2, twenty units and the API target; F0 and M4b adjusted for R7-C8", on `pqp/u5-design`). Reason: R7-C8 (proposed). It supersedes `eea9a14`. `oracle.sha256` covers the same 10 paths and checks clean.

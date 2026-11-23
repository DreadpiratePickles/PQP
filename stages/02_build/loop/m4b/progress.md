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
5. `m3-cap-liveness-across-step` searches every sequence to depth 6 from 21 start states, plus 1,500 seeded walks, not M3's depth 8. Depth 7 measured about 30 s per search; depth 6 keeps the unit near 50 s once green. Coverage floors are about half the reference model's measured values. Controller's call (ruling below).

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
20. Liveness depth 6 plus 1,500 walks (deviation 5).
21. Honest traffic accepts only M-03 and M-04 on receipt; any other error, or a halt, fails.
22. A committed `Sealed` audit event is one whose frame the call released; every released message frame must have one.
23. After a power loss the holder offers a failed send again, delivers a failed receipt again, and places a key that did not land again; M-03 is accepted only on a redelivery or a RESYNC.
24. "State before or state after" (B6) is compared by re-encoding the decoded stored records; in the "before" case the next send must still be the proposal (a failed commit does not use up the cadence).

Legacy code:
25. `ratchet/legacy.rs` is deleted in M4b (plan 4.3). `establish_ratcheted` and the legacy `send`/`recv` entry points stay, rebuilt on the M4a machine (plan 1.9, Q-4), so the F0 units that use them keep their assertions. Reversal: delete them too, and adjust the units listed below.

Noted gap for the reviewer (not ruled): `view().limit` is false in Turn at LIMIT with c = 2^32 - 1 by the 1.6.4 definition, while the send is refused with `EpochLimit`. No unit asserts `view().limit` there.

## Existing tests retired or adjusted

One adjustment, applied at the M4b freeze (it is listed now and not made, because the frozen F0 oracle is not edited before Stage C):

- `conformance/tests/f0/commit.rs::f0_full_session_chunk_ack_not_implemented`. Its DATA_RK case expects `NotImplemented` from `on_frame` at an `establish_full` session (F0 ruling 8); M4b processes DATA_RK there (Wait/RX_P, row 03). Adjustment: remove the DATA_RK frame and keep the CHUNK and ACK cases with every assertion (they stay valid until M5). Replacements: `m4-s9.2-rows-through-session` (rows 03 and 04 through the session) and M4a's `m4-s9.2-ratchet-03`, `-08`, `-14` to `-16`. `ORACLE_f0` is re-hashed in the same commit. No safety assertion is weakened.

No unit is retired. Under ruling 25 nothing else changes: `Node` uses `establish_as` and no ratchet; the F0 halt units, `crates/cairn-core/tests/kept_derivations.rs` and `review_m2.rs` use `establish_ratcheted` and the legacy entry points, which stay. Only if the owner reverses ruling 25 would these need adjusting: `conformance/tests/f0/halt.rs` (`halted_r()` and `ratcheted_pair()`, 4 units), `kept_derivations.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it`, and `review_m2.rs::e9_unknown_tag_frame_changes_no_state`.

## Notes for the implementer

- Do not enforce the retained-plus-skipped cap in the decoder. F0's codec fixture holds 64 skipped rows plus 32 retained entries and must still decode; the cap is the session's, at insertion (line 586).
- Keep `Skipped::push` and `Skipped::tags`: `epoch0.rs::skipped_evicts_lowest_counter_of_oldest_epoch` uses them.
- The codec needs one more cross-record check: the turn parity (M4a ruling 11, Stage C note). `m4-wrong-turn-parity-record-is-s02` fails on it today.
- `m4-limit-holds-from-stored-position` and `m4-limit-ends-only-by-chain-replacement-read-from-view` fail on `Capped` today because the baseline's cap reads RAM A, not the stored A (G2). M3 fixes that.
- `resync::chain_replaced` is a placeholder (`acked: u32::MAX`); G14 needs A = 0, no a, no F, m = 0.

## Stage B results (2026-11-23)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m4b --no-fail-fast` on the baseline plus this oracle: 0 passed, 54 failed, 0 ignored. Wall time 29.3 s, almost all in `m3-cap-liveness-across-step` (its reference model and four controls). `-- --list` prints 54 tests, equal to the checklist. `make conformance-list MILESTONE=m4b`: pass 0, not-implemented 49, fail 5, missing 0. The build has no warnings, `cargo fmt --check` is clean, and clippy reports nothing in `tests/m4b*` (it still reports three `type_complexity` findings in the frozen `tests/m3/support.rs` and one in `src/record_bounds.rs`, neither touched here).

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
| `m4-wrong-turn-parity-record-is-s02` | fail | `m4b/halt.rs:646` c = 0, Wait, I: the wrong turn parity decoded (ruling 11) |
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
| `m3-cap-liveness-across-step` | fail | `m4b/liveness.rs:2044` assertion `left == right` failed: G14: resync::chain_replaced() is A = 0, no a, no F, m = 0 |

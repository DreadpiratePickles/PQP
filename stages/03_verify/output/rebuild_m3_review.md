# Milestones M3 (resync) and M4a (pure ratchet): Stage E independent review

**Verdict: PASS WITH FIXES (test-only fixes, done).** The reviewer made this verdict conditional on the gates it could not finish. The maintainer, who wrote none of this code, ran them on 2026-11-25; all passed (see "Gate runs of 2026-11-25"). Every fix is a new test. No line of `crates/cairn-core/src` was changed by this review.

Reviewed: branch `m3/build` at `3898b0618e6c7db91c52ed3b2f7dc6a037bc7c68` (pull request 32), M3 against `ORACLE_m3` = `873bc15`, M4a against `ORACLE_m4a` = `9f05b87`, both on `ORACLE_f0` = `7bd81dc`. Date 2026-11-24. This review re-froze `ORACLE_m3` twice: `289c53b` (five units, 76 in all), then `2d5651e` (a call to `aead::seal`, which `main` removed, becomes `try_seal`; no assertion changed). The reviewed code did not change; `main` at `24903ee` was merged in afterwards.

Who: a first reviewer session (Kimi) ran most of the 43-edit sweep, wrote a draft and stopped at its usage limit. A second session (Claude) that wrote none of the Stage D code treated that draft as claims, checked each, finished the runs, added 20 mutations and wrote this page. This is a review by AI sessions. No human cryptographer has seen it.

Scope: plan Section 4.2 (M3) and the M4a half of 4.3. M4b (the ratchet wired to the session) is not in it.

## Source review

The `ORACLE_m3..tip` diff, `resync/{sender,receiver}.rs`, `session.rs`, `session/{sync,window,send,compose,receive,commit}.rs`, `ratchet/machine.rs`, the M3 and M4a bodies and the reference model were read.

1. Resync state is in the hot record and rebuilt at load; the boot RESYNC is composed from stored state. Three values are RAM only: the limiter reference, the rule (g) marker and what a legacy receipt left owed. They are so by G6 and decisions.md (M3 Stage D), and a loss of them costs delay, not safety.
2. Commit before release holds on every send, receive and emission path. Own mutations X03 to X05 and X20 attack it.
3. No resync entry seals two plaintexts on any path read: an entry's block is raised to the lease first, a retransmission is the stored frame, and a failed commit puts RAM back (X20).
4. R9: no panic, unwrap, indexing or unchecked arithmetic in the files this milestone may write (gaming check 7). Comparisons of secrets go through `SecretBytes` equality or a `verify_*` function.

## Findings

| ID | Class | What | State |
|---|---|---|---|
| M3R-1 | Important, test | G9's report comparison could ignore the report's epoch and treat an older block as covered (P03). Unreachable within one epoch, so only M4b would meet it | Unit `m3-rule-f-reply-stale-report-is-fresh` |
| M3R-2 | Important, test | Rule (g) could act on every behind report of a block (P14). The draft called this equivalent; the new unit separates it at a block already marked and away from the announced block | Unit `m3-rule-g-acts-once-in-its-block` |
| M3R-3 | Important, test | `load` could release the frozen frame on a `Retransmit` decision (P02). The draft called the branch dead; a capped boot that still holds its announcement reaches it | Unit `m3-capped-load-leaves-retransmission-to-poll` |
| M3R-4 | Important, test | The window tags could be rebuilt for every frame: a denial-of-service cost §7.5 forbids (P09). The draft called this equivalent; the two un-ignored cost tests compare two frame types that both pay it | Unit `m3-unknown-frame-does-not-rebuild-the-window`, by time |
| M3R-5 | Important, test | `take_resync` could keep its RAM state after a failed commit in a capped period (X20) | Unit `m3-failed-legacy-capped-resync-is-never-retransmitted` |
| M3R-6 | Minor, open | Rule (g)'s marker: in states no unit samples, the reference model and the code differ. The model's block-start seal leaves `g_block` alone and any seal clears a pending (g); the code marks the announced block on a (g) seal and keeps a pending (g) across a seal for another rule. Line 602's wording allows both. The effect is when a frame goes out, not which entry it uses. The code follows the recorded ruling (decisions.md, M3 Stage D item 2) | For the owner and G3; not blocking |
| M3R-7 | Minor, test | X06 and X13 are killed only by the `cairn-core` suite. `make conformance-done` alone would not see them | Recorded |
| O-A | Minor, doc | A comment in `crates/cairn-core/src/resync.rs` names `resync/legacy.rs`, deleted by M3. The file is pinned by the F0 oracle (`oracle_files.txt`), so it is recorded and not edited | Recorded |
| O-B | Minor, R10 | `ratchet/machine.rs` `copy` moves a key through `*secret.expose()`, a stack temporary that is not wiped. The same class as M2-F5 rest (the stack is not checked) | Recorded |
| O-C | Minor, gate | Gaming check 7 as literally written fails before it reaches `cairn-core`, because path dependencies are linted too. Run with `--no-deps` it reports one denied line, the `unwrap` at `ratchet/legacy.rs:275`, a file M3 and M4a may not edit and M4b deletes | Recorded |

## Mutation results

Each mutation is one edit in a disposable worktree at the reviewed tip, with a build cache per worker. Killed means a named test failed by assertion (or a `NotImplemented` or panic the mutation caused), never a compile error. Survivors of `--test m3` (or `m4a`) were run against the `cairn-core` suite, and where a path is F0's, `--test f0`.

**Totals: 63 mutations (43 in the sweep, 20 of this reviewer). 60 killed, 3 equivalent, 0 survived.** Against the oracle as first frozen, five (P02, P03, P09, P14, X20) survived every suite; each is killed by the unit named above, which passes on the unchanged code.

| ID | Mutation | Result | Killing test |
|---|---|---|---|
| P01 | flag threshold | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| P02 | capped boot releases F | killed, new unit | `m3_capped_load_leaves_retransmission_to_poll` |
| P03 | G9 report comparison | killed, new unit | `m3_rule_f_reply_stale_report_is_fresh` |
| P04 | kept block cleared by any message | killed | `m3_cap_liveness_exhaustive_small` |
| P05 | rule (b) at block 0 | killed | `m3_rule_b_not_at_block_zero` |
| P06 | G5 reuses the announced block | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| P07 | lease not raised | killed | `m3_boot_resync_sealed_at_load` |
| P08 | window top one short | killed | `m3_entry_derivation` |
| P09 | window rebuilt every frame | killed, new unit | `m3_unknown_frame_does_not_rebuild_the_window` |
| P10 | a drop does not raise r | killed | `m3_dropped_resync_consumes_its_entry` |
| P11 | ack for another epoch | killed | `m3_on_receipt_raises_a_only_for_current_epoch` |
| P12 | backward reference kept | killed | `m3_timer_anomalies` |
| P13 | capped read from RAM | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| P14 | rule (g) twice | killed, new unit | `m3_rule_g_acts_once_in_its_block` |
| P15 | G7 news ignored | killed | `m3_cap_liveness_trace_replay` |
| P16 | headroom plus one | killed | `m3_fresh_resync_headroom` |
| P17 | G9 report not compared | killed | `m3_first_resync_of_capped_period_at_most_a_plus_240` |
| P18 | sending counts as heard | killed | `m3_cap_liveness_trace_replay` |
| P19 | backward schedule not reset | killed | `m3_timer_anomalies` |
| P20 | cap release per commit | killed | `m3_release_is_reported_to_caller` |
| P21 | refused send emits a RESYNC | killed | `m3_capped_send_refused_without_state_change` |
| P22 | rule (c) RAM only | killed | `m3_cap_liveness_trace_replay` |
| P23 | body withheld on emission failure | killed | `m3_failed_emission_commit_still_delivers_body` |
| O04 | limiter bypass | killed | `m3_limiter_ram_only` |
| O05 | kept never dropped | killed | `m3_cap_liveness_trace_replay` |
| O06 | legacy commit removed | killed (`--test f0`) | `f0_failed_resync_commit_is_never_retransmitted` |
| O07 | capped flag forced to zero | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| O10 | resync jump removed | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| O11 | equal time treated as backward | equivalent | see below |
| O12 | limiter not reset on a message | killed | `m3_limiter_resets_on_other_frame` |
| O14 | lease write removed | killed | `m3_boot_resync_sealed_at_load` |
| O15 | cap logic bypassed | killed | `m3_both_capped_many_boots_then_contact_recovers` |
| O16 | candidate bound removed | equivalent | see below |
| O18 | accepted RESYNC not committed | killed | `m3_cap_liveness_trace_replay` |
| R01 | turn parity inverted | killed | `m4_absorb_oldest_only_when_confirmed` |
| R02 | echo ignores the absorb flag | killed | `m4_s9_2_ratchet_11` |
| R03 | zero DH does not halt | killed | `m4_s9_2_ratchet_04` |
| R04 | proposer pops at acceptance | killed | `m4_proposal_repeats_until_answered` |
| R05 | R-04 notice removed | killed | `m4_r04_emits_show_error` |
| R06 | epoch saturates | killed | `m4_epoch_limit_no_proposal` |
| R07 | send commit removed | killed | `m3_boot_resync_sealed_at_load` |
| R08 | drop commit removed | killed | `m3_dropped_resync_consumes_its_entry` |
| R09 | unconfirmed key absorbed | killed | `m4_absorb_oldest_only_when_confirmed` |

This reviewer's own:

| ID | Mutation | Aimed at | Result | Killed by |
|---|---|---|---|---|
| X01 | boot seals while capped (plan list 2, applied faithfully) | cap | killed | m3, 10 units |
| X02 | line 606 replies with the frozen frame (plan list 3, faithfully) | liveness | killed | m3, 6 units |
| X03 | emission released although its commit failed | commit before release | killed | m3, 3 units |
| X04 | state kept after a failed emission | commit before release | killed | `m3_resync_released_only_after_commit` |
| X05 | body delivered although the receipt commit failed | commit before release | killed | `m3_failed_emission_commit_still_delivers_body` |
| X06 | an M-06 RESYNC does not consume its entry | replay | killed, core suite | `v06_receive_power_loss_never_delivers_a_body_twice`, `m06_drop_erases_the_entry_and_counts` |
| X07 | r not raised on acceptance | replay | killed | m3, 26 units |
| X08 | R-02 evaluated before R-06 | halt order | killed | `m4_epoch_limit_proposal_halts` |
| X09 | Halted not checked first | halt order | killed | `m4_s9_2_ratchet_21` |
| X10 | the halt is not stored | halt order | killed | f0, 3 units |
| X11 | window top wraps | R9 | equivalent | see below |
| X12 | cap arithmetic wraps | R9 | killed | `m3_extreme_values` |
| X13 | no skip to the lease on load | entry reuse | killed, core suite | 3 tests |
| X14 | no snapshot before a RESYNC receipt | commit before release | killed | m3, 2 units |
| X15 | RNG drawn after the failed test | R9 | killed | `m4_r04_emits_show_error` |
| X16 | an ack beyond range accepted | R9 | killed | `m3_extreme_values` |
| X17 | `poll` works on a halted session | halt order | killed | f0, 3 units |
| X18 | load of a halted session seals | halt order | killed | `m3_capped_state_reported_at_boot` |
| X19 | boot_due kept after the boot RESYNC | replay | killed | m3, 8 units |
| X20 | `take_resync` keeps RAM after a failed commit | commit before release | killed, new unit | `m3_failed_legacy_capped_resync_is_never_retransmitted` |

### The three equivalents

- **O11.** `next_ok` is always `reference + interval` and the interval is at least 60,000 ms. At a reading equal to the reference the original refuses without touching state. The mutant takes the backward branch, which refuses and writes the same two values. Other readings behave alike.
- **O16.** Every caller of the trial function passes at most `MAX_CANDIDATES`: `recv` and `on_frame` pass the constant, and the node's budget starts at 4 and only falls. `open_counted` also stops at four trials.
- **X11.** `block < max_block <= 2^19` and `block > b` are checked first, and every window in `spec()` or the scaled parameters is far below 2^31, so the sum cannot wrap.

### Corrections to the first reviewer's draft

P02 and P09 were called equivalent and are not; P14 was called equivalent and M3R-2 retracted, and is not; P03's text said any report was accepted when F is not current, but the mutant keeps that test. The sweep has 43 edits, not 42.

### Limits of this evidence

The liveness search is bounded (8 moves from 11 start states, scaled constants) and covers one classical epoch. The M3R-4 unit and `v10` measure time. The unit takes the best of five rounds and leaves about a factor of six against a threshold of one quarter, and was stable on a machine with a load average near 140; a hook that counts derivations would be better and needs a code change. Mutations are the ones listed, not all possible ones.

## Gaming checks

`stages/02_build/loop/m3/gaming_checks.txt` (2026-11-25). Checks 1, 1b, 3 to 6 and 8 to 10 pass. Check 2 passes with one recorded exception: `crates/cairn-core/tests/node.rs` was adjusted (decisions.md, M3 Stage D item 8, under the owner's grant of 2026-11-22). Check 7 is O-C.

## Commands and exit statuses

Run on the content of this commit (the source and tests of `b836cbb` with the five `#[ignore]` lines removed), build caches private:

| Command | Exit |
|---|---|
| `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked --no-fail-fast` (with the five formerly ignored tests) | 0 |
| the same with `--exact` and the seven named tests (`v08_...`, `m10_...`, the five formerly ignored) and `m3_limiter_schedule_anomalies_and_reset` | 0, 8 ran, 8 passed |
| `cargo tree -e features` (core; conformance `-i cairn-core`; every workspace member) | 0 |
| `shasum -a 256 -c` of the f0, m3 and m4a `oracle.sha256` | 0 |
| gaming check 7 clippy, as written | 101 (O-C) |
| the five new units, at `3898b06` plus the new test files | 0 |
| `cargo fmt --check` on `conformance/` | 0 |
| `python3.11 scripts/check_protected.py --require-core protected.sha256` | 0 |

`review_m2.rs` `e16` stays ignored (R7-09 is the owner's).

## Gate runs of 2026-11-25

The F0 checklist is marked done as well (maintainer's decision): its 47 units pass, and `make conformance-done` now guards them.

At `db3b708` (`e40dab8` with `main` merged: documents and models only), load average 90 to 165 from other work. `conformance-done` and the `cairn-core` suite also had the checklist statuses set to `done`.

| Command | Result | Wall time |
|---|---|---|
| `make conformance MILESTONE=m3` | exit 0, 76 passed | 2,251 s |
| `make conformance MILESTONE=m4a` | exit 0, 37 passed | 4 s |
| `make conformance MILESTONE=f0` | exit 0, 47 passed | 559 s |
| `cargo test ... --test m2_heap_scan` | exit 0, 3 passed | 5 s |
| `make conformance-list MILESTONE=m3` | exit 0, pass 76 of 76 | 989 s |
| `make conformance-list MILESTONE=m4a` | exit 0, pass 37 of 37 | 2 s |
| `make verify` | exit 0 | 1,024 s |
| `make conformance-done` (with F0, M3 and M4a `done`) | exit 0 | 1,585 s; 782 s of CPU |
| `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked --no-fail-fast` | exit 0, 1 ignored (`e16`) | not timed |

The M3 wall times exceed plan N25's 20 minutes on the loaded machine; the CPU time of the whole of `conformance-done` is under it.

## Open at pause 2026-11-25 (closed the same day, see above)

Paused on the owner's instruction. `make conformance MILESTONE=m3` was killed while running; it has no result.

**Done.** All seven sweep survivors and 20 own mutations adjudicated; the five new units; two oracle re-freezes (`289c53b`, `2d5651e`); merge of `main` (`24903ee`); the source review; the five `#[ignore]` removals; status wording in `README.md`, `docs/status.md`, `crates/cairn-core/README.md`, `conformance/README.md`, which says the verdict is open.

**Not run on this branch tip.** In this order, not through a pipe:

1. `make conformance MILESTONE=m3` (expect 76), `MILESTONE=m4a` (expect 37), `MILESTONE=f0` (expect 47)
2. `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`
3. `make conformance-list MILESTONE=m3` and `MILESTONE=m4a` (gaming check 8)
4. Set every unit's `status` to `done` in `stages/02_build/loop/m3/checklist.json` and `m4a/checklist.json` (text replacement of `"status": "pending"`; nothing else changes), then `make conformance-done`
5. `make verify`, once, in the background with a notification

**Then.** Write `stages/02_build/loop/m3/gaming_checks.txt`, fill the command table, set the verdict line, change "open" back to the verdict in the four status pages, update the session log, `make push-check && git push origin m3/build`, and tell the controller. The pull request is not merged by the reviewer.

**Decisions.** A survivor is accepted only if shown equivalent (three are). Code was not changed for any survivor: each gap was in the tests. `m3-capped-load-leaves-retransmission-to-poll` follows decisions.md M3 Stage D item 7, stricter than oracle point 6. O-A is not edited because the F0 oracle pins the file. M3R-6 is left for the owner and G3. Whether to mark the F0 checklist done is the controller's.

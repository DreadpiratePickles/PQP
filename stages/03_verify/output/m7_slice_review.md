PASS WITH FIXES: 0 high, 2 medium (both gate gaps), 4 low (two test gaps, a ruling-text gap, stale pages)

# M7 slice review (Stage E): node on ratcheting sessions, the M7 fixes, R7-C7

One AI session (Claude, Opus) wrote this review. It wrote none of the code, none of the tests and none of the oracles under review, and no human has checked it. It does not say the slice is correct. It says what was read, what was run and what came out.

- Reviewed: `git diff origin/P=QP...origin/pqp/u2-m7`, 97 files, tip `f81bd91d0207c85db97d12ae8456fdbd076666bd`, on branch `pqp/review-m7-slice`.
- This review commits this file and `crates/cairn-core/tests/m7_slice_review.rs` (two probes, below). No other file was changed.
- Every mutant and planted fault ran on scratch copies of the tip (`S/acc`, `S/mut`), each with its own Cargo target directory. The worktree's `crates/` was never edited.

## Read

- In full: `CLAUDE.md`; `stages/02_build/loop/m7/progress.md`; `stages/02_build/loop/c7/progress.md`; `m7_node_review.md` and `m7_fix_review.md`, including its appendix scripts; `c7_oracle_review.md`; ruling R7-C7 as corrected by `f81bd91`; decisions.md entries of 2026-11-25 and 2026-11-26.
- From the diff: `resync/receiver.rs`, `session/window.rs`, `node/carrier.rs`, `node/rows.rs`, `node/wiring.rs`; the C7 build commit (`2e455a8`); the removal of the classification (`c0b64fc`); every changed test file (Q4); `conformance-pairing/`; the README and status pages.
- Specification v0.3 §7.4 to §7.6 (the lines the ruling and the units cite). §9 only where rule (g) and G11 use the epoch.
- Not read line by line: `conformance/tests/c7/search.rs` (1,550 lines); the bodies of the C7 units beyond `c7-older-report-changes-nothing`, `c7-rule-g-ignores-older-report` and the header of `c7-lookahead-kept-when-entry-0-overtaken`; `session/place.rs`, `create.rs` and `combine.rs` beyond what the earlier reviews covered.

## Findings

| ID | Severity | Finding | Evidence | Fix wanted |
|---|---|---|---|---|
| M7S-1 | Medium, gate | **No automated gate runs any C7 unit.** All 12 units in `stages/02_build/loop/c7/checklist.json` are still `pending`, so `make conformance-done` skips the milestone: its log lists f0, m1, m3, m4a and m4b only. `make verify` and CI run conformance `spec_reader` only. The C7 build therefore rests on `make conformance MILESTONE=c7` run by hand. In this review the C7 binary was the first to fail for 7 of the 39 hand mutants (1, 4, 6, 7, 9, 13, 16) and for 10 of the 13 planted faults that `accept-smoke` does not see (Q3). Not run: whether a binary later in the order also kills those, because each run stopped at the first failing binary. | `logs/g_conf_done.log`; `grep -c '"status": "done"' c7/checklist.json` gives 0 | Mark the 12 units `done` (the controller's step after the build passes; `make conformance MILESTONE=c7` exits 0 at the tip). |
| M7S-2 | Medium, gate | **`conformance/tests/m2_heap_scan.rs` runs in no automated gate.** It holds the M7R-4 units (`m7_*`, 7 tests) and the M7FR-2 units (`m7fr2_*`, 4). `make verify` runs only `spec_reader` of the conformance package, and CI runs only `make verify`. The pairing scan `conformance-pairing/` is in `make verify`, but the session scan, which holds the slice's headline R10 fix, is not. A regression of `session/place.rs`, `combine.rs` or `session/ratchet.rs::Row` would merge green. The cairn-core README (line 105) states the gap. Nothing else gates it. | Makefile `verify`; `.github/workflows/verify.yml` runs `make verify`. The scan passes at the tip: 16 passed in the test profile and 16 in release | Add `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`, and its `--release` twin, to `make verify` (additive, like M7R-5). |
| M7S-3 | Low, test gap (R7-C7 item 3) | **The older-epoch G11 reading of item 3 is held by no test when A > 0.** Mutant 14 makes the rule (g) gate ignore the epoch, so a report of an older epoch whose `ack_block` is below the current A is suppressed instead of counting as block 0. It survives every test binary of the repository (57 binaries, list in `S/mut_bins.txt`). `m3_rule_g_fires_on_older_ack_epoch` kills G11's removal (mutant 15) but not this mutant. Probably no frame sequence reaches the state, for the reason C7O-7 gives. The ruling names the reading explicitly, though, and the code gets it right (the gate tests `fields.ack_epoch == sending_epoch`). Related: the equal report (C7O-8) is pinned only at the accept level. Mutant 12 (`<=`) is killed by `c7_delivers::seeds_of_faults_a03_and_a16_deliver_under_strict` alone, and no unit asserts that rule (g) acts on an equal report at real frames. | Q6 rows 12, 14, 15 | A defensive unit beside `c7-older-report-changes-nothing`: A > 0 set through the codec, a report of the older epoch with `ack_block` below A, rule (g) owed. Also a unit for the equal report at real frames, as C7O-8 asked. |
| M7S-4 | Low, ruling text | **The rule (g) gate is wider than the text of the ruling.** Items 1 to 5 are written for "accepting a late RESYNC(j) with j = b", and the ruling says "Nothing else in §7.6 changes". `accept_fresh_resync` applies the gate (`older`) to every fresh RESYNC, j > b included. The README (line 7) and the prototype C+g the oracle reviewed read it the same wide way. No difference was found at real frames. Within one chain an accepted fresh RESYNC carries the newest report, and a retained chain has no window (C7O-7), so the difference is probably unobservable. It is still a reading the ruling does not state. | `session/window.rs` lines 191 to 205 | Either the ruling says "any fresh RESYNC" in items 2 and 3, or the gate is limited to `j == b`. The first fits the code, the oracle and the README. |
| M7S-5 | Low, test gaps (node) | **Four node mutants survive the repository's tests.** This review's probes now kill two of them. (a) 36: `send` goes on after a refused promotion commit. That breaks decision item 4 of 2026-11-25, "must succeed before the session sends". Now killed by `a_send_whose_promotion_commit_is_refused_sends_nothing`. (b) 39: `clear_row` keeps the held boot RESYNC of a deleted row. When a new session takes that index, `release` sends the deleted session's RESYNC: the probe fails at its assertion with the mutant. Now killed by `a_held_boot_resync_of_a_deleted_session_is_never_sent`. (c) 28: `forget_owed_results` keeps an earlier RESULT paired owed. Reachable only if a promotion commits during a pairing in a call that then fails. Still survives. (d) 34: `refusal_shown` is never reset, so M7R-3's "until a poll of that row succeeds" (fix choice (b) of 2026-11-25) is unpinned. Still survives. | Q6; probe file | Adopt the two probes, or equivalents, into the slice's own tests. Add tests for (c) and (d). |
| M7S-6 | Low, documentation | **The status pages contradict the tip.** (1) `crates/cairn-core/README.md` line 23 ("measured by a scratch probe only (no gate covers them)", "does not check ... the pairing machines") and line 66 ("No gate's heap scan covers the pairing machines"): `conformance-pairing/` now covers them in `make verify`. (2) `docs/status.md` row 72: "`make accept-smoke` exits non-zero" and "`make verify` does not enable `test-hooks`". Both are false now (M7R-5, R7-C7). (3) `docs/RESUME.md` line 91: "Its known failure is M7-F1". The run is now 0 of 800. | `make accept-smoke` and `make verify` logs | Correct the sentences when the slice merges. |

No implementation defect was found in the C7 build or in the fixes. No safety assertion was found weakened (Q4).

## 1. Earlier findings: closed in code, with a test?

| Finding | Closed? | Code; test |
|---|---|---|
| M7R-1 | Yes | `Row::promotion_owed` and `result_owed`, shown after the commit (`node/carrier.rs`). Test: `m7_review::a_promotion_committed_by_a_refused_send_is_still_shown`, un-ignored with its assertions unchanged, plus `a_late_promotion_is_shown_once_and_after_its_commit`. Mutant 31 killed |
| M7R-2 | Yes | `release_next_held` drops a held frame of a halted session. `a_held_boot_resync_of_a_halted_session_is_not_sent` (un-ignored); mutant 33 killed |
| M7R-3 | Yes, with a gap | `poll_row` shows `StoreError` once per row. `a_resync_commit_refused_in_tick_is_shown` (un-ignored). The reset is unpinned (M7S-5 (d)) |
| M7R-4 | Yes, outside every gate | `session/place.rs` builds the state in its box and `take_boxed_seed`. The `m7_*` units of `m2_heap_scan` pass in both profiles, but no gate runs them (M7S-2) |
| M7R-5 | Yes | `make verify` runs cairn-core tests and clippy with `pairing,test-hooks`: exit 0 at the tip |
| M7R-6 | Answered by ruling | R7-C7 (owner-delegated, reversible). The cryptographer's question stays in `docs/review-packet.md`. The C7 units pass, but they are in no automated gate (M7S-1) |
| M7-F1 | Yes | R7-C7. `c7_delivers::seed_4008_delivers_under_strict` and `rule_b::a_link_that_swaps_each_resync_with_its_message_heals` pass; `make accept-smoke` gives 0 of 800 |
| M7FR-1 | Yes, with a gap | `result_owed`; dropped at PAIR_START (ruling of 2026-11-26, item 1) and at a save. Five tests in `m7_fix_review.rs`; mutants 27, 29, 30 and 31 killed. The drop at a save survives (M7S-5 (c)) |
| M7FR-2 | Yes | (a) `combine` builds its IKM in one buffer; (b) `session::ratchet::Row`; (c) the pairing machines boxed, and `Node::carry` zeroes each batch (`wipe_effects`). Tests: `m7fr2_*` (4, not in a gate: M7S-2) and `conformance-pairing` (6, in `make verify`). Mutants 23 and 24 are killed there (sas, I side) |
| M7FR-3 | Yes | The classification is removed. Every planted fault A00 to A28 is now a violation in some smoke cell or is caught by a named unit (Q3) |
| M7FR-4 | Yes | README line 66 now matches the code: `Saved::take` calls `take_boxed_seed`, and the node never calls `take_seed` |

## 2. Does the C7 build implement R7-C7 exactly?

The build is `2e455a8`: `resync/receiver.rs` and `session/window.rs`, 28 added and 11 removed lines.

- **Ruling line, w = max(b, r + 1).** `window_floor` is `max(b, r + 1)` in `u64` and is used by both `WindowTags::build` and `on_resync`'s floor (`at < from`). The window holds blocks w to min(b + 256, 2^19 - 1), plus k when k < w. At r < b that is 257 fresh tags, as the amended cost line says; `m3_jump_walk_bound` asserts exactly that. Load uses the same `build` (`c7_late_resync_after_reboot`).
- **Item 1 (no position moves).** `jump_to` is `Some` only when j > b + 1. A RESYNC at b, or at b + 1, leaves `hot.recv` and the skipped keys untouched. Building the window derives resync entries only, never a message key.
- **Item 2 (older and equal reports).** `on_peer_ack` raises A only when the report is larger, so A never falls. The gate `older = ack_epoch == sending_epoch && ack_block < A`, with A read before it is raised, is strict. An equal report is therefore not ignored and the reply rules act on it, as corrected on 2026-11-26. The frame is still accepted as a frame: its entry is used once, r = k = j, and a RESYNC carries no body.
- **Item 3 (rule (g) and G11).** With `older` set, `reported` is `None`, so rule (g) does not act. Rule (f) depends on the `capped` flag, not on the acknowledgement fields, and is unchanged. A report of an older epoch is not `older`, so it still counts as block 0 under G11, whatever A is, which is the reading the ruling gives. The test gap is M7S-3.
- **Item 4.** After acceptance r = max(r, b) = b and k = b, so w = b + 1. The entry comes back only as k (`c7_late_resync_plaintext_delivered_once`).
- **Item 5.** j < b is below w and therefore not in the window: M-03, or M-07 if a hit were ever forged (`c7_resync_later_than_its_block_is_not_recognised`).
- **Beyond the ruling:** one point, M7S-4 (the gate also applies to fresh RESYNCs with j > b). Nothing else was found. The removal of the class matches the ruling's "Why". The `--strict`, `--expect-overtaken` and `--max-overtaken-percent` flags and the Makefile arguments are gone, and `accept` exits non-zero on any violation or when no conversation stepped.

## 3. Planted acceptance faults A00 to A28 against the tip

The scripts are those of the `m7_fix_review.md` appendix, with S set to this review's scratch copy and the `--expect-overtaken` argument dropped (the flag no longer exists). Two patterns moved with the C7 build and were adapted to the same meaning:

- A04 is now `window_floor(b, st) + 1` in `build`.
- A24 is the same `+ 2` on the same-epoch report, now after `if older`.

A19 is the redefined one from the appendix (rule (a) never owed at load). Each fault was built as a release `accept` binary and run over the four `accept-smoke` cells, 200 conversations each, seeds 1000, 2000, 3000 and 4000. A cell reads "violations, exit". For the 13 faults no cell sees, the same patch was applied to a scratch copy and every test binary of cairn-core (`pairing,test-hooks`), cairn-accept (release) and the conformance package was built and run until the first failing binary.

| Fault | 1000 (20% ind.) | 2000 (20% bursty) | 3000 (40% ind.) | 4000 (40% bursty) | Caught by |
|---|---|---|---|---|---|
| A00 none | 0, 0 | 0, 0 | 0, 0 | 0, 0 | (baseline) |
| A01 rule (b) never | 0, 0 | 0, 0 | 3, 1 | 10, 1 | accept |
| A02 rule (g) never | 0, 0 | 1, 1 | 3, 1 | 12, 1 | accept |
| A03 rule (g) 4 behind | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_rule_g_ignores_older_report` |
| A04 floor + 1 | 200, 1 | 200, 1 | 200, 1 | 200, 1 | accept |
| A05 window 8 | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_resync_after_data_of_its_block_is_accepted` and 4 more C7 units |
| A06 no look-ahead | 0, 0 | 1, 1 | 0, 0 | 0, 0 | accept |
| A07 look-ahead entry 0 missing | 2, 1 | 2, 1 | 4, 1 | 1, 1 | accept |
| A08 skipped dropped | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_late_resync_moves_no_position`, `c7_lookahead_kept_when_entry_0_overtaken` |
| A09 kept not held | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_late_resync_after_reboot` and 5 more C7 units |
| A10 rule (c) never | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `m3_rule_c_report_stale` and 5 more M3 units |
| A11 G11 removed | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `m3_rule_g_fires_on_older_ack_epoch`, `m3_new_epoch_loss_is_bounded` (m4b target) |
| A12 rule (g) not latched | 0, 0 | 1, 1 | 3, 1 | 12, 1 | accept |
| A13 no window ahead | 0, 0 | 1, 1 | 0, 0 | 0, 0 | accept |
| A14 RESYNC no jump | 5, 1 | 11, 1 | 9, 1 | 19, 1 | accept |
| A15 late skipped frame raises floor | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_lookahead_kept_when_entry_0_overtaken` |
| A16 look-ahead lost if entry 0 overtaken | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_lookahead_kept_when_entry_0_overtaken` (the C7 record also names `m2_receive::lookahead_recognises_block_b_plus_1_and_nothing_beyond`; not reached here) |
| A17 heard not cleared at entry | 0, 0 | 0, 0 | 1, 1 | 5, 1 | accept |
| A18 rule (g) once ever | 0, 0 | 0, 0 | 1, 1 | 0, 0 | accept |
| A19 boot RESYNC never | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_rule_g_ignores_older_report` (it expects R's boot RESYNC) |
| A20 RESYNC after message same tick dropped | 1, 1 | 0, 0 | 1, 1 | 5, 1 | accept |
| A21 floor jumps 2 on message | 0, 0 | 1, 1 | 3, 1 | 11, 1 | accept |
| A22 floor jumps on message index > 0 | 0, 0 | 1, 1 | 3, 1 | 11, 1 | accept |
| A23 rule (g) answer lost if behind frame late | 0, 0 | 0, 0 | 0, 0 | 1, 1 | accept |
| A24 ack bug in report | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_rule_g_ignores_older_report` |
| A25 jump at exactly b + 1 lost | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_cap_liveness_reorder_small` |
| A26 proposal at twice the cadence | 104, 1 | 120, 1 | 116, 1 | 103, 1 | accept (`NeverStepped`) |
| A27 retained chain dropped | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `m3_retained_chain_has_no_resync_window` and 5 m4 units (m4b target) |
| A28 look-ahead frame not advancing | 0, 0 | 0, 0 | 0, 0 | 0, 0 | `c7_late_resync_moves_no_position`, `c7_lookahead_kept_when_entry_0_overtaken` |

**Caught by neither: none.** 15 faults are violations in at least one cell, and the other 13 are caught by named units. With the class gone, no cell can count a conversation instead of failing it: every failed conversation is a violation and exits 1. One caveat carries M7S-1: 10 of the 13 unit-caught faults were first caught by the C7 target, which no automated gate runs. A03 and A16 no longer lose a message in the drain, because with C7 a frame overtaken there is accepted. The oracle record says the same, so their only guard is the unit level.

## 4. Existing tests changed or deleted in the slice

Tests added in the slice and changed again within it are listed where they were weakened or retired. The `m7_node_review.md` table covered the changes up to `98f6c34`; this review re-read the diff of each and agrees.

| Test | Change | Reason recorded | Safety assertion weakened? |
|---|---|---|---|
| `epoch0`, `kept_derivations`, `m2_receive`, `m2_send_and_state`, `review_m2`, `review_m2_fix` | `cfg(feature = "test-hooks")` only | decisions 2026-11-25 item 7; run by `make verify` (M7R-5) | No: byte-identical, and now gated |
| `rule_b` | 5 legacy tests gated; `a_lost_boot_resync_heals_through_rules_b_and_g` split into a frozen-epoch run that keeps every assertion and a ratchet twin; the swapped-link test un-ignored (`10e70f3`) | owner's grant of 2026-11-22; M7; R7-C7 | No: no-reuse, delivered-once and every-I-message assertions kept in both runs |
| `boot_lease_power::two_boots_without_a_message_never_reuse_an_entry` | `Sends34` case: R's second boot may seal no RESYNC | G8 (a chain that sealed nothing); grant of 2026-11-22 | No: the tag-differs (no reuse) check stays whenever a second RESYNC exists, and every power-cut point still runs |
| `m4b_session` (power-loss test), `m4b_review` (3 tests, helper) | Gated; `load_resumes_at_the_leased_block_in_every_epoch` added; the conversation books released frames | M7 | No: the twin asserts the same through `load`; booking is stronger |
| `node::a_capped_send…`, `node_power` (6 to 4 cut points), `node_support`, `wiring_*`, `pairing_e2e`, wallet-link support | Types; one byte-identical RESYNC allowed at pacing; cut points per commit | node review table | No |
| `conformance/tests/m3/model.rs` (two window lines), `m3/receiver.rs` (`m3_window_bounds`, `m3_window_stops_at_last_block`, `m3_jump_walk_bound`), `m3/session.rs` (`m3_reply_after_message_frame_is_fresh`: the M-03 line becomes `let _ = lost`) | Adjusted to w = max(b, r + 1) | R7-C7 and C7O-2 to C7O-5; erratum part 6; `ORACLE_m3` re-frozen (hash check exit 0) | No: b - 1, the top, b + 256, b + 257 and rule (c) at 256 are kept. The removed line asserted the old window, and the lost reply is never delivered there |
| `crates/cairn-accept/tests/overtaken.rs` (15 tests, added in this slice by `87e47ca`, deleted by `c0b64fc`) | Retired with the class | R7-C7; replacements `c7_delivers.rs` (2) and `checker_sensitivity.rs` (`a_dead_direction_is_a_violation`, `a_lost_probe_when_the_healing_resyncs_are_dropped_is_a_violation`) | No: they tested a classification that excused failures. The planted drain faults stay violations |
| `smoke::probe_not_delivered_seed_4008_loss40_bursty` (ignored) | Deleted | Replaced by `c7_delivers::seed_4008_delivers_under_strict` (C7O-6); controller lifted its ignore (`f81bd91`, oracle hash re-recorded) | No |
| `m7_review` (3 reproductions), `m7_fix_review::a_kept_promotion_is_not_shown…` | `#[ignore]` removed | fixes M7R-1 to M7R-3, M7FR-1 | No: assertions unchanged (diff read) |
| `m7_fix_review::a_kept_result_paired_waits_while_a_pairing_runs` | `[Paired]` after the failed ceremony becomes `[]` | ruling of 2026-11-26 item 1 | No: UI output only, not a safety assertion |
| `conformance/tests/m2_heap_scan.rs` | Append only (0 removed lines) | | No |

## 5. Heap and stack claims against the scans

| Claim | Source | What the scans show at the tip |
|---|---|---|
| A state wipes its keys; no stale `S_0`, `B_init` or `x_0` in a freed session box (install, step, replace, load, refused install, loaded rows) | cairn-core README l. 23 | `m7_*` units pass, 16 of 16 in the test and the release profile. True as stated, but not gated (M7S-2) |
| `combine` frees no `RK_c` or component secret; an applied step frees no new `CK` or `RSK` | README l. 23 | `m7fr2_*` pass in both profiles |
| Pairing machines: "measured by a scratch probe only (no gate covers them)"; the scan "does not check ... the pairing machines" | README l. 23, l. 66 | Stale. `conformance-pairing` (6 tests, `make verify`, and 6 of 6 in release here) asserts that no freed block holds `PRK_rng`, the ephemerals, the KEM secrets, `S_0` or `B_init` (and `x_0` on R), in optical, sas and sas-rejected modes, through the drop (M7S-6) |
| `Node::carry` zeroes each batch's buffer | `2c75a88`, wiring.rs | Confirmed: mutants 23 and 24 fail `sas_initiator_frees_no_pairing_secret` and `sas_rejected_initiator_frees_no_pairing_secret` |
| Allocator copied verbatim from `m2_heap_scan.rs` blob `07ddd4b` lines 24-25, 33-139, 306-309 | `conformance-pairing/README.md` | Confirmed: each range occurs byte for byte in `pairing_heap_scan.rs` |
| Stack: wiped 16 KiB before a state is built and before an install; copies remain while a pairing runs; registers, pieces under 32 bytes and riscv32 not measured | README l. 42 | Not measured by this review. No gate scans the stack; the claim says so honestly |

## 6. Hand mutants

There are 39 mutants. Each sits behind a runtime switch (`crate::mu(k)`, `MUT=k`) in one scratch build. The 57 test binaries are listed in `S/mut_bins.txt`: cairn-core with `pairing,test-hooks`, cairn-accept (release), the whole conformance package and `conformance-pairing`. They ran in order, with the targeted binaries first, and stopped at the first failing binary. `MUT=0` passes all of them.

| # | File | Mutant | Result |
|---|---|---|---|
| 1 | receiver | w = max(b, r): block r fresh again | killed: `c7_resync_after_data_of_its_block_is_accepted` and 4 more |
| 2 | receiver | w = max(b, r) + 1 (line 604 as written) | killed: `seed_4008_delivers_under_strict` |
| 3 | receiver | `on_resync` refuses j = w | killed: `seed_4008_delivers_under_strict` |
| 4 | receiver | RESYNC at b or b + 1 reported as a jump | killed: `c7_resync_after_data_of_its_block_is_accepted`, search |
| 5 | receiver | accepted RESYNC leaves r unraised | killed: `seed_4008_delivers_under_strict` |
| 6 | receiver | accepted RESYNC leaves k unset | killed: `c7_late_resync_moves_no_position` and 4 more |
| 7 | receiver | window top b + 255 | killed: `c7_resync_after_data_of_its_block_is_accepted` and 3 more |
| 8 | receiver | dropped resync entry does not raise r | killed: `m3_dropped_resync_consumes_its_entry` |
| 9 | receiver | k cleared only after block k (R7-29) | killed: `c7_resync_before_its_block_is_recognised_once` and 3 more |
| 10 | receiver | block field not checked | killed: `m3_resync_plaintext_must_match_entry` |
| 11 | receiver | `ack_block >= 2^19` not refused | killed: `m3_extreme_values_never_panic` |
| 12 | window | equal report ignored by rule (g) | killed: `seeds_of_faults_a03_and_a16_deliver_under_strict` only (M7S-3) |
| 13 | window | rule (g) acts on an older report | killed: `c7_rule_g_ignores_older_report` |
| 14 | window | gate ignores the epoch (G11 with A > 0) | **survives** (M7S-3) |
| 15 | window | G11 removed | killed: `m3_rule_g_fires_on_older_ack_epoch` |
| 16 | window | rule (g) at three behind | killed: `c7_rule_g_ignores_older_report` |
| 17 | window | rule (g) latch ignores `at_announced` | killed: `m3_cap_liveness_trace_replay` |
| 18 | window | rule (f) not owed for a fresh capped RESYNC | killed: `the_reply_to_a_promoting_frame_waits_for_the_table_commit` |
| 19 | window | jump not applied | killed: `seed_4008_delivers_under_strict` |
| 20 | window | reopened kept reply bypasses the limiter | killed: `m3_limiter_resets_on_other_frame` and 2 more |
| 21 | window | fresh RESYNC not "heard" | killed: `rule_b::a_reopened_kept_resync_is_not_heard` |
| 22 | window | cap release not reported | killed: `a_capped_send_is_refused_and_its_release_is_reported` |
| 23 | wiring (`carry`) | effects buffer not wiped | killed: `sas_initiator_frees_no_pairing_secret` |
| 24 | wiring | `wipe_effects` clears without zeroing | killed: same |
| 25 | wiring (`carry`) | effects after a failed I save still carried | killed: `i_reports_only_failed_after_a_failed_save` |
| 26 | wiring (`carry`) | seed taken after the effect is moved out of its slot | survives; **equivalent for the heap**: `wipe_effects` zeroes the slot's old bytes, and the remaining copy is on the stack, which no gate scans |
| 27 | wiring (RESULT) | PAIR_START keeps owed RESULT paired | killed: `an_owed_result_paired_is_dropped_when_a_pairing_with_another_peer_starts` |
| 28 | wiring (RESULT) | a save keeps an earlier RESULT paired owed | **survives** (M7S-5 (c)) |
| 29 | wiring (RESULT) | a save keeps the replaced row's status owed | killed: `the_replacing_session_shows_result_paired_once_at_its_own_promotion` |
| 30 | carrier (RESULT) | RESULT paired sent while a pairing runs | killed: `a_result_paired_that_falls_due_during_a_pairing_is_not_held` |
| 31 | carrier (RESULT) | RESULT paired never owed at promotion | killed: `a_kept_promotion_sends_result_paired_once` |
| 32 | carrier | reply released though the promotion commit failed | killed: `the_reply_to_a_promoting_frame_waits_for_the_table_commit` |
| 33 | carrier | held RESYNC of a halted session released | killed: `a_held_boot_resync_of_a_halted_session_is_not_sent` |
| 34 | carrier | `refusal_shown` never reset | **survives** (M7S-5 (d)) |
| 35 | carrier (ratchet) | a send that sealed nothing returns `Ok` | killed: `a_send_at_turn_limit_with_a_failed_rng_is_r04` |
| 36 | carrier | `send` goes on after a refused promotion commit | survived the repository; **killed by this review's probe** |
| 37 | rows (ratchet) | a proposal draws after a failed RNG test | killed: `a_send_at_turn_limit_with_a_failed_rng_is_r04` |
| 38 | rows (ratchet) | a refused draw does not block later draws | killed: `a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data` |
| 39 | rows | held boot RESYNC of a cleared row kept | survived the repository; **killed by this review's probe** |

**Totals.**

- 33 of 39 killed by the repository's tests, and 2 more (36, 39) by the probes in `m7_slice_review.rs`.
- 1 equivalent by argument (26).
- 3 survive: 14, 28 and 34.

Each probe was run on the scratch copy: it passes at `MUT=0` and fails by assertion at its mutant.

## 7. Gates at the tip (`f81bd91`; exit status read directly, never through a pipe)

| Gate | Exit | Result |
|---|---|---|
| `make verify`, run once | 0 | 1,207 passed, 0 failed, 1 ignored (M2-F11) |
| `make accept-smoke`, run once | 0 | 0 violations in each of the 4 cells (800 conversations) |
| `make conformance MILESTONE=c7` | 0 | 12 passed |
| `make conformance MILESTONE=m3` | 0 | 76 passed |
| `make conformance MILESTONE=m4a` | 0 | 37 passed |
| `make conformance MILESTONE=m4b` | 0 | 54 passed, 1 ignored (depth-8 run) |
| `make conformance MILESTONE=f0` | 0 | 47 passed |
| `make conformance-done` | 0 | f0 47, m1 23, m3 76, m4a 37, m4b 54; **c7 not included** (M7S-1) |
| `shasum -c` c7 and m3 `oracle.sha256` | 0, 0 | also f0, m4a, m4b: 0 each |
| `make demo` | 0 | 154 sent, 124 delivered, 2 ratchet steps, 0 violations |
| `m2_heap_scan`, test and release | 0, 0 | 16 and 16 passed |
| `conformance-pairing`, release | 0 | 6 passed |
| The probe file: fmt; clippy for cairn-core with no feature, `pairing`, and `pairing,test-hooks`; `check_protected.py` | 0 each | 2 passed with no feature, with `pairing` and with `pairing,test-hooks` |

`make verify` ran before the probe file existed. The probe file was checked afterwards by the separate commands in the last row.

## What this review did not cover

- No human cryptographer, and no proof. The C7 search (`c7/search.rs`) was run, not read. Its scope is epoch 0 and the pure functions (C7O-9).
- The runtime-switch mutants are not source mutants. A mutant behind `if crate::mu(k)` may compile differently from the same edit made plainly. For the heap mutants (23, 24, 26) that matters only to copies the optimizer makes.
- Each mutant and fault run stopped at its first failing binary, so the other killers were not counted. The order put the C7, M3 and node binaries first.
- Not run: the 1,000-conversation and 2,000-conversation `accept` cells; the fix review's 30 heap-scan mutants and 78 field-omission mutants; riscv32 stack depth; a scan of the stack, of registers, or of copies shorter than 16 bytes; the pairing path through `conformance-pairing` in the test profile (only release here; `make verify` runs the test profile).
- §9 and the Braid were read only where rule (g) and G11 touch them. M5 (Braid) is not built.
- Reachability of mutants 14 and 28 by real frames was argued, not shown.

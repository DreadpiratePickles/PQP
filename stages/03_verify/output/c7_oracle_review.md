ACCEPT WITH CHANGES

# C7 oracle (ruling R7-C7): review before the build

Reviewed: `ORACLE_c7` = `45704d6` as frozen (`oracle.sha256` checks at the reviewed tip), on branch `pqp/u2-m7` at `10bcdb9`, which carries R7-C7 as amended on 2026-11-26 (item 3 and the cost line). Date 2026-11-26. Files: `conformance/tests/c7.rs`, `conformance/tests/c7/units.rs`, `conformance/tests/c7/search.rs`, `stages/02_build/loop/c7/` (progress, checklist, rules, oracle files). Read for comparison: the ruling, specification v0.3 §7.4 to §7.6, `crates/cairn-core/src/resync/receiver.rs`, `session/window.rs`, `session/sync.rs`, the frozen M3 units that `progress.md` retires, `crates/cairn-accept/tests/overtaken.rs`, and the M3 Stage E review (`rebuild_m3_review.md`) for depth.

Who: one Claude session (Opus) that wrote neither the oracle nor any C7 code. This is a review by an AI session. No human has checked it.

The question asked: could an implementation pass these tests while it breaks the ruling, or fail them while it obeys it? **Yes, the first, in one place: amended item 3** (C7O-1). The smallest C7 change that `progress.md` describes passes all ten units and still lets rule (g) act on an older report. Nothing in the oracle fails a correct implementation (the corrected prototype C+g passes all ten). The units themselves are strong: exact encoded-state equality after each receipt, M-03 with no AEAD trial for every used entry, and real frames for eight of the nine. The weak part is the retirement plan. Four of its five M3 replacements are weaker than the units they replace, and the eight `overtaken.rs` tests have no replacement (C7O-2 to C7O-6).

## Findings

| ID | Severity | Finding | Change wanted |
|---|---|---|---|
| C7O-1 | High | **Amended item 3 is not tested.** The prototype of `progress.md` (only `receiver.rs` changed) passes all ten units, but `accept_fresh_resync` still evaluates rule (g) on the late RESYNC's report whatever A is. `c7-older-report-changes-nothing` cannot see the difference: R sits at block 7 and the report is 6, so 7 >= 6 + 2 is false and rule (g) is owed under neither wording. Its doc comment also says rule (g) "is owed under any reading" where it means "not owed". Probe `c7_probe_rule_g_not_on_older_report` (R at its announced block 8, A = 7, report 6; control A = 5) fails on the prototype: R releases a retransmission of its RESYNC(8) for rule (g). It passes once a gate is added (a same-epoch report below A owes no rule (g)). | Add a unit for item 3, either this probe or an equivalent, re-freeze `ORACLE_c7`, and correct `progress.md`: the smallest correct C7 change now includes the rule (g) gate in `session/window.rs`, not only `receiver.rs`. Fix the comment ("not owed"). |
| C7O-2 | High | **Retiring `m3-cap-liveness-trace-replay` loses the only check of real `Session`s against the model.** `c7-cap-liveness-reorder-small` is not a replacement for it. Its harness keeps b, the unused entries, A, rule (g) and the commit itself, and it calls only `cairn_core::resync`'s pure functions and `WindowTags::build`. No `Session` runs in it. The M3 review names the replay as the killing test of P15, P18, P22, O05 and O18. Four of my session-side mutants (M6, M10, M12, M18) are invisible to the search by construction. | Adjust the replay instead of retiring it, under the grant of 2026-11-22. Change the two window lines of the frozen `m3/model.rs` (858 and 1067) to w = max(b, r + 1), list the change in the pull request, and keep `m3-cap-liveness-trace-replay` and `m3-cap-liveness-exhaustive-small` running. The other way: add `c7-cap-liveness-trace-replay`, which replays control and random traces through the C7 `World` beside two `Session`s. |
| C7O-3 | Medium | **`m3-window-bounds` and `m3-window-stops-at-last-block` are replaced by a weaker unit.** The C7 unit's window cases stop at b = 300. Once both M3 units are retired, nothing tests these: the top at 2^19 - 1 while block b is held; `on_resync` at b + 256 (a jump); the session M-03 at b + 257; RESYNC(256) accepted with rule (c) at b = 256 (the M3 erratum). Only the `from` formula and one count (2 tags becomes 3) encode the old window. | Adjust both units: `from = max(b, r + 1)`, `j in [b, ...]` becomes `j in [from - 1, ...]`, and 2 becomes 3. Keep the rest. Probe `c7_probe_window_top_with_b_held` covers the top if the units are retired anyway. |
| C7O-4 | Medium | **`m3-jump-walk-bound` has no replacement unit.** `progress.md` names a new bound (window + 2) but no test. No C7 unit reads `WindowTags::expands()`, so the amended cost line ("257 Expand calls plus the kept entry") is unchecked. Retiring the unit would also drop its second half, the `RecvChain::jump_to` walk bound, which C7 does not change. | Adjust the build bound to `window() + 2` and keep the jump half. Probe `c7_probe_build_cost` asserts the amended line (it passes on the prototype and fails at the tip). |
| C7O-5 | Medium | **The `m3-reply-after-message-frame-is-fresh` replacement covers the swap but not G9.** One line encodes the old window: `assert_m03_no_trial(lost)`. The rest checks that after a message frame the next reply is fresh at block 2, not F (W5, second case), which C7 does not change. `c7-capped-sender-recovers-under-swap` checks something else. | Adjust: delete that line, so the first reply is lost and never delivered, and keep the rest. |
| C7O-6 | Medium | **The eight `overtaken.rs` tests have no replacement for what remains.** With the prototype they fail as stated: `seed_4008_is_overtaken_resync`, `seed_4008_is_a_violation_under_strict`, `another_violation_beside_the_lost_probe_is_a_violation`, `every_lost_probe_needs_its_own_overtaken_resync`, `a_rerun_that_fails_in_order_too_is_a_violation`, `a_rerun_with_another_prefix_is_a_violation`, `the_judged_run_is_unchanged`, `accept_prints_and_judges_the_class`. The ruling removes the class, so retiring them is permitted. But no test would then assert the ruling's purpose: seed 4008 (40%, bursty) now delivers under `--strict`. The old `smoke.rs` probe for it was deleted when `overtaken.rs` replaced it. | Add `seed_4008_delivers_under_strict`, with `accept` at 4000 to 4009 exiting 0 under `--strict`. Keep planted-fault sensitivity: `a_dead_direction_is_a_violation` and `a_lost_probe_without_an_overtaken_resync_is_a_violation` pass with the prototype. Move their checks that the run reports a violation into `checker_sensitivity.rs` if `run_with` and `DrainFault` survive the removal. |
| C7O-7 | Low | **`c7-older-report-changes-nothing` builds a state I could not reach with frames.** Within one chain, a peer's reports for one epoch never decrease in send order, and a late RESYNC(b) was sent after every RESYNC of that chain the receiver accepted (any later one would have r >= its block > b, so w > b). Across chains, the older chain becomes retained when the newer chain accepts its first frame, and a retained chain has no window (G12, unit `m3-retained-chain-has-no-resync-window`). I found no sequence of frames that reaches the state. I did not prove that none exists; a RESYNC under a proposed sending chain was not examined. The edited state also contradicts claim (1) of line 607: A = 7 while I's b in that chain is 6, and A > 0 although R has accepted no RESYNC. The doc comment points to "the report of this oracle", but `progress.md` says nothing about this. The state cannot be reached with the legacy `pair()`; if it can be reached at all, it is through M4b's `stepped()`. | Keep the unit as a defensive check (it is the only one that kills M11, A moving backwards). Say in its comment that the state is set by the codec because no frame sequence is known to reach it, and drop the reference to the report. The owner may want the note in item 3 to say the same. |
| C7O-8 | Low | **The ruling leaves the equal report open.** Item 2 says "older than", item 3 says "ahead of". Under a strict "ahead" reading, a late RESYNC whose report equals A owes no rule (g). That case can be reached with real frames in one chain: I hears nothing from R, so its RESYNC(1) and its late RESYNC(2) both report 0 while R is at block 2 or more. The strict reading would remove rule (g) in exactly the usual case the amendment says it keeps. | The ruling should say "not older than", and a unit should pin the equal case at real frames: rule (g) is owed. The gate I tested (C+g) suppresses only a strictly older report. |
| C7O-9 | Low | **Scope of the search, not a defect.** The search only works at epoch 0, and the harness owns message entries, so "re-derives an erased message key" cannot show in it. The units cover that (`c7-late-resync-moves-no-position`, killed M10). No C7 unit runs a late RESYNC on a later epoch's current chain. The change is epoch-independent (`WindowTags::build`), so the risk is small. | Say this in the search's header. Optionally add one late-RESYNC unit on M4b's `stepped()` pair at epoch 1. |

## 1. The nine units against items 1 to 5

| Unit | Asserts | Beyond the ruling? | Gaps |
|---|---|---|---|
| `c7-resync-after-data-of-its-block-is-accepted` | The ruling line. The exact window shape for r < b and r >= b, `on_resync` accepting Fresh(b) with no jump and r = k = b, M-07 below w; on the session side, the overtaken hello and a rule (b) RESYNC(2) accepted. | No. | Cases stop at b = 300 (C7O-3). |
| `c7-late-resync-moves-no-position` | Item 1, all of it: the encoded state equals the old one with only r and k set; skipped-key count; every used entry M-03 with no trial; a skipped key, the rest of block b and the look-ahead still open. | No. | None found. |
| `c7-older-report-changes-nothing` | Item 2 for A at held 7, 6 and 5; the copy reopens; M-03 after a frame of block 1. | No. | Not item 3 (C7O-1). The state is unreachable (C7O-7). |
| `c7-late-resync-plaintext-delivered-once` | Items 2 and 4: accepted fresh once, window w = b + 1, reopened as kept, k cleared by DATA (1, 2), every body exactly once. | No. A RESYNC carries no body (M2, line 613), so "not delivered twice" is read as "no message body delivered again, entry used once"; that reading is sound. | None found. |
| `c7-resync-before-its-block-is-recognised-once` | Item 4 for the unchanged case, with and without a jump. | No. | None found. |
| `c7-resync-later-than-its-block-is-not-recognised` | Item 5: no fresh tag below b for three (b, r) pairs; M-03 before and after a reboot. | No. | None found. |
| `c7-late-resync-after-reboot` | The window rebuilt at load holds b; the receipt sets r = k = 1 and A = 3 exactly; a reboot keeps k; after DATA and a reboot, M-03. | No. | It is the only unit that kills M6. |
| `c7-two-carriers-interleaved-deliver` | The "Why": two carriers, one reordering; every body once, every RESYNC fresh once, copies change nothing, A raised. | No. | None found. |
| `c7-capped-sender-recovers-under-swap` | The "Why" and claim (3): the overtaken rule (f) reply releases the cap once; tested both with I fresh and with I mid-block. | No. | None found. |

Nothing in the nine asks for more than the ruling. One expectation predates the ruling and still holds: k is cleared only by a frame of block k or later (R7-29).

## 2. The search `c7_cap_liveness_reorder_small`

- **Bounds.** The scaled constants of R7-02 (2 entries per block, cap 5, rule (c) at 3, skip cap 4), at both headroom tops (cap + 2 and cap + 3). The exhaustive part makes every sequence of at most 7 moves from 12 start states (the 8 of M3, plus 4 reached through overtaken RESYNCs), at blocks up to 10. The walks are 600 seeded runs of up to 400 moves to block 25, with a reorder phase. Each state is checked twice for liveness: in order, and through a relay that holds every RESYNC of a party that is not capped until that party's next message frame. Coverage floors are about half the measured values, so a search that stops reaching overtaken RESYNCs fails.
- **Moves.** A send or a reboot of either party, a poll of a capped party, and delivery of any live frame in any order. Loss is modelled by never delivering a frame, and by marking all but the last two message frames of each sender lost at each start. The control (line 604 as written) must fail the search, and its shortest trace must pass in order. That makes the reorder move load-bearing, which is the right design.
- **What it catches.** For the implementation, the floor is read from `WindowTags::build`, and every window must be exactly fresh blocks w..=top plus k below w, with w = max(b, r + 1), checked at every RESYNC delivery. `on_resync` must accept the RESYNCs the harness offers, with exactly r = max(j, r), k = j and a jump only above b + 1. So a window that drops block b too early (M13, consecutive-only), never drops it or holds b - 1 (M1), drops r + 1 (M2), shortens the top (M14), reports a jump (M15), leaves r (M8) or k (M9) unset, or ignores r (M16) all fail the search. Every receiver-side mutant was killed by it.
- **What it cannot catch.** Anything in `Session`: position changes, re-derived message keys, the commit, rule (g) at the session, the reboot path (C7O-2, C7O-9). A re-derived erased key is caught only by the units. M11 (A moving backwards) survives the search because its harness never offers an older report; the harness's own rule (g) test uses the first wording of item 3, which is harmless only because the harness has one chain.

## 3. Mutation results

All mutants were run in a scratch copy of `10bcdb9`, never in the worktree. Each is the prototype C (w = max(b, r + 1) in `WindowTags::build` and in `on_resync`'s floor, as `progress.md` describes it) plus one edit, run as `cargo test --test c7 --test c7_review_probes --no-fail-fast`. For the session-side mutants (C+g, M6, M10, M12, M18) the search was skipped, because it calls no session code; its result there is C's. "Killed" means a named test failed by assertion; every mutant compiled. The probe for rule (g) fails on every mutant built on C, because none of them carries the gate, so that column is left out of the table below.

Units: U1 `resync-after-data`, U2 `moves-no-position`, U3 `older-report`, U4 `plaintext-once`, U5 `before-its-block-once`, U6 `later-not-recognised`, U7 `after-reboot`, U8 `two-carriers`, U9 `capped-swap`, S the search. Probes: Pt the window top, Pc the build cost, Pg rule (g).

| Variant | Change | C7 units failing | Probes failing |
|---|---|---|---|
| baseline | none (tip) | U1 U2 U3 U4 U7 U8 U9 S (as `progress.md` says) | Pt Pc Pg |
| C | the smallest C7 change | none: all 10 pass | Pg (C7O-1) |
| C+g | C plus the item 3 gate (a same-epoch report below A owes no rule (g)) | none (search equals C's) | none |
| M1 | w = max(b - 1, r + 1): accepts j = b - 1 | U1 U6 S | Pt Pc |
| M2 | w = max(b, r + 2) | U1 U3 U4 U5 U7 U8 U9 S | Pt |
| M3 | w = max(b, r): r fresh again | U1 U3 U4 U5 U7 U8 S | none |
| M4 | build changed, `on_resync` floor as written | U1 U2 U3 U4 U7 U8 U9 S | none |
| M5 | `on_resync` changed, build as written | U1 U2 U3 U4 U7 U8 U9 S | Pt Pc |
| M6 | reboot path forgotten: the window built at load uses line 604 as written | U7 only | none |
| M7 | rule (g) acts on an older report | this is C itself: no unit | Pg |
| M8 | late RESYNC leaves r below b (its entry usable again) | U1 U2 U3 U4 U7 U8 U9 S | none |
| M9 | late RESYNC leaves k unset (the writer's mutation) | U1 U2 U3 U4 U7 U9 S | none |
| M10 | late RESYNC moves position (b := b + 2) | U1 U2 U3 U7 U8 | none |
| M11 | A moves backwards on an older report | U3 only | none |
| M12 | late RESYNC does not raise A | U3 U7 U8 U9 | none |
| M13 | block b held only when b = r + 1 (drops it too early) | U1 U2 S | Pt Pc |
| M14 | window keeps 256 tags: top b + 255 while b is held | U1 S | Pc |
| M15 | late RESYNC reported as a jump to b | U1 S | none |
| M16 | floor ignores r: w = max(b, 1) (the writer's mutation) | U1 U3 U4 U5 U7 U8 S | none |
| M17 | k cleared only by a frame of a block after k (R7-29 broken) | U3 U4 U5 U7 | none |
| M18 | late RESYNC owes a rule (f) reply | U1 U2 U3 U4 U7 U8 U9 | none |

**Totals: 18 wrong variants. 17 killed by the C7 units and one, M7, by no unit: C7O-1.** M6 and M11 each have one killing unit (U7, U3); keep both. "Deliver the late plaintext twice" has no literal mutant, because a RESYNC delivers no body; M8 (the entry accepted fresh a second time) and M18 (a release owed by the late RESYNC) stand in for it. Re-deriving an erased message key cannot be written without `BK_b`, which the chain no longer holds. The reachable form, a late RESYNC that moves the chain, is M10.

With C applied, the frozen M3 target fails exactly the five units `progress.md` lists (71 pass), and `cairn-accept --test overtaken` fails exactly the eight it lists (7 pass).

## 4. The retirement list

| Retired | Replacement named | Real and at least as strong? |
|---|---|---|
| `m3-window-bounds` | `c7-resync-after-data-of-its-block-is-accepted` | Partly. The window shape is covered; the b + 256 jump, the b + 257 M-03 and rule (c) at b = 256 are lost (C7O-3). |
| `m3-window-stops-at-last-block` | the same unit | No. No C7 case is near 2^19 (C7O-3; probe Pt). |
| `m3-jump-walk-bound` | "the bound becomes window + 2" | No unit is named. The cost line and the jump-walk half are both lost (C7O-4; probe Pc). |
| `m3-reply-after-message-frame-is-fresh` | `c7-capped-sender-recovers-under-swap` | It tests the swap, but G9 (W5 second case) is lost. A one-line adjustment keeps it (C7O-5). |
| `m3-cap-liveness-trace-replay` | `c7-cap-liveness-reorder-small` | No. No `Session` runs in the search (C7O-2). |
| 8 tests of `overtaken.rs` | none (the class is removed) | Retiring them is permitted by the ruling, but nothing pins seed 4008 clean under `--strict` (C7O-6). |

## Probes

`conformance/tests/c7_review_probes.rs` (committed with this review; an auto-discovered test target, so no manifest or frozen file was edited; not a checklist unit, not in `make verify`). At the tip all three fail, as the old window and the missing gate predict. On C, Pt and Pc pass and Pg fails. On C+g all three pass. If the controller adopts any of them into the oracle, they are re-frozen there and this file is retired.

## Commands and exit statuses

- `shasum -a 256 -c stages/02_build/loop/c7/oracle.sha256`: exit 0 (all four paths OK).
- `make conformance MILESTONE=c7` at the tip, unchanged code: exit 2 (cargo 101). 2 passed (`c7_resync_before_its_block_is_recognised_once`, `c7_resync_later_than_its_block_is_not_recognised`), 8 failed, as `progress.md` records for the baseline.
- `cargo test --manifest-path conformance/Cargo.toml --locked --test c7_review_probes` at the tip: exit 101, 0 passed and 3 failed (expected before C7 is built).
- Mutants: `python3.11 -I run_mutants.py` over a scratch copy with its own `CARGO_TARGET_DIR`, 20 variants. With C applied: `--test m3` exit 101 (5 failed, 71 passed); `-p cairn-accept --test overtaken` exit 101 (8 failed, 7 passed). The scratch copy was restored after each variant, and the worktree's `crates/` was never edited.
- Not run: `make verify` (document and test-file commit only), and C+g against the M3 and M4b targets. Whoever builds the gate must run those.

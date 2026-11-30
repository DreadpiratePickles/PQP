# Review of the inbox's edge-case tests by the other model family (2026-11-29)

What this is: the 23 tests of `conformance/tests/inb_attack.rs` were written by a session of the same model family as parts of the build. This page records the read-only review of them by qa (Grok, a different family; card INB-EDGE-2, part 3), and the lead's check of every verdict by one-line source changes. The tests reviewed are the ones that were in `P=QP` at `9211754`; the strengthened versions and qa's new tests are in the same merge as this page. AI work only; no human review; no security claim.

## Result

| | Count | Tests |
|---|---|---|
| Pins its invariant, confirmed by a source change | 14 | see the table below |
| Pins its invariant by qa's reading, not confirmed by the named change; settled since (two changes equivalent, one number pinned by the frozen m1 oracle) | 3 | `atk_budget_empty_content`, `atk_max_sessions_all_hold`, `atk_wrapper_truncated_and_extended` (its truncation half) |
| Weak | 4 | `atk_wrapper_structured_fuzz`, `atk_wrapper_truncated_and_extended`, `atk_cut_next_receipt_removal`, `atk_kept_before_receipt` |
| Passes for a wrong reason | 2 | `atk_budget_exact_and_one_over`, `atk_budget_smallest_and_largest_figure` |

The rows name 22 different tests, not 23: `atk_wrapper_truncated_and_extended` is in two rows (its truncation half in the second, its extension half in "Weak"), and the four counts add up to 23 because of that.

No test hides a known defect, and no behaviour of the real code was found wrong. The six weak and wrong-reason tests were strengthened and re-checked; the three unconfirmed verdicts were settled (section "Open after this review", all four items done). What the review could not reach is listed at the end.

## qa's verdicts

- **Wrong reason.** The two budget tests take their expected figures from `codec::hot_bound()`, which `InboxConfig::budget` subtracts again, so the exact and one-over figures move with the code under test.
- **Weak.**
  - `atk_wrapper_structured_fuzz` ignores the result of `run()` (`Expect::Any`), so a fixture that never plants a record passes; its ceiling runs only when a record is planted.
  - `atk_wrapper_truncated_and_extended`: the lengthened records ignore the outcome.
  - `atk_cut_next_receipt_removal` and `atk_kept_before_receipt`: a cut loop with no assertion that it ran at least once.
- **Pins:** the other 17, each with a source line named.

## The lead's checks

Fifteen one-line changes, each applied alone in a detached throwaway worktree, the target `inb_attack` run, the file restored (a standard-tier agent ran the checklist; baseline 23 of 23 before and after; tree clean at the end).

| Change | Tests that failed | qa's prediction |
|---|---|---|
| C1 `rows.rs` boot loop: the release `inbox::push_held(...)` made a no-op | 17 of 23 | held (the six named tests fail) |
| C2 the same release duplicated | 16 of 23 | held (`atk_wrapper_structured_fuzz` fails) |
| C3 `inbox.rs` `split`: the length check removed | `atk_wrapper_len_every_value` | held |
| C4 `split`: the wrapper-tag test inverted | 17 of 23 | held |
| C5 `carrier.rs`: the held-and-unmarked refusal disabled | 8 of 23 | held |
| C6 `mark_kept`: `held.marked = true` removed | 14 of 23 | held |
| C7 `delete_session`: the discard never shown | `atk_held_tag_after_discard`, `atk_kept_after_delete`, `atk_max_sessions_delete_all_unmarked` | held |
| C8 `delete_session`: the discard always shown | `atk_kept_after_delete` | held |
| C9 `mark_kept`: the id comparison removed | 5 of 23 | held |
| C10 `holds_content_of`: the range starts at 0, not 1 | **none** | **did not hold:** `atk_budget_empty_content` stays green |
| C11 `medium.rs`: `MAX_SESSIONS` 64 made 63 | **none** | **did not hold:** `atk_max_sessions_all_hold` follows the constant |
| C12 `codec.rs`: `hot_bound()` plus 1 | **none** | held: the two budget tests stay green, the wrong-reason claim is confirmed |
| C13 `holds_content_of`: always false | 17 of 23 | held (both budget tests fail) |
| C14 `mark_kept`: "nothing held" answers true | `atk_cut_receipt_then_chain`, `atk_kept_before_receipt`, `atk_kept_twice_and_stale` | held |
| C15 `split`: a truncated field taken short instead of refused | **none** | **did not hold:** the truncation half of `atk_wrapper_truncated_and_extended` stays green |

Not checked: `atk_cut_next_receipt_removal` (no one-line change was named for it).

## Open after this review (all settled by 2026-11-30)

1. **C10, settled 2026-11-30 (card INB-EDGE-4): equivalent.** A user message with empty content never reaches `holds_content_of`: `app_check` classes it `App::EmptyUser` (`session/statement.rs`), the receipt is committed and answered M-06, and the only call of `holds_content_of` is inside the `App::User` branch (`session/receive.rs`), so its length is at least 1. The lead read both places. No test can see the change; none is added.
2. **C15, settled: equivalent.** The changed `get` in `split` returns a short slice only when the field runs past the buffer; the position still moves to the unclamped end, so the fixed-width fields fail their conversion and a short content is followed by a failing read of the inner record. `split` returns S-02 in every case, as before. By qa's reading of the code; not run, because there is nothing to observe.
3. **C11, settled: pinned elsewhere.** `atk_max_sessions_all_hold` follows the constant on purpose. The number is pinned by `m1_s13_s_01` of the frozen m1 oracle, which reads "64 sessions per node" from the frozen specification's constants table. Lead's check: with the constant at 63 that unit fails.
   None of the 41 units of the frozen inbox oracle notices C10 or C15 (qa's reading; consistent with both being equivalent).
4. Done on 2026-11-30 (card INB-EDGE-3, lane `pqp/inb-edge`, commit `f506ce7` there; the same patch is `6b00e4b` on the working branch): the six tests of the weak and wrong-reason rows are strengthened, strengthen only, and each now fails under a source change run by the lead:
   - `hot_bound()` plus 1: both budget tests fail (their figure is now the draft's 10,317 bytes, §8.6.4, plus the wrapper's fixed prefix);
   - `split` treating every record as unwrapped: `atk_wrapper_structured_fuzz` fails (each case's outcome is checked, an unplanted fixture fails, a minimum of loaded records is required);
   - the codec's end check accepting trailing bytes: `atk_wrapper_truncated_and_extended` fails (a lengthened record must be lost, draft §8.6.1);
   - `commit_receipt` writing nothing: `atk_cut_next_receipt_removal` and `atk_kept_before_receipt` fail (their cut loops must run at least once).
   All 23 pass on the real code. These changes travel with this page (the same merge into `P=QP`).

## Related new tests by qa (cards INB-EDGE and INB-EDGE-2, lane `pqp/inb-edge`)

Eight tests, all passing, no defect found: `conformance/tests/inb_edge.rs` (5), `crates/cairn-core/tests/inb_edge_paths.rs` (2), `crates/cairn-core/tests/inb_edge_once.rs` (1). The lead's four one-line changes of `node/rows.rs`: each test fails under at least one; the one change that first survived all of them (a deletion the store refused, without being poisoned, still clearing the row in RAM) now fails `edge_refused_delete_keeps_row_and_body`. Not reachable without a seam in the source: a non-poisoned refusal of a replacing install; the capacity bound of the list of owed discards and O6L-4's two cases; a protocol halt while a marked body is held.

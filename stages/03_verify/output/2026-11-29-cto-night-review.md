# Independent review: PQP / Cairn commits of 2026-11-29 (night)

Reviewer: independent session, read-only. I edited nothing in ~/Documents/PQP and ran no cargo command. Everything below comes from `git show` / `git diff` against refs. This review makes no security claim.

## Scope

`git log --all --since="2026-11-29 18:45"`: 27 commits.
- **`pqp/inbox-build`:** `bb14936` (merge of `b1a10ab`) through `10de0bc`. Code commits: `2fe3005`, `9a7f964`, `92c5d85`, `d89dffa`, `f52b200`, `8516580`. Test commits: `7f5c736`, `850336b`, `9c412af`, `99dcd17`, `e7dcde3`, `352a4f9`, `abc93d5`. The rest are docs.
- **`pqp/r67-audit`:** `94f376b`, the same RED as `9c412af`.
- **`pqp/session-2026-11-29`:** `b1a10ab`, the `deny.toml` ignore of RUSTSEC-2026-0620.
- **Archive branches:** `d9b3952`, `c12a270`, `9627dbc`, scratch files only. A secret-pattern grep found nothing.

**P=QP merge:** none in the range. `origin/P=QP` is still `26d5e92` (2026-11-28) and is an ancestor of `pqp/inbox-build`, so the merge is a fast-forward or a conflict-free merge of 37 commits. Some of those commits are from before tonight (the inbox build itself), and this review does not cover them. Six of tonight's commits are local only and not yet pushed: `8516580`, `f52b200`, `5e84aa3`, `e0b6d14`, `3eb4457`, `10de0bc`. `origin/pqp/inbox-build` is at `ef1e71a`. The uncommitted O6L patch (`o6l_review.md`) is not reviewed here.

Parked and not re-reported: O6-R3-1, O6-R3-2, O6-R3-3. Also already recorded in `decisions.md`, so not re-reported: R3R5-1/DR-5, R3R5-2, DR-2, DR-3, and the O-6 call-3 residuals (a deletion with an unknown outcome; a row that did not load).

## Verdict

**The range looks clean for blockers and majors.**
- I found no key or plaintext lifetime bug, no double delivery, no silent loss beyond the parked residuals, and no frozen-oracle or vector edit.
- The test-first order holds for every code commit except `d89dffa`, whose exception is recorded.

Counts: **0 blocker, 0 major, 1 minor, 5 nit.**

## What was checked and holds

- **Lifetimes (1).**
  - `HeldBody.content` is `Zeroizing`.
  - `clear_row`, `drop_incoming` and `roll_back` drop the body, which wipes it.
  - INB-R-4 (`d89dffa`, `session/commit.rs:347-358`) now drops a staged body when `legacy_commit` fails. Before, the next commit would have written a body whose receipt never landed (`hot_with_body` prefers `incoming`), which could have meant a later boot release of an unaccepted frame. The path is test-hooks only.
  - The non-legacy receipt path drops `incoming` on every error. The early `?` returns in `commit_receipt` are covered by `receive_mode`'s `roll_back` (undo is always set on that path).
  - No new copy of a body or secret was introduced. All new status pushes go through `push_shown`, which wipes the stack and then builds the status (HSR-1).
- **Exactly once, after the commit returns (2).**
  - **`delete_session`** (`node/rows.rs:344-367`) notes unmarked and owed bodies before the store call, and pushes only after `result?`. A refused deletion keeps the row and its flag.
  - **Replacing install** (`rows.rs:250-301`) counts every listed row, which matches the store's `create` removing every row of the fingerprint (`cairn-store/src/commit.rs:584-593`). It pushes only on `Ok`, and the removed rows are cleared, so nothing can be shown twice.
  - **`promote`** (`rows.rs:446-478`) sets `discard_owed` only after `supersede` returned `Ok`.
  - **`show_promotion`** (`node/carrier.rs:283-307`) takes the flag with `mem::take`. Every caller (`accepted`, `send` after its last error return, `poll_row`, `report_halt`) returns those outputs.
  - **Pass-through:** `wiring.rs` `save` and `delete_from_phone` pass the outputs on, and `mirror_on_link` only adds outputs.
  - **Removal paths:** every way a row is removed (`delete_session`, `supersede`, `create_replacing`) is covered. `holder_delete` acts on a holder's store, not on node rows.
- **INB-R-3 guard** (`session/receive.rs:192-199`):
  - It sits after `refuses_all` and before any trial, staging or commit, so the session cannot stage a second body over an unmarked one by any path.
  - `ensure_window` runs before it but only rebuilds a RAM tag cache.
- **Poisoned Replacing install clearing RAM (`8516580`, `rows.rs:281-285`).**
  - The store can also poison before the global commit (`erase_session_material`). Then the old rows are still on the flash while their RAM is dropped.
  - This is safe: every later store call is refused until reboot, the reboot reloads the rows and releases the bodies again, and a `NoTag` disposition never makes the mailbox client delete a cell.
- **R67-1 (`2fe3005`).**
  - `note_reoffer` records `Kept` as `Other`, and `classify` is unchanged, so the change is fail-closed.
  - The premise holds: a cut frame whose receipt landed has its entry erased, so a re-offer finds no tag (`NoTag`). `Kept` (M-04 or H-05) means some session still holds the tag.
  - The harness runs with the inbox off (`driver.rs:512-518`).
- **`deny.toml` (`b1a10ab`).** The claim "Cairn never selects that backend" was checked against `curve25519-dalek-5.0.0/build.rs:79-114`. AVX-512 is chosen only when `avx512ifma` and `avx512vl` are compile-time target features. The claim holds.
- **Test gaming (4).**
  - No file under `conformance/tests/inb/`, no `tests/vectors/` file and no frozen spec file was touched.
  - Existing test files are append-only: `m2_heap_scan.rs` and `pairing_heap_scan.rs` have +192 and +64 lines and 0 deletions.
  - The REDs come before their GREENs. The one exception is in N4.

## Findings

### M1 (minor): the design and the draft spec still say the discard is shown before the deletion's commit; the code shows it after
- **Commits:** `9a7f964`, `92c5d85`, `8516580`. The docs were not updated in any commit tonight.
- **Where:**
  - `docs/spec-drafts/v0.4/inbox.md:115` (§8.6.6, "Session deleted or replaced … an unmarked body is shown before the deletion's commit");
  - `stages/00_design/output/inbox_design.md:546` ("It is shown before the deletion's commit").
- **Code** (`node/rows.rs:361-366`, `rows.rs:296-301`): the status is pushed only after the commit returned.
- **Promotion:** for the promotion that supersedes a row (`rows.rs:470-476`, `carrier.rs:290`), the status is deferred to a later call (`tick`, `send` or `on_carrier`).
- **The ruling:** decisions.md, "2026-11-29 (night): R7-C11 O-6", call 2, chose "when the deletion's commit returns". The draft text and the design text it cites were never amended.
- **Failure scenario:**
  - A platform or oracle author implements §8.6.6 as written and expects `InboxDiscarded` before the commit, or in the same call as the promotion.
  - A refused deletion would then have shown a false discard.
  - A platform that waits for the status in the promoting `on_carrier` call will not see it when the promotion's call failed later; it arrives at the next tick.
  - The v0.4 text that will be frozen disagrees with the build.
- **Fix:**
  - Amend draft §8.6.6 and design line 546 to say "shown once the removing commit has returned; for R's promotion, by the next call that shows the promotion".
  - List the unknown-outcome exceptions there as well.

### N1 (nit): the exception lists omit a replacement or supersede with an unknown outcome for a row's own unmarked body
- **Commits:** `3eb4457`, `8516580`.
- **Where:**
  - `crates/cairn-core/README.md:65` ("Not shown, and open: a deletion whose commit outcome is unknown…");
  - decisions.md, O-6 call 3, which names only "a store that stops during the deletion".
- **Code:**
  - `rows.rs:281-286`: a poisoned Replacing install clears the rows and shows nothing.
  - `rows.rs:466-469`: a poisoned `supersede` clears `other` and returns `Err` before `discard_owed` is set.
  - In both cases the global commit may have landed (the key destroy failed afterwards), so a body was discarded and nothing was shown.
  - O6-R3-2 covers only an *owed* flag, not the removed row's own body.
- **Scenario:** a replacing pairing on I, or R's promotion, while the old row holds an unmarked body; the commit lands and the old slot's destroy fails. The node shows no `InboxDiscarded`, and the README's "once per discarded body" plus its exception list does not mention this case.
- **Fix:** extend call 3 and the README exception sentence to "a deletion, a replacing pairing or a promotion whose commit outcome is unknown (the store stopped)".

### N2 (nit): the `delete_session` doc comment understates what it outputs
- **Commit:** `92c5d85`.
- **Where:** `crates/cairn-core/src/node/rows.rs:335-338` ("…when the deleted row held a body the platform had not signalled, and nothing otherwise").
- **Code:** `rows.rs:363` also pushes one status when the row merely *owes* a discard (`discard_owed`) from its own earlier promotion. So a row holding no body can return `InboxDiscarded`, and an unmarked row can return two.
- **Scenario:** a caller follows the doc, treats a status from a row it knows was empty as impossible, and drops or misreports it.
- **Fix:** add "…, plus one for a discard this row's promotion still owed (O6-R2-1)". This is the same class as DR-6, the `Status` doc comment.

### N3 (nit): the frozen oracle's comments now describe the old API
- **Commit:** `9a7f964` changed `delete_session` to return `Result<Vec<Output>, CoreError>`.
- **Where:**
  - `conformance/tests/inb/config.rs:185-187` ("`Node::delete_session` returns no outputs (progress.md finding F2)");
  - `conformance/tests/inb/api.rs:126-127` ("no unit pins it").
- The oracle still compiles and passes (`premise!(deleted.is_ok())`), and the behaviour is pinned by the new, non-frozen `conformance/tests/inb_discard.rs`. Nothing is gamed. A later reader of the frozen oracle is simply told the opposite of the build.
- **Fix:** agents may not edit these files, so record an erratum line in decisions.md or the inb progress file pointing to `inb_discard.rs`, and fold it in at the next oracle re-freeze (O-1).

### N4 (nit, process): a test the coder was told not to edit was changed in its GREEN commit
- **Commit:** `f52b200`.
- **Where:** `crates/cairn-core/src/session/inbox_guard_tests.rs:238-250`.
- The session log line 67 says "The coder may not edit `inbox_guard_tests.rs`". The GREEN commit rewrote a `match { Ok(..) => asserts, Err(_) => {} }` as `if let Ok(..) { asserts }`.
- **Verified:** the two are behaviour-identical, with the same assertions and none weakened. The change is disclosed in the commit message.
- It still meets the "test and code in one commit" pattern.
- **Fix:** none needed for safety. Next time, commit a clippy-only test reshape separately with its one-line reason, as the standing grant asks.

### N5 (nit): the HSR-1 status row contradicts itself
- **Commit:** `e0b6d14`, which edited the row but kept text first written in `7d3268c`.
- **Where:** `docs/status.md:145`. The row says "**Cause found, fix not merged.**" and then "Fix merged with pull request 68 on 2026-11-28".
- **Scenario:** an owner or a G3 reader takes the bold verdict as current and believes the boot fix is not on `P=QP`.
- **Fix:** change the bold verdict to "Boot fix merged (PR 68); other output pushes measured, not reproduced, class open".

## Test gaps (informational, not counted)

- No unit drives a store-refused, non-poisoned deletion, Replacing install or `supersede` with an unmarked body and asserts that the row and body are kept and nothing is shown. `o6_refused_delete_shows_nothing` covers only the P-14 unknown-peer refusal. The code path is correct (`rows.rs:358-361`, `:466-469`), but it is pinned only by reading.
- No unit pins the documented case that a poisoned deletion shows nothing (call 3).
- DR-2 (the driver's call of `note_reoffer` is untested) is already recorded.

## P=QP merge

- No merge exists yet.
- On tonight's commits, merging `pqp/inbox-build` into `P=QP` looks safe as code:
  - the history is fast-forwardable;
  - the inbox is off by default;
  - no frozen file or vector changed;
  - nothing found tonight is a blocker or a major.
- Conditions:
  1. Push the six local-only commits under the CTO-checked rule first.
  2. Re-run `make verify` and the heap-scan modes on the exact merge commit. I ran nothing.
  3. Keep M1 and the parked O6-R3-x on the list for before the inbox is switched on.
  4. The pre-tonight inbox-build commits rely on their own slice review, not on this one.

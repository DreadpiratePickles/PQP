PASS WITH FIXES: 0 critical, 0 important, 3 minor, 2 informational.

# U7 fix review: the store fixes of branch `pqp/u7-fixes-impl` (pull request 47)

Reviewer: an AI session (Claude). It wrote none of the store, none of the fixes and neither earlier verdict. This is a review by an AI session, not an audit. Date: 2026-11-26.

Reviewed: `git diff origin/P=QP...origin/pqp/u7-fixes-impl`, base `f9c2fad` (the merged fresh verdict), tip `20b3811`. Read: `CLAUDE.md`; `stages/03_verify/output/u7_store_review.md`; "2026-11-26: Rulings on the fresh store review (U7)" in `stages/00_design/output/decisions.md`, including the implementer's proposed rule under item 4; specification §8; the description of pull request 47. Every probe and mutant ran in scratch copies made with `git archive` (parent `origin/P=QP` = `d4405ad`, tip `20b3811`). No tracked file was mutated, and `diff -r` of the scratch tip's `crates/cairn-store` against the worktree showed no difference after each run. The only file this review adds is this verdict.

In short: each code fix does what its ruling says on the cases its tests cover, and nothing else. No path found reuses a key, a generation or a cold counter, delivers from an uncommitted state, or panics. No changed test weakens an assertion. The documentation states nothing stronger than before. Three gaps remain. The U7-S3 keep rule covers a misread that turns the slot's record id into an unlisted id, but not one into the id of the global record or of another listed session that loads, so a one-bit misread still destroys a session's only key (U7F-1). While the rule keeps invalid slots, an invalid remnant of a deleted session's key slot also survives every boot, holding its key bytes: a narrow R10 regression against the parent (U7F-2). Four of 24 mutants of the new code survive the crate suite and the store conformance suites, among them the U7-S3 protection inside the U7-S5 make-room step (U7F-3).

## Commands run and exit statuses

All with `CARGO_NET_OFFLINE=true` and a separate target directory in the scratch area.

| Command | Exit | Result |
|---|---|---|
| `cargo test -p cairn-store --features test-util --locked --release` (scratch tip) | 0 | every target passes (`u7_fixes` 11, `u7_power` 3, `power_strong` 12, `u7_review_probes` 3, ...); 29 s wall |
| `cargo test -p cairn-store --features test-util --locked --test u7_fixes` (scratch parent with `u7_fixes.rs` and its `[[test]]` entry added) | 101 | 8 failed, 3 passed (question 3) |
| reviewer probes `review_u7f.rs` (scratch only, never committed) on the tip and on the parent | 101 | table in question 1 |
| `python3.11 -I <scratch>/mut/run.py <scratch tip> ...` (24 mutants, `cargo test -p cairn-store --features test-util --release --locked --no-fail-fast` each, file restored after each) | 0 | table in question 4 |
| the 5 survivors against `cargo test --manifest-path conformance/Cargo.toml --release --locked --test m1 --test m1_rulings --test m1_rulings_reads`, and against the reviewer's probe D | 0 | question 4 |
| `make verify` | see the end of this file | run once, at the end |

## 1. Does each fix do what its ruling says, and nothing more?

| Ruling | Code | Verdict |
|---|---|---|
| 1 a: highest generation that opens decides; another version under the key that opens is unavailable; an unknown inner version is unavailable, not lost | `scan` tries generations from the highest down and checks other versions only under the key being tried (`boot.rs:833-863`); `decode_global` and `decode_hot` return `Unavailable` for an unknown first byte (`record.rs:198-207`, `:327-335`); boot maps that to `Unavailable` for the global record (the `?` at `boot.rs:352`) and for a session (`:614-618`); `format_state` keeps such a medium (`:481-487`) | Does what the ruling says. It also matches §8 boot step 1 ("the highest generation G <= H whose record opens") better than the parent did. The only behaviour change outside the ruling is in `format`, which now refuses a medium whose global record has an unknown table version. Before, it could wipe one with no session records. That is the safer side. |
| 1 b, 1 c | crate README | Documentation only, as ruled. |
| 3: a slot that fails its check is not destroyed while it is a session's only key material; the session is reported unavailable | `Scan::OnlyInvalid` (no valid key of the record, a non-blank invalid slot anywhere on the ring) gives `Loaded::NoValidKey`, so the session is unavailable, and `keep_invalid` stops boot step 3 from destroying any invalid slot (`boot.rs:407-413`, `:1081-1087`) | **Partly.** Step 3 is covered, but `destroy_below` is not. It destroys every invalid slot that *claims* the record being committed (`boot.rs:956-965`), and it runs for the global record before any session is scanned (`:373`) and for every session that loads. A misread that turns session 0's id 0x0001 into 0x0000 (one bit), or session 1's 0x0003 into 0x0001 (one bit), destroys the only key, and the next clean boot finds the session lost (probes A and B, U7F-1). The same on the parent, so it is not a regression, but ruling 3's rule is not met for those patterns. |
| 3, R10 side | `keep_invalid` is ring-wide | Superseded keys of a committed generation are still destroyed: `destroy_below` ignores `keep_invalid` for the record it commits. A **deleted** session's invalid remnant is not destroyed. Probe C deletes session 2 and puts back its slot with one check byte wrong (all 32 key bytes intact), and damages session 0's only slot. On the tip, session 2's key bytes stay in the dump at every boot, until session 0 is deleted. On the parent, the first boot destroyed them. See U7F-2. |
| 4, U7-S4 | `cold_written == u64::MAX` makes the session unavailable before anything is written (`boot.rs:635-644`) | Does what the proposed rule says. Nothing is written or destroyed, so no counter or generation can be used twice. The header still raises `cold_written` exactly as before. A header of 2^64 - 2 still loads, and its first cold change takes 2^64 - 1 (`checked_add`), after which the session is unavailable at the next boot. Reaching that state takes the same unauthenticated-header damage as before. |
| 4, U7-S5 | `boot_commit` retries once after `NoErasedLocation` with `wrote: false`, having destroyed the key slots step 3 would destroy (`boot.rs:687-721`, `:1033-1063`) | Does what the proposed rule says. Only slots whose claimed id is unlisted are destroyed. Invalid slots stay while a listed session has no valid slot (`keyless`, the same condition as `OnlyInvalid`), so a keyless session's misread slot survives the make-room step (probe D passes). A valid slot's id is under its check, so an unlisted valid slot is never a listed session's key, short of a writer (U7-S6). |
| U7-S5 premise "the refused attempt wrote nothing" | `advance_lent` | Holds for what matters, on every in-memory medium path. `NoErasedLocation` comes before the new slot is programmed (`mem.rs:612-617`), and `program_key` marks only `PowerLoss` and `Io` as `wrote` (`commit.rs:1000`). A torn write is `PowerLoss` (`wrote: true`), so there is no retry. One caveat: the medium may mutate before refusing. `keep_reserve` and `make_room` can erase spent sectors or copy live slots (`mem.rs:482-547`), and `move_live_slots_out` can return `NoErasedLocation` after copying some slots. Those are moves or duplicates of existing slots, which the trait allows ("a refusal changes no live data", `medium.rs:227`) and R7-19 ii folds. No slot of generation H+1 exists after a refusal. The hot record's retry derives the same `wk_(H+1)`, and the global record draws a fresh one, so each is the first write of H+1 either way. A device medium must keep the same trait promise (Phase 3). |
| 4, U7-S5, "nothing is destroyed this way in a boot that saw a read error" | `if !medium.read_failed.get()` | True only for reads made before that commit. A read error later in the same boot (a later session's record slot) does not undo an earlier make-room destroy, while step 3 is skipped for the whole boot. The slots destroyed are unlisted by a table that was read without error, so nothing listed is at risk. The README and ruling wording say more than the code does (U7F-4). |
| 6, 7 | tests, README, Makefile | Additions only. The Makefile line runs exactly the three store suites. |

## 2. Changed existing tests

Every change listed in the pull request was checked against the diff. No other existing test changed.

| Test | Change | Weakens? |
|---|---|---|
| `store.rs` `global_record_that_opens_but_does_not_parse_is_s02`, `hot_record_that_opens_but_does_not_parse_marks_the_session_lost`; `fix_m1.rs` `f5_format_destroys_nothing_while_session_records_remain`; conformance `m1_s13_s_02` | The plaintext now starts with 0x01, so it still reaches the S-02 path instead of the new unknown-version path | No. Fixture only; the S-02 assertions are unchanged |
| `store.rs` `boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged`; conformance `m1_s13_s_04` | The blocker is a valid global slot of generation 5 that opens no record, instead of an unlisted slot that boot may now remove. On the 2 x 1 ring the commit may use neither sector, and `make_room` refuses before any mutation | No. Fixture only; S-04 and the byte-for-byte dump comparison stay |
| conformance `r7_22.rs` `m1_global_boot_commit_failure_stops_node` | The dump comparison becomes: the first call is refused (now unconditional, before it was only checked `if refused_at == Some(0)`), every logged call is `DestroyKey(hot(9))`, hot 9's keys are gone, its record slots and every other id's material are unchanged | No. The allowed difference is exactly the ruling's; the unconditional first-call check is stronger than before |
| conformance `r7_22.rs` `m1_failed_global_boot_commit_runs_nothing_further` | For `Refused` only, hot 9's keys may be gone, and its record slots must be unchanged | No. Scoped to the one id the ruling allows |
| `support.rs` `last_refused_at`; `Failure::calls` | Measures "the failing call was the last one" at the last refusal instead of the first | No. Measuring point only |
| `fix_m1_b.rs` `f9_an_exhausted_cold_counter_is_a_refusal_not_a_poisoned_store` | The header is 2^64 - 2, one cold change succeeds, the next one is refused | No. The refusal-without-poisoning assertions are unchanged; the 2^64 - 1 boot case moved to `u7_s4_*` |
| `u7_review_probes.rs` p1, p2, p6, p7 removed | Each names its replacement in `u7_fixes.rs` | No. Each replacement asserts the inverse of the probe (the behaviour the ruling asks for) |

## 3. New tests on the parent and on the tip

`u7_fixes.rs` was copied into a scratch copy of the parent (`d4405ad`) with its `[[test]]` entry. On the tip all 11 pass.

| Test | Parent | Tip |
|---|---|---|
| `u7_s1_another_version_below_the_loaded_generation_does_not_block_it` | fails | passes |
| `u7_s1_a_hot_record_of_an_unknown_inner_version_is_unavailable` | fails | passes |
| `u7_s1_a_global_record_of_an_unknown_inner_version_is_unavailable_and_not_formatted` | fails | passes |
| `u7_s3_a_misread_only_key_survives_boot_step_3_and_loads_at_the_next_boot` | fails | passes |
| `u7_s4_a_cold_counter_with_no_next_value_is_reported_at_every_boot` | fails | passes |
| `u7_s5_an_unlisted_slot_does_not_block_the_global_boot_commit` | fails | passes |
| `u7_s5_an_unlisted_slot_does_not_block_a_session_boot_commit` | fails | passes |
| `u7_s5_a_ring_still_full_after_the_unlisted_slots_fails_the_boot` | fails | passes |
| `u7_s1_another_version_at_the_highest_generation_is_unavailable_and_kept` | passes | passes (control: behaviour kept) |
| `u7_s3_a_session_whose_key_is_gone_and_no_slot_is_invalid_is_lost` | passes | passes (control: the other side of the rule) |
| `u7_s7_two_openings_under_one_key_lose_the_session_and_destroy_nothing` | passes | passes (pins existing behaviour; kills mutant F4) |

8 of the 8 fix tests fail on the parent. The crate README's tests table says the `u7_fixes.rs` tests each fail "before its fix". That is true of the fix tests but not of the three controls (informational). The U7-S8 tests (`u7_power.rs`, `power_strong.rs` `u7_long_script_double_fault_*`) cover boundaries that had no test. They pass on the tip and were not expected to fail on the parent, which this review did not run them on.

## 4. Mutation

24 hand mutants of the new code, each one text replacement in the scratch tip, each run against the whole crate suite. The five survivors were then run against the store's three conformance suites and against the reviewer's probe D.

| Id | Area | Mutant | Crate suite | Killed by (first) |
|---|---|---|---|---|
| S1a | S1 | per-generation other-version check dropped | killed | `u7_s1_another_version_at_the_highest_generation_is_unavailable_and_kept` |
| S1b | S1 | read error in that check ignored | killed | `every_read_error_position_over_a_two_session_boot` |
| S1c | S1 | parent rule back (any key's other-version record blocks) | killed | `u7_s1_another_version_below_the_loaded_generation_does_not_block_it` |
| S1d | S1 | unknown hot inner version is `Parse` | killed | `u7_s1_a_hot_record_of_an_unknown_inner_version_is_unavailable` |
| S1e | S1 | unknown table inner version is `Parse` | killed | `u7_s1_a_global_record_..._not_formatted` |
| S1f | S1 | `format` wipes a global record of unknown inner version | killed | same |
| S1g | S1 | boot: unknown hot inner version is lost | killed | `u7_s1_a_hot_record_...` |
| S1h | S1 | other-version check only at the highest generation | **survived** (conformance too) | none |
| S3a | S3 | `OnlyInvalid` never returned | killed | `u7_s3_a_misread_only_key_survives_...` |
| S3b | S3 | destroyed (zeroed) slots count as invalid | killed | `u7_s3_a_session_whose_key_is_gone_...` |
| S3c | S3 | `NoValidKey` does not set `keep_invalid` | killed | `u7_s3_a_misread_only_key_survives_...` |
| S3d | S3 | step 3 ignores `keep_invalid` | killed | same |
| S3e | S3 | `OnlyInvalid` session is lost | killed | same |
| S4a | S4 | saturation checked on the named generation only (header ignored) | killed | `u7_s4_*` |
| S4b | S4 | saturation one early (2^64 - 2) | killed | `f9_an_exhausted_cold_counter_...` |
| S4c | S4 | saturation check removed | killed | `u7_s4_*` |
| S5a | S5 | no retry | killed | 3 `u7_s5_*` |
| S5b | S5 | make-room also in a boot that saw a read error | **survived** (conformance too) | none |
| S5c | S5 | make-room destroy ignores the keyless rule | **survived** (conformance too) | reviewer probe D |
| S5d | S5 | `keyless` never true | **survived** (conformance too) | reviewer probe D |
| S5e | S5 | freed ids not reported | killed | `u7_s5_an_unlisted_slot_does_not_block_the_global_boot_commit` |
| S5f | S5 | retry also after a refusal that wrote | killed | `a_failed_global_boot_commit_runs_nothing_further` |
| S5g | S5 | retry even when nothing was freed | survived (conformance too) | none; likely equivalent (one more refused attempt, one more RNG draw for the global record) |
| S5h | S5 | make-room ids not filtered by the rule | killed | `u7_s5_*` (2) |

19 of 24 are killed by the crate suite. Of the five survivors, S5g is likely equivalent, and S5c and S5d are killed only by the reviewer's probe D, which is not in the tree. S1h, S5b, S5c and S5d are real gaps (U7F-3). Probes A and B fail on the unmutated tip as well, so they are not counted as kills.

## 5. Documentation

- **`docs/pq-claims.md` P7.** It says what question 5 of the first verdict showed: one 50-byte slot and one frame roll a session back, no whole image is needed, a valid slot says nothing about its writer, and detection needs a counter outside the flash or the peer. The row stays **Not provided**, and the property name widens from "an old flash image" to "old state", so the row claims less than before. "Nothing kept on the same flash can detect this" goes slightly past the first verdict, which allowed that a generation floor in the global record catches a partial rollback while the global record itself is not restored. Against the P7 attacker, who can write the global record's slot and frame too, the sentence holds, and ruling 2 declined the floor. Accurate.
- **`threat_model.md`.** The node-storage residual and residual risk 7 say the same and keep the claim at "not prevented". The mitigations column is unchanged. The new SHA-256 `e935be43...1519` matches the file and `protected.sha256`. The file is protected, and the change was made under the maintainer's owner-delegated ruling 2, as recorded. No stronger claim.
- **Crate README** (not asked, read for U7F-2). Its paragraph on ruling U7-S3 does state the R10 cost, but it calls the kept remnant something that "fails its check and is no key". A slot that fails only its check can hold all 32 key bytes of the deleted session (probe C), so that sentence understates the cost.

## Findings

### U7F-1 (minor). The U7-S3 keep rule does not cover `destroy_below`

- **Evidence.** Reviewer probes A and B (scratch `review_u7f.rs`, a `Remap` medium that rewrites a claimed record id on every ring read). A: session 0's slot read as claiming 0 (one bit: 0x0001 to 0x0000). The global record's boot commit destroys it (`boot.rs:373`, `:963`) before session 0 is scanned. The boot reports session 0 lost, and the next clean boot also finds it lost. B: session 1's slot read as claiming 1 (one bit: 0x0003 to 0x0001). Session 0 loads, and its `destroy_below` destroys session 1's only key. The control, a misread to unlisted id 65 (the implementer's test shape), passes. Both probes behave the same on the parent, so this is not a regression. It is a case ruling 3 asks for ("not destroyed while it is the only key material") that the fix does not reach.
- **Why it matters.** Same harm as U7-S3: fail-closed, one re-pairing. A one-bit change of the claimed id into the id of the global record or of a listed session is no less likely than a change into an unlisted id.
- **Fix.** In `destroy_below`, apply the same keyless condition as `destroy_unlisted_keys` (computed from the ring before the destroy) to its invalid-slot branch, and add probes A and B as tests. Or record the limit in ruling 3 and the README. The R10 cost is the same kind as U7F-2.

### U7F-2 (minor). While a session is keyless, a deleted session's invalid remnant survives every boot (R10 regression in a double-fault case)

- **Evidence.** Reviewer probe C. Sessions 0, 1 and 2 are created and session 2 is deleted. Session 2's key slot is written back with one check byte wrong (all 32 key bytes intact), and session 0's only slot is damaged the same way. Tip: boot reports session 0 unavailable, and session 2's key bytes stay in the dump at round 0, at round 1, and at every boot until session 0 is deleted, after which the next boot destroys them. Parent: the first boot destroys them. §8 "Session deletion": "A power loss in between is finished by boot step 3". R10: deleted key material cannot be recovered.
- **Why it matters.** It needs two faults: a listed session without a valid slot, and an invalid remnant of a deleted key whose record-id bytes are intact. The in-memory medium's torn destroy (first half zeroed) gives a remnant that claims id 0, which `destroy_below(GLOBAL)` still destroys, so the existing R10 audits cannot see this. Ruling 3 does not record this trade-off, and the crate README calls such a remnant "no key".
- **Fix.** Have the deciding maintainer or the owner record the trade-off under ruling 3, with the README sentence corrected ("it may hold the deleted key's bytes"), or narrow the keep rule. One option: keep an invalid slot only while it is the sole non-blank invalid slot, or only for as many boots as the next clean read needs. Add probe C as a test of whichever rule is chosen.

### U7F-3 (minor). Four new rules have no killing test

- **Evidence.** Question 4. S5c and S5d (the make-room step forgets ruling 3 and destroys a keyless session's misread slot) survive the crate suite and the store conformance suites. Reviewer probe D kills both. S5b (make room in a boot that already saw a read error) survives everything. S1h (other-version check only at the highest generation: when the highest key has no record, a record of another version under the next key down is missed, and the record is reported lost instead of unavailable) survives everything.
- **Fix.** Add probe D. Add a test where a session's record slot read fails before a refused boot commit and the unlisted slot must stay. Add a test where the highest key has no record (power loss after step 1) and the record of the generation below opens only as another version: the session must be unavailable.

### U7F-4 (informational). "Nothing is destroyed this way in a boot that saw a read error" is true only for reads made before that commit

- **Evidence.** `boot.rs:708`: the guard reads `read_failed` at the time of the refusal. A later session's read error skips step 3 for the whole boot but does not undo an earlier make-room destroy. Only key slots unlisted by a table read without error are affected, so nothing listed is at risk. The wording in ruling 4 and in the crate README is stronger than the code.
- **Fix.** Reword ("in a boot that has seen a read error before that commit").

### U7F-5 (informational). A session whose only slot is really damaged is now unavailable at every boot, never lost

- **Evidence.** `Scan::OnlyInvalid` fires when the record has no valid slot and any invalid slot is anywhere on the ring (`boot.rs:821-827`). In probe C, session 0's slot is permanently damaged, and it is reported unavailable at every boot. §8 "No restore and no rollback" says a node that finds no loadable generation "marks each affected session lost and requires re-keying in person". This is what ruling 3 chose, and nothing is reused or delivered. But an unavailable session never asks the user to re-pair, and `cairn-core` ignores the `BootReport` (`node.rs:186`).
- **Fix.** None required of the store. The owner should know this before the UI shows these states. A count of boots after which a keyless session becomes lost would end it.

## What this review did not cover

- `make conformance` beyond the three store suites, `cargo deny` on its own, Miri, the `fuzz/` targets.
- The U7-S8 tests' failure on the parent (they cover boundaries, not fixes).
- Any device medium: real torn-write patterns (which decide how likely U7F-2's remnant is), whether a refusal on flash mutates before refusing, erasure on the ESP32-S3 (Phase 3).
- `cairn-core`'s handling of `Unavailable` versus `Lost` beyond `node.rs:175-200`.
- The owner decisions R7-20, R7-21 and R7-34, still open. Their defaults were checked as built, not judged.

## make verify

Run once, at the end, on the tip with this verdict in the tree, `CARGO_NET_OFFLINE=true make verify`: exit 0. 137 test binaries reported `ok`, among them `u7_fixes`, and the store conformance suites now in the gate (`m1` 23, `m1_rulings` 30, `m1_rulings_reads` 4). `cargo deny`: advisories, bans, licences and sources ok. `check_protected.py` passed with the new threat-model hash. The `required_missing` lines in the log come from the fixtures of the Python script tests, which passed; they are not the real manifest check.

## Re-review of the rework (2026-11-26)

PASS WITH FIXES (rework): 0 critical, 0 important, 1 minor, 1 informational. U7F-1 to U7F-5 are closed.

Reviewer: the same AI session as above. Reviewed: `git diff 1fe4a8a origin/pqp/u7-fixes-impl` (tip `9d5a261`; commits `f9c74d8`, `9814cf8`, `0aa0fd0`, `f762158`, `9d5a261`) under the decision "2026-11-26: Ruling 3 of the store review replaced" (erasure wins; a failing slot is read again and acted on as failing only if the second read also fails). Probes and mutants ran in a scratch `git archive` copy of `9d5a261`. `diff` of its `crates/cairn-store` against the worktree showed no difference afterwards. No code was changed, so `make verify` was not run again.

### 1. The re-read

- **Where it lives.** `Watched::key_slots` (`boot.rs:274-288`): when the first read holds a slot that fails its check, the ring is read again (also watched, so a failure stops the node), and each failing slot takes its bytes from the second read at the same address. Every ring read made during boot goes through `Watched`, because each step is generic over the medium it is handed: `scan`, the boot commit's `locate`, `destroy_slots` (each round), `destroy_below`, `destroy_unlisted` and `destroy_unlisted_keys`. So no boot step acts on a single failing read.
- **What can still act on one read.** Paths outside boot take the raw medium. (a) `erase_session_material` (`commit.rs:1087`), used before a create at a freed index (`:609`) and in the P-15 cleanup (`:701`), and `destroy_record_keys` (delete) destroy every slot that *claims* the session's ids, valid or not. Probe E (scratch): sessions 0 to 2, session 2 deleted, then re-created at index 2 while one ring read shows session 0's only slot (id 1) as claiming id 5. That single read destroys session 0's key, and the next boot reports session 0 lost. A delete needed a misread at every read of the call. This is not a regression: the parent has the same code, and the decision is worded for boot. It is the U7F-1 harm at run time (U7F-6). (b) `format_state` and `wipe` read the raw medium once. `format` is reached only after boot reported the global record lost on its double read, and only wipes a medium with no session record (R7-21) (U7F-7, informational).
- **Torn writes and media that return different bytes.** A torn slot has stable bytes, so it fails both reads and is destroyed as before the U7 fixes (`u7_s3_a_deleted_sessions_damaged_slot_is_destroyed_at_the_first_boot`). The second read can make boot accept a slot only if that read passes the 64-bit check, the same standard every single read met in the parent. A medium that returns two different wrong images can at most change the record id a twice-failing slot is attributed to, never make it valid. No write happens between the two reads, so addresses are stable. A slot missing from the second read keeps its failing first-read bytes. Nothing found makes boot accept a slot that should fail.

### 2. Earlier findings

| Finding | State | Evidence on `9d5a261` |
|---|---|---|
| U7F-1 | Closed for boot | My probes A and B (a misread at every read) now destroy the slot and report the session lost, which the decision intends for a persistent misread. The transient case, one misread at each ring read of the boot in turn, into ids 65, 0 and 3, is `u7_s3_a_transient_misread_of_a_sessions_only_key_keeps_the_session`: session 0 loads at that boot and the next. Run-time paths: U7F-6 |
| U7F-2 | Closed | Probe C passes: the deleted session's key bytes are gone after the first boot (it failed on `20b3811`). Probe C as a test: `u7_s3_a_deleted_sessions_damaged_slot_is_destroyed_at_the_first_boot` |
| U7F-3 | Closed | S1h is killed by `u7f3_another_version_below_a_highest_key_without_a_record_is_unavailable`, S5b by `u7f3_no_room_after_a_read_error_destroys_nothing_to_make_room`. S5c and S5d mutated the keep rule and no longer exist. Probe D (persistent misread) now fails by design; its transient form is `u7f3_probe_d_a_transient_misread_survives_the_make_room_step` |
| U7F-4 | Closed | `boot.rs:686-691`, README, and ruling 4's proposed rule say "before this boot commit" |
| U7F-5 | Closed | A session whose only slot fails twice is lost and reported (probe C round 0 and 1: `lost_sessions: [0]`) |

### 3. The retired test

`u7_s3_a_misread_only_key_survives_boot_step_3_and_loads_at_the_next_boot` asserted the keep rule, a misread at every read of one boot leaving the session unavailable with its slot kept, which the decision reverses. For the behaviour that remains (a transient misread loses nothing), `u7_s3_a_transient_misread_of_a_sessions_only_key_keeps_the_session` is stronger. It covers three target ids (the retired test covered one, unlisted), every ring-read position (the retired test covered one shape), and loading at the same boot, not only the next. It also asserts nothing lost, unavailable or destroyed, and that the key goes on to generation 2. The reversed side has its own test, `u7_s3_a_persistent_misread_destroys_the_slot_and_the_session_is_lost`, which checks that the key bytes are gone from the dump.

### 4. Mutants

Each mutant is one text replacement in the scratch copy of `9d5a261`, run against the whole crate suite.

| Id | Mutant | Result | Killed by (first) |
|---|---|---|---|
| R4 | the second read's error ignored (still recorded as a ring failure) | killed | `u7f3_a_failed_second_read_of_the_ring_stops_the_node` |
| R5 | a slot that fails twice keeps the first read's bytes | survived | none |
| S5g | the make-room retry runs even when nothing was freed | survived | none |
| W1 | no second read | killed | `u7_s3_a_transient_misread_...`, `u7f3_probe_d_...` |
| W2 | second read made, its bytes not taken | killed | same |
| W3 | second read's bytes taken for the good slots instead of the failing ones | killed | same |
| W4 | blank (destroyed) slots also trigger a second read and take its bytes | killed | `a_missing_global_key_at_the_boot_commit_is_medium_io_and_writes_nothing` |
| W5 | second read not watched (its error not recorded) | killed | `u7f3_a_failed_second_read_of_the_ring_stops_the_node` |
| W6 | second read matched by sector, not by address | killed | `f1_boot_step_3_covers_...`, the power-loss suites |

7 of 9 are killed. **R5:** I agree it is harmless, though not strictly equivalent. With R5 a slot that fails both reads is attributed to the record id of its first image, not its second. That changes the outcome only when the two wrong images claim different ids, one of them a listed session that does not load (whose own failing slot is kept, R7-20). Either way the slot is treated as failing, which is all the decision asks. **S5g:** I agree it is equivalent in effect: one more refused attempt and, for the global record, one more RNG draw. Nothing is written.

### Findings of the re-review

#### U7F-6 (minor). Run-time destroys still act on a single failing read

- **Evidence.** Question 1 (a), probe E: one misread during a create at a freed index destroys a listed session's only key through `erase_session_material`, and the next boot reports it lost. The P-15 cleanup uses the same function. A delete's `destroy_record_keys` does the same when the misread covers its own ring reads. The same on the parent. The decision and the README speak of boot only, so nothing claims otherwise, but the harm is the one U7F-1 named.
- **Fix.** Use the same read-twice rule for the predicate that destroys *invalid* slots by claimed id at run time (`claims_record` in `erase_session_material` and `destroy_record_keys`), for example by moving the re-read from `Watched` into a helper that `destroy_slots` uses for every caller. Add probe E as a test. Or record the run-time scope in the decision.

#### U7F-7 (informational). `format` reads the ring once

- **Evidence.** `format_state` and `wipe` use the raw medium (`boot.rs:479-540`). They are reached only after boot has reported the global record lost (two failing reads), and they wipe only a medium with no session record (R7-21), so at most a node without sessions loses its global record and settings.
- **Fix.** None required. If `format` ever runs other than after a failed boot, wrap it in `Watched` too.

## Delta review of U7F-6 (2026-11-26)

PASS: 0 critical, 0 important, 0 minor. U7F-6 and U7F-7 are closed.

Reviewer: the same AI session. Reviewed: `git diff origin/P=QP...origin/pqp/u7f6`, commits `2e54813` and `cdeae84`, tip `cdeae84`. Probes and mutants ran in a scratch `git archive` copy of `cdeae84`. `diff` of its `crates/cairn-store` against the worktree showed no difference afterwards. No code was changed, so `make verify` was not run.

1. **One ring-read helper.** The re-read now lives in `KeySlots::read` (`wipe.rs:63-78`). In `crates/cairn-store/src/` the only calls to `key_slots()` are that helper's two reads and the two trait implementations (`Watched`, which now passes one read through and watches it, and `MemMedium`). Every other ring read, nine `KeySlots::read` sites, goes through the helper: `scan`, `format_state`, `destroy_unlisted` and `destroy_unlisted_keys`, the commit's `locate`, `session_is_listed`, and `destroy_slots` on every round. `destroy_slots` serves step 4, `destroy_below`, boot step 3, `erase_session_material` (create at a freed index, P-15 cleanup) and `destroy_record_keys` (delete). No path reads the ring around the helper. `cairn-core` does not call `key_slots()`.
2. **Probe E and the run-time cases.** My probe E (scratch): one misread at the first ring read of a re-create at a freed index, and of a delete, now leaves session 0's only key, and the next boot loads it. On `9d5a261` the re-create destroyed it. A misread at every read of the call still destroys it and reports session 0 lost, which is the ruling's "erasure wins" cost. The implementer's three `u7f6_*` tests (create at a freed index, delete, P-15 cleanup) pass. The whole crate suite passes.
3. **Boot unchanged.** Each of the helper's two reads goes through `Watched::key_slots` and is recorded, so a failed second read still sets `ring_failed` and stops the node (`u7f3_a_failed_second_read_of_the_ring_stops_the_node` passes; mutant K4 below). There is no longer a nested double read: the old `Watched` re-read inside `KeySlots::read` is gone. The transient and persistent misread tests and probe D's test pass unchanged. `format` now reads twice as well, which closes U7F-7. The README paragraph from `cdeae84` is accurate.
4. **Mutants of `KeySlots::read`.** Each mutant is one text replacement, run against the whole crate suite.

| Id | Mutant | Result | Killed by (first) |
|---|---|---|---|
| K1 | no second read | killed | `u7_s3_a_transient_misread_...`, `u7f6_a_misread_during_the_p15_cleanup_keeps_session_0` |
| K2 | second read made, bytes not taken | killed | same |
| K3 | second read's bytes taken for the good slots instead | killed | same, `u7f6_probe_e_...` |
| K4 | second read's error ignored | killed | `u7f3_a_failed_second_read_of_the_ring_stops_the_node` |
| K5 | blank slots trigger and take a second read | killed | `a_missing_global_key_at_the_boot_commit_is_medium_io_and_writes_nothing` |
| K6 | second read matched by sector, not address | killed | `f1_boot_step_3_covers_...`, the power-loss suites |

6 of 6 are killed.

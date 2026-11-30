# Independent review: PQP / Cairn 10de0bc..37461a7 (gate for fast-forwarding P=QP 26d5e92 -> 37461a7)

Read-only. Only `git show`, `git log`, `git diff` and `git grep` against refs. No cargo command was run; the team's gates (make verify, conformance-done, accept-smoke on 37461a7, all exit 0) were not re-run. This review makes no security claim.

## Verdict

**Fast-forward is safe: yes, with conditions** (listed at the end).

Counts: **0 blocker, 0 major, 1 minor, 2 nit.**

## Structural checks

- **Fast-forward.** The merge `1716fe3` has parents `26d5e92` (origin/P=QP) and `8b28b57`. Its tree `0837f42` is the same as the tree of `8b28b57`, so the merge adds no content.
- **Docs-only commits.**
  - `7cea2fe` touches one session log only.
  - `37461a7` touches `README.md`, two crate READMEs and `docs/status.md` only.
  - `9bb7806` is labelled docs but touches `node.rs`, `carrier.rs` and `rows.rs`. I filtered its diff for non-comment lines: comment lines only.
- **Protected paths.** No change under `docs/spec*`, `conformance/tests/inb/` (the frozen oracle) or any `tests/vectors/`.
- **Existing test files.**
  - `m2_heap_scan.rs` is append-only (+81/-0).
  - Every other test file in the range is new.
  - The only edited existing test is `inbox_guard_tests.rs` (F0, below).
- **Test-first order.**
  - `3d1fd9d` (RED) comes before `a68a852` (GREEN, src only), and the RED file is not touched afterwards.
  - `ff4e4bb` (RED) comes before `4f0f952` and `1166953` (src only).
  - `90f9d2f` and `c93a469` add tests only.
- **Secret-pattern grep of the added lines** (keys, tokens, emails, IPs, home paths): nothing found.

## Code checks that hold

### (1) Lifetimes
- `owed_discards` is `Vec<Fingerprint>`: peer identities only. It holds no body, key or plaintext.
- The removed `Row::discard_owed` was a bool.
- No new `SecretBytes` or `Zeroizing` copies were added.
- Every new status push goes through `inbox::push_status`, which wipes the stack (HSR-1).
- The F0 fixture now reads records through `commit::read_records`, which returns `Zeroizing` (test-only).

### (2) State machine
- **Push.** The only push is `owe_discard` (rows.rs:490). It runs only after `supersede` returned Ok, and only when the removed row held an unmarked body, which is noted before the store call.
- **Drain.** Every drain (`show_owed_discards`) removes the entry in the same `retain` step that outputs it.
- **Drain sites.** Each one is on a path whose outputs are always returned:
  - `delete_session` after `result?`;
  - `install_scrubbed` after the commit returned Ok (nothing later in it returns Err);
  - `show_promotion` from `accepted` and `report_halt` (`on_carrier` never returns Err), from `send` after its last error return, and from `poll_row`;
  - the end of `tick`, which needs no store.
- **Pass-through in the wiring.**
  - `wiring.rs` `save` forwards every non-Carrier output.
  - `delete_from_phone` returns the Ok outputs.
  - `mirror_on_link` only adds outputs.
- **No silent loss from row removal.** `clear_row` no longer touches owed state. The poisoned delete, supersede and Replacing paths leave the list alone (O6-R3-1 and O6-R3-2 closed as claimed).
- **No early show.** Nothing is shown before its commit returned.
- **Bounded.**
  - The list has capacity `MAX_SESSIONS`.
  - `promote` refuses with `Reject(P12)` before any store call when the list is full.
  - `push` is the only growth.
  - Entries can persist across calls only after a `send` that fails after its promotion. The next `tick` drains them unconditionally.
- **Not re-reported.** The P12 mislabelling as `StoreError` in `accepted`, and the missing capacity test, are O6L-3 and O6L-4.

### (3) API
- `send` can now return `Reject(P12)`; unreachable and documented.
- `install_session` and `delete_session` may now output an owed `InboxDiscarded`; documented in the doc comments.
- Both changes are additive within existing types. The frozen oracle compiles and passes per the team's gate.

### (4) F0 fix `f7c27fa`
- Only fixture call sites changed: `CheckedEntropy::new`, `Store::format_keeping`, `load_session` and `commit_session` now go through `#[cfg(test)]` helpers in `node.rs` and `session/commit.rs`, plus the existing `read_records`.
- No test name, premise or assertion line is in the diff, and no production line changed.
- The commit message and the session log record the lead's guard-removed bite check.

### DR-2 (`driver.rs`)
- With no fault planted, the path is unchanged: `arrived += 1` only moved into the non-plant branch.
- The plant answers `Kept` with `client_reset` false, so it reaches the general `note_reoffer` call, which is the point of DR-2.
- Later offers are dropped through `fault_dropped`, in `offer` and in the end audit.

## Findings

### MIN-1 (minor): `docs/RESUME.md` is stale at 37461a7 and contradicts the status page on O6-R3-3
- **Commit:** `7cfa70d`. No later commit in the range updates it.
- **Where:**
  - `docs/RESUME.md:13` says inbox-build is "Not merged into `P=QP`" and that conformance-done is 2.
  - `:14` says "DR-2 RED and a partial GREEN, ATK-INB attack tests (if committed)".
  - `:20` lists the F0 conflict as next unit 1, which "blocks the P=QP merge".
  - `:40` says "Residual O6-R3-3 ... is accepted".
- **What is true:**
  - `decisions.md` (second-run entry, item 3) and `docs/status.md` both say O6-R3-3 is OPEN, to be closed or accepted by the owner before the inbox is switched on.
  - F0, DR-2 and ATK-INB are done.
- **Failure scenario:**
  - The owner says "resume". RESUME.md is "the whole brief", to be acted on without questions.
  - A fresh session re-opens F0 (its option (a) re-hashes a frozen oracle) and redoes DR-2.
  - It treats O6-R3-3 as owner-accepted, which removes a precondition for switching the inbox on.
- **Fix:** rewrite the hand-off block for the merged state. Mark F0-D1, DR-2, the doc nits and ATK-INB done, and P=QP at 37461a7. State that O6-R3-3 is open (not accepted), as status.md does.

### NIT-1 (nit): the short-window heap unit matches only "8 secret bytes then 8 zero bytes"
- **Commit:** `3bdd790`.
- **Where:** `conformance/tests/m2_heap_scan.rs`, `needle_for_short_window`. It pads the 8-byte window to `NEEDLE_LEN` with zeros.
- **Failure scenario:** an 8-byte piece of `x_0` freed next to non-zero bytes (for example the next status's tag) is not detected. The unit's name and the status pages say "short-window" without that qualifier.
- **Fix:** none for safety, since the comment states the pattern. Either scan for the 8-byte window itself, or name the unit for the pattern it matches.

### NIT-2 (nit): the status pages state the merge as done
- **Commit:** `37461a7`.
- **Where:** `README.md`, `crates/cairn-accept/README.md`, `crates/cairn-core/README.md` and `docs/status.md` say "merged into `P=QP` on 2026-11-29".
- **When it is true:** only once origin/P=QP actually moves to 37461a7.
- **Failure scenario:** the fast-forward is refused or slips, and the pages on the pushed branch claim a merge and date that did not happen.
- **Fix:** none if the fast-forward lands today. Otherwise correct the date or the claim.

## Conditions for the fast-forward
1. The fast-forward lands exactly `37461a7`, under the CTO-checked push rule and after the secret scan.
2. MIN-1 is fixed in the next docs commit. It does not need to block the fast-forward, but it must land before anyone says "resume".
3. Before the inbox is switched on, these stay open on the list:
   - O6-R3-3;
   - the unknown-outcome cases;
   - a row that did not load;
   - O6L-3 and O6L-4;
   - the draft §8.6.6 erratum;
   - U11-DRAIN;
   - a different-family review of ATK-INB.

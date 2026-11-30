# The CTO's independent review of the second U11 candidate (`8a19b7d`), 2026-11-30

Copied unchanged below the line, on the CTO's instruction of 2026-11-30 (04:52 EST), from the file the CTO's reviewer wrote. The reviewer was a deep-tier AI session started by the CTO, read-only, of the same model family as the sessions that built the candidate: it is not a cross-family review, and no human has reviewed this code. The rulings that came with it are in `stages/00_design/output/decisions.md`, the section dated 2026-11-30 (morning). Its minors m1, m2 (for the capped cell) and m4 are fixed on the lane `pqp/u11-see`, not yet merged; its nit n2 is fixed in the commit that added this copy.

---

# Review: P=QP b0bcf55 -> 8a19b7d (second U11 candidate)

Read-only: git show/diff/log/grep on refs only. No checkout, no cargo, no make.

## Scope confirmed
- `git merge-base --is-ancestor b0bcf55 8a19b7d` holds, so this is a true fast-forward. a92b45b is an ancestor of 8a19b7d.
- `git diff --name-only a92b45b 8a19b7d | grep -v '\.md$'` is empty: a92b45b..8a19b7d is .md only (README, RESUME, status, decisions, the design note, the session log, two verify pages).
- Code in b0bcf55..a92b45b: cairn-core (Cargo.toml comment, README, carrier.rs doc, inbox.rs, rows.rs, two new test files); cairn-accept (accept.rs, checker.rs, driver.rs, lib.rs, scenario.rs, known_unread.txt, Makefile, tests). No conformance/ file, frozen oracle or CI workflow is touched.
- known_unread.txt was generated on 492d171, which is not an ancestor of a92b45b (lane pqp/u11-see, cherry-picked). Between 492d171 and a92b45b, driver.rs and scenario.rs differ in comments only, and the core change does not alter behaviour, so the list is valid for a92b45b. The list's sums match the claims: smoke 846 messages in 38 conversations, accept 7,102 in 275.

## 1. cairn-core (O6L-3): no defect found
- inbox.rs @a92b45b:46-91, rows.rs:472-497. `owed_discard_room` now returns `Option<OwedRoom>`. The token's field is private to `inbox`, it is neither Clone nor Copy, and `owe_discard` consumes it. The behaviour is the same as the old bool check (len < MAX_SESSIONS), now enforced by the type system.
- The only callers are `promote` and the test hook (git grep). The P-12 refusal comes before `supersede`, so nothing changes on refusal. `send` calls `finish_promotion` first (carrier.rs:388), so its doc claim holds.
- No secret or plaintext handling changed. No new panic, unwrap or index. No public API change in a normal build: `hook_fill_owed_discards` is `#[cfg(feature = "test-hooks")]`, and only conformance/Cargo.toml enables that feature. No dependency change: the Cargo.toml diff is a comment. Both new test files are gated `all(pairing, test-hooks)`, and `make verify` (Makefile:32) runs cairn-core with both features, so they run.
- Pre-existing and documented open, not new: in `promote`, a poisoned store with an Err result clears the other row (rows.rs:486-489) and owes nothing. This is the "promotion whose commit outcome is unknown shows nothing" item, still OPEN in status/README/RESUME.

## 2. Gate: no quiet pass found
- Makefile diff, line by line: two targets, each now one `$(ACCEPT) --suite {smoke,accept}` line. No `-` prefix, no `|| true`, no `.IGNORE`, no MAKEFLAGS. `cargo run` propagates the child's exit code. CI (`verify.yml:131`) runs `make accept-smoke` with no `continue-on-error`.
- Exit mapping (accept.rs:208-233; checker.rs `unread_outcome`):
  - Any other violation, `never`, or `cap_missed` sets `other`, which gives exit 1.
  - Exit 3 only when every case equals a listed entry on all four fields (seed, from, class, count) within (loss, model).
  - A listed entry in the cell's seed range that did not occur is `KNOWN CASE NOT SEEN`, exit 1. A malformed or duplicate line is exit 1.
  - The suite rule is: 1 if any cell is 1, else 3, else 0.
  - When the result is 3 the last line is the OPEN line, and every case is printed with its class (UNREAD lines are not capped).
- No env read in the crate (only `std::env::args`), and no flag (`--strict-unread` is gone; parse rejects unknown keys).
- A cell panic is re-raised with `resume_unwind`, so the process exits 101, never 0 or 3.
- Message bodies are unique per side (`I#0001`, `I-d<round>`, `I-probe`), so the delivered match on (to, body) cannot mask a loss.
- The mailbox cell's HELD "VIOLATION" classes become checker violations (driver.rs:1343-1350), so they set exit 1.
- No make target or script regenerates known_unread.txt, so the baseline cannot bless itself. Hand edits fail closed: a removed line turns its case to NEW and a changed count fails, both exit 1. The one exception is in m1.

### Findings
- **m1 MINOR** (a92b45b, accept.rs:474-481 + checker.rs `unread_outcome`). The capped cell is matched against the known list under the key loss=0/independent. A future list line `loss=0 model=independent seed=1..8 ...` would turn a capped never-read case into exit 3. The list has no loss=0 line today. The fix (an empty list for the capped cell, decision 16) is on the lane after the candidate, not in it. Fix: bring it in before the list is next regenerated.
- **m2 MINOR** (accept.rs:307). `--conversations 0` (single-cell mode) exits 0, so a run of nothing reads as clean. This is not on the make path, since the suites hard-code N > 0. The fix is on the lane only (decision 16).
- **m3 MINOR** (driver.rs `Tracked.excluded`, `track` skipped when `mailbox_mode`). The never-read count undercounts by design, and this is documented in the README:
  - The internet-basic cell counts nothing.
  - One hand-over in a call that ends in a power cut excludes the message for good.
  - Frames lost on the air never count.
  
  So exit 0 on these paths is not evidence of no silent loss. Fix: keep the docs saying so; consider a count for the mailbox cell later.
- **m4 MINOR** (accept.rs:261-266). A panicking cell discards every cell's collected output (decision 19). It fails closed (101); the fix is on the lane only.
- **m5 MINOR** (u11_capped_in_the_runner.rs header). The `cap_missed` path, exit 1 when a capped conversation never reaches the cap, has no test. Fix: a unit test through a helper, or accept that it is untested.

## 3. Tests: add or strengthen only
- Five existing files (c7_delivers, checker_resync_and_calls, link_exchange, smoke, u5_review_probes): each `violations == []` or `is_empty()` became an equality on the full list with exact `ArrivedUnread` entries. Every other assertion is unchanged, and `must_be_clean` was only `violations.is_empty()`.
- Later in-range edits to the new U11 files re-pin seeds 4011, 4020 and the others with their classes (u11_unread_is_a_violation.rs:130-136). Nothing is dropped.
- No new `#[ignore]`, `should_panic` or cfg gate. The one cfg change (62ad7fb) adds `test-hooks` to a file that calls the hook.
- RED before fix: 8fd70c0 before a467aae, a5fb8fb before 587274b, 5fed8a2 before 15f5ac0, 9e6e608 before 5761a4e, 9355738 before ea733f5, 9611037 before 54ca828.
- **n1 NIT** (e2e8c79). A driver fix with no RED test; the commit says so.

## 4. Docs vs code
- No overclaim found. O6-R3-3 is OPEN in status, README and RESUME. O6L-3/4 are "kept open... for the CTO's review" (RESUME). The inbox is "not switched on anywhere" / "off by default". Exit 3 is "never a pass", and the CI job is "red on purpose".
- **n2 NIT** (8a19b7d docs/status.md). O6L-3 is still listed as "in progress" under "Still not reached", though it is built in the candidate.
- **n3 NIT** (lost_boot_resync_note.md §8(b)). "The gate passes silent loss today" is stale for the arrived class.
- **n4 NIT** (.github/workflows/verify.yml:89-93). The comment still says "800 conversations over four loss cells".
- **n5 NIT** (inbox.rs:61). Two tokens can be minted at len = MAX-1 (`&self`), so the bound rests on caller discipline, as the doc admits. `debug_assert!(self.owed_discards.len() < MAX_SESSIONS)` in `owe_discard` would make it checked.

## Counts / verdict
0 blocker, 0 major, 5 minor, 5 nit. No assertion weakened, no oracle or protected file changed, no dependency or feature change in cairn-core.

**Verdict: YES WITH CONDITIONS.**
1. The silent-loss row stays OPEN, and exit 3 is never cited as a pass. CI `accept-smoke` on P=QP is red on purpose, which the owner/CTO accept explicitly.
2. m1 (the capped cell's empty list) and m2 (zero conversations as a usage error) land before known_unread.txt is next regenerated.
3. O6L-3/O6L-4 are not declared closed by this merge alone; the inbox stays off.

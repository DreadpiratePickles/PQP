# Delta review: pqp/inbox-build 3bcd502..5e84aa3 (crates/)

Deep tier, read-only. No cargo run (a `make verify` was running in the checkout), no edit,
checkout, stash or commit. Inputs: `git diff 3bcd502 5e84aa3 -- crates/`,
`git log --oneline 3bcd502..5e84aa3` (17 commits), and `git show` for d89dffa and 2fe3005.
The earlier reviews already cover 9a7f964, 92c5d85, f52b200 and 8516580:
`inbox_build_review.md`, `inb_o6_review.md`, `inb_o6_review_r2.md` and `r3r5_o6r3_review.md`.
No security claim.

## Verdict: PASS WITH FINDINGS

- 0 blocker, 0 major, 2 minor, 4 nit.
- No finding breaks a CLAUDE.md safety assertion:
  - R9 deliver-nothing and no panic;
  - nothing delivered twice;
  - no counter, entry or key reuse;
  - commit before release.

## 1. d89dffa (INB-R-4, `crates/cairn-core/src/session/commit.rs` `legacy_commit`)

- **The change.** If `store.commit_session` returns `Err`, `drop_incoming()` runs before the
  error is mapped. The mapping itself is unchanged: `Medium` becomes `Reject(on_medium)` and
  anything else becomes `Store(e)`. This matches the prescription of INB-R-4 in
  `inbox_build_review.md:88-93`.
- **Commit before release holds.** If a `Medium` error comes after the write landed, the RAM
  staged body is dropped, and the record on the medium still holds it. The next boot
  (`load_rows`, then `push_held`) releases it under the same id. So it is never released
  before a commit returned, and a lost RAM copy cannot cause a double release.
- **Reachability is as stated.**
  - `set_inbox_budget` has two production callers, `node/rows.rs:108` and `:267`, both node
    rows.
  - `Receipt::legacy()` is built only by the test-hooks legacy `on_frame` (`legacy.rs:277`).
  - A legacy session therefore never stages a body outside a hand-built test.
- **Not fully symmetric.** See DR-3. The two `?` returns before the store call still leave a
  staged body. The session log (`2026-11-29-orch-auto-r7c11.md:67`) says this openly.
- **No failing test first.** `docs/status.md:81` says so ("fixed without a test"), and the
  slice review said a test was not needed.

## 2. 2fe3005 (R67-1, `crates/cairn-accept/src/mailbox.rs`, `driver.rs`)

- **The seam.** `note_reoffer` (mailbox.rs:117-127) keeps the first answer that is not
  `NotCommitted`:
  - `Kept` becomes `FinalOffer::Other`;
  - `Accepted` and `NoTag` are kept as they are;
  - a record that is already filled does not change.
- **The driver.** `Sink::offer` (driver.rs:1129-1131) now calls the seam in place of the
  inline match that mapped `Kept` to `None`. The line that creates the cut record
  (NotCommitted plus `client_reset`, driver.rs:1118-1128) is unchanged.
- **`classify` is unchanged.** `(end NoTag, first Other)` falls to `_ => NeverAccepted`, a
  violation, so the ruling's intent is met. The rule can only move a cell from excused to
  violation, so it fails closed.
- **The six RED units are unchanged.** `tests/r67_first_reoffer.rs` is identical between the
  RED commit 9c412af and the GREEN commit 2fe3005: GREEN touched only README.md, driver.rs
  and mailbox.rs.
- **The runs.** Both held-out runs were repeated with the fix and gave identical figures,
  with no Kept-first cell (session log line 62). `docs/status.md` records this. Because no
  run contains a Kept-first cell, nothing at driver level exercises the new wiring (DR-2).
- **Re-cut semantics are kept.** A second cut of the same frame (NotCommitted plus reset)
  resets `first_reoffer` to `None`, and the latest cut decides. That is correct: the second
  offer reached a receipt commit, so the earlier `Kept` was transient.
- **No new dependency.** `cairn_core::node::Disposition` was already imported by driver.rs.

## 3. Combined-range interactions

### R-3 session guard (receive.rs:192-199) with the owed-discard flag and promotion

- **The node guard runs first.** It is at carrier.rs:106-111, before `on_frame_traced`. So
  the session guard cannot be reached from `Node`.
- **Promotion with an unmarked old row.**
  1. The old row holds an unmarked body and is skipped (`Kept`).
  2. The Pending row is tried, accepts the frame, and its receipt may hold its own body.
  3. `accepted()` calls `finish_promotion`, then `promote`, which supersedes the old row and
     sets `discard_owed` on the kept row.
  4. `show_promotion` outputs `InboxDiscarded` before `Paired` in the same call.

  The output order is `Received`, then `InboxDiscarded`, then `Paired`. The promoted row is
  never the removed one.
- **A row cannot be promoted twice.** `finish_promotion` requires the table to say Pending
  and the session to say Paired. So `promote(index)` cannot run twice on one row and fold two
  owed bodies into one bool. The only lossy fold is the one already found: `other`'s own
  owed flag (O6-R3-1).
- **`discard_owed` is drained only by `show_promotion`.** Its callers are `accepted`, `send`,
  `poll_row` (every tick, for every listed row), `report_halt` and the pairing paths. The
  drain is `mem::take`, so each owed discard is shown at most once.
  - `delete_session` reads `owed` before `clear_row`.
  - A replacing install sums `owed` over the listed rows before `clear_row`.
  - Neither path also drains it through `show_promotion`, so nothing is counted twice.
- **No false positive.** Every discard count reads `holds_unmarked` or `discard_owed`. Each
  status is pushed only after the removing commit returned `Ok`: after `?` in
  `delete_session` and `promote`, and after `establish_full_as` returned `Ok` in install.
- **Poisoned paths show nothing.** Recorded under O-6 call 3 and O6-R3-2.

### `delete_session` returning `Result<Vec<Output>, CoreError>`

- **One production caller.** It is `node/wiring.rs:497` (`delete_from_phone`). `Ok(outputs)`
  passes the outputs through, and the error arms are unchanged.
- **Every other caller is a test.** The callers in `crates/*/tests` and `conformance/tests`
  either `.unwrap()` and drop the `Vec`, or compare it against `Err(...)`. These compile
  under any `Ok` type that is `PartialEq + Debug`.
- **No other `crates/*/src` caller.** cairn-accept, cairn-delivery, cairn-wallet-link and
  cairn-mailbox have no caller in `src`.

### The cairn-accept driver and node outputs (the inbox is off in the harness)

- **The inbox is off.** `boot_node` uses `NodeConfig::new(MESHTASTIC)`, where `inbox: None`
  (node.rs:148).
- **Unkept, InboxDiscarded and NotHeld are not violations.** At driver.rs:504-508 a
  `Status` matters only as `RePairInPerson` or `SessionLost`, which become `Event::Halted`.
  Every other status, these three included, is ignored.
- **They cannot be emitted with the inbox off.**
  - `Unkept` and `InboxDiscarded` need `holds_unmarked`, which needs a held body.
  - A held body needs a budget, or a loaded 0x83 record. Both emit `Output::Received`, which
    the driver already reports as a harness error (driver.rs:516-520).
  - `NotHeld` needs `inbox_on()`.

  Ignoring them is therefore correct, and the `Received` check covers the only way to reach
  them.
- **Setup is not affected.** The setup check at driver.rs:1188 (any `Status` after
  CERT_INSTALL) does not meet these statuses. `install_scrubbed` now builds its show status
  through `push_shown`, which produces the same `Output::Status { peer: Some(peer), status }`
  as `shown`.
- **`Kept` meets R67-1 only when the inbox is on.** With the inbox off, a `Kept` from H-05
  cannot occur. Once it is on, H-05 is exactly the `Kept` case R67-1 records. One gap follows
  from R3R5-1 (see DR-5).

### README and doc claims in the range (crates/*/README.md)

- **No security claim** in either README.
- **cairn-accept README.**
  - The R67-1 paragraph matches the code.
  - The seed 900007 sentences match `stages/03_verify/output/seed_900007_trace.md`.
  - One stale sentence (DR-6).
- **cairn-core README.**
  - `Node::inbox_not_held` matches node.rs:441-453 (RAM only, `send_row_of`).
  - The InboxDiscarded sentence is stated without its exceptions (DR-1).

## 4. Test modules in crates/*/src

- **Changed `src` files.** `driver.rs`, `mailbox.rs`, `node.rs`, `node/carrier.rs`,
  `node/rows.rs`, `node/wiring.rs`, `session.rs`, `session/commit.rs`, `session/receive.rs`
  and the new `session/inbox_guard_tests.rs`.
- **Existing `#[cfg(test)]` blocks.** Only `node/carrier.rs` (from :519 at 3bcd502, from :531
  at 5e84aa3) and `session/receive.rs` (:533 and :541) have one. Both tails are
  byte-identical between the two commits (checked with `diff` on the file tails). Every hunk
  of the range lies above them.
- **`session.rs`.** The only addition is `#[cfg(test)] mod inbox_guard_tests;` at :54-55.
- **`inbox_guard_tests.rs`.**
  - It was written in 352a4f9 (RED).
  - Its one later change is in f52b200, at :238-250: a `match &result { Ok(..) => {..},
    Err(_) => {} }` becomes `if let Ok(shared) = &result { .. }`. That is equivalent, and
    the assertions are unchanged.
  - No other commit in the range touches it.

**Confirmed.**

- **No new `unsafe`.** The only added lines that mention it are five
  `#![forbid(unsafe_code)]`, one per new test file.
- **No panic site added in `src`.**
  - The new loops are bounded at 2 per row and at `MAX_SESSIONS` rows.
  - Every `try_from` is mapped to an error.
  - `expect` appears only in test code.

## 5. Parked residuals (decisions.md:1015-1028, "INB-O6 residuals after three review rounds")

- **Faithful to the review.** The entry matches `r3r5_o6r3_review.md` O6-R3-1, -2 and -3.
  Item 4 points at the call-3 cases of the O-6 ruling. The claim "nothing is delivered,
  nothing is delivered twice, nothing is reused" holds:
  - every residual is a missing `InboxDiscarded`;
  - the body itself is gone from the store, or, under O6-R3-3, already released once as
    `Received`;
  - no path releases it again or reuses an entry.
- **The gating condition is stated** in decisions.md and in `docs/status.md:81`: closed or
  owner-accepted before the inbox is switched on.
- **Nothing worse found.** The other ways a bool could collapse were checked:
  - a second promotion of the same row is impossible;
  - a replacing install sums per row;
  - delete reads both counts.

  The only lossy path is `promote` reading `other.holds_unmarked` but not `other.discard_owed`
  (O6-R3-1), plus the poisoned `clear_row` paths (O6-R3-2).
- **Two wording issues** (DR-4) and two missing dispositions (DR-5).

## Findings

### DR-1 (minor) The InboxDiscarded doc is stated without its exceptions and omits the promotion path

- **Where.** `crates/cairn-core/README.md:65` ("When the removed row held a body the platform
  had not signalled, the deletion, and a replacing pairing, show `Status::InboxDiscarded`")
  and `crates/cairn-core/src/node.rs:253-256`.
- **Breaking state.** The O6-R3-1 probe state, or a poisoned deletion of an owing row
  (O6-R3-2), or a reboot before the owed status is shown (O6-R3-3), or a deletion whose
  commit outcome is unknown, or a row that did not load. In each, an unsignalled body is
  discarded and no status is shown, although the README states it unconditionally. Separately,
  R's promotion (`promote`, rows.rs:446-478) also shows it, owed until the next call that
  shows the promotion, and neither doc says so.
- **Fix.** Add the promotion path. Add "except the residuals parked in decisions.md ('INB-O6
  residuals after three review rounds') and the O-6 call-3 cases". Mirror this in the
  `Status::InboxDiscarded` doc comment.
- **Test.** None (documentation).

### DR-2 (minor) The R67-1 wiring in the driver is not pinned by any test

- **Where.** `crates/cairn-accept/src/driver.rs:1129-1131`, `tests/r67_first_reoffer.rs`.
- **Breaking state.** Revert the driver to the old inline match (`Kept => None`) and leave
  `note_reoffer` as it is. All six R67-1 units still pass, because they call `note_reoffer`
  and `classify` directly. The held-out and smoke runs also pass, because no Kept-first cell
  occurs in them (session log line 62). The excuse R67-1 closed would silently return.
- **Fix and test.** Add a driver-level unit: a planted `MailboxFault` (or a test-only Sink
  hook) that makes a cut frame's first re-offer after the reboot return `Kept`, then `NoTag`
  from then on. Expect `CellNeverAccepted` (a violation), not a lost-at-commit count. This is
  fail-closed harness code, so it is not a blocker.

### DR-3 (nit) `legacy_commit` still leaves a staged body on its two early returns

- **Where.** `crates/cairn-core/src/session/commit.rs:344-346`
  (`encode_hot(..)?`, `hot_with_body(..)?`, `changed_cold()?`). Compare
  `commit_and_release:171-184`, which drops the body on a stopped store and on a
  `hot_with_body` error.
- **Breaking state.** None reachable. It needs a legacy session with a budget (test-hooks
  only) and an encode or wrap error. The leftover `incoming` would ride into the next
  successful commit and be released after it: commit before release still holds, and the
  entry is consumed in RAM, so nothing is delivered twice. Still, "symmetric with
  commit_and_release" in the commit message is not quite true. The session log does say so.
- **Fix.** Fold the three steps into one fallible block and call `drop_incoming()` on any
  `Err`.
- **Test.** Optional: a test-hooks unit with a budget on a legacy session and a forced store
  error, asserting `held_release()` is `None` after the next successful commit.

### DR-4 (nit) The wording of O6-R3-1 in decisions.md understates its window

- **Where.** `stages/00_design/output/decisions.md:1021`.
- **State.** The entry says "no call that outputs in between". In the probe
  (`probe_o6r3_1_test.rs.txt`, review steps 3 and 4), a whole pairing ceremony and the
  hello's `on_carrier` both output in between. The real condition is narrower: no `tick`, no
  successful `send` to the peer, and no frame accepted on the owing row. Also, "a later
  replacing pairing" is the colloquial sense: the third save is `CreateAs::Beside`, and the
  loss happens in `promote`. The outcome stated (a status not shown) is correct.
- **Fix.** Reword: "...with no `tick` and no call that shows the owing row's promotion in
  between (a full pairing ceremony may run); the loss is in `promote`, which reads the
  superseded row's unmarked body but not its owed flag".

### DR-5 (nit) R3R5-1 and R3R5-2 have no disposition

- **Where.** `r3r5_o6r3_review.md` (R3R5-1: at the session API the H-05 guard reads as
  M-03/`NoTag`, not `Kept`; R3R5-2: a raw `Session` loaded with an unmarked body refuses
  every frame forever). `decisions.md:1015-1028` says "the remaining findings are recorded
  here" but does not list them. The session log names them, but nothing disposes of them.
- **Interaction found in this review.**
  1. Suppose a future entry point bypasses the node, for example a mailbox fetch that calls
     the session directly, as `inbox_guard_tests.rs:214` anticipates.
  2. A cut frame's first re-offer while an unmarked body is held would then answer `NoTag`.
     R67-1 records `NoTag` as the excused first answer.
  3. If the body is never marked, the end answer is `NoTag` too. The cell would then be
     classed `LostAtCommit`, although the cut consumed nothing.

  That is the very excuse R67-1 closed. It cannot happen today: the node guard runs first,
  and the harness keeps the inbox off.
- **Fix.** Record a disposition for both nits. For R3R5-1, make "map the session guard to
  `Kept` (an `unkept` flag on `Received`/`Shared`)" a precondition of any non-node receive
  entry point and of I-U3.

### DR-6 (nit) One stale sentence in the cairn-accept README

- **Where.** `crates/cairn-accept/README.md:59`: "A persistent inbox is being designed to
  close it; it is not built." The line was edited in this range.
- **State.** On this branch the inbox is built, off by default, and the cell runs with it off
  (`docs/status.md:81`). This understates, it does not overclaim.
- **Fix.** "A persistent inbox (R7-C11) is built on `pqp/inbox-build`, off by default; this
  cell runs with it off, so the figures below are with today's v0.3 behaviour."

## Checked and fine (no finding)

- R9 in the new code. Every new status is pushed only after `Ok`, and nothing is delivered
  on `Err`.
- `send` moves `let mut outputs` above `finish_promotion`. This changes nothing on its error
  returns: `outputs` is dropped, and the owed flags stay.
- A poisoned replacing install (rows.rs:275-285) clears every listed row and shows nothing.
  This matches `promote` and `delete_session`.
- `inbox_not_held` reads `send_row_of`, RAM only, and is `None` for an unknown or unloaded
  peer.
- The `Output` construction paths of the new statuses all go through `push_shown`
  (scrub, then build). This is consistent with HSR-1.

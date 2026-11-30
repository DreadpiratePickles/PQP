# Review round 2: R7-C11 O-6 fix (uncommitted, branch pqp/inbox-build)

Scope: `git diff -- crates/` (cairn-core/src/node/rows.rs, node/carrier.rs), the answer to
round 1 (`stages/03_verify/output/inb_o6_review.md`, O6-R-1, O6-R-2, O6-R-4), against the
ruling "R7-C11 O-6 ... (Bobby via CTO, 2026-11-29)" in `stages/00_design/output/decisions.md`
(line 962 on). Read-only, no cargo run. No security claim.

## Verdict: PASS WITH FINDINGS (one major: the implementer's "unreachable" claim for `send` does not hold)

## 1. O6-R-1: fixed

- Count: rows.rs:242-250 counts the indices of `listed` (rows.rs:214, `rows_of(peer)` over
  `store.table()`) whose RAM session `holds_unmarked`.
- Removed: commit.rs:583-593 clears every entry of `self.stored` whose fingerprint is the
  peer. `store.table()` is `shown_table(&stored, &lost)` (commit.rs:151-153, 805-813),
  which only rewrites statuses, never which indices hold which fingerprint. So `listed` is
  exactly the removed set: nothing counted that is not removed, nothing removed that is
  not in `listed`. The RAM clear (rows.rs:267-272) runs over the same `listed`.
- A removed row with no RAM session (lost at boot) is not counted: the O6-R-3 residual,
  recorded under call 3. Not a regression.
- Statuses only after Ok: every Err of `establish_full_as` returns at rows.rs:258-263
  before rows.rs:274-278. `establish_records` (session/create.rs:257-279) cannot fail after
  `create_records` returned Ok. The one post-commit Err (commit.rs:676, key destruction
  after the commit, store poisoned) shows nothing, which is call 3.
- Proved by `o6r1_replacing_counts_every_row_of_the_peer` (inb_discard_replacing.rs:215).

## 2. O6-R-2: fixed in `promote`, but the pushed status can be dropped by `send`

- `promote` (rows.rs:419-451): `discards_unmarked` noted on `other` before `supersede`
  (rows.rs:439); pushed only after `result.map_err(..)?` (rows.rs:446-449). `other` is
  exactly the `drop` row the store clears (commit.rs supersede, `entries[drop] = None`).
- Callers of `finish_promotion`:
  - `accepted` (carrier.rs:241): pushes into `on_carrier`'s `outputs`, which every path of
    `on_carrier_with_disposition` returns. Kept.
  - `poll_row` (carrier.rs:455): pushes into `tick`'s `outputs`; `mirror_on_link`
    (wiring.rs:406-424) keeps every output. Kept.
  - `send` (carrier.rs:373): **can be dropped**. See O6-R2-1.

The claim "unreachable because `send_row_of` prefers the non-Pending row" is false.
`send_row_of` (rows.rs:387-394) tests the **RAM** session status, not the table's. The
row `finish_promotion` acts on is exactly one whose table says Pending and whose RAM
session says Paired (carrier.rs:262-266), so to `send_row_of` it is a non-Pending row
like the old one, and index order decides. When the new row B has the lower index, `send`
picks B, the promotion commit supersedes A, and then `send` can still return Err.

## 3. Poisoned store: consistent with call 3

- `promote`: on a poisoned `supersede`, `clear_row(other)` runs (rows.rs:443-445), Err
  is returned, and nothing is pushed. The same in `delete_session` (rows.rs:330-337).
- `install_scrubbed`: no status on any Err, which is consistent. Its RAM is not cleared
  on a post-commit poison. That is older behaviour, see O6-R2-2.

## 4. O6-R-4: fixed, behaviour-identical

`push_shown(&mut outputs, Some(peer), show)` (rows.rs:279) pushes
`Output::Status { peer: Some(peer), status: show }` (rows.rs:63-71), the same value as
`shown(peer, show)` (rows.rs:49-54), in the same position. The only addition is
`scrub_stack` (session/place.rs:53-56), a zeroed local with no other effect.

## 5. R9, delivery, HSR-1

- No indexing, no unwrap, no new arithmetic. `u8::try_from` with `?` is as before. The
  `?` ordering means nothing is pushed on an error.
- Nothing is delivered on error. `send`'s early `Vec::new()` (carrier.rs:372) allocates
  nothing, and an Err still returns no outputs.
- HSR-1: every new `InboxDiscarded` goes through `inbox::push_status` -> `push_shown`
  (inbox.rs:43-45), the scrub-then-`#[inline(never)]`-build helper. That covers the
  promote one too, from `promote`'s frame, as in `delete_session`. The new row's status
  now goes through it as well. No new exposure through a stale stack.
- Output order: in `accepted` the order is Deliver/Received, then InboxDiscarded, then
  Paired. In `send` and `install` the order is InboxDiscarded first, then the new status.
  This is consistent.

## Findings

### O6-R2-1 (major) `send` drops the `InboxDiscarded` its own promotion commit pushed
- Where: carrier.rs:372-373 (`finish_promotion(index, &mut outputs)?` into a local vec),
  then carrier.rs:386-388 (`return Err(error)` from `send_message`) and carrier.rs:398
  (`return Err(R04)`). The local `outputs` is dropped on both returns. rows.rs:387-394
  (`send_row_of` tests the RAM status); rows.rs:439-449 (`promote` pushes only into the
  given vec, with no owed flag).
- Breaking state (all through the public API):
  1. Holder D, inbox on, is R. Build the same rows as `o6r1_run`
     (inb_discard_replacing.rs:163-198). Put a filler at row 0, pair P with D as R so A
     takes row 1, and let A hold an unmarked body. Delete the filler, then run a replacing
     pairing with D as R and the hello lost. B is now Pending at row 0, beside Paired A at
     row 1.
  2. The new I's first frame reaches D while the table commit of the promotion is refused
     with nothing written. The store goes on running (`MediumError::NoErasedLocation`, or
     an entropy refusal; the `Once` medium of m7_slice_review.rs:90-136 does exactly
     this). B is now Paired in RAM and Pending in the table, and A is untouched. The
     output is StoreError, which is correct so far.
  3. Before any `tick`, the platform calls `send(&P, body)`. The call fails after the
     promotion commit, for example with `b""` (`BodyEmpty`, session/send.rs:31-33).
     `BodyTooLong`, `Capped`, M-10, `EpochLimit`, a store refusal of the send's own
     commit, or R04 do the same.
  4. `send_row_of(P)` returns 0 (B), because both RAM sessions are non-Pending. Then
     `finish_promotion` -> `promote(0)` -> `other = 1` (A, status_at Paired) -> `supersede`
     returns Ok. A and its body are removed and `InboxDiscarded` is pushed into the local
     vec. `send_message` returns Err, and the vec is dropped.
  5. Paired is still shown later, because `promotion_owed` is set (carrier.rs:269). The
     discard has no owed flag, so it is never shown. This is the silent discard the
     ruling rejects. The doc comment at carrier.rs:368-369 promises the promotion is shown
     later, but not the discard.
- Fix: make the discard owed like the promotion. Have `promote` record an owed discard
  instead of, or as well as, pushing it, and emit it from `show_promotion` before
  `Status::Paired`. Use a counter on the kept row, or a node-level `Vec<Fingerprint>`.
  `show_promotion` runs on every success path and at the start of every `tick` for every
  entry (carrier.rs:432-434), so the next call that outputs shows it. Use
  `inbox::push_status` for HSR-1. If the counter is per row, `delete_session` and a
  Replacing `install` must add a cleared row's owed count to their own `InboxDiscarded`.
  Otherwise `clear_row` drops the counter. A node-level list survives `clear_row` without
  that step. Update the doc comment of `send`.
- Proving test (cairn-core/tests, alongside inb_discard_replacing.rs): use the `o6r1_run`
  rows on a holder booted over a `Once`-style medium. Refuse the promotion's table commit
  during `on_carrier(&hello[0][2..])`, then call `send(&P, b"")` and expect
  `Err(BodyEmpty)`. Then call `tick`. Expect exactly one `InboxDiscarded` for P across
  the outputs of the `on_carrier` and the `tick`, the table to hold P once, and
  `assert_reboot_releases_nothing`. It fails today with zero. Add a marked-body twin that
  expects none.

### O6-R2-2 (minor, older behaviour, not from this diff) `install` keeps the removed rows in RAM after a post-commit poison
- Where: rows.rs:258-263 returns before the clear at rows.rs:267-272.
  `create` (commit.rs:654-679) can return Err after the global commit landed, when
  `destroy_record_keys` of an old row fails, which poisons the store.
- State: the removed rows stay in RAM, together with any boot RESYNC `Held` for them.
  `release_next_held` (carrier.rs, `tick`) needs no commit, so a held RESYNC frame of a
  session the table no longer lists can still be sent. A body held in RAM is not
  released: its release needs a commit, and the guard refuses every commit. No status,
  which call 3 allows. `promote` and `delete_session` clear RAM on a poisoned store
  ("the RAM state goes either way", rows.rs:330-334), but `install` does not.
- Fix: in the Err arm, when `how` is Replacing and `self.store.poisoned().is_some()`, run
  `clear_row` over `listed` before returning. No status.
- Test: Replacing install with `MemMedium::fail_at` on the mutation that destroys the old
  row's key slot, after the global commit. Expect Err and no `InboxDiscarded`, and that a
  following `tick` releases no frame for P.

## Observation (no finding)

- The promotion frame can itself be a held body. `push_held` (carrier.rs:132) runs before
  `accepted`, so one `on_carrier` can show `Received{P, id Y}` followed by
  `InboxDiscarded{P}`, where the discard is A's older id X. With the unit variant
  (call 1), the platform cannot tell which of P's unmarked ids went. This is the cost of
  call 1, not of this diff. Listed for the slice review beside O-13.

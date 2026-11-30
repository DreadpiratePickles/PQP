# Review: INB-R-3, INB-R-5 and INB-O6 round 3 (uncommitted, branch pqp/inbox-build at ef1e71a)

Scope: `git diff -- crates/` (cairn-core README.md, node.rs, node/carrier.rs, node/rows.rs,
session/receive.rs, session/inbox_guard_tests.rs). It answers INB-R-3 and INB-R-5
(`stages/03_verify/output/inbox_build_review.md`) and O6-R2-1 and O6-R2-2
(`stages/03_verify/output/inb_o6_review_r2.md`). It is checked against the ruling "R7-C11 O-6
... (Bobby via CTO, 2026-11-29)" in `stages/00_design/output/decisions.md` (line 962 on).

The review was read-only on the repository. I ran these targeted tests, and all passed:
- `--lib inb_r3`: 2 tests.
- `--test inb_discard_owed`: 4 tests.
- `--test inb_discard_replacing`: 4 tests.
- `--test inb_discard_wiring`: 3 tests.
- `--test inb_not_held_count`: 2 tests.

I ran one probe test in a scratch copy of the workspace, outside the repository. Its body
is `probe_o6r3_1_test.rs.txt` beside this file. No security claim.

## Verdict: PASS WITH FINDINGS

- Unit 1 (INB-R-3, INB-R-5) is fixed, with two nits.
- Unit 2 fixes O6-R2-1 and O6-R2-2 on the paths they name.
- One owed discard can still be lost without a sound when the owing row is itself
  superseded by a later promotion (O6-R3-1). A probe reproduces it through the public API.
- Two rulings for the implementer's doubts are given below.

## Unit 1: INB-R-3 (session guard)

- **Every receipt path is covered.** `stage_incoming` has one caller, `receive_inner`
  (receive.rs:345). Every frame path reaches `receive_inner` through `receive_mode`:
  - `on_frame` (session.rs:400) -> `on_frame_shared` -> `on_frame_traced` -> `receive_traced` -> `receive_mode`.
  - The legacy path (legacy.rs:279).
  - RESYNC frames (`recv_window`, receive.rs:234) and statements (App::Statement) are
    reached only after the guard at receive.rs:197.
  - The boot load sets `held` (`put_loaded_body`) and commits through `commit_and_release`
    with no `incoming`. That rewrites the unmarked body (item 5) and stages nothing.

  So no path can stage over an unmarked body.
- **The guard sits before anything that changes state.** It comes after `refuses_all`, so a
  halted session is still `Err(Halted)` as before. It comes before the length and type
  checks, the candidate lookup and `open_counted`. No AEAD trial runs, no undo point is
  taken, no entry is erased and no commit is tried. `Reached` stays `Untried`. Only
  `ensure_window` runs first, which is a RAM cache of derived tags and runs on every
  receive already.
- **`Ok(default)` changes nothing at the node.** `on_carrier_with_disposition`
  (carrier.rs:106-113) tests `holds_unmarked()` before `tick` and before `on_frame_traced`.
  It shows `Unkept` once and sets `Kept`, so the new branch is unreachable from the node.
  If it were reached:
  - `opened` is false and `trials` is 0.
  - `receive_traced` returns `released: None`, and the node `continue`s.
  - The disposition stays `NoTag`, or whatever an earlier session set.
- **No caller sees the frame as consumed.**
  - `Session::on_frame` maps it to `Err(Reject(M03))`.
  - The legacy path returns `Ok(None)`.
  - `NoTag` keeps the cell in `cairn-mailbox` (client.rs:236, `NoTag | Kept => kept`).
- **The guard ignores whether the inbox is on.** This is fail-closed and matches the
  node's guard, which ignores it too. A body that is still held after the inbox was
  switched off:
  - is released at boot (`load_rows` -> `push_held`, rows.rs:151-155, with no budget test);
  - can be marked by `Node::kept` (node.rs:472, with no budget test);
  - is removed by `remove_marked` at the next tick (inbox.rs, with no budget test).

  So the node cannot wedge it. The raw `Session` API can (R3R5-2).
- **The test edit is behaviour-identical.** In `inbox_guard_tests.rs`, `match &result {
  Ok(shared) => {..}, Err(_) => {} }` became `if let Ok(shared) = &result {..}`. The `Err`
  arm was empty, the body is the same, and nothing else changed.

## Unit 1: INB-R-5

`Node::inbox_not_held` (node.rs:450) reads `Session::inbox_not_held` (a RAM `u32`,
saturating) for `send_row_of(peer)`. It is read only and returns `None` for an unknown peer
or an unloaded row. The README line matches it.

The doc says "the old, not Pending, one". `send_row_of` tests the RAM status, so in the
window where the row is Paired in RAM and Pending in the table, index order decides, as
`send` does. That is the predecessor's O6-R2-1 analysis. It is consistent with `send`, so
it is not a finding. The doc wording could say "the row `send` uses" and stop there.

## Unit 2: INB-O6 round 3

### Where the flag is set, shown and cleared

- **Set.** Only in `promote`, after `result.map_err(CoreError::Store)?` (rows.rs:469-476),
  and only when `other` held an unmarked body. So it is set only after the removing commit
  returned.
- **Shown.** Only in `show_promotion` (carrier.rs:290), through `mem::take`, so it is
  cleared exactly when it is emitted.
  - `delete_session` reads it before the store call. It emits it after `?` and resets it
    through `clear_row` on Ok or on poison. On a refusal with nothing written, the row and
    the flag stay, nothing is emitted, and the next tick shows it.
  - A Replacing `install` counts it before the commit, emits it after Ok, and resets it
    through `clear_row(listed)`.

  No path shows it twice.
- **Every caller of `finish_promotion`:**
  - `accepted` / `on_carrier` (carrier.rs:241-245): `show_promotion` runs right after it,
    also when the call fails (the flag is not set then).
  - `poll_row` / `tick` (carrier.rs:463-466): it is shown in the same call. `poll_row`
    also calls `show_promotion` first, for every table entry (carrier.rs:440-442), so an
    owed flag is shown at the next tick at the latest, for as long as the owing row is
    listed.
  - `send`: every `Err` after `finish_promotion` (`send_message` Err, R04 with empty
    frames) leaves the flag set. The success path shows it at carrier.rs:408.
  - `report_halt` (carrier.rs:523) shows it too.
  - `forget_owed_results` and `drop_owed_results` (wiring.rs:800-821) do not touch it.
  - A fresh or Beside `install` writes `Row` only at a free table index, which `clear_row`
    already reset.
- **The order is unchanged.** In `on_carrier` the order is Received/Deliver, then
  InboxDiscarded, then Paired. In `send`, `tick` and `install` it is InboxDiscarded, then
  the new status.
- **HSR-1.** Every new `InboxDiscarded` goes through `inbox::push_status` -> `push_shown`
  (scrub, then the `#[inline(never)]` build): `show_promotion`, `delete_session` and
  `install`.
- **R9 and panics.** No indexing and no unwrap. `usize::from(bool) + usize::from(bool)`,
  and `.sum()` over at most 2 * MAX_SESSIONS, cannot overflow. Nothing is delivered on any
  `Err`.
- **Poisoned Replacing install (O6-R2-2).** `listed` is computed before the store call and
  never holds the new index. `clear_row` drops each removed row's RAM and its held boot
  RESYNC. No status is shown (call 3). Frames for the peer then get `NoTag`, and the
  mailbox client keeps the cell on `NoTag`. `promote` and `delete_session` already set this
  precedent.

  Observation: `poisoned().is_some()` is also true when an earlier call poisoned the store,
  so a Replacing install on an already-stopped store clears RAM although nothing was tried.
  That is harmless, because a stopped store refuses everything until the reboot, and it
  matches `promote` and `delete_session`.

## Rulings on the implementer's doubts

- **(a) A row carrying `discard_owed` is deleted or replaced on a poisoned store.** The
  owed discard is lost. This is **outside call 3 as written**. Call 3 covers a commit whose
  own outcome is unknown, because the next boot either loads the row and releases the body
  again or does not. The owed discard is different: it belongs to an earlier removal whose
  commit did return, so that body is certainly gone and no boot will release it. The same
  happens to `other`'s flag when `promote`'s `supersede` poisons the store (rows.rs:466-467).

  It needs a poisoned store (a medium failure inside a deletion or replacement) and no tick
  between the failed send and that call, so it is narrow. Either record it as a further
  residual under call 3, or fix it together with O6-R3-1 by moving the owed count off
  `Row`, so that `clear_row` cannot drop it. See O6-R3-2.
- **(b) `delete_session` can emit two `InboxDiscarded` for one peer.** This is **correct,
  not a finding.** The two statuses are for two different bodies:
  1. the body of the row superseded at this row's promotion (owed);
  2. this row's own unmarked body.

  Call 1 makes the unit status mean exactly one body, and the Replacing install already
  emits one status per body (O6-R-1). The platform cannot tell which ids went. That is the
  cost of call 1, already listed for the slice review beside O-13.
- **A reboot before the owed discard is shown.** The flag is RAM, so it is lost, and after
  the reboot nothing shows the discard. Every status that is output after a commit can
  already be lost if power fails between the commit and the platform reading the call's
  outputs; the deletion's own `InboxDiscarded` has that window too. The ruling implicitly
  accepts that window, since it does not ask for a durable status. The owed flag only
  lengthens the window, from the end of the call to the next call that outputs, which is
  the next tick at the latest. This is not a code finding. It should be recorded as a named
  residual under call 3 (O6-R3-3), because call 3 as worded covers only commits that do not
  return.

## Findings

### O6-R3-1 (minor) An owed discard is lost when a later promotion supersedes the owing row

- **Where.** `crates/cairn-core/src/node/rows.rs:462-476` (`promote`).
  - `discards_unmarked` reads only `other`'s `holds_unmarked`.
  - `clear_row(other)` at :467 resets `other.discard_owed` without carrying it to `index`.
  - `discard_owed` is a `bool` (rows.rs:38), so it cannot hold "owed plus unmarked".
- **Breaking state** (public API, no fault after the first one):
  1. Reach the O6-R2-1 state (`o6r2_1_state` in inb_discard_owed.rs): A at row 1 holds an
     unmarked body, and B is Paired in RAM and Pending in the table.
  2. Call `send(&P, b"")`. The promotion supersedes A and B owes A's discard. `send`
     returns `Err(BodyEmpty)`.
  3. Before any `tick`, run a third replacing pairing, with D as R and I's hello lost.
     `save` picks `CreateAs::Beside`, because P's statuses are `[Paired]`, so Z is Pending
     beside B. No call on the pairing link shows a promotion.
  4. The hello reaches D through `on_carrier`. Z is promoted, `promote(Z)` takes
     `other = B` (Paired), the `supersede` returns Ok, and `clear_row(B)` drops
     `B.discard_owed`. B holds no unmarked body, so Z owes nothing.
  5. `tick`: nothing is shown. A's body was discarded without a sound, which the ruling
     rejects.
- **Proof.** The probe `probe_o6r3_1_owed_discard_lost_when_owing_row_is_superseded`, run
  in a scratch copy, adds steps 3 to 5 to `o6r2_1_state` and asserts one `InboxDiscarded`
  across the hello, the pairing, the second hello and the tick. It fails today with
  `left: []` (zero statuses). Rows: `[Paired B, Pending Z]` after the pairing, `[Paired]`
  after the hello.
- **Reachability.** It needs no tick between a failed send right after a promotion and the
  end of a whole pairing ceremony plus its first frame. A platform that ticks at its own
  interval makes this unlikely, but the API does not prevent it.
- **Fix.** Make the owed discard a count:
  - Change it to `discards_owed: u8`, saturating, or a `usize`.
  - In `promote`, before the store call, read `other`'s count. After Ok, set
    `index.discards_owed += other_owed + usize::from(discards_unmarked)`.
  - `show_promotion` emits that many statuses.
  - `delete_session` and `install` add the count where they now add the bool.

  Alternatively, keep a node-level list of owed discards (`Vec<Fingerprint>`) that
  `clear_row` does not touch, drained by `show_promotion` for that peer and at every `tick`.
  That also answers O6-R3-2.
- **Proving test.** The probe body above, as a new frozen test in
  `crates/cairn-core/tests/` beside `inb_discard_owed.rs` (`o6r2_1_state` must also return
  P's `OSide`). Expect exactly one `InboxDiscarded{P}`, the table holding P once, and
  `oassert_reboot_releases_nothing`. Add a marked-body twin that expects zero.

### O6-R3-2 (minor) A poisoned deletion, replacement or supersede of the owing row drops its owed discard

- **Where.**
  - rows.rs:358-363 (`delete_session`): `clear_row` on poison, then `?`, and the owed
    count is never emitted.
  - rows.rs:281-284 (poisoned Replacing install): `clear_row(listed)`, then `Err`.
  - rows.rs:466-467 (`promote` on poison): `clear_row(other)`.
- **State.** As in O6-R3-1 steps 1 and 2. Then `delete_session(&P)`, or a replacing
  install, whose call poisons the store. Doubt (a) above explains why this falls outside
  call 3 as written.
- **Fix.** Either record it as a residual under call 3 (maintainer's call, reversible), or
  use the node-level owed list of the O6-R3-1 alternative, shown at the next `tick`.
- **Test.** If fixed: the O6-R2-1 state, `send(&P, b"")`, then `delete_session(&P)` on a
  `MemMedium::fail_at` set at the deletion's key destruction. Expect `Err(Store)`, then one
  `InboxDiscarded{P}` at the next tick.

### O6-R3-3 (nit, record only) An owed discard is RAM: a reboot before it is shown loses it

- **Where.** rows.rs:38 (`Row::discard_owed`).
- **State.** As in O6-R3-1 steps 1 and 2, then a power loss before any `tick`. After the
  boot, A is gone from the table and nothing shows the discard.
- **Fix.** None in code. Record it in decisions.md under O-6 call 3 as a third residual:
  the inherent window between a commit and the platform reading the outputs, lengthened to
  the next output call after a `send` that failed after its promotion.

### R3R5-1 (nit) At the session API, the guard's result reads as M-03 / NoTag, not Kept

- **Where.** `crates/cairn-core/src/session/receive.rs:197-199`.
- **State.** None today, because the node skips first. A future entry point that calls
  `on_frame_traced` directly and maps the result as the node does would report `NoTag` for
  a frame that is held for after the mark. `cairn-mailbox` keeps the cell on `NoTag`, so no
  data is lost. But the cairn-accept audit (R67-1 ruling) separates `Kept` from `NoTag`.
  `Session::on_frame` reports `Err(Reject(M03))`.
- **Fix (optional).** Add an `unkept: bool` to `Received` and `Shared`, which a direct
  caller maps to `Kept`, or note the contract in the doc of `on_frame_shared` and
  `on_frame_traced`. The fixed test does not assert "no AEAD trial": `Trials` is only
  printed. A later test could assert `trials.0 == 0`.

### R3R5-2 (nit) A raw `Session` loaded with an unmarked body refuses every frame forever

- **Where.** `crates/cairn-core/src/session/load.rs:32` (`pub fn load`) and
  receive.rs:197. `mark_kept` and `held_release` are `pub(crate)`.
- **State.** A user of the public `Session` API (today only tests) loads a record a node
  with the inbox on wrote while it held a body. Before this change, frames were received
  and the body was rewritten. Now every `on_frame` returns `Err(M03)`, and that API cannot
  mark or read the body. This fails closed: no body is lost, but the session is wedged for
  that caller. No production crate uses `Session::load`; only tests do.
- **Fix (optional).** Refuse such a record in the public `load` (fail closed, `Err`), or
  document it on `Session::load` and `Session::on_frame`.

## Checked and fine (no finding)

- O6-R2-1 is fixed on its named path. `o6r2_1_send_error_keeps_discard_owed` and
  `o6r2_1_refused_long_send_keeps_discard_owed` pass, and the marked twin shows nothing.
- O6-R2-2 is fixed: `o6r2_2_poisoned_replacing_clears_removed_rows` passes.
- Nothing is shown before the removing commit returned, on any path.
- No `InboxDiscarded` for a marked body. Every count uses `holds_unmarked`.
- R9: no panic, no partial output, nothing delivered on `Err`.
- No counter, entry or key reuse. The session guard consumes nothing, and the entry of the
  refused frame stays held: `inb_r3_session_refuses_staging_over_unmarked_body` receives Y
  after the mark.

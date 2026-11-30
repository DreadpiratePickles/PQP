# O6L review: node-level owed-discard list (R7-C11 O-6, residuals O6-R3-1, O6-R3-2)

Deep-tier review, read-only. I ran no cargo command. Patch: `scratchpad/o6l.patch` against 3eb4457. It is
byte-identical to `git diff -- crates/cairn-core/src` in `scratchpad/wt-red`. Line numbers are those of
the patched files in wt-red. The gate results come from the implementer's report and I did not re-run
them. This review makes no security claim.

## Verdict: PASS WITH FINDINGS (3 nits, 1 test-gap nit, 1 informational; no minor or major)

## Checks

### Exactly once per discarded body, never before its commit returned
- **Push.** The list gets one push, at rows.rs:481 (`owe_discard(peer)`). It runs only after
  `supersede` returned Ok (rows.rs:470-476, where `?` at :476 returns first), and only when the
  removed row held an unmarked body, which is noted before the call (:465).
- **Removal.** `show_owed_discards` (inbox.rs:66-78) removes each entry in the same `retain` step
  that pushes its status. The core is single-threaded, so no entry can be output twice.
- **Where the list is drained.** Each drain site is an Ok path that returns its outputs:
  - `show_promotion` (carrier.rs:289), reached from `accepted` (:245), `send` (:410, after every
    error return), `poll_row` (:447, :472) and `report_halt` (:529);
  - `install` (rows.rs:290, after `establish_full_as` returned Ok; there is no `Err` return after
    :287);
  - `delete_session` (rows.rs:358, after the `?` at :354);
  - `tick` (carrier.rs:439).
- **Callers.** Every internal caller passes these outputs through:
  - wiring `save` (wiring.rs:759-767) keeps every output except the hello, which goes to `wiring.hello`;
  - `delete_from_phone` (wiring.rs:497-498);
  - `on_pairing_link` (wiring.rs:453);
  - `mirror_on_link` (wiring.rs:406-424) only adds outputs.
- **Double counting.** `install` adds `replacing_discards` (rows.rs:244-251) for the bodies of rows
  still listed, and the list holds only bodies of rows already removed. The two sets are disjoint.
- **Statuses.** Each status is pushed through `inbox::push_status`, which calls `rows::push_shown`:
  `scrub_stack`, then `push_built`, which is `#[inline(never)]` (inbox.rs:43-45, rows.rs:63-71).
  This is the same wipe-then-build helper as before, so HSR-1 holds.

### Never dropped
- **`clear_row`.** rows.rs:367-372 no longer touches owed state.
- **Poison paths.** None of them touches the list:
  - poisoned supersede (rows.rs:473-476);
  - poisoned deletion (:351-354, the case pinned by `o6l_owing_row_removed_on_poisoned_store_still_shows`);
  - poisoned Replacing install (:272-277).
- **Stopped store.** `tick` drains unconditionally at its end (carrier.rs:439) and needs no store.
- **Supersede or deletion of the owing row.** The entry is tied to no row:
  - a Beside or Replacing install of the peer drains it (rows.rs:290);
  - a deletion drains it (:358);
  - any later tick drains it.
- **Reboot.** This is still residual O6-R3-3, which is accepted. The list is RAM and starts empty
  (node.rs:383).
- **No reset path.** No other path resets rows: `Row::default()` is used only at node.rs:381,
  rows.rs:315 and rows.rs:369.

### Capacity refusal `Reject(P12)` before promote's store call (rows.rs:466-469)
- **Bound argument: correct, and stronger than the report states.** While the store is live, an entry
  for peer Q exists only while Q still holds a table row:
  - Q's rows can disappear only through `delete_session` Ok, which drains Q, or through a poisoned
    store, which then refuses every later commit, so nothing more is pushed;
  - Q can gain a second row only through an install, and an Ok install drains Q (rows.rs:290), so Q
    holds at most one entry;
  - at the check, the promoting peer P holds two table rows and no entry, so the list holds at most
    `MAX_SESSIONS - 2` entries;
  - every `tick` also empties the list.

  The refusal therefore cannot be reached.
- **Wedge: none.** Suppose the refusal were reached:
  - the session stays Paired in RAM and Pending in the table, and `finish_promotion` is retried by
    the next `on_carrier`, `send` or `poll_row`;
  - the trailing drain of the next tick (carrier.rs:439) empties the list, so the promotion goes
    through at the next attempt;
  - the worst case is one tick of delay, never "never Paired".
- **R9 and existing behaviour.** The refusal returns before any store call, with nothing changed and
  only reads before it. The callers treat it like any promotion failure, and the paths are not new:
  - on carrier, the frame's body was already committed and output before the promotion step;
    `accepted` withholds the reply and shows `StoreError` (carrier.rs:241-243);
  - `send` returns Err with no outputs (:383);
  - `poll_row` skips (:469).
- **P12 as the failure id: acceptable.** `promote` already uses P12 for its unreachable index
  conversions (rows.rs:461-462). It is a pairing row used outside pairing, but the refusal is
  unreachable. See O6L-3.

### Vec growth
- The list is created with `Vec::with_capacity(MAX_SESSIONS)` (node.rs:383). The only push is at
  rows.rs:481, in the same call as the guard at :467, with no push in between.
- `len` therefore stays at most `MAX_SESSIONS`, which is at most the capacity, and `push` never
  reallocates. `retain` neither reallocates nor shrinks.
- `owe_discard` itself does not check the bound. See O6L-3.

## Rulings on the implementer's "Unsure" items

- **(a) Fresh and Beside installs drain an owed entry for their peer: correct, and required.**
  - Without the Beside drain, repeated Beside-and-promote cycles between ticks could pile up entries
    for one peer, and the bound argument fails.
  - It keeps "before Paired": the drained status comes before the new row's Pending or Paired
    (rows.rs:290 then :296), and before any later Paired of the owing row.
  - It also replaces the round-3 behaviour in which `forget_owed_results` dropped the owing row's
    Paired while the flag waited.
  - The Fresh drain needs an entry whose peer holds no table row, which happens only after poison,
    when installs fail. It is dead in practice and harmless.
  - The new test 1 (`o6l_owing_row_superseded_again_still_shows`) is in fact satisfied by this Beside
    drain.
- **(b) Ordering on tick: accepted.**
  - An entry for a peer that holds a row is drained in that row's `poll_row` → `show_promotion`
    (carrier.rs:446-447 → :289), before Paired (:293-294).
  - Only entries for peers that hold no row come after the poll outputs.
  - Draft §8.6.3 item 6 orders the tick's removals before other tick work, and a status is not
    session tick work.
- **(c) P12: accepted.** Nit O6L-3.
- **(d) Not part of this unit.** The modified `conformance/tests/m2_heap_scan.rs` (qa's T1 appendix)
  and the untracked `conformance/tests/inb_attack.rs`, `cairn-accept/tests/*.rs` are not in the patch.
  Commit this unit with explicit files only: the four `src` files plus
  `crates/cairn-core/tests/inb_discard_owed_list.rs`.
- **(e) Process only.** The hook blocked the first gate runs and the implementer re-ran them without
  redirects. This has no bearing on the code. The gate numbers are the implementer's own, and the
  pre-merge gate must re-establish them.

## Findings

### O6L-1 (nit) The docs claim "the next call that outputs for its peer"
- **Where.**
  - node.rs:301-305;
  - rows.rs:288-289 ("the first call that outputs for it");
  - rows.rs:440-443 (`promote` doc);
  - carrier.rs:376-379 (`send` doc).
- **Breaking state.** The O6-R2-1 state, then a `send` that fails after its promotion, so P owes a
  discard and B is Paired. A frame from P is then accepted by B through `on_carrier`:
  - there is no `PromoteToPaired` notice, so `show_promotion` does not run (carrier.rs:234-246);
  - the call outputs Deliver or Received for P without the owed discard;
  - the next tick shows the discard.

  The tick bound holds and nothing is lost. Only the wording is wrong. Round 3 behaved the same way.
- **Fix.** Reword the docs to: "by the next call that shows a promotion, installs or deletes for the
  peer, and at the latest by the next `tick`".
- **Proving test (optional).** The O6-R2-1 state, then the failed send, then one frame from P:
  assert no `InboxDiscarded` in that call, and exactly one at the next tick.

### O6L-2 (nit) The deletion and install docs, and the wording of ruling call 2, are no longer literal
- **Where.** rows.rs:329-332 (`delete_session`: "...when the deleted row held a body..., and nothing
  otherwise") and rows.rs:160-173 (`install_session`, which does not mention `InboxDiscarded`).
  Ruling call 2 in decisions.md also says "if and only if the deleted row held an unmarked body".
- **Breaking state.** `o6l_owing_row_deleted_shows_once`: the deleted row holds no body, yet the
  deletion's outputs hold one `InboxDiscarded`, the owed one. A Fresh, Beside or Replacing install
  can output `InboxDiscarded` too. Round 3 already did this for deletion and Replacing.
- **Fix.** Add "plus every `InboxDiscarded` still owed to the peer by an earlier returned commit" to
  both docs. Add a one-line note to the O-6 call 2 entry or the residuals entry in decisions.md
  (maintainer, reversible).
- **Proving test.** The existing `o6l_owing_row_deleted_shows_once` already pins the behaviour.

### O6L-3 (nit) The capacity refusal is undocumented at the public calls and unguarded at the push
- **Where.**
  - The refusal is at rows.rs:466-469.
  - It surfaces as `Err(Reject(P12))` from `send` (carrier.rs:383), which is not in `send`'s
    `# Errors` (carrier.rs:365-379).
  - It surfaces as `StoreError` on carrier (carrier.rs:241-243), which mislabels a capacity
    refusal.
  - `owe_discard` (inbox.rs:59-61) relies on its callers to have checked the room.
- **Breaking state.** None reachable (see the bound argument). A future caller of `owe_discard`
  that skips the check would grow the Vec past its stated bound.
- **Fix.**
  - Add `debug_assert!(self.owed_discards.len() < MAX_SESSIONS)` in `owe_discard`, or make it
    return `bool` and refuse.
  - Add one clause to `send`'s `# Errors`: "P-12 when an owed discard could not be recorded
    (unreachable while the bound holds)".
- **Proving test.** A crate-internal unit in node/rows.rs tests:
  - fill `owed_discards` to `MAX_SESSIONS` with a peer, then try a promotion that removes an
    unmarked body;
  - assert `Reject(P12)`, an unchanged medium mutation count, and both rows still listed;
  - run `tick`, then assert that the next attempt promotes (no wedge).

### O6L-4 (nit, test gap) Two paths are pinned by reading only
- **Not covered.**
  - The poisoned Replacing install of the owing peer (rows.rs:272-277). It is reachable only when
    the owing node later pairs as I with the same peer.
  - The capacity refusal itself.

  Test 1 exercises the Beside drain (rows.rs:290), not an entry surviving `clear_row` in `promote`.
  That case cannot happen under the bound.
- **Fix.** Add the unit in O6L-3, plus a twin of `o6l_owing_row_removed_on_poisoned_store_still_shows`
  that uses a poisoned Replacing install, with the owing node set to `Role::I`.
- **Not blocking.** Both paths are trivially correct by reading: neither touches the list.

### I-1 (informational) A fingerprint stays in the Vec's spare capacity after `retain`
- Removed entries stay in the Vec's buffer beyond `len` until they are overwritten or the node is
  dropped (inbox.rs:71).
- A fingerprint is a public identifier, not a secret (R10 does not apply), and the heap scans do not
  look for it. It is RAM metadata about a peer that may have been deleted, so it is recorded only.

## Summary
The patch carries out the node-level list that the round-3 review proposed.
- It closes O6-R3-1: the list survives every removal, and installs or deletions of the peer drain it.
- It closes O6-R3-2: the list survives every poison path, and a tick drains it without the store.
- Every status is pushed once, after its commit returned, over wiped stack.
- The fail-closed capacity refusal cannot be reached and cannot wedge a session.
- Nothing must change before merge. O6L-1 to O6L-3 are doc and assertion nits, and O6L-4 adds two
  optional regression tests.

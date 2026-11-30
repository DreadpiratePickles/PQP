# Review: R7-C11 O-6 change (uncommitted, branch pqp/inbox-build)

Scope: `git diff -- crates/` (rows.rs, wiring.rs, node.rs, README.md) against the ruling
"R7-C11 O-6, a deletion with an unmarked body is shown, never refused" in
`stages/00_design/output/decisions.md` (line 962 on) and its three maintainer's calls.
Read-only review; no cargo run. No security claim.

## Verdict: PASS WITH FINDINGS (two majors on silent-discard paths the diff does not cover)

What holds:

- `delete_session` (rows.rs:318-338): the row checked (`index`, rows.rs:320-324) is the row
  deleted (`s`, rows.rs:325-326). Status pushed only after `result.map_err(..)?` (rows.rs:332),
  so nothing on a refused or poisoned commit (call 3). The poisoned-store `clear_row` branch
  (rows.rs:329-331) is unchanged. Peer is the caller's `peer`, which `row_of`/`pending_row_of`
  matched against the table entry. Exactly one status per call.
- Two-row peer, delete: `pending_row_of` (rows.rs:372-380) picks the Pending row; the
  established row's body stays held (not discarded, so correctly no status); the second call
  finds one row, `index = first`, and checks it. If neither row runs as Pending (e.g. a halted
  Pending row), `index = first` and that same row is checked. No body is discarded without a
  status by either deletion call.
- `install_scrubbed`, single-row Replacing: `allowed` requires `listed.contains(old)`
  (rows.rs:218), and `listed = rows_of(peer)`, so the old row's table entry is `peer`. Status
  pushed only after `establish_full_as` returned Ok (rows.rs:247-262, 270-276); error paths
  return Err with no outputs. The wiring `save` (wiring.rs:758-768) passes the status through
  once.
- R9: no indexing, no unwrap, `usize::from(u8)` into `session()` which uses `get`; no partial
  output on error; nothing delivered.
- HSR-1: the new `Vec::new()` + `push(shown(peer, show))` is not weaker than
  `alloc::vec![shown(peer, show)]`: in both, the new row's `Output` is built in
  `install_scrubbed`'s frame after `establish_full_as`, so its exposure is unchanged
  (see O6-R-4). The InboxDiscarded status itself goes through `push_shown`
  (scrub_stack + `#[inline(never)]` builder, rows.rs:63-71), as call 2 requires.
- Other callers (item 4): the only `crates/*/src` caller of `Node::delete_session` is
  `delete_from_phone` (wiring.rs:497). `cairn-sim/src/phone.rs:219` builds a controller
  message, and `Node::holder_delete` (node.rs:605) is the store's call, both untouched.
  Test callers use `.unwrap()`, `.expect()`, `let _ =` or compare with `Err(..)`, all
  compatible with `Result<Vec<Output>, CoreError>`. With the inbox off, `holds_unmarked` is
  always false, so no existing wiring test's empty-output expectation changes.

## Findings

### O6-R-1 (major) Replacing checks only `old`, but the commit removes every row of the peer
- Where: rows.rs:241-245 (check on `old` only) vs rows.rs:263-268 and
  cairn-store/src/commit.rs:584-593 (every row of the fingerprint removed);
  `old` chosen as `row_of(peer)` = lowest index (wiring.rs:738-740, 757).
- Breaking state: node holds two rows for P, A (Paired, lower or higher index) and B
  (Pending, from an R-side Beside replacement). The phone then sets role I
  (`set_pairing_role` is public, wiring.rs:317) and runs a replacing pairing with P:
  `CreateAs::Replacing(row_of(P))`. If `row_of` is B (B took a lower free index, e.g. after a
  filler peer at index 0 was deleted) and A holds the unmarked body, the body is discarded
  with no status: the silent discard the ruling rejects. Also reachable the other way round
  when a Pending B holds a body after a failed `supersede` and A is the lower index. If both
  rows hold an unmarked body, one status covers two bodies, against call 1 ("exactly one body
  discarded").
- Fix: before `establish_full_as`, count over `listed` when `how` is Replacing:
  `listed.iter().filter(|i| self.session(**i).is_some_and(Session::holds_unmarked)).count()`
  and push one `InboxDiscarded` per discarded body after the commit returned.
- Test: wiring test. Fill index 0 with a filler peer; pair P as R (P at 1); P sends one body,
  not kept; delete the filler; run a replacing pairing with P as R (Pending B at 0, Beside);
  set role I and run a replacing pairing with P. Expect exactly one `InboxDiscarded` for P in
  that ceremony's outputs, and a reboot releases nothing for P.

### O6-R-2 (major) R-side replacement: promotion's `supersede` discards the old row's unmarked body silently
- Where: rows.rs:414-433 (`promote` -> `store.supersede(keep, drop, ..)` then
  `clear_row(other)`), called from carrier.rs:241/263 (`finish_promotion`). The diff does
  not touch it.
- Breaking state: R holds A (Paired) for P with an unmarked body (H-05: A refuses frames).
  A replacing pairing as R makes B Pending beside A (`CreateAs::Beside`, wiring.rs:743-754;
  `replacing_discard` is false for Beside, rows.rs:246). The new I's first frame matches B's
  tags, not A's, so it is tried on B (carrier.rs:82-113), promotes B, and `supersede` removes A
  with its body. No `InboxDiscarded`. The ruling's context names "deleted or replaced by a
  pairing"; on R the replacement takes effect here. The only replacing test
  (`o6_replacing_pairing_shows_discarded`) runs the holder as I (wiring_support/mod.rs:245),
  so this path is untested.
- Fix: in `promote`, note `self.session(other).is_some_and(Session::holds_unmarked)` before
  `supersede`; on Ok push `InboxDiscarded` for `peer` (return it from `promote` /
  `finish_promotion` into `accepted`'s `outputs`, via `inbox::push_status`). Nothing on Err.
  If the maintainer reads the ruling as covering only the install commit, record that reading
  and this residual in decisions.md instead; the ruling's rejection of silent discard argues
  for the fix.
- Test: wiring test. Pair (holder R, sender I), sender sends one body, not kept; replacing
  pairing with the holder as R again (Beside); the new I's hello/first frame reaches the
  holder. Expect exactly one `InboxDiscarded` for P in that `on_carrier`'s outputs after the
  promotion commit, and a reboot releases nothing for P.

### O6-R-3 (minor) A row that did not load is deleted with no status even if its record holds a body
- Where: rows.rs:321-324 ("a row that did not load holds nothing"); README "with no bound
  for a session that does not load".
- Breaking state: a row lost at this boot whose hot record carries a held body (tag 0x83);
  deletion destroys it and shows nothing. The node cannot tell without parsing the record,
  and a false status is worse, so no code fix is asked.
- Fix: record it as a residual beside call 3 in decisions.md and in the README costs
  sentence ("a row that did not load shows nothing").
- Test: none required; documentation.

### O6-R-4 (nit) The new row's status is still built outside `push_shown`
- Where: rows.rs:276 `outputs.push(shown(peer, show))` after `establish_full_as`.
- State: unchanged from before the diff (the former `vec![shown(..)]` had the same frame).
  Its `Output` temporary can share a stack slot with the moved-from `made`
  (`Result<Session, _>`), whose bytes include session state; the padding of the status could
  carry them. Not introduced here.
- Fix: `push_shown(&mut outputs, Some(peer), show)` for uniformity with every inbox status.
- Test: the existing HSR-1/M7R-4 scan, extended to the replacing install's outputs.

### O6-R-5 (nit) Stale oracle comment
- Where: conformance/tests/inb/config.rs:184-186 says "`Node::delete_session` returns no
  outputs (progress.md finding F2)"; stages/02_build/loop/inb/progress.md:150 (F1) says
  "Blocked: needs a human". Both are now answered by O-6.
- Fix: the owner (the oracle file may be protected) or the maintainer updates the comment;
  mark F1 answered in progress.md with a pointer to the O-6 ruling.
- Test: none.

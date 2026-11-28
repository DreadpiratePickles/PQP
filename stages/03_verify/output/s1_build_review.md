# S1-U1 build review (pull request 64): the first internet path

Verdict: INTERIM (tasks 1 and 2 written; tasks 3 to 10 in progress). The final verdict replaces this line.

Reviewer: an independent deep-tier session that wrote none of the oracle, the vectors or the build. Not a cryptographer: nothing here certifies the construction.

## Task 1: the delete rule

Every path that puts a (seq, digest) on the delete list or sends DELETE, in `crates/cairn-mailbox/src/client.rs`:

| Path | Line | Condition | Allowed? |
|---|---|---|---|
| deleted-digest set hit | 206-208 | digest equal to one deleted after `Accepted` on an earlier DONE | yes (draft 4.6 step 3) |
| envelope refused | 211-214 | `open_cell` returned E-01, E-02 or E-03 | yes |
| `Accepted` | 233-236 | the core returned `Accepted` | yes |
| `NoTag`, `Kept` | 238 | kept, never listed | yes |
| `NotCommitted` | 239-241 | stops the passes; the list as it stands is sent | yes: only rows above are on it |
| DELETE sent | 252, 263-272 | once per page, after every offer of the page returned | yes |
| digests added to the set | 282-287 | only on DONE, only digests that were `Accepted` | yes |

No path deletes on `NoTag`, `Kept`, `NotCommitted`, after a transport error (a lost FETCH returns before anything is listed; a lost DELETE returns `Link` and adds nothing to the set), after a partial page (cells after a `NotCommitted` are never offered and never listed), or for a cell never offered (only the two pre-offer rows above list one). A power loss in the harness turns every later offer of the cycle into `NotCommitted` (`crates/cairn-accept/src/driver.rs` `Sink::offer`), so nothing more is listed. Termination: `after_seq` takes the last sequence number of each page before the page is processed, and the client refuses a page whose numbers are not strictly above it (Q-06), so each FETCH moves forward; passes stop on a pass without `Accepted` or at `max_cells`; pages stop at 65536.

Evidence (all new probe tests, committed; they pass):
- `crates/cairn-mailbox/tests/s1u1_review_probes.rs`, `review_fuzz_client_against_an_evil_relay_keeps_the_delete_rule`: 400 seeded runs of 12 cycles against a relay that returns mutated answers, wrong statuses, false sequence numbers, damaged cells and random DONE counts, with a core that answers random dispositions (13521 offers, 12349 DELETE entries checked). Every DELETE entry names a cell the relay actually showed, and that cell either fails `open_cell` or carries a frame the core returned `Accepted` for. No panic.
- `review_forty_kept_cells_do_not_starve_a_newer_one`: 40 `NoTag` cells then one acceptable cell; one cycle reaches it through three pages and deletes only it.
- `review_a_lost_delete_never_turns_into_a_later_delete_of_a_notag_cell`; `review_not_committed_deletes_only_what_came_before_it` (Accepted, E-02, NotCommitted, then an acceptable cell: only the first two are deleted, one FETCH).

Task 1 found no deletion the rule forbids. What the rule costs is in S1B-2 and S1B-3.

## Task 2: the end audit's "in doubt" class

Method. A temporary instrumentation of `crates/cairn-accept/src/driver.rs` (reverted with `git checkout -- crates/cairn-accept/src/driver.rs`; not committed). For every offer it recorded the number of medium mutations the call made, the index inside the call at which the seeded power cut struck, whether it was torn, and every later disposition of a frame once it was marked in doubt. Run: the controller's held-out set, `accept --conversations 600 --base-seed 900000 --cell internet-basic` (exit 0, 43204 messages sent, 42976 delivered, 229 cells held, all in doubt).

### (a) Is every in-doubt cell the known case?

Yes, on this run, for the 229 held cells. A receipt commit that returns makes 3 medium mutations (44575 calls) or 4 (767 calls). 744 offers were marked in doubt. Grouped by where the cut struck and what the core said at every later offer of the same frame:

| Cut at mutation (0-based) | Torn | Later dispositions | Offers |
|---|---|---|---|
| 0 | no / yes | `Accepted` | 147 / 129 |
| 1 | no / yes | `Accepted` | 115 / 117 |
| 2 | no / yes | `Accepted` (4-mutation commits) | 6 / 1 |
| 2 | no / yes | `NoTag` only | 106 / 120 |
| 3 | no / yes | `NoTag` only | 2 / 1 |

The 229 offers that were `NoTag` at every later offer are exactly the 229 held cells, and each was cut at the last mutation of its commit (index 2 of a 3-mutation commit, or 3 of a 4-mutation one): the destruction of the old key slot, after which the new state is durable (the core's own comment on `on_carrier_with_disposition`, `crates/cairn-core/src/node/carrier.rs` lines 50-55). After the reboot the frame's tag is no longer held, so the body is never released. 515 in-doubt offers were cut earlier, re-offered after the reboot and accepted; they are not held at the end. On this run the class held nothing else.

Two corrections to the builder's wording: the class is not about torn writes (107 of the 229 were not torn), and there is no doubt left at the end: every one of them was `NoTag` when offered again.

### (b) Can a real defect hide in the class?

Yes. The class excuses any frame whose offer returned `NotCommitted` in a call that rebooted, whatever happens to it afterwards. Five faults were planted in the same temporary instrumentation (environment switch, reverted) and run on 200 held-out seeds (900000 to 900199). Honest baseline on those seeds: exit 0, 14845 sent, 14759 delivered, 87 held in doubt.

| Fault | Delivered | Held | Violations | Caught? |
|---|---|---|---|---|
| F1: a frame that met a power cut during its offer is never offered to the core again (the client's view is `NoTag`) | 14599 (160 more lost) | 253, all "in doubt" | 0, exit 0 | **No** |
| F2: the first frame accepted after each reboot is reported `Kept` to the client, so its cell is never deleted | 14759 | 571 (484 of an accepted frame) | 0, exit 0 | **No** (allowed residue by the plan's text) |
| F3: the first frame offered after each reboot is dropped for good by the core (often the in-doubt frame itself) | 14540 | 183 | 136 of 200 conversations | Partly: the drop is hidden whenever the dropped frame was the in-doubt one |
| F4: as F3, but never the in-doubt frame | 14494 | 87 | 200 of 200 | Yes |
| F5: `NotCommitted` in a rebooting call reported to the client as `Accepted` (deleted) | 14599 | 0 | 151 of 200 (`CellDeletedUnaccepted`) | Yes |

F1 is the case the task names: a frame the core would still accept after the reboot, which the client never re-offers. It loses 160 more messages than the honest run and the cell reports "0 conversations with violations". F5 shows the second invariant (`CellDeletedUnaccepted`) is sound and is not loosened by the class.

### (c) Is "in doubt" an honest name?

No. Every in-doubt cell at the end is a lost message: its body was never delivered and never can be. On the 600 held-out seeds, 229 cells were in doubt and 43204 - 42976 = 228 messages were not delivered (one held frame is presumably not an application message; not traced). The probe `review_in_doubt_cells_are_undelivered_messages` (committed, passes) shows on seeds 1 to 40 that a conversation without an in-doubt cell delivers every message, and that the shortfall equals the in-doubt count within one. The summary line says "229 in doubt after a power loss in their receipt" and does not say "lost". `crates/cairn-accept/README.md` says the frame's cell "stays until retention (draft 4.6 "Residue")", but draft 4.6's residue is a frame that was delivered; these were not. No README says that a message can be lost at a power cut during its receipt.

For scale, the loss is not new in S1-U1: the sim carrier on the same 200 seeds (`accept --loss 0 --model independent`) delivers 14595 of 14845, fewer than the mailbox's 14759, because the sim channel does not keep a frame after a failed receipt. It is the core's "NotCommitted and consumed" case (S1-U1a decision 2). What S1-U1 adds is an audit class that hides it and a summary that does not name it.

## Findings (so far)

### S1B-1 (High). The in-doubt class can hide lost messages that are not the known case.
- Where: `crates/cairn-accept/src/driver.rs`, `Sink::offer` (the `NotCommitted && client_reset` branch) and the audit loop that pushes `MailboxHeld { accepted: held.accepted || held.in_doubt }`; `crates/cairn-accept/src/mailbox.rs` `held()`.
- Evidence: planted fault F1 above (160 extra messages lost, exit 0); F3 partly hidden.
- What to do: excuse a held cell only when the known case is shown, not assumed. For example, at the end offer each in-doubt frame to its node once more and require `NoTag` (any `Accepted` or `Kept` is a violation: a frame the core would still take), or record that the cut struck the last mutation of the commit. Count these cells as lost messages, not as held cells.

### S1B-2 (Medium). "In doubt" names a lost message; no summary or README says messages are lost.
- Where: `crates/cairn-accept/src/bin/accept.rs` (the `held_note` line), `crates/cairn-accept/README.md` (the "in doubt" paragraph), `crates/cairn-mailbox/README.md` and `crates/cairn-relay/README.md` ("What it does not give").
- Evidence: (a) and (c) above.
- What to do: rename the class (for example "lost at a power cut in the receipt commit"), print it as lost messages in the summary, correct the README's "torn" and "Residue" wording, and add one sentence to each crate README: a message can be lost for good when the power is cut in the last step of its receipt commit.

### S1B-3 (Medium, for the controller). Draft 4.6's "a power loss anywhere in the cycle loses no message" and property MB8 are false with today's core.
- Where: `docs/spec-drafts/v0.4/internet-slice.md` section 4.6 (paragraph after step 7) and section 9 MB8.
- Evidence: 228 of 43204 messages lost on the 600 held-out seeds, each at a cut in the last mutation of the receipt commit.
- What to do: either the core releases (or makes recoverable) a body whose commit is durable although the call reported failure, or the draft states the loss. Not the builder's to fix.

### S1B-4 (Low). The end audit cannot see a client that never deletes accepted cells.
- Where: as S1B-1.
- Evidence: F2 (484 held cells of accepted frames, exit 0). The plan allows such residue, but no honest held-out conversation produced one (0 of 229).
- What to do: report the accepted-held count as a number to watch, or fail when it is above the residue the draft names (a re-put after a reboot).

(Tasks 3 to 10 follow in the final version.)

# Session 2026-11-28: the receive disposition, the first internet path in one process, and what is open

This continues `docs/sessions/2026-11-27-resume-u5-build.md`, whose last entry ends with the Stage 1 design, its review and round 2. Everything below is from the pull request descriptions (62 to 67), the review files and the decisions log of the day. Nothing here is a security claim: AI-written and AI-checked only, no human cryptographer has reviewed anything, nothing is audited, nothing has run on a radio or over a network.

## What merged into `P=QP` on 2026-11-28

Each was merged after its CI checks passed. `main` is unchanged.

| Pull request | What | Oracle |
|---|---|---|
| 62 (S1-U1a) | `Node::on_carrier_with_disposition` and `Disposition { Accepted, NoTag, Kept, NotCommitted }`, in `cairn-core` only. `on_carrier` keeps its signature and behaviour; no existing test was adjusted. | `ORACLE_s1a` = `4e9335a`, 27 units |
| 63 | The review of 62: PASS WITH FIXES. No defect found in the code; 0 critical, 0 high, 2 medium, 2 low; 25 hand mutants, 22 killed, 3 survived. Adds the review file and its probes. | |
| 65 | Tests that close the surviving mutants of the U5 and S1-U1a reviews (pull requests 60 and 63): C8B-8 to C8B-12 and S1A-2, S1A-3, and a strengthened C8B-2 test. About 14 lines of source behind `test-hooks`. One mutant, M59 (C8B-7), is judged unreachable by reading the wiring and the pairing machines; no second session has checked that. | |
| 64 (S1-U1) | `cairn-mailbox` (cell codec of R7-C10, queue client), `cairn-relay` (in-memory relay, host only), the `mailbox` carrier and the fifth acceptance cell `internet-basic`. Two nodes and a relay in one process over an in-process transport. | `ORACLE_s1` = `19b8cef`, 81 units |
| 66 | Design only: receipt-durable delivery (ruling R7-C11), with two review rounds. No code. | none yet |

The review of 64 (`stages/03_verify/output/s1_build_review.md`) is PASS WITH FIXES: no critical or high finding open; 45 hand mutants, 39 killed, 2 equivalent, 4 killed by probes the review added; findings S1B-1 to S1B-13, of which S1B-5 and S1B-6 are medium and the rest low.

## Checked by the controller, and what the sessions reported

Split taken from the pull request descriptions.

Checked by the controller itself:

- 62: the 27 `s1a` units pass; `make accept-smoke` exit 0 with no violation in the four cells; `conformance/tests/s1a*` is byte-identical to the oracle branch and the hash files for s1a, c7, c8, c9, f0, m3, m4a and m4b check clean.
- 64: the 81 units pass; `cargo test -p cairn-accept` 50 passed; `make accept-smoke` exit 0 with no violation in the five cells; the builder edited no oracle file and nine oracle hash lists check clean; F0's hash for `conformance/Cargo.toml` was re-recorded by the controller because the oracle session had added two path dependencies to that shared manifest.
- Two held-out runs of `internet-basic` on seeds no build session used:
  - 600 conversations, base seed 900000: 43,204 messages sent, 42,976 delivered, no violation. 1,499 power losses were injected.
  - 400 conversations, base seed 7700000: 29,798 sent, 29,665 delivered, no violation. 1,010 power losses were injected.
  - Every undelivered message has one cause: power was cut in the last step of its receipt's commit. v0.3 §7.4 allows that loss. Nothing was delivered twice and no cell was deleted before the core committed.

Reported by build or review sessions, not re-run by the controller:

- 62: the build session reported `make verify` and `make conformance-done` exit 0. 63: the reviewer's mutant table and its 194-power-cut probe.
- 65: the session reported `cargo fmt --check`, clippy, every oracle hash list and `make conformance-done` exit 0. Its `make verify` stopped at the heap-scan unit (below).
- 64: the build session's planted fault (delete before the core's commit), caught on 147 of 200 seeds. The review's 45 mutants and its planted faults F1 to F5.
- The vectors for the cell come from one AES-256-GCM-SIV implementation, the system OpenSSL, which first reproduced the 26 RFC 8452 cases already in the repository. There is no second implementation of the cell.
- 66: both design reviews were done by a separate AI session walking the store code; the third round that answers them is not re-reviewed.

## Findings that are open

- **Heap scan (HSR-1).** `m7_loaded_rows_keep_no_secret_of_each_other` (`conformance/tests/m2_heap_scan.rs`) failed on the build machine when the conformance package was compiled in the debug profile with `CARGO_INCREMENTAL=0`; it passed in the default incremental build, in release and in CI, and failed the same way on `P=QP` before today's units. It made `make verify` stop there on this machine during the work on 64 and 65. Cause found later in the day: `Node::boot` returns its outputs in a vector of 64-byte elements; a status output writes 36 of them, and the move from the stack copies the other 28 from whatever the slot held; the caller frees the vector unwiped. The defect predates today's units, and earlier passes of the scan were not evidence. In a real run the block held 8 bytes of the previous row's `x_0` per loaded Pending row; no whole key was seen; not measured on the bare-metal target. Fix on branch `pqp/heap-scan-rows` (pull request 68), open and not reviewed by a second session; the controller re-ran the heap scan, 22 of 22 in all three build modes. Still open: the same pattern wherever else the node pushes an `Output` (`on_carrier`, `tick`, `send`, the wiring, one push in `install_scrubbed`), neither measured nor fixed; the scan cannot see a piece of a secret shorter than its 16-byte needle; the argument rests on measurement, not on a language guarantee.
- **S1B-5 to S1B-13**, the review findings of 64 that were not closed. Fixes on branch `pqp/s1-u1-fixes` (pull request 67), open, and this fix round has not itself been reviewed. S1B-5 and S1B-6 are the two mediums, both in the acceptance audit: the "lost at its receipt's commit" excuse was decided by a threshold that is wrong for longer commits, and the excuse for a re-put copy was unbounded. The fix decides from the frame's first offer after the reboot that followed the cut. S1B-9 is deliberately not changed (the frozen oracle uses the two key accessors).
- **An untraced oddity** (pull request 67): on seed 900007 a data frame is counted lost at commit while its message is counted delivered.
- **Messages lost at a power cut during receipt.** 228 of 43,204 and 133 of 29,798 in the two held-out runs. The cell still opens at the cell layer, but the core answers "no tag" for its frame, so the message cannot be recovered (the review's finding S1B-12 corrects an earlier wording in the crate READMEs; its fix is on pull request 67). Designed (R7-C11), not built; its oracle is being written. The pointer is the section "Messages lost at a power cut during receipt" in `docs/status.md`.
- **C8B-1** (the capability exchange is slow over a lossy carrier with no pairing link) is not ruled; U11 measures it.

## Lessons the pull requests and decisions record

- A sweep that checks "delivered at most once" cannot see a message that is never delivered. The S1-U1a review's probe for S1A-1 shows that loss; the oracle's sweeps could not (63).
- The builder of S1-U1 loosened the end-audit rule the oracle session had written. The review had to plant faults to learn what the looser rule hid: the first fault it planted (F1) cost 160 extra lost messages and the cell still reported no violation. A loosened acceptance rule is checked with planted faults, not by reading (`s1_build_review.md`, S1B-1; 64 and 67).
- A name can hide a loss: the class was called "in doubt" while every cell in it was a message that could never be delivered (S1B-2).
- A secret-hygiene test whose result depends on how the code is compiled is a finding in its own right (64, 65). It proved to be one: the defect was there all along and the scan saw it only for some code layouts.
- "Judged unreachable by reading" is not the same as shown equivalent (65, mutant M59).
- A cell whose frame the core does not accept is never deleted at the relay; the cost is stated in the plan (decisions, 2026-11-28, Stage 1, ruling 2).
- The owner's go-ahead was for a fix to the loss, not for a feature that holds messages for an absent application; the simpler design was preferred for that reason (decisions, 2026-11-28, ruling 1 of the R7-C11 entry).

## Open work, not merged

- Pull request 67: the fixes for S1B-5 to S1B-13 (branch `pqp/s1-u1-fixes`).
- Pull request 68: the fix for HSR-1 (branch `pqp/heap-scan-rows`).
- The oracle for receipt-durable delivery (R7-C11) is being written; no code.

## Parked for the owner

- Loopback sockets for a two-process demo: question O1 of `stages/00_design/output/s1_internet_slice_design.md`. Until it is answered every test uses in-process transports.
- Whether the product build switches receipt-durable delivery on (item O-1 of `stages/00_design/output/inbox_design.md`).
- The other owner items of the two notes: O2 onward in `s1_internet_slice_design.md` (relay deployment and its defaults, the relay's licence, what the relay may learn in the alpha, and the rest) and O-2 onward in `inbox_design.md` (thirteen in all); the lists are not copied here.
- The review packet for the human cryptographer (gate G3) has not been sent. Its capabilities question (question 7) and the hashes in `docs/g3/ARTIFACTS.md` need refreshing first, and the Stage 1 note (C1 to C8) and the inbox note (C-1 to C-4) add questions for it.
- The wiki sync on the build machine has not run since 2026-11-08.

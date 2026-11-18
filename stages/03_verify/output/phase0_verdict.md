# Phase 0 exit verdict

## Verdict

**PASS**

On a fresh clone of branch `phase0-foundations` at commit 60b6f60, `make verify` exits 0 (96 s) and `make model` exits 0 (1,014 s) with every query in `model/expected.json` matching and H2 and H2b false. The three negative checks each fail on the intended line. Every plan exit criterion is met or is a recorded deviation that does not affect what was built. The deviations that remain are about who approved the specification freeze and how the second design review's last flaw was closed; both are recorded and listed below for the owner. Three status documents still say "Phase 0 is complete" and need to be brought into line with this verdict.

## Environment

- Clone of `origin` (private repository), branch `phase0-foundations`, HEAD 60b6f60, clean tree. Clone path: `/private/tmp/claude-501/-Users-builder--claude-spares-spare-OSVPW7/abe6a0a8-1669-4146-a65b-860d089e80c4/scratchpad/exit-verify/c/cairn`.
- Run 2026-11-17 (about 01:57 to 02:17 UTC), macOS Darwin 25.5.0.
- rustc and cargo 1.99.1, `riscv32imac-unknown-none-elf` target, cargo-deny 0.21.0, Python 3.11.16, ProVerif 2.05 (opam switch `default`).
- No crate needed to be fetched from the network (existing registry cache, `--locked`).

## Commands run

| Command | Exit | Time | Evidence |
|---|---|---|---|
| `make verify` | 0 | 96 s | last lines: Python "Ran 86 tests ... OK", then `check_spec.py docs/spec` and `check_protected.py protected.sha256`, no error output |
| `make model` | 0 | 1,014 s (about 17 min) | "model: every query matches model/expected.json" |

Model detail: results file differs from the committed one only in the timing column (10 lines, all `x.x s` values differ by 0.1 to 0.2 s; no verdict value changed). Query check: all 16 IDs in `expected.json` (P1, P2a, P2b, P2c, X_P2c_plain, P3, X_reach_pairing, M1, M2, X_M1_lazy, X_reach_messages, H1a, H1b, H2, H2b, X_reach_healing) appear in `model/results.txt` with the expected result. `healing.pv H2 false` and `healing.pv H2b false` are in the file. The rewritten results file was reverted in the clone; nothing was committed.

## Negative checks (each in the clone, each reverted)

| Check | Command | Result |
|---|---|---|
| (a) one byte appended to the frozen spec | `python3.11 scripts/check_protected.py protected.sha256` | exit 1: `protected.sha256:1 changed docs/spec/cairn-wire-v0.3.md has SHA-256 817aff6e..., manifest says 7dabdba8...` |
| (b) airtime reference 61_696 changed to 61_697 | `cargo test --locked -p cairn-airtime` | exit 101: `matches_semtech_reference_values ... FAILED`, panic at `reference.rs:45:5`, left 61696 right 61697 |
| (c) `unsafe fn x() {}` appended to cairn-chunk | `cargo build --locked -p cairn-chunk` | exit 101: `error: declaration of an unsafe function` at `crates/cairn-chunk/src/lib.rs:315:1` |

My first attempt at (b) used a BSD `sed` expression that changed nothing and the test passed; that was my command, not the repository. I redid it with `perl` and confirmed `git diff --stat` showed one changed line before running. After all reverts `git status --short` was empty (0 lines).

## Exit criteria (plan section "Phase 0 exit")

| Criterion | Verdict | Evidence |
|---|---|---|
| `make verify` exits 0 on a fresh clone | Met | above |
| `make model` exits 0, H2 false | Met | above; H2b also false |
| `design_review_2.md` has no open BREAK | Met, with a caveat on the file | `design_review_2.md` itself still says "FAIL", one open BREAK (N1), because it is the first-round review and was not edited. The final statement is in `design_review_2_rereview.md`: N1 closed, "No BREAK is open. One FLAW is open: S1", "FREEZE: NO". S1 (automatic 10-minute deletion) is shown fixed in the spec at `docs/spec/cairn-wire-v0.3.md:425` (no automatic deletion, phone asks the user with a warning, pairing link stays open until paired shown) and in the revision 4 change table at line 1343. No independent reviewer re-checked the S1 fix; `phase0_final_review.md:134,175` says so explicitly. See deviations. |
| `decisions.md` records the freeze with its SHA-256 | Met as to the SHA-256, deviation as to approval | revision 5 SHA-256 `7dabdba8...a5d9` recomputed with `shasum -a 256`: matches. Threat model hash `7faf350b...` also matches. Approval was the controlling session under the owner's blanket pre-approval, not Bobby inspecting the text (recorded in `decisions.md`, "Recorded after the final review" item 3). |
| Every R1 to R12 row in §14 names a test, a lemma or a later phase | Met | all 12 rows present (`spec:1069-1085`), each names a test, a model query or a Phase 1/3 item |
| README states what has not run | Met | README "What has not run": no protocol code, nothing on a radio, nothing audited, model results are bounds not proof, "Do not rely on this for security". Complete for the three required items. |

## Requirement spot checks (five chosen, named items looked up in the clone)

| Req | Named item | Found |
|---|---|---|
| R6 | `any_k_chunks_rebuild`, `fewer_than_k_never_rebuild`, `parity_alone_rebuilds` | yes, `crates/cairn-chunk/tests/roundtrip.rs:55, 75, 107` |
| R8 | airtime reference tests | yes, `matches_semtech_reference_values`, `crates/cairn-airtime/tests/reference.rs:44` (and it fails on a changed value, check b) |
| R9 | `hostile.rs`; queries P3, M2 | `crates/cairn-chunk/tests/hostile.rs` exists; P3 and M2 in `expected.json` and `results.txt` |
| R3 / R4 | queries M1; H1a, H1b, control H2 | all four in `expected.json` and `results.txt` (H2 false as expected) |
| R1 | `scripts/check_spec.py` frame sum on "Frame: message" | yes, `MESSAGE_FRAME_RE` and `_check_frames` in `scripts/check_spec.py:24, 93` |

R7 was restated as a per-carrier rule (roadmap line 36, spec §14); the new wording is consistent between the two.

## Consistency of the documents with this verdict

- `README.md:11`: "Phase 0 is complete and has had a final whole-branch review". Does not mention the exit verification.
- `docs/status.md:20`: "Phase 0 exit verification | Not done: the independent `phase0_verdict.md` does not exist yet." This row is now out of date. Line 13 correctly says the freeze was taken under the pre-approval.
- `docs/roadmap.md:3`: "Phase 0 is complete and has had its final review (see `docs/status.md`)."
- No commit after 69c80d4 (the revision 5 freeze commit) touches `docs/spec/cairn-wire-v0.3.md` (`git log 69c80d4..HEAD -- docs/spec/cairn-wire-v0.3.md` is empty; the file's last commit is 69c80d4).
- Search for claims of "secure", "proven", "audited" across all tracked Markdown found only the disclaimers ("Nothing has been audited") and the working-title/aim wording "quantum-safe messaging core" in the README opening line, which is followed by "Do not rely on this for security". No document claims the system is secure, proven or audited. The README's "quantum-safe" is an aim, not a claim, but the owner may prefer "intended to be".

## Deviations from the plan's wording (not failures)

1. The freeze is at revision 5, not the first v0.3 text; four revisions were made after reviews.
2. The freeze was approved by the controlling session under the owner's blanket pre-approval, not by Bobby inspecting the text; the plan says "Bobby's approval". `decisions.md` records this honestly and the final reviewer recommends explicit approval before merge. Revision 5's wording was also produced by script from the model reviewer's statements and not shown to the design reviewer.
3. The last design-review flaw (S1) was fixed in revision 4 without an independent re-check. The fix is verifiable in the spec text (lines 425, 1343). The final reviewer asks Phase 1 state-machine tests to cover the S1 scenario.
4. `design_review_2.md` was not edited; the closing statement on BREAKs is in `design_review_2_rereview.md`. A reader opening only the first file sees FAIL.
5. R7 restated per carrier; specification §8 (state store) is provisional.
6. Task reviews for Tasks 1, 2a, 4, 5, 6, 7 ran at the standard tier, not deep (recorded in `decisions.md`).

## What this verdict does not cover

- No protocol code exists (no pairing, message layer, healing or state store); nothing has been on a radio; nothing has been audited.
- The model's results are bounds on a symbolic model under perfect cryptography (for example one session in `healing.pv`; see `model/README.md`). I did not re-derive or re-argue the model's modelling choices or the 20-bit SAS comparison, which a symbolic model does not capture.
- I did not redo the content of the design reviews or the final review, or read the specification line by line; I checked their stated verdicts, the hashes, the matrix rows and the existence of named tests.
- Open items recorded elsewhere and not decided by this verdict: the Reticulum profile's 276-byte chunk frame exceeds the 255-byte LoRa limit (simulator cannot run that profile); FrodoKEM-1344 needs `std` while R11 forbids it in the core; the Braid library gate (a no_std incremental ML-KEM implementation passing independent vectors) is open before any Braid code.
- The negative checks cover three representative failures, not every gate line.

## What the owner must still decide

1. Explicitly approve (or reject) specification revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9`, before any merge to `main`.
2. The authentication decision in `decisions.md`: whether to add a static FrodoKEM-1344 key to device certificates (new suite, new revision, new model run).
3. How to resolve the FrodoKEM-1344 / no-`std` conflict and the Reticulum profile inconsistency before Phase 1 pairing code.
4. Merge, public visibility, publishing and releases remain his; nothing was pushed or published by this verification.
5. Controller edits needed: change `docs/status.md:20` to record this verdict, and make `README.md:11` and `docs/roadmap.md:3` say Phase 0 is complete and independently verified (PASS, with the freeze awaiting the owner's explicit approval).

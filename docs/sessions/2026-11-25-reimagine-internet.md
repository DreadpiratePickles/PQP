# Session 2026-11-25: reimagining Cairn for the internet

Owner instruction (chat, 2026-11-25): consider an outside review (pasted), reimagine the project as post-quantum privacy over the internet as well as LoRa, send Sonnet research agents out on current cryptography news, reconsider the design and bring the result to him.

This session is research and a proposal only. No code, no specification edit, nothing merged.

## Log

- Read `docs/RESUME.md`, the status block of the pause of 2026-11-25, `docs/roadmap.md`, `docs/pq-claims.md` and the owner instruction of 2026-11-24 in `decisions.md`.
- Wiki handoff is stale (generated 2026-11-12) and says a weekly review is due.
- Launched six Sonnet research agents (web only, no file writes): (1) standards and cryptanalysis, (2) post-quantum messaging protocols, (3) metadata privacy, (4) internet transports and Rust crates, (5) competitors, funding and law, (6) endpoint and identity threats.
- Agent 1 returned. Most of its findings are search snippets, not read at source; they are leads, not facts.
- Local `main` was 77 commits behind `origin/main` (M3, M4a, M4b and corrections merged this morning by another session). Fast-forwarded and rebased this branch. The current status block is in `2026-11-25-m3-m4b-landing.md`; nothing in this session touches the M7 slice.
- All six agents returned. Most findings are search snippets; the agents said so. They are treated as leads.
- Wrote `research_notes/Internet privacy reimagining/proposal-2026-11-25.md`: scope change (one session over any carrier; post-quantum metadata privacy in three tiers), consequences of the 2026 news for the suite, refusals for version 1, building blocks against the licence gate, order of work, six decisions for the owner.

## Leads to check (one hour each, not done)

- `x-wing` crate implements draft 06 (agent's reading of crates.io); the specification pins draft 11. Compare combiner and vectors.
- RustCrypto `frodo-kem` 0.1.0 as a replacement for the vendored patched crate: `no_std`, `unsafe`, licence.
- Bernstein's post of 2026-06-30 on ephemeral FrodoKEM.
- libcrux repository provenance and 0.0.12.

## Parked for the owner

- The six decisions in section 9 of the proposal.
- Reminder (once per session): the review packet was due to go to the cryptographer today, 2026-11-25. G3 has a long lead time.
- The wiki handoff says a weekly review is due (handoff generated 2026-11-12, stale).

## State

done-unverified: a proposal document. No code, no specification change, no claim changed. Branch `docs/reimagine-internet-2026-11-25`, pushed, not merged.

## Later the same session: branch P=QP and its plan

- Owner instruction (chat): branch off `main` as `P=QP`; follow the outside assessment (Kimi) he pasted "to the t"; come back with an implementation plan.
- Created `P=QP` from `origin/main` at `8662305`; fast-forwarded the proposal branch into it.
- Saved the assessment verbatim: `research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`.
- Re-read findings F0 to F4 and F6 against the code on `main` and `m7/node-ratchet`: all confirmed by reading; no failing test written yet.
- Wrote `docs/superpowers/plans/2026-11-25-p-eq-qp.md`. Rulings taken under the delegation and stated in its section 2: C7 adopted by ruling ahead of the cryptographer's answer; the `accept-smoke` CI job is added while red; the freeze on the internet carrier lifts only after Stage 0's exit gate; the assessment overrides this session's earlier lean toward C1a. These are not yet recorded in `decisions.md`; that is the first step when the plan starts.
- The email of the chat transcript was sent at the owner's request from his Gmail account (address not recorded here).

State: plan written, not reviewed by a second session, not started. Nothing merged to `main`.

## Start of P=QP (owner approved the plan, 2026-11-25 late evening)

Owner: "ok i approve go ahead and start on P=QP and from now we push and merge to this branch". Session model switched to Opus 5.5 by the owner.

- Recorded the instruction and the plan's four rulings in `decisions.md` ("2026-11-25: Owner instruction, branch P=QP and the outside assessment").
- **U1** on `pqp/u1-ci-accept`, pull request 43 into `P=QP`: `accept-smoke` CI job, README note on what a green `verify` means. Expected CI: `verify` green, `accept-smoke` red on seed 4008.
- **U2 and U3 combined.** M7FR-3 (the `overtaken` classification can hide planted faults) and M7-F1 (seed 4008) have one cause, the receiver window that U3 fixes. So U3 runs inside the M7 slice instead of after it: branch `pqp/u2-m7` = `m7/node-ratchet` (`3bb389b`) + `P=QP` + `review/m7-fix`; ruling R7-C7 written in `revision7_rulings.md` (`1a2391a`).
- Agents launched (all explicit tiers): Opus oracle writer for the nine R7-C7 units on `pqp/oracle-c7` (tests only, red where behaviour changes); Opus implementer for M7FR-1, M7FR-2, M7FR-4 test-first on `pqp/m7-fixes`; Sonnet read-only check of `x-wing` 0.1.1 against draft 11 (U8); Sonnet document corrections (U10) on `pqp/u10-docs`.
- Next after the oracle: implement R7-C7 in `resync/receiver.rs` (separate Opus session), delete the classification from `cairn-accept` and the `--expect-overtaken` flags, then a fresh Opus review of the whole M7 slice, then pull request into `P=QP`.

## P=QP progress (2026-11-26, early hours)

- **U1 merged** (pull request 43). CI on it: `verify` pass, `registry` pass, `accept-smoke` fail with exactly seed 4008 (`ProbeNotDelivered { from: 0 }`), the other three cells 0 violations. The job runs in about 1 m 40 s on the runner.
- **U10 merged** (pull request 44): dated corrections in `internet_carrier.md` and the proposal. Reviewed by the controller against the brief before merging.
- **U8 done, no change.** A Sonnet session compared `x-wing` 0.1.1 with draft-connolly-cfrg-xwing-kem-11 (fetched from the IETF archive, SHA-256 `1353f61f0d706199d86b6802eab83cabbb5195b2d99fb35bca20f5e4f83db786`, equal to the hash already in `crates/cairn-primitives/tests/vectors/SOURCE.md`). Combiner order, label, 96-byte SHAKE-256 seed expansion, key and ciphertext layouts and decapsulation are the same; the three Appendix C vectors equal the repository's `xwing_draft11.json` and the crate's own; `xwing_draft_vectors` passed. The crate's README says "draft 06"; the draft's change log shows nothing after 06 that alters bytes. Cairn uses `x_wing::DecapsulationKey`, which accepts an all-zero X25519 output, as the draft allows; pairing's key confirmation is what detects a mismatched key. Assessment §6 point on the draft version: answered, the transcript already names draft 11 in the specification.
- **Running:** C7 oracle (Opus), M7FR-1/-2/-4 fixes (Opus), U7 fresh store review (Opus), U9 packet additions (Opus).

## P=QP progress (2026-11-26)

- **Merged into `P=QP`:** pull requests 45 (U9 review packet, eight questions) and 46 (U7 fresh store review: PASS WITH FIXES, 0 critical, 2 important, 7 minor). CI on each: `verify` pass, `accept-smoke` fail on exactly seed 4008.
- **U7 rulings** recorded in `decisions.md` ("2026-11-26: Rulings on the fresh store review"). Fixes running (Opus) on `pqp/u7-fixes-impl`.
- **M7 fixes landed on `pqp/u2-m7`** (`b951d7e`): M7FR-1, M7FR-2 (four new heap-scan tests, failing before), M7FR-4. `make verify` 0, `accept-smoke` 0 with seed 4008 counted overtaken, heap scan 16 passed in both profiles.
- **Two rulings from them** (`decisions.md`, 2026-11-26): an owed RESULT paired is dropped when a new pairing starts; a host-only package `conformance-pairing/` scans the pairing machines, and the `unsafe` exception in `CLAUDE.md` is extended to its one allocator file. Follow-ups running (Opus) on `pqp/m7-followups`.
- **C7 oracle** merged into `pqp/u2-m7` (`ORACLE_c7` = `45704d6`): nine ruling units and a reorder search; seven units and the search fail on today's code, two pass. A prototype of the fix passed all ten and was restored. Five frozen M3 units and eight `overtaken` tests must be retired, each with a named replacement (`stages/02_build/loop/c7/progress.md`).
- **R7-C7 amended** (`10bcdb9`) after the oracle writer found that items 2 and 3 conflicted on rule (g) and that the bound of line 604 grows to 257. Oracle review (Stage C) running (Opus) before the build.

## P=QP progress (2026-11-26, morning)

- **U7 closed on `P=QP`.** Pull request 47: store fixes, reviewed PASS WITH FIXES; the re-review found ruling 3 (keep a failing slot) regressed R10 (U7F-2, the controller's own ruling), so it was replaced the same day by "re-read before destroy" (decision "Ruling 3 of the store review replaced"); re-review PASS WITH FIXES, one pre-existing minor (U7F-6). Pull request 49: U7F-6, the re-read moved into `KeySlots::read` so every destroy reads twice; delta review PASS, 6 of 6 mutants killed. Pull request 48: the `conformance-pairing` lock-file false positive recorded on `P=QP`, which had blocked pushes on three branches.
- **C7 built.** Oracle round 2 (after the oracle review, ACCEPT WITH CHANGES) adjusted the five frozen M3 units instead of retiring them (`ORACLE_m3` = `31d0197`) and added units for rule (g) on an older report and for fault A16 (`ORACLE_c7` = `e6ee488`). Build on `pqp/c7-build` (`95afc60`): receiver window w = max(b, r + 1) and a rule (g) gate; the `overtaken` classification and its flags removed. `make accept-smoke`: **0 violations in all four cells, seed 4008 included**, the first time since the resync rebuild. The controller lifted the ignore on `seed_4008_delivers_under_strict` and re-hashed that oracle file.
- **Controller error caught:** the amendment for C7O-8 said an equal report changes nothing; that would switch rule (g) off in the usual case and was the opposite of what the review asked. The builder followed the prototype; the ruling was corrected (`f81bd91`).
- **Slice review** of `pqp/u2-m7` (M7, its fixes and follow-ups, C7): PASS WITH FIXES, 0 high, 2 medium (gate gaps: C7 units not in `conformance-done`; `m2_heap_scan.rs` in no gate), 4 low. All 29 planted acceptance faults are caught by the smoke cells or a named unit; 33 of 39 hand mutants by the repository's tests. Ruling item 3 widened to every accepted RESYNC (M7S-4). Fixes running (Opus) on `pqp/m7s-fixes`; then pull request of `pqp/u2-m7` into `P=QP`.
- **Lessons.** A finding against the controller's own ruling came back twice in one day (ruling 3 of U7, the C7O-8 amendment). Both were caught because the next session tested against a prototype rather than the ruling's words. Rulings that change a numeric or ordering rule get a prototype check before they are written.

## U2 and U3 merged into `P=QP` (2026-11-26)

- Slice-review findings M7S-1 to M7S-6 closed on `pqp/m7s-fixes` (`28a161a`): the 12 C7 units marked done and run by `make conformance-done`; `m2_heap_scan.rs` in `make verify` in both profiles; new tests in `crates/cairn-core/tests/c7_followups.rs` and the M7 review files killing mutants 12, 14, 28, 34 and the widened-gate mutant; stale docs corrected. No new test failed on the code.
- Merging `P=QP` into `pqp/u2-m7` conflicted in `decisions.md`, the `Makefile` and `conformance/README.md` (both sides appended); resolved by keeping both, so `make verify` runs the heap scan and the store suites.
- On the merged tree (`2441dc3`): `make conformance-done` 0 (c7 12, f0 47, m1 23, m3 76, m4a 37, m4b 54). CI on pull request 50: `verify`, `registry` and **`accept-smoke` pass, the first green acceptance job**. Pull request 50 merged into `P=QP`.
- Stage 0 now: U1, U2, U3, U7, U8, U9, U10 done on `P=QP`. Left: U4 (capped-sender driver), U5 (authenticated capabilities), U6 (`cairn-delivery` outbox), U11 (exit gate). Before the packet goes out, the hashes in `docs/g3/ARTIFACTS.md` are refreshed; the owner sends it (gate G3).

## U4 and U6 merged; U5 in oracle round 3 (2026-11-26, afternoon)

- **U4** (pull request 52): no code change; F2 was already fixed on `P=QP` by M7. Eleven regression tests reach the cap by real traffic; 10 of 11 fail on a mutant restoring F2; 12 of 12 hand mutants killed. Ruling on the first capped announcement's timing; the acceptance drain's reboot and a cell that reaches the cap are carried to U11. A local `make verify` failure was a wall-clock ratio test under load; CI passed.
- **U6** (pull request 53): `cairn-delivery`, the persistent outbox. Design and oracle by a non-implementer, oracle review and delta review, ruling R7-C9 recorded with two owner items (item 7, bodies readable from a seized device while waiting; item 9, recovered frames before the boot outputs against the words of spec line 602). Build review PASS WITH FIXES: C9B-1, a region at the sizing rule could wedge after one torn power loss; new rule `sectors >= capacity + 5`, 54,000 + 22,830 runs with no wedge (75 in 8,258 at the old rule), on the in-memory medium only, a real flash part in Phase 3. Delta review PASS. No body delivered twice in 1,200 random fault scripts.
- **U5** (capabilities, oracle C8): round 1 ACCEPT WITH CHANGES; round 2 adopted the exchange gate K-09 for mixed builds after the controller stopped a binding of a revision into RK0 (it changed the frozen pairing derivation, owner-only). Delta review of round 2 ACCEPT WITH CHANGES (C8O-17 Medium: an adjusted F0 strictness unit had loosened; restored in round 3). Round 3 also adds early resend after a K-09 refusal (relay dropping statements) and the exchange over the open pairing link (v0.3 lines 258, 428). About 170 existing tests change with the build. Not merged: its re-frozen F0 and M4b units need the build.
- **Process lesson:** a design session rewrote a reviewer's scratch prototype in place, weakening that review's independence (C8O-25). Every session now uses only its own scratch folder.

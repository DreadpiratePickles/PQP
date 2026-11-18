# Phase 1 prerequisites

What Phase 1's plan must include before, or as its first tasks, taken from the Phase 0 reviews. The Phase 1 plan (`docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md`, section "Prerequisites carried from Phase 0") maps every item below to a task or an explicit deferral; a ticked box here means the item itself is closed, not merely planned. Sources: `stages/03_verify/output/phase0_final_review.md` (the review; item IDs I-n, Minor n and the triage-table labels T2 to T7 are its), `stages/00_design/output/decisions.md`, `docs/spec/cairn-wire-v0.3.md` (the specification), `model/README.md`, `docs/roadmap.md`. State on 2026-11-18: the two spike gates and the ratification are closed; plan Tasks 3, 4 and 5 closed the items ticked under "Other fix in Phase 1 items" (implemented, gate green, reviewed at the standard tier; the deep-tier look is part of the Phase 1 whole-branch review). Minor 8 is closed for the three Phase 0 crates it named. The rest is planned.

## Gates before pairing or Braid code

- [x] **Incremental ML-KEM library spike.** (Done 2026-11-18: the library gate passes; the header-hash finding goes to a revision 6. `decisions.md`, `spikes/incremental-mlkem/RESULT.md`.) Show a maintained, permissively licensed, no-standard-library implementation of the pinned incremental ML-KEM construction passing known-answer vectors from an independent source; `libcrux-ml-kem` is the candidate. If none exists, specification section 10 returns to design. Source: specification section 10.1; `decisions.md` (freeze, "open gate before any Braid code").
- [ ] **FrodoKEM-1344 without the standard library.** (Spike done 2026-11-18; the owner chose option 1, on the node through the patched crate; built in plan Task 6.) The frozen suite includes it, pairing runs on the node, and `frodo-kem-rs` needs `std` while R11 forbids it in the core. Port or find a no-standard-library FrodoKEM-1344, move that step to the phone, or define a suite without it. Also the owner's open question on a static FrodoKEM key. Source: `decisions.md` ("Recorded after the final review", item 5, and the revision 5 decision); review I-6.
- [x] **Owner ratifies specification revision 5** before any merge to `main`. (Closed 2026-11-18 by the merge of pull request 1, commit `57d1bd5`.) Source: `decisions.md`, item 3; review ("Freeze under Bobby's blanket pre-approval").
- [ ] **Mechanical protection stronger than the hash manifest** (branch protection, or file permissions for workers) before any build loop runs: `protected.sha256` is a tripwire a worker could also edit. Source: review I-7; rulebook principle 17.
- [ ] **Section 8 of the specification is provisional.** The per-frame flash rewrite cost is unmeasured until Phase 3 and may force a redesign; Phase 1's host store follows it as written. Source: `decisions.md` (freeze).

## Plan content

- [ ] **Role-mixed pairing models, longer budget.** (First half done 2026-11-18: all four role-mixed files true, recorded in `model/results_roles.txt`; the full logs are summarised, not committed. The absorb-queue model is plan Task 7.) Re-run `pairing_p3_roles.pv` and the other role-mixed files with a longer time budget and commit the logs; model the absorb queue with a second Braid epoch. Source: `model/README.md` bounds; review recommendation 5.
- [ ] **A whole healing epoch under burst loss.** Measure it with lossy acknowledgements, per carrier, against the section 10.5 budgets and allowances (roadmap R7); compute the expected budgets with a committed script of the section 10.5 formula. Source: roadmap R7; specification section 10.5 and 15.3; review recommendation 4.
- [ ] **One `CheckedEntropy`, constructed at a single site.** The platform source is wrapped once inside the core, every key generation takes it, no raw `Entropy` crosses the core API, and a gate check finds exactly one non-test `impl Entropy for`. Source: review triage T7 (`keygen`/`encaps` accept any `impl Entropy`).
- [ ] **Every simulator test asserts `oversize()` is zero**, or `send` becomes fallible. Also decide the Reticulum profile: model link-layer fragmentation in the simulator, or state that its airtime is out of scope (frames of 276 bytes exceed 255). Source: review I-5 and the T5 ruling; `crates/cairn-sim/README.md`.
- [ ] **One chunk reassembler per authenticated session**, fed only after authenticated decryption and routing, with `discard` on an abandoned transfer or an epoch change. Source: `crates/cairn-chunk/README.md` (security contract); specification section 11; review Minor 2.
- [ ] **Hold back part of the conversation suite** from the implementers (a held-out check). Source: review recommendation 6; rulebook principle 17.

## Other "fix in Phase 1" items from the review's triage

- [x] T4: reject `duty_cycle_ppm` above 1,000,000 before budgets are computed; a sweep over sf, bw, cr, flags and lengths 0 to 255 proving every valid combination is `Ok`, and tests of CRC off and implicit header.
- [x] T5: multi-seed checks of the reorder bound and the statistical tests (reorder bound also under loss); reject ppm above 1,000,000 instead of saturating.
- [x] T2a: tests for backticked labels, `R01` and `##§3`; two lint defects to fix: an H1 after section 15 stays inside section 15 (it should end it), and a dash-only row in a table body is dropped as a separator (it should be kept).
- [x] T6: report rebuild failures with their own `Internal` error rather than `InconsistentHeader`; cache the code matrix per `k` and move payloads instead of cloning them; the header property test rarely passes header validation.
- [ ] T7: put `from_expanded_bytes` behind a `kat` feature or `#[doc(hidden)]` and give a secret-key check failure its own error; `seal` returns `Result` (today it returns an empty `Vec` on failure); add stricter new tests for the weak vacuity guards in `kat.rs` and `common/mod.rs` (new tests, or the owner's approval to edit the protected ones).
- [ ] T2: the unsourced values in the frozen text (reply timer doubling from 60 s to 1 h, 10-minute Pending prompt, S2 mitigation not adopted) are measured in the Phase 1 simulation; include the revision 4 S1 scenario in the pairing state-machine tests.
- [x] T3: `make model` writes to `target/model/` and copies to `model/results.txt` only on MATCH; remove the plain-boolean path from `compare()`.
- [x] Minor 3: after chunk index 254 `Chunker::next_chunk` returns `None` forever; Phase 1 builds a new `Chunker` for the next round (deterministic, same chunks) or the crate gets a cyclic mode.
- [ ] Minor 4: the reassembler accepts any `k` with `object_len <= k * payload`; specification C-06 checks it for Braid objects.
- [x] Minor 5: `Chunker::next_chunk` returns `None` both after index 254 and on a parity failure; consider a `Result`.
- [ ] Minor 6: anchor the `.gitleaks.toml` vector allowlist regex, and give the secret scan a mechanism (hook or Makefile target) that gates a push.
- [x] Minor 7: clippy never sees `tests/frodo_kat.rs`; add `cargo clippy -p cairn-primitives --all-targets --features pairing-frodo -- -D warnings`.
- [x] Minor 8: pin the caret version requirements outside `cairn-primitives` (`reed-solomon-erasure`, `rand_chacha`, `proptest`) to exact versions.
- [ ] Minor 9: cite `kat.rs` and FIPS 203 Table 3 as the source of the ML-KEM sizes in the next specification revision.
- [x] Minor 12: remove the absolute scratch path in `research_notes/Quantum safe LoRa messaging/lora_constraints.md:49` (pre-existing, outside this branch).
- [ ] Fix-wave re-review N-1: `scripts/check_protected.py` crashes with a traceback on a manifest path containing a NUL byte (it fails closed, but the script promises never to raise); catch the error and report `bad_path`.
- [ ] Fix-wave re-review N-3: deleting the specification, threat model or `model/expected.json` line from `protected.sha256` passes the check, and an empty manifest fails only when vector files exist; hard-code the required entries.
- [ ] Final review Minor 10: a threat-model cell the review flagged was not changed because the threat model is a protected file; correct it in the next specification revision.
- [x] Fix-wave re-review, out of scope: the bare-metal gate line has no negative check that the `pairing-frodo` feature stays off in that build.

# Status

Updated 2026-11-18. This file says where the work stands, so a fresh clone or a new session can continue without the chat history.

## Phase 0 (branch `phase0-foundations`, merged to `main` on 2026-11-18 as commit `57d1bd5`, pull request 1)

Plan: `docs/superpowers/plans/2026-11-17-cairn-phase0-foundations.md`. Roadmap: `docs/roadmap.md`.

| Task | State |
|---|---|
| 1 Repository, workspace, gate command | Complete and reviewed |
| 2a Specification lint (`scripts/check_spec.py`) | Complete and reviewed |
| 2b Threat model and wire specification v0.3 | Complete. Frozen at revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9` (`stages/00_design/output/decisions.md`). Section 8 (state store) is provisional. The freeze was taken under the owner's pre-approval and awaits his explicit ratification before any merge to `main`. |
| 3 Symbolic model (ProVerif 2.05) | Complete and reviewed. Last clean `make model` run on `71f9e33`, MATCH, H2 and H2b false (`model/results.txt`). What the results do and do not show is bounded in `model/README.md` (for example one session in `healing.pv`, role-mixed pairing runs are one-off). |
| 4 `cairn-airtime` | Complete and reviewed |
| 5 `cairn-sim` | Complete and reviewed |
| 6 `cairn-chunk` | Complete and reviewed |
| 7 `cairn-primitives` | Complete and reviewed |
| Final whole-branch review | Done: `stages/03_verify/output/phase0_final_review.md`. Verdict: ready to merge with fixes; no critical issue, eight important ones. The fix wave addressed the gate, the hash choice in the primitives (SHA-256, as the specification uses), the frozen-file manifest and the written record. |
| Phase 0 exit verification | PASS on 2026-11-17, on a fresh clone at commit 60b6f60: `make verify` exit 0, `make model` exit 0 with both controls false, three deliberate breakages each caught. Verdict and its recorded deviations: `stages/03_verify/output/phase0_verdict.md`. The owner approved pull request 1 and it was merged on 2026-11-18; the controlling session records that merge as his approval of specification revision 5. |

## What has not run

No protocol code exists. Nothing has been on a radio. Nothing has been audited. The model's results are bounded as `model/README.md` says. Nothing in the specification is implemented, measured or proven.

## Phase 1 (branch `phase1-core`): plan Tasks 1 to 6 and 8 done; no protocol code yet, no loop has run

Plan: `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (20 tasks). No protocol code exists. Besides two throwaway spike crates under `spikes/` (outside the workspace), this branch holds the first three plan tasks, which fix items carried from the Phase 0 review:

| Plan task | State on 2026-11-18 |
|---|---|
| 3 Scripts and gate fixes | Complete: lint fixes (an H1 now ends a section; a dash-only table row is kept), model results copied only on MATCH, `scripts/r7_budget.py` recomputing the section 10.5 table, a bare-metal dependency check, clippy over the FrodoKEM feature. Reviewed at the standard tier, one fix round. |
| 4 `cairn-airtime` and `cairn-sim` fixes | Complete: duty cycle above 1,000,000 ppm rejected, an airtime sweep, `Channel::try_new` and `send_checked`, burst models at 20% and 40% loss. Reviewed at the standard tier. |
| 5 `cairn-chunk` fixes | Complete: `Chunker::chunk_at`, `ChunkError::Internal`, exact version pins. The reassembler deliberately keeps no decoder between rebuilds (memory bound). Reviewed at the standard tier, two fix rounds. |
| 2 Mechanical protection, loop runner, push gate | Built. The runner had three standard-tier review rounds, then gained an external-worker mode (`prepare`, `judge`, `abandon`) because the headless command line cannot authenticate on the build machine. A deep-tier adversarial review of the whole runner (twelve experiments) returned PASS WITH FIXES: one critical finding (done units of the current milestone were never re-run), five important ones (code under test could reach the standard library and fake the "ok" line; the repeated-failure stop never fired for cargo failures; security stops were not sticky; the runner trusted configuration in a working tree the worker sits in; a fixed clone path). **The fixes are in progress on a separate branch and are not in this branch yet. The runner must not drive a loop until they land and are re-reviewed.** Review: `stages/03_verify/output/runner_deep_review.md`. |
| 8 Conformance package and the specification table reader | Complete: `conformance/` (outside the workspace) with a reader that takes frame sizes, labels, failure IDs and state-table rows from the frozen specification and panics on anything unexpected; `make conformance`, `conformance-done`, `conformance-list`. Deep-tier review, one fix round (the reviewer split the failure table in a scratch copy and the first reader returned 27 of 46 rows with its test green). |
| 1 Specification revision 6 | Complete: the Braid header hash is the pinned library's `SHA3-256(ek_vector || ek_seed)`; the library gate is closed with the spike's facts; the pairing link's framing is defined at every moment. No frame total, label, failure row or state-table row changed. Deep-tier review by a separate session, FAIL then PASS after one fix round (`stages/03_verify/output/spec_r6_review.md`). **Adopted under a provisional ruling; the owner has not read or approved it and may reverse it** (`decisions.md`). |
| 6 Primitives | Complete: SHA-256 and SHA3-256, Ed25519 (strict) and ML-DSA-65 verification, incremental ML-KEM-768 over `libcrux-ml-kem` =0.0.11, derandomised key generation and encapsulation, `try_seal`, FrodoKEM-1344 through a vendored patched copy of `frodo-kem-rs` 0.9.2 building without the standard library, one-entropy-site check. Deep-tier review, two fix rounds (the first wrapper did not refuse a key vector that does not match its header). Compile-only for the bare-metal target: nothing ran on a RISC-V core. Two gate exceptions were added by ruling: a licence exception for `libloading` (ISC) and an ignore of advisory `RUSTSEC-2026-0173` (an unmaintained build-time helper). The vendored crate contains `unsafe`; the sentence allowing that in `CLAUDE.md` waits for the owner. |
| 7 Model follow-up (absorb queue, two Braid epochs) | Written on a separate branch (`make model-phase1`: MATCH, about 7.5 minutes by the author's run); with its deep-tier reviewer; **not in this branch yet**. |
| 0 | Decisions D3 to D6 stand as provisional rulings (`decisions.md`); the owner may reverse each. |
| 9 to 19 | Not started. No milestone oracle is written, no loop has run, no protocol code exists. |

`make verify` and `make conformance-done` exit 0 at the branch head (run by the controlling session on 2026-11-18 after merging Task 6). The deep-tier review of Tasks 3 to 5 is part of the Phase 1 whole-branch review (plan Task 19). The execution ledger is `.superpowers/sdd/2026-11-18-cairn-phase1-protocol-core/progress.md` (git-ignored, in the working copy).

| Gate from Phase 0 | State on 2026-11-18 |
|---|---|
| Specification revision 5 ratified | Closed by the merge of pull request 1 |
| Incremental ML-KEM library spike (specification section 10.1) | Done. `libcrux-ml-kem` 0.0.11 builds without the standard library for the bare-metal target and passes NIST ACVP vectors and a cross-check against RustCrypto `ml-kem` (`spikes/incremental-mlkem/RESULT.md`). Finding: the header hash the library carries is `SHA3-256(ek_vector || ek_seed)`, not the order the specification and the Braid text state; a revision 6 must correct it before any Braid code (plan Task 1). One licence decision is open (`libloading`, ISC, on a build path that is never built for the target). |
| FrodoKEM-1344 without the standard library | Spike done (`spikes/frodo-nostd/RESULT.md`): a five-file patch of the pinned crate builds for the bare-metal target and passes the known-answer record; about 130 KB of heap per operation on the host. The owner chose option 1 on 2026-11-18: FrodoKEM stays on the node through the patched copy (`decisions.md`). |
| Role-mixed pairing models, longer budget | Re-run with a three-hour budget per file: P2a, P2b and P3 in both modes hold with each device in both roles, checker verdict MATCH, 23 minutes in all. Results in `model/results_roles.txt` and `model/README.md` ("Role-mixed runs"). Attempts against attacker devices remain single-orientation. |
| Mechanical protection stronger than the hash manifest | Built as plan Task 2 (see the table above); open until its deep-tier review. |
| Reticulum profile cannot be simulated | Planned as Task 4: profiles without a LoRa PHY are simulated without the 255-byte limit and without airtime. |

Found while planning, not in the Phase 0 list: pairing needs Ed25519 and ML-DSA-65 signature verification on the node (specification sections 5 and 6.4) and SHA3-256 (section 10.3); no library for them is chosen yet (plan Task 6, dependency gate). The specification does not say how a frame is delimited on the pairing link after pairing completes (plan Task 1).

## Waiting for the owner

None of these blocks the next tasks. Rulings taken on his behalf that he may reverse (`decisions.md`): specification revision 6; the licence exception and the advisory ignore in `deny.toml`; the signature and SHA-3 libraries; strict Ed25519 verification; the loop's external-worker mode and budget numbers. His alone: the sentence in `CLAUDE.md` that allows `unsafe` in the vendored FrodoKEM crate (needed before pairing code, plan Task 14); asking the upstream crate to take the patch; a static FrodoKEM key per device; signing the `claude` command line in again if the loop should use headless workers.

## How to check

`make verify` runs formatting, lints, tests, the bare-metal build, the licence, advisory, ban and source check, the Python tests, the specification lint and the frozen-file hash check. `make model` runs ProVerif (about 17 minutes); on the build machine ProVerif is installed through opam, see `model/README.md`. `make model-roles` runs the four role-mixed pairing files (not part of `make model`). The spike crates have their own commands in their `RESULT.md` files.

## Decisions waiting for the owner

See `docs/roadmap.md` ("Decisions for Bobby") and `stages/00_design/output/decisions.md`.

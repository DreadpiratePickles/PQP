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

## Phase 1 (branch `phase1-core`): plan Tasks 2 to 5 done and merged to `main` (pull request 2, commit `59de754`, 2026-11-18); no protocol code yet

Plan: `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (20 tasks). No protocol code exists. Besides two throwaway spike crates under `spikes/` (outside the workspace), this branch holds the first three plan tasks, which fix items carried from the Phase 0 review:

| Plan task | State on 2026-11-18 |
|---|---|
| 3 Scripts and gate fixes | Complete: lint fixes (an H1 now ends a section; a dash-only table row is kept), model results copied only on MATCH, `scripts/r7_budget.py` recomputing the section 10.5 table, a bare-metal dependency check, clippy over the FrodoKEM feature. Reviewed at the standard tier, one fix round. |
| 4 `cairn-airtime` and `cairn-sim` fixes | Complete: duty cycle above 1,000,000 ppm rejected, an airtime sweep, `Channel::try_new` and `send_checked`, burst models at 20% and 40% loss. Reviewed at the standard tier. |
| 5 `cairn-chunk` fixes | Complete: `Chunker::chunk_at`, `ChunkError::Internal`, exact version pins. The reassembler deliberately keeps no decoder between rebuilds (memory bound). Reviewed at the standard tier, two fix rounds. |
| 2 Mechanical protection, loop runner, push gate | Built and reviewed at the standard tier (three review rounds on the runner): runner with runner-side protection of frozen files, checklist generator, stricter manifest check (`--require-core`), push gate test, loop contract installed. Not yet proven: the budget flag (the command line could not authenticate from the shell) and the worker settings; no real worker has run. A deep-tier review is a gate before the first loop run. See `stages/02_build/output/loop_setup.md`. |
| 0, 1, 6 to 19 | Not started. Tasks 1, 6 and 7 need deep-tier work and wait for the weekly usage limit to reset on 2026-11-21; Task 8 is next. |

`make verify` exits 0 at the branch head (last run by the controlling session after Task 2). The deep-tier review of Tasks 3 to 5 is part of the Phase 1 whole-branch review (plan Task 19). The execution ledger is `.superpowers/sdd/2026-11-18-cairn-phase1-protocol-core/progress.md` (git-ignored, in the working copy).

| Gate from Phase 0 | State on 2026-11-18 |
|---|---|
| Specification revision 5 ratified | Closed by the merge of pull request 1 |
| Incremental ML-KEM library spike (specification section 10.1) | Done. `libcrux-ml-kem` 0.0.11 builds without the standard library for the bare-metal target and passes NIST ACVP vectors and a cross-check against RustCrypto `ml-kem` (`spikes/incremental-mlkem/RESULT.md`). Finding: the header hash the library carries is `SHA3-256(ek_vector || ek_seed)`, not the order the specification and the Braid text state; a revision 6 must correct it before any Braid code (plan Task 1). One licence decision is open (`libloading`, ISC, on a build path that is never built for the target). |
| FrodoKEM-1344 without the standard library | Spike done (`spikes/frodo-nostd/RESULT.md`): a five-file patch of the pinned crate builds for the bare-metal target and passes the known-answer record; about 130 KB of heap per operation on the host. The owner chose option 1 on 2026-11-18: FrodoKEM stays on the node through the patched copy (`decisions.md`). |
| Role-mixed pairing models, longer budget | Re-run with a three-hour budget per file: P2a, P2b and P3 in both modes hold with each device in both roles, checker verdict MATCH, 23 minutes in all. Results in `model/results_roles.txt` and `model/README.md` ("Role-mixed runs"). Attempts against attacker devices remain single-orientation. |
| Mechanical protection stronger than the hash manifest | Built as plan Task 2 (see the table above); open until its deep-tier review. |
| Reticulum profile cannot be simulated | Planned as Task 4: profiles without a LoRa PHY are simulated without the 255-byte limit and without airtime. |

Found while planning, not in the Phase 0 list: pairing needs Ed25519 and ML-DSA-65 signature verification on the node (specification sections 5 and 6.4) and SHA3-256 (section 10.3); no library for them is chosen yet (plan Task 6, dependency gate). The specification does not say how a frame is delimited on the pairing link after pairing completes (plan Task 1).

## Before Phase 1 starts

The owner's decisions, listed in the plan's Task 0 (the FrodoKEM option is decided; the others have provisional rulings in `decisions.md` that he may reverse): approval of a specification revision 6 for the header hash; the licence scope for `libcrux-ml-kem`; the signature libraries; the execution approach and the loop's budget; and, carried from Phase 0, a static FrodoKEM key per device.

## How to check

`make verify` runs formatting, lints, tests, the bare-metal build, the licence, advisory, ban and source check, the Python tests, the specification lint and the frozen-file hash check. `make model` runs ProVerif (about 17 minutes); on the build machine ProVerif is installed through opam, see `model/README.md`. `make model-roles` runs the four role-mixed pairing files (not part of `make model`). The spike crates have their own commands in their `RESULT.md` files.

## Decisions waiting for the owner

See `docs/roadmap.md` ("Decisions for Bobby") and `stages/00_design/output/decisions.md`.

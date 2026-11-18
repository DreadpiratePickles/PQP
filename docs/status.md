# Status

Updated 2026-11-17. This file says where the work stands, so a fresh clone or a new session can continue without the chat history.

## Phase 0 (branch `phase0-foundations`)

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
| Phase 0 exit verification | PASS on 2026-11-17, on a fresh clone at commit 60b6f60: `make verify` exit 0, `make model` exit 0 with both controls false, three deliberate breakages each caught. Verdict and its recorded deviations: `stages/03_verify/output/phase0_verdict.md`. Still the owner's to do: approve specification revision 5 and decide the merge to `main`. |

## What has not run

No protocol code exists. Nothing has been on a radio. Nothing has been audited. The model's results are bounded as `model/README.md` says. Nothing in the specification is implemented, measured or proven.

## Before Phase 1

Open gates, from `stages/00_design/output/decisions.md` and the final review; the checklist is `docs/phase1-prerequisites.md`:

- The owner ratifies specification revision 5 explicitly (before any merge to `main`).
- ML-KEM incremental construction: a spike must show a maintained, permissively licensed, no-standard-library library passing independent known-answer vectors (specification section 10.1).
- FrodoKEM-1344 builds only with the standard library, against requirement R11: port or find a no-standard-library version, move that step to the phone, or define a suite without it. The owner's separate question (a static FrodoKEM key per device) is also open.
- The Reticulum profile's 276-byte chunk frames cannot be simulated by `cairn-sim` as it stands.
- Mechanical protection of frozen files stronger than the hash manifest, before any build loop runs.

## How to check

`make verify` runs formatting, lints, tests, the bare-metal build, the licence, advisory, ban and source check, the Python tests, the specification lint and the frozen-file hash check. `make model` runs ProVerif (about 17 minutes); on the build machine ProVerif is installed through opam, see `model/README.md`.

## Decisions waiting for the owner

See `docs/roadmap.md` ("Decisions for Bobby") and `stages/00_design/output/decisions.md`.

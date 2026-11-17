# Status

Updated 2026-11-17. This file says where the work stands, so a fresh clone or a new session can continue without the chat history.

## Phase 0 (branch `phase0-foundations`)

Plan: `docs/superpowers/plans/2026-11-17-cairn-phase0-foundations.md`. Roadmap: `docs/roadmap.md`.

| Task | State |
|---|---|
| 1 Repository, workspace, gate command | Done and reviewed |
| 2a Specification lint (`scripts/check_spec.py`) | Done and reviewed |
| 2b Threat model and wire specification v0.3 | Written. The second independent review returned FAIL (one break, nine flaws): `stages/03_verify/output/design_review_2.md`. Revision 2 is being written. Not frozen. |
| 3 Symbolic model (ProVerif 2.05 installed) | Not started; waits for the specification to pass review |
| 4 `cairn-airtime` | Done and reviewed |
| 5 `cairn-sim` | Done and reviewed |
| 6 `cairn-chunk` | Done and reviewed |
| 7 `cairn-primitives` | Done and reviewed |
| Final whole-branch review | Not started |
| Phase 0 exit verification | Not started |

## What has not run

No protocol code exists. Nothing has been on a radio. Nothing has been audited. The specification has failed one review and has not passed any. The model does not exist yet.

## How to check

`make verify` runs formatting, lints, tests, a bare-metal build, the licence and advisory check, and the specification lint. ProVerif is at `~/.opam/default/bin/proverif` on the build machine.

## Decisions waiting for the owner

See `docs/roadmap.md` ("Decisions for Bobby") and `stages/00_design/output/decisions.md`.

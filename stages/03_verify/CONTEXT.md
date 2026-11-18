# Stage: 03_verify

## Objective
Give an independent verdict on a build against the original requirements.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `docs/roadmap.md` | 3 | requirements R1 to R12 | yes | Requirements |
| `docs/spec/` | 3 | specification | yes | as cited by the task |
| diff of the task under review | 4 | change under test | yes | all |

## Process
1. Assume the work is broken. Read the diff for scope, secrets and weakened tests.
2. Run `make verify` and any held-out check; record exact commands and exit status.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `stages/03_verify/output/<name>.md` (one flat file per review, for example `design_review_2.md`, `phase0_final_review.md`) | PASS, FAIL or BLOCKED with evidence | 04_release |

## Verify
Verdict cites commands run and results. A different session from the builder produces it.

## Approval
Bobby reads the verdict before release.

## Failure Behavior
FAIL returns to the earliest responsible stage. BLOCKED states what is missing.

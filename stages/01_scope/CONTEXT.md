# Stage: 01_scope

## Objective
Record the authorization and data-connection plan that permits any radio or external-target work.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `docs/roadmap.md` | 3 | phase plan | yes | Decisions, How the work runs |
| `stages/00_design/output/` | 4 | threat model | yes | trust boundaries |

## Process
1. List what would transmit or touch an external target.
2. Record who authorizes it, for what, and until when, in `authorization.granted_by`.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `stages/01_scope/output/authorization.json` | JSON with `granted_by` | 02_build, 04_release |

## Verify
`authorization.granted_by` is non-empty, otherwise the stage is `blocked`.

## Approval
No radio transmission and no external target in Phases 0 to 2; authorization is required before Phase 3 and this stage ends `blocked` until then. Bobby grants authorization.

## Failure Behavior
Missing or empty authorization means `blocked`; nothing transmits. No retry; escalate to Bobby.

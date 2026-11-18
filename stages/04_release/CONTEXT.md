# Stage: 04_release

## Objective
Publish a verified build, only after Bobby decides.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `stages/03_verify/output/` | 4 | PASS verdict | yes | latest |
| `LICENSE-APACHE`, `LICENSE-MIT` | 3 | licence | yes | all |

## Process
1. Confirm a PASS verdict exists for the exact commit.
2. Prepare a release record separating implemented, tested, deployed and verified states.
3. Hand the push, signing and publication to Bobby.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `stages/04_release/output/release.md` | Markdown release record | 05_wiki |

## Verify
Release record names the commit and the PASS verdict. No public security claim precedes an external audit.

## Approval
Bobby merges and publishes. Push, sign and publish stay blocked until then.

## Failure Behavior
No PASS verdict means no release. Nothing is pushed on a failed or missing check.

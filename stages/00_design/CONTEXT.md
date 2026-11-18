# Stage: 00_design

## Objective
Turn the design draft into a threat model, a defaults table and a byte-exact wire specification that cites its standards.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `reports/Quantum safe LoRa messaging.md` | 3 | design draft 0.2 | yes | all |
| `research_notes/Quantum safe LoRa messaging/` | 3 | evidence, not authority | no | as cited |
| `docs/roadmap.md` | 3 | requirements R1 to R12 | yes | Requirements |

## Process
1. Name every trust boundary and attacker capability (deterministic checklist, then judgment).
2. Write the byte-exact specification in `docs/spec/`; every cryptographic size cites its primary source.
3. Obtain a second independent design review; record the verdict under `output/`.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `docs/spec/` | Markdown, linted by `scripts/check_spec.py` | 01_scope, 02_build, model |
| `stages/00_design/output/` | Markdown: threat model and decisions record | 03_verify |
| `stages/03_verify/output/` | Markdown review verdicts (a different session writes them) | 00_design, 03_verify |

## Verify
Threat model names every trust boundary; spec lint passes; review verdict has no open break.

## Approval
Bobby approves the specification freeze. Until then no later stage treats the spec as frozen.

## Failure Behavior
A failed review or false lemma is a finding against the specification and returns here; it is never patched downstream. A failed review returns to the specification for a new revision and a re-review; three failed reviews in a row stop the stage for Bobby.

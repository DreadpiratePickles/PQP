# Stage: 02_build

## Objective
Implement the specification as `no_std` Rust crates, tests first, until the gate command passes.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| `docs/spec/` | 3 | frozen specification | yes | the section for the unit |
| `docs/superpowers/plans/` | 3 | task plan | yes | the current task |
| `CLAUDE.md` | 0 | global constraints | yes | Global Constraints |

## Process
1. Write the failing test and confirm it fails for the expected reason.
2. Implement the smallest change that passes it.
3. Run `make verify` before every commit.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| `crates/` | Rust workspace members | 03_verify |
| `model/` | proof files | 03_verify |

## Verify
`make verify` exits 0.

## Approval
Feature branches may be pushed to the private repository `PQP` after the secret scan passes (owner's instruction of 2026-11-17, see `CLAUDE.md`). Merging to `main`, making the repository public, publication, release, spending and radio transmission need Bobby; so does any install not covered by his pre-approval. Vector files, the frozen spec and existing tests are protected.

## Failure Behavior
The same failure three times in a row stops the task as "Blocked: needs a human", with evidence preserved. A needed change to a protected file stops the task.

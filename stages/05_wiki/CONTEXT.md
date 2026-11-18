# Stage: 05_wiki

## Objective
Record the project page, session log entry and lessons in the wiki.

## Inputs
| Path or source | Layer | Authority | Required | Relevant section |
|---|---:|---|---:|---|
| the wiki's `AGENTS.md` and `CONTEXT.md` (on the build machine, in the wiki vault) | 3 | wiki rules | yes | write rules |
| `stages/04_release/output/` | 4 | release record | no | latest |
| session history | 4 | what happened | yes | this session |

## Process
1. Update `knowledge/projects/cairn.md` with facts and `## Lessons learned`.
2. Append one entry to `knowledge/log.md`.

## Outputs
| Path | Schema or format | Consumer |
|---|---|---|
| wiki project page and log entry | wiki schema | future sessions |

## Verify
Page and log line exist; wiki lint passes; no target data or key material captured.

## Approval
The page author does not mark its own page verified.

## Failure Behavior
A lint failure is fixed in the page; log entries are never rewritten, only corrected by a new entry.

# Cairn: security_tool workspace

One stage, one job; each stage has a `CONTEXT.md` with Objective, Inputs, Process, Outputs, Verify, Approval, Failure Behavior.

Scope: defensive tool, hardening workspace or reference vault. Offensive artifacts are out of scope; offensive or dual-use projects may serve as evidence for gates only.

| Stage | Job | Ends when |
|---|---|---|
| 00_design | threat model, defaults table, cited standards | threat model names every trust boundary |
| 01_scope | authorization record, data-connection plan | `authorization.granted_by` is non-empty, else `blocked` |
| 02_build | code or controls, tests first | gate command passes |
| 03_verify | independent verdict | PASS, FAIL or BLOCKED from another session |
| 04_release | push, sign, publish | Bobby merges and publishes |
| 05_wiki | wiki page, log entry, lessons | page and log line exist, no target data |

Layer 3 references (rules, standards) stay separate from Layer 4 per-run output. Per-run output lives in `stages/*/output/`; it is committed (review verdicts, the threat model, decisions) except `stages/*/output/*/private/`, which is git-ignored, and none of it is captured into the wiki in bulk.

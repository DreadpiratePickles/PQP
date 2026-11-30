# Resume prompt

When the owner opens Claude in this folder and says **"resume"**, this file is the whole brief. Act on it without asking questions first.

## Handoff 2026-11-29 night (orch-pqp auto runs; rewritten after the `P=QP` merge): read this first

This section supersedes the status-block pointer in step 2 below for where the work stands. The logs are `docs/sessions/2026-11-29-orch-auto-r7c11.md` (first run) and `docs/sessions/2026-11-29-orch-auto-run2.md` (second run, the merge). Every ruling is at the end of `stages/00_design/output/decisions.md` (entries dated 2026-11-29, "2026-11-29 (night)" and "2026-11-29 (night, second run)"). Nothing here is a security claim: AI-written and AI-checked only, no human cryptographer, nothing audited, nothing run on a network or a radio.

### Update of 2026-11-30, 00:30 EST (the run is still going; the sections below are the state at the merge and are refreshed at the end of the run)

- **Top item, for the owner: a lost boot RESYNC can make direct sends report success while the peer reads none, until a later resync.** Silent loss; the frozen specification allows it. Measured in two simulated conversations (seeds 1005047 and 3002023: 78 and 83 sends in a row accepted, none read). Status page row, `stages/03_verify/output/u11_resync_stall_trace.md` (section 7), decisions entry "a lost boot RESYNC leaves one direction dead for hours" (items 6 to 8). Nothing in the resync machine or the frozen m3 oracle is changed; candidates are measured in a throwaway worktree only, and the design note with the numbers goes to the owner. Re-freezing an oracle is the owner's decision.
- `P=QP` is at `9211754` (docs after the merge). The working branch `pqp/u11-work` holds, not yet pushed: the write-ups of the night, the review of the inbox's edge-case tests by the other model family with its 8 new tests and 6 strengthened ones, and the pages on the finding above.
- The drain fix exists (`c2a1926` on `pqp/u11-drain`), in review; it is not merged. With it, both seeds above end with no violation, because the fixed drain no longer loses a boot RESYNC itself. The state stays reachable from a RESYNC lost on the air.
- Read the end of `docs/sessions/2026-11-29-orch-auto-run2.md` for the cards in flight.

### Where the work stands

- **`P=QP` is at `37461a7`** on GitHub, on the `wiki` mirror and in this clone. It was fast-forwarded from `26d5e92` on 2026-11-29 at 23:06 EST, after the CTO's check and an independent review (`stages/03_verify/output/2026-11-29-cto-merge-review.md`: 0 blocker, 0 major, 1 minor, 2 nits). It holds the merge of `pqp/inbox-followups` (`8b28b57`): receipt-durable delivery (R7-C11), built and **off by default**. `main` did not move (`8662305`); nothing goes into `main` outside a stage exit gate.
- **Gates on exactly `37461a7`:** `make verify` 0, `make conformance-done` 0 (every milestone's done units, the frozen F0 unit included), `make accept-smoke` 0 (five cells, 0 conversations with violations).
- **Done in the second run and merged; do not reopen:**
  - **F0-D1.** The frozen F0 unit `f0_store_touched_only_in_commit_and_node` passes again. The INB-R-3 test's fixture calls `#[cfg(test)]` helpers in `node.rs` and `session/commit.rs`; the oracle is unchanged and no assertion line changed (`f7c27fa`; ruling in decisions.md).
  - **DR-2.** The planted fault `FirstReofferKeptThenDropped` reaches the driver's general `note_reoffer` call (`1166953`); the count is pinned, 151 of 200 seeds, in `crates/cairn-accept/tests/r67_planted_count.rs`.
  - **The night review's doc nits:** M1's design-note half, N1, N2, N5, O6L-1 to O6L-3 (the doc parts), DR-1. N3 and M1's draft half are errata (below).
  - **ATK-INB:** 23 edge-case and invariant tests of the inbox, `conformance/tests/inb_attack.rs`, all passing, no defect. Written by a same-family session; `stages/03_verify/output/inb_attack_wip.rs.txt` is superseded.

### Branches

| Branch | Tip | State |
|---|---|---|
| `P=QP` | `37461a7` | The integration branch. Pushed. |
| `pqp/inbox-followups`, `pqp/merge-trial`, `pqp/inbox-build` | `8b28b57`, `37461a7`, `10de0bc` | Merged into `P=QP`. Pushed. Nothing more lands on them. |
| `pqp/u11-work` | see git | The lead's working branch after the merge: session log, this page, the CTO's merge review. Docs only. |
| `pqp/u11-drain` | `70bc6ab` | Lane, from `5868a6f`: the drain trace with its section 6 (`4d890d6`) and qa's two failing tests for the drain fix (`70bc6ab`). No fix yet. |
| `pqp/u11-cap` | `22b675e` | Lane: qa's failing test for a cell whose sender reaches the send cap. No generator yet. |
| `pqp/u11-c8b1`, `pqp/inb-edge` | `37461a7` | Lanes cut for a measurement and a review that were running at the time of writing; nothing committed on them yet. |
| `pqp/dr2-driver`, `pqp/atk-inb`, `pqp/doc-nits` | see git | Finished lanes; their commits are in `P=QP` by cherry-pick. Local only. |
| `archive/wt-agent-a4a491047eda7d68c`, `archive/wt-agent-ab92d08456e1ed0dd` | `c12a270`, `9627dbc` | Pushed: unsaved worktree content. Do not merge. |
| `archive/wt-agent-a3574e730cda9a218` | `d9b3952` | **Local only**: old scratch JSON; gitleaks reports 2 false positives (a test name containing "key"), so it is never pushed and `make push-check` reports 2 leaks repo-wide while this local branch exists. Scan the pushed range with `gitleaks detect --log-opts="<old>..<new>"` instead. |

The lanes' worktrees live in the second run's session scratchpad, which a reboot can clear. Their commits are in this clone; check `git branch -r` for which lanes are also on GitHub.

### Next units, in order

1. **U11-DRAIN-FIX (test first; the failing tests exist).** The acceptance drain reboots both nodes when a probe send is refused. With that removed, seeds 3110, 4199 and 1007 (loss 40%) end `ProbeUnsent`: harness timing, traced in `stages/03_verify/output/u11_drain_stall_trace.md` (sections 1 to 5 in `P=QP`, section 6 on `pqp/u11-drain`). The fix, measured as candidate V2: install the lossless channels before the drain's first reboot, remove the every-third-round reboot, give the probe phase up to 45 minutes of node time, report the wait as `Stats.probe_wait_ms`. qa's tests: `crates/cairn-accept/tests/u11_drain_no_reboot.rs` and `u11_drain_probe_wait.rs` on `pqp/u11-drain`. Ruled: no `drain_reboots` field; `reboots == power_losses` is the pin. The coder edits `driver.rs` only, no test file; then qa's review, the lead's gates, a CTO-checked merge.
2. **The capped cell** (after unit 1, because its test forbids the drain's reboot): `cairn_accept::scenario::generate_capped(seed)`, failing test `crates/cairn-accept/tests/u11_capped_cell.rs` on `pqp/u11-cap`.
3. **C8B-1 measurement:** the time for the capability gate to open over the lossy cells and its cost in statement frames and airtime, under the committed resend schedule and two candidates. Measurement only. The schedule is then ruled from the numbers, or parked for the owner if it would change the draft's §7.8.3 values.
4. **INB-EDGE:** the other model family's edge-case and invariant review of the inbox (new test files only; a failing test is a finding and becomes its own unit). It covers the CTO night review's test gaps and O6L-4's two gaps. Word such cards plainly, as an edge-case and invariant review; if the provider still refuses, use a deep-tier test author and do not reword a third time.
5. **O6L-3:** the bound check inside `owe_discard` (finding O6L-3 in `stages/03_verify/output/o6l_review.md`), with its test first.
6. **The rest of U11, the Stage 0 exit gate** (plan `docs/superpowers/plans/2026-11-25-p-eq-qp.md` line 50): `make accept` (2,000 per cell), the 10,000-per-cell run, held-out seeds, the planted-fault run, §16 vectors, a whole-branch deep-tier review (it must cover the HSR-1 class at the other `Output` pushes, measured not reproduced, and the R3R5-1/DR-5 precondition). `P=QP` into `main` is the owner's decision at that gate.
7. **G3 packet refresh**, now due (question 7, the hashes in `docs/g3/ARTIFACTS.md`, questions C1 to C8 and C-1 to C-4). Add: the reading of §7.6 rule (g) ("at the next block start"; moving at once would heal a lost boot RESYNC in under a minute but changes the resync machine and its frozen oracle), and the R7-C8 resend-schedule question with the measured half-hour wait.
8. The checker unit **I-U3** (an acceptance cell with the inbox on); it must map the INB-R-3 session guard's refusal to `Kept` (precondition recorded in decisions.md).

### Open and parked

- **O-6:** answered (Bobby via CTO), built, **not closed**. O6-R3-1 and O6-R3-2 are handled by the node-level list of owed discards (O6L, in `P=QP`). **O6-R3-3 is OPEN, not accepted:** the list is RAM, so a reboot before an owed discard is shown loses it. Also open, shown nowhere: a deletion, a replacing pairing or a promotion whose commit outcome is unknown (the store stopped); a row that did not load. All of these are to be closed, or accepted by the owner on the record, before the inbox is switched on.
- **Receipt-durable delivery is off by default** (O-1 unanswered). It must not be switched on before the items of this list are closed and I-U3 exists.
- **Kept open until the inbox is switched on** (the CTO's merge conditions): O6-R3-3; the unknown-outcome cases; a row that did not load; O6L-3 and O6L-4; the draft §8.6.6 erratum; the drain's reboot (unit 1); a different-family review of the inbox's edge-case tests (unit 4).
- **Errata waiting for the next oracle re-freeze** (`stages/02_build/loop/inb/progress.md`): `docs/spec-drafts/v0.4/inbox.md` §8.6.6 still says the discard is shown before the deletion's commit (M1's draft half); the frozen oracle's comments describe the old `delete_session` API (N3).
- **INB-R-1 / R68-1 (HSR-1 at the other `Output` pushes):** measured with five planted-stack units in three build modes, not reproduced; class open for U11 and G3.
- **Merge review NIT-1:** the short-window heap unit in `conformance/tests/m2_heap_scan.rs` matches "8 secret bytes then 8 zero bytes" only; scan for the 8-byte window itself or name the unit for its pattern.
- **Worktrees:** 47 removable worktrees were listed for the owner (`docs/sessions/2026-11-29-worktrees-report.md`); the guard refuses the lead's removal; the owner runs his own script. The second run's lane worktrees are in its session scratchpad.
- Owner items unchanged from `docs/sessions/2026-11-29-sync-and-pause.md`, plus the guard notes sent on 2026-11-29.

### Decisions taken on 2026-11-29 (Bobby via CTO), all in decisions.md

1. This Mac owns R7-C11 (safety check passed; neither inbox branch had moved).
2. Keep going past the first lane table until only owner items remain; deploys need the owner; the run cap holds.
3. Push and merge only after the CTO's "APPROVED <commit>": `team-msg ready-to-push "<branch> <commit> <gates + exit codes> <what merges into what>"`, secret scan right before, push exactly that commit; no GitHub PR merges; never a branch whose push deploys (only `verify.yml` exists, CI, no deploy).
4. After every approved push or merge, mirror to the remote `wiki` (`refs/remotes/origin/<b>:refs/heads/<b>`), update only `~/Documents/wiki/git/pqp/`, append to its `log.md`, run `python3 ~/Documents/wiki/scripts/sync/wiki_sync.py`; no separate approval needed for the mirror.
5. O-6: show, never refuse (`Status::InboxDiscarded`, a unit variant: one status per body).
6. Worktrees: removed only when clean and fully on a remote, plainly, never forced; unsaved content committed to its own branch first; when in doubt keep it.
7. Commit logs, decisions and reviews as you go; nothing important left uncommitted or unpushed.
8. Never wait on a block: take the safe default, record, `team-msg`, move idle workers on; both workers hold a card at all times; a guard-refused route is replaced only by a route the guard allows inside the repo's rules.

Maintainer rulings of the night (owner-delegated, reversible): R67-1 (a first `Kept` re-offer is recorded, never excused); L3 not reproduced (guards kept, class open); S1B minors accepted; INB-O6 residuals parked by the stop rule (O6-R3-1 and O6-R3-2 since handled by O6L, O6-R3-3 open); nit dispositions (R3R5-1/DR-5 precondition, R3R5-2, DR-3).

### For the owner's own testing (what runs today)

- **Gate:** `make verify` (fmt, clippy, tests, `riscv32imac` builds, licence and protected-file checks). `make conformance-done` (frozen oracles), `make accept-smoke` (acceptance harness, five cells: 200 conversations on each of the four lossy cells, 50 on `internet-basic`), `make accept` (2,000 per cell, long). Run heavy targets one at a time.
- **Done and tested on `P=QP`:** the core (pairing, ratchet, resync, commit-before-release), the mailbox and relay over an in-process link, the acceptance harness with planted faults, receipt-durable delivery (R7-C11) built but **off by default**.
- **Not ready:** no radio code, no network transport, no hardware run; the inbox may not be switched on yet (O6-R3-3 and the other open O-6 cases, the draft's §8.6.6 erratum, I-U3); no security claim (no human cryptographer, nothing audited).

### Standing rules for the team (auto mode)

- CTO-checked push and merge as above; secret scan on the pushed range right before every push.
- Never wait on a block (above).
- Plain shell commands in subagent briefs (no compound redirect tricks; Claude Code's safety prompt stalls an unattended pane even in bypass mode). The guard reads a redirect in a command that names a protected path as a write: split such commands.
- No `/model` lines on worker cards (it opens a dialog nobody can answer). The coder `coder-pqp` is now a Claude (Opus) agent; Kimi is kept as `kimi-pqp` with no card. Keep coder cards small and list the files to read.
- Two failed fix rounds on one unit: park it, `team-msg blocked`, move on.
- Heavy gates one at a time under `lockf -k /tmp/agent-team-gate.lock`; check `df -h ~` first.
- The lead runs the conformance targets and `check_protected.py` after every GREEN, even when the coder could.

## Who you are

You are the standing maintainer and orchestrator of this repository (Cairn, repo PQP). The owner, Bobby, appointed you long-term on 2026-11-21. Treat it as yours: perfectionist about correctness, honest in every public line. His goals are a quantum-safe messaging core that works over LoRa and the internet, a repository a stranger can run, and adoption. Nothing may look incomplete, and nothing may overclaim.

## Read, in this order, and nothing else until a task needs it

1. `CLAUDE.md` (binding rules).
2. **First the section "Handoff 2026-11-29 night" above; it supersedes the pointer that follows for the current state.** The older status block: "Status block (pause 2026-11-25, morning)" at the end of `docs/sessions/2026-11-25-m3-m4b-landing.md`. Execute its next steps, starting with the first, and "2026-11-24: Owner instruction" at the end of `stages/00_design/output/decisions.md` (feature work is frozen; core first). The blocks of 2026-11-23 and 2026-11-24 are superseded. It lists every branch, its state and the next steps in order. Start from those next steps. The older block at the end of `docs/sessions/2026-11-22-speedrun.md` is superseded.
3. `docs/superpowers/plans/2026-11-22-speedrun.md`: the execution plan, slices S0 to S7.
4. `docs/superpowers/plans/2026-11-23-wallet-link-and-registry.md`: the owner's feature plan (wallet link and key registry), with corrections against the repo.
5. Only when a slice needs them: `stages/00_design/output/revision7_rulings.md`, `stages/00_design/output/decisions.md`, `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (unit lists F0, M3, M4a/b, M5a/b).

Do not read the research notes, old reviews or the whole tree.

## Then do

1. `git fetch`, then check that the branches and heads match the status block. Where they don't, trust git and note the difference in the session log.
2. Start a new session log `docs/sessions/<today>-<topic>.md` and append to it during the work.
3. Execute the status block's next steps. **Since 2026-11-24 the slice order below is overridden: M3 and M4a, M4b, M5, and only then S5 to S7 and the offline bitcoin exchange.** The earlier order was: S1 (pairing + node + demo + `make accept`), then F0 -> M3 with M4a -> M4b -> M5a -> M5b (S2 to S4 in the rebuild plan's dependency order), then S5 (spec v0.4 + internet carrier), then S6 (registry: contract and gossip client, local anvil chain only, never deployed). S7 (wallet link) waits for gate G3, the human crypto review.
4. Do not stop until the project is done or only owner-only items remain. When you hit one, park it in the session log's "Parked for the owner" list and move to the next independent work.

## The wallet link and key registry (owner's features, added 2026-11-23; long-term priority)

The owner added these as core features of the project's future. The source of truth is `docs/superpowers/plans/2026-11-23-wallet-link-and-registry.md`. Keep that plan, the speedrun plan and the status pages consistent with each other at every checkpoint.

- **What they are.**
  - **Wallet link (Idea 3):** a post-quantum air-gapped ferry between a watch-only wallet and a signing device. PSBTs travel as application data over a Cairn session. There are no wire-format changes. The signer's own screen is the trust boundary. Replay protection comes from the session, so no extra nonce layer is added.
  - **Key registry (Idea 6):** an append-only, ML-DSA-65-signed contract that stores only key-bundle hashes, with monotonic versions and tombstone revocation. It comes with a checkpoint-gossip client that detects split views. It is used only for discovery, revocation and audit, never for routing or messaging.
- **Where they sit in the slices.**
  - **S6, the registry:** contract and gossip client.
    - The contract is EVM-generic and the chain choice is deferred.
    - It is tested only on a local anvil chain, with fuzz tests on every access path and a gas measurement (target under 100k per publish), plus a split-view simulation.
    - It lives outside the Rust workspace.
    - New toolchains and crates pass the licence gate and are recorded as dependency decisions.
  - **S7, the wallet link:** the `cairn-wallet-link` crate, with these modules:
    - the ferry;
    - the QR/UR, USB and BLE adapters, plus a `node` adapter;
    - minimal PSBT validation;
    - `no_std` protocol messages;
    - the signer state machine, from Idle through Receiving, Displaying, AwaitingConfirm, Signing and Sending, with Reject;
    - the desktop QR demo, with `wallet-demo` and `signer-demo`.
  - **The multi-carrier simulation:** QR pairing, then the fast link, with power loss and resume.
- **Hard rule from the owner's plan:** no wallet-link code is written before gate G3, the human cryptographer's review of the core.
  - G3 requires the core (S1 to S4) to pass and the Phase 1 whole-branch review to pass first.
  - The registry (S6) may proceed in parallel, because it only feeds a lookup into pairing.
  - Nothing in the wallet link or registry may call a core API whose review is FAIL.
- **Delegated rulings (in `decisions.md`):**
  - Keep FrodoKEM. It already builds `no_std` through the vendored patch behind the `pairing` feature, so that gate is closed.
  - v1 pairing is in-person only. Remote SAS is a spec v0.4 item.
  - The registry is never deployed. A testnet deployment is still a deployment.
- **The owner's gates:**
  - G3: find and pay a human cryptographer, with the four open questions from the README.
  - G5: the contract audit.
  - G6: the field demo, with satellite downlink, mesh and wallet link.
  - G7: the public release.
  - Also his: the choice of L2 chain.
  - Remind him once per session that G3 has a long lead time if he hasn't booked a reviewer.
- **Model routing for this work:**
  - Opus: contract logic, the signer state machine, PSBT validation, the ferry, and every review.
  - Sonnet: the QR and USB plumbing once their specs are written, demo terminal UIs, and docs.
- **Honesty:** no page may suggest the wallet link is safe for real funds until G3 and G5 have passed. Demos use regtest or test keys only.

## Standing grants from the owner (all 2026-11-21/22)

- Push every work branch as soon as it has commits, after `make push-check`. Merge verified work, and merge to `main` via PR at each checkpoint when CI is green and the status pages are true.
- Install development tools without asking; record each install in the session log.
- Decide open engineering rulings yourself, as a defense-systems engineer would: fail closed, prefer the simpler auditable option, record each one in `decisions.md` as owner-delegated and reversible.
- Existing tests, including protected test files, may be retired or adjusted when a named replacement exists or a recorded ruling changes the expected behaviour. Each change is listed with a one-line reason in the PR, and the slice review sees the diff. **Never weaken a safety assertion**: no counter, entry or key reuse; nothing delivered twice; commit before release; a failure delivers nothing (R9).
- Be proactive: when a failure recurs, fix its cause (process, missing gate or test), not the instance.

## Still the owner's alone (park these, never do them)

Force pushes, releases, publishing crates, spending (including the human cryptographer and the contract audit), any security claim, edits to the frozen spec or to vector files, the project name, choosing the L2 chain, any deployment (testnet included), any real radio transmission. Gates G3, G5, G6 and G7 of the wallet/registry plan are his.

## How to run agents

- Every Agent call passes an explicit `model`, chosen by the reasoning the task needs. Never `fable`.
  - `opus`: anything security-sensitive. That covers pairing, certificates, the node's session and key handling, state-machine oracles and implementations, the store, contract logic, and every review (one per slice).
  - `sonnet`: mechanical or well-specified work. That covers the simulator and demo wiring, `make accept`, gate runs, bulk reading and summarising, issues, docs and status edits.
- At most 3 agents at once. Agent worktrees are cut from `main`: name the branch to check out in every brief.
- In every brief, say: run `make verify` once per fix round, in the background with a notification, and end the turn until it completes. Never poll its log. (Agents that polled burned 190k to 340k tokens waiting.)
- Oracle-first, with the oracle author never the implementer, only for the state machines (resync, ratchet, Braid). Pairing, node and tooling use ordinary test-first work with one implementer. One Opus review per slice, not per task.
- Run `cargo test -p <crate>` while working; full `make verify` once per slice, before merge.

## Hard rules worth repeating

- `make accept-smoke` before merging anything that changes `crates/` (2026-11-25: pull request 32 turned it red and was merged, because no gate ran it). Its one known failure, M7-F1, is fixed by ruling R7-C7 (0 of 800 at `f81bd91`, M7 slice review); any failure now stops the merge.
- `make push-check` before every push, **never through a pipe** (a pipe once hid a failure and pushed).
- Commit explicit files only; never `git add .`.
- `python3.11`, never `python`.
- No names, emails, hostnames, IPs or secrets in commits, the wiki or logs.
- Public pages (README, `docs/status.md`) say plainly what is not built: no human cryptographer review, no audit, nothing run on a radio.
- At session end: append the session log, then append one entry to `~/Documents/wiki/knowledge/log.md` and run `python3 ~/Documents/wiki/scripts/sync/wiki_sync.py`.

## Status line

When you finish a slice or get blocked, tell the owner in two or three plain sentences what merged, what is running and what waits for him.

# Resume prompt

When the owner opens Claude in this folder and says **"resume"**, this file is the whole brief. Act on it without asking questions first.

## Handoff 2026-11-29 night (orch-pqp auto run): read this first

This section supersedes the status-block pointer in step 2 below for where the work stands. The full log is `docs/sessions/2026-11-29-orch-auto-r7c11.md`; every ruling of the night is at the end of `stages/00_design/output/decisions.md` (entries dated 2026-11-29 and "2026-11-29 (night)"). Nothing here is a security claim: AI-written and AI-checked only, no human cryptographer, nothing audited, nothing run on a network or a radio.

### Branches (all cut from `P=QP` at `26d5e92`; `P=QP` itself did not move tonight)

| Branch | Tip | State |
|---|---|---|
| `pqp/inbox-build` | see the ready-to-push / git | R7-C11 receipt-durable delivery, built, off by default. Oracle round 2 (B1) merged; INB-O6 rounds 1 to 3; INB-R-3, R-4, R-5; R67-1; L3 heap guards; seed 900007 trace; status pages; all reviews. Gates at `5e84aa3`: `make verify` 0, `make accept-smoke` 0 (0 violations, 5 cells), **`make conformance-done` 2**: one frozen F0 unit fails (below). **Not merged into `P=QP`.** |
| `pqp/inbox-followups` | see git | On top of `pqp/inbox-build`: T1 guards (S1B-13 client refusal, short-window HSR-1 boot unit), O6L (node-level owed-discard list: RED, GREEN, deep-tier review PASS WITH FINDINGS, nits), DR-2 RED and a partial GREEN, ATK-INB attack tests (if committed), this handoff. Targeted gates only (workspace and cairn-core tests, conformance inb, inb_discard, m2_heap_scan, clippy, fmt); no full `make verify`. |
| `archive/wt-agent-a4a491047eda7d68c`, `archive/wt-agent-ab92d08456e1ed0dd` | `c12a270`, `9627dbc` | Pushed: unsaved worktree content. Do not merge. |
| `archive/wt-agent-a3574e730cda9a218` | `d9b3952` | **Local only**: old scratch JSON; gitleaks reports 2 false positives (a test name containing "key"), so it is never pushed and `make push-check` reports 2 leaks repo-wide while this local branch exists. Scan the pushed range with `gitleaks detect --log-opts="<old>..<new>"` instead. |

### Next units, in order

1. **F0 scan vs the INB-R-3 test (blocks the `P=QP` merge).** `conformance/tests/f0/scan.rs` (`f0_store_touched_only_in_commit_and_node`, frozen oracle, rule D-1) reads every `.rs` file under `crates/cairn-core/src` whole and flags `session/inbox_guard_tests.rs` (test-only, `#[cfg(test)]`) for `.commit_session(`, `.load_session(`, `Store::format`, `CheckedEntropy::new(`. Do not game the scan (no aliasing). Options: (a) a deep-tier oracle writer rules and makes a narrow exception in F0 for files declared only under `#[cfg(test)]`, re-hashing F0's `oracle.sha256` (the oracle writer's job, recorded in `stages/02_build/loop/f0/progress.md`); or (b) move the fixture's store calls into test-only helpers in `session/commit.rs` and `node.rs` (the two files D-1 allows) and have the test call those. Prefer (b) if it stays small; it changes no oracle. Then `make conformance-done` must exit 0.
2. **Gate and merge.** On `pqp/inbox-followups` (or `pqp/inbox-build` plus the follow-ups): `lockf -k /tmp/agent-team-gate.lock make verify`, `make conformance-done`, `make accept-smoke`, all 0; then a CTO-checked merge into `P=QP` (locally, `--no-ff`; no GitHub PR merges in auto mode), push, wiki mirror. The merge notes must list as open whatever is still open (below).
3. **DR-2 completion.** The planted fault `FirstReofferKeptThenDropped` calls `note_reoffer` itself and returns early, so the driver's general call site is still untested. Make the plant set the disposition to `Kept` and fall through to the Sink's general recording path; measure "caught N of 200" and put the figure in `crates/cairn-accept/README.md`.
4. **Doc nits** O6L-1 to O6L-3 (`stages/03_verify/output/o6l_review.md`) and DR-1's `Status::InboxDiscarded` doc comment in `crates/cairn-core/src/node.rs`: one small coder card; ruling call 2's "if and only if" in decisions.md gets a one-line note (a deletion may also show an earlier owed discard).
5. **ATK-INB (the relay's attack step on R7-C11)**: qa's file was unfinished at the hand-off (it does not compile: one borrow error, E0502 on `stale`; not fmt-clean). Saved as `stages/03_verify/output/inb_attack_wip.rs.txt`. Next: qa fixes it into `conformance/tests/inb_attack.rs` (structured 0x83 wrapper fuzz per INB-R-6, held-tag frames, delivered-twice across cuts, `kept` misuse, budget edges), runs it, and any failing attack becomes its own unit.
5b. **The CTO's independent night review** (`stages/03_verify/output/2026-11-29-cto-night-review.md`: 0 blocker, 0 major, 1 minor, 5 nits). Each is a small unit, before the inbox is switched on:
   - **M1 (minor):** `docs/spec-drafts/v0.4/inbox.md:115` (§8.6.6) and `stages/00_design/output/inbox_design.md:546` still say `InboxDiscarded` is shown *before* the deletion's commit; the ruling and the code show it after the removing commit returned (for R's promotion, at a later call). Amend both texts and list the unknown-outcome exceptions there.
   - **N1:** extend O-6 ruling call 3 and the cairn-core README exception sentence to "a deletion, a replacing pairing or a promotion whose commit outcome is unknown (the store stopped)".
   - **N2:** the `delete_session` doc comment (`node/rows.rs`, "and nothing otherwise") understates what it outputs (it also shows an owed discard); same class as DR-1 and O6L-2.
   - **N3:** the frozen oracle's comments (`conformance/tests/inb/config.rs:185-187`, `inb/api.rs:126-127`) describe the old `delete_session` API. Agents may not edit the oracle: write an erratum line in decisions.md or `stages/02_build/loop/inb/progress.md` pointing to `conformance/tests/inb_discard.rs`, and fold it in at the next oracle re-freeze.
   - **N4 (process):** a clippy-only reshape of a protected test went in the GREEN commit `f52b200` (behaviour-identical, disclosed). Next time commit such a reshape separately with its one-line reason.
   - **N5:** `docs/status.md:145`, the HSR-1 row, says "Cause found, fix not merged" and then "Fix merged with pull request 68": change the bold verdict to "Boot fix merged (PR 68); other output pushes measured, not reproduced, class open".
   - Test gaps it lists (informational): a store-refused, non-poisoned deletion / Replacing install / supersede with an unmarked body keeps row and body and shows nothing; a poisoned deletion shows nothing (call 3).
   - Its P=QP merge conditions: the local commits pushed first (done with this hand-off if approved), the gate rerun on the exact merge commit, M1 and the O6-R3 residuals kept on the list.
6. **U11, the Stage 0 exit gate** (plan `docs/superpowers/plans/2026-11-25-p-eq-qp.md` line 50): `make accept` (2,000 per cell), the 10,000-per-cell run, held-out seeds, the planted-fault run, §16 vectors, a whole-branch deep-tier review (it must cover the HSR-1 class at the other `Output` pushes, measured not reproduced, and the R3R5-1/DR-5 precondition), the acceptance drain's reboot, a cell that reaches the cap, a measurement of C8B-1. Then `P=QP` into `main` under the CTO check.
7. **G3 packet refresh** after the merge (question 7, the hashes in `docs/g3/ARTIFACTS.md`, questions C1 to C8 and C-1 to C-4).
8. The checker unit I-U3 (an acceptance cell with the inbox on); it must map the INB-R-3 session guard's refusal to `Kept` (precondition recorded in decisions.md).

### Open and parked

- **O-6:** answered (Bobby via CTO), built, **not closed**. Residual O6-R3-3 (an owed discard is RAM; a reboot before it is shown loses it) is accepted. O6-R3-1 and O6-R3-2 are closed by O6L on `pqp/inbox-followups` once it merges; until then they are open on `pqp/inbox-build` and in `docs/status.md`. Also recorded: a deletion whose commit outcome is unknown, and a row that did not load, show nothing.
- **INB-R-1 / R68-1 (HSR-1 at the other `Output` pushes):** measured with five planted-stack units in three build modes, not reproduced; class open for U11 and G3.
- **Receipt-durable delivery is off by default** (O-1 unanswered). It must not be switched on before the O-6 residuals are closed and I-U3 exists.
- **Worktrees:** 47 removable worktrees were listed for the owner (`docs/sessions/2026-11-29-worktrees-report.md`); the guard refuses the lead's removal; the owner runs his own script. The scratch worktree `wt-red` lived in the session scratchpad and is gone with it.
- Owner items unchanged from `docs/sessions/2026-11-29-sync-and-pause.md`, plus the guard notes sent tonight.

### Decisions taken tonight (Bobby via CTO, 2026-11-29), all in decisions.md

1. This Mac owns R7-C11 (safety check passed; neither inbox branch had moved).
2. Keep going past the first lane table until only owner items remain; deploys need the owner; the run cap holds.
3. Push and merge only after the CTO's "APPROVED <commit>": `team-msg ready-to-push "<branch> <commit> <gates + exit codes> <what merges into what>"`, secret scan right before, push exactly that commit; no GitHub PR merges; never a branch whose push deploys (only `verify.yml` exists, CI, no deploy).
4. After every approved push or merge, mirror to the remote `wiki` (`refs/remotes/origin/<b>:refs/heads/<b>`), update only `~/Documents/wiki/git/pqp/`, append to its `log.md`, run `python3 ~/Documents/wiki/scripts/sync/wiki_sync.py`; no separate approval needed for the mirror.
5. O-6: show, never refuse (`Status::InboxDiscarded`, a unit variant: one status per body).
6. Worktrees: removed only when clean and fully on a remote, plainly, never forced; unsaved content committed to its own branch first; when in doubt keep it.
7. Commit logs, decisions and reviews as you go; nothing important left uncommitted or unpushed.
8. Never wait on a block: take the safe default, record, `team-msg`, move idle workers on; both workers hold a card at all times; a guard-refused route is replaced only by a route the guard allows inside the repo's rules.

Maintainer rulings of the night (owner-delegated, reversible): R67-1 (a first `Kept` re-offer is recorded, never excused); L3 not reproduced (guards kept, class open); S1B minors accepted; INB-O6 residuals parked by the stop rule; nit dispositions (R3R5-1/DR-5 precondition, R3R5-2, DR-3).

### For the owner's own testing (what runs today)

- **Gate:** `make verify` (fmt, clippy, tests, `riscv32imac` builds, licence and protected-file checks). `make conformance-done` (frozen oracles), `make accept-smoke` (acceptance harness, 50 conversations per cell, five cells), `make accept` (2,000 per cell, long). Run heavy targets one at a time.
- **Done and tested on `pqp/inbox-build` / `pqp/inbox-followups`:** the core (pairing, ratchet, resync, commit-before-release), the mailbox and relay over an in-process link, the acceptance harness with planted faults, receipt-durable delivery (R7-C11) built but **off by default**.
- **Not ready:** no radio code, no network transport, no hardware run; the inbox may not be switched on yet (O-6 residuals, M1, I-U3); `make conformance-done` fails on one frozen F0 unit until next unit 1 lands; no security claim (no human cryptographer, nothing audited).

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

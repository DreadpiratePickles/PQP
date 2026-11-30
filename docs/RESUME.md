# Resume prompt

When the owner opens Claude in this folder and says **"resume"**, this file is the whole brief. Act on it without asking questions first.

## Handoff 2026-11-29 night (orch-pqp auto runs; rewritten on 2026-11-30 for the U11 merge candidate): read this first

This section supersedes the status-block pointer in step 2 below for where the work stands. The logs are `docs/sessions/2026-11-29-orch-auto-r7c11.md` (first run) and `docs/sessions/2026-11-29-orch-auto-run2.md` (second run, the merge). Every ruling is at the end of `stages/00_design/output/decisions.md` (entries dated 2026-11-29, "2026-11-29 (night)" and "2026-11-29 (night, second run)"). Nothing here is a security claim: AI-written and AI-checked only, no human cryptographer, nothing audited, nothing run on a network or a radio.

### Where the work stands (written 2026-11-30, about 01:30 EST, inside the merge candidate itself)

- **The commit that holds this text is a merge candidate for `P=QP`.** If `git branch -r --contains <that commit>` lists `origin/P=QP`, the CTO approved it and it was pushed. If not, it is only on the local branch `pqp/u11-work`, and `P=QP` is still at `9211754` (the inbox merge `37461a7` of 2026-11-29 plus docs). `main` has not moved (`8662305`); nothing goes into `main` outside a stage exit gate. The gate results for the candidate are written into the session log after the gates ran, so look at the end of `docs/sessions/2026-11-29-orch-auto-run2.md`.
- **Top item, for the owner: a lost boot RESYNC can make direct sends report success while the peer reads none, until a later resync.** Silent loss. The frozen specification allows it; no rule is broken. Measured in two simulated conversations (seeds 1005047 and 3002023: 78 and 83 sends in a row accepted, none read), found as 2 of 40,000 by a run of 10,000 conversations per cell on the old harness. Read: the status page row, `stages/03_verify/output/u11_resync_stall_trace.md` (section 7), the decisions entry "a lost boot RESYNC leaves one direction dead for hours" (items 6 to 8). **Nothing in the resync machine or the frozen m3 oracle is changed.** Candidates are measured in a throwaway worktree only. Re-freezing an oracle is the owner's decision.
- **In this candidate, beyond `9211754`:**
  - **U11-DRAIN-FIX, complete.** The acceptance drain switches loss off before its first reboot, never reboots a node to get a refused probe out, gives the probe phase up to 45 minutes of node time and reports the wait (`Stats::probe_wait_ms`). qa's failing tests first, the fix by the coder, qa's edge-case review, five pinned seeds. With it, the two seeds above end with no violation: the old drain lost the boot RESYNC itself. The state stays reachable from a RESYNC lost on the air.
  - **The capped cell, complete.** `cairn_accept::scenario::generate_capped(seed)` and `Step::Outage`: a sender reaches the send cap and recovers by the protocol alone. Seeds 1 to 8 and the other role pinned in `crates/cairn-accept/tests/u11_capped_cell.rs`. It runs with the crate's tests, not as a cell of `make accept`.
  - **The other model family's review of the inbox's edge-case tests, complete** (`stages/03_verify/output/inb_attack_review.md`): 6 of the 23 tests strengthened, 8 new tests, no defect found.
  - **Measurements and traces** under `stages/03_verify/output/`: `u11_c8b1_measurement.md` (the time for the capability gate to open over lossy cells; the resend schedule is not changed), `u11_resync_stall_trace.md`, `u11_drain_stall_trace.md`.
  - The status page, the README (an open-finding row for the silent loss), `stages/00_design/output/decisions.md` and the session log.

### Branches

| Branch | State |
|---|---|
| `P=QP` | The integration branch. `9211754` before this candidate. |
| `pqp/u11-work` | The lead's working branch; the merge candidate is one of its commits. Local unless pushed as `P=QP`. |
| `pqp/u11-drain`, `pqp/u11-cap` | Lanes of the two harness units. Their first commits (the failing tests) were pushed on 2026-11-29; everything on them is in the candidate by cherry-pick. Nothing more lands on them. |
| `pqp/inb-edge`, `pqp/u11-c8b1` | Lanes of the inbox test review and of two measurements; in the candidate by cherry-pick. Local only. |
| `pqp/o6l-3` | Lane of unit O6L-3, cut from `9211754`. In progress (see next units). Local only. |
| `pqp/inbox-followups`, `pqp/merge-trial`, `pqp/inbox-build` | Merged into `P=QP` on 2026-11-29. Pushed. |
| `pqp/dr2-driver`, `pqp/atk-inb`, `pqp/doc-nits` | Finished lanes of 2026-11-29; in `P=QP` by cherry-pick. Local only. |
| `archive/wt-agent-a4a491047eda7d68c`, `archive/wt-agent-ab92d08456e1ed0dd` | Pushed: unsaved worktree content. Do not merge. |
| `archive/wt-agent-a3574e730cda9a218` | **Local only**: old scratch JSON; gitleaks reports 2 false positives (a test name containing "key"), so it is never pushed and `make push-check` reports 2 leaks repo-wide while this local branch exists. Scan the pushed range with `gitleaks detect --log-opts="<old>..<new>"` instead. |

The lanes' worktrees, the worker cards and the gate logs live in the second run's session scratchpad, which a reboot can clear. Every commit is in this clone. Two of the worktrees there are detached throwaways for measurements (`wt-rcand`, `wt-mut`) and one for gates (`wt-gate`); nothing is ever committed in them.

### Next units, in order

1. **The design note for the owner on the lost boot RESYNC** (`stages/00_design/output/lost_boot_resync_note.md`; sections 1 to 5 drafted, not in the candidate). It needs the numbers of two coder cards: `U11-RESYNC-CANDIDATES` (R1 retransmit the last RESYNC until the peer is known to have it; R2 keep, not drop, a rule (g) trigger; R3 rule (g) as "move now"; time to heal and frames lost at 40% loss, with traffic and idle) and `U11-SILENT-DETECT` (whether each candidate removes the silent case or only shortens it; R1c "a boot is capped until acknowledged"; R4 "a RESYNC that announces the next block moves the receiver"; D, a refusal after a boot in the capability layer until the peer is known to read this side). The inbox's receipts do not help the sender: they never leave the receiver. Measurement only, temporary patches, nothing committed. The note goes out as docs through `ready-to-push`.
2. **Make the acceptance matrix see silent loss** (decisions entry on the lost boot RESYNC, item 7; test first): a count in every cell of user messages whose frame reached the peer and was never delivered; a drain over the lossy channels with a stated bound, kept out of `make accept` until the resync question is ruled, because it is expected to fail on the committed protocol.
3. **Repeat the 10,000-per-cell run on the fixed drain** (about 7 minutes a cell when the machine is free; `--base-seed 1000000` and so on, as in the session log). The exit gate's run is not passed until it is clean.
4. **O6L-3** (the bound of the list of owed discards; ruling in the same decisions entry, item 8): qa writes the failing tests on `pqp/o6l-3` against a test hook `hook_fill_owed_discards`; then an implementer; then qa's review.
5. **The rest of U11, the Stage 0 exit gate** (plan `docs/superpowers/plans/2026-11-25-p-eq-qp.md` line 50): held-out seeds, the planted-fault run, §16 vectors, a whole-branch deep-tier review (it must cover the HSR-1 class at the other `Output` pushes, measured not reproduced, and the R3R5-1/DR-5 precondition). `P=QP` into `main` is the owner's decision at that gate.
6. **G3 packet refresh**, now due (question 7, the hashes in `docs/g3/ARTIFACTS.md`, questions C1 to C8 and C-1 to C-4). Add: the silent-loss finding and its note; the reading of §7.6 rule (g); the reading of rule (e) (a capped side's first flagged RESYNC waits up to 60 s in the build); the R7-C8 resend-schedule question with the C8B-1 numbers; NIT-1 of the merge review.
7. The checker unit **I-U3** (an acceptance cell with the inbox on); it must map the INB-R-3 session guard's refusal to `Kept` (precondition recorded in decisions.md).

### Open and parked

- **The lost boot RESYNC (silent loss): OPEN, the owner's decision.** Above.
- **The stage exit gate's 10,000-per-cell run: not passed.** 2 of 40,000 on the old drain; not yet repeated on the fixed one.
- **O-6:** answered (Bobby via CTO), built, **not closed**. O6-R3-1 and O6-R3-2 are handled by the node-level list of owed discards (O6L, in `P=QP`). **O6-R3-3 is OPEN, not accepted:** the list is RAM, so a reboot before an owed discard is shown loses it. Also open, shown nowhere: a deletion, a replacing pairing or a promotion whose commit outcome is unknown (the store stopped); a row that did not load. All of these are to be closed, or accepted by the owner on the record, before the inbox is switched on.
- **Receipt-durable delivery is off by default** (O-1 unanswered). It must not be switched on before the items of this list are closed and I-U3 exists.
- **Kept open until the inbox is switched on** (the CTO's merge conditions of 2026-11-29): O6-R3-3; the unknown-outcome cases; a row that did not load; O6L-3 and O6L-4 (unit 4 above); the draft §8.6.6 erratum. Done since: the drain's reboot, and the different-family review of the inbox's edge-case tests.
- **Errata waiting for the next oracle re-freeze** (`stages/02_build/loop/inb/progress.md`): `docs/spec-drafts/v0.4/inbox.md` §8.6.6 still says the discard is shown before the deletion's commit (M1's draft half); the frozen oracle's comments describe the old `delete_session` API (N3).
- **Open readings for the human review:** §7.6 rule (g) "at the next block start" (a trigger that arrives in a block whose start already carried rule (g) is dropped by the build); §7.6 rule (e) "on becoming capped" (the build waits up to one 60 s gap). Neither is changed.
- **INB-R-1 / R68-1 (HSR-1 at the other `Output` pushes):** measured with five planted-stack units in three build modes, not reproduced; class open for U11 and G3.
- **Merge review NIT-1:** the short-window heap unit in `conformance/tests/m2_heap_scan.rs` matches "8 secret bytes then 8 zero bytes" only; scan for the 8-byte window itself or name the unit for its pattern.
- **Gate gaps, small:** the conformance targets `inb_attack` and `inb_edge` are run by hand; no gate target runs them. `cargo clippy --manifest-path conformance/Cargo.toml` exits 101 on old lints and is not part of the gate. `lossy_smoke_cells_reboot_only_on_power_loss` passes before and after the drain fix: it records an equality for 160 conversations and does not pin the fix (the pinned seeds do).
- **Worktrees:** 47 removable worktrees were listed for the owner (`docs/sessions/2026-11-29-worktrees-report.md`); the guard refuses the lead's removal; the owner runs his own script. The second run added its lane worktrees in its session scratchpad.
- **For the owner, small:** the wiki's sync script reports this machine under a different label from the one the owner's standing instructions name; nothing was changed. Commit authors in this repository carry a local host name in their address (not new: it is in the history before this run); changing it is the owner's git configuration, and rewriting pushed history is a force push, which is his decision.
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
- **Known open fault, read before testing over a lossy link:** a lost boot RESYNC can make direct sends report success while the peer reads none, until a later resync (the top item above).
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

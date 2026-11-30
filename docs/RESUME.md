# Resume prompt

When the owner opens Claude in this folder and says **"resume"**, this file is the whole brief. Act on it without asking questions first.

## Handoff 2026-11-29 night (orch-pqp auto runs; rewritten on 2026-11-30 after the first U11 merge): read this first

This section supersedes the status-block pointer in step 2 below for where the work stands. The logs are `docs/sessions/2026-11-29-orch-auto-r7c11.md` (first run) and `docs/sessions/2026-11-29-orch-auto-run2.md` (second run, the merge). Every ruling is at the end of `stages/00_design/output/decisions.md` (entries dated 2026-11-29, "2026-11-29 (night)" and "2026-11-29 (night, second run)"). Nothing here is a security claim: AI-written and AI-checked only, no human cryptographer, nothing audited, nothing run on a network or a radio.

### Where the work stands (written 2026-11-30, about 03:10 EST; the session log's last entries say where each in-work item ended)

- **`P=QP` is at `62be9e1`**, pushed on 2026-11-30 at 02:42 as a fast-forward from `9211754`, approved by the CTO after its own review (`stages/03_verify/output/2026-11-30-cto-candidate1-review.md`). It holds the drain fix, the capped cell (crate tests only), the other model family's review of the inbox's edge-case tests, and the pages of the silent-loss finding. No production crate changed. Gates on its code commit `12cf703`: `make verify`, `make conformance-done`, `make accept-smoke` exit 0. **The full `make accept` was not run on it.** `main` has not moved (`8662305`); nothing goes into `main` outside a stage exit gate.
- The commit that holds this text is docs only, on the branch `pqp/u11-docs`, cut from `62be9e1`. If `git branch -r --contains <that commit>` lists `origin/P=QP`, it was pushed.
- **Top item, for the owner: a lost boot RESYNC can make direct sends report success while the peer reads none, until a later resync.** Silent loss; the frozen specification allows it. **The design note for the owner's decision is written: `stages/00_design/output/lost_boot_resync_note.md`** (the finding, how it happens, what ends and bounds it, the measurements, six candidate changes and their combinations, measured in throwaway patches, the maintainer's recommendation, six decisions). In one line: of the candidates, only "after a boot, refuse sends until the peer has acknowledged a statement made after that boot" (D) removed the loss in every run; the maintainer recommends it, restricted to a boot (the patch measured is wider: it also refuses after the heal of a store rollback), with a repeat of the boot RESYNC, and recommends against the candidate it first expected to propose (R1c), which moves the loss to the peer. Under D's patch the frozen m3 oracle passes unchanged, and four tests of the capability oracle and one of the inbox oracle fail (protected conformance tests; the count for the restricted form is not measured yet), so D means changing and re-freezing those, which is the owner's gate. A second class was found on the way: a message that overtakes a RESYNC of its own sender (section 9.3 of the note); the first build of the gate's classes finds it in several conversations. Nothing in the resync machine or in a frozen oracle is changed.
- **The acceptance gate passes that loss today.** With the drain fixed, no run of `make accept-smoke` or `make accept` on `P=QP` reports it. **The CTO's conditions for the next code merge into `P=QP`** (2026-11-30): (1) a message that was accepted, reached the peer and was never read is a violation of the gate, and the runner has three outcomes: exit 0 clean; exit 1 for any other violation or any never-read case outside a known list; exit 3 when the only violations are known never-read cases, each printed with its class and a last line `OPEN OWNER RULING: silent loss, N messages in M conversations`. No flag turns it off, exit 3 is never read as a pass, a merge needs both suites at 0 or 3 with the printed counts, and a rise over the last merged figure blocks. When the owner rules and the fix lands, exit 3 goes in the same unit. (2) Print the probe wait per cell and set a bound from measurement; do not cite `make accept` as liveness evidence until then. (3) The capped cell joins `accept-smoke` and `accept`. (4) A README line (done).
- **Local only, not gated, not merged (candidate 2):** on `pqp/u11-work` beyond `62be9e1` and on the lane `pqp/u11-see`.
  - **O6L-3, complete** (four commits): the bound of the list of owed discards is checked where an entry is added; nine tests; reviewed by the team's tester, which is a session of the same model family as the build.
  - **U11-SEE, the count, built and reviewed**: `Stats::arrived_unread` counts messages that were accepted, reached the peer and were never delivered. First 50 conversations of each lossy smoke cell: 165 messages in 4 conversations at 40% bursty, 25 in 2 at 20% bursty, 1 in 1 at 20% independent, 0 at 40% independent. Eight review tests. The review's finding on the new `Step::Reboot` is ruled (a clean power cycle that leaves an armed fault armed) and built with U11-STRICT.
  - **U11-WAIT, built and reviewed**: one line per cell with the longest probe wait and the number over 60 s. The review found one wording point (a wait can reach the bound with both probes sent), corrected with U11-STRICT; its four tests were being adapted to the new runner.
  - **U11-STRICT, condition (1) above, built at 03:20, not yet committed or gated**: the tester's failing tests are on the lane (`f285a54`); the deep-tier build makes them pass; the tester's own run confirms the class of every case (over the four lossy smoke cells: 846 never-read messages in 38 of 800 conversations, 826 dead direction and 20 overtaken RESYNC). The tester's edge-case review of the runner was in work. After the lead's review and commit: the known list is generated from one run of each suite, then the gates.
- **The measurements of the candidates** are written up in `stages/03_verify/output/u11_resync_candidates.md` and `u11_silent_loss_candidates.md`. Three traces of candidate D are in the second page (its four refused first sends are D as built; its worse healing with no traffic is partly the measure and partly a direction that dies; the five conformance tests it fails; in two of them the refused send follows the heal of a store rollback, in one of those with no boot before it). A measurement of what is actually recommended (D at a boot only, with the repeat stopped by D's acknowledgement) was in work at 03:45 on 2026-11-30; if the page has no section "The recommended combination, measured", it was not finished. Their raw files (patches, result files, scripts) are not in the repository: they are in the ignored folder `stages/03_verify/output/experiments/private/u11_resync_candidates/` of the clone they were made in, and nowhere else.

### Branches

| Branch | State |
|---|---|
| `P=QP` | The integration branch, `62be9e1` (plus this docs commit if it was pushed). |
| `pqp/u11-docs` | Docs only, cut from `62be9e1`: the design note, the measurement pages, the CTO's review, this page. |
| `pqp/u11-work` | The lead's working branch: `62be9e1` plus candidate 2's commits. Local only. |
| `pqp/u11-see` | Lane of U11-SEE, U11-WAIT and U11-STRICT (all three change the runner). Local only unless pushed as an unmerged branch. |
| `pqp/o6l-3`, `pqp/u11-wait` | Lanes whose content is on `pqp/u11-work` (O6L-3) or on `pqp/u11-see` (the probe-wait tests). Local only. |
| `pqp/u11-drain`, `pqp/u11-cap` | Their first commits (the failing tests) were pushed on 2026-11-29; everything on them is in `P=QP` by cherry-pick. Nothing more lands on them. |
| `pqp/inb-edge`, `pqp/u11-c8b1` | In `P=QP` by cherry-pick. Local only. |
| `pqp/inbox-followups`, `pqp/merge-trial`, `pqp/inbox-build` | Merged into `P=QP` on 2026-11-29. Pushed. |
| `pqp/dr2-driver`, `pqp/atk-inb`, `pqp/doc-nits` | Finished lanes of 2026-11-29; in `P=QP` by cherry-pick. Local only. |
| `archive/wt-agent-a4a491047eda7d68c`, `archive/wt-agent-ab92d08456e1ed0dd` | Pushed: unsaved worktree content. Do not merge. |
| `archive/wt-agent-a3574e730cda9a218` | **Local only**: old scratch JSON; gitleaks reports 2 false positives (a test name containing "key"), so it is never pushed and `make push-check` reports 2 leaks repo-wide while this local branch exists. Scan the pushed range with `gitleaks detect --log-opts="<old>..<new>"` instead. |

The lanes' worktrees, the worker cards and the gate logs live in the second run's session scratchpad, which a reboot can clear. Every commit is in this clone. Detached throwaways there (`wt-rcand`, `wt-mut`, `wt-gate`) never hold a commit.

### Next units, in order

1. **The owner reads the design note and decides** (six decisions, section 12 of the note). Nothing in the protocol changes before that. Re-freezing the specification or a frozen oracle is the owner's gate.
2. **Finish U11-STRICT** (condition (1)): the lead's review and the commit of the build and of the tester's corrected tests on `pqp/u11-see` (if the lane's head is still `f285a54`, the build is uncommitted in the session's scratch worktree and may be lost: rebuild from the brief in the session log and the tests); the tester's edge-case review of the runner. Then the lead regenerates `crates/cairn-accept/known_unread.txt` from `accept --suite smoke` and `accept --suite accept` under the machine lock and commits it as data.
3. **Gate and merge candidate 2**: `make verify` and `make conformance-done` at exit 0, and both suites at exit 0 or 3 with the printed counts in the push request.
4. **Condition (3): the capped cell as a cell of both suites**, test first. **Condition (2): the bound of the probe wait**, set from the first full run that prints it.
5. **Repeat the 10,000-per-cell run** on the fixed drain with the three-outcome runner (about 7 minutes a cell when the machine is free; `--base-seed 1000000` and so on). The exit gate's run is not passed.
6. **The rest of U11, the Stage 0 exit gate** (plan `docs/superpowers/plans/2026-11-25-p-eq-qp.md` line 50): held-out seeds, the planted-fault run, §16 vectors, a whole-branch deep-tier review (it must cover the HSR-1 class at the other `Output` pushes, measured not reproduced, and the R3R5-1/DR-5 precondition). `P=QP` into `main` is the owner's decision at that gate.
7. **G3 packet refresh**, now due (question 7, the hashes in `docs/g3/ARTIFACTS.md`, questions C1 to C8 and C-1 to C-4). Add: the silent-loss finding and its note; the reading of §7.6 rule (g); the reading of rule (e) (a capped side's first flagged RESYNC waits up to 60 s in the build); the R7-C8 resend-schedule question with the C8B-1 numbers; NIT-1 of the merge review.
8. The checker unit **I-U3** (an acceptance cell with the inbox on); it must map the INB-R-3 session guard's refusal to `Kept` (precondition recorded in decisions.md).

### Open and parked

- **The lost boot RESYNC (silent loss): OPEN, the owner's decision.** Above.
- **The stage exit gate's 10,000-per-cell run: not passed.** 2 of 40,000 on the old drain; not repeated on the fixed one, which no longer shows those two at all (the CTO's major finding: the count must first become a violation of the gate).
- **Reviews since 2026-11-30 01:43 are by sessions of one model family** (the team's tester became a Claude session on the owner's word). They are not counted as cross-family reviews: O6L-3, U11-SEE, U11-WAIT, U11-STRICT, the review of the first merge candidate and the fact checks of the design note. A different-family review of these is an open named item for the owner.
- **O-6:** answered (Bobby via CTO), built, **not closed**. O6-R3-1 and O6-R3-2 are handled by the node-level list of owed discards (O6L, in `P=QP`). **O6-R3-3 is OPEN, not accepted:** the list is RAM, so a reboot before an owed discard is shown loses it. Also open, shown nowhere: a deletion, a replacing pairing or a promotion whose commit outcome is unknown (the store stopped); a row that did not load. All of these are to be closed, or accepted by the owner on the record, before the inbox is switched on.
- **Receipt-durable delivery is off by default** (O-1 unanswered). It must not be switched on before the items of this list are closed and I-U3 exists.
- **Kept open until the inbox is switched on** (the CTO's merge conditions of 2026-11-29): O6-R3-3; the unknown-outcome cases; a row that did not load; O6L-3 and O6L-4 (built on `pqp/u11-work`, not merged); the draft §8.6.6 erratum. Done since: the drain's reboot, and the different-family review of the inbox's edge-case tests.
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

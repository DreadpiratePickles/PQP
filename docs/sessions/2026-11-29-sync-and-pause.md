# Session 2026-11-29: sync, push what was unpushed, git record in the wiki, pause

Session pqp-04 on this Mac (wiki label machine-72f39e3e). It continues `docs/sessions/2026-11-25-reimagine-internet.md`, whose last entry is pull request 55. Nothing here is a security claim: the work is AI-written and AI-checked only, and no human cryptographer has reviewed it.

## Owner instructions (chat, 2026-11-29)

- "yes sync up and keep going, but from now you can keep pushing and merging to my github but i also want you to maintain the local repository and maintain a repository of all git stuff in my wiki in a new folder called git, so push whatever hasnt been pushed and pause and make me a report of whats done so far, so then we can make a new sesssion to avoid context rot"
- "so after you push and merge to the local wiki/git folder then you can pause and make yourself a resume prompt with a report of what has been done so far"

The standing push and merge grant is recorded in `stages/00_design/output/decisions.md` (2026-11-21, 2026-11-25). It is unchanged, and so is the rule that `main` receives `P=QP` only at a stage exit gate. Today's message extends the grant to maintaining the local clone and the wiki record.

## What this session did

- **Found that the work had moved on without it.** While this session was paused, a session on the other machine merged pull requests 56 to 69 into `P=QP` (2026-11-27 and 2026-11-28). See `docs/sessions/2026-11-27-resume-u5-build.md` and `docs/sessions/2026-11-28-internet-path.md`. Its round 3 of the C8 oracle replaced this session's round 3, which was never pushed.
- **Checked every local branch and worktree for unpushed work.**
  - Every local branch's commits are reachable from `origin`. The branches git shows as "ahead" (`fix/m1-store`, `fix/m1-store-rulings`, `oracle/m1-rulings-2`, `pqp/u5-design`) have their tips already merged into `main` or `P=QP`.
  - The only unpushed work was the uncommitted round-3 edits in worktree `agent-acf09e527533f8d72` (11 files). They were committed to `archive/u5-round3-superseded` (`5302aa1`), scanned with gitleaks (no leaks) and pushed.
  - That branch is superseded by pull request 56: do not merge it.
  - Three other worktrees hold only scratch folders, or a review file identical to the one on `P=QP`.
- **Maintained the local clone.**
  - `git worktree prune` removed two entries whose folders no longer exist.
  - The main checkout is on `P=QP`, fast-forwarded to `26d5e92`. `main` is fast-forwarded to `8662305`.
  - `pqp/u7-fixes-impl` and `docs/public-face` were fast-forwarded. `fix/m1-store` has diverged from its remote and was left as it is: its commits are all on `origin`, and a force push is the owner's.
- **Created the wiki record `~/Documents/wiki/git/`.**
  - Contents: the folder `git/pqp/` (on the owner's later word, "make a new pqp folder in the git folder in wiki"), holding `README.md` (remote, branch model, tips, what is unpushed, the work in flight), `pull-requests.md`, `branches.md`, `log.md` and `report-2026-11-29.md` (this report and the resume prompt). The first draft, `git/PQP.md`, is kept as a pointer, because the vault never deletes a file.
  - Session gandalf-d2 was building the same folder at the same moment. This session overwrote its `README.md` once by mistake, then asked it by message to write the file back. It did, with a PQP row.
  - From now on this repository's agent edits only the folder `git/pqp/` and its log `git/pqp/log.md` (the shared `git/log.md` became a pointer when each repository got its own folder).
- **GitHub-like repository in the wiki** (owner's later word: "each folder in /wiki/git to act like the online github with lightweight repositories without dependencies and treat it just like pushing and merging to github").
  - The owner chose two options: "Also sync via obsidian" and "Full history, no build/deps".
  - `~/Documents/wiki/git/pqp/pqp.git` is a bare repository, added to this clone as the remote `wiki`. All 123 GitHub branches were pushed to it with identical tips; `fsck` is clean; it is 6.8 MB.
  - Its settings: `gc.auto=0`, `receive.unpackLimit=1`, `transfer.unpackLimit=1`, `receive.denyNonFastForwards=true`, no sample hooks.
  - The wiki sync now lets files inside `git/<name>/<name>.git/` be up to 50 MB. Four new tests; 30 of 30 sync tests pass.
  - The wiki's `AGENTS.md` invariants 3 and 4 name the exception, recorded as wiki decision `knowledge/decisions/0007-git-folder-repositories.md`.
  - The gandalf and totem sessions were told to do the same, then write their resume prompts and stop.
- **Blocked: needs a human. CI is red for every pull request into `P=QP`.**
  - A RustSec advisory, RUSTSEC-2026-0620 ("Scalar Multiplication Arithmetic Bug in AVX-512 Backend", `curve25519-dalek` 5.0.0, which `ed25519-dalek` 3.0.0 and `x25519-dalek` 3.0.0 pull in), makes `cargo deny` report `advisories FAILED` in `make verify`.
  - Pull request 70, docs only, failed `verify` for that reason alone (run 46322158597) and is left open, not merged.
  - The advisory names no fixed version. It affects only the AVX-512 backend, which is chosen by `--cfg curve25519_dalek_backend="avx512"` or by building with `target_feature=+avx512ifma,+avx512vl` or `-C target-cpu=native` on an AVX-512 machine. This repository sets none of these: no match in `.cargo`, the `Makefile` or `.github`. The product target, riscv32imac, has no AVX-512.
  - Whether to record an ignore for the advisory in the `cargo deny` configuration, or to wait for a fixed release, is the owner's decision. An ignore weakens the gate, and "not affected" is a security claim.
- **No pull request was merged into `P=QP` today.**

## State of `P=QP` at `26d5e92`

**Merged** (from the logs of 2026-11-27 and 2026-11-28; this session did not re-run their gates):

- **Stage 0 units:** U1, U2, U3, U4, U5 (R7-C8, pull request 56; its slice review in pull request 60), U6, U7, U8, U9 and U10. U11, the exit gate, is not done.
- **Stage 1, the internet slice:**
  - Design and ruling R7-C10 (59).
  - The per-frame receive disposition (62, review 63).
  - The mailbox and relay crates and the fifth acceptance cell `internet-basic` (64).
  - Review fixes S1B-5 to S1B-13 (67).
- **Heap-scan defect HSR-1, fixed for boot (68).**
- **The design of receipt-durable delivery, R7-C11 (66).**

**Held-out runs of `internet-basic`** had no violation and delivered nothing twice:

| Conversations | Sent | Delivered |
|---|---|---|
| 600 | 43,204 | 42,976 |
| 400 | 29,798 | 29,665 |

Every message lost in those runs was lost at a power cut during its receipt's commit.

**In flight on the other machine, not merged.** The last commits date from 2026-11-28; whether that session is still running is unknown.

- Branches: `pqp/inbox-design`, `pqp/review-inbox-design`, `pqp/inbox-oracle`, `pqp/inbox-oracle-r2`, `pqp/inbox-build`.
- Build progress: 39 units done and 2 blocked by finding B1, the oracle checking `AuditEvent::RecordSealed`, which the core never emits. Oracle round 2 (`febae31`) makes correction B1.
- The build's last `make verify` stopped on a full disk. This Mac has 68 GB free (93% used).

**Open findings** (detail in the log of 2026-11-28 and `docs/status.md`):

- HSR-1's pattern at the node's other `Output` pushes is neither measured nor fixed, and B2 adds to it.
- Pull requests 67 and 68 have not been reviewed by a second session.
- Seed 900007 counts one data frame as lost at commit while its message is counted as delivered.
- About 0.5% of messages are lost at a power cut during receipt. R7-C11 is the fix.
- C8B-1, a slow capability exchange over a lossy carrier with no pairing link, has no ruling.

**Owner items:**

- Send the G3 review packet. Its question 7 and the hashes in `docs/g3/ARTIFACTS.md` need refreshing again after U5. The Stage 1 questions C1 to C8 and the inbox questions C-1 to C-4 should be added.
- R7-C9 item 7: outbox bodies are readable from a seized device.
- R7-C9 item 9: the boot order departs from spec line 602.
- Loopback sockets for a two-process demo (O1 of the Stage 1 design note).
- Whether the product build switches receipt-durable delivery on (O-1 of `inbox_design.md`), and the other owner items of the two notes.
- The open pull request 34 (wallet adapters), parked.

## Resume prompt for the next session

Paste this to start the next session:

> Resume Cairn on `P=QP`.
>
> 1. **Read first:** the rulebook (CLAUDE.md rule 1), `~/Documents/wiki/agent_os/handoff.md`, the repository's `CLAUDE.md` and `docs/RESUME.md`. Then `docs/sessions/2026-11-29-sync-and-pause.md`, `docs/sessions/2026-11-28-internet-path.md` and `~/Documents/wiki/git/pqp/README.md`.
> 2. **Sync:** run `git fetch --prune`, fast-forward the local `P=QP` and `main`, and run `git worktree prune`. RUSTSEC-2026-0620 is settled: ignored in `deny.toml` on my instruction of 2026-11-29 (decisions.md). Merge pull request 70 once its CI is green. This Mac owns R7-C11; do not ask again.
> 3. **Finish R7-C11:**
>    - Merge `pqp/inbox-oracle-r2` (correction B1) into `pqp/inbox-build`.
>    - Close the two blocked units, then run `make verify` and `make conformance-done` once each, in the background.
>    - Then the slice review on the deep tier, then a pull request into `P=QP`, merged on green CI.
> 4. **Then, in order:**
>    1. A second-session review of pull requests 67 and 68.
>    2. HSR-1 at every other `Output` push (`on_carrier`, `tick`, `send`, the wiring, `install_scrubbed`) and B2: measure first, then fix.
>    3. Trace seed 900007.
>    4. Refresh the G3 packet: question 7, the hashes, and the questions C1 to C8 and C-1 to C-4.
>    5. U11, the Stage 0 exit gate: `make accept` at 10,000 per cell, held-out seeds, planted faults, §16 vectors, a whole-branch review, the acceptance drain's reboot, a cell that reaches the cap, and a measurement of C8B-1.
>    6. Only then merge `P=QP` into `main`.
> 5. **Standing rules:**
>    - Push and merge to GitHub without asking. After each one, push the same branches to the remote `wiki` (`~/Documents/wiki/git/pqp/pqp.git`), as `refs/remotes/origin/<b>:refs/heads/<b>`, skipping `origin/HEAD`. Force pushes, releases, publishing, spending, security claims, the frozen spec and `tests/vectors/` stay mine.
>    - After every push or merge, update only the folder `~/Documents/wiki/git/pqp/`, append a row to `~/Documents/wiki/git/pqp/log.md`, and run `python3 ~/Documents/wiki/scripts/sync/wiki_sync.py`. Session gandalf-d2 keeps `git/gandalf/` and owns `git/README.md`; do not edit them.
>    - Every agent gets an explicit model: Opus for security work and reviews, Sonnet for mechanical work. At most six agents at once. Each agent uses its own scratch folder. Agents run `make verify` once, in the background, and never poll.
>    - Keep the session log under `docs/sessions/` as you go.

## Owner's answers, 2026-11-29 (late)

- Chat: "this mac owns it, keep going and ignore just keep going, record those and save the answers and stop there im going to start a new session".
- **RUSTSEC-2026-0620:** ignored in `deny.toml` with its reason; `cargo deny check advisories` reports `advisories ok`. Recorded in `stages/00_design/output/decisions.md` (2026-11-29). The ignore is the owner's decision; it goes when a fixed `curve25519-dalek` release exists.
- **R7-C11 owner:** this Mac. The branches `pqp/inbox-build` (`5bc0b37`) and `pqp/inbox-oracle-r2` (`ee5965d`, contains `febae31`) have not moved since 2026-11-28.
- The resume prompt above was updated: step 2 no longer asks, step 3 is unconditional.
- Session stopped here on the owner's word; the next session starts from the resume prompt.

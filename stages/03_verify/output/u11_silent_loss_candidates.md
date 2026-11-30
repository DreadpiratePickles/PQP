# U11: the open-gate silent loss: which candidates remove it, and can the sender be told (card U11-SILENT-DETECT)

Status: measurement only, 2026-11-30. Written by the coder (Claude) in the detached throwaway worktree `wt-rcand` at `c144b89`, which has the committed (old) drain. Every candidate is a temporary patch in the coder's scratch folder (`` below). Nothing is committed, no branch exists, and `resync/` and every frozen oracle are unchanged in every real checkout. The figures come from the acceptance harness's `cairn-sim` channel. Nothing here is a security claim.

The patches, programs and raw results are the run's result files, in the coder's scratch folder (not in the repository, not durable); below they are named by bare file name. Patches are named `*.patch`. The candidates R1L, R1F, R2, R3 and the measuring definitions are in `stages/03_verify/output/u11_resync_candidates.md` (written alongside this, untracked).

**The case.**
- A side boots: its chain jumps to the leased block, two or more past the peer's b.
- Its boot RESYNC is lost.
- Its capability gate is open: `acked > 0` (`caps.rs:324`), stored and older than the boot.
- So `Node::send` returns success for a message the peer drops as NoTag.

"Accepted and unreadable" below counts such frames that reached the peer and were dropped as NoTag, first arrival of each digest, whose seal came from an accepted `Node::send` (the driver's `rc_user_lost`). Frames lost on the air are not counted. They would have been unreadable too, but the harness cannot tell.

## B1. Do the R7-C11 receipts give the sender anything? No (the lead's reading confirmed, with one precision)

- **Nothing of a receipt is sent.** Every R7-C11 commit point is on the receiver: draft `docs/spec-drafts/v0.4/inbox.md` §8.6.3 items 1 to 6, lines 57 to 66.
  - Receipt (item 1) is the receiver's own hot commit.
  - Release (items 2 and 3) is an output to the receiver's platform, `Received { peer, id, body }`.
  - `kept(id)` (item 4) "commits nothing" and is a local platform signal.
  - Removal (item 6) is a later local commit.
- **The identifier never travels.** Line 53: "The identifier is computed by the receiver and never carried by any frame, statement, mailbox message or carrier."
- **The code has no path back.** `session/receive.rs:41` `Received` carries:
  - body, opened, accepted, promoted, trials;
  - the §7.6 rules owed, `cap_released` and `k06`.
  
  It carries no frame. `session/inbox.rs` holds and releases the body locally (`held_release`, line 254). The only frames a receipt can cause are those §7.6 and §7.8 already owe: a RESYNC reply, or a statement answer.
- **The withdrawn acknowledgement.** The draft's status line (line 3) says round 2 removed "round 1's acknowledgement, capacity and full-inbox row I-01", now kept in `inbox_design.md` section 13.
  - The precision: that acknowledgement was the **application's** acknowledgement to its own node, "an explicit acknowledgement commit" (`inbox_design.md` line 704). It was never a message to the sender either.
  - Section 13's open problem INB-3 (line 709) says it outright: "the sender is told nothing".
  - So no version of the inbox, withdrawn or current, tells the sender that the peer read a frame.

## The candidates added on this card

### D: a boot's user sends wait for the peer's acknowledgement of a statement sent after that boot (`D-boot-generation-gate.patch`)

The capability layer only: `crates/cairn-core/src/session/statement.rs`, three hunks. No change to `resync/`, the node, a frame, a field or the record layout.

- **What a boot does.** `restate_at_load` (`load.rs:91`, called once per load after `boot()`) now states `own_generation + 1` at every load of a full session whose generation is above 0, whether or not the profile's fields changed. Today it does so only when they changed.
  - The new generation is in RAM. The next commit writes it, and the commit that seals the statement does so at the latest.
- **What is stored.**
  - `own_generation` is the existing stored u32 (`caps.rs`, `CapsState`). Its value now rises by one per boot; its format is unchanged.
  - `acked` and `own` are unchanged.
  - Nothing new is stored and no stored layout changes.
- **What is RAM.** Nothing new. The "unconfirmed" mark is derived: `owed()` = `acked < own_generation` (`caps.rs:317`), which is already the predicate that makes a statement due and sets `wants_ack` (`caps.rs:349`).
- **The gate.**
  - `caps_send_check` (the K-09 refusal of a user send, `statement.rs:126`) and `max_user_body` now refuse while `!send_open() || owed()`, where today they refuse on `!send_open()` alone.
  - A direct send is refused with `CoreError::Capability(K09)`, loud.
  - `note_gated_send` (C8O-23) makes the owed statement due at the next tick, so the refusal itself speeds the confirmation.
  - An outbox message waits, since the outbox retries a K-09.
- **What clears the mark.** The peer's statement with `ack_generation` = the new generation (`caps.rs:459`: `acked` rises when `ack_generation <= own_generation && > acked`).
  - That value can come only from a statement in which the peer read generation g + 1.
  - g + 1 first exists in this boot's RAM and is committed before any frame carrying it leaves (commit before release).
  - So the peer read a frame this side sealed after the boot, at this boot's position.
  - Neither "any authenticated frame" nor a statement the peer sends anyway can carry it, because the peer's `ack_generation` stays at g until it reads g + 1.
- **A peer on today's build.**
  - It sees a statement with a higher generation and unchanged fields. Draft §7.8.5 step 4 (`caps.rs:455`) accepts it, and it acknowledges it as for any change.
  - Its own-rollback step (`caps.rs:421`) cannot fire, because `ack_generation` never exceeds our stored generation.
  - No change is needed at the peer, and no frame type or field is added. The cost is one statement exchange per boot: two frames when nothing is lost.
- **Built limit.** The stored generation runs out after 2^32 - 1 boots (K-08, `restate_at_load`), against today's 2^32 - 1 profile changes.

### R1c: a boot is capped until acknowledged (`R1c-boot-capped-until-acked.patch`)

`session/statement.rs`, `send.rs`, `sync.rs` and `compose.rs`. No change to `resync/`, the node or any stored value.

- **Entering.** At load, when the boot decision (`boot_resync`, `DecisionPoint::Load`) is a fresh RESYNC owed under rule (a), the decision is sealed with `capped: true`, so the boot RESYNC carries flags 0x01.
  - If a frame was sealed, the session records in RAM (`CapsRam`): the boot block `r1c_block` (= `send_resync.announced`), the sending epoch `r1c_epoch` and a retransmission clock.
- **Pending** while all of these hold:
  - `r1c_block` ≠ 0;
  - the sending epoch is still `r1c_epoch`;
  - A + 1 < `r1c_block`, where A is `send_resync.acked`, the peer's report as RESYNCs raise it.
  - This is the card's exit rule: a RESYNC from the peer reporting at or beyond the boot block minus 1 for the current sending epoch.
- **While pending** (what "capped" does today, copied):
  - `Session::send` returns `CoreError::Capped`, as `MessageGate::Capped` does (`send.rs:51`). The node keeps no copy (`node.rs:21`: no queue in Phase 1), and an outbox keeps the message.
  - The statement poll releases nothing (`statement.rs:331`, the `may_send` test now also needs `!r1c_pending()`), as a capped session's does.
  - Every RESYNC sealed while pending is flagged 0x01 (`seal_resync`).
  - The last RESYNC F goes again byte-identically at 60 s. This is the carrier's pacing, `NodeConfig::capped_resync_gap_ms`'s default (`node.rs:145`), because the node's own pacing test uses `view().capped`, which R1c does not set. The capped path already retransmits when the side is capped in the frozen sense too.
- **The peer** answers under rule (f): a flagged fresh RESYNC owes the reply (`window.rs:199`); a flagged retransmission (reopened kept) owes it when the reply limiter allows (`window.rs:133`). The reply is the peer's RESYNC, whose report raises A.
- **Leaving.** The first pending check that finds A + 1 ≥ `r1c_block`, or a new sending epoch. The marks are RAM; a reboot starts a new state.
- **What could not be avoided.**
  - Three RAM fields.
  - The flag on the boot RESYNC: frozen §7.6 flags a RESYNC only for a capped sender, and this side is not capped by the frozen definition (`is_capped` is position-based, `resync/sender.rs:206`).
  - A peer on today's build reads the flag as §7.6 says: a capped sender asks for a reply.

### R4: a RESYNC announcing b + 1 moves the receiver (`R4-receiver-moves-on-next-block.patch`)

- On accepting a fresh RESYNC with j' = b + 1 in the receive chain's epoch, the receiver sets b := j' exactly as an entry of block b + 1 does (§7.5, `RecvChain::advance_block`). The unused entries of block b become skipped keys under the existing cap.
- **Outside the session files:** `advance_block` is private to `crates/cairn-core/src/chain/recv.rs`, so the patch adds one `pub(crate)` wrapper there (`r4_step`, 7 lines). The RESYNC-candidates card listed only `session/*.rs`, `caps.rs` and `driver.rs`; this card names no files for R4. I flag it rather than leave it unsaid.
- **A first version was a no-op**, kept as `R4-noop-first-attempt.patch`, not measured as R4. It passed j' through `RecvChain::jump_to`, which returns without moving when `block <= b + 1` (`chain/recv.rs:233`). Its runs equalled S0; they are discarded, and every R4 figure below is from the fixed patch.

### R1c-a: R1c with the exit at the block announced now (`R1c-a-boot-capped-until-current-a.patch`)

- **The gap in R1c.** Measuring R1c as the card wrote it showed a hole in its own exit rule.
  - While pending, the booted side may seal further RESYNCs: rule (f) replies, rule (g). Each moves a past the boot block.
  - "A report at or beyond the boot block minus 1" then releases sends whose block the peer cannot read.
- **The change.** R1c-a leaves when A + 1 ≥ max(a, boot block), the current announced block, in the boot's epoch. Otherwise it is identical to R1c.

## How it was measured

- **Binary recipe.** As in the candidates note, through a second runner, `rc2.rs`. Its arguments are the label, the loss %, bursty 0/1, and the seeds or a range.
- **The probe and the driver.** The core probe is extended by two read-only slots: the sending chain's A and a (`measuring-sd-core-probe.patch`). The driver patch (`measuring-sd-driver.patch`) adds:
  - `RC_COUNT`: counts only, on the committed drain, for the two named seeds "as they run on the committed harness";
  - `RC_BOOTLOG`: after each reboot, the time and ticks until the peer acknowledged this boot's generation (`acked >= own_generation`, D's wait) and until the peer's report covered the block announced at boot (A + 1 ≥ a, R1c's wait);
  - statement frames: non-RESYNC frames sealed by a call other than a send, with their airtime.
- **Waits.** Boots whose condition never held before the next reboot or the run's end are not in the wait statistics (n is given). Waits are from the moment of the reboot.
- **Builds and runs.** `build2.sh` builds 15 candidate binaries, each the core probe plus the listed patches over `c144b89`. The runs are `runs2.cmds` and `cmds/*.sh`, under the machine lock. The outputs:
  - `p_<cand>_<mode>_<loss>_<bursty>.csv`;
  - `boot_*.log`;
  - `seedA_<cand>_<seed>.csv`;
  - the tables `partA.md`, `table2.md`, `table3.md` and `table4.md` (summaries by `summ2.py` and `boots.py`).
- **The S0 cross-check.** S0 on `RC_COUNT` reproduces the lead's two seeds exactly: 78 and 83 accepted-and-unreadable sends, 1 violation each.

## Part A. Does each candidate remove the case? Counts of user sends accepted and unreadable

- **The seeds** run with traffic on the committed drain.
- **The cells** are the two 40% smoke cells in traffic mode. Each gives mean per conversation / worst / conversations with any.
- **The last column** is the idle mode's total (conversations), all from the scripted part.
- **Sources.**
  - The table is `partA.md`, regenerated at the end of the run from the complete result files: for S0, R1L, R1F, R2, R3, R1L+R2 and R2+R3 the first card's `out_<cand>_<mode>.csv`; for the others `p_<cand>_<mode>_40_<bursty>.csv`; and `seedA_<cand>_<seed>.csv`.
  - A first version of `partA.md` (kept as `partA_partial_superseded.md`) was computed while the R1c-a run was still writing its files. It gave R1c-a 0.09 / 6 / 3 and 0.48 / 27 / 7, which is wrong.
  - The complete files give 0.18 / 14 / 5 (36 frames) and 0.47 / 27 / 10 (94 frames), as `table4.md` (R1c-a's full summary) does. No other row changed between the two versions.

| Candidate | Removes the case? | 1005047 | 3002023 | 40% independent | 40% bursty | idle, independent / bursty |
|---|---|---|---|---|---|---|
| S0 | no | 78 | 83 | 1.08 / 169 / 6 | 4.34 / 129 / 25 | 20 (5) / 102 (22) |
| R1L | no, shortens | 9 | 14 | 0.18 / 25 / 6 | 0.66 / 24 / 24 | 20 (5) / 102 (22) |
| R1F | no, shortens | 9 | 14 | 0.12 / 15 / 6 | 0.53 / 21 / 24 | 20 (5) / 102 (22) |
| R2 | no | 78 | 83 | 0.97 / 146 / 6 | 3.50 / 114 / 25 | 20 (5) / 102 (22) |
| R3 | no | 78 | 83 | 0.81 / 118 / 6 | 2.73 / 130 / 25 | 20 (5) / 95 (22) |
| R1L+R2 | no, shortens | 9 | 14 | as R1L | as R1L | as R1L |
| R2+R3 | no | 78 | 83 | 0.53 / 61 / 6 | 2.17 / 68 / 25 | 20 (5) / 95 (22) |
| R4 | no; one lost boot RESYNC after a received one only | **0** | 83 | 0.87 / 169 / 3 | 3.38 / 129 / 20 | 15 (2) / 71 (18) |
| R1c (card's exit) | no; moves it to the peer | **0** | **0** | 1.83 / 98 / **30** | 1.64 / 136 / 27 | 180 (20) / 113 (13) |
| R1c-a | no; moves it to the peer | **0** | **0** | 0.18 / 14 / 5 | 0.47 / 27 / 10 | 14 (2) / 41 (4) |
| R1c+R4 | no | 0 | 0 | 0.57 / 29 / 15 | 1.90 / 136 / 25 | 63 (8) / 104 (11) |
| **D** | **yes, in every run measured** | **0** | **0** | **0 / 0 / 0** | **0 / 0 / 0** | **0 / 0** |
| D+R1L | yes, measured | 0 | 0 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 |
| R1c+D | no (the peer's side) | 0 | 0 | 0.08 / 11 / 4 | 0.12 / 9 / 6 | 11 (1) / 0 |

**The reasons, from the code.**
- **S0, R2, R3, R2+R3.**
  - The gate is `send_open()` = `acked > 0` (`caps.rs:324`): stored, from before the boot. `Session::send` checks it and the frozen `resync::gate`, which is about the send cap and spent entries (`send.rs:42-52`).
  - Nothing ties a send to the peer's reading of this side's current position. R2 and R3 change only when rule (g) acts, and (g) needs a report from the peer.
- **R1 (L, F).**
  - Sends are not held. F goes again until A + 1 ≥ a, and every send in between is sealed at a position the peer cannot open until a copy of F lands. That is 9 and 14 sends in the two seeds: the 60 s to the first copy, and more when a copy is lost.
- **R4.**
  - Moves the receiver on j' = b + 1, so after one received boot RESYNC a second lost one is still inside the look-ahead.
  - **The reading of the two seeds is right**, from the lead's event list (`old-drain-events.log`, the lead's run of the seed, not in the repository):
    - in 1005047, I read R's counter 0 (b = 0) and accepted R's RESYNC for block 1 (= b + 1, so b stayed 0);
    - R's boot RESYNC for block 2 was lost, and block 2 is b + 2. Under R4 the first RESYNC sets b = 1, and block 2 is b + 1: 0 lost.
    - In 3002023 the first boot RESYNC is already lost, so R4 has nothing to act on: 83, as S0.
  - Two lost boot RESYNCs in a row (or a boot RESYNC lost and no received RESYNC before it) still kill the direction (reasoning from the patch; the cells show the count, not each path).
- **R1c, R1c-a.**
  - The booted side's own sends are refused (`CoreError::Capped`) until the peer's report covers the boot block (R1c) or the current a (R1c-a). On both seeds this is 0.
  - **But the case moves to the peer.**
    - The booted side's flagged F, sent again every 60 s, owes a rule (f) reply at the peer (limited by its reply limiter).
    - Each reply is a fresh RESYNC, and a reply decided mid-block takes the next block (`fresh_block`, G5). So every reply moves the replier one block on.
    - When two replies in a row are lost, the replier's next block is b + 2 at the booted side: the replier's direction is dead.
    - The replier did not boot, so its gate stays open: its sends are accepted and unreadable.
  - Per-conversation listing (`boot_<cand>_traffic_40_<bursty>.log` against the complete `p_` files): the losing side is the one that was not in the boot state while its peer waited in 12 of R1c-a's 15 conversations with any loss (4 of 5 independent, 8 of 10 bursty), and in 9 of R1c+D's 10 (3 of 4, 6 of 6).
  - The others are not traced:
    - R1c-a 3191 (both sides waited, side 0 lost 11);
    - R1c-a 4056 (the booted side itself lost 6);
    - R1c-a 4102 (no wait on either side, 27 lost);
    - R1c+D 3191.
  - (The page first said "9 of 11" and "10 of 11": a listing made from R1c-a's partial files, and a miscount for R1c+D. Corrected here from the complete files.)
  - R1c with the card's exit (boot block) also lets the booted side go while a has moved past the boot block; that is the larger part of its 367 / 328.
- **D** (the argument is reasoning from the code; the measurement is the table).
  - A user send is refused (K-09) until the peer acknowledged a statement generation that exists only since this boot. The peer can only acknowledge it after opening a frame this side sealed at its post-boot position, and that position does not change before the gate opens.
  - The case is gone for the side that booted. The peer's direction is not touched by D (D sends no RESYNC), so D does not create the R1c replier case.
  - Measured 0 in every run, both seeds, all cells and modes, loss 0, 20 and 40.

## Part B2. Candidate D: the measured cost

**The wait after each boot until sends are accepted again** (D's `BOOTWAIT gen`; n = boots that confirmed before the next reboot or the end). Polls are the harness's ticks, at 1 s steps after a reboot.

| Loss, traffic | D alone: median / p99 / worst | D + R1L: median / p99 / worst |
|---|---|---|
| 0 % (healthy pair, n = 460) | 1 s / 2 s / 3 s; **2 / 3 / 4 polls** | (not run) |
| 20 % independent (n = 427) | 1 s / 184 s / 25.7 min | 1 s / 163 s / 241 s |
| 40 % independent (n = 372) | 3 s / 135 min / 142 min | 3 s / 15.0 min / 32.4 min |
| 40 % bursty (n = 385) | 3 s / 129 min / 235 min | 3 s / 15.0 min / 29.2 min |

- D alone does not heal anything. While the boot RESYNC is lost the statements of this boot are unreadable too, so the gate stays shut until a resync heals the direction. With R1L the healing comes from F's retransmission.
- **Statement frames and airtime** per conversation over the whole run, traffic. D's extra cost is one statement exchange per boot, and the K-09 refusals (C8O-23) make the owed statement due.

  | Cell | S0 | D | D + R1L |
  |---|---|---|---|
  | 0 % | 1.5 frames, 0.5 s | 7.3, 2.6 s | (not run) |
  | 20 % independent | 1.6, 0.5 s | 8.2, 2.9 s | 7.8, 2.7 s |
  | 40 % independent | 3.9, 1.5 s | 16.4, 6.4 s | 9.9, 3.5 s |
  | 40 % bursty | 2.5, 0.9 s | 28.7, 11.6 s | 12.7, 4.5 s |

  RESYNC airtime under D equals S0's (0.82 / 0.98 s against 0.81 / 0.95 s).
- **Sends refused with K-09** in the measuring phase, 200 conversations, about 96,000 sends each.
  - These counts are K-09 only. The measuring driver's send loop counts `Ok` and `Err(Capability(K09))` and drops every other error in an `Err(_)` arm.
  - So a `Capped` refusal is counted nowhere, and the refusals of R1c and R1c-a, which are `Capped`, are in no table on either page: their "sends ok" figures in `table2.md` and `table4.md` are lower than S0's (for example R1c-a 93,614 / 93,541 against S0's 96,138 / 98,459) without the refusals being shown.

  | Cell | S0 | D | D + R1L |
  |---|---|---|---|
  | 40 % independent | 306 | 1,465 | 424 |
  | 40 % bursty | 121 | 3,552 | 749 |
  | 20 % independent | 2 | 119 | 71 |
- **The heal under D.**
  - With traffic: D 1 / 2 unhealed at 4 h (S0 1 / 0); D + R1L 0 / 0, p99 10 / 15 min.
  - Idle: D leaves 14 / 49 unhealed at 4 h (S0 3 / 19), and D + R1L 6 / 27 (R1L alone 0 / 1).
  - So D's extra statements make idle healing worse, measured. I have not traced why; a guess, not checked, is that the booted side's statements count as "heard" at the peer and suppress its rule (b).
- **A violation under D, seed 4056** (bursty 40%, in D, D+R1L and R1c+D, both modes, so in the scripted part).
  - The line, from the smoke run of seeds 4000 to 4199 under D: `VIOLATION seed 4056 cell loss=40 bursty=true: [LinkFirstSendRefused { from: 1 }]`.
  - The checker's definition (`checker.rs:162-166`): "A conversation that stayed connected had its first lossy send refused with K-09." It is raised on the first `SendRefusedK09` event while the conversation's first lossy send is pending (`checker.rs:353-356`).
  - Reasoning, not traced: under D every load restates a generation and refuses sends until the peer acknowledges it, so a reboot between the link exchange and the first lossy send makes that send K-09. That is D's intended behaviour colliding with the harness's R7-C8 check.
  - The exact event order of 4056 was not traced; that needs a new run.
- **Frozen units under D:** see "Frozen units and smoke cells" below.

**What D does not cover.**
- Loss on the air of any frame, user frames included. Nothing tells the sender, which is B1's answer.
- A direction that goes dead without a boot of the sending side: two lost rule (f) replies in a row (the R1c replier case), or a lost rule (b), (c) or (g) RESYNC followed by one more. D is tied to the boot only.
- The peer's direction.
- The wait itself: D turns silent loss into loud refusal, it does not heal. Alone, the refusal lasts as long as S0's dead direction did (p99 over 2 h at 40%).
- A peer that never answers statements: sends stay refused for ever, which is loud.

## Part C. R1c: the measured cost

**Time a booted side stays in the R1c state** (`BOOTWAIT report`: A + 1 ≥ the block announced at boot; n = boots that left the state). For R1c-a, read from the same log: the column is the boot block's coverage, a lower bound on R1c-a's stay.

| Loss, traffic | R1c: median / p99 / worst | R1c-a: median / p99 / worst |
|---|---|---|
| 0 % (n = 460) | 0 s / 0 s / 7 s | 0 s / 0 s / 7 s |
| 20 % independent (n = 419) | 0 s / 181 s / 241 s | 0 s / 121 s / 241 s |
| 40 % independent (n = 387 / 385) | 0 s / 11.0 min / 36.0 min | 0 s / 11.0 min / 36.0 min |
| 40 % bursty (n = 416 / 417) | 0 s / 17.0 min / 38.0 min | 0 s / 16.0 min / 21.0 min |

The median is 0 because most boots land on A + 1: the lease moves the chain one block past the peer's last report, so the boot block is already inside the peer's look-ahead and the state is never entered.

**RESYNC airtime per conversation over the whole run**, traffic at 40%, independent / bursty:
- S0: 0.81 / 0.95 s;
- R1c: 2.05 / 2.81 s;
- R1c-a: 7.05 / 7.01 s.

**After the heal, RESYNC frames an hour per conversation**, mean (worst):
- R1c traffic: 0.38 (10.3) / 0.61 (8.3);
- R1c-a traffic: 3.4 (120) / 3.4 (27);
- R1c-a idle: 12.6 (120) / 19.1 (62.8);
- R1c idle bursty: 2.8 (62.5).

A peer that never answers keeps R1c's F going every 60 s for ever, 60 an hour per side, as a capped sender does today.

**Heal at 40%** (traffic, independent / bursty):
- R1c: p99 31 / 18 min;
- R1c-a: p99 78 / 41 min, worst 99 / 66 min;
- idle unhealed at 4 h: R1c 3 / 2, R1c-a 10 / 6, against R1L's 0 / 1.

**Where R1c differs from the R1 I built.**
- **Sends.** R1 retransmits F and does not hold sends; R1c holds them (`Capped`), and its F is flagged.
- **The peer's reply.** R1c's flag makes the peer reply under (f), each reply a fresh block for the replier. R1's unflagged F triggers no reply; the peer's report comes only when the peer has its own reason to send a RESYNC.
- **Evidence.** The same in both: the peer's report A. R1c's card text checks it against the boot block; R1 checks the current a.

**An attacker who drops or replays frames** (reasoning from the code, not measured; no security claim).
- **Dropping.** Dropping the booted side's F copies or the peer's replies keeps the side capped: its sends are refused, loudly. A dropping relay can already silence the direction today, and under S0 that is silent. So R1c gives a dropper no new power over the booted side.
- **But it gives a new lever over the peer.** By letting F through and dropping the peer's (f) replies selectively, a relay makes the peer move its sending block once per reply. That is a silent kill of the peer's direction with its gate open, the case measured above.
  - Today a relay can produce the same by dropping two consecutive RESYNCs of any rule, but it needs the peer to have sent them.
  - Under R1c the booted side's retransmission makes the peer send them on demand, at the peer's limiter pace.
- **Replaying.**
  - A replayed old flagged F is "reopened kept" at the peer, which owes a reply only when its limiter allows (`window.rs:133`). The replier's rate is bounded by its limiter, as for today's capped sender.
  - A replayed old peer RESYNC reports an older A and cannot release the state: A only rises (`on_peer_ack`, `older`, `window.rs:195`).

## Part D. R4: the measured cost

- **What it prevents.** Over the 400 conversations at 40% with traffic, conversations with a direction dead over 10 minutes fall from S0's 3 / 17 to 1 / 13. User frames lost fall from 217 (6) / 869 (25) to 174 (3) / 676 (20), and in the seeds 1005047 goes to 0.
- **What is left.** Seed 3002023 (83). In the cells, 1 / 13 dead directions and 174 / 676 user frames, which by the reasoning above are cases with no received RESYNC before the lost one, or two lost in a row (not traced per conversation). Idle: 1 / 16 unhealed at 4 h (S0 3 / 19).
- **Cost.**
  - RESYNC and statement airtime are S0's (0.80 / 0.93 s RESYNC, 0.73 / 0.68 s statements per conversation).
  - The skipped keys: at most the unused entries of one block per accepted b + 1 RESYNC (at most one block's entries, 32 by the counters in the lead's event list where block 1 starts at counter 32, under the existing skipped-key cap). These were not counted per run.
  - Late frames of block b still open from the skipped keys, which the cap may evict under heavy loss.
- **Frozen units under R4:** below.

## Frozen units and smoke cells

**Scope, by the lead's ruling of this night (card U11-SILENT-DETECT-CUT).**
- Only candidate D was run. Each test ran on `c144b89` with D's patch alone: no probe, no measuring driver.
- The other eight candidates (R1c, R4, R1c-a, R1L, R1F, R2, R3, and S0 as a baseline) were **not run**. Their loop was stopped before R1c began, at 03:08, and the machine lock was released then.
- The lead's reading for R1, R2, R3, R4 and R1c is that they change the resync machine's behaviour, and so the m3 oracle's, by construction. That reading is not measured here.
- The baseline at `c144b89` is the committed gate. S0's own test run was not repeated.

**Under D:**

| Target | Command | Result |
|---|---|---|
| m3, the frozen oracle | `cargo test --manifest-path conformance/Cargo.toml --locked --no-fail-fast --test m3` | **passes unchanged: 76 passed, 0 failed** (1,036 s) |
| m1 | same, `--test m1` | 23 passed, 0 failed |
| c8 | same, `--test c8` | **4 failed**, 21 passed |
| inb | same, `--test inb` | **1 failed**, 40 passed |
| cairn-core | `cargo test -p cairn-core --locked --no-fail-fast` | **45 failed** in 13 test binaries, 101 passed |
| cairn-core with features | the same with `--features pairing,test-hooks` | **48 failed** in 13 test binaries, 302 passed |
| accept-smoke, the five cells (`Makefile` arguments) | `accept --conversations 200 --base-seed …` | violations in 0 / 2 / 0 / 1 / 1 conversations; exit 0 / 1 / 0 / 1 / 1 |

**c8 and inb.**
- The four c8 units:
  - `c8_acknowledged_rollback_moves_own_generation`;
  - `c8_older_statement_is_refused`;
  - `c8_statement_survives_reboot`;
  - `c8_store_rollback_is_healed`.
- The inb unit: `inb_off_by_default_is_unchanged`.
- Their assertion text was not captured: the run's output was filtered to the result lines, and a rerun is outside the ruling.
- By their names they pin the statement generation across reboots and rollbacks, which D changes by restating at every load, and inb's "off by default, unchanged" path. That reading of the names is reasoning, not traced.

**cairn-core, by what the failure is** (from the panic line of each failing test, without features):
- **34 tests unwrap a send made after a load and get `Capability(K09)`.** They pin something else and use the send as a step:
  - the inbox guard (2 unit tests);
  - rule (g) after an older report (`c7_followups.rs`, 3);
  - the M4b ahead chains, proposals, halts and refused commits (`m4b_review.rs`, 16 without features, 18 with; `m4b_session.rs`, 4 or 5);
  - the held boot RESYNC before the first message, and RNG start-up (`node.rs`, 2);
  - power loss at every mutation, and output only after commit (`node_power.rs`, 2);
  - a reboot between proposal and answer (`node_ratchet.rs`, 1);
  - a record without a ratchet (`node_refusals.rs`, 1);
  - `rule_b.rs`, 2: "a lost boot RESYNC heals through rules (b) and (g)", with and without the ratchet running;
  - the K-04 oversize refusal (`u5_gap_tests.rs`, 1).
- **6 tests expect another refusal and get K-09 first.** The send path already checks K-09 before those gates, and under D it now refuses after the load:
  - `R04` at the turn limit with a failed RNG (`m7_review.rs`);
  - `Capped`: `node.rs` "a capped send is refused and the node holds nothing", `node_refusals.rs` "…its release is reported", and `u4_capped_driver.rs` "a sender rebooted while capped recovers by tick alone";
  - `M10` at the send limit, and `EpochLimit` (`node_refusals.rs`).
- **5 tests count something D changes:**
  - `caps_u5_review_probes.rs` "a K-08 acknowledgement leaves acked alone and the session loads": left (2, 0), right (1, 0), so the stored generation moved at the load;
  - `m7_review.rs` "a held session is not polled" (3 frames against 2) and "a timer that went back does not block a held boot RESYNC" (3 against 1);
  - `node_ratchet.rs` "a step survives power loss at every storage write" (0 against 1);
  - `node_refusals.rs` "a held boot RESYNC goes with its deleted session" (2 against 1).
  - The extra frames are, by reasoning not traced, the statement each load now owes.
- **With features:** the same failures plus four. Three are in `m4b_review.rs`: the legacy receive path's halt, a legacy proposal, and "a refused acceptance keeps the boot RESYNC owed". The fourth is `m4b_session.rs` "reload resumes at the leased block in every epoch". All four are the K-09 unwrap. One test fails only without features (`m4b_review.rs` "ten steps write the cold record thirty times…").
- **What this says** (reasoning): almost every failure is a test that sends straight after a load without a statement exchange. Under D that send is refused by design. None of the panics is a safety assertion failing: no reuse, no double delivery, no delivery before commit. But each would need a recorded ruling and a named replacement before it could change. They are existing tests, some protected; none was edited.

**The smoke cells under D** (the `Makefile`'s five `accept-smoke` lines):

| Cell | Conversations with a violation | Exit | Violation lines |
|---|---|---|---|
| 1000, loss 20, independent | 0 | 0 | none |
| 2000, loss 20, bursty | 2 | 1 | `VIOLATION seed 2075 cell loss=20 bursty=true: [LinkFirstSendRefused { from: 1 }]`; the same for seed 2100 |
| 3000, loss 40, independent | 0 | 0 | none |
| 4000, loss 40, bursty | 1 | 1 | `VIOLATION seed 4056 cell loss=40 bursty=true: [LinkFirstSendRefused { from: 1 }]` |
| internet-basic, 50 conversations | 1 | 1 | `VIOLATION seed 27 cell loss=0 bursty=false: [LinkFirstSendRefused { from: 0 }]` |

Every violation is the same row: R7-C8's check that a conversation which completed the exchange over the pairing link does not have its first lossy send refused with K-09. Seed 4056 is the harness violation of the measured runs (Part B2).

## What this does not show

- **No radio** and no duty-cycle limit. The `cairn-sim` channel draws loss per frame. Bursty is a per-frame chain, not time-correlated fading.
- **"Accepted and unreadable"** counts only frames that reached the peer. Frames lost on the air are not counted, and the counts are not "messages the user lost" in total.
- **D removes the case in every run measured**: two seeds, 400 conversations at 40% in two modes, and 200 at 0% and at 20%. That is a measurement over these scenarios, not a proof. Its argument (only a peer that read a post-boot frame can acknowledge the new generation) is reasoning from the code and was not reviewed.
- **No adversary was simulated.** The attacker paragraphs are reasoning.
- **Waits** exclude boots whose condition never held before the next reboot or the run's end. The R1c-a stay is read from the boot block's coverage, a lower bound.
- **Most mechanisms are not traced:** why D's idle runs heal worse; seed 4056; R1c-a's three odd conversations; the assertion text of c8 and inb.
- **Only D's tests were run.** The other candidates' frozen and existing test failures are "not run".
- **Nothing here is a security claim**, and no candidate is reviewed.

## Recommendation (opinion)

- **My view: build D first, with a repeat of the boot RESYNC (R1 with the limiter, R1L) beside it.** D is the only candidate measured to remove the open-gate case rather than move or shorten it. It does so without a frame, field or stored-layout change, and without touching `resync/` or the m3 oracle, which passes unchanged under it. R1L supplies the healing D lacks: under D + R1L, the refusal after a boot has p99 15 min and worst 32 min at 40%, against over 2 h with D alone.
- **What could be wrong with it:**
  - The 45 to 48 existing tests and the 4 c8 and 1 inb units that fail are a real cost. Each needs a ruling, because D changes when a send is allowed after a load.
  - The `LinkFirstSendRefused` row of R7-C8 must be re-ruled for a reboot after the link.
  - D makes idle healing worse, for two traced reasons (section "Traces of candidate D", item 2). First, the measure: under D, "healed" also needs this boot's generation acknowledged, and on a quiet link the statement resend doubles towards an hour, so an answer lost a few times keeps the gate shut (seed 3018; 3 of 14 and 15 of 49 unhealed conversations had both directions readable). Second, D refuses the booted side's user sends, so fewer frames carry its block to the peer, and the next lost boot RESYNC leaves a direction dead (seed 3020). No RESYNC timer is delayed.
  - The refusal is loud, but an application that does not retry an outbox message still loses it.
  - D does nothing for a direction that dies without a boot, or for the peer.
- **R1c should not be built as written** (opinion). Measured, it moves the silent loss to the peer through rule (f) replies, and its card exit lets the booted side go too early. R1c-a fixes the second but not the first, and costs about 7 s of RESYNC airtime per conversation at 40%.

## Traces of candidate D

Card U11-D-TRACE, 2026-11-30. Measurement only, single conversations.
- **What ran.** D's patch (`D-boot-generation-gate.patch`) over `c144b89`, with the read-only probe and a temporary trace in the measuring driver (`measuring-dt-driver.patch`; env `DT`). That driver prints each call with its result and seals, both sides' stated generation, acknowledged generation, peer generation, sending position, A, a and receive position, every frame transmitted, and every reboot.
- **Runners.** `dt.rs` (one conversation, on the committed drain) and `rc2.rs` (the measuring modes), built as `dt_S0`, `dt_D`, `rc2dt_S0` and `rc2dt_D`. The trace files are `dtr/*.err` and `dtr/*.out` in the run's result files (not in the repository).
- **The lock.** Taken twice:
  - for the four release builds: the command waited about 12.5 minutes for the lock and then held it for about 30 s;
  - for the five frozen tests: held 5 s, 03:28:22 to 03:28:27.
- Nothing else heavy ran. The tree was restored afterwards: `git diff` empty, only the two untracked pages.

### 1. LinkFirstSendRefused under D: case (a), D doing what it is built to do, in all four seeds

**Seed 4056** (loss 40, bursty), from `dtr/D_4056.err`. Side 1 is R, side 0 is I.
- **t = 0, the link exchange.**
  - I's statement (generation 1, counter 32) is opened by R; R's statement (generation 1, counter 0) by I; I's answer (counter 33) by R.
  - Both sides then hold `gen 1 acked 1 peer_gen 1`, and both gates are open (the harness records `LinkGates { open: [true, true] }`).
- **t = 800 ms.** R's first lossy send meets the injected power loss: the call returns `Reject(M08)`, and R reboots at the same instant.
  - R's boot RESYNC (block 1) goes out and I accepts it.
  - At load, D restates R at `gen 2` while `acked` stays 1.
  - The harness's retry of the same first send then returns `Capability(K09)`: this is the `LinkFirstSendRefused { from: 1 }`.
- **t = 1,200 ms.** R's statement of generation 2 (counter 32) is sealed, transmitted and opened by I (`peer_gen 2`).
- **t = 1,600 ms.** I's statement (counter 34) carries `ack_generation` 2 and is opened by R, giving R `acked 2`. R's next send (t = 1,600) is accepted.
- **So:**
  - There was a boot (R's power loss) after the last acknowledged statement, and the gate shut because of it.
  - The acknowledgement that arrived opened it at once. No acknowledgement arrived and failed to open it.
  - R's sends were refused for 800 ms.
  - The harness rule "the first lossy send after the link is accepted" is what would have to change with D: for example, not counting a send whose first attempt ended in a power loss.

**The other three are the same case** (`dtr/D_2075.err`, `dtr/D_2100.err`, `dtr/D_27.err`). S0 has no violation on any of the four.
- **2075** (loss 20, bursty): R's first lossy send at 800 ms meets the power loss (`M08`); R reboots, restates generation 2, and the retry is K-09.
- **2100** (loss 20, bursty): the same, at 800 ms, side R.
- **27** (mailbox cell, no loss): the same with I. I's first send at 800 ms is `M08`; I reboots and restates generation 2; the retry is K-09 (`LinkFirstSendRefused { from: 0 }`).

### 2. Why D heals worse when idle: partly the measure, partly fewer frames to carry the position; no RESYNC is delayed

**The measure.** "Healed" needs both gates open. The measuring driver's gate is `max_user_body(peer).is_some()`, which under D is also shut while a generation is owed. So under D a direction can be readable and still count as unhealed.

**Seed 3018** (independent, idle; S0 healed at 0 s, D unhealed at 4 h), from `dtr/idle_S0_3018.err` and `dtr/idle_D_3018.err`. The last reboot is the same in both runs: I (side 0) at 35.2 s.
- **S0.** I's boot RESYNC (block 1) is accepted by R. I's user sends in block 1 are accepted at once, and those that arrive are opened by R (R moves to b = 1 at 37.6 s). Both gates are open and both directions readable.
- **D.** The same boot RESYNC is accepted by R, so both directions are structurally readable from then on. But I restated generation 2, and every user send is refused K-09.
  - I's statement of generation 2 goes out at 35.6, 96.4, 216.4, 456.4, 936.4, 1,896.4, 3,816.4, 7,416.4 and 11,016.4 s. That is the existing statement resend schedule, doubling to an hour; with no sends in idle mode, C8O-23 does not hasten it.
  - The copies at 936.4, 1,896.4 and 3,816.4 s reach R. R accepts each (`peer_gen 2`) and answers 1 s later with its statement acknowledging 2.
  - All three answers are lost on the air. I's gate is still shut at 4 h.
  - No RESYNC frame differs between the two runs after the boot. Here it is only the measure, plus a real refusal of I's sends for over 3 hours.

**Seed 3020** (independent, idle; S0 healed at 0 s), from `dtr/idle_S0_3020.err` and `dtr/idle_D_3020.err`. Here the two runs diverge.
- **The divergence.** An armed power loss strikes at a medium mutation index (`driver.rs:284`), and D's refused sends make fewer commits. So the power losses fall elsewhere:
  - S0: reboots at 9.2, 12.4, 20.4 and 29.2 s;
  - D: reboots at 13.6, 71.2 and 190.2 s.
  - The runs are the same seed but not the same scenario after the first refused send.
- **Under D:**
  - R's user sends in its block 1 are refused (K-09), so nothing of R's block 1 reaches I, and I stays at b = 0 for R's direction.
  - R reboots at 71.2 s and leases block 2. Its boot RESYNC is lost, so R's direction is dead (R at block 2, I at b = 0).
  - R keeps hearing I's statements, so rule (b), "nothing heard", does not fire.
  - R's answers to I's statements are sealed in block 2 and arrive at I as NoTag. I's gate therefore cannot open either, and at 4 h the direction is still dead.
- **What D delays** (reasoning from the trace): no RESYNC timer. D removes the user frames whose receipt would have kept I's b current, so the next lost boot RESYNC kills the direction. This is the trace card's class (b), reached more often.

**The count, at 4 h under D**, from the final traced state of each unhealed conversation, re-run one by one (`dunhealed_0_state.txt`, `dunhealed_1_state.txt`). A direction is judged as in the candidates page: the sender's block is at most the peer's b + 1 in the same epoch.

| Cell (idle, 40%) | D unhealed | Both directions readable, only a gate shut | A direction unreadable | An epoch not judged (sender in another epoch than the peer's current chain) |
|---|---|---|---|---|
| independent | 14 (S0 healed 12 of them) | **3** (3018, 3120, 3154) | 11 | 0 |
| bursty | 49 (S0 healed 36 of them) | **15** | 29 | 5 |

In every one of the 63 a gate is shut. Only 3 of 14 and 15 of 49 are the measure alone. In the rest a direction is structurally dead at 4 h.
- **Traced:** the mechanism of 3020.
- **Not traced:** the other 39. That they follow 3020's path is a reading, not shown.

### 3. The five frozen units that fail under D, with their assertions

Run alone, D's patch only: `cargo test --manifest-path conformance/Cargo.toml --locked --no-fail-fast --test c8 --test inb -- <the five names>`. Each assertion is quoted from the failure.

| Unit | Failing assertion | Class |
|---|---|---|
| `c8_older_statement_is_refused` (`tests/c8/units.rs:937`) | "after the reboot: sending 400 bytes is BodyTooLong": got `Capability(K09)` | (b) a send refused K-09 after a load |
| `c8_statement_survives_reboot` (`units.rs:754`) | "after a reboot of I: I sending 411 bytes is BodyTooLong": got `Capability(K09)` | (b) |
| `c8_acknowledged_rollback_moves_own_generation` (`units.rs:937`, from the check at line 2089) | "the authentic fields of that statement are taken: sending 300 bytes is BodyTooLong": got `Capability(K09)` | **(c)** |
| `c8_store_rollback_is_healed` (`units.rs:937`, from the check at line 2245) | "R's authentic fields are taken: sending 179 bytes is BodyTooLong": got `Capability(K09)` | **(c)** |
| `inb_off_by_default_is_unchanged` (`tests/inb/config.rs:76`) | "inbox off: byte-identical to the baseline": the transcript digest differs (`9456d9dd…` against the golden `16dec0ce…`) | (a) the stored generation moving at load, by reasoning |

- **What (c) is.** In both rollback units, the refused send follows an acknowledgement above the own generation (draft §7.8.5 step 2, K-06).
  - That step sets `own_generation := ack + 1` and `acked := ack` (`caps.rs:421-430`), so a generation is owed with no load.
  - D's gate refuses on any owed generation (`!send_open() || owed()`), not only one restated at a boot. So D also shuts sends after a K-06 rollback until the restated generation is acknowledged.
  - In `c8_acknowledged_rollback_moves_own_generation` there is no reboot before line 2089. In `c8_store_rollback_is_healed` the K-06 statement at line 2240 follows a reboot.
  - This is broader than D's design text (a boot's sends wait). Whether it is wanted is a design question: it is the same evidence rule applied to a restatement. A D limited to boots would need a RAM mark set at load.
- **(a) for inb.** The transcript (`off_transcript`, `config.rs:40-55`) includes two reboots and digests outputs and every stored byte. D restates the generation at each load, which changes the stored statement state and the statements released. That this is the byte that differs is reasoning: the digest does not say.
- **Which assertion fails is only the first.** Under D, the c8 reboot units would also see the restated generation at load, for example in the statements they expect after a reboot; the first failing assertion hides the later ones. A re-freeze under D would have to change at least these five assertions, and possibly later ones in the same units.

## The recommended combination, measured (Db and R1D)

Card U11-DR1-MEASURE, 2026-11-30. Measurement only. These are temporary patches over `c144b89` in a scratch worktree; nothing is committed, and the resync machine and every frozen file are untouched. The patches are kept in the run's result files, not in the repository: `Db-boot-generation-gate-boot-only.patch`, and `DbR1D-combined.patch` (Db with R1D).

### What each patch changes

**Db, "D at a boot only"** (`session/statement.rs` only, six hunks):
1. `CapsRam` gains `boot_gen: u32`, RAM only, 0 at session construction.
2. Its default.
3. A new `boot_owed()`: `boot_gen != 0 && acked < boot_gen`.
4. `max_user_body` is shut while `boot_owed()`, in place of D's `owed()`.
5. `caps_send_check` refuses K-09 while `!send_open() || boot_owed()`, in place of D's `owed()`.
6. `restate_at_load` states generation + 1 at every load, as D does, and sets `boot_gen` to the new generation.
- A K-06 heal (draft §7.8.5 step 2) moves `own_generation` and `acked` but never `boot_gen`. Its `acked` is above `boot_gen`, so it opens a boot's gate and never shuts one.

**R1D, the repeat of the boot RESYNC with the proposed stop** (`session/statement.rs` and `session/compose.rs`; nothing outside `session/*.rs` was needed):
- **compose.rs:** R1L's two hunks, unchanged. A poll that releases nothing, when not capped, calls `r1_again()`.
- **statement.rs:**
  - three timer fields in `CapsRam`, R1L's pacing constants (60 s doubling to one hour, the 960 s gap followed by an hour), and `r1_again()`;
  - `r1_again()` sends `send_resync.last` again, byte-identical, while `boot_owed()`. The timer restarts when the announced block changes.
- **The stop:** the repeats end when the peer's acknowledgement of this boot's generation arrives, the event that opens Db's gate. R1L stopped on the peer's RESYNC report (`A + 1 >= a`) instead.
- **Reasoning:** what is repeated is the last RESYNC, which is the boot RESYNC unless the booted side moved to a new block before the acknowledgement arrived. A statement can start a block, so this happens.

### 1. Db alone: the tests

**The five frozen units that fail under D, run alone under Db** (one hold, 3 s). All five still fail. The log of this first run was not kept. A re-run under Db alone (card U11-DR1S-MEASURE, one hold, 04:41:34 to 04:41:36) kept its log as `units_Db.log` in the result files; it shows the same five failures, at the same lines (937, 754, 2112 and 2259, and `config.rs:76`), stating 7 and 5, with the same digest:

| Unit | Under D | Under Db |
|---|---|---|
| `c8_older_statement_is_refused` | send after the reboot: K-09, not BodyTooLong | the same (`units.rs:937`) |
| `c8_statement_survives_reboot` | send after I's reboot: K-09 | the same (`units.rs:754`) |
| `c8_acknowledged_rollback_moves_own_generation` | send after the K-06 statement: K-09 (class c) | **that check now passes**; it fails later at line 2112: "after a reboot I states generation 6 again, neither 1 nor 7", stating 7 |
| `c8_store_rollback_is_healed` | send after the K-06 statement: K-09 (class c) | **that check now passes**; it fails later at line 2259: "generation 4 survives a reboot", stating 5 |
| `inb_off_by_default_is_unchanged` | digest `9456d9dd…` against `16dec0ce…` | the same digest |

- **The expectation, against what is so:** the two (c) units do not pass. Db removes their K-09, which shows the K-06 point is closed. The assertion hidden behind it, found by the previous traces, is the restatement at every load: a reboot after the heal states one generation more than the frozen expectation. That is class (a), which Db keeps on purpose.
- **The rest is as expected:** the two (b) units and the inbox unit fail as before.
- **The five smoke cells** (one hold each: 7, 6, 8, 7 and 2 s) are the same as D: 0, 2, 0, 1 and 1 conversations with violations. All four are `LinkFirstSendRefused`, on seeds 2075 (from 1), 2100 (from 1), 4056 (from 1) and 27 (from 0).

### 2 to 4. The measure

- **What ran.** The measuring modes as in table 2, 200 conversations per cell, 4 h after the script. Each cell was one hold of 9 to 22 s.
  - Db: four cells, loss 40 independent (seeds 3000 to 3200) and bursty (4000 to 4200), with traffic and idle; and the five smoke cells of section 1.
  - Db+R1D: the same four cells, and traffic at loss 0 and 20 independent (seeds 3000 to 3200): six cells.
- **User frames lost under Db at 40% with traffic** is 0 (0) / 0 (0), so the run went on. The unreadable message frames there are 3.17 / 136 and 7.54 / 207 (mean / worst), as under D.
- **Db's four measuring cells are identical to D's four at 40%**, figure for figure. Reasoning: the measuring scenarios never reach a K-06 heal, so Db and D gate the same sends there. Db was not run at 0% or 20%.
- **The one violation in each bursty Db+R1D row** (and D's) is seed 4056. Its kind is not in the measuring output; that it is the `LinkFirstSendRefused` of section 1 (the same seed) is reasoning, not checked.
- **Rows compared.** The S0, D and D+R1L rows are table 2's.

| Candidate | Mode | Cell | Dead > 10 min | Heal median / p99 / worst | Unhealed at bound | Unreadable msg frames mean / worst | User frames lost (convs) | RESYNC frames until healed, mean / worst | Their airtime, mean / worst | Retx frames total | After heal: RESYNC per conversation-hour, mean / worst | Violations | Sends ok / refused K-09 | Statement frames mean, airtime mean |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| S0 | traffic | 40% independent | 3 | 0 s / 60.0 min / unhealed | 1 | 1.75 / 169 | 217 (6) | 2.27 / 14 | 0.79 / 4.9 s | 0 | 0.01 / 0.50 | 0 | 96138 / 306 | 3.9, 1.5 s |
| S0 | traffic | 40% bursty | 17 | 0 s / 2.9 h / 3.6 h | 0 | 4.57 / 129 | 869 (25) | 2.65 / 13 | 0.93 / 4.5 s | 0 | 0.01 / 0.50 | 0 | 98459 / 121 | 2.5, 0.9 s |
| D = Db | traffic | 40% independent | 9 | 57 s / 2.3 h / unhealed | 1 | 3.17 / 136 | 0 (0) | 2.31 / 12 | 0.81 / 4.2 s | 0 | 0.01 / 0.25 | 0 | 95969 / 1465 | 16.4, 6.4 s |
| D = Db | traffic | 40% bursty | 26 | 62 s / 3.9 h / unhealed | 2 | 7.54 / 207 | 0 (0) | 2.79 / 15 | 0.98 / 5.2 s | 0 | 0.01 / 0.25 | 1 | 96424 / 3552 | 28.7, 11.6 s |
| D+R1L | traffic | 40% independent | 2 | 57 s / 10.0 min / 32.0 min | 0 | 0.43 / 33 | 0 (0) | 2.79 / 14 | 0.97 / 4.9 s | 377 | 0.33 / 1.75 | 0 | 96169 / 424 | 9.9, 3.5 s |
| D+R1L | traffic | 40% bursty | 0 | 62 s / 15.0 min / 29.0 min | 0 | 0.39 / 14 | 0 (0) | 3.42 / 11 | 1.20 / 3.8 s | 426 | 0.28 / 1.25 | 1 | 96367 / 749 | 12.7, 4.5 s |
| **Db+R1D** | traffic | 40% independent | 3 | 59 s / 16.0 min / 19.0 min | 0 | 0.41 / 16 | 0 (0) | 3.27 / 15 | 1.14 / 5.2 s | 224 | **0.01 / 1.00** | 0 | 96202 / 471 | 10.1, 3.6 s |
| **Db+R1D** | traffic | 40% bursty | 5 | 62 s / 20.0 min / 34.0 min | 0 | 0.64 / 15 | 0 (0) | 4.01 / 18 | 1.40 / 6.3 s | 332 | **0.02 / 1.00** | 1 | 96340 / 844 | 12.8, 4.6 s |
| S0 | idle | 40% independent | 3 | 0 s / unhealed / unhealed | 3 | 0.13 / 14 | 20 (5) | 2.18 / 4 | 0.76 / 1.4 s | 0 | 0.00 / 0.00 | 0 | - | 2.2, 0.8 s |
| S0 | idle | 40% bursty | 15 | 0 s / unhealed / unhealed | 19 | 0.58 / 21 | 102 (22) | 2.37 / 4 | 0.83 / 1.4 s | 0 | 0.00 / 0.00 | 0 | - | 2.1, 0.7 s |
| D = Db | idle | 40% independent | 11 | 57 s / unhealed / unhealed | 14 | 0.38 / 10 | 0 (0) | 2.17 / 4 | 0.76 / 1.4 s | 0 | 0.00 / 0.00 | 0 | - | 9.4, 3.3 s |
| D = Db | idle | 40% bursty | 29 | 111 s / unhealed / unhealed | 49 | 1.07 / 15 | 0 (0) | 2.38 / 4 | 0.83 / 1.4 s | 0 | 0.00 / 0.00 | 1 | - | 12.2, 4.3 s |
| D+R1L | idle | 40% independent | 1 | 57 s / unhealed / unhealed | 6 | 0.12 / 3 | 0 (0) | 3.22 / 13 | 1.12 / 4.5 s | 824 | 0.79 / 2.50 | 0 | - | 9.1, 3.2 s |
| D+R1L | idle | 40% bursty | 3 | 87 s / unhealed / unhealed | 27 | 0.23 / 4 | 0 (0) | 4.50 / 20 | 1.57 / 7.0 s | 993 | 0.82 / 3.00 | 1 | - | 11.1, 3.9 s |
| **Db+R1D** | idle | 40% independent | 1 | 59 s / unhealed / unhealed | 9 | 0.09 / 3 | 0 (0) | 4.17 / 21 | 1.45 / 7.3 s | 405 | **0.00 / 0.00** | 0 | - | 9.1, 3.2 s |
| **Db+R1D** | idle | 40% bursty | 5 | 63 s / unhealed / unhealed | 30 | 0.23 / 5 | 0 (0) | 5.53 / 24 | 1.93 / 8.4 s | 636 | **0.00 / 0.00** | 1 | - | 10.9, 3.9 s |
| **Db+R1D** | traffic | 0% independent | 0 | 0 s / 2 s / 3 s | 0 | 0.00 / 0 | 0 (0) | 2.28 / 4 | 0.80 / 1.4 s | 0 | 0.01 / 0.25 | 0 | 95993 / 2 | 7.3, 2.6 s |
| **Db+R1D** | traffic | 20% independent | 0 | 0 s / 122 s / 182 s | 0 | 0.01 / 1 | 0 (0) | 2.59 / 7 | 0.90 / 2.4 s | 76 | 0.01 / 0.50 | 0 | 96032 / 62 | 7.7, 2.7 s |

**The wait after a boot until sends are accepted** (until the boot's generation is acknowledged; median / p99 / worst over the boots acknowledged within the run, not over every boot). The number of acknowledged boots per cell is 318 to 460 (for example 373 and 387 for Db+R1D at 40% with traffic, 359 and 351 idle, 460 at 0%, 428 at 20%). The column "D = Db" has Db data only in the four 40% rows; its 0% and 20% rows are D alone:

| Cell | D = Db | D+R1L | Db+R1D |
|---|---|---|---|
| traffic 0% (D alone) | 1 s / 2 s / 3 s | 1 s / 2 s / 3 s | 1 s / 2 s / 3 s |
| traffic 20% independent (D alone) | 1 s / 184 s / 25.7 min | 1 s / 163 s / 241 s | 1 s / 124 s / 182 s |
| traffic 40% independent | 3 s / 135.3 min / 141.6 min | 3 s / 15.0 min / 32.4 min | 3 s / 15.4 min / 18.0 min |
| traffic 40% bursty | 3 s / 129.1 min / 235.2 min | 3 s / 15.0 min / 29.2 min | 3 s / 17.7 min / 33.0 min |
| idle 40% independent | 2 s / 124.0 min / 184.1 min | 3 s / 183.0 min / 216.1 min | 3 s / 125.0 min / 183.0 min |
| idle 40% bursty | 1 s / 183.0 min / 215.0 min | 2 s / 183.0 min / 184.9 min | 2 s / 168.1 min / 183.1 min |

**The repeats after the heal.**
- R1L repeated on a quiet link without end: 0.79 / 2.50 and 0.82 / 3.00 RESYNC frames per conversation-hour after the heal, idle. Under R1D the figure is 0.00 / 0.00 idle. With traffic it is 0.01 and 0.02 / 1.00 (mean / worst), against 0.01 / 0.50 for S0 and 0.01 / 0.25 for D: the mean is the same, the worst is higher.
- So the acknowledgement stop ends the repeats once the conversation has healed.
- Before the heal they go on: in the conversations still unhealed at 4 h idle, 72 repeated frames in 8 of the 9 (independent) and 282 in 28 of the 30 (bursty). That their pace reaches one an hour is from R1L's constants, not measured per conversation.

**The two seeds** (one conversation each, the default mode as in the earlier tables):

| Seed | S0 | D = Db | D+R1L | Db+R1D |
|---|---|---|---|---|
| 1005047 | 82 unreadable, 78 lost, dead 130 s | 6 unreadable, 0 lost, dead 130 s | 3 unreadable, 0 lost, dead 60 s | 3 unreadable, 0 lost, dead 60 s |
| 3002023 | 87 unreadable, 83 lost, dead 130 s | 6 unreadable, 0 lost, dead 130 s | 3 unreadable, 0 lost, dead 60 s | 3 unreadable, 0 lost, dead 60 s |

### Reading (reasoning, from the figures above)

1. **Db closes the K-06 point and nothing else.** It costs exactly what D costs in the four cells where both ran (40%), and the frozen units still need a ruling for the restatement at every load. Db removes no failing unit; it moves two failures to their next assertion.
2. **Db+R1D keeps D's zero loss** (0 user frames lost in every cell). With traffic at 40% it heals more slowly than D+R1L at p99 (16 and 20 min, against 10 and 15), with fewer repeated frames (224 and 332, against 377 and 426).
3. **R1D leaves slightly more dead than D+R1L:** dead > 10 min 3 and 5 against 2 and 0 with traffic; unhealed idle 9 and 30 against 6 and 27.
   - Likely cause (reasoning, not traced): R1D repeats only until the boot is acknowledged. A block-start RESYNC lost later, with no boot, is not repeated, which R1L's report-based stop did cover.
4. **The stop does end the repeats on a quiet link** once healed. The boot wait p99 is still about two to three hours idle.
   - Likely cause (reasoning, not traced under Db+R1D; seen under D with seed 3018): what remains is the statement's own doubling resend, since R1D repeats the RESYNC, not the statement.
5. **The user-visible price is small on a healthy pair** (0% loss): 1 s / 2 s / 3 s. On a lossy link (20%) it is 1 s / 124 s / 182 s, below D (184 s / 25.7 min) and D+R1L (163 s / 241 s); 62 sends were refused K-09 at 20%, against 2 for S0.

### Not run, and the lock

- **Not traced:** any single conversation under Db+R1D.
- **Lock holds** on the machine lock, one unit each:
  - the five units, 3 s;
  - five smoke cells, 2 to 8 s each;
  - ten measuring cells, 9 to 22 s each (one waited 551 s for another holder);
  - m3: held 197 s (04:12:00 to 04:15:17), after waiting 891 s for another team's check.
- **Builds** ran outside the machine lock under the team cargo lock, two jobs.

### 5. m3 under Db and R1D

All 76 m3 units pass (`test result: ok. 76 passed; 0 failed`). R1 was expected to fail where it touches the resync machine, but R1D does not touch it.
- R1D adds no state to the resync machine and changes none of its rules. It resends an already-committed RESYNC frame, byte-identical, from a poll that would otherwise release nothing.
- That a resend happens in no m3 unit is reasoning, not checked: their sessions do not hold a boot generation unacknowledged across a poll after the 60 s timer.

## A statement resent without doubling while a boot is owed (Db+R1D+S)

Card U11-DR1S-MEASURE, 2026-11-30. Measurement only. A temporary patch over `c144b89` in a scratch worktree; nothing is committed, and the resync machine and every frozen file are untouched. The patch is kept in the run's result files as `DbR1DS-combined.patch` (Db, R1D and S).

### What the patch changes

S is one branch in `session/statement.rs`, `statement_sent` (the RAM after a committed statement frame). No constant changed.
- **Before:** a timer-driven resend doubled `gap_ms` up to `RESEND_CEILING_MS` (one hour).
- **Now:** while `boot_owed()` (Db's mark: this boot's generation not yet acknowledged), such a resend sets `gap_ms` back to `base_gap_ms`. That is `RESEND_GAP_MS`, 60 s, the first gap of the existing schedule, or the configured base.
- Once the boot's generation is acknowledged, the existing doubling branch applies again.
- This is the C8B-1 page's S1 (no doubling), limited to an owed boot.

### The measure

- **What ran.** The same modes as the previous section, 200 conversations per cell, 4 h after the script:
  - idle and traffic at loss 40 independent (seeds 3000 to 3200) and bursty (4000 to 4200);
  - traffic at 0% and 20% independent (seeds 3000 to 3200);
  - six cells, one hold each, 10 to 22 s.
- **The Db+R1D and S0 rows** are from the previous section and table 2.

| Candidate | Mode | Cell | Dead > 10 min | Heal median / p99 / worst | Unhealed at bound | Unreadable msg frames mean / worst | User frames lost (convs) | RESYNC repeats (retx total) | Sends ok / refused K-09 | Statement frames mean, airtime mean | Boot wait median / p99 / worst (acknowledged boots) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| S0 | idle | 40% independent | 3 | 0 s / unhealed / unhealed | 3 | 0.13 / 14 | 20 (5) | 0 | - | 2.2, 0.8 s | not a send wait under S0 |
| Db+R1D | idle | 40% independent | 1 | 59 s / unhealed / unhealed | 9 | 0.09 / 3 | 0 (0) | 405 | - | 9.1, 3.2 s | 3 s / 125.0 min / 183.0 min (359) |
| **Db+R1D+S** | idle | 40% independent | 1 | 59 s / unhealed / unhealed | **6** | 0.19 / 11 | 0 (0) | 282 | - | 9.6, 3.4 s | **3 s / 13.0 min / 19.0 min** (360) |
| S0 | idle | 40% bursty | 15 | 0 s / unhealed / unhealed | 19 | 0.58 / 21 | 102 (22) | 0 | - | 2.1, 0.7 s | not a send wait under S0 |
| Db+R1D | idle | 40% bursty | 5 | 63 s / unhealed / unhealed | 30 | 0.23 / 5 | 0 (0) | 636 | - | 10.9, 3.9 s | 2 s / 168.1 min / 183.1 min (351) |
| **Db+R1D+S** | idle | 40% bursty | 9 | 63 s / unhealed / unhealed | **4** | 0.69 / 21 | 0 (0) | 419 | - | 14.1, 5.1 s | **3 s / 32.2 min / 42.1 min** (379) |
| S0 | traffic | 40% independent | 3 | 0 s / 60.0 min / unhealed | 1 | 1.75 / 169 | 217 (6) | 0 | 96138 / 306 | 3.9, 1.5 s | not a send wait under S0 |
| Db+R1D | traffic | 40% independent | 3 | 59 s / 16.0 min / 19.0 min | 0 | 0.41 / 16 | 0 (0) | 224 | 96202 / 471 | 10.1, 3.6 s | 3 s / 15.4 min / 18.0 min (373) |
| **Db+R1D+S** | traffic | 40% independent | 3 | 59 s / 16.0 min / 19.0 min | 0 | 0.41 / 16 | 0 (0) | 224 | 96202 / 471 | 10.1, 3.6 s | 3 s / 15.4 min / 18.0 min (373) |
| S0 | traffic | 40% bursty | 17 | 0 s / 2.9 h / 3.6 h | 0 | 4.57 / 129 | 869 (25) | 0 | 98459 / 121 | 2.5, 0.9 s | not a send wait under S0 |
| Db+R1D | traffic | 40% bursty | 5 | 62 s / 20.0 min / 34.0 min | 0 | 0.64 / 15 | 0 (0) | 332 | 96340 / 844 | 12.8, 4.6 s | 3 s / 17.7 min / 33.0 min (387) |
| **Db+R1D+S** | traffic | 40% bursty | 5 | 62 s / 20.0 min / 34.0 min | 0 | 0.64 / 15 | 0 (0) | 332 | 96340 / 844 | 12.8, 4.6 s | 3 s / 17.7 min / 33.0 min (387) |
| S0 | traffic | 0% independent | 0 | 0 s / 0 s / 0 s | 0 | 0.01 / 1 | 1 (1) | 0 | 95995 / 0 | 1.5, 0.5 s | not a send wait under S0 |
| Db+R1D, and Db+R1D+S the same | traffic | 0% independent | 0 | 0 s / 2 s / 3 s | 0 | 0.00 / 0 | 0 (0) | 0 | 95993 / 2 | 7.3, 2.6 s | 1 s / 2 s / 3 s (460) |
| S0 | traffic | 20% independent | 0 | 0 s / 62 s / 540 s | 0 | 0.11 / 10 | 22 (6) | 0 | 96014 / 2 | 1.6, 0.5 s | not a send wait under S0 |
| Db+R1D, and Db+R1D+S the same | traffic | 20% independent | 0 | 0 s / 122 s / 182 s | 0 | 0.01 / 1 | 0 (0) | 76 | 96032 / 62 | 7.7, 2.7 s | 1 s / 124 s / 182 s (428) |

**The four traffic cells are identical to Db+R1D, figure for figure.**
- Reasoning, not traced: with traffic, every K-09-refused send makes the owed statement due at most once per base interval (C8O-23). That already resends it about every 60 s, so the doubling that S removes never governs there.

**The cost in statement frames** (frames of 40 bytes, which on an idle link are the statements and their answers):
- **Per conversation, idle:** 9.6 and 14.1 frames, against 9.1 and 10.9 for Db+R1D and 2.2 and 2.1 for S0. That is +0.5 and +3.2 frames (+0.2 s and +1.2 s airtime) over Db+R1D, and about 4 to 7 times S0.
- **With traffic, and at 0% and 20%:** no change from Db+R1D, about 3 to 5 times S0.
- **The worst one device sent in any one hour,** over all 400 idle conversations: 43 under Db+R1D+S (seed 4058, side 1), against 18 under Db+R1D (seed 4079, side 0). Read from traces (`rc2dt_*` with `DT`) by a script whose traces and output were not kept: not checkable from the result files.
- **By the constants** (reasoning): while a boot stays owed, S allows one statement per 60 s, so up to 60 an hour per device plus any answers it owes.

### Part 2: what the unhealed are at 4 h

The same classification as for D: each unhealed idle conversation re-run alone with the trace, its final state read.

| Candidate | Cell | Unhealed | Both directions readable, only a gate shut | A direction unreadable | Not judged (different epochs) |
|---|---|---|---|---|---|
| Db+R1D | idle 40% independent | 9 | 8 | 0 | 1 |
| Db+R1D | idle 40% bursty | 30 | 22 | 0 | 8 |
| Db+R1D+S | idle 40% independent | 6 | 6 | 0 | 0 |
| Db+R1D+S | idle 40% bursty | 4 | 4 | 0 | 0 |

**Seen in all 10 unhealed under Db+R1D+S.** When this was written, only seed 4063's trace was kept, and the other nine figures were read from traces not kept. The next section's probe run kept all ten traces (`dtr/pr_S_*.err`) and its scan covers them; there the stop falls between 66.8 s and 199.4 s after the start, each with no later reboot.
- The side that owes its boot generation sends its last statement between 0.4 s and about 2 min after its boot, then no statement for the rest of the 4 h.
- Its RESYNC repeats (R1D) continue, 9 or 10 frames per conversation.
- For example, seed 4063: side 0 boots at 13.2 s and sends statements until 133.6 s. The last one, at 133.6 s, was accepted by the peer; its answer was lost. After that, only RESYNC frames, at 193.6 s and doubling to an hour. One of them reaches the peer (at 9,073.6 s) and is opened as NoTag; the others do not arrive.
- So S cannot reach these: the statement is not resent at all, not slowly.
- **Not traced:** why the statement poll releases nothing there. It is the next question.
- **Not checked:** whether the same holds for Db+R1D's unhealed.

### Part 3: the five units and m3 under Db+R1D+S

Run after the lead's gates reported "all done" (04:37:18); log kept as `units_m3_DbR1DS.log` in the result files.
- **The five units** (one hold, 04:45:02 to 04:45:03): the same five failures as under Db, at the same lines (937, 754, 2112, 2259 and `config.rs:76`), stating 7 and 5, with the same digest. S changes none of them.
- **m3** (one hold, 04:45:03 to 04:48:29, 206 s): all 76 pass.

### Reading (reasoning, from the figures above)

1. **S answers most of the open question on an idle link.** The boot wait p99 falls from about 2 to 3 hours to 13 and 32 min, and the unhealed count from 9 and 30 to 6 and 4, with no user frame lost. The worst waits are still 19 and 42 min, and unreadable message frames rose idle: 0.09 / 3 to 0.19 / 11, and 0.23 / 5 to 0.69 / 21 (mean / worst).
2. **With traffic S changes nothing,** because refused sends already make the statement due each interval (reasoning, C8O-23).
3. **The price is statement frames while a boot is owed:** +0.5 and +3.2 per conversation idle, and a worst of 43 in one hour from one device (18 before). It ends with the acknowledgement.
4. **What remains is not the resend schedule:** in every remaining unhealed conversation the owed side stopped sending statements altogether. When written, this was an inference from one kept trace; the next section traces the cause in all ten (a store error dropped in a combined poll).
5. **Dead > 10 min rose in idle bursty,** 5 to 9. Not traced; a different scenario after the first changed send is possible, as with seed 3020 under D (reasoning).

### Not run, and the lock

- **Not traced:** why the owed side's statement stops (Part 2), and the 5 to 9 rise in dead > 10 min.
- **Lock holds** on the machine lock, one unit each:
  - six cells, 10 to 22 s each; the first two waited about 5 and 12.5 min behind the lead's gates;
  - the re-run of the five units under Db (section 1 of the previous section), 2 s, log kept as `units_Db.log` in the result files;
  - the five units under Db+R1D+S, 1 s; m3, 206 s.
- **Builds** ran under the team cargo lock, two jobs.

## Why the statement stops (trace)

Card U11-DR1S-TRACE, 2026-11-30. Measurement only, with a temporary probe; nothing is committed, and the tree was restored.

**The probe** (`probe-why-DbR1DS.patch` and `probe-why-S0.patch` in the run's result files). It is read-only apart from one RAM field:
- `CapsView::u11_probe` widened to 14 slots: the statement resend gap, the last statement time, this boot's generation (`boot_gen`), and why the last `poll_statement` released nothing.
- The reason codes: 2 not due; 3 or 4 held by the resync gate; 51 to 59 the statement's commit failed (51 `Reject`, 52 `Store`); 6 sent.
- The trace driver prints these beside each side's state.

### 1. One conversation, event by event: seed 4063 (idle, 40% bursty, Db+R1D+S)

Side 0 is the owed side; trace `dtr/pr_S_4063.err`.

| t | Event | Side 0 after it |
|---|---|---|
| 13.2 s | Side 0 reboots (injected power loss); boot RESYNC (block 3) sent | gen 3, acked 2, `boot_gen` 3, no statement sent yet |
| 13.6 s | Statement of generation 3 sent (why 6) | gap 60 s, last 13.6 s |
| 73.6 s | Statement sent again (why 6), with R1D's RESYNC repeat in the same poll. Side 1 opens both: `peer_gen` 3, acked 2 | gap 60 s (S: not doubled), last 73.6 s |
| 74.6 s | Side 1's answer, acknowledging 3, is sent and lost on the channel | acked still 2 |
| 133.6 s | Statement sent (why 6), opened by side 1 | gap 60 s, last 133.6 s |
| 134.6 s | Side 1's answer, acknowledging 3, is lost | acked still 2 |
| 193.6 s | The statement is due (60 s after 133.6) and `poll_statement` builds it. Its commit fails with `Reject` (why 51): the injected power loss struck that commit, and the store is stopped. R1D's byte-identical RESYNC repeat, which needs no commit, was released in the same poll | `boot_owed()` true, gap 60 s, a resend due every 60 s |
| 193.6 s to 4 h | No statement again, and no reboot of side 0. Only R1D's RESYNC repeats (433.6, 913.6, 1,873.6, 5,473.6, 9,073.6 and 12,673.6 s); side 1 opens one as NoTag | unchanged: gen 3, acked 2 |

**The lines of code that end the resends:**
- **`session/compose.rs` `poll`** (lines 106 to 116 at `c144b89`; the drop is line 115, not touched by any candidate patch): `Err(_) => Ok(released)`. When the statement's commit fails after `poll_resync` released frames, the error is dropped and only the RESYNC frames are returned.
- **`node/carrier.rs` `polled`** (lines 491 to 523 at `c144b89`; the silent arm is line 522 there, 524 at the head of P=QP `8a19b7d`): it shows M-08 (`Status::StoreError`) for `Err(Reject(M08))`, "shown once, by the call that stopped the store", and once for `Err(Store(_))` while the store is not poisoned. That call returned `Ok`, so that tick shows nothing.
- **Every later poll** that tries a commit meets the stopped store. That error falls into `Err(_) => {}`, which is silent while the store is poisoned, so no later tick shows it either. A send or a received frame still reveals it (see "What it means on a device").
- **The measuring driver** reboots a node only on a shown `StoreError` or an error result. So side 0 runs on a stopped store until the bound: every statement commit fails, while R1D's repeat (no commit) still goes out.

**The other suspects named on the card are not the cause here:**
- no count limit;
- no timer left un-armed: the gap stays 60 s and the resend is due;
- no "held as delivered" state;
- no acknowledgement of an older generation.

### 2. Second conversation, the other loss model: seed 3002 (idle, 40% independent)

Trace `dtr/pr_S_3002.err`. The owed side is side 1 (gen 2, acked 1).
- At 76.4 s its statement's commit fails with `Reject` (why 51) in a poll that released a frame.
- No reboot follows, and no statement for the rest of the 4 h.
- **The same cause.** All 10 unhealed under Db+R1D+S show it, each on its owed side, between 66.8 s and 199.4 s (`dtr/pr_S_*.err`).

### 3. Today's build (S0)

**The code that drops the M-08 is today's**, unchanged by D, R1D or S: `poll`'s `Err(_) => Ok(released)` and `polled`'s silent `Err(_)`.

**Measured** with the same probe on S0, no candidate patch. Each cell was traced conversation by conversation, one hold per cell:

| Build | Cell | Conversations with an M-08 dropped and no reboot | Unhealed among them |
|---|---|---|---|
| S0 | idle 40% independent | 0 of 200 | 0 |
| S0 | idle 40% bursty | 0 of 200 | 0 |
| S0 | traffic 40% independent | 0 of 200 | 0 |
| S0 | traffic 40% bursty | 0 of 200 | 0 |
| Db+R1D | idle 40% independent | 12 of 200 | 6 of the 9 unhealed |
| Db+R1D | idle 40% bursty | 18 of 200 | 10 of the 30 unhealed |
| Db+R1D+S | idle 40% independent | 11 of 200 | all 6 unhealed |
| Db+R1D+S | idle 40% bursty | 14 of 200 | all 4 unhealed |

In 30 S0 traffic conversations, no statement commit failed at all (no why 51). This count's output was not kept: not checkable from the result files.

**What the counts are:** the S0 rows are of a probe build (S0 plus the read-only probe), not the unpatched binary. They count tick events where that side's statement commit failed with `Reject` (why 51) and no reboot of that side followed at the same instant. Drops in other calls are not counted, and the probe sees only `Reject`.

**Reading (reasoning):**
- On S0 the drop needs a poll that both releases a RESYNC and attempts a statement whose commit is the one that stops the store.
- S0 owes a statement only at the link and for answers, so the coincidence is rare. It was not met in 800 measured conversations.
- The candidates make it common:
  - D and Db owe a statement after every boot;
  - R1D releases a commit-free RESYNC in the polls where that statement is due.
- **So the stop is a property of today's code, which the patches make visible; it is not caused by them.** It is not shown on S0 by any run here. Whether an S0 scenario reaches it is not known.
- **The patch does create one difference** (reasoning): a byte-identical RESYNC needs no commit, so under R1D the node goes on transmitting on a stopped store. On S0, a fresh RESYNC in the same poll would have met the stopped store first.

**What it means on a device** (reasoning, no claim): when the store stops in a poll that also released a RESYNC, the stop is not shown by that tick or by any later tick. A send or a received frame still reveals it:
- a later send returns the store error with the gate open, or K-09 with the gate shut, which hides the stop;
- the receive path shows `StoreError` for the next received frame that needs a commit.
- The traces show neither, because on an idle link the owed side sends nothing afterwards and receives nothing that needs a commit. Seed 3048 receives five byte-identical RESYNC copies: accepted, no output (from the tester's check; not re-read here).
- A real power cut ends the process anyway.
- A commit refused with nothing written does not stop the store; `polled` shows it once, on a later poll that returns it. Only a stopped (poisoned) store is silent on ticks.

### 4. The rise of dead > 10 min, 5 to 9, idle bursty under S

Not traced.

### What is traced, what is reasoning, what is not known

- **Traced:**
  - 4063 event by event;
  - 3002 by its key events;
  - the swallowed `Reject` with no reboot in all 10 unhealed under Db+R1D+S;
  - the counts in the table above.
- **Reasoning:**
  - that the `Reject` is M-08 from the injected power loss (the probe records the error kind `Reject`, not its row; the driver's power loss is the only `Reject` seen on these commits);
  - why S0 does not meet it;
  - what it means on a device.
- **Not known:**
  - whether an S0 scenario can reach it;
  - the cause of Db+R1D's other unhealed (3 of 9 and 20 of 30 without a dropped M-08; by the earlier classification they have only a gate shut, plausibly the lost acknowledgements that S answers);
  - the rise in dead > 10 min.
- **Lock holds** on the machine lock, one cell each, 12 to 19 s: eight scans (S0 four, Db+R1D two, Db+R1D+S two; the first Db+R1D+S scan checked the scanner). Builds ran under the team cargo lock. Logs: `scan_*.log` in the result files.

## The swallowed store error on today's build

Card U11-M08-REPRO, 2026-11-30. **Build: `c144b89` as it is (S0), no change to any src file.** Two throwaway probe programs, `m08_repro.rs` and `m08_target.rs`, are linked against the unpatched libraries; they and their logs are in the run's result files. They are external programs, not test files: the guard refused a file in the worktree's test folder. Each uses the existing test medium, which can be told to fail at its Nth mutation (`MemMedium::fail_at`).

**Result of these probes: not shown.** None of the three probe programs below released a frame in a tick whose store stopped without M-08 (`StoreError`) being shown.
- **The tester reached it** on the unpatched build, at the node level, by a route these probes did not try: the initiator's hello is refused at install with nothing written, so the first tick's poll releases the hello RESYNC and then the statement. A power cut at the statement's commit leaves that tick with the RESYNC released and no status shown.
- The tester's failing test is `m08_stop_in_a_combined_poll.rs`, in cairn-core's test folder on the local branch `pqp/m08-red`, commit `fd02f66`; this page has not re-run it.

### By reading (reasoning)

At a poll, `poll_resync` can release four things:
- **the boot rule** (`boot_due`);
- **the hello** (rule `Hello`);
- **rule (c)**, the report stale by 64 blocks;
- **while capped**, rule (e) or F byte-identically.

What each needs:
- **A fresh RESYNC** is committed before it is released, so a store that stops at that commit returns its error through `poll_resync`'s `?`, and M-08 is shown.
- **The swallow needs a released RESYNC followed by a statement commit that stops the store.**
- **Capped:** `poll_statement` returns before any commit while the resync gate says Capped, so a capped F and a statement commit never share a poll.
- **The hello:** I read it as coming before any statement is owed (`own_generation` 0). That was wrong: when the hello is refused at install with nothing written, it is still owed at the first tick, in the same poll as the statement (the tester's route above).
- **That left, by this reading, rule (c) and the boot rule;** the hello route was missed.

### Shown

1. **Brute force** (`m08_repro.rs`, `m08_repro.log`, one hold of about 75 s):
   - **The script:** 150 scripted lossy conversations of 120 steps, with sends, 40% loss, ticks, and reboots that change the profile (so statements and answers are owed on S0).
   - **The arming:** every tick of every conversation replayed with the store failing at its first, second or third mutation: 22,623 armed ticks.
   - **Result:** no tick released a frame with the store stopped and no `StoreError`.
   - **Coverage:** in the unarmed runs, 1,651 ticks released frames, but **none released a RESYNC and a DATA frame together**. The script never reached the coincidence, so this run shows little.
2. **Targeted at rule (c) with an answer** (`m08_target.rs`, `m08_target.log`):
   - **The setup:** R sends 100 or 3,000 messages (3,000 is about 94 blocks) to I, which sends nothing. Then R reboots with another profile and states a new generation that wants an answer.
   - **Unarmed:** I's next tick releases the answer alone (`0x01/40`), no RESYNC.
   - **Why:** during R's sends, I's receive path itself released the RESYNC for the stale report (`0x05/38`), so the report was never stale at I's poll. Rule (c) did not reach the poll in this scenario.
   - **Armed** at I's answer tick (first to fourth mutation): every time the answer's commit stopped the store, the tick released nothing and showed `StoreError` once. The next two ticks released nothing and showed nothing.

### What the application is told afterwards (shown, on today's build, in the case where M-08 was shown)

A send after the stopped store returns an error to the caller: `Store(Medium(PowerLoss))`, or `Reject(M08)` when the send's own commit is the one that stops the store. It is not accepted.
- **Reasoning, not shown on S0:** in the swallowed case under the candidate patches, the same holds for a user send, since its commit meets the stopped store.
- **What is never told:** the stop is not shown by the tick that swallowed it or by any later tick; a send or a received frame that needs a commit still reveals it.

### Not known

- **The boot rule at a poll** (`boot_due`) together with an owed restatement was not tested. This is the one path the reading leaves open on S0: a boot RESYNC held at load and released at a later poll, while the profile change made a statement owed.
- **Rule (c) at a poll:** whether some receive pattern lets it reach the poll (for example, frames that move the report without passing the receive path's own rule (c)) is not known.

### Lock holds

- the brute force: two holds of about 75 s (the second for the coverage line);
- the targeted program: under a second, no hold;
- builds under the team cargo lock (the store's `test-util` feature added to a release build of the unpatched libraries; no src change).

**The boot rule** (card U11-M08-BOOT-PATH; `m08_boot.rs` and `m08_boot.log` in the result files; unpatched `c144b89`; each tick after the boot replayed with the store failing at its first to fourth mutation):
- **Shown: not reached, in two cases.**
  - **Case A**, a plain reboot with a changed profile: the boot RESYNC leaves at the load. The first tick releases the restatement alone (`0x01/40`).
  - **Case B**, capped at load (I sent 245 blocks that R never reported): the boot RESYNC still leaves at the load, as the capped announcement, with `WaitingForPeer`. Ticks release nothing while capped. After R's report (`CapReleased`, nothing released on that receipt), the next tick releases the restatement alone.
  - **In both cases**, every armed commit that stopped the store showed `StoreError` in that tick's outputs, with nothing released. A send afterwards returned `Store(Medium(PowerLoss))`, an error the caller sees. No tick released a RESYNC and a DATA frame together.
- **Reasoning:**
  - `load` releases the boot RESYNC (`session/load.rs`, `boot_resync`, before any poll) and so clears `boot_due`. A poll meets the boot rule only if the load did not release it: a Pending session at load, or the load's own commit failing.
  - A Pending session has leased nothing, so `boot_due_at_load` is false.
  - A failed load commit is returned by `load` itself.
  - So on today's build the boot rule does not put a fresh RESYNC and a statement commit in one poll.
- **Not known:** whether some other sequence leaves `boot_due` set into a poll while a statement is owed. Only the two cases above were run. Through rule (c) and the boot rule the swallow stays not shown; through the refused hello at install the tester has shown it on today's build.

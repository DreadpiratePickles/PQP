# U11: why four conversations stay shut for 4 hours (C8B-1 censored cases)

Card U11-RESYNC-TRACE, 2026-11-29, coder-pqp (Claude). Worktree `wt-c8b1`, branch `pqp/u11-c8b1`. This is a trace only: nothing was fixed. The instrumentation was temporary and is saved outside the repository. `git diff -- crates/` is empty. AI work, with no human review and no security claim.

## Verdict

| Seed (cell) | What keeps the gate shut | Class | How it opens, no user sends (S0) | With one user send a minute per side (S0, and S1 the same) |
|---|---|---|---|---|
| 3190 (40%, independent) | I's boot RESYNC is lost, so I → R is dead: every I frame is in a block R does not look at | **(b)** | R's rule (b), then I's rule (g), at 20.96 days (S1: 8.6 h) | 2.4 h: R 8,375 s, I 8,556 s |
| 4199 (40%, bursty) | The same: I's boot RESYNC is lost after a power loss | **(b)** | The same rules, at 54.3 h | 43.6 min (2,616 s) |
| 4070 (40%, bursty) | No dead direction: one answer to R's statement waits through a loss burst | **(a)** | The statement rules, at 7.1 h | 515 s |
| 4135 (40%, bursty) | No dead direction: the same with the sides swapped | **(a)** | The statement rules, at 5.05 h | 323 s |

None of the four is class (c). Each opens by the rules the core follows, without a reboot or a user action. One reading the core makes is open (section 4): `session/window.rs:217` drops a rule (g) trigger that arrives in a block where rule (g) has already acted. In 3190 that drops 3 of the 9 triggers. It delays healing and does not stop it, because the peer keeps reporting. Whether line 602 allows the drop is for the lead to rule.

## 1. Method

Temporary changes, saved as one patch: `scratchpad/rt/resync-trace-instrumentation.patch`. It applies over `scratchpad/c8b1/measuring-mode-driver.patch`.
- **`caps.rs`, `session/statement.rs`:** a `trace: [u32; 16]` field on `CapsView` with the hot resync state:
  - sending position and `a`, `A`, `L`;
  - receive epoch, `b`, `r`, `k`;
  - the RAM flags `heard`, `rule_g_block`, `rule_g_owed` and `boot_due`.
- **`session/sync.rs`:** a print at every RESYNC seal (block, rule set, report).
- **`session/send.rs`:** a print at every block-start decision (owed rules, the RAM flags).
- **`session/window.rs`:** a print at every accepted fresh RESYNC (fields, jump, own sending block, the rules it makes owed).
- **`driver.rs`, for one seed (`CAIRN_TRACE_SEED`):**
  - a line per call that seals, opens or receives a frame, with frame digests;
  - a line per reboot;
  - a state snapshot of both sides every 10 min of node time.
- **`driver.rs`, two more switches:** `CAIRN_C8B1_BOUND_MS` sets the extension bound. `CAIRN_C8B1_SENDS` is the second extension mode: after the ticks of each whole minute, each side tries one `Node::send`, and a K-09 refusal is counted, not treated as an error.

The core changes print and count only, and no behaviour changed. The traced runs reproduce the measured ones exactly (3190 under S1: 245 and 243 statement frames, 154 accepted and 146 `NoTag`). `cairn-sim` draws loss per frame sent, so the same seed and the same sends give the same losses.

Commands (throwaway runner `scratchpad/rt/r.rs`; binaries `r0` with the committed `caps.rs`, `r1` with `scratchpad/c8b1/S1-caps-no-doubling.patch`; built as in the C8B-1 write-up):
- `CAIRN_C8B1=1 CAIRN_TRACE_SEED=<seed> ./r0 <seed> 40 indep|bursty`: no sends, 4 h.
- `CAIRN_C8B1=1 CAIRN_C8B1_BOUND_MS=2592000000 ...`: no sends, up to 30 days. S1 used a 48 h bound.
- `CAIRN_C8B1=1 CAIRN_C8B1_SENDS=1 ...`: one send a minute per side, 4 h.
- Parsers: `scratchpad/rt/story.py`, which lists the RESYNCs with their rules, and `scratchpad/rt/deliv.py`, which matches each sealed frame's digest against the frames the peer received.

All times below are node time from the start of the conversation.

## 2. Seed 3190 under S1, no sends

### Why every I frame finds no tag at R

At 62 s, both of the script's armed power losses strike inside the extension, one after the other:
- R loses power on a carrier commit (`NotCommitted`). It reboots and sends its boot RESYNC (rule (a), block 1).
- I receives that RESYNC, and I's commit of it fails: I's own armed power loss.
- I reboots and seals its boot RESYNC (rule (a)) at its leased block 2. The hello at block 1 had raised the lease to 2.
- That frame is handed to the carrier and lost (the run is 40% independent loss). Rule (a) sends it once (line 602: "After every boot, once per live sending chain").

R still holds receive block b = 0, from the hello at block 1. Its look-ahead covers message blocks b and b + 1 only (§7.5), so blocks 0 and 1. I now sends from (2, 0), so every I frame from here on finds no tag at R.

R's RESYNC window, by line 604 as read under R7-C7, is w = max(b, r + 1) = 2 up to b + 256. So every RESYNC I could send is inside R's reach.

State at the point the direction dies and later (snapshots from the extension):

| Time | I sending (epoch, block, index) | R's window over I's chain | R sending | I's window over R's chain |
|---|---|---|---|---|
| 34 s (end of script) | (0, 1, 3), a = 1 | b = 0, r = 1, k = 1: messages blocks 0 and 1, RESYNCs from block 2 | (0, 0, 2) | b = 0 |
| 62 s (dies) | moves to (0, 2, 0) at boot, a = 2 | unchanged | (0, 1, 0) at boot | b = 0 |
| 634 s | (0, 2, 11), a = 2, A = 0 | b = 0, r = 1 | (0, 1, 10) | b = 1, `heard` = 1 |
| 1 h (3,634 s) | (0, 3, 29), a = 2, (g) owed | b = 0, r = 1 | (0, 2, 28) | b = 2 |
| 2 h (7,234 s) | (0, 5, 25), a = 4, (g) owed | b = 0, r = 1 | (0, 4, 24) | b = 4 |
| 4 h (14,434 s) | (0, 9, 17), a = 6, A = 0 | b = 0, r = 1, `heard` = 0 | (0, 8, 16) | b = 8 |

R → I works throughout: I's window follows R's sending block. I → R is dead from 62 s.

**The healing frame:** any fresh RESYNC from I at a block j ≥ 2. R holds its tag, accepts it, and moves b to j (line 605: "If j' > b + 1, set b := j'"). I's next frame is entry (j, 0), inside R's look-ahead. I's boot RESYNC at block 2 was that frame.

### Every RESYNC sealed in the extension, and its rule

| Time | Sender | Block | Rule | Reached the peer |
|---|---|---|---|---|
| 62 s | R | 1 | (a) boot | yes. I's commit failed (power loss), so it was not applied |
| 62 s | I | 2 | (a) boot | **no** (lost) |
| 1,983 s | R | 2 | (b): R has heard nothing from I since its previous block began | yes. I is in block 3, report 0, so (g) is owed |
| 3,844 s | I | 4 | (g) | **no** |
| 3,903 s | R | 3 | (b) | yes. I is in block 4, where (g) has acted: **dropped** |
| 5,823 s | R | 4 | (b) | yes. I is in block 5, so (g) is owed |
| 7,684 s | I | 6 | (g) | **no** |
| 7,743 s | R | 5 | (b) | yes. I is in block 6, where (g) has acted: **dropped** |
| 9,663, 11,583, 13,503 s | R | 6, 7, 8 | (b) | no (lost) |

### Where I sealed nothing (block starts 3, 5, 7, 8, 9)

- **Rule (b)** is not due, because I hears R every minute (`heard` = 1; `send.rs:77`).
- **Rule (c)** is not due, because I's receive b is at most 8 against L = 4, well under 64.
- **Rule (a)** is due only at boot.
- **Rule (g)** is owed only after I accepts a RESYNC from R reporting I as behind, and it waits for I's next block start (`send.rs:83`, line 602). At blocks 3, 5 and 7 no trigger had arrived yet. At 8 and 9, R's reports were lost.
- **The drops at 3,903 s and 7,743 s:** the gate in `session/window.rs:217` let nothing through:
  ```rust
  if reported.saturating_add(behind) <= block
      && (self.sync.rule_g_block != Some(sending_block) || self.at_announced())
  ```
  `rule_g_block` was set to the block just entered by the rule (g) seal at that block's start (`session/sync.rs:272-273`).

**Phase.** R's block starts trail I's by about 59 s, because both chains advance one statement a minute and R is one block behind. So R's report arrives early in an I block. Every second report lands in a block whose start already carried (g), and is dropped. The result is one rule (g) attempt per two I blocks, 64 statements apart: about 64 min under S1, and about 64 h under S0, where statements are hourly once the interval has doubled.

**Does I send the healing frame again?** Yes. Every rule (g) RESYNC is one, but each is sent once. Outside the cap, nothing retransmits it: line 603 retransmits only while capped, and rule (f) replies only to a flagged RESYNC. I's cap is at A + 240 = block 240, far off.

### The longer runs

- **S1, no sends, 48 h bound.** I's rule (g) RESYNCs at blocks 4, 6, 11, 14 and 16 are lost. The one at block 18, sealed at 30,724 s, reaches R: R jumps to 18, R's gate opens at 30,724 s and I's at 30,905 s (8.6 h). In total I sealed 6 rule (g) RESYNCs and 1 arrived. R sealed 15 rule (b) RESYNCs and 9 arrived, of which the gate dropped 3.
- **S0, no sends, 30-day bound.** The same sequence of blocks, because the losses depend only on the send count. Each I block takes about 32 h, so the block-18 RESYNC leaves at 1,811,044 s and both gates open at 20.96 days.
- **Under S0, no sends, 4 h** (the measured censored case): only 17 and 12 statement frames go in 4 h. I reaches no block start in the extension, and R reaches none either, so no rule (b) or (g) RESYNC is sealed at all.

## 3. The four cases, traced

**4199 (40%, bursty, S0).** The same mechanism as 3190:
- The cause: I's armed power loss strikes at 183 s, in the extension. Its boot RESYNC at block 2 is lost, and R answers I's frames `NoTag` from receive b = 0.
- **No sends:**
  - R's next block start comes at 98,283 s (27.3 h). Its rule (b) RESYNC reaches I, which owes (g).
  - I's next block start comes at 191,884 s (53.3 h). That rule (g) RESYNC reaches R, which jumps to block 4.
  - Both gates open at 195,485 s (54.3 h).
- **Sends mode:** R's (b) comes at 2,134 s and I's (g) at 2,614 s, both delivered. The gates open at 2,615 s and 2,616 s, after 43 K-09 refusals on each side. The gate dropped no trigger in this seed.

**4070 (40%, bursty, S0), R shut.** There is no dead direction and no RESYNC is involved:
- R accepted I's block-1 frames in the script, so its look-ahead (blocks 1 and 2) covers I's block 2 after I's reboot at 61 s, even though that boot RESYNC was lost.
- I's gate opens at 243 s. From then on I sends only its answers to R's statements: an accepted statement with `wants_ack` is answered at the next tick (R7-C8 item 6). R's statement goes out on the doubling schedule, hourly after the first hour.
- **No sends:** I's answers c64 to c77 (14 frames) are all lost on the I → R channel, and c78 reaches R at 25,564 s, when R's gate opens (7.1 h).
- **Sends mode:** R's gate opens at 515 s.

**4135 (40%, bursty, S0), I shut.** The same with the sides swapped:
- R rebooted three times in the script, with boot RESYNCs at blocks 1, 2 and 3. I accepted 2 and 3, so R's frames stay in I's window.
- **No sends:** R's answers c99 to c107 (9 frames) are lost on the R → I channel, and c108 reaches I at 18,184 s, when I's gate opens (5.05 h).
- **Sends mode:** I's gate opens at 323 s.

Why 4070 and 4135 are class (a): `cairn-sim`'s bursty cell is a per-frame two-state chain, not a per-time one (`BURSTY_40`: bad to good 25% per frame, loss 100% in the bad state). A burst lasts a number of frames, whatever the time between them. With no user sends, the only frames are hourly statements and their answers, so a burst of 9 to 14 frames lasts 5 to 7 h. With any traffic, the burst passes in minutes.

## 4. The open reading: rule (g) once per block

Line 602: "(g) On accepting a RESYNC from the peer whose `ack_epoch` is this party's current sending epoch and whose `ack_block` A satisfies j >= A + 2, where j is this party's current sending block: send a RESYNC at the next block start, at most once per block."

What the core does:
- Its marker `rule_g_block` follows the "block for which rule (g) has already acted" field of G1. It is set both when (g) is deferred (`send.rs:231`, the current block) and when (g) is sealed (`sync.rs:273`, the block entered), as decided in `decisions.md` 2026-11-23, M3 Stage D item 2.
- A trigger accepted in the block whose start carried (g) is not owed (`window.rs:217`). It is not deferred to the following block start either.

On the plain words, that trigger asks for a RESYNC at the next block start. That block has carried none yet, so "at most once per block" would allow it. I did not find text that settles which block "once per block" counts.

What it costs here:
- In 3190, it drops 3 of the 9 triggers I accepts. The trigger is not lost for good, because R reports again at its next block start. So the cost is a delay, at most one I block per dropped trigger, not a stall.
- 4199 drops none.

I did not measure the run without the gate, because the card allows no behaviour change.

## 5. What a real pair would see (class (b), the committed schedule S0)

The trace's worst cases under S0:
- **With the application trying once a minute** (sends refused, pacing at the 60 s base interval, `note_gated_send`): one direction dead for 2.4 h (3190) and, in 4199, until 43.6 min into the extension (the power loss is at 183 s, so the direction is dead for 40.6 min).
- **With no traffic:** 20.96 days (3190) and 54.3 h (4199).

No rule bounds this wait short of the cap. Each healing attempt needs one rule (b) RESYNC from R and one rule (g) RESYNC from I to be delivered. I can make an attempt at most once per I block (every second I block in 3190's phase), and a block is 32 of I's own frames. So the wait scales with the time I takes to send 32 to 64 frames, divided by the chance that both single frames arrive.

What the user sees during that time:
- On each side, every direct `Node::send` returns `Err(CoreError::Capability(CapsFailure::K09))`: 142 times on I and 139 times on R in 3190's 2.4 h. An outbox message (R7-C9) waits instead, and is shown waiting once.
- R's `NoTag` answers are silent (M-03), and no status says that a direction is dead.
- Rebooting I, the device whose boot RESYNC was lost, sends a fresh boot RESYNC under rule (a). It clears the state if that frame arrives (`decisions.md`, U11 drain ruling 2).

## 6. What this does not show, and what I am unsure of

- **Simulated channel, smoke seeds only.** These four are the worst of 200 conversations per cell, so the tails are selected. I's rule (g) RESYNCs arrived 1 time in 6 in 3190, against about 60% for its messages. The channel draws loss per frame regardless of type, so I take this to be the seed's luck (about 4%), but I did not check it further.
- **Power losses.** In 3190 and 4199 the dead direction starts with a power loss the script armed, which struck in the extension. A real device can lose power at the same point, but its rate here is the harness's.
- **The sends mode is my construction:** one send per side per minute, on whole minutes. A different send rate changes the times in proportion to the block rate.
- **The block-gate reading in section 4** is a question, not a finding of class (c).
- **4070 and 4135** are class (a) only under the per-frame burst model. On a channel whose bursts end with time, they would not occur in this form.

## 7. The open-gate case, measured by the lead on 2026-11-30 (seed 1005047)

Section 6 and the status page said the state was not measured once the sender's gate is open. A run of 10,000 fresh conversations per lossy cell on the committed harness (base seed 1000000, loss 20%, independent; the code of `P=QP` at `9211754`) ended with one conversation in violation: seed 1005047, `ProbeNotDelivered { from: 1 }`. Run alone, from the harness's own event list:

- R loses power right after promotion; that boot RESYNC (block 1) arrives. The capability exchange does not complete in the scripted part: 24 sends are refused with K-09.
- The drain begins. R's medium is still armed, so the drain reboots R **before** it installs the lossless channels (the committed order). R's boot RESYNC (block 2) is lost. From here I reads nothing R sends.
- I's next capability statement reaches R, so **R's gate opens**. R cannot know that I does not read it.
- R's sends are now accepted: 77 drain messages and R's probe, 78 in all. Each is sealed and put on a lossless channel. **I opens none of them.** Nothing is returned to R's caller but success. On I's side every send is refused with K-09, because I never read R's statement.
- R sends no RESYNC under rule (b) at its block starts 3 and 4: it hears I's statements, so "nothing heard" is false. I is at entry 36 of its block and sends only statements, so its own block start, where rule (b) would act, is far away.
- It ends only because the committed drain reboots both nodes on a refused probe: both boot RESYNCs arrive over the lossless channels, I's gate opens, I's probe is delivered. R's probe is already lost. Totals for the conversation: 79 sent, 1 delivered, 4 reboots for 2 injected power losses.

With the drain fix (then `c2a1926` on the lane `pqp/u11-drain`, applied as a temporary patch; the same patch is `790cabd` on the working branch) the same seed has no violation: the lossless channels are in place before R's reboot, the boot RESYNC arrives, and the conversation heals in 2 drain rounds with 5 of 5 messages delivered and 2 reboots for 2 power losses. So the fix removes the harness's own part in this seed. It does not remove the state: a boot RESYNC lost on the air in the scripted part leaves the same thing, and the harness then sees it only in the drain.

What this adds to the finding: in the open-gate case the loss is **silent at the sender**. A direct `Node::send` returns success for every message while the peer can read none of them, on a link that loses nothing, and no rule of §7.6 ends it while the sender still hears the peer's statements. How long that lasts on a real link was not measured here (the old drain's reboot cut it short at 78 messages); the candidates measurement (card U11-RESYNC-CANDIDATES) counts the user frames lost this way per candidate.

**A second case, the same shape** (the third cell of the same run: base seed 3000000, loss 40%, independent; 1 conversation of 10,000 in violation): seed 3002023, `ProbeNotDelivered { from: 1 }`. Here R's first boot RESYNC (block 1) is already lost on the air in the scripted part, and the drain's reboot then loses the second (block 2). R's gate opens on I's statement and R's next 83 direct sends (82 drain messages and its probe) are accepted and unreadable to I; 84 sent, 1 delivered, 4 reboots for 2 injected power losses. With the drain fix as a temporary patch: no violation, 3 drain rounds, 5 of 5 delivered, 2 reboots for 2 power losses. The second cell of the run (loss 20%, bursty, base seed 2000000) had no violation in 10,000.

Why R's gate opens although I reads nothing R sends now (draft §7.8.5): a side may send user messages once the peer has acknowledged one of its statements, at any time in the past (`acked` above 0, stored, so it survives a reboot). I had read R's statement before the reboot; its acknowledgement reaches R afterwards. The gate records that the peer once read a statement of ours. It does not say that the peer reads us now.

Files (scratch, not durable): the throwaway program and the logs under `scratchpad/seed1005047/` and `scratchpad/seed3002023/`. Nothing was committed in the throwaway worktree.

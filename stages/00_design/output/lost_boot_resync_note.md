# A lost boot RESYNC: silent loss after a reboot. Design note for the owner

**What this is.** A note for one decision of the owner: whether, and how, the resync rules of the frozen specification (§7.6) change. Written on 2026-11-30 by the maintainer session from the traces and measurements of the night (section 13 lists them). AI-written and AI-measured only, on a simulated channel; no human cryptographer; nothing audited; nothing run on a radio. **Nothing is changed:** the resync machine in `crates/cairn-core` and its frozen tests are as they were. Every candidate below was built as a temporary patch in a throwaway worktree and never committed.

"Line N" is line N of `docs/spec/cairn-wire-v0.3.md`. A separate session checked sections 1 to 9.1 claim by claim against these sources; its corrections are in.

## 1. The finding

**A lost boot RESYNC can make direct sends report success while the peer reads none, until a later resync.**

When this happens with the sender's send gate open, it is silent loss: success is returned, the peer reads nothing, and the sender is not told. The frozen specification allows it; no rule of it is broken, and the build follows the specification. The owner's reviewer ranks it as the worst class of fault for a messaging protocol, and the maintainer agrees.

## 2. Words used

- **Block.** Each direction of a conversation uses its message keys in blocks of 32 messages.
- **RESYNC.** A small control frame (38 bytes here) in which a device tells its peer which block it is now sending in, and reports which block of the peer's it has reached.
- **Look-ahead.** A receiver holds the keys of its current block and of the next one. It cannot read a frame from any block beyond those two.
- **Boot RESYNC.** After a reboot a device jumps to a fresh block and announces it in one RESYNC.
- **Send gate.** A device accepts user messages for a peer once that peer has acknowledged one of its capability statements. While the gate is shut, a send is refused with an error (K-09).
- **Dead direction.** One device's frames arrive at the peer and the peer cannot read them. The other direction can be fine.
- **Epoch, ratchet step.** The pair replaces its keys from time to time. A step starts a new epoch, with new blocks starting at 0.
- **Send cap.** A device that has gone 240 blocks without a report from its peer stops sending user messages and asks for one.
- **Harness, cell, drain.** The simulator that runs two devices through scripted conversations; a cell is one loss setting (20% or 40% of frames lost, independently or in bursts); the drain is its closing phase, in which both sides must get one last message through.
- **Frozen oracle.** The tests that pin the specified behaviour and that no agent may change. The one for the resync rules is called m3.

## 3. How it happens

1. **A reboot moves the sender one block ahead.** After a boot a device resumes each sending direction at its next unused block, skipping the rest of the block it was in (line 589), and announces the new block in one RESYNC (line 602, rule (a)).
2. **The peer looks two blocks ahead, which covers one such skip.** The receiver reads frames of its current block b and of b + 1 only (line 585: "two blocks of look-ahead cover one lease skip"). It moves b forward when it accepts a message frame of block b + 1, or when a RESYNC announces a block beyond b + 1 (line 605). A RESYNC that announces b + 1 itself moves nothing.
3. **So a reboot is covered only if the peer has kept up.** If the peer has accepted a message frame of the block the sender was in, the boot block is its b + 1 and the look-ahead covers it. If it has not (those frames were lost, or none was sent, or an earlier boot's RESYNC announced the peer's b + 1, which moves nothing, and no frame followed), the boot puts the sender at b + 2 or beyond. If the boot RESYNC is then lost on the air, every frame the sender sends finds no key at the peer, until one of the repairs of section 4 happens.
4. **In the usual course nothing repeats the boot RESYNC.** Rule (a) sends it once per boot. In the conversations traced, the repair then needs two more frames to get through: the peer sends a RESYNC of its own when it starts a new block having read nothing for a whole block (rule (b)), and the sender answers that with a RESYNC at its next block start (rule (g)). A block is 32 of the sender's own frames, so with little traffic that is a long time.
5. **The sender's gate does not notice.** The gate opens when the peer has acknowledged a capability statement (draft `docs/spec-drafts/v0.4/capabilities.md` §7.8.5). That is a stored fact about the past. It says the peer once read a statement of ours, not that it reads us now. So `Node::send` goes on returning success, until one of the things of section 4 happens.

The two conversations that showed the open-gate case (seeds 1005047 and 3002023, section 5) follow steps 1 to 5: in both it is a second reboot with nothing accepted since the first.

## 4. What ends it, and what bounds it

A dead direction ends when a RESYNC of the sender that announces its block reaches the peer, or when the pair starts a new epoch. In the order seen:

- **The peer's rule (b) and then the sender's rule (g)** (step 4 above). This is what repaired the two conversations traced to their repair (seeds 4199 and 3190), with a send attempt a minute: after 40.6 minutes and after 2.4 hours. In both the sender's gate was shut, so its sends were refused, not lost. The two conversations with the gate open (seeds 1005047 and 3002023) were cut short by the old harness before any repair.
- **Another reboot of the sender**, if its new boot RESYNC arrives (rule (a)). A user who power-cycles the device whose RESYNC was lost clears it this way. Nothing tells the user to.
- **A ratchet step.** The side whose turn it is proposes a step after 32 frames of its own (line 725) and repeats the proposal in every data frame (line 727). If that side is the one that can still be read, the peer answers in the new epoch, whose blocks start at 0, and the direction is back. Seen in the planted case of section 8 (b): 53, 51 and 47 messages went unread before it (seeds 1, 2 and 3). If the turn is the dead side's, its proposal is unreadable too and this route is closed until the direction is repaired another way.
- **The send cap.** A sender that gets no report from its peer stops after 240 blocks of an epoch, at most 7,680 frames (lines 603 and 607). It then sends a RESYNC that asks for an answer, repeats it, and is released when the answer arrives. **This is the bound on the loss: it is large.**
- Rules (c), (e) and (f) of line 602 also send RESYNC frames; they are not what repaired the conversations traced.

## 5. What was measured first

| What | Result | Where |
|---|---|---|
| A run of 10,000 fresh conversations per lossy cell, on the harness as merged in `P=QP` | 2 of 40,000 in violation, both this case, both `ProbeNotDelivered` (the last message of one side was not delivered) | session log of 2026-11-29, second run |
| Seed 1005047 (loss 20%, independent) | 78 direct sends in a row accepted over a lossless link, none read by the peer | trace, section 7 |
| Seed 3002023 (loss 40%, independent) | 83 direct sends in a row accepted, none read | trace, section 7 |
| How long a dead direction lasted with the sender's gate **shut** (sends refused, one attempt a minute per side, loss 40%; the two worst of 200 conversations per cell) | 2.4 hours (seed 3190), about 41 minutes (seed 4199) | trace, sections 2 to 5 |
| The same two with no traffic at all | 21 days, 54 hours | trace, "The longer runs" and section 3 |

Two things about these numbers.

- **The harness lost the RESYNC itself in seeds 1005047 and 3002023.** Its drain rebooted a device before it switched the channel loss off. That is fixed (unit U11-DRAIN-FIX), and with the fix both seeds end with no violation. The state is the protocol's, though: the same RESYNC lost on the air leaves it, and the old harness could hide such cases behind a reboot of both devices. So "2 of 40,000" is how often the old harness happened to show the case, not how often the case occurs (section 8).
- **The 78 and 83 are where the old harness cut the run short**, not the length of the loss.

For scale: the core does not confirm the delivery of a user message, and it does not send one again. In the 20% independent cell of that 10,000-conversation run, 732,430 messages were sent and 582,436 delivered (the run's log is in the session's scratch folder, not in the repository); most of the rest were lost on the channel, and no sender was told. That is how the frozen specification is written. What this finding adds is different in kind: the loss in one direction is total while it lasts, and it lasts until one of the repairs of section 4.

## 6. Why nothing tells the sender

- **While the sender's gate is shut**, every `Node::send` is refused with K-09, so the user sees that something is wrong, though no status names the cause. This is the case of seeds 3190 and 4199.
- **Once the gate is open**, nothing is refused. The peer answers an unreadable frame with nothing (a frame with no key is dropped silently, M-03, by design: the peer cannot tell it from noise or from someone else's traffic). The sender has no acknowledgement of a user message to miss. This is the case of seeds 1005047 and 3002023.
- What a side does learn about its peer's reading comes from the report fields of the peer's RESYNC frames (line 601), from the acknowledgement of capability statements (draft §7.8.5), and from a ratchet step completing. A RESYNC is a rare control frame and statements stop once acknowledged, so their absence means nothing today.

## 7. Would the inbox's receipts (R7-C11) let the sender detect it?

**No.** A receipt in R7-C11 is the receiver's own record that it accepted a message, kept on the receiver's storage until its application has stored the body (draft `docs/spec-drafts/v0.4/inbox.md`, §8.6.3). Nothing of it travels back to the sender. The first round of that design had an acknowledgement, and it too was local (`Node::ack`, the application telling its own device); it was withdrawn in round 2 (`stages/00_design/output/inbox_design.md`, section 13).

Three further points:

- The inbox draft describes the same class for its own refusals (§8.6.5): on LoRa, while a receiver refuses frames, "a refused frame is lost, and the session's later frames are lost too until a RESYNC lands". On the mailbox carrier the sender does eventually see an error there (the queue's quota fills). The inbox is off by default.
- The outbox (unit U6) does not help either: it keeps a message until it can be sent, and it has no way to know that a sent message was read.
- What does travel back and could carry a detection: the acknowledgement of capability statements, and the report fields of RESYNC frames. Candidates D and R1c in section 9.2 are built from those two.

## 8. How often it happens in simulation

Two measurements made since. They differ in set-up (hours of one send a minute against a short scripted conversation), so they are not one rate. Neither is a radio.

**(a) After the scripted conversation, one send a minute per side for hours** (the implementer's measurement; today's rules; 200 conversations per cell at 40% loss; the channel keeps losing 40%). Counted: user messages for which `send` returned success and whose frame reached the peer and found no key there at its first arrival.

| Cell (40% loss) | Conversations with any such message | Such messages | Conversations with one direction dead for more than 10 minutes | of those, the sender's gate was open when it began | Worst time to heal |
|---|---|---|---|---|---|
| Independent loss | 6 of 200 | 217 | 3 | 2 | not healed after 4 hours (1 conversation) |
| Bursty loss | 25 of 200 | 869 | 17 | 16 | 3.6 hours |

The worst single conversation (seed 4175, bursty): 129 messages of one side arrived unreadable over 3.65 hours, with that side's gate open at every one, and none of the other side's arrived unreadable. About 219 sends fell in that time; the channel lost the others.

With no traffic at all after the script, 3 conversations (independent) and 19 (bursty) had not healed after 4 hours. "Healed" means both gates open and both directions readable by the measuring code's own test, so a conversation whose gate is still shut counts as not healed even with no dead direction.

**(b) The count in the acceptance harness itself. The gate passes silent loss today.** A new count (unit U11-SEE, built on the lane `pqp/u11-see`, not merged) follows every message that was accepted for sending and reports those that reached the peer and were never delivered. A frame the channel lost is not counted, and a message whose frame met a power cut is never counted. On the first 50 conversations of each lossy cell of `make accept-smoke`:

| Cell | Messages accepted, arrived and never read | Conversations | The gate's verdict |
|---|---|---|---|
| 40% bursty | 165 | 4 of 50 | 0 violations |
| 20% bursty | 25 | 2 of 50 | 0 violations |
| 20% independent | 1 | 1 of 50 (another cause, see below) | 0 violations |
| 40% independent | 0 | 0 of 50 | 0 violations |

The tester traced two of these conversations. Seed 4011 (40% bursty, 65 messages) is this finding: the device loses power twice, neither boot RESYNC is read by the peer, and its messages arrive unread through the rest of the conversation until the peer's own RESYNC and a ratchet step bring the direction back. Seed 1045 (the one message at 20% independent) is a different cause: after a power cut the harness sent the message again at once, and on the reordering channel it overtook the boot RESYNC that would have made it readable. One message was lost and the direction was never dead. It is still a message that was accepted, arrived and was never read. The other five conversations are not traced, so their figures may hold some of this second kind. (Added later the same night: the harness now sorts every such message into one of two classes, and the tester's own run agrees with the implementer's on every seed. Of seed 4011's 65 messages 64 are of the dead direction and 1 is of the second kind: the last message of the dead period was handed to the peer before the RESYNC that ended it.)

Over all 200 conversations of each lossy smoke cell, by the tester's run of that build: 564 such messages in 24 conversations at 40% bursty, 153 in 5 at 40% independent, 128 in 8 at 20% bursty, 1 in 1 at 20% independent. That is 846 messages in 38 of 800 conversations: 826 of the dead direction, and 20 of the second kind in 19 conversations. No other violation in any of them.

The same unit plants the case with no channel loss at all (two reboots of one side in a row, the second boot RESYNC dropped): 53, 51 and 47 accepted messages reach the peer unread in its three conversations (seeds 1, 2 and 3), and the gate reports no violation.

**What these numbers are and are not.** A session of another model family recomputed four columns of table (a) from the raw result files with its own script (28 rows) and found no differing cell in them, and re-ran four conversations to the byte (with the setting the published runs used: 4 further hours of traffic after the heal). Its caveats, which stand:

- The count in (a) is "unreadable at first arrival". A frame the channel lost is not in it. A message is not taken out again if a later copy is read (duplicates are 2% of frames).
- The count in (a) covers the whole run, so the scripted part is in it as well as the hours of one send a minute.
- In 45 of the 400 conversations of each traffic run a device rebooted inside the measured hours; the result files do not say which of those reboots were scripted power losses. A boot RESYNC then meets the lossy channel: that is the event under study, at the harness's rate of power losses, not at a real device's.
- "Gate open" means open when the dead stretch began. A dead stretch can be closed by the measuring code's "readable" test with no frame accepted.
- 200 conversations per cell in (a), 50 in (b); one or two loss rates; one traffic pattern; one simulated channel.

## 9. The candidates

All figures in 9.1: 40% loss, 200 conversations per cell, same seeds, same measuring code; "traffic" is one send a minute per side after the script, "idle" is none. "Messages" is the count of section 8 (a): accepted, arrived, unreadable. It is not all messages lost.

### 9.1 The three first candidates change how fast a dead direction heals. None removes the silent loss.

| | What changes in §7.6 | Messages, independent / bursty (conversations) | One direction dead for more than 10 minutes, independent / bursty | Worst heal with traffic, independent / bursty | Idle: not healed after 4 hours, independent / bursty | RESYNC frames sent again, per 200 conversations (traffic) |
|---|---|---|---|---|---|---|
| Today | | 217 (6) / 869 (25) | 3 / 17 | not healed (1) / 3.6 h | 3 / 19 | 0 |
| **R1**, slow pacing | The sender sends its last RESYNC again, byte for byte, 60 s after it and then at doubling gaps up to one hour, for as long as no report of the peer shows the announced block inside the peer's look-ahead | 36 (6) / 132 (24) | 1 / 1 | 14.7 min / 44 min | 0 / 1 | 287 / 320 |
| **R1**, every 60 s | The same, at a fixed 60 s | 25 (6) / 106 (24) | 0 / 0 | 8 min / 6 min | 0 / 0 | 1,191 / 1,272 |
| **R2** | A rule (g) trigger that arrives in a block whose start already carried rule (g) is kept for the next block start (today it is dropped) | 194 (6) / 700 (25) | 3 / 17 | 3.5 h / 3.0 h | 3 / 19 | 0 |
| **R3** | Rule (g) acts at once instead of at the next block start | 163 (6) / 546 (25) | 3 / 14 | 2.6 h / not healed (1) | 3 / 17 | 0 |
| R2 and R3 together | | 106 (6) / 434 (25) | 3 / 14 | 61 min / 107 min | 3 / 17 | 0 |

Reading it:

- **The number of conversations that lose messages does not move** (6 and 24 or 25 in every row). Each of these candidates repairs a dead direction after it has formed; none stops a side from accepting sends while it is dead. R1 cuts the number of such messages to about a sixth (1,086 to 168 over both cells), because the repeat usually gets through within minutes.
- **R1 is the only one that helps much on a quiet link.** R2 and R3 act on rule (g), which needs the peer to have sent a RESYNC first, and a quiet peer sends few.
- **R1 as built does not know when to stop.** The sender learns that its RESYNC arrived only from a RESYNC of the peer, and a peer that received it has no reason to send one. So the repeats go on (at the slow pacing, hourly) until the peer happens to send a RESYNC. At a fixed 60 s that is a 38-byte frame every minute for as long as the link is otherwise quiet: 20,674 and 22,926 repeats per cell of 200 conversations in the idle runs, over up to 8 hours each. A change that asks the peer for an answer does not have this problem (R1c, section 9.2).
- R1 repeats a frame byte for byte, which the specification already allows for a capped sender (line 603); no key is used for a second plaintext.
- R2 alone does little (messages fall by 18%, and 5 of 400 conversations change): the kept trigger can still be cleared without a frame.
- R3 settles an open reading of rule (g), "at the next block start", which is on the list for the human review either way. As built it decides everything the sender owes at that moment, not rule (g) alone.
- R1 with R2 gives the same 800 results as R1 alone.

### 9.2 Three candidates aimed at the silent loss itself

What each one changes, as built in its temporary patch:

- **R4. A RESYNC that announces b + 1 moves the receiver too.** A change at the receiver (line 605). Today only a RESYNC beyond b + 1 moves b, so a boot RESYNC that arrives can leave the peer one block short for the next boot (step 3, third case). With R4 a boot RESYNC that arrives always leaves the peer with its full look-ahead. It does nothing when the peer is behind because message frames were lost and the boot RESYNC is lost as well.
- **D. After a boot, sends are refused until the peer has acknowledged a statement made after that boot.** A change in the capability layer (draft §7.8), not in §7.6. Every boot states a new generation of its capability statement, and the gate stays shut (K-09) until the peer acknowledges that generation. The acknowledgement can only come from a peer that read a frame sent after this boot, so an open gate would again mean "the peer reads us now", at least once per boot. It repairs nothing: it turns silent loss into a refusal the user sees. **As built in its patch, D is wider than a boot** (found by the trace of its failing tests, after this note first went out): the patch refuses whenever a generation is owed, and a generation is also owed, with no boot at all, after the heal of a store rollback (draft §7.8.5 step 2, K-06, which sets the own generation one above the acknowledgement it received). Every figure for D in this section is of that wider patch. What the maintainer recommends is D restricted to a boot (section 10); that form needs a mark set at load, is not what was measured, and is being measured as this is written.
- **R1c. A boot is capped until acknowledged.** A change in §7.6 that reuses what the specification already has for a capped sender. The boot RESYNC carries the flag of a capped sender's RESYNC, so the peer answers it (rule (f)). Until the peer's report covers the boot block, user sends are refused as capped (the specification's "waiting for peer" state), and the RESYNC is repeated byte for byte every 60 s. The repeats stop when the answer arrives, which is the stop R1 lacks.

Measured as in 9.1 (40% loss, 200 conversations per cell, one send a minute per side after the script; "independent / bursty"). "Refused" is the number of those minute-by-minute sends that were refused with K-09 (the capability gate), of roughly 96,000 to 100,000 per cell. A send refused as capped, which is how R1c holds a send, is NOT in that column: the measuring code did not count it. The three R1c rows therefore understate what R1c refuses, by an amount the tables do not give.

| | Messages accepted, arrived, unreadable (conversations) | One direction dead for more than 10 minutes (of them with the gate open) | Worst heal with traffic | Idle: not healed after 4 hours | Sends refused | RESYNC frames sent again |
|---|---|---|---|---|---|---|
| Today | 217 (6) / 869 (25) | 3 (2) / 17 (16) | not healed (1) / 3.6 h | 3 / 19 | 306 / 121 | 0 |
| R4 | 174 (3) / 676 (20) | 1 (1) / 13 (13) | not healed (1) / 3.6 h | 1 / 16 | 27 / 39 | 0 |
| R1c | 367 (30) / 328 (27) | 5 (4) / 7 (5) | 2.3 h / not healed (1) | 3 / 2 | 127 / 316 | 313 / 621 |
| R1c and R4 | 115 (15) / 379 (25) | 3 (2) / 11 (9) | 46 min / not healed (1) | 1 / 4 | 118 / 315 | 244 / 606 |
| **D** | **0 (0) / 0 (0)** | 9 (0) / 26 (0) | not healed (1) / not healed (2) | 14 / 49 | 1,465 / 3,552 | 0 |
| **D and R1 (slow pacing)** | **0 (0) / 0 (0)** | 2 (0) / 0 (0) | 32 min / 29 min | 6 / 27 | 424 / 749 | 377 / 426 |
| R1c and D | 16 (4) / 24 (6) | 6 (0) / 6 (1) | 46 min / not healed (1) | 6 / 20 | 993 / 1,680 | 386 / 627 |

The two seeds that first showed the open-gate case, run again under each candidate (unreadable accepted messages; 78 and 83 today): R1 9 and 14; R2 and R3 78 and 83; R4 0 and 83; R1c 0 and 0; D 0 and 0.

Reading it (the implementer's analysis is in `stages/03_verify/output/u11_silent_loss_candidates.md`):

- **D removes the loss in every run measured**: both seeds, both cells, with traffic and idle, and also at 0% and 20% loss. The reason is in its construction: the acknowledgement it waits for can only come from a peer that has read a frame sealed after this boot, at the position the sender still holds when the gate opens.
- **D alone repairs nothing.** While the boot RESYNC is lost, this boot's statements are unreadable too, so the gate stays shut until the direction heals the old way. The user is refused instead of being lost: 1,465 and 3,552 refused sends of about 97,400 and 100,000, against 306 and 121 of about 96,400 and 98,600 today. Measured wait after a boot until sends are accepted again, with traffic: at 0% loss 1 second (worst 3); at 20% a median of 1 second and a worst case of 26 minutes; at 40% a median of 3 seconds, one boot in a hundred over two hours.
- **D with R1 repairs as well**: no unreadable message, no direction dead for more than ten minutes in the bursty cell and 2 in the independent one, worst heal about half an hour, a quarter of D's refusals. After a boot, one in a hundred waits 15 minutes at 40% loss.
- **D costs one statement exchange per boot** (two frames when nothing is lost). Statement frames per conversation rise from 3.9 and 2.5 to 16.4 and 28.7 (D alone) or 9.9 and 12.7 (with R1). A peer on today's build needs no change: it acknowledges the new generation as it does any change of a statement. The stored generation counter then rises by one per boot and runs out after about four thousand million boots.
- **With no traffic, D heals worse than today**: 14 and 49 conversations not healed after 4 hours against 3 and 19 (with R1: 6 and 27, where R1 alone leaves 0 and 1). Traced since, in two conversations; by the implementer's reasoning from those two traces, no RESYNC timer is delayed. It is partly the measure and partly real. "Healed" needs both gates open, and under D a gate is shut after every boot until the acknowledgement gets through. Of D's 14 and 49 unhealed conversations, 3 and 15 have both directions readable at 4 hours and only a gate shut; 11 and 29 have a direction unreadable; 5 of the bursty ones could not be judged. In the first conversation traced (seed 3018) the booted side's statement is resent on the existing schedule, which doubles up to an hour; three copies arrive, all three acknowledging answers are lost, and with no traffic nothing hastens the next: the gate is still shut at 4 hours, and any send of that device in between is refused. In the second (seed 3020) the run itself changes, because refused sends write less to the store and the planned power cuts fall elsewhere; the refused side's user messages are never sent, so the peer's position for that direction does not advance; when that side's next boot RESYNC is then lost, which is chance, nothing else carries the position, and the direction is dead and still dead at 4 hours, with sends refused, not lost. Of the 40 with a direction unreadable, the other 39 were not traced, and that they follow this conversation is a reading; of all 63, two were traced.
- **R1c does not do what the maintainer expected. It moves the loss to the peer.** The booted side's own sends are held, and both seeds go to 0. But its flagged RESYNC, repeated every minute, makes the peer answer each time, and every answer is a fresh RESYNC that moves the PEER one block on. Two answers lost in a row put the peer two blocks ahead of what the booted side can read, and the peer did not boot, so its gate is open: its sends are now the ones accepted and unreadable. The number of conversations with a loss goes up, to 30 and 27. The implementer also built a corrected variant, which leaves the state only when the peer's report covers the block announced now; it loses less and repeats many more frames, and in 12 of its 15 conversations with a loss the losing side was the one that had not booted (3 not attributed; the implementer first wrote 9 of 11 from files that were still being written, and corrected it). By the implementer's reading of the code, not measured, R1c also makes an existing lever easier for a relay that can drop frames: today such a relay can kill a direction silently by dropping two RESYNC frames in a row when the device happens to send them; under R1c the booted side's repeats make the peer send them on demand.
- **R4 is cheap and partial.** It removes the route "a boot RESYNC arrived, the next one is lost" (seed 1005047 goes to 0) and nothing else (seed 3002023 stays at 83). No extra frames. It spends skipped-key room, up to one block's unused keys per such RESYNC: that is by reading, and was not counted in the runs.
- **Not covered by D:** a direction that dies without a boot of its sender. By the implementer's reading of the code this needs two RESYNC frames of that sender lost in a row, each announcing a new block; it is the same route R1c opens on purpose. D as designed is tied to the boot (its patch also acts after the heal of a store rollback, which is not this case either). R1's repeat would shorten such a case and would not stop sends during it. In the runs measured under D it did not happen (0 unreadable messages), which says it is rare there, not that it cannot happen.
- **What D breaks in the existing tests** (run with D's patch alone; only D was run, the other candidates are "not run"):
  - The frozen m3 oracle of the resync machine passes unchanged, 76 of 76, and the m1 target 23 of 23.
  - Four tests of the capability oracle fail (`conformance/tests/c8`: `c8_acknowledged_rollback_moves_own_generation`, `c8_older_statement_is_refused`, `c8_statement_survives_reboot`, `c8_store_rollback_is_healed`) and one of the inbox oracle (`conformance/tests/inb`: `inb_off_by_default_is_unchanged`). Both are conformance tests that no agent edits (protected as test files; they are not in the hash manifest). Read since, the first failing assertion of each: all four capability units get the refusal K-09 where they expect the size check to answer. In two of them the send follows a reboot, which is D on purpose (`c8_older_statement_is_refused`, `c8_statement_survives_reboot`). In the other two the refused send follows the K-06 heal (`c8_acknowledged_rollback_moves_own_generation`, `c8_store_rollback_is_healed`). In the first of these no boot comes before it, so that refusal comes from the patch being wider than a boot. In the second a reboot comes before the K-06 statement, so a D restricted to a boot may refuse there too. How many of the four fail under the restricted form is not known: the two reboot units are expected to fail by design (not measured), and the measurement in work counts all four. The inbox unit compares a transcript digest with a stored one, and D's restatement at each load changes it (by reasoning: the digest does not say which byte). Only the first failing assertion of each unit is known; later ones in the same units may fail too.
  - 45 tests of `cairn-core` fail (48 with the pairing and test-hook features): by the implementer's sorting, 34 send right after a load and get the refusal, 6 expect another refusal and get this one first, 5 count something D changes. None of them is a safety assertion, by its reading.
  - The five smoke cells of the acceptance gate report 4 conversations with the violation `LinkFirstSendRefused` (seeds 2075 and 2100 at 20% bursty, 4056 at 40% bursty, 27 of the internet-basic cell): a pair that had completed the link exchange had its first send refused. Traced since, all four: it is D doing what it is built to do. The pair's first send after the link meets the power cut the conversation plans there; the device reboots and restates its generation; the harness offers the same message again at once and is refused. In the one conversation timed (seed 4056) the peer's acknowledgement arrives 800 ms later and the device's next send is accepted; the refused message itself is not offered again by the harness. The other three are the same case and were not timed. No acknowledgement was lost, and today's build has no violation on any of the four. So with D the gate's rule "the first send after the link is accepted" (ruling R7-C8) has to be ruled again for a reboot that falls between the link and the send (decision 6 in section 12).

### 9.3 A second class: a message that overtakes its own boot RESYNC. Does R1, R2 or R3 cover it?

Found by the tester while tracing the count of section 8 (b), seed 1045 (20% independent loss). A device's send fails at a power cut. It reboots and its boot RESYNC goes out. The message is sent again at once, so the RESYNC and the message are on the air together, and the channel, which may reorder frames, hands the peer the message first. The boot block is beyond the peer's two blocks until the RESYNC is read, so the message finds no key and is dropped. The RESYNC arrives next and everything after it is read. One message is lost; the direction is never dead; the sender is told nothing.

It is the same root as the main finding (after a boot the sender's block can be out of the peer's reach until one RESYNC is read) with a different trigger (order instead of loss). The simulator makes it likely, because it sends the failed message again the instant the device is back. An application that retries a failed send right after a restart, on a link that can reorder, could do the same; that was not tried.

**Does R1, R2 or R3 cover it? By reasoning, no; this was not measured as a class of its own.**

- R1 repeats the RESYNC. Here the RESYNC arrived. The message was dropped before it, and the core never sends a user message again.
- R2 and R3 change how rule (g) answers a RESYNC of the peer. Rule (g) is not involved.
- The measurement agrees as far as it goes: under R1, R2 and R3 the number of conversations with any unreadable message stays about where it is (6 in the independent cell under each; 24 or 25 against 25 in the bursty one; section 9.1). Those runs are at 40% loss, seed 1045 is at 20%, and the measuring code did not separate the two classes, so this is not proof.

What would cover it, again by reasoning: R4 in the cases where the boot block is out of reach only because an earlier boot RESYNC moved nothing; D, in the form measured and in the form recommended, because it refuses every send made after a boot until the peer has acknowledged a statement made after that boot, so no message is on the air beside the boot RESYNC. R1c only on the boots where it enters its waiting state, and by the implementer's figures most boots do not enter it. D measured 0 unreadable messages in every cell; that is a total, since the measuring code did not separate the classes.

The acceptance harness now names the class of every such message it counts (unit U11-STRICT, built on its lane and not merged as this is written): "dead direction" or "overtaken RESYNC". Its figures were confirmed by the tester's own run. The tester's edge-case review of the unit found no input that turns a new case into exit 3 or 0; what it did find (a print limit that could hide the seed of another violation, a list line accepted twice, an incomplete list) is fixed on the lane. **The second class is not a single odd case, and it is wider than a boot:**

- In the 800 conversations of the four lossy smoke cells it has 20 messages in 19 conversations, against 826 messages of the dead direction: few messages, many conversations.
- It is the only loss of some conversations (seeds 1045, 2058 and 4127: one message each) and it sits beside a dead direction in others (one message in each of seeds 4011 and 4020, one on each side in seed 4079).
- The tester traced three of them from the run's events (seeds 4011, 2058, 4127). In each the message was sealed as the first entry of a new block in the same send call as that block's RESYNC, and the channel handed the message over first. In seed 4011 that RESYNC is the one that ends the dead period (rule (g) at a block start), not a boot RESYNC. By the tester's reading of line 605, not by a run, each message would have been readable had the RESYNC arrived first. Whether a boot preceded the RESYNC in seeds 2058 and 4127 was not determined.
- So the question "does R1, R2 or R3 cover it" keeps its answer, no by reasoning, and what was said above about D holds for the variant at a boot only. For the variant at a block start nothing was reasoned through; D's measured 0 is a total over cells that hold these seeds.

## 10. Recommendation

The maintainer's, for the owner to accept, change or reject. It is a direction for a design round, not a design.

1. **Take D, restricted to a boot: after a boot, a device refuses user sends to a peer until that peer has acknowledged a capability statement made after the boot.** The D that was measured is wider: its patch also refuses after the heal of a store rollback, with no boot. Whether that extra refusal is wanted is a design question (it is the same evidence rule applied to a restatement); the maintainer's reading is that this finding does not need it. The recommendation is the restricted form, and its measurement is in work; until it is in, every figure quoted for D is of the wider patch. That wider patch is the only candidate that removed the silent loss in every run. D does so by construction and not by timing, needs no new frame or field and no change at the peer, and touches the capability layer (draft §7.8), not the frozen §7.6: the frozen m3 oracle passes unchanged under the patch measured. It is not free in the tests: under the patch measured, four tests of the capability oracle and one of the inbox oracle fail; the count for the restricted form is not known yet (section 9.2). Either way those oracles would be changed and frozen again, which is the owner's gate. Its price is honest: a user who sends right after a restart on a bad link gets "not yet" instead of a success that is not one.
2. **Add a repeat of the boot RESYNC (R1) so that the refusal is short** where it comes from a lost boot RESYNC, and let the acknowledgement that opens D's gate be what stops the repeats. The repeat does not shorten a refusal that comes from lost acknowledgements (item 5). That last part is the maintainer's proposal and was not built: the R1 measured stops on the peer's RESYNC report and, on a quiet link, repeats hourly without end. This part changes §7.6 and the frozen m3 oracle.
3. **Do not take R1c.** Its figures looked like the answer on the two seeds and it creates the same loss on the other side.
4. **R4 is worth its own decision**: small, receiver-side, no airtime, removes one route and, by reasoning only, the cases of the second class of section 9.3 in which the boot block is out of reach because an earlier boot RESYNC moved nothing. It changes line 605 of the frozen specification.
5. **Before any of it is built:** measure D restricted to a boot together with the repeat of item 2 (in work); rule again the gate's "first send after the link" for a reboot between the link and the send (decision 6); decide what bounds D's refusal when the acknowledgements are lost on a quiet link, where in the traced case the gate was still shut after 4 hours, because the statement's resend interval doubles up to an hour and each acknowledgement was lost (the repeat of item 2 resends the boot RESYNC and, as far as the trace shows, no statement and no acknowledgement, so it is not an answer to this, and no candidate of this note is. A change of the statement's resend schedule would act on exactly this doubling; that schedule is the open R7-C8 question, and a variant that never doubles was measured for the gate's opening time on the page `stages/03_verify/output/u11_c8b1_measurement.md`, not for D); decide what the application is shown while sends are refused after a boot; and decide whether the route without a boot (two RESYNC frames lost in a row) needs its own answer.

If the owner prefers to change nothing in the protocol for now: the finding stays open and named, and the acceptance gate reports it on every run (decision 3 in section 12).

## 11. What this note does not show

- **Nothing here was run on a radio.** Every figure is from one simulated channel with two loss patterns. Airtime is not costed: the repeats of R1 and R1c are 38-byte frames, and nobody has set them against a regional duty-cycle limit.
- **The rates are the simulator's.** How often a real device reboots, and how often a real boot RESYNC is lost, is not known. The scripted conversations are built to reboot devices and cut their power; how that compares with real use is not known either.
- **The candidates are measuring patches, not designs.** Each was written during this one night by the deep-tier implementer as a measuring patch, run through the measuring code, and kept out of every branch. None has had a design round, an oracle, a test-first build or a review. None has had a security review: the implementer read R1c for what a relay that drops or replays frames could do with it (its page, Part C), by reading and not by test, and nobody has done that for D, R4 or the others (for example: a flagged RESYNC makes the peer answer; a RESYNC that moves the receiver spends skipped-key room).
- **Small samples.** 200 conversations per cell for the candidates, 50 per cell for the count in the acceptance harness. The candidates' table is at 40% loss; only D, R1c and their combinations were also run at 0% and 20%.
- **The count in the acceptance harness (section 8 (b)) is new.** It is a lower bound: a message the channel lost is not counted, and a message whose frame met a power cut is never counted. It counts every accepted message that arrived and was never read, whatever the reason; of the seven conversations it found in the first 50 per cell, two are traced in full (one is this finding, one is a message that overtook its boot RESYNC); the others are sorted into the two classes by the harness's rule and not traced.
- **`main` has the same specification text** (§7.6 included) and was not measured. Its resync code is not identical to `P=QP`'s: the receiver differs by 18 added and 9 removed lines.
- No human has reviewed any of this. All reviews of the night after 01:43 were by sessions of the same model family as the author; only the recomputation of four columns of table 8 (a), and the re-run of four conversations, were by another family.

## 12. Decisions for the owner

1. **Does §7.6 change?** If the owner says nothing, nothing changes: the resync rules and their frozen tests stay as they are, and the finding stays open and named on the status page and in the README.
2. **If it changes, which candidate** (section 10 gives the maintainer's recommendation). R1, R2, R3, R4 and R1c change §7.6 of the frozen specification and with it the frozen m3 oracle. D as patched changes only the capability layer (the draft §7.8, three places in one file, nothing in the resync code). Under its patch the frozen m3 oracle passes unchanged (76 of 76); four tests of the capability oracle and one of the inbox oracle fail, so D changes those two oracles, and the draft §7.8. Those counts are of the patch as measured. In one of the four the first failing assertion comes from the patch's extra width, with no boot before it (section 9.2); how many fail with D restricted to a boot, as recommended, is not known, and the measurement in work counts them. Re-freezing the specification or an oracle is the owner's gate. The work after the decision: a design round on the chosen rule, new oracle tests by a tester, a deep-tier build, a review, and the acceptance runs again.
3. **The acceptance gate and this loss.** With the drain fixed, the gate as merged in `P=QP` reports no violation for any of these conversations. The CTO, the agent that reviews and approves this run's merges for the owner, has made it a condition of the next merge that a message which arrived and was never read is a violation of the gate, with no switch to turn it off, and has fixed the form. The runner gets three outcomes: exit 0 when clean; exit 1 for any other violation, or for a never-read case that is not on a list of known cases with exactly that count; exit 3 when the only violations are known never-read cases, each printed with its class, with a last line `OPEN OWNER RULING: silent loss, N messages in M conversations`. Exit 3 is never read as a pass. Until the owner rules, a merge into `P=QP` needs both suites at 0 or 3 with the printed counts, and a rise over the last merged figure blocks. That is built on its lane (unit U11-STRICT) and not merged as this is written. Its consequence is the owner's to know: on today's protocol `make accept-smoke` and `make accept` then end at 3 and are reported as failed by make (measured on the lane's build: 846 such messages in 38 of the smoke suite's 800 lossy conversations, 7,102 in 275 of the accept suite's 8,000), until decision 1 is taken and built; exit 3 is removed in the same unit as the fix.
4. **Rule (g)'s open reading** ("at the next block start", candidate R3) goes to the human review of the specification whatever is decided here.
5. **`main`** carries the same specification text, §7.6 included. Nothing of this night goes into `main`; whether the finding is stated there is the owner's.
6. **If D is taken: the gate's rule "the first send after the link is accepted"** (ruling R7-C8, the violation `LinkFirstSendRefused`). Under D that rule failed in the four conversations traced; in each, a power cut rebooted the sender at the pair's first send after the link, and the reboot shuts the gate until the peer has acknowledged the new generation (800 ms in the one conversation timed; no acknowledgement was lost; the refused message was refused to its sender and never sent). The owner decides between two readings. The first is the trace's own suggestion: the rule becomes "the first send after the link is accepted unless a boot came between", for example by not counting a send whose first attempt ended in a power cut. The second is the maintainer's reasoning and is in no trace: the rule stays and D gets an exception for the first send after the link, which would let a send through after a boot whose RESYNC may have been lost, the case D exists to close (in the one conversation traced event by event, seed 4056, the boot RESYNC arrived; the other three are reported as the same case). The maintainer's recommendation is the first: the refusal is D doing its job.

## 13. Sources

- The traces: `stages/03_verify/output/u11_resync_stall_trace.md` (sections 2 to 7), `stages/03_verify/output/u11_c8b1_measurement.md`.
- The rulings so far: `stages/00_design/output/decisions.md`, the entry "a lost boot RESYNC leaves one direction dead for hours" and the entries of 2026-11-30.
- The session log: `docs/sessions/2026-11-29-orch-auto-run2.md`.
- The count in the acceptance harness: lane `pqp/u11-see`, `crates/cairn-accept` (`Stats::arrived_unread`; unit U11-STRICT makes it a violation class of the gate).
- The specification: `docs/spec/cairn-wire-v0.3.md` §7.5 and §7.6 (lines 585 to 607), §9 (lines 725 to 727); drafts `docs/spec-drafts/v0.4/capabilities.md` §7.8.5 and `inbox.md` §8.6.

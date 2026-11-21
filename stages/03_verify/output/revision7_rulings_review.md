# Review of the revision 7 rulings draft

Reviewed: `stages/00_design/output/revision7_rulings_draft.md` (28 rulings, R7-01 to R7-28), on 2026-11-21, by a session that wrote neither the draft, the code nor the five verdicts. Nothing was built, committed or installed. "Line N" means line N of `docs/spec/cairn-wire-v0.3.md` revision 6. Every constant below is cited from such a line.

## Overall verdict: FAIL as a set

The draft must not be adopted as written. Reasons, in order of weight:

1. **R7-02 opens a dead session** (two honest parties, frames getting through, no message ever again). The draft's own residual note says the author "could not construct it from honest behaviour"; the construction is below and needs only a partition and reboots.
2. **R7-03's class A part is wrong.** It rules that a reply after a message frame is a byte-identical retransmission and calls that "harmless at the receiver". By line 604 the receiver can no longer recognise that frame, so a capped peer whose first reply was lost is never released by replies. The draft names the reviewer's f11 as the test for this unit, so the wrong behaviour would become the oracle.
3. **Three store rulings (R7-20, R7-21, and through them part of R7-22) make destruction automatic and irreversible** on conditions that a firmware defect or one silently wrong flash read can produce. That is acceptable against the threat model's attacker, and it is an availability decision the owner has not taken.
4. **R7-23(c)'s proposed sentence cannot be satisfied on the two-sector key ring line 684 allows**; added to the specification it turns one interrupted commit into a session that fails its boot commit at every boot.
5. One liveness defect in the frozen §7.6 text that the rebuild needs ruled got no ruling (MR-1 below), and OQ-1 should be a ruling, not an open question.

What can go ahead: 10 rulings are adoptable unchanged and 14 with the exact changes given here. The §8, §9 and §10 rebuilds can start from those. The §7.6 rebuild should wait for a re-draft of R7-01, R7-02, R7-03, R7-05, R7-06 with MR-1 and OQ-1, and a scoped re-review of that cluster, because the replacement wording in this file was written by the reviewer and has not itself been reviewed.

The draft's claim that no ruling needs a model change holds (checked ruling by ruling below). All quotations of the specification were checked against the text; they are exact, with ellipses used fairly. Errors found are in reasoning, not in quoting.

## Table

| ID | Verdict | Reason in one line |
|---|---|---|
| R7-01 | ADOPT WITH CHANGE | Sound for R5; receiver check misstates one case; last block before 2^19 and the stored frame's commit are unspecified |
| R7-02 | REJECT | Boot RESYNCs spend headroom with nothing new to say; both sides exhausted gives a permanent dead session |
| R7-03 | ADOPT WITH CHANGE | Retransmitting a RESYNC after a message frame is unrecognisable at the peer (line 604); f11's "expected" is wrong |
| R7-04 | ADOPT | Text settles it; new walk bound of 256 is right from the held `BK_(b+2)` (line 585) |
| R7-05 | ADOPT WITH CHANGE | Erasure points hold in every two-epoch execution tried; rule (a) and rule (c) need one sentence each |
| R7-06 | ADOPT WITH CHANGE | Right; one more stored field is needed (was a message frame sealed since the last RESYNC) |
| R7-07 | ADOPT WITH CHANGE | Reading B is forced by the §9.2 rows; the 64 count needs a definition and a place in the store |
| R7-08 | ADOPT | Fail closed, consumes the entry as line 23 defines, no honest frame affected |
| R7-09 | NEEDS OWNER | Protected test pins the other reading; option 1 is also the only order-independent one |
| R7-10 | ADOPT | A stored count would let anyone who replays a corrupted copy of a frame in flight cause flash writes |
| R7-11 | ADOPT | Safe, reversible without a wire change; arithmetic checked against lines 992 to 995 |
| R7-12 | ADOPT WITH CHANGE | It adds guards to three §9.2 rows; the draft records "state table: no" |
| R7-13 | ADOPT | Text settles it; check order with the other halts is fixed under R7-16 |
| R7-14 | ADOPT | Lines 1039, 440, 844, 874 say it |
| R7-15 | ADOPT | Lines 873, 874 say it |
| R7-16 | ADOPT WITH CHANGE | Guard is right and deadlock-free; two rows overlap as worded; DUE persistence and halt order unspecified |
| R7-17 | ADOPT | Line 975 governs; MeshCore case checked against lines 930, 993 |
| R7-18 | ADOPT WITH CHANGE | C-05 is listed both before and after the state routing; it can only be after |
| R7-19 | ADOPT WITH CHANGE | Must be limited to a record index the table does not list, or it destroys a live session being replaced |
| R7-20 | NEEDS OWNER | Irreversible destruction on S-02 and on a silently wrong read; the stated reason ("used keys") does not hold |
| R7-21 | NEEDS OWNER | One unloadable 2.2 KB record destroys all 64 sessions; only the interrupted first format is clearly safe to automate |
| R7-22 | ADOPT WITH CHANGE | Right; key-ring read errors need the same rule; (iii) inherits R7-20's default |
| R7-23 | ADOPT WITH CHANGE | (b) ruling text and wording disagree, and the wording is the one that is needed; (c) wording is unsatisfiable on two sectors |
| R7-24 | ADOPT WITH CHANGE | Right; the reference point after a second backward step is not defined |
| R7-25 | ADOPT WITH CHANGE | Count belongs in the hot record (line 687), not "with the ratchet state" (cold record, line 625) |
| R7-26 | ADOPT WITH CHANGE | Commit-failure case is safe; halts with no frame, and what a halted session does with an arriving frame, are missing |
| R7-27 | ADOPT | Any fixed order is safe; this one is testable |
| R7-28 | ADOPT WITH CHANGE | Hashes reproduced; the line-based body procedure breaks on a re-formatted page (shown on an archived copy) |

Counts: ADOPT 10, ADOPT WITH CHANGE 14, REJECT 1, NEEDS OWNER 3.

## Rulings not marked plain ADOPT

### R7-01 ADOPT WITH CHANGE

Quotes of lines 600, 595, 567 are exact. Class C is justified by the reviewer's f03 (one entry, two plaintexts, no reboot).

Tried to break it:

- Power loss after the commit of `send_lease = j + 1` and the announced block, before transmission: the next boot resumes at j + 1, which is larger than the announced block. No reuse.
- Reboot loops: every boot announces a new block, never an old one, because the check "j larger than the last announced block" is on stored state. No reuse. (The cost of this is R7-02's problem.)
- Epoch change: the announced block is per sending chain, and a proposed chain has sealed nothing. No reuse.

No R5 execution found. Defects:

1. **"Checked against the receiver" is wrong in one case.** After RESYNC(j) the receiver's b is j, or was j - 1 (line 605 changes no position when `j' > b + 1` is false). In the second case RESYNC(j + 1) satisfies `j + 1 > b + 1`, so b does move, to j + 1. The conclusion (no receiver change) still holds, since the sender skipped block j. A test written from the draft's sentence would assert "no position change" and fail on correct code.
2. **The last block.** Line 560 gives `j < 2^19`; line 1032 drops a RESYNC "at or beyond 2^19". At an announced block 2^19 - 1 a fresh RESYNC cannot "move to j + 1".
3. **The stored last RESYNC frame** (line 687, 38 bytes) must be in the same commit as the lease and the announced block; the draft says so for two of the three.
4. "refuses" has no defined effect.

Changed wording (replace the draft's last three sentences before "Each resync entry"):

> At the start of a block that has been announced, a fresh RESYNC moves to block j + 1 exactly as in the mid-block case, and the 32 entries of the announced block are skipped. If that block would be 2^19 or more, no fresh RESYNC is sealed and the chain is at its counter limit (§9.2 LIMIT). Sealing a RESYNC for block j commits, in one commit and before the frame is handed to the carrier, `send_lease = j + 1`, the announced block j and the sealed frame as the chain's last RESYNC. A sender never seals a RESYNC for a block that is not larger than the chain's last announced block; a rule that would require it seals nothing and changes no state.

Receiver note to add to the ruling: "RESYNC(j + 1) after RESYNC(j) moves b only if b was j - 1."

### R7-02 REJECT

Quotes of lines 603, 602, 607 are exact. The gap is real. The ruling (option 1: any rule's fresh RESYNC may use the headroom, a boot RESYNC included) is unsafe.

**Counter-execution (dead session).** Parties X and Y, one sending epoch each, nothing acknowledged yet: A = 0 on both sides (line 603), each side's b for the other's chain is 0.

1. The link is cut in both directions. Each user keeps sending. Each sender enters blocks up to 239 and is capped at block 240 (line 603, "MUST NOT enter a block j >= A + 240"), having lost 7,680 frames (line 607 claim 2).
2. Each sends its rule (e) RESYNC at block 240, flags 0x01, `ack_block` 0. Lost.
3. Each node reboots 15 times while the link is down (battery, brown-out, user). Under R7-02 each boot seals a fresh flagged RESYNC at the leased block: 241, 242, ..., 255. All carry `ack_block` 0 and are lost.
4. Each node reboots once more. Lease is 256, larger than A + 255. Under R7-02 nothing is sealed; the stored last RESYNC (block 255, `ack_block` 0, flags 0x01) is retransmitted.
5. The link returns. Y accepts X's RESYNC(255): it is inside Y's window (line 604, to b + 256); Y's b becomes 255; Y's A stays 0 because the frame's `ack_block` is 0.
6. Y must reply (line 606) with a fresh RESYNC, since b (255) is larger than L (0). Its block would be 256, past A + 255. R7-02: "A rule (f) reply in that state is the retransmission". Y sends its stored RESYNC(255, `ack_block` 0).
7. X accepts it: X's b becomes 255, X's A stays 0. X is in the same position as Y in step 6 and can only send its stored frame, which Y now reopens through the kept entry and which "changes nothing except through rule (f)" (line 605).
8. From here every frame either side can emit carries `ack_block` 0. No user frame may enter block 240 or above; no fresh RESYNC may enter block 256. Neither A ever rises. The session is dead for ever, with every frame delivered.

The same end state is reached with no traffic at all by 256 boots on each side without contact. Under the rejected option 2 it is not reached, because a boot then spends no headroom. The draft's residual argument ("each of which needs b to rise") overlooks that under its own ruling rule (a) needs nothing from the peer.

A single exhausted side recovers (the other side still has headroom for a fresh reply carrying the new `ack_block`), so the fix is to stop spending headroom on frames that say nothing new.

**Replacement ruling (for re-draft and re-review).**

> A sender is **capped** when the next message frame it could send would have to enter a block j >= A + 240; a sender in the middle of a block below A + 240 is not capped. This is evaluated from stored state, also directly after a boot.
> While capped, a fresh RESYNC is sealed only (1) once on becoming capped (rule (e)), or (2) when the acknowledgement fields it would carry differ from those of the chain's stored last RESYNC, or (3) when no flagged last RESYNC is stored for the chain. In every other case a rule that calls for a RESYNC, rule (a) after a boot included, is satisfied by retransmitting the stored last RESYNC byte-identically, and no block is entered.
> A fresh RESYNC of a capped sender, whatever rule calls for it, may use blocks up to j = A + 255 and no further. If its block would exceed A + 255, nothing is sealed and the stored last RESYNC is retransmitted.

Why the construction above no longer works: in step 3 nothing new is to be said, so no block is used; at step 5 Y still has blocks 241 to 255 and replies with a fresh RESYNC carrying `ack_block` 255; X's A becomes 255 and X may enter blocks up to 494. Checked also: a sender that boots mid-block 239 with an unflagged stored RESYNC seals one flagged RESYNC at 240 (case 3) and none at later boots; the frame retransmitted at later boots announces block 240 while the lease is 241, and the first message after release is at (241, 0), which is in the receiver's look-ahead (b = 240, blocks b and b + 1, line 585).

Residual: with this rule each headroom block is spent only on a frame that carries news, and news delivered to the peer raises its A. I could not exhaust both sides, including with an attacker who chooses which frames to deliver; that is an argument, not a proof, and OQ-5's simulation assertion stays required. Line 606 counts "15 headroom blocks above A + 240"; the draft says 16 (blocks A + 240 to A + 255). Both are right for what they count; a test must use the block numbers, not the count.

Safe default until re-drafted: the replacement above. Do not write `m3-boot-resync-in-headroom-is-flagged` or `m3-boot-at-headroom-limit-retransmits-then-recovers` from the draft.

### R7-03 ADOPT WITH CHANGE

Quotes of lines 606 and 601 are exact.

**The class A part is wrong.** The draft: "Retransmitting RESYNC(1) after a message at (1, 0) is harmless at the receiver: by line 605 `j' > b + 1` is false and no position changes." That sentence assumes the frame opens. Line 604: the window starts at w, "one more than the larger of b and the last RESYNC block it accepted in that chain", and the kept entry "is dropped as soon as a DATA, DATA_RK, CHUNK or ACK frame from the peer is accepted in that chain". Line 585: accepting a frame of block b + 1 sets `b := b + 1`.

**Execution.** X is capped (its direction was cut; Y's direction works, so X's b for Y's chain is current). Y is at block 0 of its chain, mid-block.

1. The link heals. Y accepts X's flagged RESYNC. Y's b rose, so Y replies with a fresh RESYNC_Y(1) (ack fields that would release X). Its next message frame is (1, 0) (line 531).
2. RESYNC_Y(1) is lost (the gate runs at 20% and 40% loss).
3. Y's user sends one message: entry (1, 0). X accepts it: block 1 is b + 1, so X's b becomes 1 and X's window for Y's chain now starts at 2. X was never told A.
4. X is still capped and retransmits its flagged RESYNC (line 603). Y reopens the kept entry. Y's b is not larger than L, so by line 606 as the draft reads it, Y retransmits RESYNC_Y(1) byte-identically.
5. X holds no tag for `resync_entry(1)`: M-03. Steps 4 and 5 repeat for ever (at the limiter's rate). Claim (3) of line 607, "If the reply is lost, X's next retransmission triggers another", is false here: the other reply cannot be opened.

X is released only if Y happens to cross a block boundary with rule (b) (up to 31 more messages from Y), or reboots. If Y's user is waiting for X's queued messages, nothing moves. The code's observed behaviour in f11 (a fresh reply at block 2 after the user frame, `[1, 2, 2, ...]`) is the behaviour that works; the reviewer's and the draft's "expected" (`[1, 1, 1, ...]`) is the one that does not. Line 606 read literally has this defect, so this part is class C, not A.

**The class B part** (scope of "last": chain, reported epoch, flag) is sound. Amplification check: after one fresh reply all four conditions hold again, so a replayed kept frame gets retransmissions at the limiter's rate; with the added condition below, an attacker replaying while the victim's user is sending costs the victim at most one block per limiter grant (6 in the first hour, then one per hour, line 606). Bounded.

Rule (c) defect, not raised by the draft: line 602 (c) says "b in the newest receive chain". Since Decision r3 (line 601) the acknowledgement fields name the newest epoch *in which a frame was accepted*; for any party holding an ahead chain "the newest receive chain" is a chain with b = 0, so read literally rule (c) cannot fire for most of a session's life.

Changed wording (append to the reply rule, line 606, replacing the draft's):

> The retransmission is used only if all of these hold: a last RESYNC is stored for the current sending chain; no DATA, DATA_RK, CHUNK or ACK frame has been sealed in that chain since it (the peer's window floor may have passed it, line 604); its `ack_epoch` equals the epoch to be reported; this party's b in that chain is not larger than its `ack_block`; its `flags` equals the replier's present state. Otherwise the reply is fresh. Where the last RESYNC reported another epoch, or none is stored, L is 0. In rule (c), "the newest receive chain" is the chain the acknowledgement fields name: the newest epoch in which a frame from the peer has been accepted.

Conformance: `m3-reply-fresh-or-retransmit` must assert, for f11, a fresh reply after the user frame and retransmissions of *that* reply afterwards; add `m3-reply-after-message-frame-is-fresh` with the execution above (lost first reply; X must be released by the second).

### R7-05 ADOPT WITH CHANGE

Quotes of lines 542, 530, 727, 604, 605, 586, 581, 687, 611 are exact. Class A parts (i) to (iii) are backed by the text.

Executions tried (P proposes c + 1, Q accepts; "live" as the ruling defines it):

| Execution | Result |
|---|---|
| P capped in chain c before Q accepted; flagged RESYNC(c) reaches Q | Q's chain c is current, window from `RSK_c`; Q replies in its chain c; P's chain c for Q is current. Works |
| P capped in chain c after Q accepted (Q's c + 1 frames all lost) | Q's chain c is still current (P has sent nothing in c + 1). Q's reply is sealed in Q's chain c + 1; P holds the ahead window for c + 1 (class A part ii); accepting it is RX_D(c + 1) (line 749), P switches to c + 1 with A = 0 at block 0, not capped. Works |
| Q capped in chain c + 1 (P never heard it) | P's ahead window (1 to 256) covers Q's flagged RESYNC at up to A + 255 = 255. P switches, replies fresh in chain c + 1 at block 1 (line 600: never block 0); Q's ahead chain c + 1 for P has a window from 1. Q's A rises. Works |
| Q accepts, then proposes c + 2 before P has sent in c + 1 | Q holds current c and ahead c + 1, c + 2: three live chains, three windows, line 581's count. P's frames under c stay readable. Works |
| P's first frame under c + 1 is Q's proposal for c + 2 | P ends with chains c + 1 (current) and c + 2 (ahead); chain c is retained and erased in one commit (R7-07 item 3). Late frames of c are lost, nothing else |
| Reboot of P between proposing and hearing c + 1 | One boot RESYNC in chain c. Chain c + 1 has sealed nothing, so no lease question. Works |
| Reboot of Q after accepting and before sending | Lease 0 in chain c + 1; boot RESYNC moves to block 1 (line 600); P's ahead window starts at 1. Works |
| Power loss in the accepting commit | Atomic: either Q is still in Wait with the DATA_RK's entry unused (P repeats, line 727) or Q is in Turn with everything switched |
| Straggling RESYNC of a retained epoch | No tag (M-03). The peer's sending chain had already moved on (it sent the frame that caused the retention), so no fresh RESYNC of that epoch can follow |

No dead session and no key reuse found from the erasure points. The frames lost in the fifth row and the 240-block silent loss of OQ-1 are loss, not death.

Two holes in the wording:

1. Rule (a) when a boot RESYNC is still pending and the sending chain is replaced before it is sent (P reboots, then accepts a frame under c + 1 first). One implementer sends a boot RESYNC in the new chain (skipping its block 0), another sends none. Both interoperate; the oracle cannot allow both.
2. Rule (c)'s chain, as under R7-03.

Changed wording (replace the draft's last sentence):

> Rule (a) applies to a sending chain in which a frame was sealed before the boot, and to no other; if that chain is replaced before its boot RESYNC is sent, none is due.

### R7-06 ADOPT WITH CHANGE

Class A for A is backed by line 603. The order "epoch change first, then the `ack_epoch` test" was checked both ways: the only frame that both switches the sending epoch and carries acknowledgement fields is a RESYNC under c + 1 received while Proposing, and its `ack_epoch` is c in every case (the peer has accepted nothing under c + 1), so either order leaves the new chain with A = 0. The ruled order is fine.

Change: the field list needs one more stored value, required by R7-03 as changed and by R7-02's replacement: whether a message frame has been sealed in the chain since its last RESYNC. Add to the ruling:

> ... the stored last RESYNC frame, whether a message frame has been sealed in the chain since that RESYNC, and the announced block (R7-01) are fields of the sending chain ...

### R7-07 ADOPT WITH CHANGE

Quotes of lines 590, 731, 757 are exact. I traced the party states of §9.2 (lines 735 to 755) under the ruling: the held receive epochs are always within cs - 1 to cs + 1 and at most three chains exist (current plus two ahead, or retained plus current plus one ahead). Under reading A a frame under cs - 2 can match a tag and has no row. Reading B is forced by the table and by line 687; I would not hold this for the owner (OQ-6), only tell him.

Stated cost, sharper than the draft has it: when the first frame accepted above the current epoch is two epochs up, the chain that becomes "retained" (U - 1) never accepted a frame and never will, and the chain that carried traffic (U - 2) is erased. Late user bodies in DATA_RK frames of U - 2 are lost. That is the price of the three-chain bound.

Changes:

> 3. The retained chain and its skipped entries are erased in the commit of the 64th frame accepted in the current epoch, counting the frame that made it current and every later accepted frame of any type, a reopened kept RESYNC excluded; or in the commit in which this party computes a further epoch secret; whichever is first. The count is stored in the hot record.

### R7-09 NEEDS OWNER

The ruling (option 1) is right on the text of line 586 and has a property the draft does not mention: evicting the minimum of the 65 gives the same final set whatever order a batch of entries is inserted in (a RESYNC jump turns up to 64 entries into skipped keys at once, line 605); option 2 does not. That matters for a deterministic oracle.

The owner must decide: permission to replace the protected test `skipped_evicts_lowest_counter_of_oldest_epoch` (`crates/cairn-core/tests/epoch0.rs`, read: it asserts the epoch 0 newcomer is kept and entry (1, 0) is gone). Safe default until he does: keep option 2 as the code has it, as the draft says; both options are safe for R3, R5 and R9. The rebuild of §7.5 must not write `m2-eviction-newcomer-oldest-is-not-kept` until then.

### R7-12 ADOPT WITH CHANGE

The behaviour is fine and unreachable in practice. The classification is not: the ruling changes what three §9.2 rows do at c = 2^32 - 1 (Turn/SEND with the cadence met, line 742; Turn/LIMIT, line 747; Wait/RX_P with passing guards, line 737), so "State-table row: no" is wrong and the checklist generator will not see the new units. Change the "Changes" field to:

> State-table rows: a guard "c < 2^32 - 1" on Turn/SEND (cadence met) and on Wait/RX_P (guards pass); at c = 2^32 - 1 Turn/LIMIT becomes "Refuse to send; show re-pair in person". Failure row: adds R-06.

The correction of line 696 ("never sent" to "never sent in clear") is right: line 530 carries the epoch inside the RESYNC plaintext.

### R7-16 ADOPT WITH CHANGE

The defect is real: I re-derived the sequence from lines 723, 843, 873 and the 2026-11-20 ruling (`stages/00_design/output/decisions.md`, "Absorb queue"). The guard is right.

**Is the guard deadlock-free?** Yes, for the protocol state; it adds a dependency on a user sending.

- When a party holds two keys between Braid epochs, both are confirmed for it (a party's Braid epoch advances only through transition 5 or 13, lines 860 and 891, and each confirms). So if the waiting party holds the turn, cadence (b) (line 725) is met and its next SEND proposes with absorb = 1 and frees a place. If the peer holds the turn, the peer's oldest key is confirmed too and its next SEND proposes, or it has already proposed and repeats in every DATA frame (line 727).
- The proposer's acceptance guard at the waiting party (line 737: queue non-empty) passes, since it holds two.
- So neither side waits on a state the other cannot leave. What both wait on is one user message from the turn holder: a proposal rides only on a DATA frame. If that user never sends, healing stops and messaging continues. That is the existing property of §9.1 (threat model, residual risk 3), not a new deadlock, but the user who asked for healing is not the one who can unblock it. The ruling should say so.
- The halt on a third key is unreachable between honest parties: the ek sender appends only at transition 5 and had fewer than two at DUE; the ek receiver appends only at transition 7 with fewer than two.

Defects in the proposed rows:

1. **Overlap.** With the RNG test failed and two keys queued, both "RNG test failed | Show error" (lines 844, 874) and the new "queue holds two | None" match. Two implementers differ.
2. **DUE as an event.** "The user asks for healing" (line 835) is a one-time request. If it arrives at queue length two and the row does "None", is it remembered?
3. **Order of halts at transition 5.** At `C*(CT2,e)` three halts can apply: epoch wrap (R7-13), third key (R-05), VfyCt (B-04). The identifier a test expects depends on the order.

Changed rows:

> KeysUnsampled | DUE | the absorb queue holds two keys | None; DUE stays pending | KeysUnsampled
> KeysUnsampled | DUE | fewer than two keys; RNG test passed | Braid transition 1 ... | KeysSampled
> KeysUnsampled | DUE | fewer than two keys; RNG test failed | Show error; DUE stays pending | KeysUnsampled
> HeaderReceived | SLOT | the absorb queue holds two keys | None (nothing sent, no allowance used) | HeaderReceived
> HeaderReceived | SLOT | fewer than two keys; RNG test passed | Transition 7 ... | Ct1Sampled
> HeaderReceived | SLOT | fewer than two keys; RNG test failed | Show error | HeaderReceived
>
> DUE is a condition, not a pulse: once the cadence is met or the user has asked, it holds until transition 1 is taken. At a transition that would append a key or increment the epoch the checks are made in this order, and the first that fails decides the identifier: epoch wrap (B-05), queue already holds two keys (R-05), then the row's own guard (B-04).

### R7-18 ADOPT WITH CHANGE

Step (1) says "header checks, C-01 to C-06, in that order" and step (3) says "C-05 and C-07 from the reassembler". C-05 (line 1049, "Same object_id with a different k, object_len or payload length") compares with a partial object and cannot be decided before the state routing; a chunk of an object the state does not expect has no partial object and must be B-01. Change step (1) to "C-01, C-02, C-03, C-04, C-06, in that order" and leave C-05 in step (3). The narrowing of C-08 (a Late chunk with no row is B-01) is a fair resolution of two overlapping rows (lines 1040, 1052); I checked it loses no re-ACK that liveness needs: CT2 chunks only exist after the peer holds A(CT1,e) (lines 884, 888), so a Late(CT1) in EkSentCt1Received needs no answer.

### R7-19 ADOPT WITH CHANGE

Parts (ii) and (iii) are sound, given R7-23(b) as changed below (without it, a retried reseeding commit, line 661, writes a second, different key for the same generation and part (iii) turns an I/O error into a lost session).

Part (i) has no precondition on the index. Line 436: a replacing pairing "replaces the old session only ... when the new pairing reaches Done ... the old session is then erased". If an implementation creates the replacement at the old session's index (and with 64 sessions held, line 366 allows a replacement although no free index exists; see MR-6), "destroy every key slot carrying the new record ids" destroys the live session before the new one is durable, and a P-15 failure then leaves the user with neither.

Changed wording:

> A session is created only at a record index the loaded global record does not list. Before anything of the new session is written, every key slot and record slot carrying its record ids is destroyed; if that fails, creation fails. ...

### R7-20 NEEDS OWNER

Quotes of lines 1068, 689, 682 are exact. The gap is real (E4).

**Threat model question asked by the brief:** can an attacker who corrupts one flash sector make the node erase? Yes: one changed bit in the session's current hot record makes its AEAD fail; the other record slot holds a generation whose key was destroyed (line 672), so no generation loads, the session is lost and R7-20 destroys the rest. Under `stages/00_design/output/threat_model.md` that attacker has write access to node storage, which the model does not defend against ("A lab with physical access may still recover current state"; rollback is a stated residual), and he could erase the flash himself. So the ruling is acceptable against the modelled attacker, and the session was already unrecoverable under line 689.

What the ruling changes is the non-malicious case, and it is irreversible there:

- **S-02** (line 1069, "A record opens but its contents fail to parse"): the record is authentic and current. The cause is a parser defect or a firmware build that does not know the layout. Under R7-20 the first boot of such a build destroys every session it cannot parse; without it, the right firmware loads them again. (An unknown `version` byte, line 633, should not even be S-02.)
- **A wrong read that reports no error** (raw flash has no per-read check; a low supply voltage at boot is the classic cause): the AEAD fails, R7-22(ii) does not apply because no error was reported, and the keys are destroyed although the next boot would have read them.

The draft's reason does not hold as stated: "a flash dump could read used keys from it". A lost session's slots hold the last completed generation and possibly one generation whose commit did not finish; by line 569 and line 579 no frame is released or delivered before its commit completes, so neither holds an entry that was used on air. Keeping them exposes what a dump of a live device exposes, no more. And a path to destruction exists without the ruling: DELETE_SESSION (line 688) and a replacing pairing.

The owner must decide: (1) is "lost" permanent on first detection, or only after the same result at a second boot; (2) is material destroyed automatically on S-01; (3) on S-02.

Safe default until he does: a lost session sends and accepts nothing and contributes no tags; its row is shown as lost; nothing is destroyed until DELETE_SESSION or a replacing pairing, which destroy everything as line 688 and R7-19 say; S-02 with an unknown `version` byte is "unavailable, nothing destroyed". This default is fail-closed and reversible. `m1-lost-session-keys-destroyed` must not be written yet.

### R7-21 NEEDS OWNER

The interrupted first format (E3) needs the ruling and is safe to automate. The general case is not the same thing: the global record is about 2.2 KB (line 687) and is rewritten at every boot (line 679) and every creation and deletion; one unloadable copy of it, by corruption or by a silently wrong read, and R7-21 destroys every key slot on the medium: all 64 sessions, each of which is intact and loadable under its own key ring entries. Every contact must then be re-paired in person. The draft's "someone who can corrupt the flash can also erase it" answers the attacker and not the accident. Rebuilding the table from the surviving records is not a safe alternative (it would bring back a session whose deletion was interrupted, against line 688), so the real choice is between an automatic wipe and a node that stays unusable until the user acts, and no controller message exists for that action (§6.1 has nine types, line 238 among them).

The owner must decide: automatic wipe of all sessions when the global record does not load, or an unusable node until an explicit user action (which needs a controller message or a hardware gesture, a change outside this draft). The same for a global record that opens and does not parse.

Safe default until he does:

> If the global record has no loadable generation, every read succeeded, and the medium holds no valid key slot of any hot record, every slot is destroyed and a global record is created as at first boot (this completes an interrupted first format). If a valid hot key slot exists, the node sends and accepts nothing, shows the error, destroys nothing and tries again at the next boot.

### R7-22 ADOPT WITH CHANGE

(i) and (ii) are right and (ii) is essential to R7-20 and R7-21. Two additions: a read error while scanning the key ring is not attributable to one record, so the whole node is unavailable for that boot and nothing is destroyed, boot step 3 included; and a slot that could not be read is not an "invalid slot" for boot step 2 (line 679). (iii) is adopted as "lost"; what happens to the material follows R7-20's outcome.

Changed sentence for Boot step 1:

> A read error is not a lost record and not an invalid slot: the record, or the whole node when the key ring or the global record could not be read, is unavailable until the next boot and nothing is destroyed. A record whose highest valid generation is 2^64 - 1 is lost.

### R7-23 ADOPT WITH CHANGE

(a) Adopt. No key and nonce pair repeats (line 662: the cold key comes from the hot generation's wrapping key).

(b) The ruling text says "If a step fails after the new record is durable"; the proposed wording says "once any write of a commit has begun". The wording is the one that must be adopted, and it is not optional: after a failure between step 1 and step 3 (lines 669 to 671) a retry at the same generation writes a second record under `wk_(g+1)` with other contents (line 665: "Every key encrypts exactly one record write"), and for a reseeding commit a second, different key for generation g + 1 (R7-19 iii then loses the session). Replace the ruling's sentence by the wording. Note for the implementers: the poison as worded is store-wide, so one failing sector stops every session until a reboot; after the reboot S-04 applies per session (R7-22).

(c) **The proposed sentence is unsatisfiable on the smallest ring line 684 allows.** Line 684: "at least two erase sectors". Line 669: slot (r, g+1) goes "in a different erase sector from the slot (r, g)". So after any commit stopped after step 1, slot G = g and slot H = g + 1 are in different sectors, always. At the next boot the new slot must avoid H's sector (line 669, the boot commit derives from `wk_H`) and, by the draft's appended sentence "The new slot is written outside the erase sector of the loaded generation's slot", G's sector too. With two sectors there is no such place: the boot commit fails (S-04), at this boot and at every later one. One power loss, session gone. The ruling's own text ("where the ring has a third sector") is right; the wording dropped the condition.

Changed wording (line 679, append):

> Where the key ring has an erase sector that holds neither the loaded generation's slot nor slot H, the new slot is written there; otherwise step 1's rule alone applies.

### R7-24 ADOPT WITH CHANGE

Checked against the protected test `m3_limiter_schedule_anomalies_and_reset` (`crates/cairn-core/tests/resync.rs`): every assertion still holds under the ruling, including the two refusals after backward steps and the refusal after a grant at the top of the range. No attacker without keys can move the node's timer, and a backward step never grants sooner than the schedule. One gap: after a first backward step the reference is the new reading, not "the last reply"; a second backward step must compare with that.

> If the timer reads lower than the reference (the reading at the last reply, or at the last such restart), the reference becomes the new reading and the current interval is measured again from it.

### R7-25 ADOPT WITH CHANGE

The choice is safe either way (the receiver's guards at line 737 do not test the cadence). Costs the draft does not state: during a Braid epoch CHUNK and ACK frames reach 32 quickly, so nearly every DATA frame of the turn holder becomes DATA_RK (33 bytes, line 516) and classical steps, with their retention losses (R7-07), come more often. Change: "The count is stored with the ratchet state" puts it in the cold record (line 625), which would then be rewritten on every frame, against "rewritten only when one of these changes". Line 687 already places "cadence counters" in the hot record.

> The count is stored in the hot record (line 687) and is zero when the sending epoch changes.

### R7-26 ADOPT WITH CHANGE

**If the halting commit fails:** by R7-23(b) the store takes no further operation until a boot; in RAM the session is Halted and nothing is delivered (M-09). After the boot the session is not halted and the frame's entry is still held. That is safe: nothing was delivered or sent on the strength of the frame, and a replay of it is judged again. The draft's "halts again" is true while the state it is judged against is unchanged, and no execution was found in which an honest peer's later frames turn the same frame into an acceptable one. R9 holds in every case.

Missing:

1. Halts with no arriving frame (the third-key backstop at a SLOT, R-06 or B-05 reached from a SEND or DUE) have no "commit that consumes the halting frame's entry". They need their own commit before anything else is done.
2. What a Halted session does with an arriving frame. Line 755 says "Reject"; §13 has no receive-side row (M-10, line 1035, is a send row), and R7-27's table order does not say whether a halted session's entries are in the table. Two implementers will produce M-03 with no AEAD trial, or a trial followed by an unnamed reject.

Add:

> A halt that no arriving frame caused is committed on its own before any other action. A Halted or lost session contributes no entry to the tag table of §7.4: a frame for it finds no tag (M-03, silent, no AEAD trial).

This fits either answer to OQ-3.

### R7-28 ADOPT WITH CHANGE

Reproduced independently from `stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html` with a script written for this review (Python 3.11): page bytes `1f9c3d91313a28c17bc4338198897aae1706ae3087961e29de712548dd82301d` (76,498 bytes); text under line 7's steps `5b269c0508ba60edfe078c8749b916abbab4b2f9dcd0618da2af9343012c60de`; body under the draft's procedure `02d5eeae65b3ab1fb8ec5b93108b8cb05d4faeb83271e703c62a19bdfc0abc9c` (44,695 characters). All three equal the draft's values, so the "second person" condition is met for that copy. The start line occurs once; the body contains "Revision 1, 2025-02-21, Last Updated: 2025-09-26" and "This document is hereby placed in the public domain."

**Defect: the procedure depends on where the page breaks its lines.** I fetched the Internet Archive's raw copy of the same URL taken on 2026-09-07 (`web.archive.org/web/20260907151920id_/https://signal.org/docs/specifications/mlkembraid/`; 70,945 bytes after decompression, SHA-256 `542a046e5ebe926825a98e2d8c35e5620560fbe38c8bdc92a3ad09bd20499aeb`). Its markup has almost no line breaks, so no line "equal to The ML-KEM Braid Protocol" exists and the draft's procedure finds no body at all. With every whitespace character removed after line 7's steps, and the text taken from "TheML-KEMBraidProtocolRevision1" up to "WanttogetinvolvedwithSignal?", the two copies give the same 38,128 characters, SHA-256 `dca5733b2958897e15de7caf2834b57269d621f341b85b664af22d90d822ef11`.

Changes: (1) pin the whitespace-free body hash (procedure: line 7's steps; delete every character matched by Python 3.11 `\s`; take from the first occurrence of `TheML-KEMBraidProtocolRevision1` up to, not including, the next `WanttogetinvolvedwithSignal?`; hash as UTF-8), and keep the line-based hash only as a check on the committed text file; (2) a second person should repeat the archive comparison before it is recorded, since it is one fetch by one reviewer; (3) committing Signal's text to a public repository is a publishing choice, so tell the owner, although the page's own section 4 removes the licence question.

## Interaction matrix

"Agree" means the two rulings can both be implemented as written. "With change" refers to the changes above.

| Pair | Interaction | Result |
|---|---|---|
| R7-01, R7-02 | One block per fresh RESYNC; boots while capped | Conflict as drafted: together they exhaust the headroom with no news (dead session above). Agree with R7-02 replaced |
| R7-01, R7-03 | A fresh reply costs a block; a retransmission none | Agree with change (the stored "message sealed since" bit) |
| R7-01, R7-06 | Announced block is a sending-chain field | Agree |
| R7-01, R7-08 | Receiver floor moves past every opened entry | Agree |
| R7-01, R7-25 | Entries skipped by a RESYNC are not counted for cadence (a) | Agree |
| R7-01, R7-12 and LIMIT | Block skipping reaches block 2^19 sooner than the counter | Gap: see MR-5 |
| R7-02, R7-03 | "A rule (f) reply in that state is the retransmission" against R7-03's "otherwise fresh" | R7-02 overrides; the overridden reply is the stale one that completes the deadlock. Agree with R7-02 replaced |
| R7-02, R7-06 | A and the capped state are stored, so the cap holds after boot | Agree |
| R7-03, R7-05 | "Stored for the current sending chain"; erased when the chain is replaced | Agree |
| R7-03, R7-24 | The limiter governs when a reply is sent; R7-03 governs which frame | Agree |
| R7-04, R7-08 | M-07 conditions; a RESYNC at b + 256 passes R7-08's equality test | Agree |
| R7-05, R7-06, R7-07 | Chains held, their keys, their sender state across a step | Agree; table under R7-05 |
| R7-05, R7-08 | With no window for a retained chain, M-07's old first condition can only arise from a plaintext that disagrees with its entry, which is R7-08's new condition | Agree |
| R7-07, R7-09 | "Oldest epoch" is at most cs - 1 | Agree |
| R7-07, R7-25 | More steps under R7-25 mean more retention boundaries | Agree; cost only |
| R7-07, §9.2 rows | No frame under cs - 2 can match a tag | Agree |
| R7-10, R7-27 | M-04 counts the contacts of the (at most four) tried candidates in table order | Agree |
| R7-11, R7-25 | Proposals more often; the uniform limit means no body is ever refused for that | Agree |
| R7-12, R7-13, R7-16, R7-26 | Several halts at one event | Order missing in the draft; fixed under R7-16 |
| R7-13, R7-16 | Epoch wrap check and queue check at transitions 5 and 7 | Agree with change |
| R7-14, R7-15, R7-16 | "Show error" rows against the new "None" rows | Overlap as drafted; fixed under R7-16 |
| R7-16, 2026-11-20 ruling | Guard added on the ek receiver; halt kept as backstop | Agree; the ruling's words "does not start a new Braid epoch" covered only transition 1 |
| R7-18, R7-26 | Chunks for a Halted session | Agree with change (no tags) |
| R7-19, R7-20 | "Conflicting keys is S-01" then "lost is destroyed" | Agree mechanically; the pair makes a retried reseeding commit destructive unless R7-23(b) is the wording version |
| R7-19, R7-23(b) | See above | Agree with change |
| R7-19, line 436 | Replacement of a session | Conflict unless creation is limited to an unlisted index |
| R7-20, R7-21, R7-22 | Destruction only after error-free reads | Agree for reported errors; silent wrong reads and S-02 are the owner's decision |
| R7-20, R7-26, OQ-3 | Lost material destroyed, halted material kept | Inconsistent in spirit; the draft notices (OQ-3) |
| R7-23(c), line 669 | Sector of the boot commit's slot | Conflict on a two-sector ring as worded |
| R7-26, R7-27 | Is a halted session in the table | Unstated; fixed under R7-26 |

## Consistency with earlier decisions

- `stages/00_design/output/decisions.md`, 2026-11-20 "Absorb queue": R7-16 extends it and contradicts nothing. The row text for R-05 differs in wording from the decision's ("absorb queue already holds two keys"); same meaning.
- Same file, "Detection claim" (forged absorb flag): untouched; OQ-8 is correctly carried.
- `docs/phase0-rulings.md`: rulings 12 to 15 (the reassembler is unauthenticated, one per peer, `discard`) are consistent with R7-18. Ruling 26 (§8 provisional) is consistent with treating the store rulings as non-wire.
- `docs/roadmap.md` R5: R7-01 is needed for it. R9: no ruling delivers on a failure path. R3 and R10: R7-05 and R7-07 hold fewer keys; R7-20's appeal to them is weaker than stated. Phase 1 gate "no dead session": R7-02 as drafted and R7-03's class A reading both fail it.
- `CLAUDE.md` (repository): R7-09 correctly stops at the protected test.

## Model-claim check

Claim under test: "No ruling below needs a model change." Sources: `model/README.md` (message layer, healing, absorb queue sections), `model/healing_queue.pv` (queue functions, read), and the resync-key lines of `model/messages.pv`, `model/healing.pv`.

| Ruling | Touches | What the model assumes | Change needed |
|---|---|---|---|
| R7-01 to R7-04, R7-06, R7-08, R7-24 | §7.6 | "Resync (§7.6) and its liveness claims are not modelled" (`model/README.md`) | No |
| R7-05 | When an RSK is erased | `messages.pv` reveals RK_0 and both RSK_d,0 in the worst-case state; the healing files reveal both resync keys at t. Erasing earlier removes attacker knowledge | No |
| R7-07 | Retained chains | `messages.pv` has one epoch; the healing files reveal an epoch 0 state with no retained chain. Fewer chains held than reading A | No |
| R7-09, R7-10, R7-27 | Window, counts, candidate order | "every position is recognisable at once"; tag collisions abstracted | No |
| R7-11, R7-25 | Body limit, cadence | Schedules are fixed; no cadence in the model | No |
| R7-12, R7-13 | Epoch limits | Classical steps bounded at epoch 3, Braid epochs at 2 | No |
| R7-14, R7-15, R7-17, R7-18 | Error signal, SLOT, chunking | Chunk layer and failure identifiers not modelled | No |
| R7-16 | Guard on transition 7 | In S_Q and S_H2 the ek receiver of epoch 2 takes transition 7 holding one key (K_pq(1)); `qpush` already fails on a third. The guard passes in every modelled schedule | No |
| R7-26 | Halt | A failed check ends the role | No |
| R7-19 to R7-23 | §8 | "Erasure from storage, power-loss commit ordering" are outside the model | No |

The claim holds. One statement beside it does not: the draft says OQ-1 "would" need a model change. OQ-1's candidate fix is a §7.6 sender rule, and §7.6 is not modelled, so it would not. OQ-8 would. None of the changes proposed in this review touches a modelled construct.

## Missing rulings

Findings of the five verdicts: every finding is either ruled or listed under "need no ruling", except M2-F9, M2-F14, M3-F21, M4-F12, M5-F15, M5-F16, M5-F18, M5-F19, M5-F21 and M5-F22, which appear in neither list. All are tests, process, layout or RAM hygiene and need no specification ruling, with one exception: M5-F21 (after a halt the decapsulation key and Encaps1 state stay) is the Braid half of OQ-3. The list should name them so the next reader does not have to check.

Points that need a ruling and have none:

- **MR-1. The kept entry is dropped by a late message frame (line 604, Decision r3); a capped sender is then never answered.** Execution: X is capped at block 240 and retransmits its flagged RESYNC(240). One earlier DATA frame of X is still held by a store-and-forward relay. Y accepts RESYNC(240): b becomes 240, the unused entries of Y's old blocks become skipped keys (line 605), the kept entry is RESYNC(240). Y's reply is lost. The late DATA frame arrives and opens under a skipped key: "a DATA ... frame from the peer is accepted in that chain", so the kept entry is dropped, "because a capped peer sends none of these". The reason is false for a frame sent before the peer was capped. X's retransmissions now find no tag (the floor is 241). Y never replies again; X can only retransmit (line 603). X is released only if Y's own traffic crosses a block boundary with rule (b) or Y reboots. An attacker without keys can cause it: delay one frame, drop one reply. Proposed ruling (class C, receiver text, no wire change): "the kept entry is dropped when a DATA, DATA_RK, CHUNK or ACK frame is accepted from an entry at or after (j, 0), where j is the kept entry's block". Conformance: `m3-late-frame-does-not-drop-kept-entry`.
- **MR-2. Rule (c)'s chain** (line 602 against line 601). Wording under R7-03.
- **MR-3. OQ-1 as a ruling.** See open questions.
- **MR-4. A Halted or lost session on receive.** Wording under R7-26.
- **MR-5. The LIMIT event.** Line 731: "LIMIT (sending chain reaches counter 2^24 - 1)". Line 747 makes the turn holder propose "at the next SEND" after LIMIT, and line 727 makes it repeat the proposal under epoch c until answered; if LIMIT means the last entry is used, neither can be sent and the session can never step again. With R7-01 a chain also runs out by blocks (each fresh RESYNC skips up to 32 counters), not only by counter. Unreachable in practice, like R7-12 and R7-13, which the draft did rule on; the unit `m4-limit-forces-proposal` needs a definition. Proposed: LIMIT is raised when the chain enters its last block (2^19 - 1, line 560); user frames are refused from then on except DATA_RK of a pending or due proposal.
- **MR-6. Replacement when 64 sessions are held.** Line 366 lets a pairing with an existing peer proceed at any count; line 436 keeps the old session until the new one is Done or promoted; line 623 has 64 indices. No index exists for the new session. Needed with R7-19. For the owner: refuse (P-12), or reserve one index for a replacement in progress.
- **MR-7. Order of halts at one event.** Wording under R7-16.
- **MR-8. The window and look-ahead at the top of the chain.** Line 604's `b + 256` and line 585's block b + 1 and `BK_(b+2)` pass 2^19 - 1 near the end of a chain; say that they stop at 2^19 - 1.

Items in "need no ruling" that do need one: M4-F8 (LIMIT wiring) depends on MR-5; M2-F6 and M5-F13 (halted session accepts) depend on MR-4. The row for M3-F7 contains a ruling of its own ("The kept entry may be stored as its block number"); it is sound (line 604 derives key and nonce on match) and should be stated as a ruling, since it fixes a stored format. The other rows are settled by the lines they quote; I checked each quotation.

## Open questions

| OQ | Before the rebuild starts? | What I would rule |
|---|---|---|
| OQ-1 | Yes, with the §7.6 rebuild | Adopt the candidate as a class C ruling: on accepting a RESYNC whose `ack_epoch` is lower than this party's sending epoch while its sending block is 2 or more, rule (g) applies as if `ack_block` were 0. It works because the peer, hearing nothing it can open, sends rule (b) RESYNCs at each of its block starts, and if the peer is silent this party's own rule (b) already covers it. Cost: at most one RESYNC per block. Without it, 64 consecutive losses after a step silently lose up to 238 further blocks of frames (blocks 2 to 239, lines 585, 603) over a working link. No model change |
| OQ-2 | Yes, with the store rebuild | Owner. Default: no automatic destruction on S-02; unknown `version` is "unavailable" (R7-20 above) |
| OQ-3 | Yes, with the halt code | Owner. I would erase chains, RSKs, ratchet and Braid secrets and the queue in the halting commit and keep fingerprints and status: Halted is permanent (line 755), so the keys have no use, and the owner's 2026-11-20 instruction was the most secure choice. Default until he says: keep, contribute no tags (R7-26 change) |
| OQ-4 | No | Largely answered: the archived copy of 2026-09-07 and the saved copy of 2026-11-21 have the same specification body with whitespace removed (R7-28 above). A change and a revert between those dates without touching the revision line is the only remaining possibility. A second person should repeat it |
| OQ-5 | No; before the M3 milestone closes | Keep the assertion, against R7-02's replacement. As drafted the answer is known: both sides can be exhausted |
| OQ-6 | No | Adopt reading B now; tell the owner. The §9.2 rows decide it |
| OQ-7 | No | Owner, product. Option 1 is the default and is reversible without a wire change |
| OQ-8 | No | Unchanged; a wire change with its own model run |
| OQ-9 | No for §7.6, §9, §10 | The half-read record is pinned by plan Task 14's test; Ed25519 strictness is already a plan ruling. Both for the revision 7 text |

## What I did not check

- No code was built or run, no test, no ProVerif. The five verdicts' reproductions were taken as reported; I read only the two tests the draft cites (`skipped_evicts_lowest_counter_of_oldest_epoch`, `m3_limiter_schedule_anomalies_and_reset`).
- Every execution in this file is constructed by hand from the specification text. None was simulated. The dead session under R7-02, the stuck reply under R7-03 and MR-1 should each become a failing test before the fix is believed.
- The replacement wordings here are a reviewer's, unreviewed. In particular the argument that R7-02's replacement cannot exhaust both sides is an argument.
- Of the five verdicts I read the findings sections, the §9.2 table of M4, the answers and "not checked" sections of M3 and M1, and M5's gap list; not the mutation tables, the coverage tables, M5's row-by-row table or its appendix.
- Of the specification I read §1, §2 (table), §7 to §13 in full and the §6 lines on replacement and flight 4; not §3 to §5, the rest of §6, §14 to §16 or the change logs. Of `decisions.md` I read from line 200 on. Of the model I read `model/README.md` by section and search, the first 140 lines of `model/healing_queue.pv`, and the resync lines of the other two files; not the process bodies.
- `protected.sha256`, the session log `docs/sessions/2026-11-21-maintainer-takeover.md` and the Phase 1 plan were not read.
- The archive comparison for R7-28 is one fetch, compared with whitespace removed; the copy is in the reviewer's scratch directory and is not kept. The 2026-11-18 copy was not available.
- Flash behaviour assumed in R7-20 and R7-21 (a wrong read with no error) is a general property of raw NOR flash stated from knowledge, not from a source in this repository; the owner's decision should not rest on it without a source.
- Whether the store-wide poison of R7-23(b) could be narrowed to one record was not analysed.

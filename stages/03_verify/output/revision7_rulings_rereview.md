# Scoped re-review of the revision 7 rulings, draft 2

Reviewed: `stages/00_design/output/revision7_rulings_draft2.md`, on 2026-11-21, by the session that wrote `stages/03_verify/output/revision7_rulings_review.md`. Same rules as before: read-only checkout, this one file written, nothing built, committed, pushed or installed. "Line N" is line N of `docs/spec/cairn-wire-v0.3.md` revision 6; every constant is cited from such a line.

One thing is new in how this review was done. The §7.6 rule set G1 to G14 was written out as a small Python model in the reviewer's scratch directory (not in the repository, not kept) and run with scaled constants, with five deliberate mutations of the rules as controls. What it covers and what it does not is stated under "Evidence from the scratch model". It is evidence, not proof.

## Overall verdict, per rebuild

| Rebuild | Verdict | Condition |
|---|---|---|
| §7.6 (resync) | PASS | from draft 2 as amended by the changes under R7-01, R7-02, R7-06 and the unit specification below |
| §9 (classical ratchet) | PASS | as amended under R7-33 |
| §10, §11 (Braid) | PASS | as amended under R7-16 (one unit) |
| §8 (store) | PASS | as amended under R7-21 and R7-20; the owner questions stay open and their defaults are what is built |

No ruling in scope is rejected. I found no dead session, no R5 reuse, no unanswered capped sender and no stall an attacker without keys can cause under G1 to G14, by hand or in the model. The drafter was right on both points where it departed from my R7-02 replacement, and my own default condition for R7-21 was too weak; both are set out below.

## Table

| Ruling | Verdict | One line |
|---|---|---|
| R7-01 | ADOPT WITH CHANGE | Sound; "retransmitted once" in the new rule (g) sentence needs its scope, and whether a boot RESYNC is sealed at boot or at the first send must be said |
| R7-02 | ADOPT WITH CHANGE | G2, G4, G7, G8 hold; wording omits "has no last RESYNC", and "one fresh RESYNC serves every rule a frame triggers" is used by W3 and stated nowhere |
| R7-03 | ADOPT | G9 is what was asked, plus the needed exception for a capped replier |
| R7-05 | ADOPT | As asked |
| R7-06 | ADOPT WITH CHANGE | Table G1 is complete for the sender; the receiver side lacks the role of each receive chain |
| R7-29 | ADOPT | As proposed; the model's control without it sticks |
| R7-30 | ADOPT | As proposed |
| R7-31 | ADOPT | As proposed; G11 says "fresh", line 605 already covers the reopened case |
| R7-33 | ADOPT WITH CHANGE | Extension to CHUNK and ACK and the new row 754 are right; LIMIT must be a condition on the position, and R-04 at LIMIT has no answer |
| R7-16 | ADOPT WITH CHANGE | Six rows partition both events, no gap, no deadlock; one listed unit cannot be reached |
| R7-21 | ADOPT WITH CHANGE | The condition for the automated wipe (mine, from the first review) lets one boot of wrong reads erase every session; replaced |
| R7-34 | NEEDS OWNER | Default (refuse) is sound and buildable; it changes the replace guard of line 366, which the "Changes" field does not say |
| R7-28 | ADOPT | Hash reproduced on the saved copy and on the archived copy; procedure unambiguous with one clause added |
| R7-20 | NEEDS OWNER | Question fair; the default must say that "lost" is not written to the table, or it answers the owner's first question for him |
| R7-09 | NEEDS OWNER | Question fair, default buildable |
| R7-07, R7-12, R7-18, R7-19, R7-22, R7-23, R7-24, R7-25, R7-26 | ADOPT | Changed as reviewed; one line each below |

## 1. The §7.6 group

### The two points where the drafter rejected my R7-02 replacement

**Deferral, not cancellation, of the boot RESYNC. The drafter is right.** I checked my replacement only with the peer's b at 240. The drafter's execution with b at 239, step by step against the text:

1. Y has accepted frames of X's block 239: Y's b is 239 and it holds blocks 239 and 240 (line 585).
2. X fills block 239, is capped, seals RESYNC(240). Y opens it: 240 is b + 1, so by line 605 ("If `j' > b + 1` ... Otherwise change no position") b stays 239.
3. X reboots. Lease 241 (line 589). Under my wording rule (a) "is satisfied by retransmitting the stored last RESYNC", so nothing announces block 241.
4. Y's reply reports 239. X's A is 239; 241 is below 239 + 240; X is released and sends entry (241, 0).
5. Y holds blocks 239 and 240. No tag. Every frame of block 241 is lost until some later rule produces a RESYNC.

That is loss, not death, but it is loss my wording causes and the frozen rule (a) prevents. Under G8 X seals RESYNC(241) on release, Y moves to 241, and (241, 0) is recognised. The model's control `cancel_boot` does not fail the liveness check (delivery resumes within a few blocks), which is consistent: the defect is lost frames.

**The closed list (c), (e), (f). The drafter is right.** My wording allowed "a rule that calls for a RESYNC" to seal whenever the acknowledgement fields differ. Execution on a one-way link (X's frames lost, Y's delivered), X capped at block 240 with A = 0:

1. Y hears nothing, so rule (b) (line 602) seals a RESYNC at each of Y's block starts, each reporting `ack_block` 0.
2. X opens each. X's sending block is 240, at least 0 + 2, so rule (g) fires. X also receives Y's message frames, so its b for Y's chain has risen by one block since X's last RESYNC: the fields differ.
3. Under my wording X seals a fresh RESYNC: blocks 241, 242, ... one per block of Y. After 15 of Y's blocks X stands at 255 with nothing left, and every one of those frames was lost.

Under G7 item 3 rule (g) is answered by the retransmission and only rule (c) (every 64 blocks, line 602) and rule (f) spend headroom: W2's "at most six of sixteen" is right (I count rule (e), at most three or four under rule (c) before Y is itself capped at 240, and one under rule (f)). The drafter's second reason, that my wording loses the bound of 64 that both cases of its step 3 use, is also correct: with any rule allowed, a first report in a newly heard epoch can carry block 0. The tightening of my condition (3) to "no capped announcement exists" is right for the reason given.

### The drafter's own rule: rule (g) at an announced block retransmits F (G6 item 2)

Attacked six ways.

| Attack | Result |
|---|---|
| F cannot be opened by the peer | Not possible while F is current (m = 0): every message frame and every earlier RESYNC of the chain is at a lower block, so the peer's b and r are below F.block; if the peer already opened F, k = F.block and G12 clears k only for a message frame at or after that block, of which none was sealed |
| The retransmission is lost | The sender's next frames, at (a, 0), are not recognised by a peer that is behind, until rule (b) or a later rule (g) acts at the next block start. Same exposure as the frozen rule, which also sends one RESYNC |
| An attacker without keys triggers it | No: rule (g) acts only on a fresh RESYNC (G13); a replay finds no tag and a reopened kept RESYNC triggers only rule (f) |
| R5 | Byte-identical frame, nothing sealed |
| A released sender retransmits a flagged F | The peer answers once under rule (f); its answer reports at least a - 1, so rule (g) does not fire again. No exchange without end, in the model either |
| Scope of "once" | **Defect.** Line 602 says rule (g) acts "at most once per block". G6 says F "is retransmitted once". If that is once per block, a sender that is idle at (a, 0) while the peer keeps reporting that it is behind retransmits one frame and then stays silent, although a retransmission costs no block |

The model's control `no_g62` (rule (g) at an announced block does nothing) also passes the liveness check, so the rule is an improvement in how quickly a lagging peer catches up and is not needed for liveness. It is sound. Change under R7-01.

### Fresh attempts to break the rule set

By hand, each against G1 to G14 and the lines they cite.

- **Dead session, one epoch.** I re-derived steps 1 to 3 of "Why no pair of states is dead". The parts I pressed on: (a) in step 2 case (a), Y's reply is the old F_Y; X can open it, and it must be a first opening, because if X had opened it earlier A_X would already be at least a_X - 1 and X would not be capped; so X's A does rise. (b) "Exhausted means a = A + 255" holds also after a boot (lease A + 256, a = A + 255). (c) I5 for all three ways of becoming capped, and for a sender that is released and capped again with a flagged F followed by message frames (it seals at the new A + 240, which is larger than a). (d) Case 1 needs F_Y's `ack_block` to be above 0 to infer an earlier opened RESYNC, which is exactly what I6's 64 gives; case 2's claim that X entered its newer chain by accepting a frame of Y's current chain holds for each of the three ways a sending epoch changes (lines 737, 749, 750). I found no gap.
- **Dead session across a ratchet step.** The party in the older sending epoch switches as soon as it opens any frame of the other's new chain (line 749), and its ahead chain has a window from block 1 (G12), which covers the other's F at up to 255. So "both exhausted" in different epochs resolves by the switch: the new chain starts with A = 0 at block 0, not capped, and its first reply reports the new epoch. Checked for the proposer capped in c with the acceptor capped in c + 1 (W4), for the acceptor that has itself proposed c + 2, and for a first frame under c + 1 that is a proposal (line 750). No dead state.
- **R5.** The only seal is G3, guarded by "block larger than a", with a, F, m and the lease in one commit. After a boot the position is (lease, 0) and lease is a + 1. A proposed chain has sealed nothing. A replaced chain's key is erased. Retransmissions are the stored bytes. No reuse found; the model checks this on every sealed frame.
- **Unanswered capped sender (MR-1 and the R7-03 execution).** Both are closed by G12 and G9. The controls `k_any` (line 604 as frozen) and `f_literal` (line 606 as frozen) both produce a state that stays capped with every frame delivered; with G12 and G9 no such state was found.
- **Attacker without keys.** Replay of a kept flagged RESYNC: a capped replier answers with F (no news, no block spent); a replier that is not capped spends at most one block per limiter grant (line 606). Delivering old authentic RESYNCs in a chosen order: each fresh RESYNC of a capped party needs news under rule (c) or (f). Nothing an attacker without keys does seals a frame at an old block or clears k.
- **Reboot at every store mutation.** Seal commit done, frame not sent: F is stored and is retransmitted (capped) or superseded by the boot RESYNC (not capped). Accept commit done, reply not sealed: the pending reply is RAM and is lost; a peer that is capped retransmits, the kept block reopens, rule (f) fires again. Boot while capped with a capped announcement: nothing changes, any number of times. Power loss before a commit: the frame's entry is unused and nothing was released.

### Evidence from the scratch model

A model of G1 to G14 for two parties and one epoch: sender fields p, i, lease, a, F, m, A; RAM flags (boot RESYNC due, heard, rule (g) acted and pending); receiver fields b, held entries with a skipped-key cap, r, k; a network that keeps every frame ever sent and may deliver any of them at any time, any number of times (so drop, delay, reorder and replay); actions "user sends", "reboot" and "deliver". The reply limiter is left out (every reply is granted; a refused reply equals a dropped one). After every new state a check runs: from this state deliver everything the two parties now send, and assert that neither stays capped, that no endless reply exchange starts, and that user frames then flow in both directions. Invariants I2, I3 and I5 are asserted at every seal.

| Rules | Scaled constants (cap, headroom above it, rule (c) distance; 2 entries per block) | Distinct states checked | Result |
|---|---|---|---|
| G1 to G14 | 8, 3, 5 | about 300,000 | no failure |
| G1 to G14 | 4 to 6, 2 to 3, 2 to 5 (eight combinations) | 30,000 to 40,000 each | no failure |
| G1 to G14 | 3, 2, 2 | first hundreds | **endless RESYNC exchange** (see unit below) |
| Control: draft 1's boot RESYNC in the headroom | 8, 3, 5 | | fails: both sides exchange stale frames for ever |
| Control: line 606 as frozen | 8, 3, 5 | about 1,300 | fails: stuck capped |
| Control: line 604 as frozen (any message frame clears k) | 8, 3, 5 | about 1,900 | fails: stuck capped |
| Control: my replacement's "any rule with news" | 8, 3, 5 | about 300,000 | no failure (it drains headroom; it does not deadlock) |
| Control: my replacement's cancelled boot RESYNC | 8, 3, 5 | about 300,000 | no failure of this check (the cost is lost frames, see above) |

Limits: random walks with phases (partitions, boot storms), not an exhaustive search; one epoch, no ratchet step; no limiter; the reviewer's own reading of the rules; run once. Three of five controls fail, so the check can fail.

### Stored state (G1)

Every field the sender rules read after a boot is in the table with a write and an erase point: epoch, position, lease, `RSK`, a, F, m, A. Capped, "F is current", "capped announcement", the report, news and L are all derived from those and from the receive chains, so "rule (e) once" needs no stored flag. The RAM items are safe to lose: a lost "rule (g) pending" or pending reply is recovered as above; "boot RESYNC due" is recomputed at each boot from the lease and a.

Two gaps:

1. **The role of each receive chain** (retained, current, ahead) is not a listed field, and the report's E ("the newest epoch in which a frame from the peer has been accepted") is read from it after a boot. A current chain at b = 0 with one entry used and an ahead chain differ only by that used entry; the field should be explicit.
2. **Rule (d)** (the hello, line 602) after a boot of I before the hello was sealed: derivable (epoch 0, role I, lease 0, no a), and should be said to be derived.

Not §7.6 state, noted so that it is not lost: the queue of messages held while capped (line 603) has no stated home; if it is RAM, a reboot while capped drops the user's queued messages silently.

### The unit `m3-cap-liveness-exhaustive-small`

Not specified well enough to be written, and wrong in one stated value. Draft 2: "cap at 3 blocks, headroom 2 or 3 ... It does not depend on the values 240 and 255 beyond the headroom being at least two blocks". With cap 3 and a rule (c) distance of 2 the rule set itself misbehaves: every RESYNC moves the receiver's b by at least 2, so rule (c) fires on every one, and with A lagging by the two or three blocks of a reply exchange each reply is at A + 3 and flagged, so each draws another. The two parties exchange fresh RESYNCs without end, one block each. With the real constants a reply exchange moves b by one or two blocks against a distance of 64 (line 602) and a cap of 240 (line 603), so this cannot happen; it is an artefact of scaling the cap below the lag of a reply exchange. A unit written from the draft's sentence would fail on correct code. Raising either the cap to 4 or the distance to 3 removes it.

Specification to use:

- **Constants.** Entries per block 2 (for 32, line 53). Cap 5 (for 240). Headroom top cap + 2 and, in a second run, cap + 3 (for 255). Window b + headroom top + 1 (for b + 256, line 604). Rule (c) distance 3 (for 64). Skipped-key cap 4 entries (for 64, line 54). Constraint, to be asserted by the test itself: cap at least 4 and rule (c) distance at least 3 and less than the cap.
- **State.** Per party the fields of G1 for one sending and one receive chain, plus the RAM flags. The network is the set of all frames sent so far.
- **Moves.** A user frame from either party; a reboot of either party; delivery of any frame in the set to its addressee. Dropping is never delivering; replay is delivering again. Every reply is granted (the limiter is tested by its own units).
- **Bound.** All move sequences in which no sending block exceeds 3 x cap (one capped period, a release, a second capped period). If the oracle author finds this too large for an exhaustive search, the unit is split: an exhaustive search to block 2 x cap, and seeded random walks with partition and boot phases to block 5 x cap with the number of distinct states printed.
- **Assertions at every state.** No `resync_entry` and no message entry seals two plaintexts. Every sealed RESYNC is at a block of at most A + headroom top and inside the peer's window (I2). The first RESYNC of a capped period is at most at A + cap (I5). The flag equals "block at or past A + cap" (G4).
- **Assertion from every state.** Deliver, in rounds, every frame the two parties emit from now on (the capped ones retransmitting F). Within 12 rounds neither is capped and no frame is in flight. Then let each party send 8 blocks of user frames, all delivered: at the end neither is capped and each party has accepted frames of the other in the last 2 blocks.
- **Controls, required to fail.** The rule set with (1) a boot RESYNC sealed in the headroom, (2) the reply rule of line 606 as frozen, (3) the kept entry dropped by any message frame. A check that passes all three controls is void.
- **What it runs against.** The implementation, with these constants supplied through whatever seam the skeleton gives the conformance tests. If the implementation's constants cannot be scaled, the search runs against a reference model in the test, and a second unit replays the model's shortest failing-control traces and 1,000 random traces against the implementation at the real constants and compares every emitted frame. A search that only exercises the test's own model proves nothing about the code.
- **A third unit for the step.** `m3-cap-liveness-across-step`: the same check with one proposal and acceptance at a random point (the model above has no ratchet step; W4 and my hand executions are the only evidence for that case).

### Rulings of the group

**R7-01 ADOPT WITH CHANGE.** The four changes I asked for are applied as asked. Two additions:

> Where rule (g) acts while the chain stands at an announced block in which nothing has been sealed, the last RESYNC is retransmitted, once for each fresh RESYNC of the peer that satisfies rule (g), and nothing is sealed.
>
> The boot RESYNC of a sender that is not capped is sealed when the session is loaded, whether or not a frame is waiting.

The second is what W3 assumes ("each boot seals a fresh boot RESYNC"); "before any other frame" (line 602) can also be read as "at the first send", and the two readings give different frames on the air, so the oracle needs one. Sealing at load is the reading the walks and the model use; the cost (one block per idle boot until the cap) is bounded by G7.

**R7-02 ADOPT WITH CHANGE.** In the proposed wording, "A capped sender whose last RESYNC is not flagged, or has been followed by a message frame" omits the sender that has no last RESYNC at all (G7 item 1 covers it; the wording must). And W3 relies on one frame serving several rules ("its boot RESYNC is still due and its reply under rule (f) is that fresh RESYNC"), which no rule states; without it one implementer seals two RESYNCs for one accepted frame and spends two blocks. Changed and added sentences:

> A capped sender that has no last RESYNC, or whose last RESYNC is not flagged or has been followed by a message frame, seals one fresh RESYNC (rule (e)).
>
> When one accepted frame, or one boot, calls for a RESYNC under more than one rule, one fresh RESYNC is sealed and satisfies them all.

Do not write `m3-cap-liveness-exhaustive-small` from draft 2's description; use the specification above. In W1 step 4, "after 241, X's b is 241" holds only if X opens Y's RESYNC(241) first; if it opens RESYNC(240) first, 241 is then b + 1 and b stays 240. The outcome of the walk is the same; a test must not assert b = 241 for both orders.

**R7-03, R7-05, R7-29, R7-30, R7-31 ADOPT.**

**R7-06 ADOPT WITH CHANGE.** Add to the receive-chain table of G1: "role: retained, current or ahead; written in the commit that changes it (R7-07 items 2 and 3)", and to the derived list: "rule (d) is due while the chain of epoch 0 on I has sealed nothing".

## 2. The other rulings in scope

**R7-33 ADOPT WITH CHANGE.** The extension to CHUNK and ACK is right: they use message entries of the same last block (lines 496, 497), and without it a Braid epoch in progress could consume the 32 entries the proposal needs. The changed row for Proposing (line 754) is needed and contradicts nothing else: read as frozen, a proposer at LIMIT could never repeat a lost proposal (line 727). Two holes:

1. "LIMIT is raised when the sending chain's position enters block 2^19 - 1" leaves open whether the SEND that would use entry (2^19 - 1, 0) is sent as DATA and LIMIT then raised, or is itself the proposal. It also is an event, and after a reboot nothing raises it again.
2. Turn at LIMIT with the RNG test failed: R-04 (line 1039) says "send DATA instead", R7-33 says DATA is refused.

> LIMIT holds while the next message entry of the sending chain is in block 2^19 - 1, and it is evaluated from stored state before a frame is sealed. While it holds, an entry is used only for a DATA_RK frame carrying this party's proposal: in Turn the SEND that finds LIMIT holding is the proposal (line 747), in Proposing each SEND repeats it. Every other frame that needs a message entry is refused (M-10), in every state; so is a SEND in Turn when the RNG test has failed (R-04 is shown and nothing is sent). When no entry remains, every send is refused.

Stated residual, unreachable in practice like the rest of this ruling: if all 32 repetitions are lost the proposer can never send again and the peer may not propose.

**R7-16 ADOPT WITH CHANGE.** The three rows for KeysUnsampled/DUE and the three for HeaderReceived/SLOT each partition their event: the queue holds two keys or fewer than two (it cannot hold more), and with fewer than two the RNG test passed or failed. No overlap, no gap; the other rows of both states are untouched. The deadlock analysis is unchanged from the first review and still holds: both sides can only be waiting for one user frame from the turn holder. One listed unit cannot be written: `m5-halt-order-at-transition-7`. At transition 7 the epoch is not incremented (lines 873, 891), so B-05 does not apply, and with the new guard row a full queue yields "None", so R-05 cannot be reached there by any input. Replace it by:

> `m5-transition-7-with-full-queue-is-none-not-halt`; `m5-third-key-halts-before-any-change` uses a test hook to place a third key, since no input reaches it.

**R7-21 ADOPT WITH CHANGE.** The condition "the medium holds no valid key slot of any hot record" was my default in the first review and it is not safe. Execution: a node with 64 sessions boots at a low supply voltage; reads return wrong bytes and report no error. The global record fails its AEAD. Every key slot fails its check value (line 650), so no valid hot key slot is seen. The condition is true, and the node destroys every slot: all sessions gone, from one bad boot. A slot that cannot be validated is not evidence that it holds nothing.

What separates an interrupted first format from a damaged store is the record area: a session's state exists only in its hot and cold record slots, so if every one of those is blank, no key in the ring protects anything.

> If the global record has no loadable generation, every read succeeded, and every record slot of every hot and cold record id reads as erased or as destroyed, every key slot and record slot is destroyed and a new global record is created as at first boot. In every other case with no loadable global record the node sends and accepts nothing, shows the error, destroys nothing and tries again at the next boot (owner's decision pending).

Wrong reads show session record slots as neither erased nor destroyed, so they block the wipe. A medium that reads as entirely blank is indistinguishable from a new one, which first boot formats anyway. The three fault points of E3 satisfy the condition. This needs the medium to report "erased" and "destroyed" for a record slot; §8 is provisional. `m1-interrupted-format-recovers` stays; add `m1-unreadable-noise-does-not-wipe` (every slot filled with random bytes: nothing is destroyed).

**R7-34 NEEDS OWNER.** The default is sound, fails closed, and can be built now. It is not class B: line 366 lets a replacing pairing proceed at any count, and the default refuses it at 64, so it changes the replace guard itself (line 366, rows at lines 379 and 407) as well as P-12's condition (line 1064). Record that in "Changes". Say also where the refusal happens: at PEER_OK in WaitPeer, before flight 2 or 3 is sent, on whichever device holds 64 rows.

**R7-28 ADOPT.** Recomputed with a script written for this re-review, by the stated procedure, on `stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html`: start string found once, end string found twice (the last is used), body 35,513 characters, SHA-256 `e1b4914c5d33d48f4ca1d2fb81ec26b3edb67e356d85389d6759b363d80273cc`, ending "4.IPRThisdocumentisherebyplacedinthepublicdomain.". Equal to the draft's value. The same procedure on the archived copy of 2026-09-07 gives the same 35,513 characters and the same hash, so the archive comparison holds for the ruled procedure as well. The drafter's reason for ending at the document's last heading is right. The procedure is unambiguous once one clause is added: "`re.sub(r'\s', '', text)` on the decoded text". (The page contains U+00A0, which the Unicode pattern removes and the ASCII pattern does not; it lies outside the body, so both give the same hash today, and the clause keeps that from mattering.) The second-person condition is met for the hash; the archived copy was fetched by the same reviewer both times and is not kept.

## 3. Rulings marked "changed as reviewed"

| Ruling | Is it the change asked for | Anything new |
|---|---|---|
| R7-01 | Yes, all four | Rule (g) at an announced block retransmits F: new, sound, wording changed above |
| R7-03 | Yes | The exception for a capped replier that may seal nothing: new, needed, consistent with G7 |
| R7-05 | Yes | "sealed" where I wrote "sent"; same meaning, better |
| R7-06 | Yes (field m) | Table G1; one receiver field missing, above. No proposed specification wording for the stored fields; acceptable for provisional §8 |
| R7-07 | Yes, my wording | Nothing |
| R7-12 | Yes, bookkeeping only | Nothing |
| R7-16 | Yes, my rows | "a pending user request ... need not survive a reboot": new, harmless; one unreachable unit, above |
| R7-18 | Yes | Nothing |
| R7-19 | Yes | Reference to R7-34 |
| R7-20 | Yes, default as given | Drift by omission: see section 4 |
| R7-21 | Yes, my condition | The condition itself was wrong; replaced above |
| R7-22 | Yes, my sentence | Nothing |
| R7-23 | Yes, (b) and (c) | OQ-10 (store-wide stop) recorded as open; fair |
| R7-24 | Yes, my sentence | A unit for two backward steps |
| R7-25 | Yes | Nothing |
| R7-26 | Yes, my sentence | "Its reassembler is dropped (line 979)": already in the text |

None drifted in substance.

## 4. The owner questions

| Question | Fair and plain | Default safe and buildable now |
|---|---|---|
| R7-09 | Yes. It says neither behaviour is unsafe and asks only for the test | Yes: keep the code's behaviour |
| R7-20 | Yes. Three separate answers are asked for, and the cost of each side is stated without leaning | **Not yet.** The default says the row "stays and is shown as lost" and does not say whether "lost" is written into the table. If it is written, a later good boot never tries again, which decides the owner's first question (final at first sight) and removes the benefit the question describes ("the next start-up can still open the conversation"). Add: "Lost is determined again at every boot from what loads; nothing is written to the session's row or records because of it." |
| R7-21 | Yes. One fact is missing for a plain reader: with the default, a node in this state stays unusable until it is erased from a computer, because the phone has no command for it | Yes, with the condition replaced as above |
| R7-34 | Yes, including the cost of the default (delete first, then a failed pairing leaves neither) | Yes |
| OQ-3 | Yes. Both sides stated; "nothing to examine afterwards" is the honest cost of erasing | Yes: keep, no tags (R7-26) |

## What I did not check

- Nothing in the repository was built or run. The model is the reviewer's own, about 200 lines, one epoch, random walks, run once; it is not in the repository and its results must be reproduced by the unit specified above before anyone relies on them.
- The ratchet-step cases of the §7.6 group rest on W4 and on hand executions only.
- The liveness argument was re-derived by hand, not mechanically checked. The reply limiter's effect on recovery time was not examined beyond line 606's own statement.
- Rulings outside the stated scope (R7-04, R7-08, R7-10, R7-11, R7-13 to R7-15, R7-17, R7-27, R7-32, R7-35, R7-36) were read only where a ruling in scope refers to them.
- The "need no ruling" table and the interaction list of draft 2 were read, not re-verified line by line.
- The flash behaviour assumed under R7-21 (wrong reads without an error) is stated from general knowledge, as in the first review.

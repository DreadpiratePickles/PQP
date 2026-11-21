# Revision 7 rulings, draft

Status: DRAFT, written 2026-11-21 by a specification analyst session that wrote none of the code and none of the five reviews. Nothing here is adopted. Each ruling takes effect only when the owner, or the controlling session under his standing approval, records it in `stages/00_design/output/decisions.md`. The frozen specification was not edited.

Inputs read in full: the five verdicts `stages/03_verify/output/m1_store_review.md` to `m5_braid_review.md`; `docs/spec/cairn-wire-v0.3.md` revision 6 (SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` in `protected.sha256`); `docs/roadmap.md`; `stages/00_design/output/threat_model.md`; `stages/00_design/output/decisions.md` (from "Rulings made while planning Phase 1" on); `docs/phase0-rulings.md`; `docs/sessions/2026-11-21-maintainer-takeover.md`; `model/README.md` (message layer, healing, absorb queue sections) and the resync-key lines of the `.pv` files. Nothing was built or run except two read-only hash computations over the saved Braid page (R7-28).

"Line N" always means line N of `docs/spec/cairn-wire-v0.3.md` revision 6. Constants are quoted from those lines, never from memory.

## How to read the classes

- **A**: the specification already answers the point; the code is wrong. The line that answers it is quoted. No ruling is needed, only the fix.
- **B**: the specification is silent or can be read two ways, and a choice can be fixed without changing a byte on the wire or a proven property. A clarification. Some B rulings propose a new failure row or a guard; that is said in the "Changes" field.
- **C**: the specification text is wrong or unsafe as written and revision 7 must replace it. None of the C rulings below changes a frame byte, a label or a derivation; they change sender or receiver state-machine text.

Interim rule proposed for every ruling that adds a failure row: until revision 7 is reviewed and frozen, the implementation takes the ruled action and reports a halt without inventing a §13 identifier, as the absorb-queue ruling of 2026-11-20 did (`decisions.md`, "Absorb queue": "the implementation reports `CoreError::Halted` and does not invent a §13 identifier").

"Model change: no" means: the ruling touches nothing that `messages.pv`, `healing.pv`, `healing_queue.pv` or the pairing files represent, or it only removes key material earlier than the model's reveal assumes. `model/README.md` states "Resync (§7.6) and its liveness claims are not modelled" and that erasure from storage and power-loss ordering are outside the model, so the §7.6 and §8 rulings cannot contradict a model result. No ruling below needs a model change. Two open questions (OQ-1, OQ-8) would.

## Summary table

| ID | Source finding | Class | One-line ruling | Wire change | Model change |
|---|---|---|---|---|---|
| R7-01 | M3-F5, M2-X1 (with M3-F4) | C | A block that a RESYNC has announced is used up for RESYNC purposes: a further fresh RESYNC moves to the next block; sealing any RESYNC commits `send_lease = j + 1` first | no | no |
| R7-02 | M3-F1 (f02), M3-F9 | B | Any rule's fresh RESYNC may use the headroom up to A + 255 and carries the capped flag; past A + 255 the sender only retransmits its stored last RESYNC, and a boot RESYNC waits | no | no |
| R7-03 | M3-F14 | A + B | A reply to a retransmission is the last RESYNC again (line 606); "last RESYNC" and L are scoped to the sending chain, the reported epoch and the flag value, else the reply is fresh | no | no |
| R7-04 | M3-F17, M2-F15 | A + B | A RESYNC at b + 256 is inside the window (line 604) and must be accepted; the walk bound in line 605 is reworded | no | no |
| R7-05 | M4-F7, M3-F3, M3-F6 | B | One resync key per chain; a RESYNC is sealed under the key of the epoch it names; a resync window exists for the current and the ahead receive chains, not for a retained one; keys erased with their chain; one boot RESYNC, in the current sending chain | no | no |
| R7-06 | M3-F12 | A + B | A, the capped state, L and the stored last RESYNC belong to the sending chain and are reset when the sending epoch changes (line 603) | no | no |
| R7-07 | M4-F5 (with §8 bound) | B | Receive chains held are always within epochs cs - 1 to cs + 1; "a further epoch begins" means this party computes a further step; at most three chains, at most one retained | no | no |
| R7-08 | M3-F16, M3-F20 | C (row wording) | A RESYNC whose plaintext epoch or block differs from the entry that opened it is dropped as M-07; "entry erased" for a resync entry means the window floor moves past it and the hot record is committed | no | no |
| R7-09 | M2-F11 | B | Eviction looks at all 65 entries: if the newcomer is the lowest counter of the oldest epoch, the newcomer is the one not kept. Needs a human: an existing test pins the opposite | no | no |
| R7-10 | M2-F12 | B | The M-04 and M-06 counts are saturating RAM-only diagnostics, one per contact; M-04 counts against each contact whose entry was tried; no store write | no | no |
| R7-11 | M4-F14 | B | A sender accepts a user body of at most the profile's largest frame minus 21 minus 33 in every state, so every body fits DATA_RK | no | no |
| R7-12 | M4-F10 (M4-F9 is a code bug) | B (new row R-06) | No step is computed past classical epoch 2^32 - 1: the turn holder never proposes there; a proposal accepted there is dropped and halts | no | no |
| R7-13 | M5-F7 | A + B | B-05 exists (line 787, 1044); the check is made before any other action of a transition that would increment the epoch | no | no |
| R7-14 | M4-F11 | A | R-04 says "show error" (line 1039); the core must emit a user-visible error signal each time; same for the two §10.3 "Show error" rows | no | no |
| R7-15 | M5-F8 | A | Transition 7 happens at SLOT, with the RNG guard, and HeaderReceived is retried at every later SLOT (lines 873-874) | no | no |
| R7-16 | M5-F9 with M5-F8 | C (guards) | The ek receiver does not take transition 7 while its queue holds two keys; without this guard the 2026-11-20 halt is reachable by one lost frame | no | no |
| R7-17 | M5-F10 | A | Sender payload length is `min(P, max(32, object_len))` (line 975): HDR is one 96-byte chunk; CT2 is one 160-byte chunk where P is at least 160 | no | no |
| R7-18 | M5-F20, M5-F5 | B | Which identifier a chunk gets: C-01 to C-07 from the header checks, B-01 for "Other", C-08 only for a duplicate or a Late chunk that has its own row | no | no |
| R7-19 | M1-F2, M1-F3 (M1-F1 is class A) | B | Session creation first destroys every key slot and record slot carrying the new record ids; identical duplicate slots are one slot; two different valid keys for one generation is a lost record | no | no |
| R7-20 | M1-F4 | B | A session marked lost has all its key slots, then its record slots, destroyed at once; its table row stays, marked lost | no | no |
| R7-21 | M1-F5 | B | No loadable global record (including an interrupted first format): destroy every slot on the medium, then create the global record as at first boot | no | no |
| R7-22 | M1-F11 | A + B | A failed session boot commit stops that session only (line 1071); a failed global boot commit stops the node; a medium read error is not S-01; a generation at 2^64 - 1 is a lost record | no | no |
| R7-23 | M1-F9, M1-F13, M1-F14 | B | Cold counter is unique per cold key only; a commit that fails after its record is durable makes the store unusable until reboot; the boot commit's new slot avoids the sector of the loaded slot | no | no |
| R7-24 | M3-F11 | B | When the timer reads lower than the last grant, the limiter restarts its current interval from the new reading; arithmetic at the top of the range saturates to "wait" | no | no |
| R7-25 | M4 review, §9.1 check | B | Cadence (a) counts every frame sealed with a message entry of the current sending chain (DATA, DATA_RK, CHUNK, ACK), not RESYNC | no | no |
| R7-26 | M4-F4, M2-F6 | A + B | Halted is permanent (line 755); it is stored in the hot record in the commit that consumes the halting frame's entry | no | no |
| R7-27 | M2-F16 (mutation 5), M3 "not checked" | B | "Table order" of §7.4 step 4: by session index, then message entries by (epoch, counter), then resync entries by (epoch, block) | no | no |
| R7-28 | Session log 11:20, M5-F17 | C (Sources text only) | Pin the Braid text by a hash of the specification body, not the whole page, and commit the body text (it is public domain by its own section 4) | no | no |

## Rulings

### R7-01 One RESYNC plaintext per block

- **Source.** M3-F5; M2-X1 (the same from the message-chain side); bears on M3-F4.
- **Class.** C. The literal text permits an R5 violation.
- **Specification text.** Line 600: "At the start of a block (i = 0) it uses that block without skipping. Each resync entry is therefore used for at most one plaintext. A byte-identical retransmission of the last RESYNC frame sent is the same ciphertext, not a second use." Line 595: `resync_entry(j) = Expand(RSK_d,c, "cairn/v1/resync/msg" || u32(j), 48)`. Line 567: "If `i = 0` this enters a new block: derive the block as in §7.2, and first write `send_lease = j + 1` to the store (§7.5). If the §7.6 rules call for a RESYNC at this block, send it first."
- **The defect.** A sender at (j, 0) seals RESYNC(j). No message frame follows. A second rule then calls for a RESYNC with different acknowledgement fields or a different flag (reviewer's case: rule (b), then a rule (f) reply after b moved). The sender is still "at the start of a block", so by line 600 it uses block j again: one key, nonce and tag over two plaintexts. "Therefore" does not follow. A second gap: line 600 says a mid-block sender "enters j as in §7.3", but for the block-start case it does not say the block is entered, so a RESYNC sent alone at a block start (boot, reply) leaves `send_lease = j`, and the next boot announces block j again with other content.
- **Bears on.** R5 (`docs/roadmap.md` line 34: "No message key, tag or counter value is ever used twice, including across power loss"). §7.7 M2 is about delivered bodies and RESYNC delivers none, so no model property is touched; `model/README.md`: resync is not modelled.
- **What the text already assumes.** Line 606 (Decision r4): "each fresh RESYNC uses one of the 15 headroom blocks above A + 240 that rules (c), (e), (f) and (g) also need". The authors already counted one block per fresh RESYNC. The ruling makes the mechanism say so.
- **Options.** (1) A block that has been announced is spent for RESYNC purposes: a further fresh RESYNC moves to j + 1. (2) Send no second fresh RESYNC until a message frame has been sent; retransmit the old one. Rejected: a rule (f) reply must carry the new `ack_block` or the capped peer's A never rises (claim 3, line 607). (3) Put a per-block sequence number into the resync entry derivation. Rejected: changes a derivation input and the receiver's window; a wire change for a problem that needs none.
- **Ruling.** Option 1, with the lease made explicit for every case.
- **Proposed wording** (replace the three sentences of line 600 quoted above; add the last paragraph to "When to send", line 602):

  > A block is **announced** once a RESYNC for it has been sealed. The number of the last announced block is part of the sending chain's stored position. Sealing a RESYNC for block j enters block j as in §7.3 in every case, including at a block start: `send_lease = j + 1` and the announced block j are committed before the frame is handed to the carrier. At the start of a block (i = 0) that has not been announced, the sender uses that block without skipping. At the start of a block that has been announced, a fresh RESYNC moves to block j + 1 exactly as in the mid-block case, and the 32 entries of the announced block are skipped. Before sealing, a sender checks that j is larger than the last announced block of that chain and refuses otherwise. Each resync entry is therefore used for at most one plaintext. A byte-identical retransmission of the last RESYNC frame sent is the same ciphertext, not a second use.
  >
  > A RESYNC that announced block j satisfies rules (a), (b), (d) and (g) for block j: none of them calls for a second RESYNC at that block. Rule (b) is not evaluated at block 0 of a chain, which has no previous block.

- **Checked against the receiver.** After RESYNC(j) the receiver's floor is j + 1 and b is j (or was already at least j - 1). RESYNC(j + 1) is inside the window; by line 605 `j' > b + 1` is false, so no position changes and block j + 1 is the look-ahead block. The sender's next message at (j + 1, 0) is recognised. No receiver change.
- **Checked against the cap (with R7-02).** Each fresh RESYNC without a message between costs one block of the 240 before the cap or of the headroom after it. The triggers are bounded: (a) once per boot, (b) and (g) at most once per block, (c) per 64 blocks of receive progress, (d) once, (e) once per capping, (f) only when b rose above L, which needs a fresh frame from the peer. A reply to a replayed kept RESYNC is a retransmission (R7-03) and costs no block.
- **Cost if wrong.** Up to 32 unused message entries per extra RESYNC, which the receiver later holds as skipped keys until evicted; one block of cap room. No safety cost.
- **How to reverse.** Delete the added sentences. Not advised: the frozen text is the R5 violation.
- **Conformance units.** `m3-resync-entry-single-use` (property: over random rule sequences and reboots no `resync_entry` seals two different plaintexts); `m3-fresh-resync-at-announced-block-moves-on` (the reviewer's f03 and M2's e14); `m3-resync-at-block-start-writes-lease` (c1, f19: two reboots announce two different blocks); `m3-announced-block-stored`; `m3-identical-retransmission-is-same-bytes`; `m3-rule-b-not-at-block-zero`.
- **Changes.** Frame byte: no. Label: no. Failure row: no. State-table row: no (§7.6 is prose). Hot record gains one stored field (the announced block); §8 is provisional and not on the wire.

### R7-02 Which RESYNCs may use the headroom, and what happens at its end

- **Source.** M3-F1 reproduction f02 ("after a reload it returns `Err(Reject(M10))`"), M3-F9; follows from R7-01.
- **Class.** B.
- **Specification text.** Line 603: "A sender MUST NOT enter a block j >= A + 240 for a user frame, chunk or ACK; a sender that would need to is **capped**." "every RESYNC sent while capped carries `flags` = 0x01, whatever rule sent it". "Fresh RESYNC frames of a capped sender (rules (c), (e) and (f)) may use blocks up to j = A + 255 and no further." Line 602 rule (a): "After every boot, once per live sending chain, at the leased block, before any other frame." Line 607 claim (1): "A sender never enters a block at or beyond A + 256".
- **The gap.** "whatever rule sent it" implies rules other than (c), (e), (f) send while capped; the parenthesis reads as a closed list. Rule (a) after a reboot at a leased block of A + 240 or more is in neither. And nothing says what a sender does when its leased block after a reboot is A + 256 or more (reachable: a capped sender whose last RESYNC was at A + 255 reboots; its lease is A + 256).
- **Options.** (1) The headroom A + 240 to A + 255 is open to a fresh RESYNC of any rule; at A + 256 or more no fresh RESYNC is sealed. (2) Only (c), (e), (f) may use it; a boot RESYNC in the headroom is refused. Rejected: a rebooted capped sender could then say nothing fresh although claim (1) allows the block.
- **Ruling.** Option 1. A sender whose next block is A + 240 or more is capped, also directly after boot (A is stored, R7-06). A boot RESYNC in the headroom is sent with `flags` = 0x01 and counts as the rule (e) RESYNC. If a rule calls for a fresh RESYNC and the block it would use is larger than A + 255, the sender seals nothing: it retransmits its stored last RESYNC byte-identically at the carrier's pacing; a pending rule (a) stays pending and is sent first once A has risen. A rule (f) reply in that state is the retransmission.
- **Reason.** Keeps claim (1) absolute and never leaves a rebooted sender silent. The stored last RESYNC lies at a block of at most A + 255, inside the peer's window, so claim (3) still runs: the peer's reply raises A.
- **Residual, stated.** Two capped parties that have both used all 16 headroom blocks can only exchange stale retransmissions. Reaching that needs 16 fresh RESYNCs on each side while capped, each of which needs b to rise, which needs a frame from the peer that would also have raised A. I could not construct it from honest behaviour; see OQ-5 for the simulation assertion that should confirm it.
- **Cost if wrong.** A boot RESYNC spends a headroom block that rule (f) might have used. How to reverse: restore the closed list.
- **Proposed wording** (replace the last sentence of line 603's Decision r3 block): "Fresh RESYNC frames of a capped sender, whatever rule calls for them, may use blocks up to j = A + 255 and no further. A sender is capped whenever its next block is A + 240 or more, including directly after a boot. When a rule calls for a fresh RESYNC whose block would exceed A + 255, the sender seals nothing and retransmits its stored last RESYNC byte-identically; a boot RESYNC (rule (a)) then remains due and is sent before any other fresh frame once A has risen."
- **Conformance units.** `m3-boot-resync-in-headroom-is-flagged`; `m3-no-fresh-resync-past-a-plus-255`; `m3-boot-at-headroom-limit-retransmits-then-recovers`.
- **Changes.** None to frames, labels, failure rows or state tables.

### R7-03 What a reply under rule (f) retransmits

- **Source.** M3-F14.
- **Class.** A for the reported behaviour; B for the scope of "last".
- **Specification text.** Line 606: "the party replies once per accepted frame: with a fresh RESYNC if its b for that chain is now larger than its last report L, and otherwise with a byte-identical retransmission of its last RESYNC. The reply carries `flags` = 0x01 only if the replying party is itself capped." Line 601: "In a reply under rule (f), they name instead the epoch in the flagged RESYNC's `epoch` field and this party's b in that chain." "Call the `ack_block` of the last RESYNC a party sent its **last report** L."
- **Class A part.** The reviewer's f11 (a user frame sent, then six replies each a fresh RESYNC at a new block) contradicts line 606: b had not risen above L, so each reply is the last RESYNC again. Retransmitting RESYNC(1) after a message at (1, 0) is harmless at the receiver: by line 605 `j' > b + 1` is false and no position changes.
- **Gap.** L is one number, but a reply reports b "in that chain", and chains change with the epoch. Three cases have no stated answer: no RESYNC has been sent yet; the last RESYNC reported a different epoch; the last RESYNC carries a flag that is no longer true.
- **Ruling (B).** A reply is the byte-identical retransmission only if all of these hold: a last RESYNC is stored for the current sending chain (R7-06); its `ack_epoch` equals the epoch the reply must report; b in that chain is not larger than its `ack_block`; its `flags` equals the replier's present capped state. Otherwise the reply is fresh (and R7-01, R7-02 decide its block). For rule (c), L is taken as 0 when the last RESYNC reported another epoch or none exists.
- **Reason.** A retransmitted frame that names another epoch cannot raise the peer's A (line 605: A rises only "if `ack_epoch` equals the receiver's current sending epoch"), so the capped peer would never recover; a retransmitted flagged frame from a party that is no longer capped draws a needless reply.
- **Cost if wrong.** One block per fresh reply in those cases. How to reverse: drop the four conditions and compare numbers only.
- **Proposed wording** (append to the reply rule, line 606): "The retransmission is used only if the stored last RESYNC of the current sending chain has an `ack_epoch` equal to the epoch to be reported and a `flags` value equal to the replier's present state; otherwise, or if none is stored, the reply is fresh. Where the last RESYNC reported another epoch, L is 0."
- **Conformance units.** `m3-reply-fresh-or-retransmit` (existing name; f11 as its test); `m3-reply-fresh-when-last-report-is-another-epoch`; `m3-reply-fresh-when-flag-state-changed`.
- **Changes.** None.

### R7-04 A RESYNC at b + 256

- **Source.** M3-F17, M2-F15.
- **Class.** A for the behaviour, B for one parenthesis.
- **Specification text.** Line 604: "the receiver holds the tags of `resync_entry(j)` for j from w to b + 256". Line 605: "If `j' > b + 1`, set `b := j'` by walking the block chain (one Expand per block, at most 255), derive blocks j' and j'+1". M-07, line 1032: "RESYNC for an epoch that is not live, or block at or beyond 2^19".
- **Answer.** A RESYNC whose tag is in the window and which authenticates is processed; M-07 has two conditions and distance is not one. The code's refusal of distance 256 is wrong. An honest sender never uses b + 256 (line 603: at most A + 255, and A is at most b), so the window is one block wider than the cap, as line 598 intends ("a window wider than that bound").
- **Clarification.** "at most 255" does not match any natural count for j' = b + 256: the receiver holds `BK_(b+2)` (line 585), so reaching `BK_(j')` takes j' - b - 2 chain steps (at most 254) and holding the look-ahead for the new position takes j' - b (at most 256).
- **Proposed wording** (line 605, replace the parenthesis): "(one Expand of `cairn/v1/chain/next` per block, at most 256 from the held `BK_(b+2)` to the new `BK_(b+2)`)".
- **Cost if wrong.** None on the wire; a bound on authenticated work only. Reverse by restoring the old parenthesis.
- **Conformance units.** `m3-window-bounds` (add: RESYNC at b + 256 is accepted, at b + 257 finds no tag); `m3-jump-walk-bound`.
- **Changes.** None.

### R7-05 Resync keys across an epoch change

- **Source.** M4-F7, M3-F3, M3-F6. Checked together with R7-06 and R7-07.
- **Class.** B. Parts of it are class A and are marked.
- **Specification text.** Line 542: "Each classical epoch c (§9) gives each direction d a chain key `CK_d,c` and a resync key `RSK_d,c`." Line 530: `epoch` is the "classical epoch of the sender's current sending chain". Line 727: "The proposer keeps sending under epoch c until then". Line 604: "For each live receive chain the receiver holds the tags of `resync_entry(j)`". Line 605: "if c' is not a live receive epoch ... drop (M-07)". Line 586: "across all its live and retained chains". Line 581: "The worst case is a proposer, which holds three receive chains (§9.2): 64 x (3 x (64 + 256) + 64) = 65,536 tags". Line 687: "three receive chains (retained, current, newly computed), each with up to 32 stored entries, `BK_(b+1)`, its RSK and positions". Line 611: "RESYNC frames of an epoch whose `RSK_d,c` is still held".
- **Class A parts.** (i) A RESYNC is sealed with `resync_entry(j)` of `RSK_d,c` where c is the epoch in its own `epoch` field, the sender's current sending chain (lines 530, 595). A proposer therefore seals under epoch c until it switches (M3-F6 f22 is a code bug). (ii) Each live receive chain has its own window from its own key (line 604), so a proposer and an acceptor hold a window for the newly computed chain before any frame arrives in it (M3-F3 f09 is a code bug). (iii) Keys are stored per chain (line 687).
- **Gaps.** Whether a retained chain is "live" for §7.6 (line 586 separates "live and retained"; line 687 gives the retained chain "its RSK"). When a resync key is erased: the text gives no erasure point for any RSK. What "once per live sending chain" means for a proposer's second, unused sending chain.
- **Options for the retained chain.** (1) No resync window, no RSK, no kept entry for a retained chain. (2) Keep all three for it (the reviewer's fix direction for M3-F3).
- **Ruling.** Option 1, and these erasure points:
  1. A receive chain is **live** if it is the current chain or an ahead chain (R7-07). A retained chain is not live.
  2. In the commit in which a receive chain becomes retained, its `RSK`, its window state and its kept last-RESYNC entry are erased. A RESYNC of that epoch then finds no tag (M-03).
  3. In the commit in which the sending chain is replaced (`cs := c + 1`), the old sending chain's `RSK`, its stored last RESYNC frame, A, L and capped state are erased (R7-06).
  4. Rule (a) sends one boot RESYNC, in the current sending chain. A proposed sending chain in which nothing has been sealed is not live and gets none.
- **Reason for option 1.** A chain becomes retained only after a frame was accepted in a newer epoch, so the peer's sending chain has already moved on and it will never again seal a RESYNC in the retained epoch; every RESYNC of that epoch still in flight is a straggler or a replay. Processing one could only move b in a chain that carries late frames, or draw a rule (f) reply to a replayed flagged frame. Dropping the key shortens the §7.7 M1 exception ("an epoch whose `RSK_d,c` is still held") and removes 256 tags. Line 581's count stays right: three live chains (current and two ahead, R7-07) is the worst case.
- **Model.** `messages.pv` and `healing.pv` reveal both resync keys of the revealed state (`messages.pv` line 143: "resync keys are kept for the whole epoch"). Erasing a key at the end of its chain's live period, never earlier, is inside that assumption. No change.
- **Cost if wrong.** A late RESYNC of the previous epoch is not processed: a late-frame loss, never a position error. How to reverse: keep window and key for the retained chain until it is erased, and raise the tag count accordingly.
- **Proposed wording** (add after the receiver-window bullet, line 604): "A receive chain is live while it is the current chain or a newer computed chain (§7.5). When a chain becomes retained, its `RSK_d,c`, its resync window and its kept entry are erased in the same commit; a RESYNC of a retained epoch finds no tag. A sending chain's `RSK_d,c` is erased in the commit that replaces that chain. Rule (a) applies to the current sending chain only."
- **Conformance units.** `m3-resync-sealed-under-named-epoch` (f21, f22, M4 e8, e8b); `m3-window-per-live-chain` (f09); `m3-retained-chain-has-no-resync-window`; `m4-rsk-erased-with-chain`; `m3-one-boot-resync-current-chain-only`.
- **Changes.** None to frames, labels, failure rows or state tables.

### R7-06 When A, L and the last RESYNC reset

- **Source.** M3-F12; M3-F7 for storage.
- **Class.** A for A; B for the rest.
- **Specification text.** Line 603: "Let A be the largest `ack_block` received from the peer in a RESYNC whose `ack_epoch` equals this sender's current sending epoch; A = 0 when an epoch begins." Line 687: the hot record holds per sending chain "its last RESYNC frame (38 bytes) and position counters" and "A values".
- **Answer (A).** A belongs to the sending epoch and is 0 when the sending chain changes. The code keeps 400 across a step (f17).
- **Ruling (B).** A, the capped state, L, the stored last RESYNC frame and the announced block (R7-01) are fields of the sending chain: stored with it in the hot record, erased with it. A proposer's proposed chain starts with A = 0, not capped, nothing stored. When a frame both changes the sending epoch (§9.2) and carries acknowledgement fields, the epoch change is applied first, then line 605's test "`ack_epoch` equals the receiver's current sending epoch".
- **Reason.** A value from the old epoch would let the new chain run to block A_old + 239 while the peer's window for the new chain ends at 256, against claim (1).
- **Cost if wrong.** None known. Reverse: not advised.
- **Conformance units.** `m3-a-resets-with-sending-epoch` (f17); `m3-resync-state-stored-and-restored` (f04, f05, f02); `m3-epoch-change-before-ack-fields`.
- **Changes.** None.

### R7-07 Which receive chains are held, and when retention ends

- **Source.** M4-F5; the three-chain bound of §8 (line 687); needed by R7-05.
- **Class.** B.
- **Specification text.** Line 590: "When a new classical epoch's receive chain accepts its first frame, the previous epoch's receive chain is retained until 64 frames have been accepted in the new epoch, or until a further epoch begins, whichever is first; its unused entries count toward the 64 skipped-key cap." Line 731: "Receive chains for the peer's direction are held for every epoch from the retained one (§7.5) to the newest computed." Line 757: "Frames under epochs that are neither live nor retained have no tags". The §9.2 table (lines 735 to 755) has rows only for frames under cs - 1, cs and cs + 1.
- **The gap.** "a further epoch begins" is not defined. Two readings: (A) a frame is accepted in a still newer epoch; (B) this party computes a further epoch secret (it proposes, or it accepts a proposal).
- **What decides it.** Under reading A a party can hold four receive chains, and can accept a frame for which §9.2 has no row. Example: a party that proposed c hears the peer under c (chain c - 1 becomes retained), then accepts the peer's proposal for c + 1 within its first 64 frames (cadence (a), line 725: a proposal comes on the 33rd frame). Its cs is now c + 1 and the retained chain is c - 1 = cs - 2. A late frame under c - 1 matches a tag, and no row of §9.2 handles a frame under cs - 2. (The code today halts on it with R-01, M4 review table, "Extra behaviour".) If that party then proposes c + 2 it holds chains c - 1, c, c + 1, c + 2: four, where line 687 sizes three. Under reading B neither can happen.
- **Ruling.** Reading B, stated as an invariant:
  1. The **current** receive chain is the newest epoch in which a frame has been accepted (epoch 0 at the start). **Ahead** chains are computed chains of newer epochs. At most one **retained** chain exists, of the epoch just below the current one.
  2. When the first frame is accepted in an epoch U above the current one, chain U - 1 becomes retained (R7-05 erases its resync material) and every chain and skipped entry of an epoch below U - 1 is erased, in that commit.
  3. The retained chain and its skipped entries are erased when 64 frames have been accepted in the current epoch (frames of any type, RESYNC included, reopened kept RESYNCs excluded), or in the commit in which this party computes a further epoch secret, whichever is first.
  4. No entry is held for an epoch whose chain is not held.
- **Consequences, checked.** The held receive epochs are always within cs - 1 to cs + 1, exactly the rows of §9.2. At most three chains are held (retained plus current plus one ahead, or current plus two ahead), which is line 687's bound; three live chains is line 581's worst case. If the first frame of a new epoch is itself a proposal, the previous chain is retained and erased in the same commit, so late frames of it are lost; that is "whichever is first".
- **Bears on.** R3 (fewer old keys held: the threat model calls each retained epoch "a stated exception to forward secrecy"); R9 (no reachable frame without a row). §7.7 M1's exception "chains of a retained epoch (one, §7.5)" stays true. Model change: no (`messages.pv` has one epoch; the healing files check entries of epochs that absorbed a key, which retention does not hold longer).
- **Cost if wrong.** Late frames around two steps in quick succession are lost more often than under reading A. No safety cost. How to reverse: adopt reading A, add rows for frames under cs - 2 to all three §9.2 states and raise the §8 bound to four receive chains; that is a state-table change.
- **Proposed wording** (replace "or until a further epoch begins, whichever is first" in line 590): "or until this party computes a further epoch secret (it makes or accepts a proposal), whichever is first. Chains and skipped entries of any older epoch are erased when the retained chain is set. A party therefore holds receive chains only for epochs cs - 1 to cs + 1, at most three."
- **Conformance units.** `m4-retention-across-epochs` (e7, e7b); `m4-retained-entries-count-toward-skipped-cap`; `m4-retention-ends-at-64-or-next-step`; `m4-receive-chains-within-cs-minus-1-to-plus-1` (property); `m4-at-most-three-receive-chains`.
- **Changes.** None to frames, labels, failure rows or state-table rows.

### R7-08 A RESYNC that disagrees with its own entry; what "entry erased" means for a resync entry

- **Source.** M3-F20, M3-F16.
- **Class.** C, limited to the wording of row M-07 and one sentence of §7.6.
- **Specification text.** Line 605: "if c' is not a live receive epoch, or j' >= 2^19, drop (M-07)". Rows M-05 to M-07 (lines 1030 to 1032): "Drop ... Entry erased". Line 604: "Tags are kept in RAM; a matching entry's key and nonce are derived from `RSK_d,c` on match." Line 23: "\"Drop\" is a reject that also consumes the matching key entry because the frame was authentic."
- **Gaps.** (i) The entry that opens a RESYNC fixes an epoch (its chain) and a block; the plaintext repeats both. The text never says they must agree. Read literally, a frame opened by an entry of chain c that says epoch c + 1 (also live) and block 9 moves b in chain c + 1. Only the peer can make such a frame; the receiver should still not act on it. (ii) A resync entry is derived on demand, so it cannot be erased like a message entry, and the window floor is defined by the "last RESYNC block it accepted" (line 604); a dropped frame is not accepted, so its tag stays and the same frame is dropped again on every replay (f14).
- **Ruling.** (i) A RESYNC is valid only if its `epoch` equals the epoch of the chain whose resync entry opened it and its `block` equals that entry's block; otherwise M-07. (ii) For a frame opened by a resync entry other than the kept one, "entry erased" means: the floor w is raised to one more than that entry's block and the hot record is committed. This applies to an accepted RESYNC and to M-05, M-06 and M-07 alike.
- **Reason.** Fail closed on an inconsistent authentic frame (R9), and make "Drop" consume the entry as line 23 defines. Raising the floor on a drop cannot hurt an honest peer, which never sends such a frame.
- **Cost if wrong.** None for honest peers. How to reverse: remove the equality test.
- **Proposed wording.** Line 605, replace the first clause: "if c' is not the epoch of the live receive chain whose resync entry opened the frame, or j' is not that entry's block, or j' >= 2^19, drop (M-07)." Line 1032, condition: "RESYNC whose epoch or block is not that of the resync entry that opened it, or block at or beyond 2^19". Line 604, redefine w: "w is one more than the largest of b and the block of any resync entry of that chain that opened a frame (accepted or dropped)".
- **Conformance units.** Table unit M-07 (extended); `m3-resync-plaintext-must-match-entry`; `m3-dropped-resync-consumes-its-entry` (f14: the second copy finds no tag and costs no AEAD trial).
- **Changes.** Failure row: M-07's condition text. Frame byte, label, state table: no.

### R7-09 Skipped-key eviction when the newcomer is the oldest

- **Source.** M2-F11.
- **Class.** B. **Blocked: needs a human**, because an existing test pins the other reading and existing tests are protected.
- **Specification text.** Line 586: "A contact holds at most 64 skipped entries across all its live and retained chains (design:23); when a 65th would be kept, the entry with the lowest counter in the oldest epoch is erased. Decision (v0.3): oldest-first eviction keeps the most likely late arrivals."
- **Options.** (1) The comparison is over all 65: if the newcomer has the lowest counter of the oldest epoch, the newcomer is the one erased and the 64 held stay. (2) One of the 64 held is evicted, then the newcomer is inserted whatever its age (the code; pinned by `skipped_evicts_lowest_counter_of_oldest_epoch`, `crates/cairn-core/tests/epoch0.rs` lines 201 to 217, which asserts that an epoch-0 newcomer is kept and entry (1, 0) is gone).
- **Ruling.** Option 1. It is what "the entry with the lowest counter in the oldest epoch" says when the 65th is counted, and it is the only reading that fits the stated reason: option 2 evicts a newer entry to keep an older one.
- **Reachability.** The newcomer is older than held entries when the retained chain's b advances (a late frame in block b + 1 of the old epoch) after entries of the new epoch were skipped, and when a chain becomes retained and its unused entries join the cap (line 590).
- **Bears on.** R3 only weakly (either option erases one entry); R5 and R9 not at all. Model: `messages.pv` abstracts the window ("every position is recognisable at once"). No change.
- **Cost if wrong.** A late frame of the older epoch is lost where option 2 would have lost a late frame of the newer epoch. How to reverse: restore the test and the code.
- **Interim.** Both options are safe. Until the owner approves changing the protected test, the code keeps option 2 and this unit stays open.
- **Proposed wording** (line 586): "when a 65th would be kept, the entry with the lowest counter in the oldest epoch among the 65 is erased; if that is the new entry, it is not kept."
- **Conformance units.** `m2-skipped-cap-and-eviction-order` (rewritten: the reviewer's e16); `m2-eviction-newcomer-oldest-is-not-kept`.
- **Changes.** None on the wire. One protected test changes.

### R7-10 The counts of M-04 and M-06

- **Source.** M2-F12.
- **Class.** B.
- **Specification text.** Line 1022: "\"Count\" means a per-contact counter shown in diagnostics." Line 1029 (M-04): "Reject, silent, count | None; entries kept". Line 1031 (M-06): "Drop, count | Entry erased". Line 575: the tag table is "the union, over all contacts".
- **Gaps.** For M-04 the up to four candidates can belong to different contacts. M-04's state change is "None", yet a counter changes. Nothing says whether the counter is stored.
- **Ruling.** Each session has two diagnostic counters, M-04 and M-06: unsigned 32-bit, saturating, in RAM only, zero at boot, never part of a store record and never a reason for a store commit. They are not "state" in the sense of line 23. M-04 adds one to the counter of each distinct contact that owned at least one tried candidate. M-06 adds one to the counter of the contact whose entry opened the frame. Nothing is sent and nothing else changes.
- **Reason.** A stored counter would let anyone who can transmit cause flash writes: by line 581 a random frame reaches an AEAD trial with probability about 1.5 x 10^-5 for a full node, and each hit would be a hot-record commit. "Silent" and "None" are kept in every observable sense.
- **Cost if wrong.** Diagnostics lose their history at reboot. How to reverse: store the counters in the hot record at the next commit that happens anyway (never a commit of their own).
- **Proposed wording** (line 1022): "\"Count\" means a per-contact counter shown in diagnostics: saturating, held in RAM only, reset at boot, and never a cause of a store commit; for M-04 it is incremented for each contact that owned a tried candidate."
- **Conformance units.** `m2-m04-counts-per-candidate-contact`; `m2-m06-counts`; `m2-counts-cause-no-store-write`; `m2-counts-saturate`.
- **Changes.** None.

### R7-11 A body that fits DATA but not DATA_RK

- **Source.** M4-F14.
- **Class.** B.
- **Specification text.** Line 504 (DATA body): "at least 1 byte; at most the carrier's frame limit minus 21 (§12)". Lines 512 to 516: DATA_RK plaintext is `ratchet_pk` 32, `absorb` 1, then the body ("Total: 33"). Line 727: "The proposer repeats the same proposal (same `X_(c+1)`, same `absorb`) in every DATA frame, as DATA_RK, until it receives a frame under epoch c+1." Line 748: "Proposing | SEND | none | Send DATA_RK with the same proposal under c".
- **The gap.** While a proposal is pending, and at the SEND that makes it (line 742), a body longer than the frame limit minus 54 cannot be sent, and the text gives no action.
- **Options.** (1) One sender-side limit in every state: body at most largest frame minus 21 minus 33. (2) Refuse only while a proposal is pending (the code). The largest message a user can send then depends on hidden protocol state, and with a silent peer the refusal has no end. (3) Send the long body as plain DATA while Proposing, and do not propose at a SEND whose body does not fit. Safe for the receiver (every state has a row for DATA under c or c - 1), but it changes two rows of §9.2 and a user who sends only long messages never repeats or never makes a proposal, so the ratchet stalls. (4) Send an empty-body DATA_RK and then DATA. Two frames per message, and also against "in every DATA frame".
- **Ruling.** Option 1. With the largest frames of line 992 to 995 this is 233 - 54 = 179 bytes on Meshtastic, 182 - 54 = 128 on MeshCore, 465 - 54 = 411 on Reticulum and 65535 - 54 = 65481 on a fast link. A longer body is refused by the sending interface before any state changes. Receivers are unchanged and still accept a DATA body up to the frame limit minus 21.
- **Reason.** It needs no state-table change, it is deterministic for the user, and it cannot stall the ratchet. It is the conservative choice; options 3 and 4 remain available as a later revision if the capacity matters.
- **Cost if wrong.** 33 bytes of capacity on every message that is not a proposal: about 16% of a Meshtastic body and about 20% of a MeshCore body. This is a product cost for the owner to weigh (OQ-7).
- **How to reverse.** Raise the limit back to frame limit minus 21 and adopt option 3 with its two row changes.
- **Proposed wording** (line 504): "at most the carrier's frame limit minus 21 (§12) as received; a sender accepts a user body of at most the frame limit minus 54, so that every body also fits DATA_RK (§9.1)."
- **Conformance units.** `m4-body-limit-is-uniform`; `m4-long-body-refused-without-state-change`; `m2-receiver-accepts-data-body-to-frame-limit`.
- **Changes.** None.

### R7-12 Classical epoch exhaustion

- **Source.** M4-F10. (M4-F9, the overflow panic, is a code bug under R9 and needs no ruling.)
- **Class.** B, with a proposed new failure row.
- **Specification text.** Line 696: "Steps are numbered by a **classical epoch** c (u32, starting at 0), kept in state and never sent." Line 706 to 707: `ctx = u32(c+1) || u64(e_abs)`. There is no row for c + 1 exceeding 2^32 - 1; B-05 (line 1044) covers only the Braid epoch.
- **Ruling.** No party computes `S_(c+1)` when c = 2^32 - 1. The turn holder at that epoch treats the cadence as never met and sends DATA; at LIMIT it refuses to send and shows "re-pair in person". A DATA_RK accepted on the peer's turn when c = 2^32 - 1 is dropped and the session halts. The check comes before any other effect of the row.
- **Reason.** A saturating counter gives two different chains one epoch label (R5 in spirit, and `ctx` would repeat). Halting is the specification's answer to every other authentic but impossible proposal (line 759). It needs 2^32 steps and is not reachable in practice; the ruling exists so that the arithmetic has a defined result.
- **Cost if wrong.** None in practice. How to reverse: delete the row.
- **Proposed wording.** New row after R-04: "R-06 | §9.2 | A proposal would make the classical epoch exceed 2^32 - 1 | Drop; halt | Session Halted" (R-05 is the row proposed on 2026-11-20 for the absorb queue). Line 696: also correct "never sent": the epoch travels encrypted in RESYNC (line 530); proposed "never sent in clear".
- **Conformance units.** `m4-epoch-limit-no-proposal`; `m4-epoch-limit-proposal-halts`; `m4-no-overflow-on-epoch-u32-max` (e9).
- **Changes.** Failure row: adds R-06. Others: no.

### R7-13 Braid epoch wrap

- **Source.** M5-F7.
- **Class.** A, with one sentence of B.
- **Specification text.** Line 787: "Epoch wrap: the epoch is u64; Cairn halts the session before it would wrap (Braid spec §3.8)." Line 1044: "B-05 | §10.1 | Braid epoch would wrap | Halt | Session Halted".
- **Answer.** The code's saturating add reuses the epoch; B-05 must be implemented.
- **Clarification.** The two rows that increment are transition 5 (line 860) and transition 13 (line 891). The text does not say whether the other actions of that row still happen. Ruling: the test `e = 2^64 - 1` is made first; if true the row's action is replaced by the halt: no key is appended, nothing is sent, the frame's entry is consumed.
- **Proposed wording** (line 787, append): "The check is made before any other action of a transition that would increment the epoch (transitions 5 and 13)."
- **Conformance units.** `m5-epoch-wrap-halts` (e10); `m5-epoch-wrap-changes-nothing-else`.
- **Changes.** None.

### R7-14 "Show error"

- **Source.** M4-F11.
- **Class.** A.
- **Specification text.** Line 1039: "R-04 | §9.2 | RNG test failed when a proposal is due | Do not propose; send DATA instead; show error | None". Line 440: "any failure blocks key generation, pairing, ratchet proposals (§9) and Braid key generation (§10), and is shown to the user." Lines 844 and 874: "Show error".
- **Answer.** The behaviour is right and the signal is missing. The core must give its caller a user-visible error indication each time one of these three rows is taken; the node may show it once. The existing R-04 test does not reach the branch (the reviewer's note) and must use a SEND at which the cadence is met.
- **Conformance units.** `m4-r04-emits-show-error`; `m5-due-rng-failed-shows-error`; `m5-slot-rng-failed-shows-error`.
- **Changes.** None.

### R7-15 Transition 7 at SLOT

- **Source.** M5-F8.
- **Class.** A.
- **Specification text.** Line 869: "NoHeaderReceived | C*(HDR,e) | VfyHdr passes | Transition 6: store header | HeaderReceived". Line 873: "HeaderReceived | SLOT | RNG test passed | Transition 7: Encaps1; ... start emitting CT1(e), send first chunk | Ct1Sampled". Line 874: "HeaderReceived | SLOT | RNG test failed | Show error | HeaderReceived".
- **Answer.** Transition 7 is taken at a SLOT, never when the header completes. With a failed RNG test the state stays HeaderReceived and the next SLOT tries again. A SLOT exists only while the allowance is not used up (line 835), and the first CT1 chunk counts against it. A SLOT that ends in "Show error" sends nothing and uses none of the allowance. R7-16 adds one guard to this row.
- **Conformance units.** `m5-transition-7-only-at-slot`; `m5-header-received-retries-after-rng-failure` (e11).
- **Changes.** None.

### R7-16 The ek receiver and a full absorb queue

- **Source.** M5-F9 read together with M5-F8 and the ruling of 2026-11-20 (`decisions.md`, "Absorb queue").
- **Class.** C: two state-table guards. The 2026-11-20 ruling already implies the first; the second is new.
- **Specification text.** Line 843: "KeysUnsampled | DUE | RNG test passed | Braid transition 1". Line 873, transition 7: "append K_pq(e) to the absorb queue, unconfirmed". Ruling of 2026-11-20: "A party does not start a new Braid epoch while two keys are unabsorbed. If an append would be a third key anyway, the session halts".
- **The defect.** The ruling guards the ek sender's DUE. The ek receiver appends at transition 7 with no guard, and the two queues are not always equal in length: line 723, "the proposer pops the queue ... at proposal time ...; the receiver pops when it accepts the proposal." Reachable sequence with honest parties and one lost frame: both queues hold two keys; the turn holder T sends a DATA_RK with absorb = 1 and pops (one key left); T is the next ek sender and its DUE is met (for example "the user asks for healing", line 835), so its guard passes and it emits HDR; the DATA_RK is lost and the HDR chunk arrives; the peer, still holding two keys, reaches HeaderReceived and at the next SLOT transition 7 appends a third key: the session halts and both users must re-pair in person. That is a dead session from ordinary loss.
- **Ruling.** Add the queue test to both rows. In HeaderReceived, a SLOT while the queue holds two keys does nothing (no draw, no chunk, no error) and the state stays HeaderReceived; the next SLOT tests again. The halt on a third append stays as the fail-closed backstop.
- **Why the halt is then unreachable between honest parties.** The ek sender's queue cannot grow between its DUE and its transition 5 (it appends only at its own transitions 5 and 7), so one key at DUE gives at most two after transition 5. The ek receiver appends only when it holds fewer than two.
- **No deadlock.** The waiting receiver's queue shrinks when the peer's absorbing proposal arrives; the proposer repeats it "in every DATA frame" (line 727). If the proposer sends no further user frame, healing waits and the session lives.
- **Bears on.** R4 (healing proceeds), the roadmap's Phase 1 gate "no dead session". Model: `healing_queue.pv` never pushes a third key ("Queue capacity 2. Pushing a third key fails; no schedule here pushes one"); in its schedule S_Q the second epoch's transition 7 happens with one key held, so the guard passes. No change.
- **Cost if wrong.** A Braid epoch starts later than it could. How to reverse: remove the HeaderReceived guard; the halt returns.
- **Proposed wording.** Line 843 guard: "RNG test passed; the absorb queue holds fewer than two keys". New row: "KeysUnsampled | DUE | the absorb queue holds two keys | None | KeysUnsampled". Line 873 guard: "RNG test passed; the absorb queue holds fewer than two keys". New row: "HeaderReceived | SLOT | the absorb queue holds two keys | None | HeaderReceived". The 2026-11-20 row: "R-05 | §9.1, §10.3 | An append to an absorb queue that already holds two keys | Drop; halt | Session Halted".
- **Conformance units.** `m5-no-new-epoch-at-queue-length-two` (e12); `m5-transition-7-waits-at-queue-length-two`; `m5-lost-absorbing-proposal-does-not-halt` (the sequence above); `m5-third-key-halts-before-any-change` (e12b).
- **Changes.** State-table rows: two guards and two rows in §10.3. Failure row: R-05 as already proposed. Frame byte, label: no.

### R7-17 Chunk payload length of small objects

- **Source.** M5-F10.
- **Class.** A.
- **Specification text.** Line 975: "The sender uses payload length `min(P, max(32, object_len))`, where P is the profile's chunk payload (§12), and `k = ceil(object_len / payload)`. ... Decision (v0.3): small objects (HDR at 96 bytes, CT2 at 160) go as a single short chunk instead of one padded to P".
- **Answer.** The formula governs. HDR (96 bytes, line 800) is one 96-byte chunk on every profile. CT2 (160 bytes, line 825) is one 160-byte chunk where P is at least 160, and two 155-byte chunks on MeshCore (P = 155, line 993; the table at line 930 gives k = 2). Parity chunks have the same payload length as the data chunks.
- **Receiver.** No new reject. A chunk that passes C-01 to C-06 is accepted whatever sender produced its payload length; C-06 (line 976) checks only `object_len` and `k = ceil(object_len / payload)`.
- **Conformance units.** `m5-chunk-payload-length-rule` (e03, e17b, and CT2 on MeshCore).
- **Changes.** None.

### R7-18 Which identifier a chunk or ACK gets

- **Source.** M5-F20; M5-F5.
- **Class.** B.
- **Specification text.** Line 837: "\"Other\" in a row means every CHUNK or ACK event not given its own row for that state ...; for those, \"Drop\" means the frame was authentic, its entry is consumed and its content discarded (§13 B-01)." Line 1052 (C-08): "Duplicate chunk, or chunk of an object the §10 state has completed (Late) | Accept without effect; a Late chunk is not pushed to the reassembler; §10 may re-ACK". Line 980: checks C-01 to C-06 come before the push.
- **Gap.** A Late chunk in a state that has no Late row is both "Other" (B-01) and "Late" (C-08). The effect is the same; the identifier a test must expect is not.
- **Ruling.** Order of classification: (1) header checks, C-01 to C-06, in that order; (2) the §10 state: an event with its own row is handled by the row, and a Late event with its own row is C-08 with the re-ACK; every other event is "Other", B-01, not pushed; (3) for a pushed chunk, C-05 and C-07 from the reassembler, and a duplicate of a chunk already held is C-08 without effect. A reassembler error is never reported as B-01.
- **Cost if wrong.** A diagnostic label. Reverse freely.
- **Conformance units.** One unit per row C-01 to C-08 and B-01 with the identifier asserted; `m5-late-without-row-is-b01`.
- **Changes.** None (the rows keep their text).

### R7-19 Leftover slots when a session is created

- **Source.** M1-F2, M1-F3. (M1-F1 is class A: line 680.)
- **Class.** B.
- **Specification text.** Line 685: "a new session's hot record (generation 0, its key slot and its cold record) is written first, and the global record listing it is committed after; a power loss in between leaves an unlisted record, which boot step 3 destroys." Line 659: "wk_0 = 32 bytes from the node RNG, drawn when the record is created". Line 678: "Load the highest generation G <= H whose record opens under its own valid slot, searching every valid slot of r". Line 679: "deriving `wk_(H+1)` from `wk_H`, the highest valid slot".
- **Gaps.** Creation has no precondition on what the key ring already holds for that record id. If any valid slot of that id survives (a destroy that failed while the node kept running, or the M1-F1 defect), the next boot takes it as `wk_H` and roots the new session's ratchet on the old session's key (M1-F3), or finds two different keys for generation 0 (M1-F2). The text also does not say what two valid slots of one record and generation mean.
- **Ruling.** (i) Before writing generation 0 of a session, creation destroys every key slot, valid or not, whose `record_id` is that session's hot id, and every record slot of its hot and cold ids. If a destroy fails, creation fails (P-15 during pairing) and nothing of the new session is written. (ii) Two valid slots of one record and generation with equal `wrap_key` are one slot (destroy case (b) of line 684 copies a slot before erasing its sector, so a power loss can leave two copies). (iii) Two valid slots of one record and generation with different `wrap_key` values are a corrupted key ring: the record is lost (S-01). After (i) and the M1-F1 fix this cannot come from power loss.
- **Reason.** Keeps `wk_0` the only root of a session's key ratchet (line 659, and the reseeding bound of line 665) and keeps fail-closed behaviour for a state only corruption or tampering can produce.
- **Cost if wrong.** Extra destroy work at creation. How to reverse: drop (i) and rely on boot step 3 alone.
- **Proposed wording** (append to "Session creation", line 685): "Before anything of the new session is written, every key slot and record slot carrying its record ids is destroyed; if that fails, creation fails. Two valid slots of one record and generation with the same key count as one; with different keys the record is lost (S-01)."
- **Conformance units.** `m1-create-destroys-stale-slots-first` (E1 continued: the re-created session loads after a reboot); `m1-new-session-ratchet-rooted-on-fresh-key` (E2b); `m1-identical-duplicate-slot-is-one`; `m1-conflicting-keys-same-generation-is-s01`.
- **Changes.** None on the wire. §8 is provisional.

### R7-20 Key slots of a session marked lost

- **Source.** M1-F4.
- **Class.** B.
- **Specification text.** Line 1068: "S-01 | §8 | No loadable store generation at boot | Mark sessions \"lost\"; require re-pairing | Sessions lost". Line 689: "A node that finds no loadable generation marks each affected session \"lost\" and requires re-keying in person (§6). ... the only recovery is in person." Line 682: "no older key survives a boot". Boot step 2 (line 679) destroys lower slots "only after that commit completes", and a lost session has no boot commit.
- **Gap.** Nothing says what happens to the lost session's key slots and record slots. In the reviewer's E4 two keys survived every later boot and the older hot record still opened.
- **Options.** (1) Destroy everything of the session when it is marked lost. (2) Keep everything (the code). (3) Destroy only superseded generations.
- **Ruling.** Option 1. When a session is found lost (S-01 or S-02), the node destroys every key slot of its hot record, then every record slot of its hot and cold records, and commits the global record with the row's status "lost". The row and its fingerprint stay, so the user sees which contact must be re-paired; the row counts toward the contact limit until DELETE_SESSION or a replacing pairing (PEER_VERDICT 0x02, line 238) removes it. A power loss in between is finished at the next boot, because a listed session with no loadable generation is lost again.
- **Reason.** R10 and R3: a lost session's material has no legitimate use (line 689 forbids restoring an older copy, and loading an older generation would reuse entries, R5), while a flash dump could read used keys from it.
- **Precondition, see R7-22.** "Lost" is declared only when the medium was read without error. A read error is not S-01.
- **Cost if wrong.** A session that a corrected firmware could have loaded again (a parse failure caused by a bug, S-02) is gone for good. The specification already calls it lost; the owner may still prefer to keep S-02 material (OQ-2).
- **How to reverse.** Stop destroying; state the R10 exception in the threat model.
- **Proposed wording** (append to "No restore and no rollback", line 689): "When a session is marked lost, every key slot of its hot record and then every record slot of its hot and cold records are destroyed; the table row stays, with status lost, until the user deletes or replaces it."
- **Conformance units.** `m1-lost-session-keys-destroyed` (E4); `m1-lost-row-stays-listed`; `m1-lost-destroy-completes-after-power-loss`.
- **Changes.** None on the wire.

### R7-21 No loadable global record, and a power loss during the first format

- **Source.** M1-F5.
- **Class.** B.
- **Specification text.** Line 665: "A record is created only when the RNG test has passed (pairing Done or Pending for a session; first boot for the global record)." Line 678: "If none opens, the record is lost (S-01)." Boot step 3, line 680: "Destroy the key slots and record slots of any record_id that the global record does not list".
- **Gap.** With no global record there is no table, so nothing lists anything, and the text gives no way forward. In the reviewer's E3 a power loss during the first format left a medium that could neither boot nor be formatted.
- **Ruling.** If the global record has no loadable generation and every read of the medium succeeded, the node destroys every key slot on the medium, then every record slot, and then creates the global record as at first boot (if the RNG test has passed; otherwise it shows the error and tries again at the next boot). All sessions are lost and the user is told so. An interrupted first format is this case.
- **Reason.** It is boot step 3 applied to an empty table, it leaves no session key in the ring (R10), and it makes the node usable again. Under power loss alone a formatted store always has a loadable global generation (line 678, Decision r3), so the wipe is reached only by an interrupted first format, by corruption or by tampering; someone who can corrupt the flash can also erase it.
- **Cost if wrong.** As R7-20, for every session at once (OQ-2 covers the S-02 variant).
- **How to reverse.** Leave the medium untouched and require an explicit user action to format.
- **Proposed wording** (new bullet in §8 after "Boot"): "If the global record has no loadable generation, every key slot and then every record slot on the medium is destroyed and a new global record is created as at first boot. This also completes a first format that a power loss interrupted."
- **Conformance units.** `m1-interrupted-format-recovers` (E3, three fault points); `m1-global-s01-wipes-then-formats`; `m1-wipe-order-keys-before-records`.
- **Changes.** None on the wire.

### R7-22 Scope of a boot failure

- **Source.** M1-F11.
- **Class.** A for the session case; B for three neighbours.
- **Specification text.** Line 1071: "S-04 | §8 | Store commit at boot (boot step 2) fails | Send and accept nothing for that session; show error; retry at next boot | None". Line 676: "For each record r in the global record's table (and the global record itself)".
- **Answer (A).** A failed boot commit of one session's record stops that session only; the other sessions run.
- **Rulings (B).** (i) If the boot commit of the global record fails, the node sends and accepts nothing for any session, pairs and deletes nothing, shows the error and retries at the next boot (line 679: "before any other commit"). (ii) A medium read error while loading a record is not S-01: the session, or for the global record the node, is unavailable for this boot as in S-04, and nothing is destroyed. (iii) A valid slot whose generation is 2^64 - 1 leaves no generation H + 1: that record is lost (S-01, then R7-20), for that session only. It is reachable only by a planted slot, since the check value of line 650 is an unkeyed hash.
- **Reason.** (ii) keeps R7-20 and R7-21 from destroying material over a transient fault. (iii) gives a retry that can never succeed a defined end.
- **Cost if wrong.** (iii) lets a party with flash write access destroy one session; it could do so anyway.
- **Proposed wording** (S-04 row, action): "Send and accept nothing for that session, or for every session when the record is the global record; show error; retry at next boot". New sentence in "Boot" step 1: "A read error is not a lost record: that record is unavailable until the next boot and nothing of it is destroyed. A record whose highest valid generation is 2^64 - 1 is lost."
- **Conformance units.** `m1-s04-is-per-session` (E6); `m1-global-boot-commit-failure-stops-node`; `m1-read-error-is-not-s01`; `m1-generation-limit-is-s01`.
- **Changes.** Failure row: S-04's action text. Others: no.

### R7-23 Three small store points

- **Source.** M1-F9, M1-F13, M1-F14.
- **Class.** B.
- **Specification text.** Line 635: for a cold record the generation is "a counter that increases by 1 on every write". Line 669: the new slot goes "in a different erase sector from the slot (r, g)". Line 1067 (P-15): "Do not send flight 4; destroy any part of the new session already written (§8 Session creation); Fail".
- **Rulings.** (a) Cold counter. A cold write that a power loss orphaned can leave its counter value to be used again under a different cold key. That is allowed: the cold key is derived from the hot generation's wrapping key (line 662), so no key and nonce pair repeats. Required is only that a cold record's generation is larger than that of the cold record named by the loaded hot record. (b) Partly finished commit. A commit is complete when its step 4 has succeeded. If a step fails after the new record is durable, the store accepts no further operation until the next boot, whose boot rule finishes the work; nothing is transmitted or delivered on the strength of that commit (M-08, M-09). For P-15 this means R sends no flight 4 and fails; if the listing was already durable, the session reappears as Pending after the reboot, which is the flight-4-lost case of line 432 and is safe. (c) Sector choice at boot. When a boot loads G below H, the boot commit's new slot is written in a sector other than the one holding slot G, the only loadable key at that moment, and also other than slot H's sector where the ring has a third sector.
- **Cost if wrong.** None on the wire; reverse freely.
- **Proposed wording.** Line 635: "a counter that is larger on every write than in the cold record the loaded hot record names". "Commit procedure", new last sentence: "A commit is complete only after step 4; once any write of a commit has begun, a failure of that commit means the store is used again only after a boot." Line 679, append: "The new slot is written outside the erase sector of the loaded generation's slot."
- **Conformance units.** `m1-cold-counter-unique-per-cold-key` (E11); `m1-partial-commit-poisons-until-boot` (E9); `m1-boot-slot-avoids-loaded-slot-sector` (E12).
- **Changes.** None.

### R7-24 The reply limiter when the timer misbehaves

- **Source.** M3-F11.
- **Class.** B.
- **Specification text.** Line 606: "at most one reply per 60 seconds of the node's monotonic timer, the interval doubling after each such reply up to one hour"; "the monotonic timer is used for rate only, never for a security decision"; "the limiter state lives in RAM only ... and restarts at 60 seconds when the node boots".
- **Gap.** The text assumes a timer that never goes back. A counter that wraps or restarts without a reboot is not covered; the code then refuses every reply until the timer passes its old value (f10: zero replies in three hours).
- **Ruling.** If the timer reads lower than the time of the last grant, the limiter keeps its current interval and measures it from the new reading: the next reply is allowed one full current interval later. Sums that would exceed the timer's range saturate and mean "not yet". So a reply is never blocked for longer than the current interval (at most one hour) after an anomaly, and never granted sooner than the schedule allows.
- **Existing test.** `m3_limiter_schedule_anomalies_and_reset` (`crates/cairn-core/tests/resync.rs`) asserts only that the call directly after a backward step is refused; that stays true under this ruling, so no protected test changes. Tests for the later grant are new.
- **Cost if wrong.** None for security (line 606: rate only). Reverse freely.
- **Proposed wording** (append to the r4 decision, line 606): "If the timer reads lower than at the last reply, the current interval is measured again from the new reading."
- **Conformance units.** `m3-timer-anomalies` (f10, f10b, c3: bounded wait after a restart or wrap; no two grants closer than the interval at the top of the range).
- **Changes.** None.

### R7-25 What cadence (a) counts

- **Source.** M4 review, "§9.1 derivations" ("The counter counts only `SEND` events, not RESYNC, CHUNK or ACK frames; the specification says \"frames\"").
- **Class.** B.
- **Specification text.** Line 725: "The turn holder starts a proposal with its next DATA frame when either (a) it has sent 32 frames in its current sending epoch, or (b) its oldest unabsorbed Braid key is confirmed." Line 907 uses the narrower phrase "frames carrying a user body" where it means that.
- **Ruling.** Cadence (a) counts frames sealed with a message entry of the current sending chain: DATA, DATA_RK, CHUNK and ACK. RESYNC frames and entries skipped by the lease or by a RESYNC are not counted. The count is stored with the ratchet state.
- **Reason.** The purpose is to bound how many message keys one epoch secret produces before fresh X25519 material enters; CHUNK and ACK frames use message keys like any other. The cadence is local to the proposer: the receiver's guards (line 737) do not test it, so the two sides cannot disagree.
- **Cost if wrong.** Proposals come somewhat earlier during a Braid epoch. Reverse by counting user frames only.
- **Proposed wording** (line 725): "(a) it has sent 32 frames under message entries of its current sending chain (DATA, DATA_RK, CHUNK or ACK)".
- **Conformance units.** `m4-cadence-a` (extended with CHUNK and ACK frames); `m4-cadence-a-ignores-resync`.
- **Changes.** None.

### R7-26 Where a halt is stored

- **Source.** M4-F4, M2-F6.
- **Class.** A that a halt is permanent and that a halted session accepts nothing; B for where it is stored.
- **Specification text.** Line 755: "Halted | any | none | Reject; show \"re-pair in person\" | Halted". Line 894: "no frame is sent or accepted". Rows R-01 to R-03 and B-02 to B-05: "Session Halted". Line 687: the hot record holds "at most 100 bytes of status, cadence counters and A values". Line 23: a drop "consumes the matching key entry".
- **Ruling.** Halted is a stored status in the session's hot record. It is written in the same commit that consumes the halting frame's entry, before anything else happens; nothing is delivered. If that commit fails the session is Halted in RAM and M-09 applies; after a reboot the same frame, if it arrives again, halts again, because the ratchet and Braid state it is judged against are stored (M4-F2, M5-F14, class A). Reload restores Halted and both send and receive refuse.
- **Cost if wrong.** None. Whether the session's key material should also be erased at the halt is OQ-3.
- **Conformance units.** `m4-halt-survives-reboot` (e5); `m4-halting-frame-not-delivered-after-reboot`; `m2-halted-session-accepts-nothing` (e8); `m7-halted-session-sends-and-accepts-nothing`.
- **Changes.** None.

### R7-27 "Table order" of the candidates

- **Source.** M2-F16 (mutation 5, the four-candidate limit is untested); M3 review, "Not checked" (order across message and resync entries).
- **Class.** B.
- **Specification text.** Line 576: "Try `AEAD-Open` with each matching entry, at most 4 candidates in table order." Line 575: the table is the union of "every held entry (live chains, look-ahead and skipped) and every held resync entry". No order is defined.
- **Ruling.** Table order is: sessions by ascending session index (line 623); within a session, first all message entries, held and skipped together, by ascending (epoch, counter); then all resync entries, the kept entry included, by ascending (epoch, block). The first four matches are tried, whatever the frame's type byte; the type is compared with the key source only after an entry opens (step 5).
- **Reason.** Any fixed order is safe, because M-04 keeps the entries. A defined order makes the limit testable and makes M-05 reachable as line 577 intends (M2-F7).
- **Cost if wrong.** None. Reverse freely.
- **Proposed wording** (line 576, after "table order"): "(sessions by index; within a session message entries by epoch and counter, then resync entries by epoch and block)".
- **Conformance units.** `m2-four-candidates-then-reject-keeps-entries` (with five colliding entries from a test hook); `m2-candidate-order`; table unit M-05 through the session.
- **Changes.** None.

### R7-28 Pinning the Braid specification text

- **Source.** `docs/sessions/2026-11-21-maintainer-takeover.md`, 11:20 entry; M5 review header; M5-F17.
- **Class.** C, for the Sources paragraph only. No protocol text is involved.
- **Specification text.** Line 7 records for the fetch of 2026-11-18 a page hash `1406b75f...967bc6` and a text hash `a6830a9c...f7e5b1` "after these steps": decode as UTF-8, delete `<script>` and `<style>` elements, delete remaining tags, unescape character references, hash as UTF-8.
- **Evidence.** The copy saved on 2026-11-21 (`stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html`, 76,498 bytes, git-ignored) gives text hash `5b269c0508ba60edfe078c8749b916abbab4b2f9dcd0618da2af9343012c60de` under those steps (recomputed by this analyst; equal to the controller's and the M5 reviewer's value). Its page-byte hash is `1f9c3d91313a28c17bc4338198897aae1706ae3087961e29de712548dd82301d`, different from the M5 reviewer's fetch of the same day (`3e3b449b...5938`), as line 7 already says page bytes do. The revision line is unchanged: "Revision 1, 2025-02-21, Last Updated: 2025-09-26". The text the steps produce includes the site's navigation and footer (for example "Want to get involved with Signal? We're hiring!", a copyright line with a year range, and lists of site links), so the hash can change when the site changes and the specification does not.
- **Ruling.** Pin the body only, and keep the body in the repository. Body procedure: apply the steps of line 7; split into lines; strip each line; drop empty lines; keep from the first line equal to "The ML-KEM Braid Protocol" up to, not including, the first line that starts with "Want to get involved with Signal?"; join with a single line feed; hash as UTF-8. For the copy of 2026-11-21 this gives `02d5eeae65b3ab1fb8ec5b93108b8cb05d4faeb83271e703c62a19bdfc0abc9c` (44,695 characters; computed once by this analyst and to be reproduced by a second person before it is recorded). Create `docs/spec/refs/mlkembraid.sha256` (required by plan Task 13) with the URL, the fetch date, the revision line, the body hash and the procedure, and commit the body text beside it. The page states in its section 4, "IPR": "This document is hereby placed in the public domain", so committing the text raises no licence question; Signal's code is still never read.
- **What this does not settle.** Whether the specification body changed between 2026-11-18 and 2026-11-21 (OQ-4).
- **Cost if wrong.** A second hash to maintain. Reverse by deleting the file.
- **Proposed wording** (line 7, after the text hash): "Revision 7: the whole-page text hash is not stable, because it covers the site's navigation and footer; the pin is the hash of the specification body, `docs/spec/refs/mlkembraid.sha256`, with the body text committed beside it."
- **Conformance units.** A gate line that recomputes the body hash from the committed text; `m5-braid-info-strings-match-pinned-text` (the four strings of line 97 against the committed body).
- **Changes.** None to the protocol.

## Points the reviews raised that need no ruling

Each is settled by the quoted line. The fix is in the code or the tests.

| Finding | Settled by |
|---|---|
| M1-F1 unlisted key slot survives boot | Line 680: "Destroy the key slots and record slots of any record_id that the global record does not list" |
| M1-F8 in-place sector reclaim | Line 684, case (b): "copying every other live slot of that sector into erased locations of another sector and then erasing the sector" |
| M1-F10 `commit_table` unlists a session without key handling | Line 688: deletion "commits the global record without the session, then destroys every key slot of the session's hot record"; rows change only through creation (line 685) and deletion |
| M1-F6, F7, F12, F15 | Tests, RAM hygiene and gate wiring; R10 and the plan, not the specification |
| M2-F1, M3-F13 skipped keys never looked up | Line 575: the tag table covers "every held entry (live chains, look-ahead and skipped)" |
| M2-F2, M4-F13 unknown tag swaps chains | Line 23: "change no state"; line 1028: M-03 "None" |
| M2-F3, M3-F1 send cap not applied | Line 603: "A sender MUST NOT enter a block j >= A + 240 for a user frame, chunk or ACK"; line 566; M-10 |
| M2-F4 lease only before block 0; M3-F4 lease undone | Line 567: "first write `send_lease = j + 1` to the store"; line 589 (with R7-01 for a RESYNC sent alone) |
| M2-F5 keys in freed memory | Line 561: "Each entry is erased when used"; line 612 |
| M2-F7 M-05 unreachable | Lines 575 and 577: lookup is by tag over message and resync entries alike, and the source is compared with the type after opening |
| M2-F8 type checked after lookup | Lines 573 to 575: steps 1, 2, 3 in that order |
| M2-F10 malformed hot record accepted | Line 1069: S-02, "A record opens but its contents fail to parse" |
| M2-F13 zero-length fast-link record | Line 1026: a frame shorter than 21 bytes is M-01; a writer never emits one |
| M3-F2 window does not follow b | Line 604: "for j from w to b + 256" |
| M3-F7 resync state not stored | Line 604: "as part of the hot record"; line 624: the hot record holds "resync state"; line 687. The kept entry may be stored as its block number, since line 604 derives key and nonce from the RSK on match |
| M3-F8 rules (b) and (g) never fire; a replay counts as heard | Line 602 rules (b), (g); line 605: "A retransmission of the kept entry opens again and changes nothing except through rule (f)" |
| M3-F9 rules (d), (e) unreachable | Lines 602, 603 |
| M3-F10 256 Expand calls per junk frame | Line 604: "Tags are kept in RAM"; line 588: "at most 4 AEAD trials and no hashing" |
| M3-F15 limiter not reset by a fresh RESYNC | Line 606: "reset to 60 seconds when any other authenticated frame from the peer is accepted" (other than a retransmission of the kept entry) |
| M3-F18 refused `take_resync` moved the chain | Line 23; line 1035: M-10 "None" |
| M3-F19 RESYNC not sent first | Line 567: "send it first"; line 602 rule (a): "before any other frame" |
| M4-F1 repeated proposal halts | Lines 744 and 752: "X equals the stored X_c and a equals its absorb ... Deliver body"; line 727. The accepting party must store the accepted key and its absorb flag for this comparison |
| M4-F2, M5-F14 state not stored | Line 625: the cold record holds "the classical ratchet state (§9), the Braid state (§10), the absorb queue"; lines 569, 579 |
| M4-F3 stale next-epoch sending key | Line 750: "cs := c+1; then apply the Wait row" |
| M4-F6 `RK_0` kept in the store | Line 721: "`RK_c` is erased in the same commit that computes `S_(c+1)`" |
| M4-F8 LIMIT and the queue not wired | Lines 740, 747, 754; line 723 |
| M4-F9 overflow panic | `docs/roadmap.md` R9; no specification question |
| M5-F1 role never returns | Line 780: "roles then alternate every epoch" |
| M5-F2 no parity chunks | Line 908: "data chunks, then parity chunks, continuing until the object is acknowledged" |
| M5-F3, F4 any epoch accepted | Line 837: "including chunks and ACKs of any epoch other than e and e-1"; line 980; line 901 |
| M5-F5 no re-ACK, no ABS | Lines 855, 871, 875, 891; line 980 |
| M5-F6 transitions on index 0, before validation | Lines 847, 856 ("C(CT1,e)", any accepted chunk of the object); line 578 (validate before acting) |
| M5-F9 queue bound | `decisions.md`, 2026-11-20, "Absorb queue"; extended by R7-16 |
| M5-F11 `B_init` not erased | Line 780: "each erases `B_init` in the same commit"; line 338 |
| M5-F12 reassembly limits | Lines 979, 982, 984 |
| M5-F13 partial halt | Line 894 |

## Interactions checked

- **R7-01 with R7-02 and R7-03.** One block per fresh RESYNC is what line 606 already counts. Replies to replays are retransmissions and cost no block. At the end of the headroom the sender falls back to the stored frame, which is inside the peer's window, so claim (1) holds without exception and claim (3) still applies.
- **R7-05 with R7-06 and R7-07.** With held receive epochs limited to cs - 1 to cs + 1 and windows only for live chains: a proposer holds a window for its ahead chain before the peer's first frame in it (the acceptor's first RESYNC in the new epoch is recognised); the acceptor's old sending-chain state is erased at the switch, so nothing of the old epoch is retransmitted into a chain the peer may have retained; a capped proposer is still served, because its chain stays the peer's current chain until the proposer itself switches. The reply to a flagged RESYNC of epoch c from a proposer is sealed in the replier's epoch c + 1; on accepting it the proposer switches to c + 1 with A = 0 at block 0 and is no longer capped, so nothing is lost by the reply's `ack_epoch` naming c.
- **R7-07 with §9.2.** Every frame that can still match a tag has a row; the code's extra "halt on any other epoch" branch becomes unreachable in fact, not only by assumption.
- **R7-16 with the 2026-11-20 ruling.** The ruling stands; one guard is added on the ek receiver so that its halt cannot be reached by loss.
- **R7-20, R7-21 with R7-22.** Destruction happens only after error-free reads; a transient medium fault never triggers it.
- **R7-09 with R7-07.** Entries of erased chains leave the skipped store at once, so "oldest epoch" in the eviction rule is at most cs - 1.

## Open questions

1. **OQ-1. A sender cannot learn that its new epoch is not being heard until it is capped.** After a step, the acceptor sends in epoch c + 1. If all its frames there are lost beyond the two look-ahead blocks, the peer's RESYNCs keep reporting `ack_epoch` = c (line 601: "the newest classical epoch in which this party has accepted a frame"), which is not the acceptor's sending epoch, so neither A nor rule (g) reacts, and rule (b) does not fire while the peer is heard. The acceptor runs to block 240 (line 607 claim 2: 7,680 frames), then recovers through rule (e). Liveness holds; up to 240 blocks of frames are silently lost. A candidate fix: treat a RESYNC whose `ack_epoch` is older than the sending epoch as a report of block 0 for rule (g). That is a state-machine change and must be reviewed as such; it is not ruled here. Evidence that would settle the need: the Phase 1 asymmetric-link simulation with a step during the outage, counting frames lost before recovery.
2. **OQ-2. Destroy or keep on S-02.** R7-20 and R7-21 destroy material when a record opens but does not parse. If the cause is a firmware defect, a corrected firmware could have loaded it. Evidence: the owner's view of R10 against recoverability; and whether the store record's `version` byte (line 633) will be raised on every layout change, in which case an unknown version could be made "unavailable, nothing destroyed".
3. **OQ-3. Erase a halted session's keys.** A halted session can never be used again, so its chain, ratchet and Braid secrets could be erased in the halting commit, as R7-20 does for a lost session. Not ruled, because no review asked for it and it removes diagnostic state. Evidence: the owner's decision; no technical obstacle was found.
4. **OQ-4. Did the Braid specification body change between 2026-11-18 and 2026-11-21?** Evidence: the copy saved on 2026-11-18 (not in this clone; possibly on the main Mac or in the private archive repository), or an archived snapshot of the page from that week, normalised with the body procedure of R7-28 and compared with the 2026-11-21 body. Until then the implementation is checked against the 2026-11-21 text only (the M5 reviewer verified the four info strings and the KDF and MAC structure against it).
5. **OQ-5. Headroom exhaustion on both sides.** R7-02 argues that two capped parties cannot both use up 16 headroom blocks without one reply getting through. Evidence: an assertion in the Phase 1 partition and asymmetric-link simulation that no sender reaches A + 255 with a fresh RESYNC still due.
6. **OQ-6. Reading B of "a further epoch begins" (R7-07).** The argument from §9.2's rows and §8's bound is strong, but the author of line 590 may have meant reading A. Evidence: the owner's or the original author's confirmation; the simulation's count of late frames lost at consecutive steps under reading B.
7. **OQ-7. The 33 bytes of R7-11.** A product decision: 179 against 212 bytes per message on Meshtastic, 128 against 161 on MeshCore. Evidence: the expected message length distribution; if long messages matter, option 3 of R7-11 with its two state-table rows is the alternative.
8. **OQ-8. Forged absorb flag.** Unchanged from the ruling of 2026-11-20: naming the Braid epoch in the proposal would detect diverging queues, is a wire change, and needs its own model run. R7-16 does not address it.
9. **OQ-9. Carried from the revision 6 review, not from the five verdicts.** `decisions.md` ("Specification revision 6 adopted", last paragraph) leaves open what happens to a half-read record when the pairing-link framing changes, and Ed25519 verification strictness in §5. Both are for revision 7 and are outside this draft's sources.

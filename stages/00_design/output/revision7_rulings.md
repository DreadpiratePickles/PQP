# Revision 7 rulings

Status: adopted provisionally by the controlling session on 2026-11-21 under the owner's delegation; the owner may reverse any ruling; the frozen specification text is not edited and a revision 7 would carry these.

This is the file implementers work from. It consolidates `stages/00_design/output/revision7_rulings_draft2.md` with the amendments of `stages/03_verify/output/revision7_rulings_rereview.md`. The earlier records are `stages/00_design/output/revision7_rulings_draft.md` (draft 1) and `stages/03_verify/output/revision7_rulings_review.md` (first review). Ruling texts are those of draft 2 with the re-review's amendments applied; the one exception is R7-37, which is new and was reviewed on 2026-11-21 (adopted with change; its texts are the review's replacements). Notes inside a ruling headed "Draft 2." or "Re-review." record how it got its present form. Consequential edits made while consolidating are listed in the last section.

"Line N" means line N of `docs/spec/cairn-wire-v0.3.md` revision 6; every constant is quoted from such a line. Classes: A, the specification already answers the point; B, it is silent and a choice is fixed without a wire change; C, its text is wrong or unsafe and revision 7 must replace it. No ruling changes a frame byte, a label or a derivation, and none needs a change to the symbolic model. Where a ruling adds a failure row, the action is taken and reported as a halt without a new §13 identifier until revision 7 is frozen (precedent: `stages/00_design/output/decisions.md`, 2026-11-20, "Absorb queue").

Three rulings and two open questions wait for the owner; each has a default that is built meanwhile (section "Owner decisions pending"). A unit named "do not write yet" under such a ruling must not be written until he decides.

| Part | Rebuild | Rulings |
|---|---|---|
| 1 | The state store (§8) | R7-19, R7-20, R7-21, R7-22, R7-23, R7-34 |
| 2 | The message chain (§7.1 to §7.5) | R7-09, R7-10, R7-11, R7-27, R7-36 |
| 3 | Resync (§7.6) | R7-01, R7-02, R7-03, R7-04, R7-05, R7-06, R7-08, R7-24, R7-29, R7-30, R7-31, R7-37 |
| 4 | The classical ratchet (§9), retention and the halt | R7-07, R7-12, R7-14, R7-25, R7-26, R7-32, R7-33 |
| 5 | The Braid over the chunker (§10, §11) | R7-13, R7-15, R7-16, R7-17, R7-18, R7-28, R7-35 |

## Part 1. The state store (§8)

**Stored state this part implies.** Nothing new is stored. Fixed by these rulings: a session is created only at an unlisted record index after its record ids are cleared (R7-19); "lost" is recomputed at every boot and never written to a row or record (R7-20); a cold record's generation need only exceed that of the cold record the loaded hot record names (R7-23); a failed commit leaves the store unused until the next boot (R7-23). The medium must be able to report a record slot as erased or destroyed (R7-21).

### R7-19 Leftover slots when a session is created

- **Source.** M1-F2, M1-F3. (M1-F1 is class A: line 680.)
- **Class.** B.
- **Specification text.** Line 685: "a new session's hot record (generation 0, its key slot and its cold record) is written first, and the global record listing it is committed after; a power loss in between leaves an unlisted record, which boot step 3 destroys." Line 659: "wk_0 = 32 bytes from the node RNG, drawn when the record is created". Line 678: "Load the highest generation G <= H whose record opens under its own valid slot, searching every valid slot of r". Line 679: "deriving `wk_(H+1)` from `wk_H`, the highest valid slot".
- **Gaps.** Creation has no precondition on what the key ring already holds for that record id. If any valid slot of that id survives (a destroy that failed while the node kept running, or the M1-F1 defect), the next boot takes it as `wk_H` and roots the new session's ratchet on the old session's key (M1-F3), or finds two different keys for generation 0 (M1-F2). The text also does not say what two valid slots of one record and generation mean.
- **Ruling.** (i) A session is created only at a record index the loaded global record does not list. Before generation 0 of the new session is written, creation destroys every key slot, valid or not, whose `record_id` is that session's hot id, and every record slot of its hot and cold ids. If a destroy fails, creation fails (P-15 during pairing) and nothing of the new session is written. (ii) Two valid slots of one record and generation with equal `wrap_key` are one slot (destroy case (b) of line 684 copies a slot before erasing its sector, so a power loss can leave two copies). (iii) Two valid slots of one record and generation with different `wrap_key` values are a corrupted key ring: the record is lost (S-01); what happens to its material follows R7-20. With (i), the M1-F1 fix and R7-23 (b) (a failed commit is never retried at the same generation) this cannot come from power loss or from a retry.
- **Reason.** Keeps `wk_0` the only root of a session's key ratchet (line 659, and the reseeding bound of line 665) and keeps fail-closed behaviour for a state only corruption or tampering can produce.
- **Cost if wrong.** Extra destroy work at creation. How to reverse: drop (i) and rely on boot step 3 alone.
- **Proposed wording** (append to "Session creation", line 685): "A session is created only at a record index the loaded global record does not list. Before anything of the new session is written, every key slot and record slot carrying its record ids is destroyed; if that fails, creation fails. Two valid slots of one record and generation with the same key count as one; with different keys the record is lost (S-01)."
- **Conformance units.** `m1-create-only-at-unlisted-index`; `m1-create-destroys-stale-slots-first` (E1 continued: the re-created session loads after a reboot); `m1-new-session-ratchet-rooted-on-fresh-key` (E2b); `m1-identical-duplicate-slot-is-one`; `m1-conflicting-keys-same-generation-is-s01`.
- **Changes.** None on the wire. §8 is provisional.
- **Draft 2.** Review verdict ADOPT WITH CHANGE. Checked against line 436: a replacing pairing keeps the old session until the new one is Done or promoted, so if the replacement were created at the old session's index, draft 1's part (i) would destroy the live session before the new one is durable, and a P-15 failure would leave the user with neither. Part (i) is now limited to an unlisted index. Where no index is free (64 sessions and a replacement), see R7-34.

### R7-20 A session marked lost: OWNER DECISION

- **Source.** M1-F4. **Class.** B. **Review verdict.** NEEDS OWNER; accepted. Draft 1's ruling (destroy at once) is withdrawn as a ruling and becomes one of the owner's options.
- **Specification text.** Line 1068: "S-01 | §8 | No loadable store generation at boot | Mark sessions \"lost\"; require re-pairing | Sessions lost". Line 1069: "S-02 | §8 | A record opens but its contents fail to parse | As S-01". Line 689: "marks each affected session \"lost\" and requires re-keying in person". Line 633: the record's `version` byte, 0x01.
- **Correction of draft 1.** Draft 1 argued that a flash dump "could read used keys" from a lost session. That is not so: by lines 569 and 579 no frame is released or delivered before its commit completes, so neither the last completed generation nor an unfinished one holds an entry that was used on air. Keeping the material exposes what a dump of a working device exposes, and no more.
- **What destruction would cost.** It is irreversible in two cases that involve no attacker: a record that is authentic and current but that this firmware build cannot parse (S-02), and a read that returns wrong bytes without reporting an error (the reviewer states the second from general knowledge of raw flash, not from a source in this repository).
- **Behaviour to build until the owner decides** (the reviewer's default; fail closed and reversible): a lost session sends and accepts nothing and contributes no tags (R7-26); its table row stays and is shown as lost; nothing of it is destroyed until DELETE_SESSION (line 688) or a replacing pairing, which destroy everything; a record whose `version` byte is not one this build knows is "unavailable, nothing destroyed", not S-02. Lost is determined again at every boot from what loads; nothing is written to the session's row or records because of it. Do not write `m1-lost-session-keys-destroyed` yet.
- **Question for the owner.** Sometimes a node will find at start-up that it cannot read the stored state of one conversation. The conversation is then unusable and the two people must pair again in person. Should the node at that moment also destroy what is left of that conversation's keys by itself, or keep them until the user deletes the conversation? Destroying is tidier and leaves nothing for someone who later opens the device. Keeping costs nothing in security that we can show, and it means that if the cause was a software fault or one bad read, a corrected build or the next start-up can still open the conversation. Three separate answers are needed: is "lost" final the first time it is seen, or only if it is seen again at the next start-up; is the material destroyed automatically when nothing can be read; and when the record can be read but not understood.
- **Conformance units for the default.** `m1-lost-session-is-inert` (no send, no accept, no tags); `m1-lost-row-stays-listed`; `m1-lost-is-determined-again-at-every-boot`; `m1-lost-material-destroyed-only-by-delete-or-replace`; `m1-unknown-record-version-is-unavailable`.
- **Changes.** None on the wire.
- **Re-review.** NEEDS OWNER; question found fair. Note applied: the default must not write "lost" into the table, or a later good boot never tries again, which would answer the owner's first question for him.

### R7-21 No loadable global record: OWNER DECISION, except the interrupted first format

- **Source.** M1-F5. **Class.** B. **Review verdict.** NEEDS OWNER; accepted.
- **Specification text.** Line 665: "A record is created only when the RNG test has passed (pairing Done or Pending for a session; first boot for the global record)." Line 678: "If none opens, the record is lost (S-01)." Line 687: "The global record is about 2.2 KB for 64 sessions." Line 679: the global record is committed at every boot.
- **What the review showed.** Draft 1 wiped the whole medium whenever the global record did not load. One unloadable copy of that one record would then destroy every session, each of them intact under its own keys. Rebuilding the table from the surviving records is not a safe alternative: it would bring back a session whose deletion was interrupted, against line 688. So the choice is between an automatic wipe and a node that stays unusable until the user acts, and §6.1 has no controller message for that action.
- **Ruled now, and the behaviour to build until the owner decides the rest** (re-review's replacement):

  > If the global record has no loadable generation, every read succeeded, and every record slot of every hot and cold record id reads as erased or as destroyed, every key slot and record slot is destroyed and a new global record is created as at first boot. In every other case with no loadable global record the node sends and accepts nothing, shows the error, destroys nothing and tries again at the next boot (owner's decision pending).

  This completes a first format that a power loss interrupted (the reviewer's E3; its three fault points satisfy the condition). It needs the medium to report "erased" and "destroyed" for a record slot; §8 is provisional.
- **Question for the owner.** The node keeps one small list of all its conversations. If that list cannot be read at start-up while the conversations themselves are still there, the node cannot safely guess the list back. Should it then erase everything and start empty, which means pairing again in person with every contact, or should it stop and wait until the user explicitly tells it to erase? Waiting needs a new command from the phone to the node, or a button gesture, which does not exist yet; until one exists, a node in this state stays unusable until it is erased from a computer. The same question applies when the list can be read but not understood.
- **Proposed wording** (new bullet in §8 after "Boot", for the part ruled now): "If the global record has no loadable generation, every read succeeded, and every record slot of every hot and cold record id reads as erased or as destroyed, every key slot and record slot is destroyed and a new global record is created as at first boot."
- **Conformance units.** `m1-interrupted-format-recovers` (E3, three fault points); `m1-global-s01-with-session-keys-destroys-nothing`; `m1-unreadable-noise-does-not-wipe` (every slot filled with random bytes: nothing is destroyed).
- **Changes.** None on the wire.
- **Re-review.** ADOPT WITH CHANGE, applied: draft 2's condition "the medium holds no valid key slot of any hot record" was unsafe. A boot at low supply voltage whose reads return wrong bytes without an error makes every key slot fail its check value (line 650), so no valid hot key slot is seen and the node would destroy all 64 sessions. A slot that cannot be validated is not evidence that it holds nothing; blank record slots are.

### R7-22 Scope of a boot failure

- **Source.** M1-F11. **Class.** A + B. **Review verdict.** ADOPT WITH CHANGE; applied.
- **Specification text.** Line 1071: "S-04 | §8 | Store commit at boot (boot step 2) fails | Send and accept nothing for that session; show error; retry at next boot | None". Line 679: boot step 2 destroys "every invalid slot".
- **Answer (A).** A failed boot commit of one session's record stops that session only.
- **Rulings (B).** (i) If the boot commit of the global record fails, the node sends and accepts nothing for any session, pairs and deletes nothing, shows the error and retries at the next boot. (ii) A medium read error is not a lost record and not an invalid slot. If it occurs while loading one session's records, that session is unavailable for this boot. If it occurs while scanning the key ring or loading the global record, it cannot be attributed to one record, so the whole node is unavailable for this boot. In both cases nothing is destroyed, boot step 3 included. (iii) A record whose highest valid generation is 2^64 - 1 is lost (S-01); what then happens to its material follows R7-20.
- **Checked.** The reviewer's addition to (ii) is needed: boot step 2 destroys invalid slots, and a slot that could not be read would otherwise be destroyed as invalid.
- **Proposed wording.** S-04 row, action: "Send and accept nothing for that session, or for every session when the record is the global record; show error; retry at next boot". Boot step 1, new sentences: "A read error is not a lost record and not an invalid slot: the record, or the whole node when the key ring or the global record could not be read, is unavailable until the next boot and nothing is destroyed. A record whose highest valid generation is 2^64 - 1 is lost."
- **Conformance units.** `m1-s04-is-per-session` (E6); `m1-global-boot-commit-failure-stops-node`; `m1-read-error-is-not-s01`; `m1-key-ring-read-error-stops-node-destroys-nothing`; `m1-unreadable-slot-is-not-invalid`; `m1-generation-limit-is-s01`.
- **Changes.** Failure row: S-04's action text. Others: no.

### R7-23 Three small store points

- **Source.** M1-F9, M1-F13, M1-F14. **Class.** B. **Review verdict.** ADOPT WITH CHANGE; (b) and (c) corrected.
- **Specification text.** Line 635: a cold record's generation is "a counter that increases by 1 on every write". Line 665: "Every key encrypts exactly one record write". Line 669: slot (r, g+1) goes "in a different erase sector from the slot (r, g)". Line 684: the key ring is "at least two erase sectors". Line 661: a reseeding commit draws fresh bytes.
- **(a) Cold counter.** Unchanged: it is unique per cold key only; required is that it is larger than in the cold record the loaded hot record names. No key and nonce pair repeats (line 662).
- **(b) A failed commit.** Draft 1's ruling sentence ("after the new record is durable") and its proposed wording ("once any write of a commit has begun") disagreed. The wording is the right one and it is necessary: after a failure between steps 1 and 3 a retry at the same generation would write a second record under `wk_(g+1)` with other contents, against line 665, and a retried reseeding commit would write a second, different key for generation g + 1, which R7-19 (iii) then treats as a lost record. Ruling: once any write of a commit has begun, a failure of that commit means the store performs no further operation until the next boot; nothing is transmitted or delivered on the strength of it (M-08, M-09). The stop is store-wide; after the boot, S-04 applies per session (R7-22). For P-15, R sends no flight 4 and fails; if the listing was already durable the session reappears as Pending after the boot, which is the flight-4-lost case of line 432.
- **(c) Sector of the boot commit's slot.** Draft 1's proposed sentence could not be satisfied on a two-sector ring: after a commit stopped after step 1, slot G = g and slot H = g + 1 are in different sectors by line 669, the new slot must avoid H's sector by line 669, and draft 1 also forbade G's sector, leaving none; the boot commit would fail at every boot. Checked and accepted. Ruling: where the ring has a sector holding neither slot, the new slot goes there; otherwise line 669 alone applies.
- **Proposed wording.** Line 635: "a counter that is larger on every write than in the cold record the loaded hot record names". Commit procedure, new last sentence: "A commit is complete only after step 4; once any write of a commit has begun, a failure of that commit means the store is used again only after a boot." Line 679, append: "Where the key ring has an erase sector that holds neither the loaded generation's slot nor slot H, the new slot is written there; otherwise step 1's rule alone applies."
- **Conformance units.** `m1-cold-counter-unique-per-cold-key` (E11); `m1-failed-commit-stops-store-until-boot` (E9; failure injected at each step); `m1-no-second-write-under-one-generation-key`; `m1-boot-slot-prefers-third-sector` (E12); `m1-boot-commit-succeeds-on-two-sector-ring-after-interrupted-commit`.
- **Changes.** None on the wire.

### R7-34 (MR-6) Replacing a session when 64 are held: OWNER DECISION

- **Source.** Review, MR-6; needed by R7-19. **Class.** C for the default (it changes the replace guard of line 366). New.
- **Specification text.** Line 366: "if this device already holds a session with the peer's fingerprint, PEER_OK must carry verdict 0x02 (accept and replace); if it holds none, it must hold fewer than 64 sessions". Line 436: the new session "replaces the old session only ... when the new pairing reaches Done on that device (I) or the new session is promoted to Paired (R); the old session is then erased". Lines 623 to 624: the table has 64 rows, s = 0 to 63.
- **The gap, checked.** With 64 sessions held, line 366 lets a replacement proceed, line 436 keeps the old session until the new one is confirmed, and no index is free for the new one. R7-19 forbids creating at a listed index.
- **Options.** (1) Refuse: with 64 rows listed a replacing pairing fails as P-12, and the user deletes a session first. (2) Reserve one further record index, used only by a replacement in progress; this changes the store layout (§8, provisional) and the size bounds of line 687.
- **Behaviour to build until the owner decides:** option 1. It fails closed and changes no layout. The refusal happens at PEER_OK in WaitPeer, before flight 2 or 3 is sent, on whichever device holds 64 rows. It is reported as a pairing failure without new wording until revision 7.
- **Question for the owner.** A node can hold 64 conversations. When it is full and the user pairs again with someone already in the list, the old conversation must stay until the new one is confirmed, and there is no room for both. Should the node refuse and ask the user to delete a conversation first, or should it keep one spare place reserved for this case? Refusing is simpler and is what will be built for now. If the user deletes the old conversation to make room and the new pairing then fails, he has neither; the spare place avoids that.
- **Conformance units for the default.** `m6-replace-at-contact-limit-fails-p12`; `m6-replacement-uses-a-free-index`.
- **Changes (default).** State-table rows: the replace guard itself (line 366; the WaitPeer rows at lines 379 and 407). Failure row: P-12's condition (line 1064). Frame byte, label: no.
- **Re-review.** NEEDS OWNER; the default is sound and buildable. Notes applied: the default is not class B, the "Changes" field now names the replace guard, and the place of the refusal is stated.

### Conformance units of part 1

- `m1-create-only-at-unlisted-index`
- `m1-create-destroys-stale-slots-first`
- `m1-new-session-ratchet-rooted-on-fresh-key`
- `m1-identical-duplicate-slot-is-one`
- `m1-conflicting-keys-same-generation-is-s01`
- `m1-lost-session-is-inert`
- `m1-lost-row-stays-listed`
- `m1-lost-is-determined-again-at-every-boot`
- `m1-lost-material-destroyed-only-by-delete-or-replace`
- `m1-unknown-record-version-is-unavailable`
- `m1-interrupted-format-recovers`
- `m1-global-s01-with-session-keys-destroys-nothing`
- `m1-unreadable-noise-does-not-wipe`
- `m1-s04-is-per-session`
- `m1-global-boot-commit-failure-stops-node`
- `m1-read-error-is-not-s01`
- `m1-key-ring-read-error-stops-node-destroys-nothing`
- `m1-unreadable-slot-is-not-invalid`
- `m1-generation-limit-is-s01`
- `m1-cold-counter-unique-per-cold-key`
- `m1-failed-commit-stops-store-until-boot`
- `m1-no-second-write-under-one-generation-key`
- `m1-boot-slot-prefers-third-sector`
- `m1-boot-commit-succeeds-on-two-sector-ring-after-interrupted-commit`
- `m6-replace-at-contact-limit-fails-p12`
- `m6-replacement-uses-a-free-index`

Named above and not to be written: `m1-lost-session-keys-destroyed`.

## Part 2. The message chain (§7.1 to §7.5)

**Stored state this part implies.** RAM only: two saturating 32-bit diagnostic counters per session, M-04 and M-06, zero at boot, never a cause of a commit (R7-10). No block key, entry or tag for a block index of 2^19 or more (R7-36). The skipped-key store is unchanged until the owner answers R7-09.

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
- **Draft 2: owner decision.** The review agrees with option 1 and adds that it is the only option whose result does not depend on the order in which a batch of entries is inserted (a RESYNC jump skips up to 64 entries at once, line 605). **Behaviour to build until the owner decides:** option 2, as the code and the protected test have it; both options are safe for R3, R5 and R9. Do not write `m2-eviction-newcomer-oldest-is-not-kept` yet.
- **Question for the owner.** When the store of late-arrival keys is full and one more arrives, the specification says the oldest key is thrown away. If the arriving key is itself the oldest, the specification's words and its stated reason say the arriving key is the one not kept. The code instead keeps the arriving key and throws away a newer one, and an existing test, which is protected from change, checks exactly that. Neither behaviour is unsafe. May the protected test `skipped_evicts_lowest_counter_of_oldest_epoch` in `crates/cairn-core/tests/epoch0.rs` be replaced so that the code can follow the specification?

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

### R7-36 (MR-8) The look-ahead and the window at the top of a chain

- **Source.** Review, MR-8. **Class.** B. New.
- **Specification text.** Line 560: block index `j < 2^19`. Line 585: the receiver holds block b + 1 and `BK_(b+2)`. Line 604: tags "for j from w to b + 256". Line 1032: a RESYNC "at or beyond 2^19" is M-07.
- **Ruling.** No block key, entry or resync tag is derived or held for a block index of 2^19 or more. The look-ahead holds block b + 1 and `BK_(b+2)` only where those indices are at most 2^19 - 1; a sender entering block 2^19 - 1 derives no next block key; the resync window runs from w to the smaller of b + 256 and 2^19 - 1 (G12).
- **Proposed wording.** Line 585, append: "Nothing is derived for a block index of 2^19 or more." Line 604: "for j from w to the smaller of b + 256 and 2^19 - 1".
- **Conformance units.** `m2-lookahead-stops-at-last-block`; `m3-window-stops-at-last-block`; `m2-no-block-key-past-last-block`.
- **Changes.** None.

### Conformance units of part 2

- `m2-skipped-cap-and-eviction-order`
- `m2-m04-counts-per-candidate-contact`
- `m2-m06-counts`
- `m2-counts-cause-no-store-write`
- `m2-counts-saturate`
- `m4-body-limit-is-uniform`
- `m4-long-body-refused-without-state-change`
- `m2-receiver-accepts-data-body-to-frame-limit`
- `m2-four-candidates-then-reject-keeps-entries`
- `m2-candidate-order`
- `m2-lookahead-stops-at-last-block`
- `m3-window-stops-at-last-block`
- `m2-no-block-key-past-last-block`

Named above and not to be written: `m2-eviction-newcomer-oldest-is-not-kept`.

## Part 3. Resync (§7.6)

**Stored state this part implies.** The tables of G1 below are the complete stored state of resync: per sending chain a, F, m, A and the `RSK`; per receive chain its role, and for live chains the `RSK`, r and k. RAM only: boot RESYNC due, heard, the rule (g) latch, the reply limiter with its reference reading (R7-24), the window tags. The core stores no queue of user messages (R7-37).

The rulings of this part are one rule set, G1 to G14. The rules are given first, then the invariants, the argument that no pair of states is dead, the walked executions, and then each ruling with its final wording for the specification and its units.

### Specification text the group rests on

- Line 595: `resync_entry(j) = Expand(RSK_d,c, "cairn/v1/resync/msg" || u32(j), 48)`.
- Line 600: "At the start of a block (i = 0) it uses that block without skipping. Each resync entry is therefore used for at most one plaintext. A byte-identical retransmission of the last RESYNC frame sent is the same ciphertext, not a second use."
- Line 601: "`ack_epoch` is the newest classical epoch in which this party has accepted a frame from the peer, and `ack_block` is its current b in that chain (§7.5). In a reply under rule (f), they name instead the epoch in the flagged RESYNC's `epoch` field and this party's b in that chain." "Call the `ack_block` of the last RESYNC a party sent its **last report** L."
- Line 602: rules (a) to (g); rule (a): "After every boot, once per live sending chain, at the leased block, before any other frame."; rule (c): "When b in the newest receive chain for the peer has advanced 64 or more blocks beyond L."; rule (g): "On accepting a RESYNC from the peer whose `ack_epoch` is this party's current sending epoch and whose `ack_block` A satisfies j >= A + 2, where j is this party's current sending block: send a RESYNC at the next block start, at most once per block."
- Line 603: "A sender MUST NOT enter a block j >= A + 240 for a user frame, chunk or ACK; a sender that would need to is **capped**." "A = 0 when an epoch begins." "every RESYNC sent while capped carries `flags` = 0x01, whatever rule sent it". "Fresh RESYNC frames of a capped sender (rules (c), (e) and (f)) may use blocks up to j = A + 255 and no further."
- Line 604: "For each live receive chain the receiver holds the tags of `resync_entry(j)` for j from w to b + 256, where w is one more than the larger of b and the last RESYNC block it accepted in that chain; it also keeps the entry of the last RESYNC it accepted from the peer in that chain, as part of the hot record". "the kept entry is dropped as soon as a DATA, DATA_RK, CHUNK or ACK frame from the peer is accepted in that chain, because a capped peer sends none of these".
- Line 605: "If `j' > b + 1`, set `b := j'` ... Otherwise change no position." "raise A to `ack_block` if `ack_epoch` equals the receiver's current sending epoch and `ack_block` is larger". "A retransmission of the kept entry opens again and changes nothing except through rule (f)."
- Line 606: "with a fresh RESYNC if its b for that chain is now larger than its last report L, and otherwise with a byte-identical retransmission of its last RESYNC."
- Line 585: the receiver "holds the unused entries of its current block b ... and of block b+1, and `BK_(b+2)`."
- Line 589: "On boot, a sender resumes at block `send_lease` of each sending chain".
- Line 560: block index `j < 2^19`. Line 687: a sending chain's stored "last RESYNC frame (38 bytes)".

### G1. Stored state (R7-06, and the reviewer's note on M3-F7)

Per sending chain. All stored fields are in the hot record (line 687) and are written in the commit that precedes the release of the frame concerned (line 569).

| Field | Meaning | Written | Erased |
|---|---|---|---|
| epoch, block key and unused entries, position (p, i), `send_lease` | §7.2, §7.3, §7.5 | as today | in the commit that replaces the chain |
| `RSK` | resync key of this chain's epoch | when the chain is computed | in the commit that replaces the chain |
| a, the announced block | block of the last RESYNC sealed in this chain, or none | in the commit that seals a RESYNC, with `send_lease = a + 1` and F | with the chain |
| F, the last RESYNC frame | the 38 bytes as sent; its fields F.block = a, F.ack = (`ack_epoch`, `ack_block`), F.flags | same commit | with the chain |
| m | 1 if a DATA, DATA_RK, CHUNK or ACK frame was sealed in this chain after F, else 0 | 0 in the commit that seals a RESYNC; 1 in the commit that seals a message frame | with the chain |
| A | largest acknowledged block for this chain (line 603) | 0 when the chain is computed; raised in the commit of the accepted RESYNC that raises it | with the chain |

Not stored (RAM, rebuilt at boot): whether a boot RESYNC is due for the chain (set at boot if the chain's stored state shows a sealed frame: `send_lease` > 0 or a is set); "heard", for rule (b) (false at boot and at each block entry, true when a frame other than a reopened kept RESYNC is accepted); the block for which rule (g) has already acted; the reply limiter (line 606, Decision r4).

Derived, never stored: **capped** (G2); **F is current** (F is stored and m = 0); **capped announcement** (F is current and F.flags = 0x01); **the report** (the acknowledgement fields a RESYNC sealed now would carry: E, the newest epoch in which a frame from the peer has been accepted, and b in that chain); **news** (no F is stored for the chain, or the report differs from F.ack); L (F.`ack_block` if F is stored and F.`ack_epoch` = E, otherwise 0); rule (d) is due while the chain of epoch 0 on I has sealed nothing.

A proposer's proposed sending chain holds its keys, position (0, 0), `send_lease` 0, A = 0 and nothing else until it becomes the current chain.

Per receive chain.

| Field | Meaning | Written | Erased |
|---|---|---|---|
| b, unused entries of block b, `BK_(b+1)` | §7.5 | as today | when the chain is erased (R7-07) |
| role | retained, current or ahead | in the commit that changes it (R7-07 items 2 and 3) | when the chain is erased |
| `RSK` (live chains only) | resync key of this chain's epoch | when the chain is computed | in the commit in which the chain becomes retained, or is erased |
| r | highest block of a resync entry of this chain that has opened a frame, accepted or dropped (R7-08), or none | in the commit of that frame | with `RSK` |
| k, the kept block | block of the last RESYNC accepted in this chain, or none. Storing the block number is storing the kept entry: line 604 derives key and nonce from the `RSK` on a match | in the commit of an accepted fresh RESYNC; cleared by G12 | with `RSK` |
| count of frames accepted in the current epoch | R7-07 | each accepted frame | when the chain stops being current |

Not stored: the window's tags (line 604: "Tags are kept in RAM"), rebuilt at load and whenever b or r changes.

### G2. Capped (R7-02)

A sender is **capped** when its next message entry is the first entry of a block n with n >= A + 240. A sender in the middle of a block is not capped. This is evaluated from stored state, also directly after a boot (after a boot the next message entry is (`send_lease`, 0), line 589).

This is line 603's definition made exact; I checked the reviewer's wording against it and agree.

### G3. Sealing a RESYNC (R7-01)

Sealing a RESYNC for block j commits, in one commit and before the frame is handed to the carrier: `send_lease = j + 1`, a = j, F = the sealed frame, m = 0. A sender never seals a RESYNC for a block that is not larger than a; a rule that would require it seals nothing and changes no state. No RESYNC is sealed for block 0 (line 600) or for a block of 2^19 or more (line 560); when the next block would be 2^19, the chain is at its limit (R7-33).

### G4. The flag (R7-02)

A RESYNC that announces block j carries `flags` = 0x01 if and only if j >= A + 240 at the time it is sealed. (After sealing it the sender is capped by G2, so this is line 603's "every RESYNC sent while capped", stated so that it can be tested from stored values.)

### G5. Which block a fresh RESYNC uses (R7-01)

- Mid-block p (i > 0): block p + 1; the rest of p is skipped (line 600).
- At the start of a block that has not been announced, including block `send_lease` after a boot: that block.
- At position (a, 0) with F current (the block was announced and nothing has been sealed in it): block a + 1; the 32 entries of block a are skipped.
- At (0, 0): block 1.
- When one accepted frame, or one boot, calls for a RESYNC under more than one rule, one fresh RESYNC is sealed and satisfies them all (R7-02).

### G6. A sender that is not capped (R7-01, R7-03, R7-31)

Rules (a) to (g) of line 602 call for a fresh RESYNC as written, with these additions.

1. A RESYNC that announced block j satisfies rules (a), (b) and (d) for block j. Rule (b) is not evaluated at block 0 of a chain.
2. Rule (g), and its extension G11, act "at the next block start": if the chain stands at (a, 0) with F current, F is retransmitted byte-identically, once for each fresh RESYNC of the peer that satisfies rule (g), and nothing is sealed; otherwise a fresh RESYNC is sealed at the start of the next block the sender enters, which costs no block.
3. A reply under rule (f) is governed by G9.

### G7. A sender that is capped (R7-02)

1. If no capped announcement exists, one fresh RESYNC is sealed (rule (e)). By the invariant I5 below its block is at most A + 240, so a block is always available.
2. Otherwise a fresh RESYNC is sealed only for rule (c) or rule (f), only when there is news, and only if its block (G5) is at most A + 255.
3. In every other case nothing is sealed. The sender retransmits F byte-identically at the carrier's pacing until it is no longer capped (line 603). Rules (b), (d) and (g) are satisfied by that retransmission. Rule (a) is deferred (G8).

### G8. Boot (R7-02, R7-05)

Rule (a) applies to the current sending chain if a frame was sealed in it before the boot, and to no other chain. If that chain is replaced before its boot RESYNC is sealed, none is due. If the sender is not capped, the boot RESYNC is sealed at block `send_lease` before any other frame; it is sealed when the session is loaded, whether or not a frame is waiting. If the sender is capped, the boot RESYNC stays due: it is discharged by the next fresh RESYNC the sender seals for any reason (which is at block `send_lease`), and if none has been sealed by the time the sender is no longer capped, it is sealed then, before any message frame.

### G9. The reply under rule (f) (R7-03)

On accepting a RESYNC with `flags` = 0x01 (fresh, or a reopened kept one subject to the limiter of line 606 and R7-24), the party replies once per accepted frame. The reply is F, byte-identical, only if all of these hold: F is current; F.ack equals the report; F.flags equals the party's present state (0x01 if capped, else 0x00). Otherwise the reply is a fresh RESYNC, unless the party is capped and G7 item 2 forbids one (no news, or no block up to A + 255), in which case the reply is F.

### G10. Rule (c) (R7-30)

In rule (c), "the newest receive chain" is the chain the report names: the newest epoch in which a frame from the peer has been accepted. Rule (c) fires when b in that chain is at least L + 64, with L as defined in G1.

### G11. Rule (g) for a peer that has not heard the current epoch (R7-31)

On accepting a fresh RESYNC whose `ack_epoch` is lower than this party's current sending epoch, while this party's sending block is 2 or more, rule (g) applies as if `ack_block` were 0.

### G12. The receiver's window and the kept block (R7-05, R7-08, R7-29, R7-36)

For each live receive chain (current or ahead, R7-07; never a retained chain) the receiver holds the tags of `resync_entry(j)` for j from w to the smaller of b + 256 and 2^19 - 1, where w is one more than the larger of b and r. It also recognises `resync_entry(k)` while k is set. k is cleared in the commit that accepts a DATA, DATA_RK, CHUNK or ACK frame from an entry of block k or a later block of that chain, and not by a frame from an earlier block.

### G13. On receipt of a fresh RESYNC (R7-06, R7-08)

In this order, in one commit, before any reply is sealed: the checks of R7-08 (plaintext epoch and block equal the opening entry's; else M-07); the §9.2 effect of a frame under that epoch (which may replace the sending chain); the position change of line 605; r and k; the A test of line 605 against the sending epoch as it now is; "heard"; then the rules that the frame triggers (c, f, g and G11). A reopened kept RESYNC changes nothing and triggers only rule (f).

### G14. Epoch change (R7-05, R7-06)

A RESYNC is sealed under `resync_entry(j)` of the `RSK` of the epoch it names, which is the sender's current sending chain (lines 530, 595); a proposer therefore seals under epoch c until it switches (line 727). When the sending chain is replaced, every field of the old chain in G1 is erased in that commit and the new chain starts with A = 0, no a, no F. When a receive chain becomes retained, its `RSK`, r and k are erased in that commit and a RESYNC of that epoch finds no tag.

### Invariants

- **I1.** A is never larger than the peer's b for this chain. (A is a value of that b, reported in an authentic RESYNC whose `ack_epoch` is this chain's epoch, and b never decreases.)
- **I2.** Every RESYNC a sender seals is at a block of at most A + 255, hence at most the peer's b + 255, inside the window of G12. (Not capped: the next block is at most A + 240. Capped: G7.) This is claim (1) of line 607 without exception.
- **I3.** In each sending chain the announced block strictly increases and `send_lease` is larger than it at every commit; so no `resync_entry` seals two plaintexts, across power loss too (G3). F is the only RESYNC ever sent twice, and it is sent byte-identically.
- **I4.** The reports of one party never decrease: E never decreases and, for a fixed E, b never decreases. (With R7-05 a flagged RESYNC is only ever accepted in the current chain or in an ahead chain, which then becomes current; so the epoch line 601 names for a rule (f) reply is E.)
- **I5.** The first RESYNC a sender seals in a capped period is at a block of at most A + 240. (A sender that is not capped has every entered block below A + 240, so its next block is at most A + 240; this holds for the three ways of becoming capped: filling block A + 239, a fresh RESYNC that moves there, and a boot whose lease is A + 240. A never decreases.)
- **I6.** Every later RESYNC of a capped period was sealed under rule (c) or rule (f) with news (G7 item 2). Its report therefore differs from that of the RESYNC sealed before it in that chain, and by I4 it is larger than the report of every RESYNC its sender sealed earlier, in any chain. Its `ack_block` is at least 64: under rule (c) b is at least L + 64; under rule (f) the party has just opened a flagged RESYNC of the peer, whose block is at least 240 (G4), so b is at least 239.
- **I7.** While a sender is capped and F is a capped announcement, the peer can open F at any time: either for the first time (its block is larger than the peer's b and r, because every message frame and every earlier RESYNC of the chain is at a lower block, and it is within b + 256 by I2), or again through k, which G12 keeps because the sender seals no message frame at or after block F.block while capped.

### Why no pair of states is dead (R7-02)

Statement. Take two honest parties X and Y in any reachable state of an unhalted session, at least one of them capped. Suppose that from some moment every frame either party transmits is delivered. Then after finitely many frames neither is capped. What an attacker without keys did before that moment (delay, reorder, replay, drop) does not matter, because the argument uses only the state it left behind.

Notation. F_X, F_Y are the stored last RESYNCs, at blocks a_X, a_Y. "Y is exhausted" means Y is capped and its next fresh block would exceed A_Y + 255.

Step 1. A capped party's F is a capped announcement (G7 item 1 seals one, and a block is available by I5) and it is retransmitted; by I7 the other party opens it. Say Y opens F_X. Then Y's b for X's chain is at least a_X - 1 (line 605).

Step 2. After opening F_X, Y is in exactly one of three positions. (a) F_Y already reports that b: Y retransmits F_Y (G9; a capped Y has a capped announcement, so F_Y is current). (b) Y may seal a fresh RESYNC: it is not capped (the block is at most A_Y + 240), or it is capped, has news and has a block up to A_Y + 255 (G7 item 2). (c) Y is capped, has news and has no block: Y is exhausted with news. In (a) and (b) X receives a report of at least a_X - 1; X's A becomes at least a_X - 1; X's next message block is at most a_X + 1 (a_X, or a_X + 1 after a boot), which is below a_X - 1 + 240: X is released. A released X answers Y's flagged frame with a fresh RESYNC (F_X is flagged and X is no longer capped, G9) that reports at least a_Y - 1, which releases a capped Y the same way. The same holds with X and Y exchanged. So if neither side is ever released, both are exhausted with news; and if only one is, the other reports to it, it is released, and its reply releases the other.

Step 3. Both exhausted with news is not reachable. Exhausted means a = A + 255. F was sealed at a block of at most (A at that time) + 255 and A never decreases, so A has not changed since F was sealed; and F is not the first RESYNC of its capped period (I5: that one is at most at A + 240), so I6 applies to it. One of F_X, F_Y was sealed first; say F_X.

- Case 1: F_Y reports X's sending epoch. X has opened F_Y, so A_X is at least F_Y's `ack_block` (line 605), which is at least 64 (I6). A_X has not changed since F_X was sealed, which was before F_Y existed. So before F_Y was sealed X had opened another RESYNC of Y, sealed earlier than F_Y, whose report was at least F_Y's. That contradicts I6 for F_Y.
- Case 2: F_Y reports an epoch older than X's sending epoch: when Y sealed F_Y it had accepted nothing in X's current chain. Then X's current chain is the newer one, and X entered it by accepting a frame of Y's current chain (a sending epoch changes only by accepting a proposal or by hearing the peer in the proposed epoch, lines 737, 749, 750), so F_X reports Y's sending epoch. Y has opened F_X, so A_Y is at least F_X's `ack_block`, at least 64. Y opened F_X after sealing F_Y (otherwise F_Y would report X's current epoch). A_Y has not changed since F_Y was sealed. So before then Y had opened another RESYNC of X, sealed earlier than F_X, whose report was at least F_X's. That contradicts I6 for F_X.

Step 4. Replies to a reopened kept RESYNC are rate limited (line 606), not suppressed; the longest wait is one hour. A fresh frame is answered at once.

What this is and is not. It is a hand argument from the rules above. The re-review re-derived it by hand and ran a scratch model of G1 to G14 (two parties, one epoch, scaled constants, random walks, five mutated controls of which three fail); that model is not in the repository and is evidence, not proof. Draft 2 said the argument holds for any cap as long as the headroom is at least two blocks, and proposed a check with the cap at 3 blocks. That value is wrong: with a cap of 3 and a rule (c) distance of 2 the rule set itself exchanges fresh RESYNCs without end, because every RESYNC moves b by at least the rule (c) distance. The check must keep the cap at 4 or more and the rule (c) distance at 3 or more and below the cap. The required unit `m3-cap-liveness-exhaustive-small` is specified in full after R7-02 below; until it passes against the implementation, the ruling rests on the argument and on the reviewer's model.

Is the reviewer's replacement sufficient? Against its own counter-execution and every execution I tried, yes: its condition "a fresh RESYNC while capped only when the acknowledgement fields differ" gives the first half of I6, and steps 1 to 3 go through, with one corner I could not close for its wording: it lets any rule seal with news, so a report of block 0 in a newly heard epoch is possible and the bound of 64 that both cases of step 3 use is lost. G7's closed list removes that corner. It also has two weaknesses in what it costs, which is the other reason G7 and G8 differ from it.

1. It says rule (a) after a boot "is satisfied by retransmitting the stored last RESYNC". The reviewer checked this with the peer's b at 240. With b at 239 it loses frames. Execution: Y has accepted frames of X's block 239, so Y's b is 239. X fills block 239, is capped and seals RESYNC(240); Y opens it, and by line 605 no position changes (240 is b + 1). X reboots; its lease is 241. Y's reply reports 239; X's A becomes 239 and X is released. X's first message is entry (241, 0); Y's look-ahead is blocks 239 and 240 (line 585); the frame finds no tag, and so do the next ones until some later RESYNC lands. The frozen rule (a) prevents this by a fresh RESYNC at the leased block. G8 therefore defers the boot RESYNC instead of cancelling it: in the execution X seals RESYNC(241) on release, Y moves to 241 (241 > b + 1), and entry (241, 0) is recognised.
2. It lets any rule seal a fresh RESYNC while capped when there is news. On a one-way link the peer's rule (b) RESYNCs arrive at every block start, each makes rule (g) fire, and each finds the report changed, so the capped sender spends its whole headroom in 15 of the peer's blocks on frames that cannot arrive. That is not unsafe (the argument still holds) but it leaves the sender with nothing fresh to say when the link returns. G7 keeps the frozen list of line 603, "(rules (c), (e) and (f))", as a closed list. Draft 1 opened that list; that was the error.

### Executions walked under G1 to G14

Each starts from A = 0 on both sides, one epoch, positions early in the chain, unless said otherwise. "Lost" means not delivered.

**W1. Long partition, then heal.**

1. The link is cut. X sends; hearing nothing, it seals a rule (b) RESYNC at the start of each block that follows a silent block, each at an unannounced block start, so each uses its own block (G5); a and `send_lease` rise with it. Y the same. All lost.
2. X fills block 239. Its next entry is (240, 0) and 240 >= A + 240: capped. No capped announcement exists (F is the unflagged RESYNC(239) and m = 1), so X seals RESYNC(240) with the flag (G7 item 1, G4), queues messages and retransmits it. Y the same. Lost.
3. The link returns. Y opens F_X at block 240 (I7): Y's b becomes 240 and the old blocks' unused entries become skipped keys; r = k = 240; A_Y stays 0 (the frame reports 0). Rule (f): Y is capped and has news (report 240, F_Y reports 0), and block 241 is at most 255, so Y seals RESYNC(241), flagged, reporting 240.
4. X opens Y's RESYNC(240) and RESYNC(241), in either order. If it opens RESYNC(241) first its b is 241; if it opens RESYNC(240) first, 241 is then b + 1 and b stays 240 (a test must not assert b = 241 for both orders). In both orders A_X is 240 after RESYNC(241). X's next entry (240, 0) is below 480: not capped. Rule (f): X has news, so it seals RESYNC(241), unflagged (241 < 480), reporting its b (241 or 240), and then sends the messages held for it from (241, 0).
5. Y opens X's RESYNC(241): 241 is b + 1, no position change; A_Y becomes X's report (241 or 240); Y is released and sends from (241, 0), the block its last RESYNC announced. Each side's messages are in the other's look-ahead.
6. If Y's reply of step 3 is lost: X retransmits RESYNC(240); Y reopens it through k (no message frame of X at block 240 or later exists, G12); after the limiter Y replies with F_Y = RESYNC(241), which is current, reports the same and has the right flag (G9). X opens it for the first time.

R5: every RESYNC is at a block larger than the last announced one; the only frame sent twice is byte-identical. No dead session: step 5.

**W2. One-way link (X's frames are lost, Y's arrive).**

1. Y hears nothing and seals a rule (b) RESYNC at each of its block starts, each reporting 0. X opens them. While X is not capped, each fires rule (g) at X (its block is 2 or more, the report is 0): X seals one RESYNC at its next block start, no block wasted. Lost.
2. X is capped at block 240 and seals RESYNC(240), flagged. Lost. From now on Y's RESYNCs fire rule (g) at X, which G7 item 3 answers with the retransmission: no headroom is spent. Rule (c) fires when X's b has moved 64 blocks beyond its last report: X seals RESYNC(241), later 242, 243, each with news. Lost.
3. Y reaches block 240 with A = 0, is capped and seals its flagged RESYNC(240). X opens it; rule (f); X has news and seals one more fresh RESYNC. X has used one headroom block for rule (e), at most one per 64 of Y's blocks for rule (c), and one for this reply: at most six of sixteen.
4. Both retransmit. Nothing more is sealed by either side, however long this lasts and however often either reboots (W3). Y's 7,680 frames up to its cap were delivered (line 607 claim 2).
5. X's direction returns: Y opens F_X, whose report is at least 239; A_Y becomes at least 239 and Y is released. Y's reply (X's frame was flagged) is fresh and reports X's block; X is released.

R5: as W1. No dead session: step 5.

**W3. Repeated reboots.**

One side, not capped, link down: each boot seals a fresh boot RESYNC at block `send_lease` and the lease moves up by one (G3, G8). After enough boots the lease is A + 240. At that boot the sender is capped; no capped announcement exists (F is unflagged), so it seals the flagged RESYNC at A + 240 (G7 item 1), which also discharges rule (a). At every later boot the lease is A + 241, the sender is capped, F is a capped announcement and nothing is new: nothing is sealed, F is retransmitted, the boot RESYNC stays due. A thousand further boots leave the stored state unchanged, with fifteen headroom blocks unused.

Both sides the same. This is the reviewer's counter-execution: after any number of boots on both sides each holds a flagged F at block 240, lease 241, headroom 241 to 255 free. On contact, Y opens F_X, has news and seals RESYNC(241) reporting 240 (the leased block, which discharges its boot RESYNC). X's A becomes 240; X is not capped (241 < 480); its boot RESYNC is still due and its reply under rule (f) is that fresh RESYNC, at 241, unflagged, reporting 241; Y is released. Step 8 of the counter-execution ("every frame either side can emit carries `ack_block` 0") does not occur.

A reboot between the commit that seals a RESYNC and its transmission: the next boot resumes at a + 1; the sealed frame is in F and may be sent later; nothing is sealed twice.

R5: a boot never seals at or below a. No dead session: as above, and "Why no pair of states is dead".

**W4. A ratchet step during a partition; the two sides in different epochs.**

1. I proposes epoch c + 1 in a DATA_RK under c; R accepts it (line 737) and now sends under c + 1 (block 0, A = 0, no F). R's old sending chain state is erased (G14). The link is cut.
2. I keeps sending under c (line 727), is capped at A_I + 240 in chain c and seals its flagged RESYNC under `RSK_i2r,c`. R sends under c + 1 to block 239, is capped at 240 (A = 0) and seals its flagged RESYNC(240) under `RSK_r2i,c+1`. Each reboots some times: nothing more is sealed (W3).
3. The link returns. R opens F_I: R's receive chain c is still its current chain (it has accepted nothing under c + 1) and has a window. R's b in chain c moves. A_R is not raised: F_I reports epoch c, R's sending epoch is c + 1. Rule (f): R has news and seals RESYNC(241) in chain c + 1, flagged, reporting (c, R's b).
4. I opens R's RESYNC(240) or (241) through the window of its ahead chain c + 1 (blocks 1 to 256). That is a frame under c + 1 (line 749): I's sending chain becomes c + 1, at block 0, A = 0, not capped; the state of its chain c is erased. The A test is made after the switch (G13) and fails (the frame reports epoch c); nothing is lost by that. Rule (f): I has no F in the new chain, so it seals a fresh RESYNC at block 1 (never block 0) under `RSK_i2r,c+1`, unflagged, reporting (c + 1, I's b, at least 239). I's queued messages follow under c + 1.
5. R opens it through the window of its ahead chain c + 1 for I; the chain becomes R's current one and chain c is retained (its `RSK`, r and k are erased). A_R becomes at least 239; R is released.
6. If the link stays cut only for R's frames: I, hearing nothing it can open, seals rule (b) RESYNCs under c reporting epoch c. R opens them; by G11 each fires rule (g) at R once R's block is 2 or more, and R seals a RESYNC under c + 1 at its next block start. As soon as one of those reaches I, I switches as in step 4. Without G11, R would get no signal until its cap.

R5: I's RESYNCs under c and under c + 1 use different keys; R sealed nothing under an old key after the switch. No dead session: step 5.

**W5. An attacker without keys: delay, reorder, replay, drop.**

- Delay one frame and drop one reply (the reviewer's MR-1). X is capped and retransmits RESYNC(240). Y opens it; its reply is dropped. A DATA frame X sent long before arrives and opens under a skipped key of block 7. By G12 the kept block 240 stays, because block 7 is below 240. X's next retransmission reopens it; Y replies; X is released.
- Drop the first reply, then let the replier's own traffic through (the reviewer's execution under R7-03). Y's reply RESYNC_Y(1) is dropped; Y's user sends entry (1, 0), which X accepts, moving X's window past block 1. X retransmits its flagged frame; Y reopens it; F_Y is not current (m = 1), so by G9 the reply is fresh, at block 2; X opens it and is released.
- Replay the kept flagged RESYNC for hours. Each reopening is answered at the limiter's rate. A capped replier answers with F (no news): no headroom is spent. A replier that is not capped answers with F if nothing was sealed since, otherwise with a fresh RESYNC: at most one block per limiter grant.
- Replay any other RESYNC or message frame: no tag (the entry is consumed; r has passed it).
- Deliver old authentic RESYNCs in a chosen order to make a capped party spend headroom. Each fresh RESYNC it seals needs news, each piece of news needs a frame of the peer that advanced b, and the argument above covers every resulting pair of states.
- Reorder two RESYNCs: the later one is accepted first; the earlier one then finds no tag. Nothing depends on it.

R5: nothing an attacker without keys does makes a sender seal; it can only cause replies, each of which is F or a fresh RESYNC at a new block. No dead session: each case above ends released once delivery resumes.

### R7-01 One RESYNC plaintext per block

- **Source.** M3-F5, M2-X1, M3-F4. **Class.** C. **Review verdict.** ADOPT WITH CHANGE; all four changes checked and applied.
- **Checked.** (1) Receiver note: with the receiver's b at j - 1, RESYNC(j) changes no position (j is b + 1), and RESYNC(j + 1) then satisfies `j' > b + 1` and moves b to j + 1. Draft 1 said "no position changes"; that was wrong in this case. The conclusion stands, since the sender skipped block j. (2) Last block: line 560 gives `j < 2^19` and line 1032 drops a RESYNC at or beyond 2^19, so a fresh RESYNC at an announced block 2^19 - 1 has nowhere to go; it seals nothing (G3, R7-33). (3) F is in the same commit as the lease and the announced block (G3). (4) "refuses" is replaced by "seals nothing and changes no state".
- **Ruling.** G3, G5, G6 item 1.
- **Proposed wording** (replace the three sentences of line 600 quoted above):

  > A block is **announced** once a RESYNC for it has been sealed. Sealing a RESYNC for block j commits, in one commit and before the frame is handed to the carrier, `send_lease = j + 1`, the announced block j and the sealed frame as the chain's last RESYNC. At the start of a block (i = 0) that has not been announced, the sender uses that block without skipping. At the start of a block that has been announced and in which nothing has been sealed, a fresh RESYNC moves to block j + 1 exactly as in the mid-block case, and the 32 entries of the announced block are skipped. If that block would be 2^19 or more, no fresh RESYNC is sealed and the chain is at its counter limit (§9.2 LIMIT). A sender never seals a RESYNC for a block that is not larger than the chain's last announced block; a rule that would require it seals nothing and changes no state. Each resync entry is therefore used for at most one plaintext. A byte-identical retransmission of the last RESYNC frame sent is the same ciphertext, not a second use.

  Add to "When to send" (line 602): "A RESYNC that announced block j satisfies rules (a), (b) and (d) for block j. Rule (b) is not evaluated at block 0 of a chain. Where rule (g) acts while the chain stands at an announced block in which nothing has been sealed, the last RESYNC is retransmitted, once for each fresh RESYNC of the peer that satisfies rule (g), and nothing is sealed. The boot RESYNC of a sender that is not capped is sealed when the session is loaded, whether or not a frame is waiting."
- **Difference from draft 1 beyond the review.** Draft 1 let an announced block also "satisfy" rule (g). G6 item 2 retransmits F once instead: the peer has just reported that it is behind, F is the frame it is missing, and a retransmission costs no block.
- **Cost if wrong, reversal.** As draft 1: up to 32 unused entries per extra RESYNC; reverse by deleting the added sentences, which restores the R5 violation.
- **Conformance units.** `m3-resync-entry-single-use` (property, with reboots); `m3-fresh-resync-at-announced-block-moves-on` (f03, e14); `m3-resync-seal-commits-lease-announced-and-frame` (c1, f19); `m3-identical-retransmission-is-same-bytes`; `m3-rule-b-not-at-block-zero`; `m3-receiver-after-two-resyncs` (b at j: no move; b at j - 1: moves to j + 1); `m3-no-resync-at-2-pow-19`; `m3-rule-g-at-announced-block-retransmits`; `m3-rule-g-retransmits-once-per-peer-resync`; `m3-boot-resync-sealed-at-load`.
- **Changes.** Frame byte, label, failure row, state-table row: no. Hot record: a, F, m per sending chain (§8 is provisional).
- **Re-review.** ADOPT WITH CHANGE, applied: the scope of "once" in the rule (g) sentence (line 602's "at most once per block" would leave an idle sender at (a, 0) silent after one retransmission although a retransmission costs no block), and the time at which a boot RESYNC is sealed (at load; "before any other frame" could also be read as "at the first send", and the two readings put different frames on the air). The cost of sealing at load, one block per idle boot until the cap, is bounded by G7.

### R7-02 The capped sender and its headroom

- **Source.** M3-F1 (f02), M3-F9. **Class.** B. **Review verdict.** REJECT. Draft 1's rule is withdrawn.
- **The counter-execution, worked through.** Under draft 1 a boot RESYNC could be sealed in the headroom. With the link cut, both sides capped at 240, fifteen boots each seal RESYNC(241) to RESYNC(255), all reporting 0; a sixteenth boot leaves each side retransmitting RESYNC(255). On contact each opens the other's frame, has news, and by draft 1's own sentence "A rule (f) reply in that state is the retransmission" can only send the frame that reports 0. Neither A rises. I confirm every step against lines 603 to 606; draft 1's residual note overlooked that rule (a) needs nothing from the peer.
- **Ruling.** G2, G4, G7, G8, G9, with invariants I1 to I7 and the argument "Why no pair of states is dead".
- **Against the reviewer's replacement.** Sufficient against the dead session; changed in two places for the reasons given after that argument: the boot RESYNC is deferred, not cancelled (execution with the peer's b at 239), and the list of rules that may seal while capped stays line 603's closed list (c), (e), (f). The reviewer's condition (3), "when no flagged last RESYNC is stored", is tightened to "no capped announcement exists" (F flagged and nothing sealed since), because a flagged F followed by message frames is one the peer can no longer open.
- **Proposed wording** (replace the Decision r3 sentences of line 603 from "every RESYNC sent while capped" to "and no further."):

  > A sender is capped when its next message entry is the first entry of a block j >= A + 240; this is evaluated from stored state, also directly after a boot. A RESYNC that announces a block j >= A + 240 carries `flags` = 0x01, whatever rule sent it. A capped sender that has no last RESYNC, or whose last RESYNC is not flagged or has been followed by a message frame, seals one fresh RESYNC (rule (e)). After that it seals a fresh RESYNC only under rule (c) or rule (f), only when the acknowledgement fields it would carry differ from those of its last RESYNC, and only at a block up to j = A + 255. In every other case, a boot included, it seals nothing and retransmits its last RESYNC byte-identically. A boot RESYNC (rule (a)) that is not sealed for this reason stays due: the next fresh RESYNC discharges it, and if none has been sealed when the sender is no longer capped, it is sealed then, before any message frame. When one accepted frame, or one boot, calls for a RESYNC under more than one rule, one fresh RESYNC is sealed and satisfies them all.

- **Cost if wrong.** A capped sender tells its peer less often what it has received (rule (g) and boots no longer produce fresh frames). No safety cost. **Reversal.** Restore line 603; the gap returns.
- **Do not write** `m3-boot-resync-in-headroom-is-flagged` or `m3-boot-at-headroom-limit-retransmits-then-recovers` from draft 1.
- **Conformance units.** `m3-capped-is-derived-from-stored-state`; `m3-flag-iff-block-at-or-past-a-plus-240`; `m3-first-resync-of-capped-period-at-most-a-plus-240`; `m3-capped-boot-seals-nothing` (W3, a thousand boots, stored state unchanged); `m3-capped-fresh-only-c-e-f-with-news`; `m3-deferred-boot-resync-sealed-on-release` (the execution with b at 239: entry (241, 0) is recognised); `m3-both-capped-many-boots-then-contact-recovers` (the reviewer's counter-execution as a test that must pass); `m3-one-way-link-spends-at-most-rule-c-and-f` (W2); `m3-cap-liveness-exhaustive-small`, `m3-cap-liveness-trace-replay` and `m3-cap-liveness-across-step` (all three specified below); `m3-one-resync-serves-several-rules`; `m3-claim-1-assertion` (I2 as a property).
- **Changes.** None to frames, labels, failure rows or state tables.
- **Re-review.** ADOPT WITH CHANGE, applied: the wording now covers a capped sender that has no last RESYNC at all, and states that one fresh RESYNC serves every rule that one frame or one boot triggers (W3 relies on it; without it one implementer seals two RESYNCs for one accepted frame). The re-review sided with the deferral of the boot RESYNC and with the closed list (c), (e), (f), and found the rule (g) retransmission sound.

#### Specification of `m3-cap-liveness-exhaustive-small` and its companion units (from the re-review)

- **Constants.** Entries per block 2 (for 32, line 53). Cap 5 (for 240). Headroom top cap + 2 and, in a second run, cap + 3 (for 255). Window b + headroom top + 1 (for b + 256, line 604). Rule (c) distance 3 (for 64). Skipped-key cap 4 entries (for 64, line 54). Constraint, to be asserted by the test itself: cap at least 4 and rule (c) distance at least 3 and less than the cap.
- **State.** Per party the fields of G1 for one sending and one receive chain, plus the RAM flags. The network is the set of all frames sent so far.
- **Moves.** A user frame from either party; a reboot of either party; delivery of any frame in the set to its addressee. Dropping is never delivering; replay is delivering again. Every reply is granted (the limiter is tested by its own units).
- **Bound.** All move sequences in which no sending block exceeds 3 x cap (one capped period, a release, a second capped period). If the oracle author finds this too large for an exhaustive search, the unit is split: an exhaustive search to block 2 x cap, and seeded random walks with partition and boot phases to block 5 x cap with the number of distinct states printed.
- **Assertions at every state.** No `resync_entry` and no message entry seals two plaintexts. Every sealed RESYNC is at a block of at most A + headroom top and inside the peer's window (I2). The first RESYNC of a capped period is at most at A + cap (I5). The flag equals "block at or past A + cap" (G4).
- **Assertion from every state.** Deliver, in rounds, every frame the two parties emit from now on (the capped ones retransmitting F). Within 12 rounds neither is capped and no frame is in flight. Then let each party send 8 blocks of user frames, all delivered: at the end neither is capped and each party has accepted frames of the other in the last 2 blocks.
- **Controls, required to fail.** The rule set with (1) a boot RESYNC sealed in the headroom, (2) the reply rule of line 606 as frozen, (3) the kept entry dropped by any message frame. A check that passes all three controls is void.
- **What it runs against.** The implementation, with these constants supplied through whatever seam the skeleton gives the conformance tests. If the implementation's constants cannot be scaled, the search runs against a reference model in the test, and a second unit (`m3-cap-liveness-trace-replay`) replays the model's shortest failing-control traces and 1,000 random traces against the implementation at the real constants and compares every emitted frame. A search that only exercises the test's own model proves nothing about the code.
- **A third unit for the step.** `m3-cap-liveness-across-step`: the same check with one proposal and acceptance at a random point (the reviewer's model has no ratchet step; W4 and hand executions are the only evidence for that case).

### R7-03 What a reply under rule (f) is

- **Source.** M3-F14. **Class.** C (draft 1 said A + B). **Review verdict.** ADOPT WITH CHANGE; the objection is checked and accepted.
- **Check of the objection.** Draft 1 called the retransmission of RESYNC(1) after a message at (1, 0) "harmless at the receiver". By line 585 the peer's b becomes 1 when it accepts entry (1, 0); by line 604 its window then starts at 2; it never accepted RESYNC(1), so no kept entry exists. The retransmission finds no tag. The reviewer's execution follows: the first reply is lost, the replier's user sends one message, and every later reply is the unopenable frame. Line 606 read literally has this defect, so the M3 reviewer's expectation for f11 (`[1, 1, 1, ...]`) is wrong and the code's observed `[1, 2, 2, ...]` is the working behaviour.
- **Ruling.** G9. The condition "F is current" (nothing sealed since) is the reviewer's "no DATA, DATA_RK, CHUNK or ACK frame has been sealed in that chain since it"; the scope conditions (chain, reported epoch, flag) are draft 1's, which the reviewer found sound.
- **Amplification.** A replayed kept flagged frame draws one reply per limiter grant (line 606: six in the first hour, then one per hour). That reply is F while nothing has been sealed since, otherwise a fresh RESYNC: at most one block per grant while the victim's user is sending. Bounded.
- **Proposed wording** (replace, in line 606, "with a fresh RESYNC if its b for that chain is now larger than its last report L, and otherwise with a byte-identical retransmission of its last RESYNC"):

  > with a byte-identical retransmission of its last RESYNC only if all of these hold: a last RESYNC is stored for the current sending chain; no DATA, DATA_RK, CHUNK or ACK frame has been sealed in that chain since it (the peer's window floor may have passed it); its acknowledgement fields equal those a RESYNC sealed now would carry; its `flags` equals the replier's present state. Otherwise the reply is a fresh RESYNC, except that a capped replier that may seal none (§7.6 Send cap) retransmits its last RESYNC.

- **Cost if wrong.** One block per fresh reply. **Reversal.** Not advised: the literal text is the defect.
- **Conformance units.** `m3-reply-fresh-or-retransmit` (for f11: a fresh reply after the user frame, then retransmissions of that reply); `m3-reply-after-message-frame-is-fresh` (lost first reply; the capped peer is released by the second); `m3-reply-fresh-when-last-report-is-another-epoch`; `m3-reply-fresh-when-flag-state-changed`.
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

- **Source.** M4-F7, M3-F3, M3-F6. **Class.** B (parts A). **Review verdict.** ADOPT WITH CHANGE; both holes checked and closed.
- **Ruling.** G12 (which chains have a window), G14 (which key seals, and the erasure points), G8 (rule (a)), G10 (rule (c), as R7-30). Unchanged from draft 1 in substance: a RESYNC is sealed under the key of the epoch it names; each live receive chain (current or ahead) has its own window; a retained chain has no window, no `RSK` and no kept block; a sending chain's `RSK` goes with the chain. The reviewer's nine two-epoch executions found no dead session and no reuse from these erasure points.
- **Hole 1, checked.** P reboots, and before its boot RESYNC is sealed it accepts a frame under c + 1 and switches. Draft 1's "Rule (a) applies to the current sending chain only" allowed both "a boot RESYNC in the new chain" and "none". G8 fixes it: none is due, because nothing was sealed in the new chain before the boot and its lease is 0.
- **Proposed wording** (add after the receiver-window bullet, line 604): "A receive chain is live while it is the current chain or a newer computed chain (§7.5). When a chain becomes retained, its `RSK_d,c`, its resync window and its kept entry are erased in the same commit; a RESYNC of a retained epoch finds no tag. A sending chain's `RSK_d,c` is erased in the commit that replaces that chain. Rule (a) applies to a sending chain in which a frame was sealed before the boot, and to no other; if that chain is replaced before its boot RESYNC is sealed, none is due."
- **Cost, reversal, model.** As draft 1 (a late RESYNC of the previous epoch is not processed; `messages.pv` and `healing.pv` reveal the resync keys of the revealed state, and erasing earlier removes attacker knowledge).
- **Conformance units.** `m3-resync-sealed-under-named-epoch` (f21, f22, M4 e8, e8b); `m3-window-per-live-chain` (f09); `m3-retained-chain-has-no-resync-window`; `m4-rsk-erased-with-chain`; `m3-boot-resync-only-for-a-chain-sealed-in-before-boot`; `m3-no-boot-resync-after-chain-replaced`.
- **Changes.** None.

### R7-06 When A, L and the last RESYNC reset

- **Source.** M3-F12, M3-F7. **Class.** A for A (line 603: "A = 0 when an epoch begins"), B for the rest. **Review verdict.** ADOPT WITH CHANGE; applied.
- **Ruling.** G1 and G14: A, a, F, m and the `RSK` are fields of the sending chain, stored with it and erased with it; capped, L and "news" are derived from them. The added field m is the reviewer's "whether a message frame has been sealed in the chain since that RESYNC". Order on receipt: G13 (epoch change first, then the A test); the reviewer checked both orders give A = 0 in the new chain.
- **Conformance units.** `m3-a-resets-with-sending-epoch` (f17); `m3-resync-state-stored-and-restored` (f04, f05, f02; every field of G1); `m3-epoch-change-before-ack-fields`; `m3-kept-block-stored-as-number`.
- **Changes.** None on the wire.
- **Re-review.** ADOPT WITH CHANGE, applied in G1: each receive chain stores its role (retained, current or ahead), written in the commit that changes it, because the report's epoch E is read from it after a boot and a current chain at b = 0 differs from an ahead chain only by one used entry; and rule (d) is stated as derived (due while the chain of epoch 0 on I has sealed nothing).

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

### R7-24 The reply limiter when the timer misbehaves

- **Source.** M3-F11. **Class.** B. **Review verdict.** ADOPT WITH CHANGE; applied.
- **Specification text.** Line 606: "at most one reply per 60 seconds of the node's monotonic timer, the interval doubling after each such reply up to one hour"; "the monotonic timer is used for rate only, never for a security decision".
- **Ruling.** The limiter keeps a reference reading: the timer value at the last reply, or at the last restart described here. If the timer reads lower than the reference, the reference becomes the new reading and the current interval is measured again from it. A second backward step is compared with that reference, not with the time of the last reply. Sums beyond the timer's range saturate and mean "not yet". So after any anomaly a reply waits at most one current interval (at most one hour) and is never granted sooner than the schedule allows.
- **Protected test.** The reviewer checked `m3_limiter_schedule_anomalies_and_reset` (`crates/cairn-core/tests/resync.rs`): every assertion still holds.
- **Proposed wording** (append to the Decision r4 text of line 606): "If the timer reads lower than the reference (the reading at the last reply, or at the last such restart), the reference becomes the new reading and the current interval is measured again from it."
- **Conformance units.** `m3-timer-anomalies` (f10, f10b, c3); `m3-timer-two-backward-steps`.
- **Changes.** None.

### R7-29 (MR-1) A late message frame must not drop the kept entry

- **Source.** Review, MR-1. **Class.** C (receiver text). New.
- **Specification text.** Line 604: "the kept entry is dropped as soon as a DATA, DATA_RK, CHUNK or ACK frame from the peer is accepted in that chain, because a capped peer sends none of these (rereview R6)". Line 605: after a jump the unused entries of the old blocks are "skipped keys". Line 603: a capped sender "retransmits its most recent RESYNC byte-identically ... until it is no longer capped".
- **Check of the execution.** X is capped and retransmits RESYNC(240). Y opens it: b = 240, the window floor is 241, the kept entry is block 240. Y's reply is lost. A DATA frame X sealed before it was capped arrives late and opens under a skipped key. By line 604 the kept entry is dropped. X's retransmission now has no tag (below the floor, not kept). Y never replies again and X can do nothing else. The stated reason, "a capped peer sends none of these", is false for a frame sealed before the peer was capped. An attacker without keys produces this by delaying one frame and dropping one reply. Confirmed.
- **Ruling.** G12: the kept block k is cleared only by a message frame accepted from an entry of block k or later.
- **Why this is enough.** A capped sender seals no message frame at or after its announced block, so nothing it sent can clear k while it is capped. Once it is released and sends at block k or later, the kept entry has served its purpose, and claim (4) of line 607 (no answers to a replay once the peer has sent a user frame) holds as before.
- **Proposed wording** (line 604, replace the Decision r3 sentence): "the kept entry is dropped as soon as a DATA, DATA_RK, CHUNK or ACK frame from the peer is accepted from an entry of the kept entry's block or a later block of that chain, because a capped peer seals none of these there; a frame from an earlier block does not drop it."
- **Cost if wrong.** The kept entry lives slightly longer; a replayer gets rate-limited replies until the peer's next message frame at or after that block. **Reversal.** Restore the sentence; the stuck state returns.
- **Conformance units.** `m3-late-frame-does-not-drop-kept-entry` (W5, first case); `m3-kept-entry-dropped-by-frame-at-or-after-its-block`.
- **Changes.** None on the wire.

### R7-30 (MR-2) Which chain rule (c) watches

- **Source.** Review, under R7-03 and MR-2. **Class.** B. New.
- **Specification text.** Line 602 (c): "When b in the newest receive chain for the peer has advanced 64 or more blocks beyond L." Line 601 (Decision r3): "a proposer has already computed the receive chain for c+1 (§9.1), so \"newest chain held\" named an epoch the peer might not yet be sending in".
- **Check.** Decision r3 moved the acknowledgement fields from the newest chain held to the newest chain in which a frame was accepted, and left rule (c) behind. A party that holds an ahead chain has b = 0 in "the newest receive chain", so rule (c) read literally cannot fire while a proposal is outstanding. Confirmed.
- **Ruling.** G10.
- **Proposed wording** (line 602 (c)): "When b in the receive chain the acknowledgement fields name (the newest epoch in which a frame from the peer has been accepted) is 64 or more blocks beyond L; L is 0 if the last RESYNC of the current sending chain reported another epoch or none has been sent."
- **Conformance units.** `m3-rule-c-watches-acknowledged-chain`; `m3-rule-c-with-ahead-chain-held`.
- **Changes.** None.

### R7-31 (MR-3, draft 1's OQ-1) A sender whose new epoch is not heard

- **Source.** Draft 1 OQ-1; review, "Open questions" and MR-3. **Class.** C (sender rule). New.
- **Specification text.** Line 602 (g), line 601 (both quoted at the head of this group). Line 607 claim (2): "A sender that never hears from its peer stops after 240 blocks (7,680 frames) of an epoch."
- **The defect.** After a step the acceptor sends under c + 1. If its first two blocks are lost, the peer cannot recognise any later frame (line 585), and its RESYNCs go on reporting epoch c. Rule (g) requires `ack_epoch` to be the sending epoch, so it never fires; rule (b) does not fire while the peer is heard. The acceptor learns nothing until block 240. Up to 238 blocks of frames (blocks 2 to 239) are sealed, committed and transmitted over a working link, and none is delivered.
- **Ruling.** G11.
- **Why it works.** The peer hears nothing it can open, so its own rule (b) seals a RESYNC at each of its block starts; each fires G11; this party seals a RESYNC under the new epoch at its next block start; the peer opens it through the window of its ahead chain (R7-05) and switches (line 749). If the peer is silent, this party's own rule (b) already covers it. A late RESYNC that still reports the old epoch causes at most one unneeded RESYNC, sealed at a block start, costing no block. A replayed RESYNC finds no tag, and a reopened kept RESYNC triggers only rule (f) (G13), so an attacker without keys cannot drive it.
- **Proposed wording** (append to rule (g), line 602): "The same applies, as if `ack_block` were 0, on accepting a RESYNC whose `ack_epoch` is lower than this party's current sending epoch while its sending block is 2 or more."
- **Cost if wrong.** At most one RESYNC per block during the short time the peer's reports lag. **Reversal.** Delete the sentence. Model: §7.6 is not modelled; no change.
- **Conformance units.** `m3-rule-g-fires-on-older-ack-epoch` (W4 step 6); `m3-new-epoch-loss-is-bounded` (after a step and 64 lost frames, delivery resumes within a few blocks, not at block 240).
- **Changes.** None on the wire.

### R7-37 Where messages wait while the sender is capped, and what a reboot does to them (reviewed 2026-11-21, adopted with change (`stages/03_verify/output/r7_37_review.md`))

- **Source.** Re-review, "Stored state (G1)", last paragraph: "the queue of messages held while capped (line 603) has no stated home; if it is RAM, a reboot while capped drops the user's queued messages silently". **Class.** B. **Status.** Reviewed 2026-11-21, adopted with change (`stages/03_verify/output/r7_37_review.md`).
- **Specification text.** Line 566: "If entering the next block would break the send cap of §7.6, queue the message and show \"waiting for peer\" (M-10)." Line 603: "A capped sender queues outgoing messages, shows \"waiting for peer\"". Line 1035 (M-10): "Refuse to send; at the send cap queue the message and show \"waiting for peer\" | None". Line 687 lists the contents of the hot record and names no message queue; line 624 lists what a hot record holds.
- **The gap.** "Queue the message" does not say who holds it. If the core holds it in RAM, a reboot while capped loses messages the user believes are waiting. If the core stores it, user plaintext is written to flash, which no record of §8 provides for and which line 687's size bound does not count.
- **Options.** (1) The core holds no queue: a send at the cap is refused and the message stays with whoever offered it. (2) The core queues in RAM. (3) The core stores the queue in the hot record.
- **Ruling.** Option 1. (i) No session state holds a user message: no store record and no RAM state of a session holds a body that the session has not sealed. A send at the send cap is refused with no state change in the sense of M-10 (no entry used, no block entered, no lease written, nothing sealed, no commit, no RAM field of G1 changed) and returns "capped, not taken". Halted or lost, Pending, and an invalid body are reported before capped. (ii) A message is taken only by a send whose store commit succeeded (line 569); every other result leaves it with the layer of the node that offered it, its holder. A message has exactly one holder. (iii) The queue of lines 566, 603 and 1035 is kept by the holder, outside the session state. The holder keeps each refused message, shows it as "waiting for peer", and offers its messages again, in order and one pass at a time, whenever the session is not capped. It removes a message only when a send of it returns taken, and keeps it when the send returns capped again. (iv) Capped is a condition on stored state (G2): at load it holds if and only if `send_lease` >= A + 240 for the current sending chain. The session always lets the holder read whether it is capped. It also reports two changes: at load, if capped; and in the result of a call during which it stopped being capped, which happens only in the receipt commit (G13) of an accepted fresh RESYNC that raises A or of a frame whose §9.2 effect replaces the sending chain. The release is reported if and only if the session was capped before the call and is not capped after the call's last successful commit. Because a report can be lost (a power loss after the commit, a holder that recorded a refusal after the report, a second holder), the holder re-reads the capped state after every load, after every result, and after keeping a refused message. (v) A holder whose messages do not survive a power loss of the node must not let any display that survives the node show them as waiting. It keeps them in storage that survives together with their display, or, at the moment of refusal, shows the message as not sent and leaves it with the user to send again. When a session halts, is found lost, is deleted or is replaced, every message held for it is shown as not sent. (vi) Under v0.3 the holder is a layer of the node: the controller link carries no message body (line 192), so a phone can hold waiting messages only after a controller-link change (§6.1, class C). In Phase 1 neither `Session` nor `Node` is a holder; `Node::send` returns the capped refusal to the application.
- **Why this reading.** M-10 requires the message to be queued and the session state not to change; that is consistent only if the queue is not session state. The session never owns a message it has not committed, so no reboot can lose a message inside it, and every send is answered in the same call with taken or capped. Whether a held message survives a reboot depends on the holder, and rule (v) stops a holder from showing as waiting a message it no longer has.
- **Cost if wrong.** The application must keep and re-offer messages and follow rule (v). A node application without storage loses waiting messages at a reboot; under rule (v) the user was shown them as not sent, or saw them disappear together with the display. **Reversal.** Option 3, in the cold record, removed in the commit that seals its frame, with a byte bound and an erasure rule for stored plaintext; that is a §8 change and a change of M-10's State change cell (class C).
- **Proposed wording** (line 603, after "queues outgoing messages"): "(the queue is not session state: a send at the cap changes no state (M-10), and a message is in no store record before the commit that seals its frame (§7.3); the node application keeps it and offers it again when the sender is no longer capped, which the sender determines from stored state, also directly after a boot; a message kept only in RAM does not survive a reboot)"
- **Conformance units.**
  - `m3-capped-send-refused-without-state-change`: with X capped, `send_message` returns `Err(Capped)`; `encode_state()`, the decoded hot and cold records, `view()`, every RAM field of G1 (boot RESYNC due, heard, the rule (g) block and owed counts, the owed reply, the limiter's reference reading) and the window tags are equal before and after; no frame is released; the `Audit` commit count is unchanged. Run twice: with a capped announcement stored, and with none (the session that has just filled block A + 239): the refused send seals no rule (e) RESYNC; the next `poll` seals exactly one. Precedence: a halted or lost session returns `Halted`, a Pending one `Pending`, an empty or too-long body `BodyEmpty` or `BodyTooLong`, before `Capped`.
  - `m3-core-holds-no-message-queue`: X capped; five sends refused; reboot (`into_medium`, `load`): the decoded hot and cold records equal those before the five sends (the generation has advanced by the boot commit only); release X by delivering Y's RESYNC; `on_frame`, the emission commit and 100 `poll` calls release no DATA, DATA_RK or CHUNK frame; one `send_message` then releases exactly one message frame. Add a hygiene clause in `conformance/tests/m2_heap_scan.rs` (the one file allowed its own allocator, `CLAUDE.md`), as a new test in that file: a refused body carrying a 16-byte marker leaves no freed block holding the marker.
  - `m3-release-is-reported-to-caller` (R1 cases, M3): (i) X capped, Y's fresh RESYNC raises A so that X is not capped: the call's `Released` carries `CapReleased` exactly once, and `view().capped` is false after it; (ii) A rises but X stays capped (for example from 0 to 1 at next block 250): no `CapReleased`; (iii) a reopened kept RESYNC: no `CapReleased`, no commit; (iv) `fail_at` on the receipt commit: `Err(Reject(M09))`, no `CapReleased`, `view().capped` still true and `encode_state` equal to the store; (v) the re-cap execution of section 3 (A from 0 to 1 at (240, 0) with F current, flagged peer frame): no `CapReleased`, and the call releases the flagged RESYNC(241); (vi) a session that was not capped before the call never gets `CapReleased`; (vii) a frame that halts: no `CapReleased`.
  - `m4-release-by-chain-replacement-is-reported` (R2 cases, M4): X capped in chain c; (i) X is the acceptor and accepts the peer's DATA_RK under c (line 737); (ii) X is the proposer and accepts a frame under c + 1 (lines 749, 750; W4 step 4): each call's `Released` carries `CapReleased`, and `view().capped` is false.
  - `m3-capped-state-reported-at-boot`: build hot records through the codec with chosen `send_lease` and A of the current sending chain; `load` returns `CappedAtLoad` if and only if `send_lease` >= A + 240, and `view().capped` agrees. Cover: capped before the reboot; not capped before it with a = A + 239 and `send_lease` = A + 240 (capped after it); A raised by a RESYNC whose receipt commit completed just before `into_medium` (not capped at load, no `CappedAtLoad`, and the G8 boot RESYNC sealed at load); a halted record and a lost one (no `CappedAtLoad`).
  - `m7-capped-send-is-refused-and-node-holds-nothing` (replaces `m7-capped-queue-is-bounded`): `Node::send` to a capped peer returns `Err(CoreError::Capped)` with no output; after any number of such sends, `into_medium` and `boot`, and the release, `Node` emits no `Carrier` frame carrying a body that was not offered after the boot.
  - `m7-capped-and-release-reported-through-node` (replaces `m7-waiting-message-shown-unsent-after-reboot`): `Node::boot` reports a capped status for every capped session and none for others; the release (`CapReleased` of the session's call) reaches the application as an `Output::Status`, which needs a `Status` variant of its own in Task 15 (the Phase 1 plan's `Status` has `WaitingForPeer` and no release value); `Node::sessions` gives the level for every session at any time.
  - `m7-waiting-message-shown-unsent-after-reboot`: not to be written. Review reason: not testable at `Node`, whether or not `Node` holds a RAM queue, because after `into_medium` and `boot` `Node` knows no message; it describes a duty of the display layer, which Phase 1 does not have. The display duty is recorded as an acceptance requirement for the first application that holds messages.
  - `m7-capped-queue-is-bounded`: not to be written (retired, with `NodeConfig::max_queued` and `CoreError::QueueFull`); replaced by `m7-capped-send-is-refused-and-node-holds-nothing`.
- **Changes.** Frame byte, label, failure row, state-table row: no.

### Conformance units of part 3

- `m3-cap-liveness-exhaustive-small`
- `m3-resync-entry-single-use`
- `m3-fresh-resync-at-announced-block-moves-on`
- `m3-resync-seal-commits-lease-announced-and-frame`
- `m3-identical-retransmission-is-same-bytes`
- `m3-rule-b-not-at-block-zero`
- `m3-receiver-after-two-resyncs`
- `m3-no-resync-at-2-pow-19`
- `m3-rule-g-at-announced-block-retransmits`
- `m3-rule-g-retransmits-once-per-peer-resync`
- `m3-boot-resync-sealed-at-load`
- `m3-capped-is-derived-from-stored-state`
- `m3-flag-iff-block-at-or-past-a-plus-240`
- `m3-first-resync-of-capped-period-at-most-a-plus-240`
- `m3-capped-boot-seals-nothing`
- `m3-capped-fresh-only-c-e-f-with-news`
- `m3-deferred-boot-resync-sealed-on-release`
- `m3-both-capped-many-boots-then-contact-recovers`
- `m3-one-way-link-spends-at-most-rule-c-and-f`
- `m3-cap-liveness-trace-replay`
- `m3-cap-liveness-across-step`
- `m3-one-resync-serves-several-rules`
- `m3-claim-1-assertion`
- `m3-reply-fresh-or-retransmit`
- `m3-reply-after-message-frame-is-fresh`
- `m3-reply-fresh-when-last-report-is-another-epoch`
- `m3-reply-fresh-when-flag-state-changed`
- `m3-window-bounds`
- `m3-jump-walk-bound`
- `m3-resync-sealed-under-named-epoch`
- `m3-window-per-live-chain`
- `m3-retained-chain-has-no-resync-window`
- `m4-rsk-erased-with-chain`
- `m3-boot-resync-only-for-a-chain-sealed-in-before-boot`
- `m3-no-boot-resync-after-chain-replaced`
- `m3-a-resets-with-sending-epoch`
- `m3-resync-state-stored-and-restored`
- `m3-epoch-change-before-ack-fields`
- `m3-kept-block-stored-as-number`
- `m3-resync-plaintext-must-match-entry`
- `m3-dropped-resync-consumes-its-entry`
- `m3-timer-anomalies`
- `m3-timer-two-backward-steps`
- `m3-late-frame-does-not-drop-kept-entry`
- `m3-kept-entry-dropped-by-frame-at-or-after-its-block`
- `m3-rule-c-watches-acknowledged-chain`
- `m3-rule-c-with-ahead-chain-held`
- `m3-rule-g-fires-on-older-ack-epoch`
- `m3-new-epoch-loss-is-bounded`
- `m3-capped-send-refused-without-state-change`
- `m3-core-holds-no-message-queue`
- `m3-release-is-reported-to-caller`
- `m4-release-by-chain-replacement-is-reported`
- `m3-capped-state-reported-at-boot`
- `m7-capped-send-is-refused-and-node-holds-nothing`
- `m7-capped-and-release-reported-through-node`

Named above and not to be written: `m3-boot-resync-in-headroom-is-flagged`, `m3-boot-at-headroom-limit-retransmits-then-recovers`, `m7-waiting-message-shown-unsent-after-reboot`, `m7-capped-queue-is-bounded`.

## Part 4. The classical ratchet (§9), retention and the halt

**Stored state this part implies.** Hot record: the count of frames accepted in the current receive epoch (R7-07); the cadence (a) count, zero when the sending epoch changes (R7-25); the status Halted (R7-26). Cold record, as line 625 already requires: the ratchet state, including the accepted proposal's key and absorb flag for the comparison of lines 744 and 752. LIMIT is derived from the stored position (R7-33). At most three receive chains, for epochs cs - 1 to cs + 1 (R7-07).

### R7-07 Which receive chains are held, and when retention ends

- **Source.** M4-F5; the three-chain bound of §8 (line 687); needed by R7-05.
- **Class.** B.
- **Specification text.** Line 590: "When a new classical epoch's receive chain accepts its first frame, the previous epoch's receive chain is retained until 64 frames have been accepted in the new epoch, or until a further epoch begins, whichever is first; its unused entries count toward the 64 skipped-key cap." Line 731: "Receive chains for the peer's direction are held for every epoch from the retained one (§7.5) to the newest computed." Line 757: "Frames under epochs that are neither live nor retained have no tags". The §9.2 table (lines 735 to 755) has rows only for frames under cs - 1, cs and cs + 1.
- **The gap.** "a further epoch begins" is not defined. Two readings: (A) a frame is accepted in a still newer epoch; (B) this party computes a further epoch secret (it proposes, or it accepts a proposal).
- **What decides it.** Under reading A a party can hold four receive chains, and can accept a frame for which §9.2 has no row. Example: a party that proposed c hears the peer under c (chain c - 1 becomes retained), then accepts the peer's proposal for c + 1 within its first 64 frames (cadence (a), line 725: a proposal comes on the 33rd frame). Its cs is now c + 1 and the retained chain is c - 1 = cs - 2. A late frame under c - 1 matches a tag, and no row of §9.2 handles a frame under cs - 2. (The code today halts on it with R-01, M4 review table, "Extra behaviour".) If that party then proposes c + 2 it holds chains c - 1, c, c + 1, c + 2: four, where line 687 sizes three. Under reading B neither can happen.
- **Ruling.** Reading B, stated as an invariant:
  1. The **current** receive chain is the newest epoch in which a frame has been accepted (epoch 0 at the start). **Ahead** chains are computed chains of newer epochs. At most one **retained** chain exists, of the epoch just below the current one.
  2. When the first frame is accepted in an epoch U above the current one, chain U - 1 becomes retained (R7-05 erases its resync material) and every chain and skipped entry of an epoch below U - 1 is erased, in that commit.
  3. The retained chain and its skipped entries are erased in the commit of the 64th frame accepted in the current epoch, counting the frame that made it current and every later accepted frame of any type, a reopened kept RESYNC excluded; or in the commit in which this party computes a further epoch secret; whichever is first. The count is stored in the hot record.
  4. No entry is held for an epoch whose chain is not held.
- **Consequences, checked.** The held receive epochs are always within cs - 1 to cs + 1, exactly the rows of §9.2. At most three chains are held (retained plus current plus one ahead, or current plus two ahead), which is line 687's bound; three live chains is line 581's worst case. If the first frame of a new epoch is itself a proposal, the previous chain is retained and erased in the same commit, so late frames of it are lost; that is "whichever is first".
- **Bears on.** R3 (fewer old keys held: the threat model calls each retained epoch "a stated exception to forward secrecy"); R9 (no reachable frame without a row). §7.7 M1's exception "chains of a retained epoch (one, §7.5)" stays true. Model change: no (`messages.pv` has one epoch; the healing files check entries of epochs that absorbed a key, which retention does not hold longer).
- **Cost if wrong.** Late frames around two steps in quick succession are lost more often than under reading A. Stated more sharply by the review: when the first frame accepted above the current epoch is two epochs up, the chain that becomes retained (U - 1) never accepted a frame and never will, and the chain that carried traffic (U - 2) is erased, so late user bodies in DATA_RK frames of U - 2 are lost. That is the price of the three-chain bound. No safety cost. How to reverse: adopt reading A, add rows for frames under cs - 2 to all three §9.2 states and raise the §8 bound to four receive chains; that is a state-table change.
- **Proposed wording** (replace "or until a further epoch begins, whichever is first" in line 590): "or until this party computes a further epoch secret (it makes or accepts a proposal), whichever is first. The 64 frames are the frame that made the epoch current and every later accepted frame of any type, a reopened kept RESYNC excluded; the count is stored in the hot record. Chains and skipped entries of any older epoch are erased when the retained chain is set. A party therefore holds receive chains only for epochs cs - 1 to cs + 1, at most three."
- **Conformance units.** `m4-retention-across-epochs` (e7, e7b); `m4-retained-entries-count-toward-skipped-cap`; `m4-retention-ends-at-64-or-next-step`; `m4-retention-count-starts-with-first-frame-and-is-stored`; `m4-receive-chains-within-cs-minus-1-to-plus-1` (property); `m4-at-most-three-receive-chains`.
- **Changes.** None to frames, labels, failure rows or state-table rows.
- **Draft 2.** Review verdict ADOPT WITH CHANGE; item 3 and the wording now define the count of 64 and where it is stored, as the review asked. The reviewer traced the §9.2 states and found reading B forced by the table and by line 687; the owner is told (OQ-6), not asked.

### R7-12 Classical epoch exhaustion

- **Source.** M4-F10. (M4-F9, the overflow panic, is a code bug under R9 and needs no ruling.)
- **Class.** B, with a proposed new failure row and guards on three §9.2 rows.
- **Specification text.** Line 696: "Steps are numbered by a **classical epoch** c (u32, starting at 0), kept in state and never sent." Line 706 to 707: `ctx = u32(c+1) || u64(e_abs)`. There is no row for c + 1 exceeding 2^32 - 1; B-05 (line 1044) covers only the Braid epoch.
- **Ruling.** No party computes `S_(c+1)` when c = 2^32 - 1. The turn holder at that epoch treats the cadence as never met and sends DATA; at LIMIT it refuses to send and shows "re-pair in person". A DATA_RK accepted on the peer's turn when c = 2^32 - 1 is dropped and the session halts. The check comes before any other effect of the row.
- **Reason.** A saturating counter gives two different chains one epoch label (R5 in spirit, and `ctx` would repeat). Halting is the specification's answer to every other authentic but impossible proposal (line 759). It needs 2^32 steps and is not reachable in practice; the ruling exists so that the arithmetic has a defined result.
- **Cost if wrong.** None in practice. How to reverse: delete the row.
- **Proposed wording.** New row after R-04: "R-06 | §9.2 | A proposal would make the classical epoch exceed 2^32 - 1 | Drop; halt | Session Halted" (R-05 is the row proposed on 2026-11-20 for the absorb queue). Line 696: also correct "never sent": the epoch travels encrypted in RESYNC (line 530); proposed "never sent in clear".
- **Conformance units.** `m4-epoch-limit-no-proposal`; `m4-epoch-limit-proposal-halts`; `m4-no-overflow-on-epoch-u32-max` (e9).
- **Changes.** State-table rows: a guard "c < 2^32 - 1" on Turn/SEND with the cadence met (line 742) and on Wait/RX_P with passing guards (line 737); at c = 2^32 - 1 Turn/LIMIT (line 747) becomes "Refuse to send; show re-pair in person". Failure row: adds R-06. Frame byte, label: no.
- **Draft 2.** Review verdict ADOPT WITH CHANGE: draft 1 recorded "state table: no" although the ruling changes what three rows do at c = 2^32 - 1. Checked against lines 737, 742 and 747 and corrected above; the ruling itself is unchanged. The correction of line 696 stands (line 530 carries the epoch inside the RESYNC plaintext).

### R7-14 "Show error"

- **Source.** M4-F11.
- **Class.** A.
- **Specification text.** Line 1039: "R-04 | §9.2 | RNG test failed when a proposal is due | Do not propose; send DATA instead; show error | None". Line 440: "any failure blocks key generation, pairing, ratchet proposals (§9) and Braid key generation (§10), and is shown to the user." Lines 844 and 874: "Show error".
- **Answer.** The behaviour is right and the signal is missing. The core must give its caller a user-visible error indication each time one of these three rows is taken; the node may show it once. The existing R-04 test does not reach the branch (the reviewer's note) and must use a SEND at which the cadence is met.
- **Conformance units.** `m4-r04-emits-show-error`; `m5-due-rng-failed-shows-error`; `m5-slot-rng-failed-shows-error`.
- **Changes.** None.

### R7-25 What cadence (a) counts

- **Source.** M4 review, "§9.1 derivations". **Class.** B. **Review verdict.** ADOPT WITH CHANGE; applied.
- **Specification text.** Line 725: "(a) it has sent 32 frames in its current sending epoch". Line 687: the hot record holds "status, cadence counters and A values". Line 625: the cold record "is rewritten only when one of these changes".
- **Ruling.** Cadence (a) counts frames sealed with a message entry of the current sending chain: DATA, DATA_RK, CHUNK and ACK. RESYNC frames and skipped entries are not counted. The count is stored in the hot record and is zero when the sending epoch changes. (Draft 1 said "with the ratchet state", which is the cold record and would have been rewritten on every frame.)
- **Cost, stated by the review and accepted.** During a Braid epoch CHUNK and ACK frames reach 32 quickly, so nearly every DATA frame of the turn holder becomes a DATA_RK (33 more bytes, line 516), and classical steps, with the late-frame losses of R7-07, come more often. The alternative, counting only frames that carry a user body, costs nothing in safety (the receiver's guards at line 737 do not test the cadence) and is the reversal.
- **Proposed wording** (line 725): "(a) it has sent 32 frames under message entries of its current sending chain (DATA, DATA_RK, CHUNK or ACK)".
- **Conformance units.** `m4-cadence-a` (with CHUNK and ACK frames); `m4-cadence-a-ignores-resync`; `m4-cadence-count-in-hot-record-zero-at-epoch-change`.
- **Changes.** None.

### R7-26 A halt: where it is stored, and what a halted or lost session does with a frame (with R7-32, MR-4)

- **Source.** M4-F4, M2-F6, M5-F13; review MR-4. **Class.** A that a halt is permanent; B for the rest. **Review verdict.** ADOPT WITH CHANGE; applied.
- **Specification text.** Line 755: "Halted | any | none | Reject; show \"re-pair in person\" | Halted". Line 894: "no frame is sent or accepted". Line 687: the hot record holds "status". Line 1035: M-10 is a send row; §13 has no row for a frame arriving at a halted session.
- **Ruling.** (i) Halted is a stored status in the session's hot record. When an arriving frame causes the halt, it is written in the commit that consumes that frame's entry, before anything else; nothing is delivered. (ii) A halt that no arriving frame caused (the third-key backstop at a SLOT, R-06 reached from a SEND, B-05 reached from a DUE) is committed on its own before any other action. (iii) If the halting commit fails, the session is Halted in RAM, M-09 applies and by R7-23 (b) the store stops until a boot; after the boot the session is not halted and the frame's entry is still held, which is safe, because nothing was delivered or sent on the strength of the frame and a second copy is judged again. (iv) A Halted or lost session contributes no entry to the tag table of §7.4: a frame for it finds no tag (M-03, silent, no AEAD trial). Its reassembler is dropped (line 979).
- **Checked.** (iv) fits line 894 and makes the outcome one that two implementers cannot produce differently. It does not depend on the answer to OQ-3 (whether a halted session's keys are also erased).
- **Proposed wording.** After line 894: "Halted is stored in the session's hot record, in the commit that consumes the halting frame's entry or, where no frame caused the halt, in a commit of its own before any other action. A Halted or lost session contributes no entry to the tag table of §7.4; a frame for it is M-03."
- **Conformance units.** `m4-halt-survives-reboot` (e5); `m4-halting-frame-not-delivered-after-reboot`; `m7-halt-without-frame-is-committed-first`; `m7-halted-session-contributes-no-tags` (e8: M-03, no AEAD trial); `m7-lost-session-contributes-no-tags`; `m7-halted-session-sends-and-accepts-nothing`.
- **Changes.** None on the wire.

### R7-32 (MR-4) A Halted or lost session on receive

Ruled as item (iv) of R7-26. Listed under its own number so that the checklist has a unit for it: `m7-halted-session-contributes-no-tags`, `m7-lost-session-contributes-no-tags`. New.

### R7-33 (MR-5) The LIMIT event

- **Source.** Review, MR-5; M4-F8 depends on it. **Class.** C for one row (Proposing/LIMIT), B for the definition. New.
- **Specification text.** Line 560: "Its maximum per chain is `2^24 - 1` (block index `j < 2^19`)". Line 731: "`LIMIT` (sending chain reaches counter 2^24 - 1)". Line 740: "Wait | LIMIT | none | Refuse to send; show \"waiting for peer\" | Wait". Line 747: "Turn | LIMIT | none | Treat cadence as met at the next SEND | Turn". Line 754: "Proposing | LIMIT | none | Refuse to send; show \"waiting for peer\" | Proposing". Line 727: the proposer repeats the proposal "in every DATA frame".
- **The gap, checked.** If LIMIT means the last entry has been used, the turn holder cannot send the DATA_RK that line 747 calls for, and a proposer cannot repeat a proposal whose earlier copies were lost; the session could never step again. With R7-01 a chain also runs out by blocks, since every fresh RESYNC skips entries. So LIMIT has to be raised while entries remain, and the reviewer's proposal does that.
- **Ruling.** LIMIT holds while the next message entry of the sending chain is in block 2^19 - 1, and it is evaluated from stored state before a frame is sealed. While it holds, an entry is used only for a DATA_RK frame carrying this party's proposal: in Turn the SEND that finds LIMIT holding is the proposal (line 747), in Proposing each SEND repeats it. Every other frame that needs a message entry is refused (M-10), in every state; so is a SEND in Turn when the RNG test has failed (R-04 is shown and nothing is sent). When no entry remains, every send is refused. No RESYNC is sealed for a block of 2^19 or more (G3); the stored last RESYNC may still be retransmitted.
- **What I add to the reviewer's proposal.** It said "user frames are refused from then on except DATA_RK of a pending or due proposal". CHUNK and ACK frames also consume entries of the last block and are refused too, so that the 32 entries are kept for the proposal. And line 754 has to change: read as written, a proposer at LIMIT refuses to send and so never repeats.
- **Reach.** A chain reaches block 2^19 - 1 only if the peer acknowledges for about 16.7 million frames without ever sending a frame under a new epoch. Not reachable in practice; ruled so that `m4-limit-forces-proposal` has a definition. Stated residual, equally unreachable: if all 32 repetitions are lost the proposer can never send again and the peer may not propose.
- **Proposed wording.** Line 731: "`LIMIT` (holds while the next message entry of the sending chain is in its last block, 2^19 - 1; while it holds, entries are used only for DATA_RK frames carrying this party's proposal)". Line 754: "Proposing | LIMIT | none | Send only DATA_RK with the same proposal while entries remain; refuse every other frame; show \"waiting for peer\" | Proposing".
- **Cost if wrong.** None in practice. **Reversal.** Restore the two lines.
- **Conformance units.** `m4-limit-holds-from-stored-position` (also after a reboot); `m4-limit-forces-proposal` (the SEND that finds LIMIT holding is the proposal); `m4-limit-proposer-still-repeats`; `m4-limit-refuses-data-chunk-ack`; `m4-limit-wait-refuses`; `m4-limit-turn-rng-failed-sends-nothing`.
- **Changes.** State-table row: Proposing/LIMIT; event definition of LIMIT. Others: no.
- **Re-review.** ADOPT WITH CHANGE, applied: LIMIT is a condition on the stored position, not an event (an event is not raised again after a reboot, and it left open whether the SEND that would use entry (2^19 - 1, 0) is DATA or the proposal); and Turn at LIMIT with the RNG test failed sends nothing (R-04 says "send DATA instead", which LIMIT refuses).

### Conformance units of part 4

- `m4-retention-across-epochs`
- `m4-retained-entries-count-toward-skipped-cap`
- `m4-retention-ends-at-64-or-next-step`
- `m4-retention-count-starts-with-first-frame-and-is-stored`
- `m4-receive-chains-within-cs-minus-1-to-plus-1`
- `m4-at-most-three-receive-chains`
- `m4-epoch-limit-no-proposal`
- `m4-epoch-limit-proposal-halts`
- `m4-no-overflow-on-epoch-u32-max`
- `m4-r04-emits-show-error`
- `m5-due-rng-failed-shows-error`
- `m5-slot-rng-failed-shows-error`
- `m4-cadence-a`
- `m4-cadence-a-ignores-resync`
- `m4-cadence-count-in-hot-record-zero-at-epoch-change`
- `m4-halt-survives-reboot`
- `m4-halting-frame-not-delivered-after-reboot`
- `m7-halt-without-frame-is-committed-first`
- `m7-halted-session-contributes-no-tags`
- `m7-lost-session-contributes-no-tags`
- `m7-halted-session-sends-and-accepts-nothing`
- `m4-limit-forces-proposal`
- `m4-limit-holds-from-stored-position`
- `m4-limit-proposer-still-repeats`
- `m4-limit-refuses-data-chunk-ack`
- `m4-limit-wait-refuses`
- `m4-limit-turn-rng-failed-sends-nothing`

## Part 5. The Braid over the chunker (§10, §11)

**Stored state this part implies.** Cold record, as lines 625 and 687 already require: the Braid state, its objects for re-emission, the authenticator keys, the Encaps1 state and the absorb queue of at most two keys. RAM only: a pending user request for healing (R7-16). `docs/spec/refs/mlkembraid.sha256` records the pinned body hash (R7-28).

### R7-13 Braid epoch wrap

- **Source.** M5-F7.
- **Class.** A, with one sentence of B.
- **Specification text.** Line 787: "Epoch wrap: the epoch is u64; Cairn halts the session before it would wrap (Braid spec §3.8)." Line 1044: "B-05 | §10.1 | Braid epoch would wrap | Halt | Session Halted".
- **Answer.** The code's saturating add reuses the epoch; B-05 must be implemented.
- **Clarification.** The two rows that increment are transition 5 (line 860) and transition 13 (line 891). The text does not say whether the other actions of that row still happen. Ruling: the test `e = 2^64 - 1` is made first; if true the row's action is replaced by the halt: no key is appended, nothing is sent, the frame's entry is consumed.
- **Proposed wording** (line 787, append): "The check is made before any other action of a transition that would increment the epoch (transitions 5 and 13)."
- **Conformance units.** `m5-epoch-wrap-halts` (e10); `m5-epoch-wrap-changes-nothing-else`.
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
- **Ruling.** Add the queue test to both rows, ordered so that no two rows match one event. In HeaderReceived, a SLOT while the queue holds two keys does nothing (no draw, no chunk, no allowance used, no error) and the state stays HeaderReceived; the next SLOT tests again. DUE is a condition, not a pulse: once the cadence is met or the user has asked for healing, it holds until transition 1 is taken (a pending user request is RAM state and need not survive a reboot). The halt on a third append stays as the fail-closed backstop. At a transition that would append a key or increment the epoch the checks are made in this order, and the first that fails decides the identifier: epoch wrap (B-05, R7-13), queue already holds two keys (R-05), then the row's own guard (B-04 at transition 5). This order is R7-35.
- **Why the halt is then unreachable between honest parties.** The ek sender's queue cannot grow between its DUE and its transition 5 (it appends only at its own transitions 5 and 7), so one key at DUE gives at most two after transition 5. The ek receiver appends only when it holds fewer than two.
- **No deadlock.** When a party holds two keys between Braid epochs both are confirmed for it (its Braid epoch advances only through transition 5 or 13, lines 860 and 891, and each confirms), so the turn holder's cadence (b) is met (line 725) and its next SEND proposes with absorb = 1, or it has proposed already and repeats "in every DATA frame" (line 727). The waiting party's acceptance guard (line 737, queue non-empty) passes. So neither side waits on a state the other cannot leave. What both wait on is one user message from the turn holder, because a proposal rides only on a DATA frame; the user who asked for healing may not be the one who can unblock it. If the turn holder never sends, healing waits and messaging continues (threat model, residual risk 3).
- **Bears on.** R4 (healing proceeds), the roadmap's Phase 1 gate "no dead session". Model: `healing_queue.pv` never pushes a third key ("Queue capacity 2. Pushing a third key fails; no schedule here pushes one"); in its schedule S_Q the second epoch's transition 7 happens with one key held, so the guard passes. No change.
- **Cost if wrong.** A Braid epoch starts later than it could. How to reverse: remove the HeaderReceived guard; the halt returns.
- **Proposed wording.** Replace line 843 and line 844, and line 873 and line 874, by these rows, and add the two sentences after the tables:

  > KeysUnsampled | DUE | the absorb queue holds two keys | None; DUE stays pending | KeysUnsampled
  > KeysUnsampled | DUE | fewer than two keys; RNG test passed | Braid transition 1: KeyGen; HDR object = header and MacHdr; start emitting HDR(e) | KeysSampled
  > KeysUnsampled | DUE | fewer than two keys; RNG test failed | Show error; DUE stays pending | KeysUnsampled
  > HeaderReceived | SLOT | the absorb queue holds two keys | None (nothing sent, no allowance used) | HeaderReceived
  > HeaderReceived | SLOT | fewer than two keys; RNG test passed | Transition 7 (as line 873) | Ct1Sampled
  > HeaderReceived | SLOT | fewer than two keys; RNG test failed | Show error | HeaderReceived
  >
  > DUE is a condition, not a pulse: once the cadence is met or the user has asked, it holds until transition 1 is taken. At a transition that would append a key or increment the epoch the checks are made in this order, and the first that fails decides the identifier: epoch wrap (B-05), queue already holds two keys (R-05), then the row's own guard.

  The 2026-11-20 row: "R-05 | §9.1, §10.3 | An append to an absorb queue that already holds two keys | Drop; halt | Session Halted".
- **Conformance units.** `m5-no-new-epoch-at-queue-length-two` (e12); `m5-due-stays-pending-at-queue-length-two`; `m5-transition-7-waits-at-queue-length-two`; `m5-queue-two-and-rng-failed-shows-no-error`; `m5-lost-absorbing-proposal-does-not-halt` (the sequence above); `m5-third-key-halts-before-any-change` (e12b); `m5-halt-order-at-transition-5`; `m5-transition-7-with-full-queue-is-none-not-halt`. `m5-third-key-halts-before-any-change` uses a test hook to place a third key, since no input reaches it.
- **Changes.** State-table rows: lines 843, 844, 873, 874 replaced by six rows in §10.3. Failure row: R-05 as already proposed. Frame byte, label: no.
- **Draft 2.** Review verdict ADOPT WITH CHANGE. Three defects checked and accepted: with the RNG test failed and two keys queued, draft 1's new "None" row and the existing "Show error" row (lines 844, 874) both matched; a one-time user request for healing arriving at queue length two had no defined fate; three halts can apply at `C*(CT2,e)` and the identifier depended on an unstated order. The rows are the reviewer's, with the actions of transition 1 written out.
- **Re-review.** ADOPT WITH CHANGE, applied: the unit `m5-halt-order-at-transition-7` could not be written (at transition 7 the epoch is not incremented, lines 873 and 891, so B-05 does not apply, and with the new guard row a full queue yields "None", so R-05 is not reachable there by any input) and is replaced. The six rows were found to partition both events with no gap.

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
- **Ruling.** Order of classification: (1) header checks C-01, C-02, C-03, C-04 and C-06, in that order; (2) the §10 state: an event with its own row is handled by the row, and a Late event with its own row is C-08 with the re-ACK; every other event is "Other", B-01, not pushed; (3) for a pushed chunk, C-05 and C-07 from the reassembler, and a duplicate of a chunk already held is C-08 without effect. A reassembler error is never reported as B-01.
- **Cost if wrong.** A diagnostic label. Reverse freely.
- **Conformance units.** One unit per row C-01 to C-08 and B-01 with the identifier asserted; `m5-late-without-row-is-b01`.
- **Changes.** None (the rows keep their text).
- **Draft 2.** Review verdict ADOPT WITH CHANGE: draft 1 listed C-05 both before and after the state routing. Checked against line 1049: C-05 compares with a partial object, which exists only for an object the state expects, so it can only come after the routing; a chunk of an unexpected object is B-01. The reviewer also checked that narrowing C-08 loses no re-ACK that liveness needs.

### R7-28 Pinning the Braid specification text

- **Source.** `docs/sessions/2026-11-21-maintainer-takeover.md`, 11:20 entry; M5-F17. **Class.** C, Sources paragraph only. **Review verdict.** ADOPT WITH CHANGE; the defect is accepted, the fix differs in one respect.
- **Specification text.** Line 7: the page hash and the text hash of the 2026-11-18 fetch, and the steps (decode as UTF-8; delete `<script>` and `<style>` elements; delete remaining tags; unescape character references; hash as UTF-8).
- **The defect in draft 1's procedure.** It cut the body by lines. The reviewer applied it to the Internet Archive's copy of 2026-09-07, whose markup has almost no line breaks, and it found no body. Accepted.
- **Ruling.** The body is defined by heading text, with all whitespace removed first. Procedure: apply the steps of line 7; delete every character matched by Python 3.11 `\s`, that is `re.sub(r'\s', '', text)` on the decoded text; the body starts at the first occurrence of `TheML-KEMBraidProtocolRevision1` (the title heading followed by the revision heading) and ends immediately before the last occurrence of `5.Acknowledgements` (the document's last numbered heading; its first occurrence is in the table of contents); hash as UTF-8. The start and end strings must each be found, and the start must occur exactly once, or the procedure fails.
- **Why the end differs from the reviewer's.** The reviewer ended the body before `WanttogetinvolvedwithSignal?`. That string is a heading of the site's footer, not of the document, so the pin would again depend on the site. Ending at the document's own last heading covers sections 1 to 4 (everything normative, and the "IPR" section) and leaves out the acknowledgements and the reference list, which Cairn does not build from.
- **Values, for the copy saved on 2026-11-21** (`stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html`, 76,498 bytes): body as ruled, 35,513 characters, SHA-256 `e1b4914c5d33d48f4ca1d2fb81ec26b3edb67e356d85389d6759b363d80273cc` (computed by the analyst and reproduced by the re-review with its own script on the saved copy and on the archived copy of 2026-09-07, which gives the same 35,513 characters and the same hash). For comparison, the reviewer's wider body (to the footer heading), 38,128 characters, SHA-256 `dca5733b2958897e15de7caf2834b57269d621f341b85b664af22d90d822ef11`, which I reproduced on the same copy and which the reviewer found equal on the archived copy of 2026-09-07. The body ends with "4.IPRThisdocumentisherebyplacedinthepublicdomain."
- **To do before it is recorded.** A second person repeats the archive comparison with the ruled procedure (the reviewer's comparison was one fetch, not kept). Create `docs/spec/refs/mlkembraid.sha256` with the URL, fetch date, revision line, the body hash and the procedure. Committing the body text beside it is a publishing choice for the owner; the page's section 4 removes the licence question, not the choice.
- **Proposed wording** (line 7, after the text hash): "Revision 7: the whole-page text hash is not stable, because it covers the site's navigation and footer; the pin is the hash of the specification body from its title heading to its last numbered heading with whitespace removed, recorded with its procedure in `docs/spec/refs/mlkembraid.sha256`."
- **Conformance units.** A gate line that recomputes the body hash from the committed text or the saved page; `m5-braid-info-strings-match-pinned-text`.
- **Changes.** None to the protocol.
- **Re-review.** ADOPT, with one clause added to the procedure (applied above): the page contains U+00A0, which the Unicode pattern removes and the ASCII pattern does not; it lies outside the body, so both give the same hash today, and the clause keeps that from mattering. The second-person condition is met for the hash; the archived copy was fetched by the same reviewer both times and is not kept.

### R7-35 (MR-7) Order of halts at one event

Ruled inside R7-16: epoch wrap (B-05), then a queue that already holds two keys (R-05), then the row's own guard. Listed under its own number for the checklist: `m5-halt-order-at-transition-5`, `m5-transition-7-with-full-queue-is-none-not-halt` (the order at transition 7 cannot be reached by any input: B-05 does not apply there and a full queue gives "None"). New.

### Conformance units of part 5

- `m5-epoch-wrap-halts`
- `m5-epoch-wrap-changes-nothing-else`
- `m5-transition-7-only-at-slot`
- `m5-header-received-retries-after-rng-failure`
- `m5-no-new-epoch-at-queue-length-two`
- `m5-due-stays-pending-at-queue-length-two`
- `m5-transition-7-waits-at-queue-length-two`
- `m5-queue-two-and-rng-failed-shows-no-error`
- `m5-lost-absorbing-proposal-does-not-halt`
- `m5-third-key-halts-before-any-change`
- `m5-halt-order-at-transition-5`
- `m5-transition-7-with-full-queue-is-none-not-halt`
- `m5-chunk-payload-length-rule`
- `m5-late-without-row-is-b01`
- `m5-braid-info-strings-match-pinned-text`

Named above and not to be written: `m5-halt-order-at-transition-7`.

## Owner decisions pending

Each question is in plain language; the default is what is built until he answers.

### R7-09 Which late-arrival key is thrown away

When the store of late-arrival keys is full and one more arrives, the specification says the oldest key is thrown away. If the arriving key is itself the oldest, the specification's words and its stated reason say the arriving key is the one not kept. The code instead keeps the arriving key and throws away a newer one, and an existing test, which is protected from change, checks exactly that. Neither behaviour is unsafe. May the protected test `skipped_evicts_lowest_counter_of_oldest_epoch` in `crates/cairn-core/tests/epoch0.rs` be replaced so that the code can follow the specification?

Default built meanwhile: the code's present behaviour (one of the 64 held entries is evicted, then the newcomer is kept), as the protected test asserts. Both behaviours are safe for R3, R5 and R9.

### R7-20 What happens to a conversation the node cannot read

Sometimes a node will find at start-up that it cannot read the stored state of one conversation. The conversation is then unusable and the two people must pair again in person. Should the node at that moment also destroy what is left of that conversation's keys by itself, or keep them until the user deletes the conversation? Destroying is tidier and leaves nothing for someone who later opens the device. Keeping costs nothing in security that we can show, and it means that if the cause was a software fault or one bad read, a corrected build or the next start-up can still open the conversation. Three separate answers are needed: is "lost" final the first time it is seen, or only if it is seen again at the next start-up; is the material destroyed automatically when nothing can be read; and when the record can be read but not understood.

Default built meanwhile: a lost session sends and accepts nothing and contributes no tags; its row stays and is shown as lost; nothing is destroyed until DELETE_SESSION or a replacing pairing; a record with an unknown `version` byte is unavailable, not lost; lost is determined again at every boot and nothing is written because of it.

### R7-21 What happens when the list of conversations cannot be read

The node keeps one small list of all its conversations. If that list cannot be read at start-up while the conversations themselves are still there, the node cannot safely guess the list back. Should it then erase everything and start empty, which means pairing again in person with every contact, or should it stop and wait until the user explicitly tells it to erase? Waiting needs a new command from the phone to the node, or a button gesture, which does not exist yet; until one exists, a node in this state stays unusable until it is erased from a computer. The same question applies when the list can be read but not understood.

Default built meanwhile: only when every session record slot reads as erased or destroyed is everything destroyed and a new global record created (an interrupted first format). In every other case the node sends and accepts nothing, shows the error, destroys nothing and tries again at the next boot.

### R7-34 Pairing again with a contact when the node is full

A node can hold 64 conversations. When it is full and the user pairs again with someone already in the list, the old conversation must stay until the new one is confirmed, and there is no room for both. Should the node refuse and ask the user to delete a conversation first, or should it keep one spare place reserved for this case? Refusing is simpler and is what will be built for now. If the user deletes the old conversation to make room and the new pairing then fails, he has neither; the spare place avoids that.

Default built meanwhile: refuse at PEER_OK in WaitPeer, as a pairing failure (P-12).

### OQ-3 Erasing the keys of a halted conversation

Owner. Default to build: keep, contribute no tags (R7-26). The reviewer would erase chains, resync keys, ratchet and Braid secrets and the queue in the halting commit and keep fingerprints and status, since Halted is permanent (line 755). Question for the owner: a conversation that has been halted can never be used again; should the node erase its keys at once, which leaves nothing to find on the device and nothing to examine afterwards, or keep them until the user deletes the conversation?

### OQ-7 The 33 bytes of R7-11

Owner, product. Option 1 is built and is reversible without a wire change. With the largest frames of lines 992 to 995 the body limit is 179 bytes on Meshtastic and 128 on MeshCore, against 212 and 161 without the ruling.

## Interaction notes

- **G3 with G7 and G8.** One block per fresh RESYNC; a capped sender seals one only with news under (c), (e) or (f); a boot seals none while capped. The reviewer's dead session needs fifteen boot RESYNCs in the headroom and gets none (W3).
- **G9 with G12.** A reply is F only while the peer can still open F: nothing sealed since (sender side) and k kept until a message frame at or after its block (receiver side). The two conditions are the same fact seen from the two ends.
- **G8 with line 585.** The deferred boot RESYNC is what puts the first message after a release inside the peer's look-ahead when the peer's b was one block behind.
- **G11 with R7-05 and R7-07.** The RESYNC that G11 causes is opened through the window of the peer's ahead chain, which exists because ahead chains are live.
- **G4 with G9.** "F.flags equals the present state" never forces a fresh RESYNC on a capped sender that has a capped announcement, so it spends no headroom.
- **R7-16 with R7-13 and R7-26.** One order of checks at a transition that appends a key or increments the epoch; a halt with no frame gets its own commit.
- **R7-19 with R7-23 (b) and R7-34.** Creation only at an unlisted index; a failed commit is never retried at the same generation, so two different keys for one generation cannot come from a retry; a replacement at 64 sessions has no index and is refused by default.
- **R7-20, R7-21 with R7-22.** With the non-destructive defaults nothing is destroyed automatically except an interrupted first format, and read errors never lead to destruction.
- **R7-25 with R7-07.** More steps mean more retention boundaries; cost only.
- **R7-33 with G3 and R7-12.** No RESYNC and no block key past block 2^19 - 1; the last block is kept for the proposal; at classical epoch 2^32 - 1 no proposal is made at all, so a chain at LIMIT there ends in "re-pair in person".
- **R7-37 with G2 and G7.** The core reports capped from stored state at boot and holds no message, so W1 to W5's "queued messages" are messages the caller holds and offers again on release.
- **R7-21 with R7-22.** The automated wipe needs every read to succeed and every session record slot to read as erased or destroyed; wrong reads show slots as neither and block it.
- **G5 (one RESYNC for several rules) with G8.** A boot RESYNC that is due and a reply under rule (f) are one frame.

## Provenance

"D1" is draft 1, "R1" the first review, "D2" draft 2, "R2" the re-review.

| ID | D1 | R1 | D2 | R2 | Here |
|---|---|---|---|---|---|
| R7-01 | ruled | adopt with change | changed as reviewed | adopt with change | D2 + R2 amendment |
| R7-02 | ruled | reject | changed differently | adopt with change | D2 + R2 amendment |
| R7-03 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-04 | ruled | adopt | carried | not in scope | D1 |
| R7-05 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-06 | ruled | adopt with change | changed as reviewed | adopt with change | D2 + R2 amendment |
| R7-07 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-08 | ruled | adopt | carried | not in scope | D1 |
| R7-09 | ruled, needs a human | needs owner | carried | needs owner | D1; owner |
| R7-10 | ruled | adopt | carried | not in scope | D1 |
| R7-11 | ruled | adopt | carried | not in scope | D1 |
| R7-12 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-13 | ruled | adopt | carried | not in scope | D1 |
| R7-14 | ruled | adopt | carried | not in scope | D1 |
| R7-15 | ruled | adopt | carried | not in scope | D1 |
| R7-16 | ruled | adopt with change | changed as reviewed | adopt with change | D2 + R2 amendment |
| R7-17 | ruled | adopt | carried | not in scope | D1 |
| R7-18 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-19 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-20 | ruled | needs owner | owner decision, default | needs owner, note | D2 + R2 note; owner |
| R7-21 | ruled | needs owner | part ruled, rest owner | adopt with change | D2 + R2 amendment; owner |
| R7-22 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-23 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-24 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-25 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-26 | ruled | adopt with change | changed as reviewed | adopt | D2 |
| R7-27 | ruled | adopt | carried | not in scope | D1 |
| R7-28 | ruled | adopt with change | changed differently | adopt, one clause | D2 + R2 clause |
| R7-29 | none | MR-1 | new | adopt | D2 |
| R7-30 | none | MR-2 | new | adopt | D2 |
| R7-31 | open question OQ-1 | MR-3 | new | adopt | D2 |
| R7-32 | none | MR-4 | new, inside R7-26 | read only | D2 |
| R7-33 | none | MR-5 | new | adopt with change | D2 + R2 amendment |
| R7-34 | none | MR-6 | new, owner | needs owner, notes | D2 + R2 notes; owner |
| R7-35 | none | MR-7 | new, inside R7-16 | read only | D2 + R2 unit change |
| R7-36 | none | MR-8 | new | read only | D2 |
| R7-37 | none | none | none | raised as a gap | new here, reviewed 2026-11-21: adopt with change (`stages/03_verify/output/r7_37_review.md`) |

## Findings of the five verdicts that need no ruling

Each is settled by the quoted line; the corrections after the table take precedence over its rows.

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

Corrections and additions.

- M4-F8 (LIMIT and the queue not wired): the wiring is settled by lines 740, 747, 754 and 723, but what LIMIT means needed a ruling, R7-33.
- M2-F6 and M5-F13 (a halted session accepts frames; partial halt): settled by lines 755 and 894 for "nothing is accepted"; the identifier and the tag table needed a ruling, R7-26 (iv).
- M3-F7 row: its last sentence ("The kept entry may be stored as its block number") is a ruling and is now in G1.
- M3-F14 is no longer answered by line 606: see R7-03.
- Findings that draft 1 named in neither list, none of which needs a specification ruling: M2-F9 (audit hook), M2-F14 (public key accessors, a non-constant-time comparison), M3-F21 (missing conformance tests), M4-F12 (transient copies of secrets), M5-F15 (weak tests), M5-F16 (no oracle, cadence and allowances not built: lines 907, 924 and 936 say what to build), M5-F18 (layout and interface), M5-F19 (test helper exported), M5-F22 (documentation). M5-F21 (after a halt the decapsulation key and Encaps1 state stay in memory) is the Braid half of OQ-3.

## Open questions that are not owner decisions

- **Braid text between 2026-11-18 and 2026-11-21.** The archived copy of 2026-09-07 and the saved copy of 2026-11-21 give the same body hash under R7-28's procedure. A change and a revert in between is the only remaining possibility.
- **Forged absorb flag.** Unchanged from the ruling of 2026-11-20: naming the Braid epoch in the proposal would detect diverging queues; it is a wire change with its own model run.
- **The store-wide stop of R7-23 (b).** One failing sector stops every session until a reboot; whether it can be narrowed to one record has not been analysed.
- **The half-read pairing-link record and Ed25519 strictness.** For the revision 7 text; not from the five verdicts.
- **Liveness of the §7.6 rule set.** Rests on a hand argument and on the reviewer's scratch model (one epoch, random walks, not kept) until `m3-cap-liveness-exhaustive-small`, `m3-cap-liveness-trace-replay` and `m3-cap-liveness-across-step` pass against the implementation.

## Objections for the controller

I have no objection to the substance of any amendment; each was applied as written. The following are for the controller to confirm.

1. **Cost of "the boot RESYNC is sealed when the session is loaded" (R7-01).** Applied. A node with 64 sessions then seals and transmits up to 64 RESYNC frames at every boot, each costing one block of its chain, whether or not anyone is about to send. The re-review notes the block cost and bounds it by G7; it does not mention the airtime. On a duty-cycled carrier (line 1016) a boot loop becomes a burst of 64 frames per boot. The alternative reading (seal at the first send) puts nothing on the air for idle sessions. Not changed here.
2. **Consequential edits not spelled out by the re-review**, made so that the file agrees with itself:
   - R7-33's proposed wording for line 731 now says "holds while" instead of "enters", to match the amended ruling; its unit `m4-limit-raised-on-entering-last-block` is renamed `m4-limit-holds-from-stored-position`, and `m4-limit-turn-rng-failed-sends-nothing` is added.
   - New unit names for amended behaviour: `m3-rule-g-retransmits-once-per-peer-resync`, `m3-boot-resync-sealed-at-load`, `m3-one-resync-serves-several-rules`, `m1-lost-is-determined-again-at-every-boot`. The re-review's unnamed "second unit" for trace replay is named `m3-cap-liveness-trace-replay`.
   - The sentence "one fresh RESYNC satisfies them all" is placed in G5 and in R7-02's proposed wording.
   - W1 steps 4 and 5 are reworded so that neither asserts b = 241 for both delivery orders.
   - The paragraph "What this is and is not" no longer proposes a cap of 3 blocks; it records why that value is wrong and points to the unit specification.
   - R7-21's proposed specification wording repeats the amended condition.
3. **R7-37 was reviewed on 2026-11-21 and adopted with change** (`stages/03_verify/output/r7_37_review.md`); the ruling, reason, cost, proposed wording and units above are the review's replacement texts. It moves a duty to the holder, a layer of the node, that line 603's words "queues outgoing messages" could be read as placing in the core; the review's rule (v) governs what a holder without storage may show after a reboot or a halt. The review also asks for a sentence change in the threat model and for the rebuild plan to retire `NodeConfig::max_queued` and `CoreError::QueueFull`; neither is done in this file.

## Rulings of P=QP

### R7-C7 A RESYNC overtaken by data of its own block (adopts proposal C7; 2026-11-25, maintainer, owner-delegated, reversible)

**Ruling.** Line 604 is read with w = max(b, r + 1) in place of "one more than the larger of b and the last RESYNC block it accepted", where b is the receive block of the chain and r the last RESYNC block accepted from the peer in that chain (r = 0 when none). The tag of `resync_entry(b)` is therefore held until a RESYNC at block b is accepted. Nothing else in §7.6 changes.

**What accepting a late RESYNC(j) with j = b must and must not do.**

1. It changes no message position: b, the next expected entry of block b, the look-ahead blocks and the skipped keys stay as they were. No erased message key is derived again.
2. Its acknowledgement fields act only where they are ahead of what the receiver already acted on. A report older than one already applied is accepted as a frame (its entry is used once and its plaintext is not delivered twice) and changes nothing. A report equal to one already applied moves no acknowledgement position (it is idempotent), and the reply rules still act on it; only a strictly older report is ignored by them (amended 2026-11-26 for C7O-8; corrected the same day: the first amendment said an equal report changes nothing, which would switch rule (g) off in the usual case and is not what the review asked).
3. Rule (g) and the other reply rules act on its acknowledgement fields only where item 2 lets them act (amended 2026-11-26 after the slice review, M7S-4: this holds for every accepted RESYNC, not only the late one at block b; a reply rule never acts on a report strictly older than one already acted on), that is where they are ahead of the report already acted on; the reply limiter still bounds them. A report of an older epoch, while the sender has acknowledged a block above 0 in the current one, counts as block 0 under G11, as before; that can only make rule (g) fire, never suppress it. (Amended 2026-11-26: the first wording let rule (g) act on an older report, against item 2; found by the oracle writer. Within one chain a late RESYNC(b) carries the newest report, so it acts in the usual case; an older report arises only across receive chains.)
4. After it is accepted, r = b and w = b + 1, so the entry is not recognised again except as the kept entry of line 604 (a byte-identical retransmission).
5. A RESYNC delayed beyond its own block (j < b) is still not recognised. That case is unchanged.

**Why.** Proposal C7 (`docs/spec/proposals/v0.4-simplification.md`): with the line as written, a channel that only reorders can hold a sender at its cap. It is the cause the M7 review gave for the one failing acceptance conversation (seed 4008, M7-F1, M7R-6). The `overtaken` classification in `cairn-accept` counted such conversations instead of failing them, and the review of the M7 fixes showed it can also count planted faults (M7FR-3). With this ruling the classification is removed: every conversation either delivers or is a violation.

**Cost.** One more 4-byte tag per live chain (§7.4 counts), and line 604's bound on rebuilding the window becomes 257 Expand calls plus the kept entry, in place of 256 (amended 2026-11-26). No new secret is held: `RSK` is already held for the epoch. A late RESYNC makes the sender's view of the receiver older than it could be; item 2 keeps that from moving anything backwards.

**Units (conformance, oracle written before the code by a session that does not implement):** `c7-resync-after-data-of-its-block-is-accepted`, `c7-late-resync-moves-no-position`, `c7-older-report-changes-nothing`, `c7-late-resync-plaintext-delivered-once`, `c7-resync-before-its-block-is-recognised-once`, `c7-resync-later-than-its-block-is-not-recognised`, `c7-late-resync-after-reboot`, `c7-two-carriers-interleaved-deliver`, `c7-capped-sender-recovers-under-swap`. The M3 liveness search gains a reorder move: because the M3 search files are frozen under `ORACLE_m3`, it is a new search beside them (`conformance/tests/c7/search.rs`, unit `c7_cap_liveness_reorder_small`) that reuses the M3 model read-only.

**Oracle review (2026-11-26, `stages/03_verify/output/c7_oracle_review.md`, ACCEPT WITH CHANGES) and how it is applied.** The frozen M3 units that encode line 604 as written are *adjusted*, not retired, because R7-C7 is a recorded ruling that changes their expected behaviour (owner's grant of 2026-11-22): `m3/model.rs` takes the new window, so `m3-cap-liveness-trace-replay` keeps checking real sessions against the model (C7O-2); `m3-window-bounds` and `m3-window-stops-at-last-block` keep their checks of the top at 2^19 - 1, the b + 256 jump, M-03 at b + 257 and rule (c) at 256 (C7O-3); `m3-jump-walk-bound` becomes window + 2 (C7O-4); `m3-reply-after-message-frame-is-fresh` keeps its G9 check (C7O-5). `ORACLE_m3` is re-frozen with this ruling as the reason. A unit is added for item 3 (rule (g) does not act on an older report, C7O-1); the build needs a rule (g) gate in `session/window.rs` as well as the receiver change. `cairn-accept` gains a test that seed 4008 delivers under `--strict`, and the planted-fault checks stay (C7O-6). The older-report unit stays as a defensive unit whose state is set through the codec (C7O-7). The search covers epoch 0 and pure functions only (C7O-9).

**Reversal.** Restore "one more than the larger of b and r" and the classification.

**Status.** Adopted for P=QP ahead of the cryptographer's answer (owner instruction of 2026-11-25, `decisions.md`). The question stays in `docs/review-packet.md`. v0.3 is not edited; specification v0.4 carries the line.

### R7-C8 Authenticated per-session capabilities (U5, finding F3; adopted 2026-11-27, maintainer, owner-delegated, reversible)

Design: `stages/00_design/output/u5_capabilities_design.md` (round 3); draft text `docs/spec-drafts/v0.4/capabilities.md` (§7.8); oracle `ORACLE_c8` = `336f4c4` (`stages/02_build/loop/c8/`). Oracle rounds 1 and 2 were reviewed by a separate AI session (`stages/03_verify/output/c8_oracle_review.md`, ACCEPT WITH CHANGES both times, findings C8O-1 to C8O-25). Round 3 applied the second review's findings and has not been re-reviewed. **Owner items:** see the end of this ruling.

**Ruling.** For P=QP, ahead of specification v0.4, full sessions follow `docs/spec-drafts/v0.4/capabilities.md` (§7.8). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Envelope.** In a full session every DATA body and every non-empty DATA_RK body is `app_type || content`, inside the ciphertext. 0x00 is a user message (content at least 1 byte; empty is M-06) and is delivered as its content; 0x01 is a capability statement and is never delivered; any other type is K-07. An object §11 delivers to the user is an application message too. The legacy epoch-0 path (`test-hooks`) keeps v0.3 bodies. Line 494's "user message body" and §7.4 step 7's "deliver the body" are amended for full sessions. The envelope checks and K-rows run at §7.4 step 6, before any §9 row.
2. **Exchange gate (mixed builds).** A full session sends no user message until the peer has acknowledged one of its statements, and delivers none from a peer whose statement it has never accepted; either is K-09 (a refused send changes nothing; a refused message is dropped, counted and shown). A build without the envelope never states, so nothing it sends is delivered and nothing is sent to it. Residue: a body of that build that is itself a valid statement (draft K5). No frozen derivation changes; binding a revision into the pairing root is an option for the owner in v0.4 (design section 3a).
3. **Statement.** 18 bytes: version 0x01, flags (bit 0 `wants_ack`), generation u32 (1 to 2^32 - 1), ack_generation u32, max_frame u16, max_body u16, chunk_payload u8, fragmentation u8 (bit 0 required), features u16. Checks in the draft's order: version first (K-02 at any length), then length, flags, generation 0 and ranges (K-01), then fragmentation bit 0 (K-02).
4. **Limits.** A sender obeys `min(own profile, peer's accepted statement)`. The floor, the lower bound of every valid statement, is fixed at 182-byte frames, a 128-byte body field and chunk payload 155 (copied from v0.3 line 993, file SHA-256 `24c5da1c...a894`). The largest user body is `min(max_frame - 54, peer max_body) - 1`. Line 504 and R7-11's sender limit are amended accordingly for full sessions. A longer body is `BodyTooLong` with nothing changed.
5. **Order and rollback.** A statement is accepted only if its generation is above the accepted one, or equal with identical capability fields (a resend, which changes no capability). Older or conflicting is K-03. An acknowledgement above the own generation (K-06) moves the own generation to that value + 1, restates it at the next tick and is shown once; `acked` is set to that value, so the gate opens and the restatement stays owed; its fields are judged as any statement's; at 2^32 - 1 it is K-08. Refusals deliver nothing, change no capability state, acknowledge nothing and are not answered; the entry is erased as for M-06.
6. **Exchange.** Statements leave only at `Node::tick`. A session states generation 1 at creation; restates with a higher generation when its profile changes at load (K-08 at 2^32 - 1); sends the statement at its first tick that may send a message frame (a Pending R sends none), resends it while unacknowledged every `caps_resend_gap_ms` (60 s, doubling to 1 h, RAM), at once after a K-04 or K-05 while owed, and answers an accepted statement with `wants_ack` at the next tick.
7. **Receiver.** A frame longer than the own `max_frame` whose tag is held is K-04: no trial, entries kept, counted, shown once per session until a frame of it is accepted; it is not authenticated and its text must not blame the peer; with no held tag it stays silent (M-03). A full-session receiver refuses a body above its own `max_body` (K-05); this amends R7-11's last sentence for full sessions only. No K-row sends anything on air.
8. **Store.** Own generation and capabilities, the peer's generation and capabilities, and `acked` are hot-record state, committed before any frame carrying them is released. The §8 record version 0x01 and the store's hot envelope version are unchanged; the core codec version becomes 3, without migration (U7-S1 (b)). Sessions stored by an earlier build show `SessionLost` after the upgrade and are re-paired in person; this departs from U7-S1 (a) for the core codec version, as the controller accepted.
9. **Statuses.** The node shows every K-row as `Status::Capability(id)`. K-rows stay outside `FailureId` until a specification revision adds them to §13.
10. **Over the open pairing link (round 3).** While the §12 fast link framing is in force on the pairing link over which a session was paired, every frame `Node::tick` releases for that session is also output on the link as a §12 record, the same sealed frame as by carrier, as the wiring already does for the hello. Statements still leave only at `tick`; the install outputs keep the hello alone; no pairing flight, derivation, label or frame size changes; the peer gets each frame twice and the second copy finds no tag (M-03, silent). So two devices left connected can finish the exchange before the carrier is used. If the users part early, the exchange continues by carrier. Line 428's guidance to the phones is not changed.
11. **Impossible stored state (round 3, C8O-20).** A stored own generation of 0, or `acked` above the own generation, cannot arise. It is S-02 at the codec, so `Session::load` refuses the session as it refuses any unparseable hot record (draft §7.8.7).

**Why.** F3: with v0.3's local check, a fast-link sender and a LoRa receiver lose every long message with no trace. The statement makes the receiver's limits known to the sender inside the authenticated session, the approach of ruling 4 of 2026-11-25 keeps it out of the frame types, the floor keeps every statement deliverable, and the exchange gate keeps builds that would misread each other from exchanging a user message.

**Cost.** One byte of every user body (the largest Meshtastic user body becomes 178 bytes after the exchange, MeshCore 127; no user body moves before the exchange). One 40-byte DATA frame per side per session after pairing and after each profile change, plus resends while unacknowledged. 28 bytes of hot record. No user message moves in the first ticks after pairing, until the statements are exchanged. Every session stored by an earlier build is lost at the upgrade and re-paired. Two devices on different statement versions exchange no user message. Behaviour that every full-session test can see changes: the F0, M4b and C9 oracle files were adjusted under the owner's grant of 2026-11-22, and the build adjusted the other tests (`stages/02_build/loop/c8/build_adjustments.md`).

**C9 adjustment (recorded 2026-11-27).** For the outbox of R7-C9, K-09 is a wait, not a failure: a body queued before the exchange stays queued, is shown waiting once, counts no attempt and goes out at the first pump after the exchange. The outbox's largest body is `max_frame - 21 - 33 - 1` (178 on Meshtastic). A body longer than the peer's exchanged limit is refused at `accept` (`BodyTooLong`, nothing written); one that became too long after it was queued is committed not sent (`TooLong`) and blocks nothing behind it. `ORACLE_c9` was re-frozen at `ebcbf8f` (23 units, was 21); that re-freeze has not been reviewed. Detail: `stages/00_design/output/u6_outbox_design.md`, "R7-C8 adjustment (2026-11-27)".

**Units (conformance, oracle written before the code by a session that does not implement):** the twenty-five units of the design note's section 12 and the API target `c8_api.rs` (five tests). The build session reports that all pass; the build has no independent review yet.

**Reversal.** Drop the envelope, the statement and the gate; restore the local `profile.max_frame` check and the silent oversize return. The oracle's units are retired with the ruling, and the F0, M4b and C9 adjustments are reverted. Reversing after the build costs the core codec version (3 back to 2), a second re-pairing of every device, and the adjusted tests.

**Owner items.** The design note marks one item "Needs owner": binding the envelope revision into the pairing root (v0.4 §6.3 with `ctx = u8(mode) || u8(revision)`). It would close the K5 residue and fail a mixed pairing before either device saves a session, but it changes `K_conf`, `S_0` and `B_init` for every pairing, the pinned test `pairing_derive::components_in_the_spec_order_and_keys_from_rk0`, and possibly the section 16 vectors, the models and `conformance-pairing`. It is not part of this ruling. The design note also names, as an option for the owner in v0.4, changing line 428's phone guidance so that the phones wait for the exchange as well as for "paired"; that would amend frozen text. The departure from U7-S1 (a) for the core codec version is the controller's acceptance, recorded in item 8.

**Status.** Adopted 2026-11-27 by the maintainer under the owner's delegation, ahead of the human cryptographer's answer; reversible. The question stays in `docs/review-packet.md`. The frozen v0.3 text is not edited; specification v0.4 carries the text. Built on branch `pqp/c8-build`, merged into `P=QP` by pull request 56 on 2026-11-28. Merged ahead of its review, then reviewed on 2026-11-28 by a separate AI session (`stages/03_verify/output/c8_build_review.md`): PASS WITH FIXES, no defect found in the code; 0 critical, 0 high, 1 medium, 11 low; 79 hand mutants, 61 killed by the existing tests, 4 equivalent, 5 more killed by probes the review added, 9 still surviving as low-rated test gaps. **Cost measured by that review (C8B-1):** when two users part right after pairing and the carrier loses 40% of frames, 12 of 50 conversations (independent loss) and 9 of 50 (bursty) still had sends refused with K-09 when the lossless drain began, about 24 and 18 refused sends per conversation on average and at most 109. The outbox holds such a message; a direct `Node::send` refuses it. Whether to change the resend schedule while the gate is shut is open: it trades airtime for the delay, and is measured against the airtime budget in U11 before any rule changes.

### R7-C9 The persistent outbox (U6)

Design: `stages/00_design/output/u6_outbox_design.md` (round 2); oracle `ORACLE_c9` = `de0e8cd`, reviewed in `stages/03_verify/output/c9_oracle_review.md` (round 1 ACCEPT WITH CHANGES; delta review of round 2 ACCEPT WITH CHANGES, its findings C9O-10 to C9O-13 go to the build). **Owner items:** the limitation of item 7 (bodies readable from a seized device while queued, not sent or unavailable) and the order of item 9.

**R7-C9 Where queued messages live, and how a message is sent once (adopts the U6 design, round 2; maintainer, owner-delegated, reversible; recorded 2026-11-26).**

1. **Holder.** `cairn-delivery`'s `Outbox` is the holder of R7-37 for every message the application gives it. It keeps messages in storage that survives a power loss, so R7-37 (v)'s first branch applies: it may show a kept message as waiting after a reboot.
2. **Region.** The outbox keeps its entries in a flash region of its own, separate from the node's state store, and runs `cairn_store::Store` there unchanged. Specification §8 governs the node's state store only (line 619, line 623). The outbox region is not session state, so the frozen text is not edited and nothing is added to the node's records (line 634). The outbox's plaintext encodings (section 6 of `stages/00_design/output/u6_outbox_design.md`) are version `0x01` of the outbox format, behind the region marker `cairn-outbox`. The platform sizes the region for `capacity` (section 4); an undersized region refuses with nothing lost.
3. **Commit before asking the core (O1).** A body is offered to `Node::send` only from an entry whose create commit has returned; `accept` returns the message id only after it.
4. **Commit before release (O2), for bodies.** A message frame (DATA, DATA_RK) the core released for an entry is handed to the platform only after the commit that records the entry as sealed with those frames has returned. If that commit fails, the message frames are dropped; the send's RESYNC frames, which carry no body and which the core committed, are handed to the platform, so a held boot RESYNC is never dropped.
5. **Once to the core, then byte-identical.** The outbox offers an entry to the core only while it is queued. After the seal it re-releases the stored frames byte-identically, once per open, while the entry's own session is served, until the platform reports them carried, and never asks the core again for that entry. No body is delivered twice and no entry is used twice: every re-released message frame finds no tag (line 581, M2 line 613); a re-released RESYNC may be accepted again and carries no body and moves no position back. No identifier is sent on air.
6. **Bounds and backoff.** At most `capacity` entries (at most 64) and `per_peer` per peer. A full outbox refuses with an explicit error and writes nothing; nothing accepted is evicted. Attempts and next retry are RAM state (precedent: line 606, reply limiter); the backoff doubles from `retry_base_ms` up to `retry_max_ms`, one hour by default, for a refused send and for a seal refused without poisoning alike; a wait on the cap or on an unavailable session counts no attempt. The core spends one entry per allowed offer and none between offers.
7. **Erasure, retention and exposure.** A body is stored only in a cold record of the region. It is unrecoverable from the region once the entry is sealed, cancelled, carried or expired, by the destruction of the wrapping keys that open it (line 672, line 688); after a power loss inside an erase, by the next boot's step 3 (line 680). A not-sent entry is erased at `not_sent_retention_ms` of the node's clock (default 72 hours) and shown expired; a clock that went back counts as expired (erasure wins). R10 is applied to message bodies. **Limitation, the owner's to accept:** the bodies of queued and not-sent messages are on flash, readable by a holder of the device until they are sealed, expire or are cancelled, and for one boot after a power loss inside an erase; a writer of the region can roll an entry back and have one message delivered twice (no key or counter reuse). The same exposure lasts as long as a session stays unavailable, and on a region filled beyond the sizing rule, where expiry and `cancel` cannot commit (C9O-11). Proposed text for `docs/pq-claims.md` (P10) and the threat model: `stages/00_design/output/u6_outbox_design.md` section 12.
8. **Entropy and heap.** `Node` gives the holder six narrow store calls that draw from its checked source (`holder_boot`, `holder_format`, `holder_commit_table`, `holder_create`, `holder_delete`, `holder_id`), each refusing while the RNG test has failed. No reference to the source leaves `node.rs`; `CheckedEntropy::new` stays there alone. The outbox's heap scan is new tests in `conformance/tests/m2_heap_scan.rs`; no `unsafe` is added and the exception of `CLAUDE.md` is not widened.
9. **Order after a boot (owner item).** The platform hands the frames `Outbox::open` returns to the carrier before the node's boot outputs. This departs from the words of line 602 rule (a) ("before any other frame"): the literal order cannot be followed per chain with the current core, which holds later sessions' boot RESYNCs and offers no query for them, and it can strand a recovered message whose block needed its own stored RESYNC. Both orders deliver at most once (tested). The owner's alternative: a read-only `Node` query "is a boot RESYNC still held for this peer", which would let the platform follow the literal order (delta review, item 4).
10. **Not sent.** A message held for a session that is deleted or replaced (another `th`), or that is halted, is shown not sent, kept (a queued one with its body, a sealed one with its frames only) until it expires or the application cancels it, and never offered or released to another session. A session that is listed but not served at a boot (a read error) is unavailable, not gone: its entries wait, and nothing is erased or shown not sent.

**Cost.** Two flash regions and two key rings on the device, sized in Phase 3. One create, one seal and one erase commit per message on the outbox region, beside the core's commit: about three record programs and three key-slot programs more per message than today, and one more when a message becomes not sent. While the node's RNG test fails, the outbox neither opens nor accepts. Waiting and not-sent bodies are readable from a seized device for the times of item 7. A message whose recovered frame comes too late for the receiver's window is lost, not duplicated. Six new public methods on `Node`.

**Reversal.** Drop the ruling and the crate. R7-37 (vi) applies again: `Node::send` returns the refusal and the application holds the message. Items 2 and 7 can be reversed alone by moving the entries into a store of another design, with the same section 5 obligations. Item 9 alone by delivering in the other order (tested safe), at the liveness cost of O-3. The retention of item 7 alone by setting `not_sent_retention_ms` to `u64::MAX`, at the exposure cost of section 7.

**Units.** The twenty-one C9 units of section 10, oracle written before the code by a session that does not implement, reviewed once (`stages/03_verify/output/c9_oracle_review.md`) and revised in round 2 (`stages/02_build/loop/c9/`).

### R7-C10 The mailbox layer's labels and cell envelope (Stage 1, findings S1D-1 and S1D-16; adopted 2026-11-28, maintainer, owner-delegated, reversible)

**Ruling.** For P=QP, ahead of specification v0.4, the mailbox layer (`cairn-mailbox`) may use the six labels and the cell envelope below, as `docs/spec-drafts/v0.4/internet-slice.md` §3 gives them. The frozen v0.3 text is not edited; v0.4 registers the labels (ruling proposal P1). This ruling covers only what plan units S1-U1a and S1-U1 need: S1-U1a needs no label and no envelope; S1-U1 needs the six labels and the cell. Every other label and rule of the draft (control messages, the state digest, the link, rotation, the mailbox region) stays a proposal.

1. **Labels.** Used only inside the mailbox layer, never by the core:

   | Label | Use | Purpose |
   |---|---|---|
   | `cairn/v1/mbx/send-cap` | HKDF info (Expand) | `send_cap` from `queue_secret` |
   | `cairn/v1/mbx/envelope` | HKDF info (Expand) | `k_env` from `queue_secret` |
   | `cairn/v1/mbx/cell-nonce` | HKDF info (Expand) | `k_nonce` from `queue_secret` |
   | `cairn/v1/mbx/send-verifier` | SHA-256 domain | `send_verifier` from `send_cap` |
   | `cairn/v1/mbx/recv-verifier` | SHA-256 domain | `recv_verifier` from `recv_cap` |
   | `cairn/v1/mbx/cell-aad` | AEAD associated-data domain | the cell's AAD |

2. **The prefix argument, corrected.** v0.3 line 69 requires that within each use no label is a prefix of another. Within HKDF info, `send-cap`, `envelope` and `cell-nonce` are not prefixes of one another; within SHA-256 domains, `send-verifier` and `recv-verifier` are not. Across uses, none of the six is a prefix of another either (round 1's AAD domain `cairn/v1/mbx/cell` was a prefix of `cairn/v1/mbx/cell-nonce`, and is renamed `cell-aad`). None is a prefix of a v0.3 label, and no v0.3 label is a prefix of one (`cairn/v1/msg`, the nearest, differs at its tenth character). Round 1's draft argued that a combiner label and Expand labels could share a prefix because they were "different functions"; that was wrong, since v0.3 §4.2 ends `Combine` with `HKDF-Expand(PRK, label, 32)`, so a combiner label is also an HKDF info. That correction concerns the link's labels (P1), not these six; none of these six is a combiner label. Round 1's single verifier domain `cap-verifier` is split in two, so a value can never verify as both a send and a receive capability.
3. **Derivations.** `send_cap`, `k_env` and `k_nonce` are each `Expand(queue_secret, info, 32)` with the info of item 1 (Expand of v0.3 §1, HKDF-SHA-256); `queue_secret` is 32 bytes drawn by the recipient and used for no other purpose. `send_verifier = SHA-256("cairn/v1/mbx/send-verifier" || send_cap)`; `recv_verifier = SHA-256("cairn/v1/mbx/recv-verifier" || recv_cap)`, where `recv_cap` is 32 bytes drawn by the recipient independently and never sent to the peer. Both inputs after the label are of fixed length.
4. **Cell.** Exactly `cell_len` bytes: `nonce` (12 bytes) `= HMAC(k_nonce, LP(frame))`, first 12 bytes; the AES-256-GCM-SIV ciphertext of the plaintext under `k_env` and that nonce, without its tag (`cell_len - 28` bytes); the 16-byte tag. Sizes: v0.3 line 48 (RFC 8452 §6 and §5), line 49 (HMAC-SHA-256 output 32 bytes, of which 12 are used). Plaintext: `frame_len` u16, then one §7 frame of 21 to `cell_len - 30` bytes, then zero bytes to `cell_len - 28` in all.
5. **AAD.** `"cairn/v1/mbx/cell-aad" || send_id || u16(cell_len)`, with the queue's 16-byte `send_id` (assigned by the relay at CREATE) and its `cell_len`. Nothing in it changes when the same queue is announced again at another generation (S1D-1: round 1 bound the announcing generation, so after an own rollback every cell failed and was deleted). Binding `send_id` keeps what the round-1 AAD gave, a cell cannot be moved into another queue that shares its `queue_secret`, since two queues never share one (fresh at M1, never reused) and their `send_id` values are drawn independently.
6. **Deterministic.** The same frame sealed into the same queue gives the same cell, byte for byte; the relay stores it once (deduplication by SHA-256 digest of the cell). What the relay learns from this: that a put repeats an earlier one.
7. **Open, in this order.** Length not `cell_len`: E-01. AEAD-Open fails: E-02. `frame_len` below 21 or above `cell_len - 30`, or a padding byte not zero: E-03. Every E-row deletes the cell at the relay and delivers nothing. Otherwise the frame goes to the core's carrier entry point.
8. **Cell length.** `cell_len` is at least 212 (30 bytes of overhead plus the C8 floor `max_frame` 182, capabilities.md §7.8.3) and, for a queue a node creates, at least its own profile `max_frame` + 30, so every frame its peer may seal for it fits a cell (draft §6.2). A sender seals a frame into a queue only if it fits.

**Why.** S1D-16: v0.3 line 69 forbids a label outside its registry, and S1-U1's codec uses six new ones; as R7-C8 preceded the C8 build, a recorded ruling should precede this one. S1D-1: the round-1 AAD lost every message after a re-announcement; the AAD of item 5 binds the queue, not the generation. The separate verifier domains and the renamed AAD domain remove the two prefix and sharing points the review found.

**Cost.** Thirty bytes of every cell (nonce 12, length 2, tag 16) and padding to `cell_len`. Six labels outside v0.3's registry until v0.4 registers them. One HMAC per sealed frame. The relay sees that a put repeats an earlier one.

**Units (oracle written before the code by a session that does not implement, plan S1-U1):** cell known answers at `cell_len` 212 and one larger value, with AES-256-GCM-SIV values from the system OpenSSL through a committed `python3.11` script (vector-generation tool only) and HKDF, HMAC and SHA-256 from `python3.11`; round trip; E-01, E-02 for every flipped byte and for a cell sealed under another `send_id` or `cell_len`, E-03; determinism; cells of one queue open whatever generation announced it; verifier separation (a `send_cap` presented as a `recv_cap` is NOQUEUE).

**Reversal.** Drop the six labels and the envelope from `cairn-mailbox`; nothing in the core or in a stored record depends on them. Cells already at a relay become unreadable, which loses only experimental test traffic (nothing is deployed).

**Status.** Adopted 2026-11-28 by the maintainer under the owner's delegation, ahead of the human cryptographer's answer; reversible. Proposed by the Stage 1 design session in round 2 of the draft, after the draft review (`stages/03_verify/output/s1_draft_review.md`, PASS WITH FIXES); round 2 has not been re-reviewed. Not reviewed by a human cryptographer: the deterministic nonce under AES-256-GCM-SIV is open question C2, and three values from one `queue_secret` is C3 (design note `stages/00_design/output/s1_internet_slice_design.md`). v0.3 is not edited. Nothing is built against this ruling yet.

### R7-C11 Receipt-durable delivery (S1A-1 and the S1 measurement; adopted 2026-11-28, maintainer, owner-delegated, reversible)

**Ruling.** For P=QP, ahead of specification v0.4, a node with the inbox switched on follows `docs/spec-drafts/v0.4/inbox.md` (§8.6). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Same commit.** In a full session, a received user body (application type 0x00, its content) within the byte budget is added to the session's hot record after every decision row of §7.4, R7-C8 and §9 has passed, and is committed in the receipt's own commit. The held body is part of the receipt's undo point: a receipt whose commit did not return, refused or failed, leaves the session's held body as it was and releases nothing in that call; boot decides from the generation it loads.
2. **Release and id.** The body is output as `Output::Received { peer, id, body }` after that commit, and again by every boot that loads a record holding it, after that boot's commits returned. The id is `th || dir || u32 epoch || u32 counter` (41 bytes) of the entry that opened it; it is never sent on any carrier.
3. **The platform's signal.** The platform stores a released body durably, then calls `Node::kept(id)`, which commits nothing and marks the held body in RAM if, and only if, a loaded session holds a body under that id. The platform recognises a repeated id as the same message and signals again; it remembers durably at least the last released id of each session.
4. **Removal.** No commit removes a body before its mark; every commit and every boot of that session carries it until then. After the mark, the body is removed by the session's next commit, or at the latest by a hot commit the node makes at the next `tick`, for a session in any state except one halted in RAM, whose body waits for the reboot. The mark is lost at a reboot; the boot releases the body again.
5. **One body, refused while unmarked.** A record holds at most one body. While a session holds an unmarked body, a frame whose tag it holds is refused for that session before any trial (row H-05: kept, nothing committed, shown once), after K-04; other sessions holding the tag are tried as today. There is no capacity setting and no acknowledgement commit. The inbox is a rule of its own: R7-37 (i) concerns outgoing bodies.
6. **Budget.** A body is held only if it fits `record_plaintext_bytes - hot_bound() - 11` (default 11,932 - 10,317 - 11 = 1,604 bytes: every LoRa body), checked before the receipt commit; `record_plaintext_bytes` excludes the 73 bytes of record frame and hot envelope. A body above it keeps today's behaviour (`Output::Deliver`, not held, counted and shown once per session).
7. **Encoding.** The codec and `hot_bound()` are unchanged. A record holding a body is wrapped outside the codec: tag 0x83, epoch, counter, len (1 to 65,480), content, then the unchanged version-3 bytes. The mark is not stored. Decoding never depends on the running configuration; a configuration change never loses a session or a body.
8. **Amended for nodes with the inbox on:** §7.4 step 7 (line 579) "deliver the body" reads "add the body to the session's record in the receipt commit; release it with its id after that commit"; §7.4 gains row H-05 after the tag lookup and K-04; M2 (line 613) reads "releases at most one body per id, and may release it again under that id until it is removed"; line 624 adds the held body to the hot record; boot (lines 676 to 682) gains a last step releasing every held body. Line 687 holds at the default budget. No label, frame, size, derivation, key schedule, record version, codec version or vector changes.
9. **Opt-in and the client.** `NodeConfig::inbox`, default `None`, keeps today's behaviour; the product build switches it on; legacy sessions keep today's behaviour. The mailbox client stores and signals each released body before it offers the next cell.
10. **Checker.** With the inbox on, `cairn-accept` judges deliveries by `(th, dir, epoch, counter)`, adds `AcceptedLost`, `ReleasedAfterRemoval`, `IdConflict`, `RemovedBeforeKept` and `UnkeptTried`, models the platform's durable store with its own cut point, and decides held cells by acceptance, release or the receiver's would-open answer; the in-doubt class remains only for bodies above the budget.

**Why.** S1A-1 and the S1 measurement (228 of 43,204 messages lost across 1,499 injected power losses on `internet-basic`, all at the receipt commit's last step): the entry is consumed durably while the body exists only in RAM. Putting the body in the same commit makes "entry consumed" and "body durable" one fact of one record, by the §8 commit's existing one-loadable-generation property. Removing it only after the platform says it stored it closes the loss the delta review found in round 2 (INB-20), and makes the cost of a platform that does not say so a visible stall of one session instead of a silent loss.

**Cost.**
- **Plaintext at rest.** Each accepted, held message is on the flash under wrapping keys on the same flash, at most one per session at one time. It stays from its receipt until the platform's signal plus the session's next commit or the next tick: **no time bound if the platform never signals**. It stays until the next boot after a cut in the removing commit, a check-failing old slot or a halt in RAM, and with no bound for a session that does not load (P11, residual risk 12). Its erasure relies on the slot destroy on the device.
- **Stall.** While a body is unmarked the session refuses every frame. On the mailbox the cells wait at the relay, the sender sees QUOTA and its outbox fills (nothing lost within the relay's retention). On LoRa the refused frames are lost, and frames sent after the signal are lost too until a RESYNC lands.
- **Flash.** Up to one extra hot commit per held message. Each commit of a session holding a body writes 11 + n more bytes. At the default budget every hot record stays within line 687's 11,932. On a fast link bodies above 1,604 bytes are not held and are lost at a cut as today.
- **Platform duties.** The platform must store durably, deduplicate by id and signal. The mailbox client must do so between offers.
- **Other.** A residue cell after a cut at the receipt's last step is later reported to the user as expired although delivered (unless O-7). A downgrade makes a session holding a body unusable on the older build until the upgrade.

**Units (conformance, oracle written before the code by a session that does not implement, deep tier):** the thirty-three units of section 11.1.

**Reversal.** Switch `NodeConfig::inbox` off. No new body is held. A body already held is still released at boot, still stalls its session until signalled (D-13), and is removed after the signal, and the records return to plain version-3 bytes. Removing the code afterwards costs only records still wrapped and the I-U1 to I-U3 units, retired with the ruling. The checker returns to the in-doubt class.

**Status.** Adopted 2026-11-28 by the maintainer under the owner's delegation, after the owner approved designing it the same day; ahead of the human cryptographer's answer; reversible. The design was reviewed twice by a separate AI session (`stages/03_verify/output/inbox_design_review.md`: PASS WITH FIXES, then ACCEPT WITH CHANGES on round 2); round 3, which applies that second review and the controller's ruling on INB-20 (the platform's signal), has not been re-reviewed: its check is folded into the review of the oracle and of the build. Nothing is built against this ruling yet. v0.3 is not edited.

**Owner items:** O-1 (product on; default off), O-2 (P11 and residual risk 12, including no time bound without the signal), O-3 (a maximum tick interval), O-4 (the fast-link budget), O-5 (the LoRa loss while unmarked), O-6 (deletion with an unmarked body), O-7 (the residue cell), O-8 (F0 confirmation), O-12 (the plan's keep-and-signal step), O-13 (holding several messages, section 13, not in this ruling). Cryptographer: C-1 to C-4.

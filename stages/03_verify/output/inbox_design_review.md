# Review of the persistent inbox design (R7-C11, draft §8.6)

**Verdict: PASS WITH FIXES** (interim: tasks 1 to 3 written; tasks 4 to 10 follow in the next commit of this file).

**What was reviewed.** Branch `pqp/inbox-design` at `22864eb`: `stages/00_design/output/inbox_design.md` (the note) and `docs/spec-drafts/v0.4/inbox.md` (the draft). "Line N" is line N of the frozen `docs/spec/cairn-wire-v0.3.md`; its SHA-256 was checked and is `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`, as the note says. Code is cited as `file:line` on that tip. Nothing was compiled or run (the disk is nearly full); every statement about behaviour is from reading the code and the text, and every figure marked "computed" is this review's arithmetic.

**Who reviewed.** A separate AI session that did not write the design. It is not a cryptographer and certifies nothing. It reports misuse and wrong claims it can show from the text and the code.

## Task 1. The central claim, walked against the store code

The note's claim: the §8 commit leaves one loadable generation at every power-loss point (line 674), so a body sealed in the same hot record as the consumed entry makes "entry consumed" and "body durable" one fact.

**Result: the claim holds against the store code** for every cut of the receipt, the ack, the boot and two receipts in a row. No cut was found after which a body is lost, released under two ids, or released after its acknowledgement (rollback of the flash, P7, aside). The losses and exposures found are outside the walk: a session that does not load at the next boot (INB-1, INB-2), and the length of time an old key or a lost session's record can still open a body (INB-6).

What the walk relies on in the code:

- `Store::commit_session` (`crates/cairn-store/src/commit.rs:311` to `:426`): `locate` reads the ring and requires the superseded slot to be present and valid (`:942` to `:970`; a missing one is `Io` with nothing written, which still poisons, `poison_from` `:135`); then `program_key` (step 1); the cold record if one is passed (step 2); the hot record into `from.record_slot.other()` (step 3, `:396`); then `destroy_generation` (step 4, `:411`). RAM (`self.sessions`) changes only after step 4 returned (`:414`).
- `destroy_generation` (`:1037` to `:1047`) destroys every slot that **decodes as valid** with that record id and generation, reading the ring again after each destroy (`destroy_slots`, `:1057` to `:1080`). The ring read is the read-twice read (`wipe.rs:51` to `:75`).
- Boot (README "Boot"; line 678 to 682): the valid generations are tried from the highest down and the first whose record opens is loaded; the boot commit is H+1; lower and invalid slots are destroyed only after it.
- The core undo: `receive_mode` restores the snapshot on any error after the frame opened (`receive.rs:157` to `:162`); `commit_and_release` releases nothing on `Err` (`session/commit.rs:172` to `:194`).

Notation: g is the generation loaded before the receipt; "valid" is a slot whose check matches; "plain" is a cut before the mutation took effect; "torn" is the half-written case of `MemMedium::fail_at(n, true)`.

### 1a. Receipt of a user message (DATA, 3 mutations; DATA_RK adds the cold record)

| Step (code) | Cut | On the medium | Boot loads | Entry | Body after boot | Verdict |
|---|---|---|---|---|---|---|
| `locate` (read only) | power, or `Io` read | nothing written | g | held | none; frame acceptable again | no loss (nothing durable) |
| m0 `program_key` slot g+1 (with any reclaim copies the medium makes inside the call) | plain | slot g+1 absent | g | held | none | no loss |
| m0 | torn | slot g+1 fails its check (invalid) | g; slot g+1 destroyed at boot step 2 | held | none | no loss |
| DATA_RK only: cold record into the other cold slot | plain or torn | slot g+1 valid; hot record g names the old cold slot, untouched (line 674) | g | held; ratchet old | none | no loss |
| m1 hot record g+1 into the slot not holding g | plain or torn | slot g+1 valid, record g+1 does not open; record g intact (the write goes to the other slot) | g (highest valid key whose record opens) | held | none | no loss |
| m1 complete, cut before m2 | — | slots g and g+1 valid, both records open | g+1 | consumed | body, id | released at boot; no loss |
| m2 `destroy_generation` of slot g | plain, torn, or `Io` with power on | slot g intact, partly zeroed (invalid) or zero | g+1 | consumed | body, id | released at boot (after the reboot that poisoning requires); no loss; nothing released in the failed call |
| after the call returned | — | g+1 | g+1 | consumed | body, id | released in the call and at each boot until acked; same id |

For DATA_RK the emission commit that follows (m4 to m7 in the s1a sweep) carries the body too, because the body is hot state; a cut there loads g+1 or g+2, both with the body. A failed emission commit does not withdraw the in-call release (today's `m3_failed_emission_commit_still_delivers_body`), and the body is durable.

### 1b. Acknowledgement commit (a0 slot g'+1, a1 hot record without the entries, a2 destroy slot g')

| Step | Cut | Boot loads | Released after boot | Body openable from a dump | Verdict |
|---|---|---|---|---|---|
| `locate` | power or `Io` | g' | yes, same id | yes (not acked) | correct: I-02 |
| a0 | plain or torn | g' | yes, same id | yes | correct |
| a1 | plain or torn | g' | yes, same id | yes | correct |
| a1 complete, cut before a2 | — | g'+1 | no | **yes, until the next boot's step 2 completes**: slot g' is valid and record g' (with the body) is intact in the other slot | stated (note 5.5 table, draft §8.6.6) |
| a2 | plain or torn | g'+1 | no | until the next boot completes (a partly zeroed slot is invalid and destroyed only by boot) | stated |
| a2 `Io`, power on | g'+1 after the reboot | no | until the reboot's boot completes | the API said "nothing acknowledged" (I-02) yet the entries are gone after the reboot: harmless only because 5.4 makes the application keep the body before it acks; state it in I-02 |
| a2 returned, but slot g' **failed its check twice** at that read | g'+1 | no | **until the next boot**, which may be weeks: `destroy_generation` matches only slots that decode as valid (`commit.rs:1042` to `:1044`), so a slot whose check bytes are damaged and whose key bytes are intact is not destroyed, and the commit returns `Ok` | **not stated** (INB-6 d). Narrow: `locate` saw the slot valid at the start of the same commit; pre-existing store property |

**The superseded record's plaintext copy.** Every generation from the receipt to the one before the ack holds the body. Each such record stays as ciphertext in its record slot until that slot is reused two commits later (`from.record_slot.other()`), and on ESP32 flash possibly after that as well (review F1). It opens only under its own key, and at any time only the loaded generation's key is live, plus the superseded one during a commit. So after an ack the old record opens until a2 returns, or until the next boot completes after a cut at a2, or (corner above) until the next boot. The note states the first two. All of it rests on the slot destroy really destroying, which §8 line 684 and §15 leave unverified on the ESP32-S3; until the inbox that property protected keys, now it protects message plaintext directly (INB-6 c).

### 1c. A boot that releases waiting bodies and is itself cut

| Point | Next boot loads | Released | Verdict |
|---|---|---|---|
| During the scan (reads only) | same G | same bodies, same ids | correct |
| Boot commit, slot H+1 programmed, record not (or torn) | same G (every valid slot is searched, line 678 r3) | same | correct |
| Boot commit complete, during the destroy of lower slots | H+1, same content | same | correct |
| After all boot commits, before or after the release, before the application kept the bodies | H+1 or a later boot generation | same bodies, same ids | correct: redelivery by id |
| The session's boot commit fails without a power loss (S-04), or one of its record reads fails | the session is out of service for this boot | **none this boot**; at the first boot that serves it | correct, but contradicts I3's "at the latest at the next boot" (INB-13) |
| The session is lost at this boot (S-01, S-02) | not loaded | **never**, unless a later boot loads it; the material stays until a delete (R7-20), bodies included | a lost session's bodies are neither released nor bounded in exposure (INB-1, INB-6 e) |

Release happens only after the boot commits returned (draft §8.6.3 item 4), so no release is made from a generation that a later cut could supersede by an older one.

### 1d. Two receipts in a row, the first not acknowledged

X waits in g+1; the receipt of Y commits g+1 to g+2.

| Cut in Y's receipt | Boot loads | Released | Verdict |
|---|---|---|---|
| m0, cold (DATA_RK), m1 | g+1 | X again (same id); Y's entry held, frame acceptable again | correct |
| m1 complete, m2, `Io` at m2 | g+2 | X and Y | correct |
| After return | g+2 | X and Y until acked | correct |
| An ack of X interleaved (ack g+2 to g+3 removing X, then Y's receipt) | g+2, g+3 or g+4 by cut | the set of the loaded generation; never X after the ack commit's a2 returned | correct |

**Ids under cuts.** A frame opens only under the entry it was sealed with, and that entry's (epoch, counter) is fixed by the tag table position (`position_of`, `receive.rs:286` and `:454`). A frame accepted, lost in a cut at m0 or m1, and accepted again is accepted under the same entry and gives the same id and the same plaintext. No walk gives two ids for one body. The direction problem of INB-7 is a different case (two bodies, one id, across the two sides of a session).

## Task 2. Record size and write cost

### 2a. The cost table re-derived

Every figure was recomputed from the cited lines (line 484: 21; line 516: 33; lines 992 to 995 and `profile.rs`: 233, 182, 465, 65535; C8 `max_body = max_frame - 54`).

| Profile | max_body | Largest content | `1 + cap x (10 + content)` | Note | Match |
|---|---|---|---|---|---|
| Meshtastic | 179 | 178 | 1 + 4 x 188 = 753 | 753 | yes |
| MeshCore | 128 | 127 | 1 + 4 x 137 = 549 | 549 | yes |
| Reticulum | 411 | 410 | 1 + 4 x 420 = 1,681 | 1,681 | yes |
| Fast link | 65,481 | 65,480 | 1 + 1 x 65,490 = 65,491 | 65,491 | yes |
| §11 object | — | 15,936 | 10 + 15,936 = 15,946 | 15,946 | yes |

Mismatches and omissions:

1. **The first entry costs 11 bytes plus the content, not 10.** An empty inbox writes no section (version 3), so the first entry adds the count byte too (note 3.A "Flash work", "grows by the entry (10 bytes plus the content)"; R7-C11 "Cost").
2. **The base is the specification's bound, not the code's.** The note adds to line 687's 11,932. The code's version-3 fullest hot record is **10,317 bytes** (computed from the constants in `codec/hot.rs:26` to `:73`, `caps.rs:299`, `resync.rs:120`, and the same sum `conformance/tests/f0/codec.rs:613` to `:633` makes; `f0-hot-bound-fullest` pins `hot_bound()` to it). With the inbox: Meshtastic 11,070, MeshCore 10,866, **Reticulum 11,998, above line 687's 11,932**, fast link 75,808. So line 687 must be amended for Reticulum even at the default capacity, which the note does propose in general but its "Size" paragraph presents as growth inside an existing bound.
3. **A record of that size must fit the platform's record slot, and nothing checks it.** The store has no size limit of its own (`MemMedium::write_record` stores any length, `mem.rs:673`); a real medium refuses a record larger than its slot with `Io`, which poisons the store (`crates/cairn-store/tests/u7_power.rs:562` to `:620`, verdict test 12). The `Medium` trait (`medium.rs:204` to `:300`) has no call that tells the core the slot size, so the core cannot refuse before writing. See INB-2 for what this does.
4. **Flash space for the fast-link figure is not counted.** The note says "such a device's hot record slots must hold about 77 KB while a body waits". Slots are sized in advance, not while a body waits: two record slots per session, 64 sessions, about 77.5 KB each (75,808 or 77,423 plus the 46-byte hot envelope, README "Plaintext encodings", plus the 27-byte record frame, line 639) is about 9.9 MB of record slots for hot records alone (computed). The note gives no flash budget for it.

### 2b. Power-loss window and wear

- **Window.** The power-loss window of every commit of that session is the time to program its hot record. It grows with the record. On a fast link a waiting body makes every commit of the session rewrite about 75 KB in place of about 10 KB: roughly seven times the program and erase work per commit (computed ratio; no time is measured). §8's own redesign trigger (status paragraph of §8: a commit longer than the shortest interval at which the node must accept frames) and "Whether rewriting up to about 12 KB per frame is feasible ... is a Phase 3 measurement" (line 687) were set for 12 KB. The note does not say that the inbox moves the figure under test from 12 KB to about 77 KB.
- **Wear per received message.** Today: one hot commit per accepted frame. With the inbox and one ack per message: two hot commits (receipt and ack), each rewriting the whole record (about 10 KB on LoRa profiles), one more slot program and one more destroy. That doubles the record programs on the receive path. Batching acks reduces it, but at capacity 1 (fast link) there is nothing to batch. Every send or RESYNC commit of the session while a body waits also rewrites the body. The note lists the extra commit but not in §8's wear terms (line 692, "Wear").

### 2c. Capacity 1 on a fast link with a mailbox page

The fetch cycle (plan `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`, lines 50 to 57) offers every frame of a page in one cycle and repeats passes while a pass made at least one frame `Accepted`. At capacity 1:

1. The first user cell of the page is `Accepted`; the inbox is full.
2. Every later cell of the page, user, statement or RESYNC alike, is I-01: `Kept`.
3. The next pass offers them again; none is accepted; the cycle ends.
4. The next poll fetches the whole page again from `after_seq` 0. One message moves per poll, plus one ack commit, unless the coordinator calls `Node::ack` between two offers of one cycle.

Neither the note nor the plan says the coordinator acknowledges inside the cycle. Workable only if it does, and then every message costs two 75 KB commits. Not workable as written (INB-16).

## Task 3. Liveness under a full inbox

Row I-01 refuses every frame with a held tag of a full session before any trial (note 5.5; draft §8.6.5). Nothing the session holds changes: b, the look-ahead, the skipped keys, r, A, the ratchet and the capability state are frozen.

### 3a. Case by case

| Case | What happens while full | After the ack | Deadlock or permanent desync? |
|---|---|---|---|
| A capped peer waiting for a RESYNC answer (§7.6 send cap, rule (f)) | Its flagged RESYNC and every retransmission are refused; no reply; it stays capped and shows "waiting for peer" | The next retransmission (at the carrier's pacing, 60 s by default) is accepted (its block is at most A + 255, A at most the receiver's b, inside the window up to b + 256); reply rule (f) answers; the cap lifts | No. Delay equal to the application's ack delay plus one pacing interval |
| R7-C8 exchange | Statements and their acknowledgements from the peer are refused; an owed own statement keeps being resent (60 s doubling to 1 h) and its ack never lands. Before the first exchange the inbox cannot be full (K-09 lets no user body in) | The next resend lands | No. Airtime spent on resends while full |
| Classical ratchet | A proposal (DATA_RK) from the peer is refused; the proposer stays Proposing and keeps sending in the old epoch. LIMIT is 2^24 - 1 frames (line 731), far beyond the cap of 240 blocks, so the cap binds first | The next DATA_RK lands | No |
| Halts | A frame that would halt the session is refused, so the halt is deferred | It is processed | No; nothing is accepted meanwhile, so the deferral releases nothing |
| R7-C7 window | b and r are frozen, so w = max(b, r + 1) and the window b + 256 do not move; a late RESYNC(b) is still recognised later | Recognised | No |
| **LoRa, frames refused and never seen again** | Each refused frame is lost (the outbox emits a sealed frame once per open, R7-C9 item 5). The sender keeps advancing. Once it is beyond block b + 1 its later message frames are outside the look-ahead (line 585) | **The frames sent after the ack are M-03 too**, until a RESYNC lands: by the sender's rule (g) after a RESYNC of the receiver (which the receiver sends under rule (b) only when it starts a block of its own), by the sender's reboot, or by the sender reaching its cap after 240 blocks (7,680 frames) and retransmitting | No permanent desync: §7.6 claims (1) to (3) treat this as loss. But it is a **loss amplifier**: losses continue after the ack, and the sender is never told (INB-3) |
| **Mailbox client** | Refused cells are `Kept`; the client never deletes on `Kept`; each fetch re-offers them at no AEAD cost (I-01 runs before the trial); the relay's quota for that queue fills; the sender's PUT gets QUOTA (Q-03, shown once to the sender); the sender's entry is sealed and not carried, so it waits with **no time bound** (R7-C9 T13 expires only `NotSent` entries; `u6_outbox_design.md` line 78) until `per_peer` (8) blocks new `accept`s; kept cells that outlive the relay's `retention_s` are erased and counted in `expired_total`, shown to the recipient (Q-07) | Progress resumes in sequence order; nothing is lost that is still at the relay | No deadlock. Losses happen at the relay's retention, shown to the recipient. The note says the opposite (INB-4) |
| Reporting | The receiver shows `InboxFull` once per session until an ack, with no count of refused frames; the sender sees QUOTA on the mailbox and nothing on LoRa | — | — |

**One more liveness case the note does not list: a body the application cannot process.** A body that makes the application crash is released again at every boot and on every pull. If the application acknowledges only after processing, it boot-loops on that body, and the only way out is deleting the session (INB-14).

### 3b. I-01 against O-4

O-4: try the frame and refuse only user bodies after the trial, with nothing committed (the entry is kept and the state rolled back, as today's "refusal after AEAD-Open that the session rolled back", `node.rs:138`).

- **What O-4 lets move.** Statements, RESYNCs, DATA_RK without a body and ratchet steps are accepted while full. A RESYNC with j' > b + 1 turns the unused entries of the old blocks b and b+1 into skipped keys and evicts the oldest beyond 64 (line 586, line 605). A ratchet step starts a new epoch, and the previous epoch's chain is retained only until 64 frames are accepted in the new one or a further epoch begins (line 590). Either can destroy the entry of a refused frame. On the mailbox, that frame's kept cell can then never be opened: a message lost by the inbox's own refusal.
- **What I-01 guarantees.** No entry, key or window of the session changes while it is full, so every refused frame stays openable, and on the mailbox nothing is lost while the cell is at the relay.
- **Fail closed.** The fail-closed rule here is "never consume or evict an entry whose body is not durable". **I-01 is the fail-closed choice**; O-4 is the choice that keeps the control plane alive. The evidence is lines 586, 590 and 605.
- **But on LoRa the freeze protects nothing.** A refused LoRa frame is gone whether or not its entry is kept, so I-01 there only costs liveness (the capped peer, the statements, the post-ack M-03 run of 3a). A carrier-aware rule is possible: the frame type is in clear and authenticated as AAD (line 486), so a RESYNC (type 0x05, which carries no body) could be let through when its block does not move b (j' at most b + 1, which evicts nothing), without any trial on DATA frames. That is an owner decision; the note's argument that "telling a user body from a statement needs the AEAD" is right for statements but not for RESYNC frames.

**Answer to task 3.** No deadlock and no permanent desynchronisation was found: every stopped exchange resumes once the application acknowledges, by the existing §7.6 machinery. The cost is a delay on the mailbox and a systematic, unreported loss on LoRa that continues after the ack until a RESYNC lands. I-01 is the fail-closed rule; O-4 is not, because it lets RESYNCs and ratchet steps evict the entries of refused frames.

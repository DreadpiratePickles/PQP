# Review of the persistent inbox design (R7-C11, draft §8.6)

**Verdict: PASS WITH FIXES.** The central claim holds against the store code: no cut of the receipt, the ack, the boot or two receipts in a row loses a body, gives it two ids or releases it after its ack. Two High findings must change before any test is written: the decoding rule turns a configuration change into a lost session (INB-1), and nothing keeps a hot record within the platform's record slot, whose overflow poisons the whole store (INB-2). 0 critical, 2 high, 8 medium, 8 low.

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
| The session's boot commit fails without a power loss (S-04), or one of its record reads fails | the session is out of service for this boot | **none this boot**; at the first boot that serves it | correct, but contradicts I3's "at the latest at the next boot" (INB-16) |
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

Neither the note nor the plan says the coordinator acknowledges inside the cycle. Workable only if it does, and then every message costs two 75 KB commits. Not workable as written (INB-8).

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

**One more liveness case the note does not list: a body the application cannot process.** A body that makes the application crash is released again at every boot and on every pull. If the application acknowledges only after processing, it boot-loops on that body, and the only way out is deleting the session (INB-17).

### 3b. I-01 against O-4

O-4: try the frame and refuse only user bodies after the trial, with nothing committed (the entry is kept and the state rolled back, as today's "refusal after AEAD-Open that the session rolled back", `node.rs:138`).

- **What O-4 lets move.** Statements, RESYNCs, DATA_RK without a body and ratchet steps are accepted while full. A RESYNC with j' > b + 1 turns the unused entries of the old blocks b and b+1 into skipped keys and evicts the oldest beyond 64 (line 586, line 605). A ratchet step starts a new epoch, and the previous epoch's chain is retained only until 64 frames are accepted in the new one or a further epoch begins (line 590). Either can destroy the entry of a refused frame. On the mailbox, that frame's kept cell can then never be opened: a message lost by the inbox's own refusal.
- **What I-01 guarantees.** No entry, key or window of the session changes while it is full, so every refused frame stays openable, and on the mailbox nothing is lost while the cell is at the relay.
- **Fail closed.** The fail-closed rule here is "never consume or evict an entry whose body is not durable". **I-01 is the fail-closed choice**; O-4 is the choice that keeps the control plane alive. The evidence is lines 586, 590 and 605.
- **But on LoRa the freeze protects nothing.** A refused LoRa frame is gone whether or not its entry is kept, so I-01 there only costs liveness (the capped peer, the statements, the post-ack M-03 run of 3a). A carrier-aware rule is possible: the frame type is in clear and authenticated as AAD (line 486), so a RESYNC (type 0x05, which carries no body) can be told apart without a trial. Letting RESYNCs through on LoRa would keep the cap and reply rules alive; the entries it could evict (line 605) belong to frames that LoRa already lost. On the mailbox, letting through only a RESYNC whose block is at most b + 1 changes no position and evicts nothing (line 605, "Otherwise change no position"), but a capped peer's RESYNC is usually further ahead, so that helps little. Either needs the platform to tell the node which carrier a frame came from, which `on_carrier` does not take today. That is an owner decision; the note's argument that "telling a user body from a statement needs the AEAD" is right for statements but not for RESYNC frames.

**Answer to task 3.** No deadlock and no permanent desynchronisation was found: every stopped exchange resumes once the application acknowledges, by the existing §7.6 machinery. The cost is a delay on the mailbox and a systematic, unreported loss on LoRa that continues after the ack until a RESYNC lands. I-01 is the fail-closed rule; O-4 is not, because it lets RESYNCs and ratchet steps evict the entries of refused frames.

## Task 4. I-01 as an unauthenticated signal and an attack surface

- **Who can make an inbox full.** Only the peer, with authentic user bodies, and only while the application does not acknowledge. An outsider cannot fill it: every append follows an AEAD-Open and every decision row.
- **What an outsider sees.** On LoRa, nothing directly: I-01 sends nothing on air, as no K-row does. Indirectly, a capped peer's flagged RESYNCs stop getting replies (rule (f)) and the receiver stops sending rule (g) answers, so an observer of the air can tell that one contact has gone quiet in one direction. On the mailbox, the relay sees a recipient that keeps fetching a queue and stops deleting its cells. Today it sees that only for the rare residue cell. The note's "which it already sees for an offline recipient" is not the same signal: an offline recipient does not fetch. It is new metadata at the relay: this contact's messages are not being read.
- **Replays.** A replayed frame whose entry was erased finds no tag (M-03), as today. A frame refused by I-01 and replayed later, by anyone, is accepted once the inbox has room: it is authentic and its entry is held. That is correct. While full, replays and forged frames under a held tag cost no AEAD trial at all (today up to four): I-01 lowers the CPU cost of forged frames.
- **Order of existing rows.** With the inbox off nothing changes. With it on: K-04 stays first (`node/carrier.rs:57` to `:65`, before M-01 and M-02), then M-01, M-02, M-03 (and the CHUNK and ACK drop), then I-01, then the trials. Frames that would have been M-04 while full are now I-01, so the M-04 counter (`count_aead_failure`) no longer counts them: diagnostics only. K-04's "shown once until a frame of it is accepted" stays shown for as long as the inbox is full. No frozen unit runs with the inbox on, so none changes.
- **Several sessions hold the tag.** `on_carrier_with_disposition` tries every session that holds the tag within one shared budget of four (`node/carrier.rs:83` to `:138`). The draft says "the session holding the tag has `capacity` entries: refuse the frame". With a tag collision, a frame for a session with room would be refused because another session is full (INB-11).

## Task 5. The id

- **Within one session and one direction: unique.** (epoch, counter) names one message entry of the receive direction (§7.2: n = 32 j + i, at most 2^24 - 1; c a u32). Each entry opens at most one frame and is erased in the receipt commit (M2, line 613). Ratchet epochs give distinct c; a retained epoch keeps its own c; skipped keys keep their (epoch, counter) (`Held::Skipped`); a RESYNC moves b but reuses no (epoch, counter); resync entries carry no body.
- **Across sessions.** `th` is new at every pairing run (`node.rs`, `session_th`: "it is new at every pairing run"). A replacing pairing with the same peer gets a new `th`, so a new id space. Two sessions sharing one `th` would need two identical pairing transcripts.
- **Across the two directions: not unique.** Both sides of one session hold the same `th`, and (epoch, counter) are numbered per direction. The message Bob sent at (c, n) and the message Alice sent at (c, n) get the same 40 bytes, one on each device (INB-7). The checker of note 6.2, which keys a seal record by (th, epoch, counter), and any application that keeps sent and received messages in one store (the wallet link already derives identifiers from `send_position`) can collide.
- **One body, two ids.** Not found (task 1d): a re-accepted frame opens under the same entry.
- **Two bodies, one id.** Only by rollback of the flash (P7), as the note says, and across directions as above.
- **What exposing `th` adds.** Little. `th` is already public to the application through `Node::session_th` ("Read only, and public"), and it is plaintext in the cold record on the flash, so a seized device gives it up today. An application that stores ids stores a pairing identifier beside each message, which a contact fingerprint already links. C-2 should say that `session_th` is already public.
- **Location.** `th` is in the cold record (`codec/cold.rs:142`; line 625), not the hot record as note 5.3 says (INB-12). It changes nothing in the argument.

## Task 6. Versions and downgrade

- **The F0 units.** `f0-hot-v2-strict` (`conformance/tests/f0/codec.rs:127` to `:292`) patches byte 0 of a fullest version-3 record to 0, 1, 2, 4 and 0xFF and expects S-02. With a decoder that knows version 4, the patched record (version 4, no section) still fails, but only because the count byte is missing. The unit passes by accident; its meaning, "a version above the current one is refused" (C8O-17), is gone. The decoder (`codec::decode_hot`) is global and does not see `NodeConfig`, so "off by default" does not protect the codec units. `f0-hot-bound-fullest` (`:636` to `:650`) asserts `codec::hot_bound() == total` for the version-3 layout: if the build grows `hot_bound()` by the inbox (note 7.4 places the section "after the last section of `hot_bound()`'s sum"; unit `i-record-bound` adds to "bound"), that frozen unit fails (INB-5).
- **Two encodings of one state.** The draft makes the empty inbox version 3 but does not list version 4 with count 0 as a decoding failure. Then one state has two encodings, and F0's round-trip property ("re-encodes to identical bytes", `codec.rs:118` to `:121`) holds only for records the encoder wrote. The draft must refuse version 4 with count 0.
- **"No migration" (R7-C8 item 8).** A content-dependent version is a presence flag spelled as a version. It breaks no record the current build writes. But the next codec version must handle two predecessors, and the version policy that U7-S1 (c) leaves to v0.4 should say whether a version byte may carry a flag.
- **A build without the inbox finding version 4.** `decode` refuses it as S-02 (`codec/hot.rs:335`); `Session::load` returns S-02 (`session/load.rs:78`); the node shows `SessionLost`. The store has loaded and boot-committed the record as opaque bytes, so nothing is destroyed, and "its row and records stay until DELETE_SESSION or a new pairing" (`node.rs:157` to `:159`). That is fail closed: no partial decode, nothing delivered, nothing destroyed. The session is not gone: upgrading again loads it, unless the user re-pairs or deletes it, which the `SessionLost` text invites. The note's "a downgrade while bodies wait loses that session" should read "unusable on the older build, and lost if re-paired". Acceptable if the owner says so: it is the same class as R7-C8's upgrade loss.
- **A build with the inbox switched off finding version 4.** The draft (I-03) keeps and releases the entries, but its decoding rule refuses a count above `capacity`, and with the inbox off there is no capacity (INB-1).

## Task 7. Interactions

- **`Accepted`.** With the inbox on, `Accepted` for a user message implies "entry consumed and body durable". The converse does not hold: a cut or `Io` at m2 is `NotCommitted` with the body durable. `Accepted` also still covers the erasing rows, which have no body, and the reopened kept RESYNC. So `Accepted` is not exactly "entry consumed and body durable"; it implies it for user messages.
- **The `NotCommitted`-but-durable asymmetry** becomes harmless for loss, not for the user. The mailbox rule (plan lines 50 to 57) for that cell: (1) offer: `NotCommitted`; the client sends DELETE for the list as it stands and ends the cycle; (2) reboot; boot releases the body; (3) the next fetch offers the cell: `NoTag` (entry consumed): kept, never deleted on `NoTag`; (4) every later cycle the same; (5) at `retention_s` the relay erases it and counts it in `expired_total`, which the client shows (Q-07; internet-slice draft line 393: "never a silent loss"). The user is told a message expired that was delivered. Until then the cell holds one quota slot. The note's "costs quota, not a message" misses the false report (INB-4). O-7 (a frame digest per entry) would let the client delete it.
- **R7-C9 outbox and the node's other stored state.** No ordering obligation between the two regions was found: the inbox lives in the node's store and commits only with the receipt and the ack; the outbox commits only around sends. Boot `Received` outputs go to the application, not the carrier, so R7-C9 item 9 (outbox frames before the node's boot outputs to the carrier) is unaffected; the note should say so. A failed ack commit poisons the node's store only.
- **R7-C8 control messages.** Draft §8.6.3 item 1 places the append "at §7.4 step 7, after every decision row (steps 1 to 6, §7.8's K-rows, the §9 rows) has passed", and its "Changes" section says only application type 0x00 enters; statements and every other type "never enter the inbox". The type is checked at step 6 by `app_check` (`session/statement.rs:165` to `:190`), before the append. Correct. The planned 0x02 (plan S1-U2, a `Control` output) stays at most once: a cut at m2 consumes its entry and loses the output. That is acceptable only because the mailbox layer resends a descriptor until acknowledged; the note should say so.
- **§11 objects.** Not worse: no user object exists, and CHUNK and ACK are dropped before the lookup. If one is defined, the entry's `len` rule ("1 to `max_body - 1`", draft §8.6.1) would make an object entry of up to 15,936 bytes fail decoding and lose the session, and I-01 would refuse a later chunk while the reassembler holds earlier ones in RAM.
- **Deletion and halts.** Deletion discards waiting bodies in the deletion's commit; a cut between the global commit and the key destroys leaves them openable until boot step 3 (line 680), which the erase table should list. A halted session keeps its entries, releases them at boot and accepts acks (D-4). Correct. The ack and the pull take a peer fingerprint, but a replacing pairing may list one fingerprint twice (store README "A replacing pairing"); the calls must say which session (INB-15).

## Task 8. Forward secrecy and claims

**What a device seized at time t gives up**, by this review's reading:

| | Today | With the outbox (P10) | With the inbox on |
|---|---|---|---|
| Accepted received bodies, flash | none | none | every waiting body of every loaded session: at most `capacity` per session at one time, so at most 64 x `capacity` (256 at the LoRa default, 1,024 at 16), from its receipt commit until its ack commit's step 4 returned |
| After a cut in the ack commit | — | — | those bodies until the next boot completes |
| A session lost or unavailable at t | nothing of received bodies | its queued bodies, until expiry | its waiting bodies **with no bound**: no ack can commit for it and its material stays until a delete (R7-20) |
| A session whose deletion was cut | — | — | its bodies until boot step 3 |
| Received bodies, RAM | a body until the application takes it | — | every waiting body (the inbox is hot state), plus whatever the application kept |
| What makes it unrecoverable | — | sealing, expiry, cancel | the destruction of the superseded key slot: R10 on real flash, unverified on the ESP32-S3 (line 684, §15) |
| Message keys | erased at receipt (M1) | — | unchanged |

**The drafted P11** (note section 10) says: readable from receipt until the ack commit returns, no time bound, at most `capacity` per session, after a power loss inside that commit until the next boot, unrecoverable once the superseded key is destroyed, message key still erased, rollback re-releases. Missing or too strong: (a) lost and unavailable sessions, unbounded; (b) a cut deletion; (c) the reliance on the slot destroy being a real destroy on the device, which until now protected keys and now protects plaintext; (d) "at most `capacity` bodies per session" holds per session at one time, and the threat-model line says "per contact", while a contact can have two sessions during a replacing pairing. Residual risk 12 has the same gaps.

**Sentences that claim more than is shown.** The phrase "on paper" does not occur in either document. These are the places that go beyond the walks:

1. Note section 0: "nothing it holds moves and nothing is lost on the mailbox". Kept cells are erased at the relay's `retention_s` (internet-slice draft line 393).
2. Note 3.A "Forward secrecy": "so at most `capacity` bodies per session are ever exposed". At one time, not ever.
3. Note 4 item 2: "no new failure path is added between the decision and the commit". The record can now outgrow the slot (INB-2), and the encoder can refuse the section.
4. Note 5.5 "What the sender sees": "Nothing is lost while every limit holds; beyond them the outbox's expiry applies, shown to the sender"; and 7.1: the 72-hour not-sent expiry "bounds how long a mailbox sender waits". A QUOTA'd entry is sealed, not `NotSent`, and has no expiry; the loss beyond the limits is at the relay, shown to the recipient (INB-4).
5. Note 5.5 erase table and draft §8.6.6: erased "in RAM (zeroized, `Body` drop)". The copies in `Output::Received`, handed out in the call, at every boot and on every pull, are plain `Vec<u8>` owned by the application, as `Deliver` is today (`node/carrier.rs:207` to `:210`).
6. Note 6.2 item 5 and R7-C11 item 8: "The in-doubt class is removed ... every cell is decided by the id". Only cells with a user body have an id (INB-9).
7. Note 6.1 I3: "at the latest at the next boot". Not for a session unavailable or lost at that boot (INB-16).
8. Note 5.2: "every `match` on it found on this tip either has a wildcard arm or is a `filter_map` with one". `crates/cairn-accept/src/driver.rs:439` to `:467` does not (INB-13).
9. Note 5.3: "`th` ... already in the hot record". It is in the cold record (INB-12).
10. Note 8: "With the inbox off by default (this design): none". Not shown for F0 (INB-5).
11. Draft §8.6 introduction: "A cut or a store failure at any point of the receipt therefore leaves either the frame still acceptable or its body in the inbox". True of the store; the body reaches the application only if the session loads (INB-1, INB-2).
12. R7-C11 "Why": "with ... no change to the store". The store code is unchanged; its medium sizing and the §8 bound are not.

## Task 9. Rejected candidates

- **A2 (cold record).** Sound: every user receipt and ack would rewrite about 7.3 KB of Braid state (line 687).
- **A3 (third record).** Sound as a rejection on review cost. But it is the only atomic placement that keeps a fast-link body out of every commit's hot record. With INB-2, A3 (or B) for the fast link alone deserves the owner's look before the fast-link capacity is fixed.
- **B (region and reconciliation).** Sound: the three ordering obligations, the plaintext of frames never accepted and the entropy draw per message (store README: every global commit reseeds) are each real.
- **C (keep the key).** Sound: it fails on LoRa and changes line 581 and M2.
- **D with A1.** Combining them removes no loss window: A1 already releases the body at the next boot. D shortens the delay in the power-on case only, and because D reports `Accepted`, the mailbox client could delete that cell, which removes INB-4's false `expired_total` for that one case. No contradiction was found: the body D releases at once is also in the durable record, so the boot after the required reboot releases it again under the same id, which the application accepts by id. The cost stays a change to the store's error contract ("`Some(error)`: the outcome of the failed call is not known from its error", store README). The note's assessment is right.
- **3.E.** All three rejections are sound.
- **A simpler design the note did not list: A1 with an implicit acknowledgement.** Keep the body in the record only until the session's next non-boot commit: no ack API, no capacity, no I-01. It covers exactly the measured losses (the m2 cut) and S1A-1, adds at most one plaintext body per session to the flash until that session's next commit, and needs no backpressure row. It does not cover an application crash after the handover, which today's guarantee excludes as well (note 1.2: "the core's guarantee ends at the handover"), and it gives redeliveries by id after a cut between the release and the next commit. It belongs in the comparison, because most of this review's Medium findings (INB-3, INB-4, INB-8) and INB-17 come from the ack and I-01, not from the same-commit idea.

## Task 10. The unit list and the build plan

| Defect | Caught by | Gap |
|---|---|---|
| A body appended before a decision row | `i-only-user-bodies-enter` (statements, K-05, M-06, §9-only frames) | Not listed: a halting DATA_RK with a user body (R-rows, `halt_receipt`), K-09 (gate shut), K-07, M-05 |
| A body released before its commit | `i-received-after-commit`, `i-early-cut-leaves-frame-acceptable` ("`Received` once") | The by-id checker allows a repeat, so the unit must assert "no `Received` in a call whose receipt commit did not return", at every cut and for `Io` at m2 |
| An ack that does not erase | `i-ack-removes`, `i-acked-body-is-gone` | none |
| An id reused | none | ids across a ratchet step, a retained epoch, a skipped key, a RESYNC jump, a replacing pairing with the same peer, and the two directions of one session |
| I-01 applied after the trial | `i-full-inbox-refuses-before-trial` | none |
| A control message in the inbox | `i-only-user-bodies-enter` (0x01) | 0x02 when S1-U2 lands |
| A boot that releases twice under different ids | `i-redelivered-until-acked`, `i-destroy-cut-releases-at-boot` | a second power loss at every mutation of the recovery boot (as `power_strong.rs` does for the store) |
| The superseded record still openable | `i-acked-body-is-gone` (dumps after the ack and after the next boot) | a dump after a1 complete and after a cut at a2 (openable until the boot, not after it) |

Missing units: a configuration change between boots with bodies waiting (capacity lowered, inbox off, profile changed; INB-1); a record larger than the platform's slot (INB-2); I-01 with two sessions holding the tag (INB-11); `ack` on a capped and on a halted session (D-4); `inbox(peer)` commits nothing; the 16-id ack limit; boot order D-7; a deletion cut between the global commit and the key destroys; a lost or unavailable session with bodies waiting; the residue cell after an m2 cut and its `expired_total` (INB-4); the LoRa run of M-03 after the ack (INB-3) as an acceptance cell; non-body frames cut at m2 in the checker (INB-9); version 4 with count 0 refused; `hot_bound()` unchanged.

**"Off by default, so no frozen oracle changes", suite by suite** (read, not run):

| Suite | Frozen files (`stages/02_build/loop/*/oracle_files.txt`) | With the inbox off |
|---|---|---|
| s1a | `conformance/tests/s1a*`, its `rules.tsv` | unchanged: `NodeConfig::new` (`s1a/support.rs:453`) |
| c8 | its units and the capabilities draft | unchanged: `config(profile)` uses `NodeConfig::new` (`c8/units.rs:423`) |
| c9 | its units | unchanged: `NodeConfig::new` and `..NodeConfig::new` (`c9/units.rs:143`, `:341`) |
| m4b | its units | unchanged as far as read (no codec or bound unit found); not checked unit by unit |
| s1 | `conformance/tests/s1/*`, its vectors | unchanged; `cairn-accept` is not frozen, but its exhaustive `match` must gain an arm (INB-13) |
| f0 | `conformance/tests/f0/*` | **not shown**: `f0-hot-bound-fullest` fails if `hot_bound()` grows; `f0-hot-v2-strict`'s version-4 case passes only because the section is missing (INB-5) |
| node tests | `node_support`, `u4_capped_driver` (protected) | unchanged: no new pattern on `Deliver` |

The loop check for build step 4 (build-down; oracle the frozen I-U1 units plus `make verify`) is acceptable once the gaps above are units. Step 6 changes the acceptance judge; the plan protects the checker files from the implementer, which is right, but the change must keep a rule for non-body frames (INB-9).

**Cryptographer questions C-1 to C-4.** Posed accurately, with these corrections. C-1 should name the lost-session case and the reliance on the slot destroy for plaintext. C-2 should say that `th` is already public through `Node::session_th`. C-3 is accurate: the same plaintext body is resealed under many successive one-way wrapping keys with the fixed zero nonce, which the store review examined only for session state. C-4 is accurate, but the signal comes from local state, not from unauthenticated input, and the only outside trace is the absence of replies.

## Findings

| ID | Severity | One line |
|---|---|---|
| INB-1 | High | The decoding rule bounds entries by the running capacity and profile, so a configuration change at boot loses the session and its bodies, against D-6 and I-03 |
| INB-2 | High | Nothing keeps the hot record within the platform's record slot; an oversized receipt poisons the whole store, and on the mailbox the same cell does it again after every reboot |
| INB-3 | Medium | On LoRa a full inbox loses every frame and pushes the sender past the look-ahead, so frames sent after the ack are lost too; the sender is told nothing |
| INB-4 | Medium | The mailbox text is wrong: QUOTA'd entries have no expiry, losses happen at the relay's retention, and residue cells produce a false "expired" report |
| INB-5 | Medium | "No frozen oracle changes" is not shown for F0 (`hot_bound()`, the version-4 case), and version 4 with count 0 is not refused |
| INB-6 | Medium | Erasure and exposure claims are stronger than the code: RAM copies, "ever", reliance on the slot destroy, the run-time destroy corner, lost sessions |
| INB-7 | Medium | The id does not name the direction; both sides of one session give the same 40 bytes to different messages |
| INB-8 | Medium | Capacity 1 on the fast link moves one message per poll on the mailbox unless the coordinator acks inside the fetch cycle, which nothing specifies |
| INB-9 | Medium | Removing the checker's in-doubt class misjudges non-body frames (statements, RESYNCs, erasing rows) cut at m2 |
| INB-10 | Medium | The sixteen units miss ids, configuration changes, slot overflow, a second power loss at boot, and several decision rows |
| INB-11 | Low | I-01 with a tag held by two sessions refuses a frame meant for a session with room |
| INB-12 | Low | `th` is in the cold record, not the hot record |
| INB-13 | Low | `cairn-accept/src/driver.rs` matches `Output` exhaustively; the new variant breaks its build |
| INB-14 | Low | Non-full (legacy) sessions are not addressed |
| INB-15 | Low | `ack` and `inbox` take a fingerprint that may name two sessions |
| INB-16 | Low | I3 and the boot-release order are worded more strongly than boot allows |
| INB-17 | Low | A body that crashes the application becomes a boot loop |
| INB-18 | Low | Small figures: the first entry costs 11 bytes; the code's bound is 10,317, and Reticulum then exceeds line 687 |

### INB-1 High: a configuration change at boot loses the session

- **What.** Draft §8.6.1 "Decoding": "count above `capacity` ... len 0 or above the session's `max_body - 1` ...: the record does not decode, and the session is lost". Both bounds come from the running configuration: `capacity` from `NodeConfig::inbox`, `max_body` from the session's profile (`Capabilities::of(&self.profile)`, `session/statement.rs:176`). R7-C8 item 6 lets the profile change at load; the owner may set capacities (O-3); D-6 lets the inbox be switched off with entries waiting.
- **Where.** Draft §8.6.1 "Decoding" and row I-03; note 5.1 second paragraph, which says both "refused at boot for that session" and "entries are kept and released"; D-6.
- **Sequence.** (1) Reticulum profile, capacity 4; three bodies of 300 bytes wait. (2) The platform reboots with capacity 2, or the Meshtastic profile (`max_body - 1` = 178), or the inbox off. (3) The hot record has count 3 above 2, or len 300 above 178, or no capacity at all: S-02, `SessionLost`. (4) No body is released and no ack can commit; the user is told to re-pair, which discards the bodies; until then they sit on the flash with no bound (INB-6 e).
- **What to do.** Decode against fixed limits (count at most 16, len 1 to 65,480, strictly increasing), never against the running configuration; apply `capacity` and `max_body` only to new appends; a session over its new capacity takes no new entry until acks bring it under. Rewrite 5.1, I-03 and D-6 as one rule, with a unit for each change.

### INB-2 High: an oversized hot record poisons the store, again and again

- **What.** The inbox can make a hot record larger than the platform's record slot. A real medium refuses it with `Io` after the key slot was programmed, which poisons the store (`crates/cairn-store/tests/u7_power.rs:562`, verdict test 12; store README "Failures while running"). The `Medium` trait has no call that gives the core the slot size, and I-01 counts entries, not bytes.
- **Where.** Draft §8.6.4 ("A platform sizes its hot record slots for the grown bound"); note 3.A "Size"; note 4 item 2.
- **Sequence (mailbox).** (1) A fast-link node whose platform sized its record slots below about 75 KB (the draft gives the bound but no flash budget: about 9.9 MB for 64 sessions, computed). (2) The peer sends a long user body. (3) Receipt commit: m0 programmed, m1 refused with `Io`: the store is poisoned, `NotCommitted`, `StoreError`, and every session of the node stops. (4) Reboot; boot loads g; the cell is still at the relay. (5) The next fetch offers it again, and steps 3 and 4 repeat. One authentic message wedges the node. On LoRa the same happens once per such frame, and the frame is lost.
- **What to do.** Give the core a byte budget per session (a platform-declared slot size, or a per-profile constant the platform must meet, checked at boot), and refuse a frame whose body would exceed it before any commit, as I-01 does (kept, nothing written). State the flash budget per profile in §8.6.4. Have the owner decide the fast-link case (capacity 1 at 65 KB, a smaller fast-link body limit, or A3 or B for that profile).

### INB-3 Medium: on LoRa the loss continues after the ack

- **What.** I-01 refuses every frame of a full session, and on LoRa each refused frame is lost. A sender that has moved more than one block past the receiver's b is outside the look-ahead (line 585), so its frames sent after the ack are M-03 until a RESYNC lands (task 3a). The receiver shows `InboxFull` once with no count; the sender sees nothing.
- **Where.** Note 5.5 "What the sender sees", LoRa item; O-5; draft §8.6.5 I-01.
- **What to do.** State the post-ack loss and its end conditions in 5.5 and O-5; count refused frames in the status; give the owner the carrier-aware option of task 3b; add an acceptance cell for it.

### INB-4 Medium: the mailbox consequences are misstated

- **What.** (a) A sender's entry refused by QUOTA is sealed, not `NotSent`, so R7-C9's 72-hour expiry does not apply (`u6_outbox_design.md` T13, line 78): it waits with no time bound, and `per_peer` (8) then refuses new messages. (b) Kept cells that outlive the relay's `retention_s` are erased and shown to the recipient as expired (internet-slice draft line 393): that is where messages are lost. (c) After a cut at m2 the residue cell is `NoTag` for good and is later counted in `expired_total`, although its body was delivered.
- **Where.** Note section 0; 5.5 "What the sender sees", mailbox item; 6.3; 7.1.
- **What to do.** Correct the four places. Make O-7 (a frame digest per entry, so the client deletes the residue cell after the boot) a requirement, or state the false report as a limitation. Add a unit.

### INB-5 Medium: F0 is not shown unchanged

- **What.** Task 6: `f0-hot-bound-fullest` fails if `hot_bound()` grows; `f0-hot-v2-strict`'s version-4 case passes only because the section is missing; version 4 with count 0 is not refused, so one state has two encodings.
- **Where.** Note 7.4, section 8 (f0 row), 11.1 `i-record-bound`; draft §8.6.1 "Codec version" and "Decoding".
- **What to do.** Keep `hot_bound()` as the version-3 bound and add a separate inbox bound; refuse version 4 with count 0; ask the F0 oracle's owner to confirm in writing that `f0-hot-v2-strict` keeps its meaning, or re-freeze it with a version-4 case that carries a valid section, if that is the intent.

### INB-6 Medium: erasure and exposure claims go beyond the code

- **What.** (a) RAM: the application's copies are not erased by the ack (task 8, sentence 5). (b) "ever exposed" means "at one time" (task 8, sentence 2). (c) The body's erasure now rests on the slot destroy being a real destroy on the device (line 684, §15), which until now protected only keys. (d) A superseded slot that fails its check twice at the ack's step 4 is not destroyed (`destroy_generation` matches valid slots only, `commit.rs:1042` to `:1044`); the ack returns `Ok` and the key bytes stay until the next boot (task 1b). (e) The bodies of a session lost or unavailable at a boot have no bound at all.
- **Where.** Note 3.A "Forward secrecy", 5.5 erase table, section 10 (P11, threat-model line, residual risk 12); draft §8.6.6.
- **What to do.** Rewrite P11 and residual risk 12 with (c), (d) as "within the store's destroy rule", (e), "at one time" and the cut deletion; limit "in RAM" in the erase tables to the core's own copies.

### INB-7 Medium: the id does not name the direction

- **What.** Task 5. Both sides of one session give the same 40 bytes to the two messages at (c, n).
- **Where.** Note 5.3 "Unique"; draft §8.6.2; note 6.2 items 1 and 5.
- **What to do.** Add a direction byte (`th || dir || epoch || counter`, 41 bytes), or state that the id is unique per receiving device only and key the checker by (th, direction, epoch, counter).

### INB-8 Medium: capacity 1 on a fast link stalls the mailbox

- **What.** Task 2c: one message per poll, and two commits of about 75 KB per message.
- **Where.** Note 5.5 "Capacity"; D-3; O-3; plan lines 50 to 57.
- **What to do.** Specify that the delivery coordinator acks between two offers of one cycle, or choose a capacity with a byte budget (INB-2); decide with the owner.

### INB-9 Medium: the in-doubt class cannot be removed for non-body frames

- **What.** Note 6.2 item 5 decides a held cell by "`Accepted` or its body was `Received` under the id". A statement, a RESYNC, an empty DATA_RK or an erasing-row frame whose receipt was cut at m2 is consumed, has no body and no id, and returned `NotCommitted`: the rule calls its cell `CellNeverAccepted`, a false violation.
- **Where.** Note 6.2 item 5; R7-C11 item 8.
- **What to do.** Decide such cells with the `would_open` hook of item 3 (consumed means residue), or keep the in-doubt class for frames without a user body.

### INB-10 Medium: unit gaps

- **What.** Task 10: no unit for ids, configuration changes, slot overflow, a second power loss in the recovery boot, the halting DATA_RK and K-09 rows, and the other cases listed there.
- **Where.** Note 11.1; R7-C11 "Units".
- **What to do.** Add them to I-U1's oracle before it is frozen.

### INB-11 Low: I-01 and tag collisions

- **What.** Task 4, last item.
- **What to do.** I-01 skips the full session's candidates and goes on with the other sessions that hold the tag; `Kept` only when none takes the frame. One unit.

### INB-12 Low: where `th` lives

- **What.** `th` is in the cold record (`codec/cold.rs:142`; line 625), not the hot record (note 5.3).
- **What to do.** Correct the sentence.

### INB-13 Low: an exhaustive `match` on `Output`

- **What.** `crates/cairn-accept/src/driver.rs:439` to `:467` matches every variant without a wildcard. Adding `Output::Received` in I-U1 breaks `cairn-accept`'s build, and `make verify`, until I-U3 edits it.
- **What to do.** Correct 5.2 and give I-U1 the one arm (never reached with the inbox off), or order I-U3's change first.

### INB-14 Low: non-full sessions

- **What.** `app_check` returns `App::Legacy` for a session without the Braid (`session/statement.rs:166`), whose body has no type byte. The design names only type 0x00. R7-C8 item 1 keeps that path to `test-hooks`.
- **What to do.** Say that the inbox applies to full sessions only and that `Legacy` keeps today's behaviour.

### INB-15 Low: `ack(peer, ...)` and `inbox(peer)`

- **What.** A replacing pairing lists one fingerprint twice while the new session is Pending (store README "A replacing pairing"). The calls do not say which session.
- **What to do.** Route `ack` by the id's `th`, and give `inbox` a session selector or return both.

### INB-16 Low: boot wording

- **What.** I3 says "at the latest at the next boot", which is false for a session out of service at that boot (S-04, a read error) or lost. Draft §8.6.3 item 4 releases "before any other output of that boot", but `Node::boot` already outputs `Status::RngError` before the store boots (`node.rs:262` to `:267`).
- **What to do.** "At the first boot that loads the session"; "before any other output for that session".

### INB-17 Low: a body that crashes the application

- **What.** A body released at every boot and pull makes a crash permanent if the application acknowledges only after processing.
- **What to do.** State in 5.4 that the application keeps the body first, acknowledges, then processes, or offer a discard by id.

### INB-18 Low: small figures

- **What.** The first entry costs 11 bytes plus the content (the count byte). The code's version-3 bound is 10,317 bytes (computed), not 11,932; Reticulum at capacity 4 then needs 11,998, above line 687. With one ack per message the hot-record programs per received message double.
- **What to do.** Correct note 3.A "Flash work" and "Size" and R7-C11 "Cost", and add the wear line in §8's terms (line 692).

## What must change before any test is written

1. Decode inbox entries against fixed limits, and write one rule for a configuration change with bodies waiting (INB-1).
2. Add a byte budget per session tied to the platform's record slot, refuse before any commit when a body would exceed it, state the flash budget per profile, and get the owner's decision on the fast link (INB-2, INB-8).
3. Fix the id's scope: a direction byte, or a stated per-device scope and a checker keyed by direction (INB-7).
4. Keep `hot_bound()` as it is, refuse version 4 with count 0, and get the F0 owner's written confirmation (INB-5).
5. Keep the in-doubt class, or use `would_open`, for frames without a user body (INB-9).
6. Specify I-01 when several sessions hold the tag (INB-11).
7. Correct the mailbox, LoRa and erasure statements and the P11 and residual-risk text (INB-3, INB-4, INB-6).
8. Add the missing units of task 10 to I-U1's oracle (INB-10).

## Decisions that are the owner's

O-1 to O-11 of the note stand. Added or sharpened by this review:

- Whether a full inbox stops the whole receive side on every carrier (I-01), or RESYNCs are let through on LoRa (task 3b, INB-3).
- The fast-link case: capacity, a body limit, or A3 or B for that profile (INB-2, INB-8).
- Whether the residue cell's false "expired" report is accepted, or O-7 becomes required (INB-4).
- Whether the implicit-acknowledgement variant of A1 (task 9) is preferred to an ack API with backpressure.
- Whether a downgrade that makes a session unusable on the older build is accepted (task 6).
- Acceptance of P11 and residual risk 12 as corrected, including lost sessions and the reliance on the slot destroy (INB-6).

## What this review did not cover

- Nothing was compiled or run, and no mutant was tried. Every figure marked computed is arithmetic; no timing or flash endurance is known.
- The cryptography: resealing one plaintext under many AES-256-GCM-SIV keys, the label question C-2, and whether P11 is acceptable are the cryptographer's (C-1 to C-4).
- The real device: flash geometry, slot sizes, and whether the slot destroy destroys on the ESP32-S3 (§15).
- The mailbox layer beyond S1-U1's delete rule (S1-U2 control messages, the mailbox region and M8, rotation).
- Any §11 user object design (O-11).
- The m4b and m3 suites were checked only for how they build `NodeConfig`, not unit by unit.

## Delta review of round 2 (2026-11-28)

**Verdict: ACCEPT WITH CHANGES.** A0 is simpler than round 1 and its cut walks hold against the store code, with two exceptions. The undo of a failed receipt does not cover a body held outside the codec (INB-19). The platform's duty to keep a body before its next call is not enforceable, and the planned mailbox fetch cycle breaks it as written (INB-20). Both must be fixed in the text before any unit is written. Every figure re-derives. I am not a cryptographer and certify nothing; every property below is checked by reading, not by running.

Read: round 2 at `0d2d195`, `stages/00_design/output/inbox_design.md` (sections 3.F, 4, 5, 6, 7.4, 10, 11, 13, 14) and `docs/spec-drafts/v0.4/inbox.md` in full. Code checked again: `crates/cairn-core/src/session.rs:327` to `:338` (undo snapshot and restore), `crates/cairn-core/src/node/carrier.rs:387` to `:470` (`tick`, `poll_row`), `crates/cairn-core/src/session/commit.rs` (commit order, `destroy_generation`), `crates/cairn-core/src/session/load.rs:71` and `legacy.rs:109` (`decode_state`), `conformance/tests/c8/session.rs:165` to `:179`. The mailbox fetch cycle is read from `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md` lines 50 to 57.

### D1. Cut walks for A0

The commit is m0 (key slot g+1), m1 (hot record into the other slot), m2 (destroy slot g). Boot loads the highest generation that opens, commits H+1, then destroys lower and invalid slots.

| Case | Cut or failure | After boot | Holds? |
|---|---|---|---|
| Receipt of X | Before m1 completes | g opens: entry held, no body. Frame acceptable again | Yes |
| Receipt of X | After m1, in or after m2 | g+1 opens: entry consumed, X held; boot releases X | Yes |
| Receipt of X | Commit refused at m0, store not stopped (`NoErasedLocation`) | No boot. Codec hot state is restored; the held body is not (INB-19) | **No** |
| Removal by a later call's commit | Before m1 completes | g opens with X; boot releases X again (same id) | Yes, with dedup |
| Removal by a later call's commit | After m1 | g+1 opens without X; boot destroys g | Yes |
| Removal by tick's own commit | Either side of m1, as above | As above. A cut in tick's m2 leaves g+1 valid, so X is not released | Yes |
| Boot release, cut before boot returned | Boot's own H+1 commit may or may not have returned | Next boot loads a record that still holds X and releases it again | Yes, with dedup |
| Boot release, then a cut tick removal | Cut before the tick commit's m1 | Next boot releases X again | Yes, with dedup |
| Two receipts before any tick | X in call 1, Y in call 2 | Call 2's receipt commit is the first commit of a later call, so it removes X and adds Y in one record | Yes, if call 1 returned |
| Two receipts, call 1 did not return | Cut in call 1 after m1 | Boot releases X; boot has returned before call 2, so Y's receipt removes a released X | Yes |
| A send, RESYNC, statement or ratchet commit between receipt and tick | Any of these is "the first commit in a later call" | It removes X. If the platform had not kept X, X is lost (INB-20) | Only with the keep point |
| Emission commit of a DATA_RK in the same call | After the receipt commit | Carries X (§8.6.3 item 2); a cut there boots with X held | Yes |

Can a second body overwrite an unreleased first? Not through a returned call: a body is released when its call returns, and the next receipt is in a later call. It can through the undo gap: a refused receipt of Y leaves Y (or nothing) in the RAM slot while the medium still holds X, and the next commit writes the RAM slot (INB-19, sequence B).

### D2. The application's obligation

The rule is "keep every released body before calling the node again" (§8.6.3 item 5; design 5.4 rule 1). The node cannot check it. Every call into the node can make a commit (a receipt, `send`, `Outbox::pump`, `tick`), and that commit removes the body and destroys the slot that held it. So a platform that calls the node before its keep is durable loses the body, and nothing in the node or the checker sees it.

**The loss sequence.** `on_carrier(F_X)` returns `Received { id_X, X }`. The platform puts X in RAM and calls `on_carrier(F_Y)`, `send`, `pump` or `tick`. That call's commit returns, so slot g (holding X) is destroyed. Power is cut before the platform's own write of X. After boot, X is gone from the node, and F_X's entry is consumed. On LoRa the message is lost. On the mailbox, F_X's cell is on the end-of-cycle delete list; if the DELETE was sent, the message is lost; if not, the cell comes back as `NoTag` and is later counted in `expired_total`, a false "expired" (the limitation of design 6.3, now reachable by a cause other than a residue).

**The mailbox fetch cycle.** The plan calls `on_carrier` once per cell in a tight loop and sends DELETE at the end of the cycle. Neither the plan nor the draft puts a keep point between two offers. A client written to the plan as it stands breaks rule 1 on every cycle with two or more cells for one session. The acceptance harness keeps bodies in memory, so it would not catch this.

**Redelivery, case by case.** A body is released again only at a boot whose loaded record still holds it:
- a cut after the release and before the removing commit's m1 (the normal case);
- a cut in the removing commit before m1;
- a removal refused (H-02) and not yet retried with success: released again at every boot until a retry succeeds, which can be long after the message was handled;
- a node whose platform never calls `tick` and makes no other call for that session: the body stays and is released at every boot, with no time bound;
- a session halted in RAM (`ram_halt`, from a failed restore) if it cannot commit (INB-22);
- a flash rollback (P7).
The draft states the first two and rollback. It does not state the last four, and does not say how much the platform must remember. Only the latest body of a session can repeat, so remembering the last id per session, durably, is enough. That is worth saying (INB-21).

**Answer.** The obligation is not enforceable by the node. It is a real ordering rule on the platform, and the stage 1 mailbox client as planned does not meet it. It must be stated as a hard platform requirement with its loss sequence, the mailbox plan must add a durable keep point before the next offer, and a unit must cut after `Received` and before the platform's keep.

### D3. Wrapper 0x83 and the strictness units

- **f0 codec units** (`conformance/tests/f0.rs`, `f0/state.rs`): they test `decode_state` and `decode_hot`, which are unchanged. They keep their meaning. They do not test the wrapper; `i-wrapper-strict` must.
- **C8 stored-state unit** (`c8/session.rs:169`): asserts `hot[0] == 3` and reads fields at fixed offsets from the end, on a fresh full pair with no receipt. It holds a body never, so it is unaffected. It stays valid only while it runs with the inbox off or before any receipt.
- **m4b fixtures**: not checked unit by unit. Any m4b or m3 unit that reads a stored hot record after a receipt, with a config that turns the inbox on, would see 0x83. The default is off, so none does today.
- **s1a twin comparisons**: valid only if both twins run one config. A twin with the inbox on and one with it off produce different record bytes after the same receipt. The build plan should say the comparisons pin the config.
- **"Decoding never depends on config."** True as written: the wrapper is decoded by fixed limits (len 1 to 65,480, then the strict codec). The budget depends on config, but only at the receipt, never at decode.
- **A build without the feature** reads 0x83 as an unknown codec version: S-02, session lost. That is closed. What is lost is the whole session (keys, counters, peer), not only the body, but only for sessions that held a body at the moment of the downgrade, which A0 makes short (until the next commit or tick). Design 7.4 and O-6 say so. Fine.
- **Load path.** `load.rs:71` and `legacy.rs:109` call `decode_state(&hot, &cold)` on the stored hot bytes. The wrapper must be split off before that call, and only there. The build plan names the load path; it should also name the undo path (INB-19).

### D4. Arithmetic

Re-derived, all match:
- `hot_bound()` 10,317 (codec/hot.rs:26 to :73, as in the first review).
- Wrapper overhead 11 = 1 + 4 + 4 + 2.
- Budget at the default: 11,932 - 10,317 - 11 = 1,604.
- 65,480 = 65,535 - 21 - 33 - 1.
- Meshtastic: 233 - 55 = 178; 10,317 + 11 + 178 = 10,506; + 73 = 10,579.
- MeshCore: 182 - 55 = 127; 10,455; 10,528.
- Reticulum: 465 - 55 = 410; 10,738; 10,811.
- Fast link: 10,317 + 11 + 1,604 = 11,932; 12,005.
- The 73 = 27-byte record frame + 46-byte hot envelope.
- H-04 floor: a 1-byte body needs `hot_bound() + 12`. Correct.

**Fast link over the budget.** A body of 1,605 to 65,480 bytes is delivered as in v0.3 (H-01), so a cut at the receipt's m2, or before the platform kept it, loses it. That is stated in §8.6.4 and is today's behaviour. On the fast link most bodies may be above 1,604 bytes, so the inbox may protect few of them there; the draft could say that in one line.

**The slot figure.** `record_plaintext_bytes` is the platform's word: the node cannot measure its slots. The draft defines it as the largest core hot bytes a slot holds. It should say in one line that the 73 bytes of frame and envelope are not in it, and that an over-declared figure turns a receipt into an `Io` at m1 (INB-21).

### D5. The removing commit on a halted or capped session, and failures

- **Placement in `tick`.** `poll_row` (carrier.rs:403) returns early for a held boot RESYNC, a halted session, a session not Paired, and a capped session within its gap. The draft says the removal is made "before its other work", and design 5.4 says before `poll_row`. That is right, but the removal must be outside every early return, including the not-Paired case and the held-RESYNC case, and the draft should say so in those words (INB-22).
- **Halted.** Design 5.4 decides the removal runs on a halted session (D-4). A session halted by a protocol row can commit. A session halted in RAM (`ram_halt`, set by a failed `restore`) holds state the code no longer trusts; it should not commit. The text should say what happens to its body: it stays on the flash until reboot, and the reboot releases it again (INB-22).
- **Capped.** The cap governs sends, not commits; the removal is not a send. Fine.
- **Store stopped (poisoned).** H-03: resolved by the reboot, which releases the body again. Fine.
- **Commit refused without poisoning.** H-02: retried at every tick, shown once. The exposure is then unbounded in time; P11 says so. Fine.
- **Can tick's commit be the last-step cut?** Yes. A cut in tick's m2 leaves g+1 complete; boot loads g+1 (no body), commits H+1, and destroys g. A failed check of g at m2 is the "failed its check twice" row of §8.6.6. Both hold.
- **Ordering at boot.** A body is released at boot "before any other output for that session"; a held boot RESYNC is released later, at `tick` (`release_next_held`). The tick's removal commit then precedes the RESYNC release. No conflict seen.

### D6. Status of INB-1 to INB-18

| ID | Status in round 2 |
|---|---|
| INB-1 | Closed: the codec is unchanged; the wrapper is a separate tag. |
| INB-2 | Closed, provided the platform declares the slot figure truthfully (D4). |
| INB-3 | Moot under A0 (no capacity); parked in section 13 soundly. |
| INB-4 | (a) and (b) moot; (c) stated as a limitation (design 6.3). |
| INB-5 | Closed by reading; the F0 owner's confirmation is still open as O-8. |
| INB-6 | Closed. |
| INB-7 | Closed: 41-byte id with direction. |
| INB-8 | Moot under A0; parked in section 13. |
| INB-9 | Closed. |
| INB-10 | Mostly closed; the units listed in D7 are still missing. |
| INB-11 | Moot under A0; parked in section 13. |
| INB-12 | Closed: the id is computed, never carried. |
| INB-13 | Closed. |
| INB-14 | Closed. |
| INB-15 | Moot under A0; parked in section 13. |
| INB-16 | Closed. |
| INB-17 | Closed for A0 by design 5.4's crash rule; reopened in part by INB-20, since the same rule depends on the keep point. |
| INB-18 | Closed. |

Moving INB-3, INB-8, INB-11, INB-15 and INB-17 (with INB-4 (a) and (b)) to section 13 is sound: each exists only with an acknowledgement or a capacity, which A0 does not have.

### D7. Do the twenty units cover tasks 1 to 3?

They cover the receipt cuts, both removal forms, boot cuts, two receipts, ids, the halted removal, config change, the budget, the wrapper, the refused erase, the residue and the no-loss check. Missing:
- a receipt commit refused at m0 without poisoning, then a later commit and a boot: no body is released for an unconsumed entry (INB-19);
- the platform calling the node before its keep, with a cut: shows the loss, and checks that a platform following the rule loses nothing (INB-20);
- the mailbox fetch cycle with two cells for one session and a cut between them (INB-20);
- a boot followed at once by `on_carrier`, without a tick: the receipt removes the boot-released body;
- `tick` removal for a not-Paired session and for a session with a held boot RESYNC (INB-22);
- a `ram_halt` session holding a body (INB-22);
- a build without the feature finding 0x83: S-02, session lost, shown;
- a removing commit that poisons the store, made by a `send` rather than by `tick`;
- the held body in RAM covered by the m2 heap scan (zeroized after removal).

### D8. Claims

- **P11** matches A0 except for two points. "At the latest the commit the node makes at the first tick after the release" is bounded only if the platform calls `tick`; the claim should say the bound is the platform's tick interval, open until O-3 sets one. And a `ram_halt` session's body (INB-22) is not covered.
- **Threat-model line.** "Accepted since that session's last commit or the last tick" is wrong: a body accepted just before a commit is still held after it if that commit is in the same call, and a body is removed at the first commit or tick after its release, not before. Suggested: "the received message of each contact, from its receipt until that session's next commit in a later call or the node's next tick (at most one per session at one time), and that of any session the node could not load".
- **Residual risk 12.** "At that session's next commit" has the same flaw (the next commit may be in the same call and keeps it); write "next commit in a later call". It also omits the refused removal (H-02), which P11 states.
- **Design section 4, fail closed (2).** "The entry is hot state, so the existing undo removes it" is true for the entry and false for the body, which sits outside the codec and outside the undo snapshot (INB-19).
- **Design 3.F, "No sequence was found in which A0 loses a body ... while the platform keeps rule (1)."** True by my walks, with INB-19 fixed. The sentence rests entirely on rule (1), which INB-20 shows the planned client does not keep.

### New findings

| ID | Severity | One line |
|---|---|---|
| INB-19 | High | The undo of a failed receipt restores only codec hot state; the held body and its released flag sit outside it, so a refused receipt commit leaves a body for an unconsumed entry that a later commit writes to the flash. |
| INB-20 | High | "Keep before the next call" cannot be checked by the node; the stage 1 mailbox fetch cycle as planned breaks it, losing the body and turning its cell into a false "expired". |
| INB-21 | Low | Redelivery long after handling (refused removal, no tick, `ram_halt`) and the platform's dedup memory (last id per session, durable) are not stated; the slot figure's definition does not say it excludes the 73 bytes or what an over-declared figure does. |
| INB-22 | Low | The tick removal must sit outside every `poll_row` early return (not Paired, held boot RESYNC, halted, capped), and a `ram_halt` session's body is not addressed. |
| INB-23 | Low | The threat-model line, residual risk 12 and P11's "at the latest" are not exact for A0 (D8). |

**INB-19 (High).** `Session::snapshot` is `codec::encode_hot(&self.state.hot)` and `restore` is `codec::decode_hot` (session.rs:327 to :338). The codec is unchanged, so it neither writes nor restores the held body or its released flag.
- *Sequence A.* The receipt of X adds X. The receipt commit is refused at m0 (`NoErasedLocation`), so the store is not stopped. `roll_back` restores the codec state: the entry is held again. The body slot still holds X. A later call's commit (a `send`) writes a record with X held and its entry unconsumed. A cut and a boot release X. This breaks IB1 and I1, and the draft's own rule that nothing is released for a receipt whose commit did not return.
- *Sequence B.* X is held and released. The receipt of Y replaces the slot with Y and is refused without stopping the store. The medium holds X; RAM holds Y with Y's entry unconsumed. The next commit writes Y, as in A.
- *Fix.* Make the held body and the released flag part of the undo point (snapshot and restore them with the codec state, or snapshot the whole record including the wrapper). Correct design section 4, fail closed (2), and §8.6.3 item 1 to say so. Add the unit in D7.

**INB-20 (High).** See D2 for the loss sequence.
- *Fix in the draft.* State rule (1) as a platform requirement in §8.6.3 item 5, with the loss sequence. Say that "keep" means durable before the next call, and that any call, `tick` included, can remove the body.
- *Fix in the plan.* The stage 1 plan must add a durable keep of each `Received` before the next `on_carrier` in the fetch cycle. Keep the DELETE at the end of the cycle.
- *Units.* Add the two units in D7. The acceptance harness's platform must model a durable keep with its own cut point, not keep bodies in memory.
- *Owner's choice.* An alternative removes the hazard rather than stating it: the removal waits for the next `tick` only, or for a thin platform signal. That reintroduces part of what A0 removed, so it is the owner's decision, not this review's.

**INB-21 (Low).** Add the redelivery cases of D2 to §8.6.3. Say the platform must remember, durably, the last released id per session. Define `record_plaintext_bytes` as excluding the 27-byte record frame and the 46-byte hot envelope. Say an over-declared figure makes a receipt fail at m1 with `Io`, which the inbox does not prevent.

**INB-22 (Low).** In §8.6.3 item 4, say the tick removal is made for every loaded session holding a released body, whatever its state, before `release_next_held` and before any of `poll_row`'s early returns. Say what happens to a `ram_halt` session's body (no commit; it stays until reboot; the reboot releases it again).

**INB-23 (Low).** Apply the wording in D8 to the threat-model line, residual risk 12 and P11.

### What must change before any test is written

1. INB-19: put the held body and its released flag under the receipt's undo; correct design section 4 (2) and §8.6.3 item 1; add the refused-receipt unit.
2. INB-20: state the keep point as a platform requirement with its loss sequence in §8.6.3 item 5 and design 5.4; add a durable keep before the next offer to the stage 1 mailbox plan; make the acceptance platform model a durable keep; add the two units. Or the owner picks the alternative in INB-20.
3. INB-22: place the tick removal outside every `poll_row` early return and say what a `ram_halt` session does.
4. INB-21 and INB-23: the redelivery cases, the dedup memory, the slot figure's definition, and the claims wording.
5. Add the other missing units of D7 to section 11.1 before the units are frozen.

### Decisions that are the owner's (delta)

- Whether to accept the keep-before-next-call rule (INB-20) or move the removal to the next `tick` or a platform signal.
- A maximum tick interval (O-3), which sets P11's time bound.
- Whether P11's text, as corrected, is acceptable (the cryptographer's view first, C-1 to C-4).

### What this delta did not cover

- Nothing was compiled or run. The m4b and m3 suites were not read unit by unit.
- How `on_carrier` hands outputs back when a later commit in the same call fails: whether a `Received` already produced still reaches the platform. If it does not, the body is not released and the boot releases it, which is safe; the text should still say which.
- The cryptography, the real device and the mailbox layer, as in the first review.

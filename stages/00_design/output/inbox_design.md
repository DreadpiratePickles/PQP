# The persistent inbox: design note

**Unit.** None yet; proposed here as plan units I-U1 to I-U4 (section 11). Written 2026-11-28 by the inbox design session, which writes no code and edits no existing specification, test or source file. The owner approved designing it on 2026-11-28 ("Yes, design it"). Branch `pqp/inbox-design`, cut from `origin/pqp/s1-u1-build` with `origin/P=QP` merged.

**State.** Round 3 (2026-11-28), applying the delta review of round 2 (`stages/03_verify/output/inbox_design_review.md`, "Delta review of round 2", INB-19 to INB-23) and the controller's ruling on INB-20. The design that stands is A0K: A0 with a platform signal and a refusal while unmarked (sections 0, 3.H, 4). Round 2's A0 is in 3.F; round 1's A1 is in 3.A and section 13; the findings are mapped in sections 14 (round 2) and 15 (round 3). Round 3 is not reviewed. Nothing here is built. Draft specification text: `docs/spec-drafts/v0.4/inbox.md`. Proposed ruling R7-C11: section 12. Every property below is **by design, not reviewed**: it is argued by walking the store mutations (the receipt and boot rows also walked by the reviews against the store code), not shown by a test or a model.

"Line N" is line N of the frozen `docs/spec/cairn-wire-v0.3.md` (SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`), as in `revision7_rulings.md`. "C8 §7.8.x" is `docs/spec-drafts/v0.4/capabilities.md`. Code is cited as `file:line` on this branch's tip before this note.

## 0. The choice in one paragraph

**Round 3: A0 with a platform signal** (section 3.H; the controller's ruling on INB-20). A received user body of a full session is committed **in the same store commit as its receipt**, in the session's own hot record, and released after that commit as `Output::Received { peer, id, body }` with a 41-byte identifier `th || dir || epoch || counter` that never goes on air. A boot that loads a record holding a body releases it again under the same identifier. The body stays in the record, rewritten by every commit of that session and released by every boot, **until the platform calls `Node::kept(id)`**: the platform says it has stored the body durably. The call commits nothing; it marks the held body in RAM. After the mark, the body is removed by the session's next commit, or at the latest by the node's own commit at the next `tick`. While a session holds a body that is not marked, it accepts no further frame: refused before any AEAD trial, nothing committed, entries kept, shown once (row H-05). So a record holds at most one body; there is no capacity setting and no acknowledgement commit. At every cut, either the frame is still acceptable or its body is released at the next boot that loads the session, and no body is removed before the platform said it had stored it. A platform that stores each body and signals before its next call never stalls. An absent or slow platform stalls that session's receive side: on the mailbox the cells stay at the relay (nothing lost within the relay's retention); on LoRa refused frames are gone. With no signal, the plaintext stays on the flash with no time bound. **The deciding argument:** round 2's "keep before the next call" could not be checked by the node and the planned mailbox fetch cycle broke it (INB-20); with the signal, the node removes a body only after the platform has said so, and the cost of a platform that does not say so is a visible stall, not a silent loss.

## 1. The exact failure

### 1.1 The commit a receipt runs

A receipt goes through `Session::receive_inner` (`crates/cairn-core/src/session/receive.rs:168`). Every decision is taken first: AEAD (`:194`), M-05 (`:243`), M-06 (`:249`), the R7-C8 envelope and K-rows (`:265`), the §9 ratchet row (`:287`); the entry is erased in RAM (`:295`), the ratchet's effects applied (`:298`), and then the one receipt commit runs (`:313`, `commit_receipt` at `:376`). The body is taken out of the plaintext only after that commit returned (`:339` to `:349`) and released by `receive_traced` (`crates/cairn-core/src/session.rs:486`) and the node (`crates/cairn-core/src/node/carrier.rs:206` to `:210`, `Output::Deliver`).

`commit_receipt` calls `commit_and_release` (`crates/cairn-core/src/session/commit.rs:150`), which calls `Store::commit_session` (`crates/cairn-store/src/commit.rs:310`). That is the §8 commit procedure (line 667 to 672), in this order:

| Mutation | Code | §8 step |
|---|---|---|
| m0: program key slot (r, g+1) | `program_key`, `cairn-store/src/commit.rs:354` | step 1 (line 669) |
| m1: program the cold record, only when the cold state changed (a ratchet step) | `program_record` for `cold_id`, `:366` to `:390` | step 2 (line 670) |
| m1 or m2: program the hot record of generation g+1 | `program_record` for `hot_id`, `:396` to `:409` | step 3 (line 671) |
| last: destroy key slot (r, g), every copy, reading the ring again after each destroy | `destroy_generation`, `:411`; `destroy_slots`, `:1057` | step 4 (line 672) |

Any error after m0 poisons the store (`poison_from`, `:135` to `:145`; README "Failures while running"). `commit_and_release` then returns `Reject(M09)` and releases nothing (`session/commit.rs:185` to `:194`), `receive_mode` puts the RAM state back as it was before the frame (`receive.rs:159` to `:162`), and the node reports `Disposition::NotCommitted` (`node/carrier.rs:120` to `:122`, `after_error` `:145` to `:151`) and `Status::StoreError`. The node must reboot (README "Failures while running").

Boot (line 676 to 682; `crates/cairn-store/README.md` "Boot") loads the highest generation G whose record opens under its own valid key slot, commits it as H+1 and only then destroys every slot below H+1.

### 1.2 A user message (DATA, no ratchet change)

Three mutations (`stages/02_build/loop/s1a/progress.md`, Build, line 116: "a user message: 3 mutations; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3 Accepted+consumed").

| Cut (plain or torn) | On the medium | Boot loads | Entry | Body | Today |
|---|---|---|---|---|---|
| m0 | slot g+1 absent or invalid | g | held | in RAM, lost with power | Frame acceptable again. Not lost by the node: on the mailbox the cell is kept (`NotCommitted`) and fetched again; on LoRa it is lost only if nobody sends it again, as a frame that never arrived |
| m1 (hot record) | slot g+1 valid, record g+1 absent or does not open | g (line 678) | held | lost with power | As above |
| **m2 (destroy slot g)** | record g+1 complete; slot g zeroed, partly zeroed (invalid) or intact | **g+1** | **consumed** | **lost with power; never released** | **Lost.** The call returned `Err(M09)` (`NotCommitted`); after the boot the frame finds no tag (M-03), the relay's cell can no longer be opened and is kept until retention (draft §4.6 "Residue"), and nothing tells the user |
| after the call returned (n = 3) | g+1 | g+1 | consumed | released in RAM as `Output::Deliver`, once | Lost if the application had not yet kept it when power went (the core's guarantee ends at the handover) |

### 1.3 A DATA_RK that steps the ratchet

Seven mutations in the s1a sweep (progress.md line 117: "0..2t NotCommitted; 3 and 3t NotCommitted+consumed; 4..7 Accepted+consumed"): the receipt commit is m0 key slot, m1 cold record (the ratchet state changed, `apply_ratchet` `receive.rs:298`, `changed_cold` `session/commit.rs:283`), m2 hot record naming the new cold slot, m3 destroy; m4 to m7 belong to the emission commit that follows (`session.rs:488`). A cut at m1 or m2 leaves the old hot record naming the old cold record (line 674, "the cold record is written between key and hot record"), so the old generation loads with entry, ratchet and cold state all old. A cut at m3 is the m2 row of 1.2: generation g+1 loads, the ratchet has stepped (`cs := c+1`, line 737), the entry is consumed, and the body (DATA_RK's user body, line 514) is lost. A cut in m4 to m7 is after the receipt commit returned and the body was put in `Released.deliver`; the emission commit failing does not withdraw the body (`m3_failed_emission_commit_still_delivers_body`), but it is in RAM only.

### 1.4 The last frame of a §11 object

Today no user object exists: v0.3 §11 carries only Braid objects (line 976, line 1018), and the code drops CHUNK and ACK before any lookup (`node/carrier.rs:76` to `:78`; `Session::on_frame` returns `NotImplemented`, `session.rs:413` to `:416`). R7-C8 item 1 and C8 §7.8.1 already say that an object §11 delivers to the user is an application message. If one existed, it would differ from 1.2 in two ways. (1) The object exists only when the receipt of its k-th distinct chunk completes it, and it is up to 16,384 bytes in the header field, 15,936 reachable (line 58, line 961), so the body at stake is up to 15,936 bytes, not one frame's body. (2) Every earlier chunk's frame was consumed by its own committed receipt while its payload lived only in the RAM reassembler (line 627: "Partial chunk reassembly is never stored"; line 983 item 5: "Across a reboot the reassembler starts empty"). So a cut between chunks loses durably accepted frames' payloads too; for Braid objects the sender's rateless emission refills them (§10.5), for a user object nothing in v0.3 would. The inbox of this note covers the last chunk's receipt exactly as 1.2 (the object enters the inbox in that receipt's commit); the loss between chunks is a §11 matter, listed in section 9 and not solved here.

### 1.5 With power on: the destroy fails

S1A-1 (`stages/03_verify/output/s1a_review.md`, lines 60 to 65): an `Io` error from `destroy_slots` with the device powered gives the m2 row of 1.2 without a power loss. The commit returns `Err`, the store is poisoned, RAM is put back, nothing is released, the disposition is `NotCommitted`; after the reboot the store requires, generation g+1 loads and the frame finds no tag. Probe `p3_destroy_failure_delivers_once_across_reboot` (`crates/cairn-core/tests/s1a_review_probes.rs`, `#[ignore]`) shows it. The same holds for an `Io` error at m1 that was in fact a complete write: the store cannot tell (README "Failures while running": "the outcome of the failed call is not known from its error").

### 1.6 What the measurement says

On `internet-basic` (a held-out run of 600 conversations, figures given by the controller): 228 of 43,204 messages lost, all at the m2 row, across 1,499 injected power losses. The acceptance checker lists their cells as "in doubt" (`crates/cairn-accept/src/driver.rs:925` to `:933`; decision 1 of the S1-U1 build, `stages/02_build/loop/s1/progress.md`). The frozen text allows it: line 579 makes "commit before deliver" the rule, so a power loss can make a frame acceptable at most once, and says nothing of at least once; `docs/status.md` row 40 names it.

### 1.7 The goal, restated

A power cut or store failure at any point of a receive never loses a message the node has durably accepted (its entry consumed on the medium), never hands the application one body as two messages, and keeps every byte of plaintext or key that outlives the receipt named, bounded by a stated event, wiped at that event in a commit, and listed as a limitation. Commit before release stays (line 579). Fail closed: an error on a decision path delivers nothing new.

## 2. What the candidates are judged on

For each candidate: every cut of the receipt (and of its own new commits), plain and torn, and the store failing at each step with power on; what is lost, duplicated or exposed; the atomicity argument; flash work per message; size against the largest body per carrier profile; forward secrecy; the interaction with the destroy rule (line 672, line 679, "Ruling 3 of the store review replaced" in `decisions.md`: "Erasure wins over availability"); the effect on `Disposition` and on the mailbox delete rule (draft §4.6).

**The largest received body, from the texts.** A full-session receiver refuses an authentic body field longer than its own `max_body` (K-05, C8 §7.8.5 last item), and states `max_body = max_frame - 21 - 33` (C8 §7.8.2 "What a side states": 21 is "Frame: message" Total, line 484; 33 is "Frame: DATA_RK plaintext" Total, line 516). The body field holds the one-byte application type (C8 "Frame: application message", Total 1), so the largest user content a node can receive is `max_frame - 55`. A mailbox session keeps its §12 profile's statement (draft §6.2, first item), so the mailbox adds no larger case.

| Profile | Largest Cairn frame (line, code) | Own `max_body` | Largest content |
|---|---|---|---|
| Meshtastic | 233 (line 992; `crates/cairn-core/src/profile.rs:22`) | 179 | 178 |
| MeshCore | 182 (line 993; `profile.rs:33`) | 128 (the C8 floor, C8 §7.8.3) | 127 |
| Reticulum | 465 (line 994; `profile.rs:44`) | 411 | 410 |
| Fast link | 65535 (line 995; `profile.rs:55`) | 65481 | 65480 |
| A §11 user object (none exists) | — | — | 15,936 reachable (line 58) |

The values 178 and 127 agree with `crates/cairn-delivery/README.md` ("178 on Meshtastic") and R7-C8's cost line ("MeshCore 127").

## 3. Candidates

### 3.A The body in the receipt's own commit, in the session's record

**Mechanism.** Between the last decision and the receipt commit (`receive.rs:313`), the user content is appended to an inbox section of the session's hot state, keyed by the opening entry's (epoch, counter) (`position_of`, `:286`). The receipt commit then writes the consumed entry and the body in the same hot record of generation g+1. The body is released after the commit returns, as today, now with its identifier. A later **ack commit** (a hot-record commit of the same session) removes it. At boot every entry still in the inbox is released again, with the same identifier. On a failed receipt commit the undo that `receive_mode` already restores (`receive.rs:159` to `:162`, `undo_point` `session/commit.rs:112`) removes the entry from RAM with the rest of the hot state, because the entry is hot state.

**Walk: the receipt (DATA; for DATA_RK add m1 = cold record before the hot record, same result).**

| Cut, plain or torn | Boot loads | Entry | Inbox after boot | Lost | Twice | Exposed |
|---|---|---|---|---|---|---|
| m0 | g | held | no entry | nothing durable: frame acceptable again (mailbox: cell kept); on LoRa as a frame that did not arrive | no | nothing new |
| m1 (hot record g+1 incomplete) | g | held | no entry | as above | no | nothing new: record g+1 does not open, and its key slot is destroyed by boot step 2 |
| m2 (destroy slot g) | g+1 | consumed | body, id | **nothing**: released at boot | no: one entry, one id | body on flash until its ack |
| after the call returned | g+1 | consumed | body, id | nothing: released in the call and again at the next boot until acked | no: same id | as above |

**Walk: the ack commit (a0 key slot, a1 hot record without the body, a2 destroy).**

| Cut | Boot loads | Inbox after boot | Result |
|---|---|---|---|
| a0, a1 | g+1 (or the generation before the ack) | body, same id | released again, same id; the application acknowledges again (section 5) |
| a2 | the ack's generation | no entry | nothing released again; the key of the last generation that holds the body survives until boot step 2 destroys it (line 679) |
| after it returned | — | no entry | done; the old key was destroyed in a2 |

**With power on.** A refused receipt commit that wrote nothing (`NoErasedLocation` at m0, which does not poison) is `NotCommitted` with the entry held and no inbox entry, as today. An `Io` error at m1 or m2 poisons the store: the outcome is unknown, RAM is put back, the node reboots, and boot decides by the rows above; either the frame is acceptable again or its body is in the inbox. S1A-1 then loses nothing: the body is released after the reboot.

**Atomicity.** The §8 commit's own one-loadable-generation property (line 674: "every power-loss point leaves one loadable generation") is the whole argument. The entry's erasure and the body's presence are fields of one plaintext sealed in one record; no generation exists in which one is true and the other false. Nothing is reconciled.

**Placement variants.** (A1) *Hot record*, as above. (A2) *Cold record*: written at step 2 before the hot record that names it (line 670, line 674), so it is equally atomic; bodies are not resealed by other commits, but every user receipt and every ack rewrite the whole cold record, which holds the Braid state (about 7.3 KB, line 687). (A3) *A third per-session record* with its own key in the hot record, like the cold key: the cheapest in bytes and as atomic, but it changes the store's commit API, its hot envelope (README "Plaintext encodings"), the record-id scheme (line 634) and boot step 3 (line 680), adds a `cairn/v1/store/...` label to the registry (§3), and so reopens the reviewed store (U7). A1 is chosen (section 4).

**Flash work per message (A1).** The receipt commit is unchanged in count (one 50-byte slot program, line 652; one hot record; one destroy) and its record grows by the entry (10 bytes plus the content, section 5). One ack commit per message, or one per batch of acknowledged messages of a session: one slot program, one hot record program, one destroy. While a body waits, every other commit of that session (its sends, its RESYNC emissions) carries it as well.

**Size (A1).** The hot record bound of line 687 (11,932 bytes of plaintext) grows by the inbox section, at most `1 + capacity x (10 + largest content)`: with the defaults of section 5, 753 bytes on Meshtastic, 549 on MeshCore, 1,681 on Reticulum (capacity 4), and 65,491 on a fast link (capacity 1). The fast-link figure is a real cost: such a device's hot record slots must hold about 77 KB while a body waits. A §11 user object, if one is ever defined, would add up to 15,946 bytes per waiting object.

**Forward secrecy.** The entry's key is erased in the receipt commit exactly as today (line 579; M1, line 611, unchanged for keys). What outlives the receipt is the **plaintext body**: in RAM and in every hot record the session writes until the ack commit, each sealed under a wrapping key destroyed when superseded (line 672). A device seized in that window gives up the waiting bodies of each session (at most `capacity` each): a flash dump opens them, because the wrapping keys live on the same flash (P7, P10). Today a seized device gives up nothing of an accepted body on flash; in RAM, the body until the application has taken it. After the ack commit's a2, no key on the medium opens the body; after a cut at a2, not after the next boot completes. Compared with P10: an outbox body waits with no bound while its session is capped; an inbox body waits until the application acknowledges it, and the session's receive side stops at `capacity` (section 5), so at most `capacity` bodies per session are ever exposed.

**Destroy rule.** Unchanged and used as it is: the ack's erasure is a superseded key destroyed in a2 (line 672) or by boot step 2 (line 679). No key is kept alive for the inbox.

**Disposition and mailbox.** `Accepted` (the receipt commit returned) now also means "the body, if any, is durable in the inbox". The asymmetry stays (a cut at m2 is `NotCommitted` although durable) but no longer loses a message: the cell is kept, finds no tag after the boot, and stays at the relay until retention; the delete rule is unchanged and deletes nothing more.

**Other costs.** The hot record's codec gains a section (section 7.4: no change of bytes while it is empty). R7-37 (i)'s "no store record ... of a session holds a body that the session has not sealed" concerns outgoing bodies and is not touched; the note states the inbox as a separate rule so that nobody reads (i) as forbidding it.

**Round 2 note on 3.A.** This section is round 1's analysis of A1, kept as written. Corrected by the review: the first entry costs 11 bytes plus the content (INB-18); the base is the code's 10,317-byte fullest record, not line 687's 11,932, so at capacity 4 Reticulum needs 11,998 bytes, above line 687; "at most `capacity` bodies per session are ever exposed" means at one time (INB-6); `th` is in the cold record (INB-12). A0 (3.F) keeps 3.A's receipt walk and replaces the acknowledgement.

### 3.B A separate inbox region, written before the receipt and reconciled at boot

**Mechanism.** A second `cairn_store::Store` on a region of its own, as R7-C9 does for the outbox (`u6_outbox_design.md` section 6). Before the receipt commit the node commits a **Pending** inbox entry (peer, `th`, epoch, counter, body); then the core's receipt commit; then release. At boot every Pending entry is reconciled against the core: if the loaded session still holds the entry (epoch, counter), the receipt did not land and the entry is discarded; if it does not, the receipt landed and the entry becomes Ready and is released. The application's ack erases the entry (`delete_session` on the region).

**Walk (P = the inbox create commit, m = the receipt commit, E = the erase).**

| Cut | Core after boot | Inbox after boot | Reconciliation | Lost | Twice | Exposed |
|---|---|---|---|---|---|---|
| inside P | g, entry held | none, or Pending (M1-F13: a create can be durable although it failed) | held: discard | nothing durable | no | plaintext on flash for a frame not accepted, until the discard commits |
| after P, at m0 or m1 | g, held | Pending | held: discard | nothing durable | no | as above |
| m2 (destroy) | g+1, consumed | Pending | not held: Ready, release | nothing | no | body until its ack |
| after the call returned | g+1 | Pending (or Ready) | not held: Ready | nothing | no | as above |
| inside E | — | entry or none | — | nothing | same id again | body for one more boot |

**With power on.** A refused receipt commit (nothing written) leaves a Pending entry whose frame is still acceptable. It must be discarded **before any other commit of that session**; otherwise a later receipt or a skipped-key eviction (line 586) or a RESYNC that moves the window (line 605) can make the entry "not held" without this frame ever being accepted, and the reconciliation would then release a body whose receipt never landed. If that discard fails, both stores must stop until a reboot. A session deleted or replaced while an entry is Pending leaves nothing to reconcile against: the entry must be settled before the deletion's commit, which couples every core deletion path to the inbox.

**Atomicity.** Not by construction: two stores, two commits, and a rule that decides which happened. The rule is correct only if (i) reconciliation runs after the core's boot and before any frame or send of that session, (ii) "the loaded state holds the entry" is equivalent to "the receipt commit did not land", which holds only because the only commits between them are boot commits, which change no entry, and (iii) every runtime failure path discards or stops. Each is a new obligation on the core, the node and the inbox, and a mistake in any one is a duplicate or a loss.

**Flash work per message.** The receipt commit unchanged; a create on the region (`create_session`: one key slot, the cold record with the body, the hot entry record, then a global commit: one more slot, the global record, one destroy) and an erase (`delete_session`: a global commit, then the entry's key slots destroyed): three slot programs, four record programs and three destroys more per message than today, as R7-C9's cost line counts for the outbox. **Every global commit reseeds** (README "What a commit does"), so every received message draws entropy, and while the RNG test fails the node can take no user message at all (it can today). Preallocated rows would avoid the draw and the global commits (two session commits per message instead), at the cost of a fixed region.

**Size.** Any body up to the region's record slot size, outside the session's hot record; the session records keep their bound.

**Forward secrecy.** As A for accepted bodies, plus the bodies of frames whose receipt then failed, on flash from P until the discard or the next boot.

**Disposition.** As A once reconciled; before reconciliation the node must not report `Accepted` for a frame whose Pending entry it has not settled.

### 3.C Keep the means to re-open the frame until the application acknowledges

**Mechanism.** The receipt commit marks the opening entry "accepted, not acknowledged" instead of erasing it, keeping its key and nonce (44 of the entry's 48 bytes, line 554 to 556); the application's ack erases it. After a cut the frame is fetched again from the carrier, reopens under the kept entry, and is released with the same identifier.

**Walk.** m0, m1: as A. m2 and after the call returned: the entry is kept and marked; the body is not stored. On the mailbox the client must then not DELETE the cell until the application has acknowledged (a change to the delete rule of draft §4.6, which deletes on `Accepted`), and the next fetch reopens the frame: nothing lost. **On LoRa the frame is gone** after it was heard: the outbox emits a sealed frame once per open and never on a timer (R7-C9 item 5, O-4), so the body is lost exactly as today. That fails the goal's LoRa clause.

**Forward secrecy.** A message key outlives the receipt until the ack; with the recorded ciphertext (on air, and at the relay while the cell is kept) it yields the plaintext, so the exposure equals A's plus the relay copy. **Replay.** A replayed frame now opens again (it must, to be redelivered), which changes line 581 ("A replayed frame finds no tag because its entry has been erased") and M2 (line 613) into "delivers at most one body per id"; every replay costs an AEAD trial and a redelivery. Kept entries also count against the 64 skipped keys (line 586) or need a cap of their own, and change the tag table.

**Flash work.** One ack commit per message, as A; 44 bytes per kept entry instead of the body.

### 3.D Report "committed, cleanup failed" when only the old slot's destruction failed

**Mechanism.** `commit_session` returns a distinct result when steps 1 to 3 returned and step 4 failed with power on: the new generation is durable, the old key may survive. The core then releases the body from RAM (and the disposition is `Accepted`), and the store stays poisoned so that the node reboots and boot step 2 destroys the surviving key.

**What it covers.** Only the power-on case of 1.5 (S1A-1, probe P2/P3): an `Io` error returned by `destroy_slots`. **What it does not cover.** A power cut at m2 (the 228 measured losses: the call never returns on a device, and RAM is gone); an `Io` error at m1 that in fact completed (the store cannot tell); a cut after the call returned and before the application kept the body; an application crash.

**Forward secrecy.** No new exposure: the surviving old key and its record (which still holds the frame's entry) exist on the flash whether or not the body is released, today as with D, until the boot.

**Cost.** It changes the reviewed store's error contract ("`Some(error)`: the outcome of the failed call is not known from its error", README) for one case, and the core's commit path for it. Small, but it is not the goal.

### 3.E Rejected at a glance

- **Reorder the commit** (release, then destroy): a release from RAM is not durable; it moves the loss from m2 to "power cut after release and before the application kept it", which is 1.2's last row.
- **Write the body to the inbox after the receipt commit, before the destroy** (split the store commit into seal and retire): a cut between seal and inbox write is the m2 row again.
- **The application keeps the body before the core commits** (a two-phase `prepare` / `commit` API): the body is then the application's before the frame is accepted, which is B with the reconciliation moved into the application, and it holds a session mid-receipt across a call boundary.

### 3.F Round 2: A0, the same commit with no acknowledgement

**Round 3 note.** Kept as written in round 2. Its removal rule is superseded by 3.H. Its platform rule (1), "keep before the next call", cannot be checked by the node, and the planned fetch cycle breaks it (INB-20). Its receipt, boot and removing-commit walks still hold, and 3.H relies on them.

Recorded by the review (`stages/03_verify/output/inbox_design_review.md`, task 9, "A simpler design the note did not list") and set by the controller for round 2: the owner asked for a fix to messages lost at a power cut during receipt, not for a message-holding feature.

**Mechanism.** As A1 up to the release: the content is added to the session's hot state after every decision row and committed in the receipt's own commit (3.A); it is released with its id after that commit returned, and again by every boot that loads a record holding it. It is then **removed without any acknowledgement**: no `ack` call, no capacity above one body per session, no row I-01, no receive-side stall. Two erase rules are compared. In both, a body counts as *released* once the call that output it has returned (in-call release) or once boot returned (boot release); the commits made inside that call or that boot (the DATA_RK emission commit, `session.rs:488`; the boot commit, line 679 to 680) still carry it, because they come before the handover.

- **(i) Next commit.** The body leaves the record at the first commit of that session made by a later call, of any kind: the next receipt, a send, a RESYNC emission, a statement, a halt commit.
- **(ii) Next commit or next tick.** As (i), and in addition `Node::tick` makes a hot commit of its own for every session still holding a released body, before that session's other tick work (`node/carrier.rs:387`, `poll_row`). So the body leaves the record at the first later commit or the first tick after the release, whichever comes first.

At most one body is in a record at one time under both rules: a second body arrives only in a receipt commit, a receipt commit is made by a later call than the release of the previous one (one frame per `on_carrier` call), and that commit is itself the removing commit of the previous body. So the section holds zero or one entry, and no capacity or full-inbox row is needed.

**Notation.** m0, m1, m2: the receipt commit's key slot, hot record, destroy (3.A; DATA_RK adds the cold record before the hot record, with the same results, review table 1a). R: the release. E: the removing commit, e0 key slot, e1 hot record without the body, e2 destroy; under (i) E is the next later commit, under (ii) it is that or the tick's own commit. The platform is the firmware that calls `Node`; the application is whatever it hands `Received` to.

**Walk 1, the receipt (both rules).**

| Cut, plain or torn | Boot loads | Entry | After boot | Lost | Twice |
|---|---|---|---|---|---|
| m0, m1 (or the cold record) | g | held | no body; frame acceptable again (mailbox: the cell is kept and offered again; LoRa: as a frame that did not arrive) | nothing durable | no |
| m2, or `Io` at m2 with power on (S1A-1) | g+1 | consumed | body released by boot, id | nothing | no |
| m2 complete, call not yet returned (DATA_RK emission commit m4 to m7, or its failure) | g+1 or g+2, both holding the body (it is not yet released, so the emission commit carries it) | consumed | body released by boot, same id | nothing | no: same id |
| after the call returned, before E | g+1 (or later, all holding it) | consumed | body released again by boot, same id | nothing | same id again |

**Walk 2, the removing commit E (both rules; under (i) E is also some other commit of the session, which carries its own content as well).**

| Cut in E | Boot loads | After boot | What still opens the body |
|---|---|---|---|
| e0, e1 (plain or torn) | the generation before E, holding the body | released again, same id; removed again by the next E (under (ii): the first tick after that boot) | the loaded record, until that E |
| e2 (plain, torn, or `Io` with power on) | E's generation | not released | the superseded slot (intact or partly zeroed, then invalid) and its record, until boot step 2 (line 679) completes |
| after E returned | — | — | nothing on the medium, within the store's destroy rule: a superseded slot that failed its check twice at e2 is not destroyed (`destroy_generation` matches valid slots only, `crates/cairn-store/src/commit.rs:1042` to `:1044`) and stays until the next boot (review task 1b); the destroy itself is unverified on the ESP32-S3 (line 684, §15) |

**Walk 3, a boot that releases and is itself cut (both rules).** The boot commits carry the body (they come before the release); the release comes after every boot commit returned (review table 1c). A cut during the scan, in the boot commit (H+1 programmed, record not or torn), or in the destroy of lower slots: the next boot loads the same content and releases the same body under the same id. A cut after the release and before E: the same. A session out of service at a boot (S-04, a read error) releases nothing at that boot and releases at the first boot that loads it. A session lost at a boot (S-01, S-02 for a reason of its own) releases nothing; its one body stays on the flash until the session is deleted (R7-20).

**Walk 4, two receipts in a row.** X was released in call k (or by boot); Y's frame arrives in a later call; Y's receipt commit is X's E (it removes X and adds Y).

| Cut in Y's receipt | Boot loads | Released after boot | Verdict |
|---|---|---|---|
| m0, m1, cold | X's generation | X again (same id); Y's entry held, frame acceptable again | no loss; X twice under one id |
| m2, `Io` at m2 | Y's generation | Y | X is not released again: it was handed over in an earlier call and the platform made a further call (Y's) only after keeping it (the platform rule below) |
| after return | Y's generation | Y again until Y's E | correct |

Neither rule needs an ordering obligation between sessions: each session's body is removed by that session's own commits.

**Exposure, precisely.**

| | Rule (i) | Rule (ii) |
|---|---|---|
| Plaintext in the loaded record | from the receipt commit until the session's next commit by a later call. **No time bound**: an idle session (a contact who sent one message and then nothing, with no reply sent) keeps it for as long as nothing commits that session, and every boot commits it again (the boot commit carries it) and releases it again, so the last message of an idle session is redelivered at every boot | from the receipt commit until the first later commit or the first `tick` after the release: bounded by the platform's tick interval (a stated event in time, not traffic), plus the cases below |
| Superseded record still openable | after E, until E's e2 returned; after a cut at e2, until the next boot completes; after a check-failing slot at e2, until the next boot | the same |
| E refused without poisoning (`NoErasedLocation`) | until the next commit that succeeds | retried at every tick; until one succeeds, shown (decided here, D-12) |
| E poisoned (`Io`) | until the reboot; then released again, and the cycle restarts | the same; removed at the first tick after that boot |
| Session lost at a boot | its one body, until the session is deleted: no bound | the same |
| Core RAM | the body in the session's hot state until E returned; `Body` zeroizes on drop (`session/notice.rs`) | the same |
| Application RAM and storage | the copies in `Output::Received` are plain `Vec<u8>` owned by the platform, as `Deliver` is today (`node/carrier.rs:207` to `:210`); outside Cairn | the same |
| At one time, per seized device | at most one body per session (at most 64, `MAX_SESSIONS`), each from any time in the past under (i) | at most one body per session, each released less than one tick interval ago (or waiting since the last boot after a failed E), plus one per lost session |

**Flash writes per message.**

| | Rule (i) | Rule (ii) |
|---|---|---|
| Receipt commit | unchanged count; the record grows by 11 + n bytes (layout in section 7.4) | the same |
| Removing commit | none extra: the session's next commit carries the removal | at most one extra hot commit per received user message (one slot program of 50 bytes, line 652; one hot record; one destroy), none when a later call commits the session before the next tick |
| Boot | every boot commit of a session holding a body rewrites it (until E) | the same, until the first tick after that boot |
| Wear in §8's terms (line 692, one hot commit per frame sent or accepted) | unchanged | up to two hot commits per accepted user message instead of one; one per frame for every other frame |

**Hot record growth per profile.** The base is the code's fullest version-3 hot record, 10,317 bytes: computed by the review (finding INB-18) from `crates/cairn-core/src/codec/hot.rs:26` to `:73`, `caps.rs:299`, `resync.rs:120` and `skipped.rs:13`, and checked again here with `python3.11` from the same constants (`ENTRY_LEN` 48, `frame.rs:22`; `ENTRIES_PER_BLOCK` 32, `chain.rs:25`; `FRAME_OVERHEAD` 21, `frame.rs:18`; `CAPS_WIRE` 28; `SKIPPED_CAP` 64). One entry adds 11 + n bytes (the wrapper tag and the 10-byte entry header, section 7.4). Largest content per section 2:

| Profile | Largest content | Fullest hot record with a body | Within line 687's 11,932? |
|---|---|---|---|
| Meshtastic | 178 | 10,506 | yes |
| MeshCore | 127 | 10,455 | yes |
| Reticulum | 410 | 10,738 | yes |
| Fast link | 65,480 | 75,808 | **no**: held only up to the byte budget (section 5.5: 1,604 bytes at the default); above it, today's behaviour |

**What the application must do.** (1) Keep a `Received` body, by its own means, before the platform makes its next call into the node: under both rules the next call can commit the session and so remove the body. (2) Treat a repeated id as the same message (it is released again after a cut between the release and E, and under (i) at every boot of an idle session). Rule (1) is an ordering rule the platform controls, not a timing rule: a platform that hands outputs to the application synchronously meets it.

**What A0 does not give that A1 did.** A0 does not hold messages for an application that is absent or slow. A body is removed at the first later commit or tick, whether or not the application has stored it; if the platform cannot hand it over (a radio node whose phone is away), it must either keep the body itself before calling the node again, or stop calling the node. A0 is the fix for loss at a power cut during receipt; holding messages for an absent application is a separate feature with its own owner decisions (plaintext at rest without a time bound, capacity, what a full store stops). A1's acknowledgement, capacity and I-01 are kept, with their open problems, in section 13 ("Later: holding messages for an absent application (not in R7-C11)").

**Does A0 cover every measured loss case?** Yes, by the walks above: the 228 losses were all at the m2 row (1.6), which walk 1 releases at boot; S1A-1 is the `Io` at m2 row; a cut after the handover and before the application kept the body is the last row of walk 1 (released again, because no later call has committed the session). No sequence was found in which A0 loses a body whose entry was durably consumed while the platform keeps rule (1), apart from a session that does not load (walk 3, shared with A1) and a body above the byte budget (section 5.5, today's behaviour, stated).

**Choice between the rules: (ii).** (i) has no time bound on the plaintext of an idle session and redelivers that session's last message at every boot; (ii) bounds both by the first tick after the release, at the cost of at most one extra hot commit per message.

### 3.G Comparison

| | A0 rule (ii) (chosen) | A1 (hot record, ack) | B (region, reconcile) | C (keep the key) | D (report durable) |
|---|---|---|---|---|---|
| Power cut at m2 (the measured case) | released at boot | released at boot | released after reconciliation | mailbox only, after re-fetch; LoRa lost | lost |
| Io at destroy, power on (S1A-1) | released after the reboot | released after the reboot | released after the reboot | mailbox only | released at once |
| Cut after return, before the application kept it | released again, same id | released again, same id | released again, same id | mailbox only | lost |
| Application absent or slow | **not held**: removed at the next later commit or tick | held until ack | held until erase | mailbox only | — |
| Atomic by | the §8 commit | the §8 commit | a reconciliation rule | the §8 commit and a re-fetch | (not a fix) |
| New durable plaintext | at most one body per session, until the first later commit or tick | up to `capacity` per session, until ack | waiting bodies, and bodies of failed receipts until discarded | none, but a usable key plus a recorded ciphertext | none |
| Extra flash per message | at most one hot commit (none if the session commits first) | one ack commit (or one per batch) | about three slots, four records, three destroys; an entropy draw | one ack commit | none |
| Needs RNG per message | no | no | yes, unless rows are preallocated | no | no |
| Backpressure row | none | I-01 (stalls the session) | none | none | none |
| Changes M2 or line 581 | M2 restated (one body per id, possibly released again); line 581 unchanged | as A0 | as A0 | yes, a replay reopens | no |
| Changes §8 | hot record contents (line 624), boot (line 676 to 682) | hot record contents and bound (line 624, 687) | no (a region outside §8) | hot record contents | the store's error contract |
| Session record size | 11 + n bytes while one body waits | grows to `capacity` bodies | unchanged | +44 bytes per kept entry | unchanged |

### 3.H Round 3: A0 with a platform signal (A0K, the design that stands)

**Why round 2's rule fails.** The delta review (`inbox_design_review.md`, "Delta review of round 2", D2) shows the loss: `on_carrier(F_X)` returns `Received { id_X, X }`; the platform holds X in RAM and calls `on_carrier(F_Y)`, `send`, `pump` or `tick`; that call's commit returns and destroys the slot that held X; power is cut before the platform's own write of X. F_X's entry is consumed and X is gone. The node cannot see whether the platform kept X, and the stage 1 fetch cycle (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md` lines 50 to 57) offers one cell per call in a loop with no keep point between offers.

**The rule (controller's ruling on INB-20).**
1. `Node::kept(id: InboxId) -> KeptReport` (`Marked` or `NotHeld`): the platform says it has stored the body with that id durably. It commits nothing. It sets a RAM mark on the held body if, and only if, a loaded session holds a body under exactly that id; otherwise it changes nothing and returns `NotHeld`.
2. **Until the mark, no commit removes the body.** Every commit of that session (receipt commits of other frames cannot happen, see 3; sends, RESYNC emissions, statements, halt commits, boot commits) rewrites it, and every boot releases it again. The mark is RAM state and is lost at a reboot: after a boot every held body is unmarked again.
3. **While a session holds an unmarked body it accepts no frame** (row H-05): a frame whose tag that session holds is refused for that session before any AEAD trial; nothing is committed; entries are kept; `Disposition::Kept` when no other session takes the frame; `Status::Unkept` shown once per session until a mark. (The first review, task 3b, judged this form, round 1's I-01, the fail-closed one: nothing the session holds moves, so every refused frame can still be opened later.)
4. **After the mark**, the body is removed exactly as in A0 rule (ii): by the session's next commit (the next receipt, which at once holds the new body; a send; any other commit), or at the latest by a hot commit the node makes at the next `tick`.
5. At most one body per session at one time; no capacity setting; no acknowledgement commit.

The round-2 "released" flag is no longer needed: removal now depends on the mark, and the mark can be set only by the platform, which learns the id from a release.

**Notation.** As in 3.F, plus K: the platform's `kept(id)` call; S: the platform's own durable write of the body (outside Cairn), which precedes K.

**Walk 1, a well-behaved platform** (S then K before its next call into the node).

| Step | What happens | Medium | Stall? |
|---|---|---|---|
| `on_carrier(F_X)` | receipt commit returns with X; `Received { id_X, X }` | g+1: entry consumed, X | — |
| S, K(id_X) | X stored by the platform; mark set in RAM | unchanged | — |
| `on_carrier(F_Y)` | the session holds a marked body, so the frame is tried; Y's receipt commit removes X and adds Y | g+2: Y | no |
| or `tick` | removal commit | g+2: no body | no |

A platform that does S and K before its next call never sees H-05. One mark costs nothing on the flash.

**Walk 2, cuts at each step** (both carriers).

| Cut | Boot loads | Released at boot | Platform must | Lost | Twice |
|---|---|---|---|---|---|
| receipt m0, m1 (or cold) | g | nothing; frame acceptable again | — | nothing durable | no |
| receipt m2, or `Io` at m2 | g+1 (X) | X, unmarked | S (if not yet), then K | nothing | no |
| after `Received`, before S | g+1 (X) | X, unmarked | S, K | nothing: no commit removed X, because none can before K | no |
| after S, before K | g+1 (X) | X again, same id | recognise id_X as stored (dedup), K | nothing | same id |
| after K, before the removing commit | g+1 (X) (the mark was RAM) | X again, same id | dedup, K again | nothing | same id |
| removing commit e0, e1 | g+1 (X) | X again, same id | dedup, K again | nothing | same id |
| removing commit e2, or after it returned | g+2 (no X) | nothing | — | nothing | no |
| Y's receipt (removing X) m0, m1 | g+1 (X) | X again; F_Y acceptable again | dedup, K | nothing | same id |
| Y's receipt m2 | g+2 (Y) | Y, unmarked | S, K for Y | nothing (X was marked, so stored) | no |
| a boot that releases X is cut, at any mutation (3.F walk 3) | the same content | X again | dedup, K | nothing | same id |

**Walk 3, an absent or slow platform on the mailbox** (no K for X).

1. X is released; the platform does not signal. X stays in the record; every boot releases it again.
2. The client goes on with the fetch cycle (plan lines 50 to 57). X's cell was `Accepted`, so it is on the delete list and deleted at the end of the cycle; that is safe, because X is durable in the node until the mark.
3. Every later cell of that session is H-05: `Kept`, never deleted on `Kept` (plan line 54). The pass rule (line 55) ends the cycle when a pass accepts nothing. Cells of other sessions are unaffected.
4. The relay's quota for that queue fills; the sender's PUT gets QUOTA (Q-03, shown once to the sender); the sender's outbox entry is sealed, not `NotSent`, so it waits with no time bound and `per_peer` (8) then refuses new messages to that peer (first review, task 3a, mailbox row; `u6_outbox_design.md` T13).
5. Kept cells that outlive the relay's `retention_s` are erased and counted in `expired_total`, shown to the recipient (Q-07; internet-slice draft line 393).
6. When the platform signals K, the next fetch accepts the cells in sequence order.

**Nothing is lost within the relay's retention.** Beyond it, kept cells are erased at the relay and shown to the recipient as expired.

**Walk 4, an absent or slow platform on LoRa** (no K for X; the first review's task 3a LoRa row, restated for one body).

1. Every frame of that session that arrives before K is refused by H-05 and is gone: the outbox emits a sealed frame once per open (R7-C9 item 5), so nothing resends it.
2. The refused frames include statements, DATA_RK and RESYNC frames, so the session's capability exchange, ratchet and RESYNC replies wait (first review task 3a; no deadlock and no permanent desync found there).
3. The sender keeps advancing. Once it is beyond block b + 1, its frames are outside the look-ahead (line 585), so **frames sent after K are M-03 too**, until a RESYNC lands: by the sender's rule (g) after a RESYNC of the receiver, by the sender's reboot, or by the sender reaching its cap and retransmitting (§7.6; first review task 3a).
4. The receiver shows `Unkept` once; the sender is told nothing.

**On LoRa an absent platform loses messages,** both during the stall and after it until a RESYNC lands. Those are frames the node **never accepted**, refused visibly at the receiver. This is the cost of the controller's ruling ("a visible stall is preferred to a silent loss"). A LoRa platform must signal promptly (O-5).

**Walk 5, a platform that never signals, across two boots.** Boot 1 releases X; no K; every frame of the session is H-05; boot 2 releases X again, same id; and so on. The plaintext of X stays on the flash with **no time bound**. Nothing is lost and nothing is duplicated under two ids.

**Soundness check against the controller's three tests.**

- **Loss.** No commit removes a body before K. A platform that sends K without having stored the body discards it knowingly; that is its act, not the node's.
- **Duplicate under two ids.** Not found: the id is fixed by the entry (3.F, review task 1d).
- **Deadlock for a well-behaved platform.** Not found: such a platform signals before its next call, so H-05 never triggers (walk 1). After a boot, H-05 is active until the platform has deduplicated and signalled the boot-released body, and that is one call.

The rule is accepted as ruled.

**Exposure.**

| | A0K |
|---|---|
| Plaintext in the loaded record | from the receipt commit until the removing commit after K returned: the next commit of the session, at the latest the next tick. **No time bound if the platform never calls K** |
| After a cut in the removing commit, or a check-failing old slot | until the next boot completes (then released again if the loaded record holds it) |
| Removal refused without poisoning (H-02) | until a retry at a tick succeeds |
| A session halted in RAM (`ram_halt`) | no commit (5.4); until the reboot, which releases the body again |
| A session lost at a boot | its one body, until the session is deleted |
| At one time, per device | at most one body per session (at most 64, `MAX_SESSIONS`, `crates/cairn-store/src/medium.rs:12`) |
| Core RAM, application copies | as 3.F |

**Flash writes per message.** As A0 rule (ii): the receipt commit grows by 11 + n bytes; at most one removing commit per held message (none if the session's next commit, for example the next receipt, comes after K and before the tick). While a body waits unmarked, every commit of that session and every boot commit rewrites it.

## 4. The choice, fail closed, and why

**Chosen: A0K** (3.H): the body is committed in the receipt's own commit, released with its id, kept in the record until the platform's `kept(id)` signal, and then removed by the session's next commit or at the latest at the next tick; while it is unmarked the session refuses every frame before any trial.

1. **It covers every measured loss** (3.F walk 1; 3.H walk 2): the m2 row (all 228 losses, 1.6) and S1A-1 are released at boot.
2. **No body is removed before the platform said it stored it** (3.H rule 2). This closes INB-20, which round 2's unenforceable "keep before the next call" left open.
3. **Atomicity needs no new rule**: the §8 commit's one-loadable-generation property (line 674), walked against the store code by the review (task 1, D1).
4. **The cost of a bad platform is visible.** A platform that does not signal stalls one session's receive side (H-05, shown) instead of losing a body silently (the controller's ruling). A well-behaved platform never stalls (3.H walk 1).
5. **No capacity, no acknowledgement commit, no randomness per message.** The signal commits nothing; the removing commit is an ordinary hot commit.

**Rejected.**

- **A0 rule (ii) of round 2 (removal at the next commit or tick, no signal):** loses a body when the platform calls the node before its own durable write (INB-20, delta review D2), which the planned fetch cycle does.
- **A0 rule (i):** as round 2.
- **A1 (acknowledgement commit, capacity, I-01 for a longer queue):** holds several messages for an absent application. That is a separate feature (section 13).
- **The other candidates:** as round 2 (A2, A3, B, C, D).

**Fail closed, restated for A0K.**

1. Nothing is added to the session's state before every decision row of the receipt has passed (§7.4 steps 1 to 6, the R7-C8 K-rows, the §9 rows, the halting rows). A refusal adds nothing.
2. **Corrected (INB-19).** The held body and its mark are part of the receipt's undo point, together with the codec's hot state. `Session::snapshot` and `restore` (`crates/cairn-core/src/session.rs:327` to `:338`) cover only `codec::encode_hot` and `decode_hot`, so the build must add the held body and the mark to the snapshot, or snapshot the whole wrapped record. A receipt whose commit did not return, whether refused without stopping the store (`NoErasedLocation` at m0) or failed, restores the body slot and the mark as they were before the frame.
   - Without this, the delta review's sequences A and B make a later commit write a body for an entry that was never consumed.
   - Nothing is released in that call.
3. A body is released only after a returned commit (in the call) or from a loaded record after the boot commits returned (at boot).
4. A body is removed only by a commit that begins after its mark.
5. No counter, entry or key is reused.
6. One id is never two bodies.
7. A body above the byte budget is not added at all, so the record never exceeds the declared figure.

## 5. The application interface

### 5.1 Switching it on, and configuration changes

As round 2. `NodeConfig` gains `inbox: Option<InboxConfig>`, default `None`. `InboxConfig { record_plaintext_bytes: u32 }`, default 11,932 (line 687); it is defined in 5.5. The scope is full sessions only (INB-14).

**Configuration changes** (one rule, INB-1). Decoding uses fixed limits only. A held body found at boot is released, then waits for its mark and is removed as usual, whatever the configuration now says; only new bodies follow the configuration.

**Inbox switched off with an unmarked body** (decided here, D-13). The session still refuses frames until the body is marked. Otherwise a body could be removed by a commit before it was stored. A configuration that can hold no body is refused by `Node::boot` (H-04).

### 5.2 Handover

As round 2. The new output variant is `Output::Received { peer, id, body }`. `Deliver` means "not held". `cairn-accept/src/driver.rs:439` to `:467` gains one `match` arm (INB-13).

**When `Received` is output:**
- in the call whose receipt commit returned;
- by `Node::boot`, after boot's commits returned, in session order, before any other output for that session.

**A later commit in the same call fails** (delta review, "did not cover"). If a later commit in the call fails after `Received` was produced (a DATA_RK's emission commit), the release is not withdrawn (today's `m3_failed_emission_commit_still_delivers_body`). If the platform does not see it, the boot releases it again. Either way nothing is lost, because nothing removes the body before the mark.

### 5.3 Identifier

As round 2: `th (32) || dir (1) || epoch (4) || counter (4)`, 41 bytes.

**INB-15, returning: confirmed.** `kept` takes only the id. The node finds the session whose `th` matches and whose held body has that `dir`, epoch and counter. Two sessions never share a `th`: it is new at every pairing run (`node.rs`, `session_th`; first review task 5). A replacing pairing, which lists one fingerprint twice while the new session is Pending (store README "A replacing pairing"), therefore cannot confuse two sessions. A mark is never set on a session other than the one the id names.

### 5.4 The signal, removal, and what the platform must do

```text
Node::kept(id: InboxId) -> KeptReport        // Marked | NotHeld; commits nothing
```

- **`Marked`:** a loaded session holds a body under exactly that id; the RAM mark is set (idempotent).
- **`NotHeld`:** anything else, with nothing changed. Examples:
  - a wrong id;
  - a stale id whose body was already removed;
  - an id from before a rollback;
  - an id of a session not loaded.

**Removal after the mark.** The first commit of that session that begins after the mark writes the record without the body. It can be the next receipt (which adds the new body in the same commit), a send, a RESYNC emission, a statement, a halt commit, or the node's own commit at `tick`.

**Where the tick removal sits (INB-22).** For every loaded session holding a marked body, whatever its state (not Paired, Pending, holding a boot RESYNC, halted by a protocol row, capped), `tick` makes the removing commit first:
- before `release_next_held` (`node/carrier.rs:392`);
- before `poll_row` and before every one of its early returns (`:403` to `:425`: a held boot RESYNC, no session, halted or not Paired, capped within its gap).

**Sessions halted in RAM** (`ram_halt`, `session/commit.rs:199`). The `ram_halt` flag is set when a restore failed, and the state of such a session is no longer trusted. It makes **no** commit, the removal included. Its body stays on the flash until the reboot, which loads the stored generation and releases the body again, unmarked (decided here, D-14).

**Removal failures.**
- **H-02:** a removing commit refused without stopping the store is retried at every tick and shown once.
- **H-03:** one that stops the store is resolved by the reboot, whose boot releases the body again.

**The platform must** (INB-20, as a requirement):
1. **Store, then signal.** For each `Received`, store the body durably by its own means, then call `kept(id)`. Until it does, that session refuses every frame (H-05).
   - "Store" means durable: it survives a power loss.
   - A platform that calls `kept` before its write is durable can lose the body. That is the delta review's D2 loss sequence, moved from the node to the platform's own write.
2. **Deduplicate by id.** Recognise a `Received` whose id it has already stored, treat it as the same message, and call `kept(id)` again. Durable memory of the bodies it stored, keyed by id, is enough. The minimum is the last released id of each session, kept durably, because only the latest body of a session can be released again (delta review D2).
3. **Call `tick`** at its own interval. After the mark, the plaintext is on the flash until the next commit of that session or the next tick (O-3).

**A body that crashes the platform before it signals (INB-17, returning).** The body is released at every boot. The session refuses every frame until the platform signals, so the crash repeats at every boot and the session's receive side stays stalled.
- **What the platform should do:** store first (a byte copy), signal, then process. A crash while processing then does not repeat, because the body is removed after the mark.
- **If storing itself crashes:** the platform may call `kept(id)` without storing, which discards the body knowingly. This is its own decision, and it should be shown to the user.
- **Otherwise:** delete the session, which loses the session and the body.
- Stated, not prevented.

**Late redelivery, every case (INB-21).** A body is released again, long after it was handled, at a boot whose loaded record still holds it. That happens:
1. after a cut between the release and the platform's signal (the normal case);
2. after a cut between the signal and the removing commit's m1;
3. after a cut in the removing commit before m1;
4. while a removal refused by H-02 has not yet been retried with success;
5. when the platform signalled but no commit and no tick followed before the reboot;
6. for a `ram_halt` session (D-14);
7. after a rollback of the flash (P7).

In every case it carries the same id, and the platform's dedup memory (item 2) recognises it.

### 5.5 Byte budget and flash budget

As round 2. A body is held only if `11 + len <= record_plaintext_bytes - hot_bound()`, with `hot_bound()` = 10,317. At the default figure the budget is 1,604 bytes: every LoRa body is held, and on a fast link bodies up to 1,604 bytes. A body above the budget keeps today's behaviour (H-01, `Output::Deliver`, not held, counted and shown once per session), and its loss at a cut is today's.

**On a fast link most bodies may be above 1,604 bytes**, so at the default figure the inbox may protect few of them there (delta review D4).

**The slot figure (INB-21).**
- `record_plaintext_bytes` is the largest **core hot bytes** a hot record slot holds. It **excludes** the 27-byte record frame (line 639) and the 46-byte hot envelope (`crates/cairn-store/README.md` line 188), so a slot must hold `record_plaintext_bytes + 73` bytes.
- The node cannot measure its slots, so the figure is the platform's word. An over-declared figure makes a receipt commit fail at m1 with `Io`, which poisons the store, and the inbox does not prevent it. On the mailbox the same cell then does it again after every reboot (first review INB-2 sequence).
- Per-profile figures as round 2: Meshtastic 10,506 / 10,579, MeshCore 10,455 / 10,528, Reticulum 10,738 / 10,811, fast link 11,932 / 12,005 at the default.

### 5.6 Requirements on the mailbox client and the coordinator (INB-8, returning; INB-20)

**Requirement on plan unit S1-U1's client and on the later delivery coordinator.** In step 4 of the fetch cycle (plan line 54), after an offer returns `Received`, the client stores that body durably and calls `kept(id)` **before it offers the next cell**. The DELETE stays at the end of the cycle (step 6).

**What the client sees if it does not.** The next cell of that session returns `Kept` (H-05). It is kept, never deleted on that disposition, and offered again in a later pass or cycle: no loss within the relay's retention (3.H walk 3).
- Cells of other sessions are unaffected.
- The pass rule (line 55) ends the cycle when a pass accepts nothing. So a client that signals only after the cycle moves one message per session per cycle, which is slow but loses nothing.

**The acceptance harness** must model the platform's durable store with its own cut point, between `Received` and the store and between the store and `kept`, not keep bodies in memory (delta review INB-20).

These are requirements on the plan (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`), which this session does not edit (owner or plan author, O-12).

### 5.7 Two sessions holding one tag (INB-11, returning)

`on_carrier_with_disposition` tries every session that holds a frame's tag within one shared budget of four trials (`node/carrier.rs:83` to `:138`; first review task 4).
- **The rule.** H-05 skips only the candidates of a session holding an unmarked body; the frame is tried against the other sessions that hold the tag, as today. It is `Kept` only if none takes it.
- **If the frame was in fact for the stalled session,** the other sessions' trials fail (counted as today's AEAD failures), the stalled session's entry is untouched, and the frame can still be opened after the mark (mailbox).
- **Unit:** `i-unkept-collision-tries-others`.

## 6. Invariants, the checker and the audit rule

### 6.1 Invariants (by design, not reviewed)

- **I1 Commit before release.** As round 2.
- **I2 One body per id.** As round 2.
- **I3 Nothing held is lost.** If a receipt's commit reached the medium and its body was within the budget, the body stays on the medium until a commit that began after the platform's `kept` for its id. It is output as `Received` in the call if the call returned, and at every boot that loads the session until then.
- **I4 Removed means gone, within the store's destroy rule.** As round 2.
- **I5 One at a time.** A record holds at most one body.
- **I6 Only user content.** As round 2.
- **I7 Refused while unmarked.** While a session holds an unmarked body, no frame is tried for it (H-05): no AEAD trial, no commit, no entry change.
- **I8 Undo covers the body.** After a receipt whose commit did not return, the session's body slot and mark equal those before the frame (INB-19).

### 6.2 The checker (`cairn-accept`)

As round 2 (keys by `(th, dir, epoch, counter)`, `IdConflict`, `DeliveredTwice`, `DeliverBeforeCommit`, `AcceptedLost`, `ReleasedAfterRemoval`, the held-cell rule with `would_open`, `NotHeldLost`), plus:

- **`RemovedBeforeKept`.** A body whose record no longer holds it, while no `kept` for its id was called before the removing commit began. The harness platform logs each `kept`.
- **`UnkeptTried`.** An AEAD trial or a commit for a session that holds an unmarked body. This needs a test-hook count of trials per session.
- **Platform model.** The harness platform stores each body with its own cut point and calls `kept` only after the store. A run with the platform's store cut must show no `AcceptedLost`.

### 6.3 The disposition

As round 2, plus: H-05 gives `Kept` (nothing committed, entries kept). The residue cell's false "expired" report after a cut at m2 is a limitation (O-7).

## 7. Effects on other rulings and the specification

### 7.1 R7-C9 (outbox)

Unchanged in mechanism. **Corrected for round 3:** H-05 is a receiver-side refusal again, so an absent platform makes the sender see QUOTA on the mailbox, with its sealed entry waiting with no time bound and `per_peer` refusing new messages (3.H walk 3). On LoRa the sender sees nothing (walk 4). Boot `Received` outputs go to the platform, not to a carrier, so R7-C9 item 9 is unaffected.

### 7.2 R7-C8 (capabilities)

As round 2. Additionally, H-05 stops statements and their acknowledgements from that peer while unmarked; an owed own statement keeps being resent (60 s doubling to 1 h, R7-C8 item 6) and lands after the mark. H-05 runs after K-04 (an oversize frame is refused for its size first) and before any trial (decided here, D-5).

### 7.3 R7-37 (i)

Untouched.

### 7.4 The hot record encoding

As round 2: the codec, `decode_state`, `decode_hot` and `hot_bound()` are unchanged; the wrapper has tag 0x83 and fixed limits, and there is no empty wrapper.

The mark is **not** stored: it is RAM state, so the wrapper layout is unchanged in round 3.

**Where the wrapper is applied** (delta review D3). It is split off before `decode_state` in the load path (`session/load.rs:71`; `legacy.rs:109` stays on the codec, legacy sessions never hold a body). The undo path (`session.rs:327` to `:338`) carries the held body and mark beside the codec snapshot (INB-19).

**Other suites** (delta review D3).
- The C8 stored-state unit (`c8/session.rs:169`, asserting `hot[0] == 3` with no receipt) is unaffected.
- s1a's twin comparisons stay valid only if both twins run one configuration; the build plan pins it (11.2).

### 7.5 The v0.3 text the draft amends

As round 2 (lines 579, 613, 624, 676 to 682), plus §7.4 after the tag lookup and K-04: row H-05. Line 687 is not amended at the default figure. Line 688 is not amended: a deletion with an unmarked body discards a body the platform may not have stored. It is shown (`Status::InboxDiscarded`) once the removing commit has returned, and for R's promotion by the next call that shows the promotion (amended 2026-11-29, CTO night review M1; the build and the O-6 ruling show it after the commit, never before). Nothing is shown when the commit outcome is unknown because the store stopped (a deletion, a replacing pairing or a promotion), or for a row that did not load. The deletion is the user's act (O-6).

## 8. Frozen oracle units whose expectations would change

As round 2: **none** with the inbox off by default; none touched by this design. The F0 codec units keep their meaning (delta review D3). Read, not run. If the owner makes the inbox on by default (O-1), the oracle writers of s1a, c8, c9, m4b and s1 would re-freeze their units.

## 9. Open questions

**For the cryptographer.**
- **C-1.** Is it acceptable that an accepted message's plaintext outlives the receipt, under wrapping keys on the same flash?
  - It lasts until the platform's signal plus the next commit or tick, with **no time bound if the platform never signals**, and with no bound for a session lost at a boot.
  - Its erasure rests on the slot destroy being a real destroy on the device (line 684, §15, unverified on the ESP32-S3).
- **C-2.** `th` in the id is already public through `Node::session_th`. Should it be hashed under a new label?
- **C-3.** Is there any consequence of resealing one plaintext under successive one-way wrapping keys with the fixed zero nonce (line 641)? While a body waits unmarked, that happens at every commit of the session and every boot.
- **C-4 (returning).** Is H-05's refusal before the trial acceptable?
  - The signal comes from local state. The only outside traces are the absence of replies on air, and at the relay a recipient that fetches and stops deleting (first review task 4).
  - While unmarked, forged frames under a held tag of that session cost no AEAD trial.

**For the owner.**
- **O-1.** Product on; default off.
- **O-2.** P11 and residual risk 12 as written in section 10, including **no time bound if the platform never signals**.
- **O-3.** A maximum tick interval, so the bound after the signal is a time.
- **O-4.** The fast link: the default 1,604-byte budget, larger slots, or A3.
- **O-5.** On LoRa an absent or slow platform loses the frames refused while unmarked, and frames after the signal until a RESYNC lands (3.H walk 4). Accept this, or have the carrier-aware option of the first review's task 3b looked at (let RESYNC frames through on LoRa, which needs `on_carrier` to know the carrier).
- **O-6.** Deleting a session with an unmarked body discards it, shown. Accept this, or refuse the deletion until the body is marked.
- **O-7.** The residue cell's false "expired" report.
- **O-8.** The F0 owner's written confirmation.
- **O-9.** Adopt D as well.
- **O-10.** v0.4 placement.
- **O-11.** §11 objects.
- **O-12.** Add the keep-and-signal step to the stage 1 plan's fetch cycle (5.6) and the durable-store model to the acceptance harness.
- **O-13.** Holding several messages for an absent application (section 13): a later feature.

**Decided here, reversible.**
- D-1. The wrapper.
- D-2. The raw 41-byte id.
- D-4. Removal on a capped or protocol-halted session.
- D-5. Row order K-04, then H-05.
- D-7. Boot release order.
- D-8. The new variant.
- D-10. A configuration that can hold no body is refused.
- D-11. Bodies above the budget are not held.
- D-12. A refused removal is retried at every tick.
- D-13. With the inbox switched off, an unmarked body still stalls the session until marked.
- D-14. A `ram_halt` session makes no removing commit; the reboot re-releases.
- D-15. `kept` takes only the id and commits nothing.
- D-16. H-05 with a tag held by two sessions refuses only the stalled session's candidates (5.7).

## 10. Draft threat-model and claims text (for the owner to apply; INB-23)

**`docs/pq-claims.md`, new row beside P10:**

| ID | Claim | Attacker | Gives up | Where | Status |
|---|---|---|---|---|---|
| P11 | A received message the node has accepted cannot be read from a seized device | Physical | Nothing | Inbox, R7-C11 | **Not provided.** A user message the node has accepted is kept, in its session's record, encrypted under wrapping keys stored on the same flash, which gives erasure, not secrecy against whoever holds the device. Its body is readable from a flash dump from its receipt until the platform has said it stored the body (`kept`) and the next commit of that session in a later call, or the node's commit at the next tick, has returned. **If the platform never says so, the body stays readable with no time bound.** After the signal the bound is the platform's tick interval, open until a maximum is set. At most one body per session is held at one time. After a power loss inside the removing commit, or when the old key slot failed its check at that commit, the body stays readable until the next boot completes. If the removing commit is refused, it stays readable until a retry succeeds. A session halted in RAM, or one that does not load at a boot, keeps its body on the flash until the next boot or until it is deleted. The erasure relies on the key slot destroy really destroying on the device (§8 line 684, unverified on the ESP32-S3). The message key itself is still erased at the receipt. Copies the platform stored are outside Cairn. Rollback is not detected (P7): an earlier key slot and record written back make the node release a removed message again, under the same id | `i-removed-body-is-gone` (I-U2 flash dump), `i-kept-then-tick-removes`, `i-never-kept-two-boots`; Phase 3 flash dump |

**`stages/00_design/output/threat_model.md`, "Captures a device" row, "Gives up" column, add:** "the received message of each contact, from its receipt until the platform has stored it and that session's next commit in a later call or the node's next tick has removed it (with no bound while the platform has not stored it; at most one per session at one time), and that of any session the node could not load".

**Residual risk 12 (new):** "12. A received message is readable from a seized device from its receipt until the node removes it. That happens after the platform has said it stored the message, at that session's next commit in a later call or at the node's next tick. If the platform never says so, the message stays readable with no time bound. If the removing commit is refused, it stays readable until a retry succeeds. After a power loss in that commit, it stays readable until the next boot. A session halted in RAM keeps its message until the next boot, and a session the node cannot load keeps it until the session is deleted. At most one message per session is held at one time. Writing an earlier record back to the flash makes the node release a removed message again under the same id. Neither is detected (R7-C11; P7, P11)."

**Wording.** Nothing here claims the inbox is secure or lossless. I3 is a design property, argued by walking the cuts and checked by the reviews against the store code, to be shown by the units of section 11.

## 11. Units and build plan

### 11.1 Units (described, not written)

Written by an oracle session that does not implement, deep tier. Each names its expected failure on today's code. Every unit asserting a release also asserts that no `Received` appears in a call whose receipt commit did not return. The harness platform models a durable store with its own cut point (5.6).

| Unit | What it shows | Fails today because |
|---|---|---|
| `i-off-by-default-is-unchanged` | with `inbox: None`, outputs and record bytes equal today's | (passes; regression guard) |
| `i-received-after-commit` | `Received` after the receipt commit, with the id `th || dir || epoch || counter` | no `Received` |
| `i-cut-every-receipt-step` | cuts at every receipt mutation, plain and torn, DATA and DATA_RK (emission commit included): before m2 no body and the frame is accepted later; from m2 released at boot | lost at m2 |
| `i-destroy-io-releases-after-reboot` | `Io` at m2 with power on (S1A-1) | lost |
| `i-refused-receipt-leaves-no-body` (INB-19) | a receipt refused at m0 by `NoErasedLocation` (store not stopped), then a send commit and a boot: no body is released for the unconsumed entry; with X marked and held, the refused receipt of Y leaves X, marked, in RAM and on the medium | no inbox |
| `i-unkept-refuses-before-trial` | while unmarked, a held-tag frame of that session is `Kept`, no AEAD trial (test-hook count), nothing committed, entries byte-equal, `Unkept` shown once | no H-05 |
| `i-unkept-moves-nothing` | while unmarked, a burst of frames (user, statement, DATA_RK, RESYNC) leaves skipped keys, window, ratchet and capability state byte-equal | no H-05 |
| `i-unkept-collision-tries-others` | H-05 with a tag held by two sessions: the frame is tried for the other session and accepted if it is its frame | no H-05 |
| `i-unkept-not-removed-by-commits` | while unmarked, a send, a RESYNC emission and a statement commit each keep the body; a boot releases it again | no inbox |
| `i-kept-then-next-commit-removes` | after `kept(id)`, the next commit of the session (a send; the next receipt, which holds the new body) removes it; a reboot after it releases nothing of it | no `kept` |
| `i-kept-then-tick-removes` | after `kept(id)` with no other commit, the next tick commits the removal; a reboot after it releases nothing | no `kept` |
| `i-kept-wrong-or-stale-id` | `kept` with a wrong id, with an id already removed, with an id of another session, and before any release: `NotHeld`, nothing changed, the session still stalled when unmarked | no `kept` |
| `i-cut-between-kept-and-removal` | a cut after `kept` and before the removing commit: the boot releases the same id, unmarked; the session refuses frames until `kept` again | no `kept` |
| `i-cut-every-removal-step` | cuts at e0, e1, e2 of the removing commit (tick's and a send's): before e2 released again, same id; at e2 not | no inbox |
| `i-send-removal-poisons` | a removing commit made by a `send` that poisons the store: after the reboot the body is released again, same id | no inbox |
| `i-never-kept-two-boots` | a platform that never signals, across two boots: released at each boot, same id; every frame of the session refused; nothing lost, nothing under two ids | no inbox |
| `i-boot-then-carrier-without-tick` | a boot releases X, then `on_carrier` for that session with no tick: refused (H-05) if not marked; if marked first, the receipt removes X and holds the new body | no inbox |
| `i-boot-second-power-loss` | a second power loss at every mutation of the boot that releases the body: the next boot releases the same id once | no inbox |
| `i-two-receipts-in-a-row` | X marked, Y's receipt cut at every step: X again before Y's m2, Y after | no inbox |
| `i-tick-removal-every-state` (INB-22) | the tick removal is made for a session not Paired (Pending), holding a boot RESYNC, protocol-halted and capped within its gap | no inbox |
| `i-ram-halt-keeps-body` (INB-22) | a session halted in RAM holding a marked body makes no commit; after the reboot the body is released again | no inbox |
| `i-ids-unique` | ids across a ratchet step, a retained epoch, a skipped key, a RESYNC jump, a replacing pairing, and the two directions | no id |
| `i-only-user-bodies-enter` | 0x01, K-05, K-07, K-09, M-05, M-06, a halting DATA_RK with a user body and §9-only frames hold nothing | no inbox |
| `i-config-change-keeps-the-body` | a body waiting across a reboot with the inbox switched off, the slot figure lowered and the profile changed: released; with the inbox off still refusing until marked (D-13) | no inbox |
| `i-budget-refuses-before-commit` | a body above the budget is not held (H-01, `Deliver`, shown once); the record never exceeds the declared figure | no budget |
| `i-wrapper-strict` | 0x03 records are byte-for-byte today's; 0x83 with `len` 0 or above 65,480, truncated, or with bad inner bytes is S-02; `codec::hot_bound()` unchanged | no wrapper |
| `i-old-build-reads-0x83` | a build without the feature finding a 0x83 record: S-02, `SessionLost` shown, nothing destroyed; after an upgrade the session loads | (records today's behaviour on the old side) |
| `i-erase-refused-retried` | a removing commit refused by `NoErasedLocation` is retried at every tick, shown once | no inbox |
| `i-platform-store-cut` (INB-20) | the harness platform cut between `Received` and its store, and between its store and `kept`: no `AcceptedLost`; the body comes back at boot | no inbox |
| `i-mailbox-keep-between-offers` (I-U3, INB-8, INB-20) | a fetch cycle with two cells for one session: a client that stores and signals between offers accepts both in one cycle; one that does not gets `Kept` for the second, deletes nothing of it, and accepts it in a later cycle; a cut between the two offers loses nothing | no inbox |
| `i-residue-cell-reported` (I-U3) | the m2 residue cell's `expired_total` at retention, as an acceptance cell | (records today's behaviour) |
| `i-removed-body-is-gone` (I-U2) | flash dumps after e1, after a cut at e2, after removal and after the next boot; the m2 heap scan covers the held body in RAM and finds no core copy after removal | no inbox |
| `i-accept-no-loss` (I-U3) | `cairn-accept` with the inbox on over seeds 1 to 200, platform store cuts included: no `AcceptedLost`, `IdConflict`, `ReleasedAfterRemoval`, `RemovedBeforeKept` or `UnkeptTried` | in-doubt class |

### 11.2 Build plan, in dependency order

| Step | Unit | Crates and files | Oracle writer | Loop check |
|---|---|---|---|---|
| 1 | Owner rulings O-1, O-2, O-4, O-5, O-6, O-7, O-12; R7-C11 recorded | — | — | — |
| 2 | Plan amendment: keep-and-signal in the S1-U1 fetch cycle; durable-store model in the acceptance harness (5.6) | `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md` | plan author | single pass |
| 3 | I-U0: the draft §8.6 reviewed (deep tier, a session that did not write it) | `docs/spec-drafts/v0.4/inbox.md` | reviewer | single pass: no executable oracle for prose |
| 4 | I-U1 oracle written and frozen | `conformance/tests/i_*.rs` (new), its `oracle_files.txt` | non-implementer, deep tier | — |
| 5 | I-U1 build: the core | `cairn-core`: `node.rs` (config, `Output::Received`, `kept`, boot release, H-04), `node/carrier.rs` (H-05 before the trials, after K-04; release with id; the tick removal before `release_next_held` and `poll_row`), `session.rs` (undo snapshot and restore carry the held body and mark, INB-19), `session/receive.rs` (append before `commit_receipt`, budget, H-01), `session/commit.rs` (removal by the first commit after the mark; none for `ram_halt`), `session/load.rs` (wrapper split before `decode_state`), a new `inbox.rs` (wrapper encode and decode); `cairn-accept/src/driver.rs` (one `match` arm) | — | **build-down loop**: oracle = the frozen I-U1 units plus `make verify`; units checkable one by one; isolated branch; more than four rounds expected; budget, no-progress and repeated-failure stops in the runner as the loop contract states; protected: existing tests, vectors, the frozen spec, the I-U1 oracle, F0; s1a twin comparisons pinned to one configuration |
| 6 | I-U2: heap and flash-dump audit | `cairn-core/tests` (new file beside `m2_heap_scan.rs`) | non-implementer, deep tier | single pass |
| 7 | I-U3: the checker (6.2) and the harness platform with a durable store and cut points; the mailbox client's keep-and-signal; `would_open` and the per-session trial count as test hooks | `cairn-accept` (`driver.rs`, `accept.rs`), the S1-U1 client, `cairn-core` (`test-hooks`) | non-implementer, deep tier (changes the acceptance judge) | repair loop on the seeds: oracle = a held-out seed run; checker files protected from the implementer |
| 8 | I-U4: docs | `crates/cairn-core/README.md`, `docs/status.md`; claims and threat text applied by the owner | — | single pass |
| 9 | Review of I-U1 to I-U3 (deep tier, separate session); held-out run on `internet-basic` with injected power losses, platform store cuts included | — | reviewer | — |

**Re-freezes.** None with the inbox off by default (section 8). If O-1 makes it default-on, the oracle writers of s1a, c8, c9, m4b and s1 adjust and re-freeze their units before step 5. The I-U1 oracle is frozen at step 4 by its writer and re-frozen only by that writer after a review finding.

**Who may not write what.** As round 2.

## 12. Proposed ruling R7-C11

### R7-C11 Receipt-durable delivery (S1A-1 and the S1 measurement; proposed 2026-11-28 by the inbox design session, round 3 after the delta review of round 2 and the controller's ruling on INB-20; for the controller to record)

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

**Status.** Proposed, round 3. Not reviewed after round 3. v0.3 is not edited.

**Owner items:** O-1 (product on; default off), O-2 (P11 and residual risk 12, including no time bound without the signal), O-3 (a maximum tick interval), O-4 (the fast-link budget), O-5 (the LoRa loss while unmarked), O-6 (deletion with an unmarked body), O-7 (the residue cell), O-8 (F0 confirmation), O-12 (the plan's keep-and-signal step), O-13 (holding several messages, section 13, not in this ruling). Cryptographer: C-1 to C-4.

## 13. Later: holding messages for an absent application (not in R7-C11)

**Round 3.** R7-C11 now holds one body per session until the platform signals (`kept`) and refuses frames while unmarked, so INB-8, INB-11, INB-15 and INB-17 return for that rule and are answered in 5.4 to 5.7 (section 15). What stays here, and is not in R7-C11: a capacity above one, an explicit acknowledgement commit, and what a longer queue stops.

This is A1's acknowledgement, capacity and full-inbox row, kept from round 1 for a later decision. It is a message-holding feature (a radio node holding messages for a phone that is away), with its own owner decisions: plaintext at rest without a time bound, capacity, and what a full store stops. It would build on R7-C11: the same commit and the same id, with removal by acknowledgement instead of by the next commit or tick, and the round-2 fixes (fixed decoding limits, the byte budget, the wrapper outside the codec, the direction byte) would carry over.

**Open problems, from the review, attached to it:**
- **INB-3.** On LoRa a full inbox loses every frame and pushes the sender past the look-ahead (line 585), so frames sent after the ack are M-03 too, until a RESYNC lands; the sender is told nothing. The carrier-aware option (let RESYNC frames, type 0x05 in clear and authenticated as AAD, line 486, through on LoRa) needs `on_carrier` to know the carrier.
- **INB-8.** Capacity 1 on a fast link moves one message per mailbox poll unless the coordinator acknowledges inside the fetch cycle.
- **INB-11.** I-01 with a tag held by two sessions refuses a frame meant for a session with room; I-01 should skip only the full session's candidates.
- **INB-15.** `ack(peer, ...)` and `inbox(peer)` take a fingerprint that may name two sessions during a replacing pairing; route by the id's `th`.
- **INB-17.** A body that crashes the application, acknowledged only after processing, is released at every boot and pull: the application must keep, acknowledge, then process, or have a discard by id.
- **INB-4 (a), (b), corrected.** A sender's entry refused by QUOTA is sealed, not `NotSent`, so R7-C9's 72-hour expiry does not apply (`u6_outbox_design.md` T13): it waits with no time bound, and `per_peer` (8) then refuses new messages. Messages are lost where kept cells outlive the relay's `retention_s` and are erased, shown to the recipient as expired (internet-slice draft line 393). Round 1's "nothing is lost on the mailbox" and "the outbox's expiry applies, shown to the sender" were wrong.
- **Review task 3b.** I-01 is the fail-closed rule on the mailbox (O-4 of round 1 lets RESYNCs and ratchet steps evict the entries of refused frames, lines 586, 590, 605); on LoRa it protects nothing.
- **Exposure.** Up to `capacity` bodies per session at one time (64 x `capacity` per device), with no time bound if the application never acknowledges.
- **C-4 of round 1.** Whether I-01's refusal before the trial is acceptable; the review notes the signal comes from local state and the only outside trace is the absence of replies, and that the relay sees a recipient that fetches and stops deleting.

**Round 1 text of the interface, kept as written** (5.4 and 5.5 of round 1, superseded for R7-C11; its errors are the problems above):

*Acknowledgement.* `Node::ack(peer, ids) -> Result<AckReport, NodeError>`: one hot-record commit of that session removes every listed entry it holds (ids it does not hold counted in `AckReport::unknown`). The commit runs whether the session is live, capped or halted. If the commit did not return, nothing is reported acknowledged; after the reboot boot releases whichever entries the loaded generation holds. At most 16 ids per call. The application acknowledges only after it has kept the body.

*Capacity.* At most `capacity` entries per session; defaults 4 on Meshtastic, MeshCore and Reticulum, 1 on a fast link; range 1 to 16.

*Full inbox, row I-01.* When a frame's tag is held by a session whose inbox holds `capacity` entries, the node refuses it before any AEAD trial, as K-04 does: no trial, entries kept, nothing committed, `Disposition::Kept`, `Status::InboxFull` shown once per session until an ack frees an entry. The whole receive side of that session stops, so no skipped key is evicted (line 586), no RESYNC moves the window (line 605), no ratchet steps.

*Deletion.* Deleting a session with waiting bodies discards them, shown as `Status::InboxDiscarded(n)` before the deletion's commit; a cut between the global commit and the key destroys leaves them openable until boot step 3 (line 680).

*Units of round 1 specific to it:* `i-redelivered-until-acked`, `i-ack-removes`, `i-ack-cut-every-step`, `i-full-inbox-refuses-before-trial`, `i-full-inbox-moves-nothing`, `i-delete-discards-shown`, plus the review's additions (ack on a capped and a halted session, the 16-id limit, I-01 with two sessions holding the tag, the LoRa M-03 run after the ack as an acceptance cell).

## 14. Round 2: the review and what changed

Review: `stages/03_verify/output/inbox_design_review.md` (PASS WITH FIXES; 0 critical, 2 high, 8 medium, 8 low). Controller's direction: evaluate A0 and prefer it unless it fails the goal; move A1's holding feature to a separate section; apply the review to the design that stands.

| ID | Sev. | Done or answered | What changed |
|---|---|---|---|
| — | — | done | A0 evaluated under two erase rules (3.F); A0 rule (ii) chosen (section 4); A1's ack, capacity and I-01 moved to section 13 |
| INB-1 | H | done | Decoding against fixed limits only (`len` 1 to 65,480; 7.4); one rule for every configuration change (5.1): the body is released and removed, no session lost; unit `i-config-change-keeps-the-body` |
| INB-2 | H | done | Byte budget `record_plaintext_bytes - hot_bound() - 11`, checked before the receipt commit, so the record never exceeds the declared slot (5.5); flash budget per profile from the code's 10,317; at the default every record is within line 687; the fast link holds bodies up to 1,604 bytes and keeps today's behaviour above, with the loss case stated; unit `i-budget-refuses-before-commit` |
| INB-3 | M | answered | Applies to I-01 only; A0 has no I-01. Kept as an open problem of section 13 |
| INB-4 | M | done | (a), (b) concerned I-01: corrected in section 13 and in 7.1; (c) the residue cell's false "expired" report stated as a limitation (6.3, R7-C11 Cost), O-7 for the fix; unit `i-residue-cell-reported` |
| INB-5 | M | done | Codec, `decode_state` and `hot_bound()` unchanged; the inbox is a wrapper outside the codec with tag 0x83, which no F0 patch uses; no empty wrapper; F0 units touched: none (7.4), the F0 owner asked to confirm (O-8); unit `i-wrapper-strict` |
| INB-6 | M | done | Claims limited: core copies only in the erase text, application copies outside Cairn; "at one time"; reliance on the slot destroy; the check-failing slot until the next boot; lost sessions with no bound (3.F "Exposure", 6.1 I4, P11, residual risk 12) |
| INB-7 | M | done | Direction byte added: the id is 41 bytes `th || dir || epoch || counter` (5.3); checker keyed by direction (6.2); unit `i-ids-unique` |
| INB-8 | M | answered | Applies to capacity 1 only; A0 has no capacity, so a mailbox page moves every message in one cycle (5.5). Kept as an open problem of section 13 |
| INB-9 | M | done | Held cells decided with `would_open`: a consumed frame with no body is residue; the in-doubt class kept as `NotHeldLost` for bodies above the budget only (6.2 item 5) |
| INB-10 | M | done | Units added: ids, configuration changes, slot budget, a second power loss at boot, two receipts in a row, the halting DATA_RK, K-05, K-07, K-09, M-05 rows, the halted-session removal, the refused removal, the residue cell, wrapper strictness, the dumps after e1 and at e2; "no `Received` in a failed call" asserted throughout (11.1, twenty units) |
| INB-11 | L | answered | Applies to I-01 only; kept as an open problem of section 13 |
| INB-12 | L | done | `th` is in the cold record (`codec/cold.rs:142`; line 625), corrected in 5.3 |
| INB-13 | L | done | `cairn-accept/src/driver.rs:439` to `:467` named; I-U1 adds one arm (5.2, 11.2 step 4) |
| INB-14 | L | done | Full sessions only; `App::Legacy` keeps today's behaviour (5.1, R7-C11 item 7) |
| INB-15 | L | answered | A0 has no `ack` or pull call; the id carries `th`, so nothing is routed by fingerprint. Kept as an open problem of section 13 |
| INB-16 | L | done | I3 reads "at the first boot that loads the session"; boot releases "before any other output for that session" (6.1, 5.2) |
| INB-17 | L | done for A0, open for section 13 | Under A0 a crashing body repeats only if the application crashes while keeping it; the order keep, call, process is stated (5.4). The A1 form is an open problem of section 13 |
| INB-18 | L | done | The base is the code's 10,317 (rechecked); a held body adds 11 + n bytes; Reticulum's 10,738 is within line 687 under A0; the wear line in §8's terms (3.F, 5.5) |

Review task 1 (the central claim held against the store code at every cut) is relied on, not re-walked, for the receipt and boot rows that A0 shares with A1; 3.F walks the rows that are new to A0 (the removing commit, two receipts in a row with removal).

## 15. Round 3: the delta review and what changed

Delta review: "Delta review of round 2 (2026-11-28)" in `stages/03_verify/output/inbox_design_review.md` (ACCEPT WITH CHANGES; INB-19, INB-20 High; INB-21 to INB-23 Low). Controller's ruling on INB-20: replace "keep before the next call" by a platform signal, with a refusal while unmarked.

| ID | Sev. | Done or answered | What changed |
|---|---|---|---|
| INB-19 | H | done | The held body and its mark are part of the receipt's undo point beside the codec snapshot (`session.rs:327` to `:338`); section 4 fail closed (2) corrected; draft §8.6.3 item 1; invariant I8; unit `i-refused-receipt-leaves-no-body` (both of the review's sequences) |
| INB-20 | H | done, as ruled | A0K (3.H): `Node::kept(id)` commits nothing and marks; no commit removes an unmarked body; H-05 refuses every frame of a session with an unmarked body before any trial. Walks for a well-behaved platform, every cut, an absent platform on the mailbox and on LoRa, and a platform that never signals. Platform requirement in 5.4; mailbox client requirement in 5.6 (O-12); units `i-platform-store-cut`, `i-mailbox-keep-between-offers` and the signal units. No sequence found that loses a body, gives it two ids or deadlocks a well-behaved platform |
| INB-21 | L | done | Every late-redelivery case listed (5.4, seven cases; draft §8.6.3); the platform's durable dedup memory stated (at least the last released id per session); `record_plaintext_bytes` excludes the 73 bytes, and an over-declared figure gives `Io` at m1, not prevented (5.5) |
| INB-22 | L | done | The tick removal is made for every session holding a marked body, in any state, before `release_next_held` and before every early return of `poll_row` (5.4); a `ram_halt` session makes no commit and its body is released again after the reboot (D-14); units `i-tick-removal-every-state`, `i-ram-halt-keeps-body` |
| INB-23 | L | done | P11, the threat-model line and residual risk 12 rewritten for A0K: "next commit in a later call or the next tick" after the signal; no time bound without the signal; the tick interval open (O-3); the refused removal; `ram_halt` (section 10) |
| INB-8 | (returning) | done | Requirement on the S1-U1 client and the later coordinator: store and signal each `Received` before the next offer; without it the next cell of that session is `Kept`, no loss within retention (5.6) |
| INB-11 | (returning) | done | H-05 skips only the stalled session's candidates; other sessions holding the tag are tried as today (5.7, D-16); unit `i-unkept-collision-tries-others` |
| INB-15 | (returning) | confirmed | `kept` takes only the 41-byte id; `th` is new at every pairing run, so a replacing pairing cannot confuse two sessions (5.3) |
| INB-17 | (returning) | done | A body that crashes the platform before it signals is released at every boot and stalls the session; store first, signal, then process; a platform may signal to discard knowingly, or delete the session (5.4) |
| D7 units | — | done | Added: refused receipt; platform store cut; two cells in one fetch cycle; boot then `on_carrier` without tick; tick removal for not Paired and held RESYNC; `ram_halt`; old build finding 0x83; a send-made removal that poisons; the heap scan of the held body; and the signal units (refused while unmarked, mark then removal at the next commit and at the tick, wrong or stale id, cut between mark and removal, never signalled across two boots, the mailbox client between offers). Thirty-three units in 11.1 |
| D8 "did not cover" | — | answered | A `Received` produced before a later commit of the same call fails is not withdrawn; if the platform never sees it, the boot releases it; nothing removes it before the mark (5.2) |

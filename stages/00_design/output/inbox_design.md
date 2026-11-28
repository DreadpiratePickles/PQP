# The persistent inbox: design note

**Unit.** None yet; proposed here as plan units I-U1 to I-U4 (section 11). Written 2026-11-28 by the inbox design session, which writes no code and edits no existing specification, test or source file. The owner approved designing it on 2026-11-28 ("Yes, design it"). Branch `pqp/inbox-design`, cut from `origin/pqp/s1-u1-build` with `origin/P=QP` merged.

**State.** Round 2 (2026-11-28), applying the review `stages/03_verify/output/inbox_design_review.md` (PASS WITH FIXES, INB-1 to INB-18) and the controller's direction for round 2. The design that stands is A0 with erase rule (ii) (sections 0, 3.F, 4); round 1's A1 is kept in 3.A and section 13; the review's findings are mapped in section 14. Round 2 is not reviewed. Nothing here is built. Draft specification text: `docs/spec-drafts/v0.4/inbox.md`. Proposed ruling R7-C11: section 12. Every property below is **by design, not reviewed**: it is argued by walking the store mutations (the receipt and boot rows also walked by the review against the store code), not shown by a test or a model.

"Line N" is line N of the frozen `docs/spec/cairn-wire-v0.3.md` (SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`), as in `revision7_rulings.md`. "C8 §7.8.x" is `docs/spec-drafts/v0.4/capabilities.md`. Code is cited as `file:line` on this branch's tip before this note.

## 0. The choice in one paragraph

**Round 2: A0, rule (ii)** (section 3.F). A received user body of a full session is committed **in the same store commit as its receipt**, in the session's own hot record (as candidate A, 3.A), and released after that commit as `Output::Received { peer, id, body }` with a 41-byte identifier `th || dir || epoch || counter` that never goes on air. A boot that loads a record holding a body releases it again under the same identifier. With **no acknowledgement**, the body is removed at the session's first commit made by a later call, or by a hot commit of its own at the first `Node::tick` after the release, whichever comes first. So a record holds at most one body, there is no capacity, no full-inbox row and no receive-side stall. At every cut of the receipt, either the frame is still acceptable or its body is released at the next boot that loads the session; that covers all 228 measured losses (all at the receipt commit's destroy step, 1.6) and S1A-1. The application keeps a released body before the platform calls the node again, and treats a repeated identifier as the same message. A body above a byte budget tied to the platform's record slot (by default every LoRa body; on a fast link bodies up to 1,604 bytes) is not held and keeps today's behaviour. The inbox is switched on by `NodeConfig::inbox`, off by default, so no frozen oracle changes. **The deciding argument:** walk 1 of 3.F releases every measured loss case at boot with no acknowledgement, and every Medium finding the review traced to A1's acknowledgement and backpressure (INB-3, INB-8, INB-11, INB-15, INB-17) disappears with it. A0 does not hold messages for an absent application; that is a separate feature, kept in section 13 and not in R7-C11.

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

## 4. The choice, fail closed, and why

**Chosen: A0 with erase rule (ii)** (3.F). The receipt commit makes "entry consumed" and "body durable" one fact of one record, as A1 did; the body is removed at the first later commit of the session or at the first tick after its release.

1. **It covers every measured loss and needs no acknowledgement.** Walk 1 of 3.F: the m2 row (all 228 losses, 1.6) and S1A-1 are released at boot; a cut after the handover and before the application kept the body is released again because no later call has committed the session. The acknowledgement of A1 adds only the holding of bodies for an application that has not taken them by its next call, which the owner did not ask for.
2. **Atomicity needs no new rule**, as for A1: the §8 commit's one-loadable-generation property (line 674), walked against the store code by the review (task 1). No reconciliation, no new commit on the receive path before the release.
3. **No stall.** At most one body per record at one time (3.F), so no capacity, no full-inbox row, no frozen skipped keys or windows, no QUOTA build-up at the relay, no loss amplification on LoRa. The review's INB-3, INB-8, INB-11, INB-15 and INB-17 all come from the acknowledgement and I-01; they move to section 13 with A1.
4. **Exposure bounded by a stated event in time.** Plaintext of a held body outlives the receipt until the first later commit or the first tick after the release (3.F "Exposure"), at most one body per session at one time.
5. **No randomness per message.** The removing commit is a hot commit of one session; it draws nothing.

**Rejected.**

- **A0 rule (i) (next commit only):** no time bound on an idle session's last body, which is also redelivered at every boot until the session commits.
- **A1 (acknowledgement, capacity, I-01):** holds messages for an absent application, which is a separate feature with its own owner decisions; it also brings the stall and the loss amplification of the review's tasks 2c and 3a. Kept in section 13, not deleted.
- **A2 (cold record):** rewrites the Braid state (about 7.3 KB, line 687) per user receipt.
- **A3 (a third record):** reopens the reviewed store. Under A0 the fast-link case is handled by the byte budget (5.5); A3 stays the option if the owner wants large fast-link bodies held (O-4).
- **B:** two stores, a reconciliation rule, an entropy draw per message, plaintext of frames never accepted.
- **C:** loses the message on LoRa; changes line 581 and M2.
- **D:** covers only the power-on case. With A0 it would only shorten a delay that ends at the next boot; reversible option O-9.

**Fail closed, restated for A0.** (1) Nothing is added to the hot state before every decision row of the receipt has passed (§7.4 steps 1 to 6, the R7-C8 K-rows, the §9 rows, the halting rows); a refusal adds nothing. (2) The entry is hot state, so the existing undo (`receive.rs:159` to `:162`) removes it with the rest when the receipt commit did not return; nothing is released in that call. (3) A body is released only after a returned commit (in-call) or from a loaded record after the boot commits returned (boot). (4) No counter, entry or key is reused: the inbox adds none, and the removing commit is an ordinary commit with a fresh generation. (5) One id is never two bodies (6.1 I2). (6) A body above the byte budget is not added at all (5.5): the record can never outgrow the declared slot, so the inbox adds no `Io` path at m1.

## 5. The application interface

### 5.1 Switching it on, and configuration changes

`NodeConfig` gains `inbox: Option<InboxConfig>`, default `None` (`crates/cairn-core/src/node.rs:55` to `:75`; tests build it with `NodeConfig::new` or `..NodeConfig::new`, so the field is source-compatible). `InboxConfig { record_plaintext_bytes: u32 }`: the largest core hot bytes the platform's hot record slots hold (5.5), default 11,932 (line 687). With `None`, a new body is never added and is output as today's `Output::Deliver`.

**Scope (INB-14).** Full sessions only. A session whose `app_check` returns `App::Legacy` (no Braid, `session/statement.rs:166`; R7-C8 item 1, `test-hooks` only) keeps today's behaviour.

**One rule for a configuration change (INB-1).** Decoding a record never depends on the running configuration: the entry is checked against fixed limits only (7.4). The configuration decides only whether a **new** body is added and up to which size. So, whatever changed between two boots (the inbox switched off, the slot figure lowered, the profile changed under R7-C8 item 6), a record holding a body loads, the body is released by that boot as `Received` with its id, and it is removed at the first later commit or tick as usual. No session is lost to a configuration change, and no body is dropped by one. A configuration whose `record_plaintext_bytes` is below `hot_bound() + 11 + 1` (no body could be held) is refused by `Node::boot` with an error before any store access (decided here, D-10).

### 5.2 Handover

```text
Output::Received { peer: Fingerprint, id: InboxId, body: Vec<u8> }
```

A new variant rather than a field on `Deliver`, because three places destructure `Deliver` without `..` (`crates/cairn-core/tests/u4_capped_driver.rs:94` and `crates/cairn-core/tests/node_support/mod.rs:120`, protected tests, and `crates/cairn-wallet-link/src/adapters/node.rs:281`). `Output` has no `#[non_exhaustive]`. **Correction (INB-13):** `crates/cairn-accept/src/driver.rs:439` to `:467` matches `Output` without a wildcard, so adding the variant breaks `cairn-accept`'s build; I-U1 adds one arm there (not a protected file; never reached with the inbox off). The other matches found have a wildcard arm or a `filter_map` with one; `u4_capped_driver.rs:99` panics on any other output and is never reached with the inbox off.

`Deliver` stays the output for a node with the inbox off, a legacy session, and a body above the byte budget (5.5): `Deliver` means "not held".

`Received` is output (1) in the call whose receipt commit returned, where `Deliver` is output today (`node/carrier.rs:206` to `:210`); (2) by `Node::boot`, once for every body of every loaded session, after boot's own commits returned, in session order, before any other output **for that session** (INB-16: `Node::boot` may output `Status::RngError` before the store boots, `node.rs:262` to `:267`). There is no pull call and no acknowledgement.

### 5.3 Identifier (INB-7, INB-12)

```text
InboxId = th (32) || dir (1) || u32 epoch || u32 counter        41 bytes, big-endian
```

- `th`: the session's transcript hash (§6.3; 32 bytes, SHA-256 output, line 49). It is stored in the **cold** record (`crates/cairn-core/src/codec/cold.rs:142`; line 625) and is in RAM for every loaded session; it is already public to the application through `Node::session_th`.
- `dir`: the direction of the chain the frame was received on (`Dir`, `crates/cairn-core/src/lib.rs:67`): 0x00 for `I2R`, 0x01 for `R2I`. It makes the id unique across the two sides of one session: the message I sent at (c, n) and the message R sent at (c, n) differ in `dir`.
- `epoch`, `counter`: the opening entry's (§7.2; `position_of`, `receive.rs:286`).

Properties, by design, not reviewed (the review's task 5 walked the cases): nothing on the wire; the same at every release of one body, across reboots and cuts; one id per body (a re-accepted frame opens under the same entry); two bodies under one id only by a rollback of the flash (P7), which the application must show. The id is computed from values the session holds; nothing new is stored for it.

### 5.4 Removal, and what the platform must do

Rule (ii) of 3.F. The core marks a body released when the call that output it returns, or when boot returns. The first commit of that session in any later call carries the removal; `Node::tick` first makes a hot commit of its own for every session still holding a released body, then does its other work (`poll_row`). The removing commit runs whether the session is live, capped or halted: a halted session can hold a body only if a halt commit came in the same call after the receipt commit, so the removal must not need the session to be live (decided here, D-4; a unit checks it). A removing commit refused without poisoning (`NoErasedLocation`) is retried at every tick and shown once (`Status::InboxEraseRefused`, D-12); one that poisons the store is resolved by the reboot, whose boot releases the body again.

**The platform must:**
1. hand every `Received` body to the application, and have the application keep it by its own means, before making its next call into the node (any call can remove it);
2. treat a `Received` whose id it has seen as the same message (it is released again after a cut between the release and the removal);
3. call `tick` at its own interval: the plaintext of a held body is on the flash until the first tick after its release (O-3: a maximum interval, if the owner wants a stated time).

**A body that crashes the application (INB-17, as it applies to A0).** The body is released again only at a boot that follows a cut before its removal. If the application keeps the body (rule 1) before processing it, the next call removes it and a crash while processing does not repeat. If the application crashes while keeping it, every boot releases it again until a call is made; the platform should make the next call (normally `tick`) before processing. Stated, not prevented.

### 5.5 Byte budget and flash budget (INB-2, INB-8 as it applies)

**Budget.** A body is held only if `11 + len <= record_plaintext_bytes - hot_bound()`, with `hot_bound()` the code's fullest version-3 hot record (10,317 bytes, 3.F) and 11 the wrapper tag and entry header (7.4). The check is made at the append, after the decision rows and before the receipt commit, so the record can never exceed the declared figure. At the default 11,932 (line 687) the budget is 1,604 bytes of content (11,932 - 10,317 - 11, computed).

| Profile | Largest content | Held at the default? | Fullest hot bytes with a body | Record slot needed (27-byte record frame, line 639; 46-byte hot envelope, store README line 188) |
|---|---|---|---|---|
| Meshtastic | 178 | yes, every body | 10,506 | 10,579 |
| MeshCore | 127 | yes | 10,455 | 10,528 |
| Reticulum | 410 | yes | 10,738 | 10,811 |
| Fast link | 65,480 | up to 1,604 bytes; above, not held | 11,932 at the default figure | 12,005 at the default; 75,881 to hold every fast-link body |

So at the default no record exceeds line 687's 11,932, and **line 687 is not amended**. A platform that raises `record_plaintext_bytes` above 11,932 sizes its slots beyond line 687, which is its own stated departure (O-4). Holding every fast-link body needs two record slots of 75,881 bytes per session, 9,712,768 bytes for 64 sessions (computed; review 2a item 4 gave about 9.9 MB from rounder figures).

**A body above the budget** keeps today's behaviour: it is released as `Output::Deliver` after the receipt commit and is not held. **Its loss case, stated:** a cut at the receipt commit's destroy step, an `Io` at that step, or a cut before the platform kept it, loses it exactly as today (1.2). It is counted (`diagnostics.not_held`) and shown once per session (`Status::NotHeld`). Draft row H-01; the other draft rows are H-02 (removal refused, retried), H-03 (removal stopped the store) and H-04 (configuration refused at boot), `docs/spec-drafts/v0.4/inbox.md` §8.6.5. Round 1's I-01 (full inbox) is not part of this design. With the default figure this happens only on a fast link, for bodies of 1,605 bytes or more.

**The fast link under A0** has no stall (INB-8): there is no capacity, so a mailbox page moves every message in one fetch cycle; each held body adds at most one removing commit of an 11,932-byte record at the default figure.

**Power-loss window and wear (review 2b).** Every commit of a session holding a body programs up to 11 + n more bytes; at the default figure the record stays within the 12 KB that line 687's Phase 3 measurement already covers. Wear: up to two hot commits per held user message instead of one (3.F, "Flash writes per message"), one per frame for all other frames.

## 6. Invariants, the checker and the audit rule

### 6.1 Invariants (by design, not reviewed)

- **I1 Commit before release.** A `Received` in a call follows that call's returned receipt commit; a `Received` at boot names a body in a record boot loaded, and comes after that boot's commits returned.
- **I2 One body per id.** Every `Received` with one id carries the same bytes (absent a rollback of the flash, P7).
- **I3 Nothing held is lost.** If a receipt's commit reached the medium and its body was within the budget, the body is output as `Received` at least once: in the call if the call returned, otherwise at the first boot that loads the session (INB-16: not "the next boot"; a session out of service at a boot releases at a later one; a lost or deleted session never).
- **I4 Removed means gone, within the store's destroy rule.** After the removing commit returned, no later boot releases that id; the record that held it opens under no key on the medium once its superseded slot is destroyed: at the commit's step 4, or at the next boot after a cut there or after a slot that failed its check twice (INB-6 d).
- **I5 One at a time.** A record holds at most one body.
- **I6 Only user content.** Only application type 0x00 content of a full session within the budget enters; statements, 0x02 control (draft), refused bodies, halting rows and §9-only frames never do.

### 6.2 The checker (`cairn-accept`)

1. **Keys.** Deliveries are judged by id `(th, dir, epoch, counter)` with the inbox on; the sender's seal record names the same four values. Two `Received` with one id and one body: a redelivery, allowed. One id, two bodies: `IdConflict`. One sealed message received under two ids: `DeliveredTwice`. With the inbox off, today's check by body bytes.
2. `DeliverBeforeCommit` for in-call releases (an `Opened` audit event in the same call); a boot `Received` must carry what the peer sealed at that position.
3. **`AcceptedLost`.** At the end of a run, for every frame the sender sealed with a user body within the budget, the read-only test hook `would_open(frame) -> bool` (`test-hooks`, no state change) says whether the receiver could still open it; a frame that cannot, in a session not deleted or lost, whose id was never `Received`, is `AcceptedLost`.
4. **`ReleasedAfterRemoval`.** A boot `Received` for an id whose removing commit returned before that boot.
5. **Held cells (INB-9).** A cell still at the relay at the end is residue if its frame was `Accepted`, or its id was `Received`, or `would_open` says its entry is consumed (a statement, a RESYNC, an empty DATA_RK, an erasing-row frame cut at m2: consumed, no body, nothing lost); it is `NotHeldLost` (counted, today's in-doubt class) if it carried a body above the budget, was consumed and never released; otherwise `CellNeverAccepted`. So the in-doubt class is removed for held bodies and kept, under its new name, only for bodies above the budget (none on the LoRa profiles at the default figure).

### 6.3 The disposition

The four values stay (`node.rs:126` to `:145`). With the inbox on, `Accepted` for a held user message implies "entry consumed and body durable"; the converse does not hold (a cut or `Io` at m2 is `NotCommitted` with the body durable), and `Accepted` still covers the erasing rows and the reopened kept RESYNC (review task 7). The mailbox delete rule (delete on `Accepted` only) is unchanged.

**The residue cell (INB-4 c).** After a cut at m2 the cell is `NotCommitted`, then `NoTag` at every later fetch (the entry is consumed), so the client never deletes it; at the relay's `retention_s` it is erased and counted in `expired_total`, which the client shows (Q-07; `docs/spec-drafts/v0.4/internet-slice.md` line 393). **The user is then told that a message expired which was in fact delivered.** Stated as a limitation of R7-C11; O-7 (a 32-byte frame digest stored with the body, so the client can delete that cell after the boot) would remove it and is the owner's.

## 7. Effects on other rulings and the specification

### 7.1 R7-C9 (outbox)

Unchanged. No receiver-side refusal is added, so no QUOTA build-up and no change to what a sender sees. Boot `Received` outputs go to the application, not to a carrier, so R7-C9 item 9 (outbox frames before the node's boot outputs to the carrier) is unaffected. The note's round-1 statements about QUOTA and the 72-hour expiry (INB-4 a, b) concerned I-01 and are corrected in section 13.

### 7.2 R7-C8 (capabilities)

The envelope check (`app_check`, `session/statement.rs:165` to `:190`) and every K-row run before the append; only application type 0x00 enters, as its content without the type byte (as `receive.rs:339` to `:349` takes it today). K-09 (gate shut) delivers nothing, so nothing enters before the exchange. K-04 and K-05 refuse before any append. The planned 0x02 mailbox control (plan S1-U2) is acted on, not held: a cut at m2 consumes its entry and loses its output, which is acceptable only because the mailbox layer resends a descriptor until acknowledged (review task 7).

### 7.3 R7-37 (i)

Untouched: it concerns bodies a session sends. The inbox is a rule of its own (R7-C11 item 3).

### 7.4 The hot record encoding (INB-1, INB-5)

The codec is **not changed**: `codec::decode_state`, `decode_hot`, `encode` and `hot_bound()` stay as they are, with version 3 (`crates/cairn-core/src/codec.rs:136`). The inbox is a **wrapper outside the codec**, applied by the session's load and commit paths (`session/load.rs`, `session/commit.rs`) to the core hot bytes the store carries:

| Field | Bytes | Description |
|---|---|---|
| tag | 1 | 0x83: inbox wrapper around codec version 3 (high bit: wrapper; low bits: the inner codec version) |
| epoch | 4 | u32, big-endian |
| counter | 4 | u32, big-endian |
| len | 2 | u16, big-endian, 1 to 65,480 |
| content | len | the user content |
| inner | rest | the codec's version-3 hot bytes, decoded strictly by the unchanged codec |
| Total | 11 + len + inner | |

- A record with no body is the codec's bytes, starting 0x03, byte for byte as today. A record with a body starts 0x83. There is no wrapper with nothing in it: `len` 0 is refused, so one state has one encoding.
- **Fixed limits (INB-1).** `len` is checked against 1 to 65,480 (the largest content of any profile: line 995's 65,535 minus 55, section 2), never against the running configuration or profile. A wrapper that is truncated, has `len` out of range, or whose inner bytes do not decode is S-02, as for any record that does not decode.
- **F0 keeps its meaning (INB-5).** `f0-hot-v2-strict` patches byte 0 of a version-3 record to 0, 1, 2, 4 and 0xFF (`conformance/tests/f0/codec.rs:282`) and calls `decode_state` (`:44` to `:49`), a codec function the wrapper does not touch, so each is refused by the codec for its version as today; 0x83 is not among them. `f0-hot-bound-fullest` (`:636` to `:650`) asserts `codec::hot_bound()`, which is unchanged; the wrapper's own bound (`hot_bound() + 11 + budget`) is a separate function. The F0 load units call `Session::load` with version-3 records, which pass through the wrapper's 0x03 branch unchanged. Read, not run; the F0 oracle's owner is asked to confirm in writing (O-8).
- **An older build finding 0x83.** Its codec refuses an unknown version as S-02; `Session::load` returns S-02 (`session/load.rs:78`) and the node shows `SessionLost`; the store's row and records stay (`node.rs:157` to `:159`). The session is **unusable on the older build** and loads again after an upgrade, unless the user re-pairs or deletes it, which the `SessionLost` text invites (review task 6). Owner item O-6.
- **Version policy.** The tag is not a codec version and leaves the codec's version policy (U7-S1 (c)) as it is.

### 7.5 The v0.3 text the draft amends (owner's, as ruling proposals)

§7.4 step 7 (line 579, "deliver the body"); M2 (line 613); the hot record contents (line 624); boot (lines 676 to 682, a release step after the boot commits). Line 687 is **not** amended at the default figure (5.5). Line 688 (deletion) is not amended: a body is always released before any later call, so a deletion discards at most a body already handed over. No §3 label, frame type, frame size, §6 derivation, §7.2 entry derivation, §9 or §10 key schedule, §8 record version, store envelope version, codec version or vector changes.

## 8. Frozen oracle units whose expectations would change

**None** with the inbox off by default, and none touched by this design (review task 10, suite by suite, read not run):

| Suite | With the inbox off |
|---|---|
| s1a | unchanged: `NodeConfig::new` (`s1a/support.rs:453`) |
| c8 | unchanged: `config(profile)` uses `NodeConfig::new` (`c8/units.rs:423`) |
| c9 | unchanged (`c9/units.rs:143`, `:341`) |
| m4b | unchanged as far as read; not checked unit by unit |
| s1 | unchanged; `cairn-accept` (not frozen) gains one `match` arm (INB-13) |
| f0 | unchanged: the codec and `hot_bound()` are untouched (7.4) |
| node tests (`node_support`, `u4_capped_driver`) | unchanged |

If the owner makes the inbox on by default (O-1), s1a, c8, c9, m4b, s1 and the node tests would see `Received` where they match `Deliver` and would need their oracle writers to re-freeze them; f0 would still not change. Listed, not run. Review probe `p3_destroy_failure_delivers_once_across_reboot` stays `#[ignore]` and unchanged.

## 9. Open questions

**For the cryptographer.**
- C-1. Is it acceptable that an accepted message's plaintext outlives the receipt, under wrapping keys on the same flash, until the first later commit or tick (at most one body per session at one time), and with no bound for a session lost at a boot; given that its erasure now rests on the slot destroy being a real destroy on the device (line 684, §15, unverified on the ESP32-S3), which until now protected keys only?
- C-2. The id carries `th` in clear to the application; `th` is already public through `Node::session_th`. Hash it under a new label, or keep the raw 41 bytes?
- C-3. The same plaintext is resealed under successive one-way wrapping keys with the fixed zero nonce (line 641) while it waits; under A0 that is the receipt commit, any commits of the same call, boot commits, and the removing commit. Does that change any argument of the store review (U7)?

(C-4 of round 1, I-01 as an unauthenticated signal, moves to section 13.)

**For the owner.**
- O-1. Switch the inbox on in the product build (this note: yes), and off by default in `NodeConfig` (this note: off, so no frozen oracle changes)?
- O-2. Accept P11 and residual risk 12 (section 10) as written.
- O-3. A maximum tick interval stated for the platform, so the plaintext bound is a time, not "the platform's interval".
- O-4. The fast link: hold only bodies up to the default budget (1,604 bytes, today's behaviour above), or have the platform size slots to hold more (up to 75,881-byte slots for every body), or A3 for that profile.
- O-5. Hold messages for an absent application (section 13): a separate feature, not in R7-C11.
- O-6. Accept that a downgrade makes a session holding a body unusable on the older build until the upgrade.
- O-7. The residue cell's false "expired" report (6.3): accept it as a limitation, or store a 32-byte frame digest with the body so the client deletes the cell.
- O-8. Ask the F0 oracle's owner to confirm in writing that `f0-hot-v2-strict` and `f0-hot-bound-fullest` keep their meaning (7.4).
- O-9. Adopt D as well (release at once when only the destroy failed with power on).
- O-10. v0.4 carries this as §8.6; the amended v0.3 lines (7.5).
- O-11. Partial §11 objects across a reboot (1.4): out of scope; a §11 user object of up to 15,936 bytes exceeds the default budget and would not be held.

**Decided here, reversible.**
- D-1. The wrapper outside the codec, tag 0x83, no empty wrapper (7.4).
- D-2. The id is the raw 41 bytes.
- D-3. Erase rule (ii).
- D-4. The removing commit runs on a capped or halted session.
- D-7. Boot releases in session order, before any other output for that session.
- D-8. A new variant `Output::Received`; `Deliver` means "not held".
- D-10. A configuration that can hold no body is refused at boot before any store access.
- D-11. Bodies above the budget keep today's behaviour, counted and shown once per session.
- D-12. A removing commit refused without poisoning is retried at every tick, shown once.

## 10. Draft threat-model and claims text (for the owner to apply)

**`docs/pq-claims.md`, new row beside P10:**

| ID | Claim | Attacker | Gives up | Where | Status |
|---|---|---|---|---|---|
| P11 | A received message the node has just accepted cannot be read from a seized device | Physical | Nothing | Inbox, R7-C11 | **Not provided.** A user message the node has accepted is kept, in its session's record, encrypted under wrapping keys stored on the same flash, which gives erasure, not secrecy against whoever holds the device. Its body is readable from a flash dump from its receipt until the commit that removes it returns: the session's first commit in a later call, or at the latest the commit the node makes at the first tick after the release. At most one body per session is held at one time. After a power loss inside that commit, or when the old key slot failed its check at that commit, the body stays readable until the next boot completes. If the removing commit is refused, it stays readable until a retry succeeds. A session that does not load at a boot keeps its one body on the flash, with no bound, until it is deleted. The erasure relies on the key slot destroy really destroying on the device (§8 line 684, unverified on the ESP32-S3). The message key itself is still erased at the receipt. Copies handed to the application are outside Cairn. Rollback is not detected (P7): an earlier key slot and record written back make the node release a removed message again, under the same id | `i-removed-body-is-gone` (I-U2 flash dump), `i-tick-removes`; Phase 3 flash dump |

**`stages/00_design/output/threat_model.md`, "Captures a device" row, "Gives up" column, add:** "the received message of each contact accepted since that session's last commit or the last tick (at most one per session at one time), and that of any session the node could not load".

**Residual risk 12 (new):** "12. A received message is readable from a seized device from its receipt until the node removes it: at that session's next commit or, at the latest, at the first tick after the message was handed to the application. After a power loss in that commit, it stays readable until the next boot. A session the node cannot load keeps its message until it is deleted. At most one message per session at one time. Writing an earlier record back to the flash makes the node release a removed message again under the same id. Neither is detected (R7-C11; P7, P11)."

**Wording.** Nothing here claims the inbox is secure or lossless. "Nothing held is lost" (I3) is a design property, argued by walking the cuts and checked by the review against the store code, to be shown by the units of section 11; it becomes a claim only when they pass and are reviewed.

## 11. Units and build plan

### 11.1 Units (described, not written)

Written by an oracle session that does not implement, deep tier (they change receive rows and the store's use). Each names its expected failure on today's code. Every unit asserting a release also asserts "no `Received` in a call whose receipt commit did not return" (review task 10).

| Unit | What it shows | Fails today because |
|---|---|---|
| `i-off-by-default-is-unchanged` | with `inbox: None`, outputs and record bytes equal today's for a reference conversation | (passes; regression guard) |
| `i-received-after-commit` | a user message gives `Received` after the receipt commit; the id is `th || dir || epoch || counter` | no `Received` |
| `i-cut-every-receipt-step` | cuts at every mutation of the receipt, plain and torn, DATA and DATA_RK (including the emission commit m4 to m7): before m2, no body and the frame is accepted again later; from m2, the body is released at boot, same id; never in the failed call | the body is lost at m2 |
| `i-destroy-io-releases-after-reboot` | `Io` at m2 with power on (S1A-1): `NotCommitted`, nothing released in the call, `Received` after the reboot | lost |
| `i-released-again-before-removal` | a cut after the call returned and before any later call: boot releases the same id and body | no inbox |
| `i-next-call-removes` | a later call that commits the session (a send, the next receipt) removes the body; a reboot after it releases nothing | no inbox |
| `i-tick-removes` | with no other commit, the first tick after the release commits the removal; a reboot after it releases nothing | no inbox |
| `i-cut-every-removal-step` | cuts at e0, e1, e2 of the removing commit: before e2 the body is released again, same id, and removed at the first tick after that boot; at e2 not | no inbox |
| `i-boot-second-power-loss` | a second power loss at every mutation of the boot that would release the body (as `power_strong.rs` does for the store): the next boot releases the same id once | no inbox |
| `i-two-receipts-in-a-row` | X released, Y's receipt cut at every step: X again before Y's m2, Y after; never X after Y's receipt returned | no inbox |
| `i-ids-unique` | ids across a ratchet step, a retained epoch, a skipped key, a RESYNC jump, a replacing pairing with the same peer, and the two directions of one session are distinct; a re-accepted frame gives the same id | no id |
| `i-only-user-bodies-enter` | statements (0x01), K-05, K-07, K-09 (gate shut), M-05, M-06, a halting DATA_RK with a user body, and §9-only frames leave no body | no inbox |
| `i-halted-session-removes` | a body held in a record whose session halted in the same call is released at boot and removed at the first tick | no inbox |
| `i-config-change-keeps-the-body` | a body waiting across a reboot with the inbox switched off, the slot figure lowered, and the profile changed: the session loads, the body is released and removed; none is `SessionLost` | no inbox |
| `i-budget-refuses-before-commit` | a body above the budget is not added: `Deliver`, `NotHeld` shown once, the record never exceeds the declared figure; a medium whose record slot is exactly the declared figure never refuses a write | no budget |
| `i-wrapper-strict` | 0x03 records are byte-for-byte today's; a wrapper with `len` 0, `len` above 65,480, truncated, or with inner bytes that do not decode is S-02; `codec::hot_bound()` is unchanged | no wrapper |
| `i-erase-refused-retried` | a removing commit refused by `NoErasedLocation` is retried at every tick and shown once | no inbox |
| `i-residue-cell-reported` (I-U3) | after an m2 cut on the mailbox, the cell is `NoTag` thereafter and is counted in `expired_total` at retention: the limitation of 6.3, as an acceptance cell | (records today's behaviour) |
| `i-removed-body-is-gone` (I-U2) | flash dumps after e1 complete (openable), after a cut at e2 (openable until the boot, not after it), after the removing commit returned and after the next boot; heap scan after removal finds no core copy | no inbox |
| `i-accept-no-loss` (I-U3) | `cairn-accept` with the inbox on over seeds 1 to 200: no `AcceptedLost`, no `IdConflict`, no `ReleasedAfterRemoval`; non-body frames cut at m2 are residue, not `CellNeverAccepted` | in-doubt class |

### 11.2 Build plan, in dependency order

| Step | Unit | Crates and files | Oracle writer | Loop check |
|---|---|---|---|---|
| 1 | Owner rulings O-1, O-2, O-4, O-5, O-7; R7-C11 recorded | — | — | — |
| 2 | I-U0: the draft §8.6 reviewed (deep tier, a session that did not write it) | `docs/spec-drafts/v0.4/inbox.md` | reviewer | single pass: no executable oracle for prose |
| 3 | I-U1 oracle written and frozen | `conformance/tests/i_*.rs` (new), its `oracle_files.txt` | non-implementer, deep tier | — |
| 4 | I-U1 build: the core | `cairn-core`: `node.rs` (config, `Output::Received`, boot release, the boot check of D-10), `node/carrier.rs` (release with id), `session/receive.rs` (append before `commit_receipt`, budget check), `session/commit.rs` (removal at the next commit), `session/load.rs` (wrapper), a new `inbox.rs` module (wrapper encode and decode), `node/carrier.rs` `tick` (removing commit); `cairn-accept/src/driver.rs` (one `match` arm, INB-13) | — | **build-down loop**: oracle = the frozen I-U1 units plus `make verify`; units checkable one by one; isolated branch; more than four rounds expected; budget, no-progress and repeated-failure stops in the runner as the loop contract states; protected: existing tests, vectors, the frozen spec, the I-U1 oracle, F0 |
| 5 | I-U2: heap and flash-dump audit | `cairn-core/tests` (new file beside `m2_heap_scan.rs`) | non-implementer, deep tier | single pass: one unit |
| 6 | I-U3: the checker by id, `AcceptedLost`, `ReleasedAfterRemoval`, `IdConflict`, the held-cell rule with `would_open`, `NotHeldLost`; the `would_open` test hook | `cairn-accept` (`driver.rs`, `accept.rs`), `cairn-core` (`test-hooks`) | non-implementer, deep tier (changes the acceptance judge) | repair loop on the seeds: oracle = a held-out seed run; checker files protected from the implementer |
| 7 | I-U4: docs | `crates/cairn-core/README.md`, `docs/status.md`; claims and threat text applied by the owner | — | single pass |
| 8 | Review of I-U1 to I-U3 (deep tier, separate session); held-out run on `internet-basic` with injected power losses | — | reviewer | — |

**Re-freezes.** None with the inbox off by default: no frozen oracle file changes (section 8). If O-1 makes it default-on, the oracle writers of s1a, c8, c9, m4b and s1 adjust and re-freeze their units before step 4, and f0 re-hashes `conformance/Cargo.toml` as in `145f5b7`. The I-U1 oracle is frozen at step 3 by its writer and re-frozen only by that writer after a review finding.

**Who may not write what.** The I-U1 implementer may add tests and may not edit the I-U1 oracle, the s1a, c8, c9, m4b, f0 or s1 oracles, any `tests/vectors/` file or the frozen specification; a needed change stops the task as "Blocked: needs a human".

## 12. Proposed ruling R7-C11

### R7-C11 Receipt-durable delivery (S1A-1 and the S1 measurement; proposed 2026-11-28 by the inbox design session, round 2 after the review `inbox_design_review.md`; for the controller to record)

**Ruling.** For P=QP, ahead of specification v0.4, a node with the inbox switched on follows `docs/spec-drafts/v0.4/inbox.md` (§8.6). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Same commit.** In a full session, a received user body (application type 0x00, its content) within the byte budget is added to the session's hot record after every decision row of §7.4, R7-C8 and §9 has passed, and is committed in the receipt's own commit. A receipt whose commit did not return releases nothing in that call; boot decides from the generation it loads.
2. **Release and id.** The body is output as `Output::Received { peer, id, body }` after that commit, and again by any boot that loads a record holding it, after that boot's commits returned. The id is `th || dir || u32 epoch || u32 counter` (41 bytes) of the entry that opened it; it is never sent on any carrier. The application keeps a released body before the platform calls the node again, and treats a repeated id as the same message.
3. **Removal without acknowledgement.** The body is removed by the session's first commit in a later call, or at the latest by a hot commit the node makes at the first `tick` after the release, on a live, capped or halted session. A record holds at most one body. There is no acknowledgement call, capacity or full-inbox row. The inbox is a rule of its own: R7-37 (i) concerns outgoing bodies.
4. **Budget.** A body is held only if it fits `record_plaintext_bytes - hot_bound() - 11` (default 11,932 - 10,317 - 11 = 1,604 bytes: every LoRa body); the check is made before the receipt commit. A body above it keeps today's behaviour (`Output::Deliver`, not held, counted and shown once per session).
5. **Encoding.** The codec and `hot_bound()` are unchanged. A record holding a body is wrapped outside the codec: tag 0x83, epoch, counter, len (1 to 65,480), content, then the unchanged version-3 bytes. Decoding never depends on the running configuration; a configuration change never loses a session or a body.
6. **Amended for nodes with the inbox on:** §7.4 step 7 (line 579) "deliver the body" reads "add the body to the session's record in the receipt commit; release it with its id after that commit"; M2 (line 613) reads "releases at most one body per id, and may release it again under that id until it is removed"; line 624 adds the held body to the hot record; boot (lines 676 to 682) gains a last step releasing every held body. Line 687 holds at the default budget. No label, frame, size, derivation, key schedule, record version, codec version or vector changes.
7. **Opt-in.** `NodeConfig::inbox`, default `None`, keeps today's behaviour; the product build switches it on. Legacy sessions keep today's behaviour.
8. **Checker.** With the inbox on, `cairn-accept` judges deliveries by `(th, dir, epoch, counter)`, adds `AcceptedLost`, `ReleasedAfterRemoval` and `IdConflict`, and decides held cells by acceptance, release or the receiver's would-open answer; the in-doubt class remains only for bodies above the budget.

**Why.** S1A-1 and the S1 measurement (228 of 43,204 messages lost across 1,499 injected power losses on `internet-basic`, all at the receipt commit's last step): the entry is consumed durably while the body exists only in RAM. Putting the body in the same commit makes "entry consumed" and "body durable" one fact of one record, by the §8 commit's existing one-loadable-generation property, with no reconciliation, no randomness per message and no change to the store code. Removing it at the next commit or tick fixes the loss without holding messages for an absent application, which the owner did not ask for, and without a receive-side stall.

**Cost.** Plaintext of each accepted, held message on the flash under wrapping keys on the same flash, at most one per session at one time, from its receipt until the session's next commit or the first tick after its release; until the next boot after a cut in that commit or a check-failing old slot; and with no bound for a session that does not load (P11, residual risk 12). Its erasure relies on the slot destroy on the device. Up to one extra hot commit per held message (two hot commits per received user message instead of one in §8's wear terms). Each commit of a session holding a body writes 11 + n more bytes; at the default budget every hot record stays within line 687's 11,932. On a fast link bodies above 1,604 bytes are not held and are lost at a cut as today. The application can see a message twice under one id after a cut. A residue cell after a cut at the receipt's last step is later reported to the user as expired although delivered (unless O-7). A downgrade makes a session holding a body unusable on the older build until the upgrade.

**Units (conformance, oracle written before the code by a session that does not implement, deep tier):** the twenty units of section 11.1.

**Reversal.** Switch `NodeConfig::inbox` off: no new body is held; a body already held is still released at boot and removed at the next tick, and the records return to plain version-3 bytes. Removing the code afterwards costs only records still wrapped (none once every session has committed or ticked) and the I-U1 to I-U3 units, retired with the ruling; the checker returns to the in-doubt class.

**Status.** Proposed, round 2. Not reviewed after round 2. v0.3 is not edited.

**Owner items:** O-1 (product on; default off), O-2 (P11 and residual risk 12), O-3 (a maximum tick interval), O-4 (the fast-link budget), O-5 (holding messages for an absent application, section 13, not in this ruling), O-6 (downgrade), O-7 (the residue cell), O-8 (F0 confirmation). Cryptographer: C-1 to C-3.

## 13. Later: holding messages for an absent application (not in R7-C11)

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

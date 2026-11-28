# The persistent inbox: design note

**Unit.** None yet; proposed here as plan units I-U1 to I-U4 (section 11). Written 2026-11-28 by the inbox design session, which writes no code and edits no existing specification, test or source file. The owner approved designing it on 2026-11-28 ("Yes, design it"). Branch `pqp/inbox-design`, cut from `origin/pqp/s1-u1-build` with `origin/P=QP` merged.

**State.** Round 2 (2026-11-28), applying the review `stages/03_verify/output/inbox_design_review.md` (PASS WITH FIXES, INB-1 to INB-18) and the controller's direction for round 2. **Round 2 in progress: section 3.F (A0) is written; sections 0, 4 onward still describe round 1 and are replaced in the next commit.** Round 1 was not reviewed by anyone else before the review named above. Nothing here is built. Draft specification text: `docs/spec-drafts/v0.4/inbox.md`. Proposed ruling R7-C11: the last section. Every property below is **by design, not reviewed**: it is argued by walking the store mutations, not shown by a test or a model.

"Line N" is line N of the frozen `docs/spec/cairn-wire-v0.3.md` (SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`), as in `revision7_rulings.md`. "C8 §7.8.x" is `docs/spec-drafts/v0.4/capabilities.md`. Code is cited as `file:line` on this branch's tip before this note.

## 0. The choice in one paragraph

A received user body is committed **in the same store commit as its receipt**, inside the session's own hot record, as an entry of a new **inbox section** of that record (candidate A, section 3.A). The receipt commit is then the one point at which, together and atomically, the frame's entry is consumed and the body becomes durable: at every cut of that commit either neither has happened (the frame is still acceptable) or both have (the body is in the inbox and is handed to the application at the next boot). The application takes a body with a stable identifier, the 40 bytes `th || u32 epoch || u32 counter` of the entry that opened it, and acknowledges it; the acknowledgement is a hot-record commit that removes the body, after which no key on the flash opens it. Until then the body is plaintext under wrapping keys kept on the same flash: a new, stated limitation beside P10. A session whose inbox is full takes no more frames at all (a new row, I-01: kept, no AEAD trial, shown), so nothing it holds moves and nothing is lost on the mailbox; on LoRa a refused frame is a receiver drop, shown. The inbox is switched on by the platform (`NodeConfig::inbox`), off by default, so that no frozen oracle changes; the product build must switch it on (owner item). The main reason: it is the only candidate whose atomicity needs no rule beyond the store's existing commit, so it adds no new state in which a body and its entry disagree.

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
| Fast link | 65,480 | 75,808 | **no**: held only up to the byte budget (section 5.5); above it, today's behaviour |

**What the application must do.** (1) Keep a `Received` body, by its own means, before the platform makes its next call into the node: under both rules the next call can commit the session and so remove the body. (2) Treat a repeated id as the same message (it is released again after a cut between the release and E, and under (i) at every boot of an idle session). Rule (1) is an ordering rule the platform controls, not a timing rule: a platform that hands outputs to the application synchronously meets it.

**What A0 does not give that A1 did.** A0 does not hold messages for an application that is absent or slow. A body is removed at the first later commit or tick, whether or not the application has stored it; if the platform cannot hand it over (a radio node whose phone is away), it must either keep the body itself before calling the node again, or stop calling the node. A0 is the fix for loss at a power cut during receipt; holding messages for an absent application is a separate feature with its own owner decisions (plaintext at rest without a time bound, capacity, what a full store stops). A1's acknowledgement, capacity and I-01 are kept, with their open problems, in section 13 ("Later: holding messages for an absent application (not in R7-C11)").

**Does A0 cover every measured loss case?** Yes, by the walks above: the 228 losses were all at the m2 row (1.6), which walk 1 releases at boot; S1A-1 is the `Io` at m2 row; a cut after the handover and before the application kept the body is the last row of walk 1 (released again, because no later call has committed the session). No sequence was found in which A0 loses a body whose entry was durably consumed while the platform keeps rule (1), apart from a session that does not load (walk 3, shared with A1) and a body above the byte budget (section 5.5, today's behaviour, stated).

**Choice between the rules: (ii).** (i) has no time bound on the plaintext of an idle session and redelivers that session's last message at every boot; (ii) bounds both by the first tick after the release, at the cost of at most one extra hot commit per message.

### 3.G Comparison

| | A (hot record) | B (region, reconcile) | C (keep the key) | D (report durable) |
|---|---|---|---|---|
| Power cut at m2 (the measured case) | delivered at boot | delivered after reconciliation | mailbox only, after re-fetch; LoRa lost | lost |
| Io at destroy, power on (S1A-1) | delivered after the reboot | delivered after the reboot | mailbox only | delivered at once |
| Cut after return, application crash | redelivered, same id | redelivered, same id | mailbox only | lost |
| Atomic by | the §8 commit | a reconciliation rule | the §8 commit and a re-fetch | (not a fix) |
| New durable plaintext | waiting bodies, until ack | waiting bodies, and bodies of failed receipts until discarded | none, but a usable key plus a recorded ciphertext | none |
| Extra flash per message | one ack commit (or one per batch); entry bytes in the receipt record | about three slots, four records, three destroys; an entropy draw | one ack commit | none |
| Needs RNG per message | no | yes (global reseed), unless rows are preallocated | no | no |
| Changes M2 or line 581 | M2 restated (one id per (s, d, c, n)); line 581 unchanged | as A | yes, a replay reopens | no |
| Changes §8 | hot record contents and bound (line 624, 687) | no (a region outside §8) | hot record contents | the store's error contract |
| Session record size | grows while bodies wait | unchanged | +44 bytes per kept entry | unchanged |

## 4. The choice, fail closed, and why

**Chosen: A1, the body in the receipt's own hot-record commit, removed by an ack commit.**

1. **Atomicity needs no new rule.** Every other lossless candidate adds a state in which a durable body and a consumed entry can disagree and a rule to resolve it (B's reconciliation, C's re-fetch). A1 has no such state: it inherits the §8 commit's one-loadable-generation property, which the store review and its fix review already examined (U7, `u7_fix_review.md`), and adds no new commit to the receive path.
2. **It fails closed on every path that exists today.** A failed or refused receipt commit is undone with the rest of the hot state by the code that already undoes it (`receive.rs:159`); no new failure path is added between the decision and the commit.
3. **It covers every case of section 1**, both carriers: the measured m2 power cuts, the power-on destroy failure, the cut after the handover and the application crash. On LoRa nothing the node accepted is lost; only frames it never accepted are (as a channel loss, or by the full-inbox refusal of section 5, shown).
4. **No randomness per message**, so a node whose RNG test fails receives as it does today.
5. **Exposure is bounded by count**: at most `capacity` bodies per session, because a full inbox stops the session's receive side.

**Rejected.**

- **A2 (cold record):** atomic, but rewrites the Braid state (about 7.3 KB, line 687) twice per user message; A1 rewrites the body only while it waits.
- **A3 (a third record):** atomic and cheapest in bytes, but reopens the reviewed store (API, envelope, record ids, boot step 3, a new label). Kept as the path if Phase 3 measures A1's rewrite cost as too high (section 9).
- **B:** two stores and a reconciliation rule whose correctness rests on three new ordering obligations across the core, the node and the region; an entropy draw per received message (a liveness regression while the RNG test fails); plaintext of frames that were never accepted written to flash; about three times A1's flash work. Its advantages (no §8 change, small session records) do not outweigh a rule whose mistake is a duplicate or a loss.
- **C:** loses the message on LoRa, changes line 581 and M2 so that a replay reopens, and exposes the body at the relay as well.
- **D:** covers only the power-on case; the measured losses are power cuts. Not adopted; with A1 it would only shorten a delay that already ends at the next boot, at the cost of a change to the store's error contract. Reversible option (section 9, O-9).

**Fail closed, restated for A1.** (1) Nothing is appended to the inbox before every decision row of the receipt has passed (§7.4 steps 1 to 6, the R7-C8 K-rows, the §9 rows); a refusal leaves no entry. (2) The append is part of the hot state that the existing undo restores; a receipt whose commit did not return delivers nothing in that call. (3) A body is released only from a returned commit (the receipt's, in the call) or from a loaded record (at boot). (4) No counter, entry or key is reused: the inbox adds no key and no counter, and the ack commit is an ordinary commit with a fresh generation. (5) One id is never two bodies (section 6, I2).

## 5. The application interface

### 5.1 Switching it on

`NodeConfig` gains one field, `inbox: Option<InboxConfig>`, default `None` (`crates/cairn-core/src/node.rs:55` to `:75`; every test builds it with `NodeConfig::new` or `..NodeConfig::new`, so the field is source-compatible). `InboxConfig { capacity: u8 }`, 1 to 16, with a default per profile (5.4). With `None` the node behaves exactly as today: `Output::Deliver` after the receipt commit, nothing kept. This is the precedent of C9B-2 (the outbox's opt-in holder). The product build must switch it on; that is an owner decision (section 9, O-1).

A session's inbox setting is fixed when the session is loaded or created; changing `NodeConfig::inbox` between boots of a store whose sessions hold entries is refused at boot for that session with a status (`Status::InboxConfig`), never silently dropping an entry: entries are kept and released, and with the inbox off no new one is added (decided here, reversible, D-6).

### 5.2 Handover

With the inbox on, a received user body is output as a new variant

```text
Output::Received { peer: Fingerprint, id: InboxId, body: Vec<u8> }
```

and never as `Output::Deliver`. A new variant is chosen over a field on `Deliver` because three places destructure `Deliver` without `..` (`crates/cairn-core/tests/u4_capped_driver.rs:94` and `crates/cairn-core/tests/node_support/mod.rs:120`, both protected tests, and `crates/cairn-wallet-link/src/adapters/node.rs:281`); a new variant leaves them as they are. `Output` has no `#[non_exhaustive]`; every `match` on it found on this tip either has a wildcard arm or is a `filter_map` with one (`u4_capped_driver.rs:99` panics on any other output, which with the inbox off is never reached). The builder confirms this list before writing code (I-U1, first step).

`Received` is output:

1. in the call whose receipt commit returned, after that commit, in the order of today's `Deliver` (`node/carrier.rs:206` to `:210`);
2. by `Node::boot`, once for every entry of every loaded session, in session order then (epoch, counter) order, after boot's own commits returned and before any other output of that boot (`node.rs:241`);
3. by `Node::inbox(peer)` on request: a pull that lists `(id, body)` for every entry of that session, committing nothing (for an application that lost its copy without a reboot).

### 5.3 Identifier

```text
InboxId = th (32) || u32 epoch || u32 counter        40 bytes, big-endian
```

`th` is the session's transcript hash (§6.3; 32 bytes, SHA-256 output, line 49), already in the hot record; epoch and counter are the opening entry's (§7.2, `position_of`, `receive.rs:286`). Properties, by design, not reviewed:
- **Nothing on the wire.** The id is computed by the receiver from values it holds; no frame, statement or mailbox message carries it.
- **Survives reboot.** Every part is in the loaded record; the boot release gives the same 40 bytes.
- **Same id after a cut.** A cut at the receipt's m2 releases the body at boot under the id the call would have given; a cut inside the ack commit releases it again under the same id.
- **Unique.** Distinct sessions have distinct `th` (a re-pairing gives a new `th`); within a session M2 (line 613) gives at most one body per (s, d, c, n), and the receive direction and session are fixed by the session. A second, different body under one id can come only from writing an earlier record back to the flash (P7, rollback not detected): the application must show such a conflict, never keep one body silently (I2).
- **What it reveals at rest.** `th` links every message of one pairing. An application that stores ids in its own database stores that link. Hashing the id under a new label would hide it but adds a §3 label: a cryptographer question (C-2). Decided here, reversible: the raw 40 bytes (D-2).

### 5.4 Acknowledgement

```text
Node::ack(peer: Fingerprint, ids: &[InboxId]) -> Result<AckReport, NodeError>
```

One hot-record commit of that session removes every listed entry it holds (ids it does not hold are counted in `AckReport::unknown`, not an error: a second ack after a cut finds nothing). The commit runs whether the session is live, capped or halted (§9 halt stops frames, not the store; decided here, reversible, D-4). If the commit did not return, the store is poisoned as for any commit, nothing is reported acknowledged, the entries stay listed in RAM, and after the reboot boot releases whichever entries the loaded generation holds. The application must therefore accept a `Received` it has already acknowledged, by id, and acknowledge it again; it must not treat it as a new message. At most 16 ids per call (the largest capacity); the ack of a batch is one commit.

The application acknowledges only after it has kept the body by its own means (its own durable storage, or the user's reading it, as it decides). Whatever it keeps is outside Cairn and outside this note's claims.

### 5.5 Bounds and backpressure

**Capacity.** At most `capacity` entries per session. Defaults: 4 on Meshtastic, MeshCore and Reticulum, 1 on a fast link (the hot record bound, 3.A "Size"). Decided here, reversible (D-3); the owner may set others (O-3).

**Full inbox: new row I-01.** When a frame's tag is held by a session whose inbox holds `capacity` entries, the node refuses it **before any AEAD trial**, as K-04 does for an oversize frame (`node/carrier.rs:159` to `:178`): no trial, entries kept, nothing committed, `Disposition::Kept`, `Status::InboxFull` shown once per session until an ack frees an entry. The whole receive side of that session stops, including DATA_RK, statements and §9 frames, so that nothing the session holds moves: no skipped key is evicted (the 64-key cap, line 586), no RESYNC moves the window (line 605), no ratchet steps. With no held tag the frame stays silent (M-03). I-01 is not authenticated and its text must not blame the peer.

Why the whole receive side and not only user bodies: telling a user body from a statement needs the AEAD (the application type is inside the ciphertext, R7-C8 item 1); refusing after the trial without committing would repeat the trial on every fetch, and committing the erasure would lose the body. The cost is that a full inbox also stops capability statements and ratchet steps from that peer until the application acknowledges (O-4).

**What the sender sees.**
- *Mailbox.* The receiving client keeps every refused cell (it deletes only on `Accepted`, draft §4.6). The relay's quota for that recipient fills; the relay then answers the sender's deposits with QUOTA (`docs/spec-drafts/v0.4/internet-slice.md` line 393, row Q-03); the sender's outbox keeps the message queued (R7-C9, at most 8 per peer, not-sent expiry 72 hours) and shows it. Nothing is lost while every limit holds; beyond them the outbox's expiry applies, shown to the sender.
- *LoRa.* No acknowledgement exists (M5 not built) and the outbox emits a sealed frame once per open (R7-C9 item 5): a frame refused by I-01 is a receiver drop, shown at the receiver (`InboxFull`), not at the sender. That is a loss of a frame the node **never accepted**, the same class as a frame that never arrived, and the receiver's user is told; an application must acknowledge promptly on LoRa (O-5).
- *The relay* sees cells it holds staying longer, which it already sees for an offline recipient; no new message type.

**What is erased and when.**

| Event | What is erased | By |
|---|---|---|
| Ack commit returned | the acknowledged bodies, in RAM (zeroized, `Body` drop) and from every generation of the record: the superseded key slot is destroyed in the ack commit's last step (line 672) | a2 |
| Cut at a2 | the slot that still opens the body | boot step 2 (line 679) |
| Session deleted or replaced (re-pairing, `delete_session`) | every waiting body of that session, **unacknowledged**: shown as `Status::InboxDiscarded(n)` before the deletion's commit | the deletion's own commit (line 688) |
| Inbox switched off at boot | nothing (5.1) | — |

A deletion that discards unacknowledged bodies is the one way the inbox loses an accepted message by design; it is the user's or the platform's act, shown, not a failure (O-6: whether to refuse the deletion instead while bodies wait).

## 6. Invariants, the checker and the audit rule

### 6.1 Invariants (by design, not reviewed)

- **I1 Commit before release.** A `Received` in a call follows that call's returned receipt commit for that entry; a `Received` at boot names an entry in a record boot loaded. No other `Received` exists.
- **I2 One body per id.** Every `Received` with one id carries the same bytes; a different body under a known id is a violation unless the run injected a rollback (then it must be shown).
- **I3 Nothing accepted is lost.** If a receipt's commit reached the medium (the entry is consumed in a loadable generation), the body is output as `Received` under its id at least once before the session is deleted, at the latest at the next boot.
- **I4 Acknowledged means gone.** After `ack` returned for an id, no later boot releases it, and no key on the medium opens a record that holds it once the next boot completed (immediately, unless the ack's a2 was cut).
- **I5 Bounded.** A session never holds more than `capacity` entries; at `capacity` every frame with a held tag of that session is I-01.
- **I6 Nothing else.** Statements (0x01), mailbox control (0x02, draft), refused bodies and §9-only frames never enter the inbox.

### 6.2 The checker (`cairn-accept`)

1. `DeliveredTwice` is judged **by id** with the inbox on: two `Received` with one id and one body are a redelivery, allowed; two with one id and two bodies are `IdConflict`; one sealed message (the sender's seal record names (th, epoch, counter)) received under two ids is `DeliveredTwice`. With the inbox off the check is today's, by body bytes.
2. `DeliverBeforeCommit` keeps its rule for in-call `Received` (an `Opened` audit event in the same call); a boot `Received` must name an id that was not acknowledged and whose body equals what the peer sealed at that (epoch, counter).
3. **New `AcceptedLost`.** At the end of a run, for every frame the sender sealed, the checker asks the receiver's loaded state, through a read-only test hook `would_open(frame) -> bool` (`test-hooks` feature, no state change), whether the frame could still be opened. A frame that cannot (its entry consumed) whose id was never `Received`, in a session not deleted, is `AcceptedLost`.
4. **New `AckedReleased`.** A `Received` at boot for an id whose `ack` returned before that boot.
5. **Audit of held cells.** A cell still at the relay at the end is residue if and only if its frame was `Accepted` **or** its body was `Received` under the id the sender's seal record names; otherwise it is `CellNeverAccepted`. The **in-doubt class is removed** (`crates/cairn-accept/src/driver.rs:925` to `:933`; `accept.rs:84` to `:141`): every cell is decided by the id, which the checker knows from the sender's seal record without reading the receiver's flash.

### 6.3 The disposition

The four values stay (`node.rs:126` to `:145`). With the inbox on, `Accepted` for a user message also means "the body is durable in the inbox"; `NotCommitted` keeps meaning "outcome unknown", and with the inbox the unknown resolves at the next boot without loss: either the frame is acceptable again or its body is released then. `Kept` gains the I-01 cause. The mailbox delete rule (delete on `Accepted` only) is unchanged; a cell whose receipt was cut at m2 stays at the relay until retention, as today, and costs quota, not a message. Owner option O-7: store a 32-byte frame digest per entry so that the client can delete that cell after the boot (32 more bytes per waiting body).

## 7. Effects on other rulings and the specification

### 7.1 R7-C9 (outbox)

Unchanged in mechanism. Its P10 limitation now has a receiving counterpart (P11, section 10). Its sender sees a full receiver as QUOTA on the mailbox (5.5) and nothing on LoRa. The outbox's rule "a not-sent body expires after 72 hours" bounds how long a mailbox sender waits for a receiver whose application does not acknowledge.

### 7.2 R7-C8 (capabilities)

The envelope and every K-row run before the inbox append (step 6); only application type 0x00 enters the inbox, and its content (without the type byte, as `receive.rs:339` to `:349` takes it today) is the body stored and released. The K-05 limit bounds every entry by `max_body - 1` (section 2). I-01 runs where K-04 runs, before the trial, and its precedence against K-04 is: K-04 first (an oversize frame is refused for its size whatever the inbox holds), then I-01 (decided here, D-5). A full inbox delays the exchange gate (K-09) of a session whose statement is still owed: a session cannot fill its inbox before the exchange, since no user body is delivered before it.

### 7.3 R7-37 (i)

"No session state holds a user message ... that the session has not sealed" is about outgoing bodies and is untouched. The inbox is stated as its own rule (the ruling, item 3) so that (i) is not read as forbidding it.

### 7.4 The hot record codec

The inbox section is appended after the last section of `hot_bound()`'s sum (`crates/cairn-core/src/codec/hot.rs`; today codec version 3, `crates/cairn-core/src/codec.rs:136`). Layout in the draft, §8.6.1: `count u8`, then per entry `epoch u32 || counter u32 || len u16 || content`, 10 + n bytes. A record whose inbox is empty is written as version 3, byte for byte today's encoding; a record with an entry is written as version 4. A version-3 record reads as an empty inbox; a build that does not know version 4 reads it as `SessionLost` (its existing rule for an unknown codec version). So a downgrade while bodies wait loses that session, shown; an upgrade loses nothing. Decided here, reversible (D-1).

### 7.5 The v0.3 text the draft amends (owner's, as ruling proposals)

All listed in the draft's "Changes" section and in R7-C11 item 6: §7.4 step 7 (line 579, "deliver the body"), M2 (line 613), the hot record contents (line 624), the record bound (line 687), deletion (line 688), and boot (line 676 to 682, a new last step). No §3 label, frame type, frame size, §6 derivation, §7.2 entry derivation, §9 or §10 key schedule, §8 record version or store envelope version changes. No vector file changes.

## 8. Frozen oracle units whose expectations would change

**With the inbox off by default (this design): none.** Every frozen oracle builds `NodeConfig` without the field, so its node never outputs `Received` and keeps today's codec bytes (an empty inbox is version 3). Listed, not run.

**If the owner makes it on by default (O-1, the alternative), these would change** (expectations read from their files on this tip, not runs):

| Oracle | What would change |
|---|---|
| s1a (`stages/02_build/loop/s1a/`, its sweep units) | the rows "NotCommitted+consumed" at the destroy cut: the body is then output as `Received` at the next boot; any unit asserting no output after that boot, or `Deliver` |
| c8 (`conformance/tests/c8_*`) | every unit matching `Output::Deliver` for a user body; units reading the record bound |
| c9 (outbox units) | units that end with the receiver's `Deliver` |
| m4b | units matching `Deliver` |
| f0 (codec units, `record_bounds_reader`) | only if the record were always version 4; with "version 3 when empty", none for records without entries |
| s1 (`cairn-accept` cells) | the in-doubt class and its counts |
| node tests (`node_support`, `u4_capped_driver`) | `Deliver` matched by `..`-less patterns; protected |

Review probe `p3_destroy_failure_delivers_once_across_reboot` stays `#[ignore]` and unchanged; an inbox-enabled unit of I-U1 covers what it shows.

## 9. Open questions

**For the cryptographer.**
- C-1. Is it acceptable that an accepted message's plaintext outlives the receipt under wrapping keys on the same flash, bounded by the application's acknowledgement and by `capacity`, given that today's guarantee for an accepted body on flash is erasure at the receipt? (P11.)
- C-2. Should the id be a hash under a new label (hiding `th` from the application's database), or the raw 40 bytes?
- C-3. Does storing plaintext in the hot record, which every commit of the session reseals under a fresh wrapping key, change any argument of the store review (U7) beyond the size?
- C-4. Is I-01's refusal before the trial (a sender cannot tell a full inbox from a lost frame) acceptable as an unauthenticated signal, as K-04 is?

**For the owner.**
- O-1. Switch the inbox on in the product build (this note: yes), and off or on by default in `NodeConfig` (this note: off, so that no frozen oracle changes)?
- O-2. Accept P11 and residual risk 12 (section 10) as written.
- O-3. Capacity per profile (4 on LoRa, 1 on a fast link).
- O-4. A full inbox stops the session's whole receive side, statements and ratchet included; or refuse user bodies only, after the trial, at the cost of a trial per fetch.
- O-5. On LoRa a frame refused by a full inbox is a receiver drop shown at the receiver only.
- O-6. Session deletion discards unacknowledged bodies (shown); or refuse the deletion while bodies wait.
- O-7. Store a 32-byte frame digest per entry so the mailbox client can delete the residue cell after a cut.
- O-8. v0.4 carries this as §8.6; the amended v0.3 lines (7.5).
- O-9. Adopt D as well (release at once when only the destroy failed with power on), at the cost of a change to the store's error contract.
- O-10. A3 (a third per-session record) if Phase 3 measures A1's rewrite cost as too high.
- O-11. Partial §11 objects across a reboot (1.4): out of scope here; a later design if user objects are defined.

**Decided here, reversible.**
- D-1. Codec: version 3 when the inbox is empty, version 4 with an entry (7.4).
- D-2. The id is the raw 40 bytes.
- D-3. Default capacities 4 and 1; allowed range 1 to 16.
- D-4. `ack` commits on a capped or halted session.
- D-5. K-04 before I-01.
- D-6. Changing the setting with entries waiting keeps and releases them.
- D-7. Entries are released at boot in session order, then (epoch, counter) order.
- D-8. A new variant `Output::Received`, not a field on `Deliver`.

## 10. Draft threat-model and claims text (for the owner to apply)

**`docs/pq-claims.md`, new row beside P10:**

| ID | Claim | Attacker | Gives up | Where | Status |
|---|---|---|---|---|---|
| P11 | A received message waiting for the application's acknowledgement cannot be read from a seized device | Physical | Nothing | Inbox, R7-C11 | **Not provided.** A message the node has accepted is stored, in its session's record, encrypted under wrapping keys kept on the same flash, which gives erasure, not secrecy against whoever holds the device. Its body is readable from a flash dump from its receipt until the commit of the application's acknowledgement returns (no time bound: an application that never acknowledges keeps it; at most `capacity` bodies per session, because a full inbox stops that session's receive side), and after a power loss inside that commit until the next boot completes. A body is unrecoverable from the flash once that commit's last step or the next boot destroyed the superseded key (§8 line 672, line 679). The message key itself is still erased at the receipt. Rollback is not detected (P7): an earlier key slot and record written back make the inbox release an acknowledged message again, under the same id | `i-acked-body-is-gone` (I-U2 flash dump), `i-full-inbox-refuses-before-trial`; Phase 3 flash dump |

**`stages/00_design/output/threat_model.md`, "Captures a device" row, "Gives up" column, add:** "received messages waiting for the application's acknowledgement (at most the inbox capacity per contact)".

**Residual risk 12 (new):** "12. Received messages that the application has not yet acknowledged are readable from a seized device, for as long as the application does not acknowledge them (at most the inbox capacity per contact), and after a power loss inside the acknowledgement until the next boot. Writing an earlier record back to the flash makes an acknowledged message be released again under the same id. Neither is detected (R7-C11; P7, P11)."

**Wording discipline.** Nothing here claims the inbox is secure or lossless; the claims are the walked sequences of sections 3.A and 5, by design, not reviewed. "Nothing accepted is lost" is a design property to be shown by the units of section 11, not a claim until they pass and are reviewed.

## 11. Units and build plan

### 11.1 Units (described, not written)

Written by an oracle session that does not implement, deep tier (they change receive rows and the store). Each names its expected failure on today's code.

| Unit | What it shows | Fails today because |
|---|---|---|
| `i-off-by-default-is-unchanged` | with `inbox: None`, outputs and record bytes equal today's for a reference conversation | (passes; regression guard) |
| `i-received-after-commit` | with the inbox on, a user message gives `Received { id }` after the receipt commit; the id is `th || epoch || counter` | no `Received`, no config |
| `i-destroy-cut-releases-at-boot` | a cut at the receipt's destroy (the s1a m2 row, DATA and DATA_RK): after boot, `Received` with the same id, once | the body is lost |
| `i-destroy-io-releases-after-reboot` | an `Io` error at the destroy with power on (S1A-1): `NotCommitted`, then after the reboot `Received` | lost |
| `i-early-cut-leaves-frame-acceptable` | cuts at m0, m1 (plain and torn): no entry; the frame is accepted again later, `Received` once | no inbox |
| `i-redelivered-until-acked` | a reboot before `ack` releases the entry again with the same id and body | no inbox |
| `i-ack-removes` | after `ack` returned, a reboot releases nothing; `AckReport::unknown` counts an id acknowledged twice | no `ack` |
| `i-ack-cut-every-step` | cuts at a0, a1, a2: before a2 the entry is released again, same id; at a2 not | no `ack` |
| `i-full-inbox-refuses-before-trial` | at capacity, a held-tag frame is `Kept`, no AEAD trial (counted by the test hook), nothing committed, `InboxFull` shown once | no I-01 |
| `i-full-inbox-moves-nothing` | at capacity, skipped keys, RESYNC window and ratchet state are byte-equal before and after a burst of frames | no I-01 |
| `i-only-user-bodies-enter` | statements, refused bodies (K-05, M-06) and §9-only frames leave the inbox empty | no inbox |
| `i-delete-discards-shown` | deleting a session with waiting bodies shows `InboxDiscarded(n)` before the deletion commit | no inbox |
| `i-record-bound` | the hot record of a full inbox at the largest content per profile stays within `bound + 1 + capacity x (10 + max_body - 1)` | no section |
| `i-v3-reads-as-empty` | a version-3 record loads with an empty inbox; an empty inbox writes version-3 bytes | (partly passes) |
| `i-acked-body-is-gone` (I-U2) | flash dump after the ack commit and after the next boot: no record that opens holds the body; heap scan after `ack` finds no copy | no inbox |
| `i-accept-no-loss` (I-U3) | `cairn-accept` with the inbox on over seeds 1 to 200: no `AcceptedLost`, no `IdConflict`, no in-doubt cell | in-doubt class exists |

### 11.2 Build plan, in dependency order

| Step | Unit | Crates and files | Oracle writer | Loop check |
|---|---|---|---|---|
| 1 | Owner rulings O-1 to O-6, R7-C11 recorded | — | — | — |
| 2 | I-U0: the draft §8.6 reviewed (deep tier, not this session) | `docs/spec-drafts/v0.4/inbox.md` | reviewer | single pass: no executable oracle for prose |
| 3 | I-U1 oracle written and frozen | `conformance/tests/i_*.rs` (new) | non-implementer, deep tier | — |
| 4 | I-U1 build: core inbox | `cairn-core`: `node.rs` (config, `Output::Received`, `ack`, `inbox`, boot release), `node/carrier.rs` (I-01), `session/receive.rs` (append before `commit_receipt`), `session/commit.rs` (ack commit), `session.rs` (release with id), `codec/hot.rs` (section, versions 3/4) | — | **build-down loop**: oracle = the frozen I-U1 units plus `make verify`; units checkable one by one; isolated branch; more than four rounds expected; runner-enforced budget per the loop contract; protected: existing tests, vectors, frozen spec, the I-U1 oracle |
| 5 | I-U2: heap and flash-dump audit after ack | `cairn-core/tests` (new file beside `m2_heap_scan.rs`) | non-implementer, deep tier | single pass: one unit |
| 6 | I-U3: checker by id, `AcceptedLost`, `AckedReleased`, in-doubt removed; `would_open` test hook | `cairn-accept` (`driver.rs`, `accept.rs`), `cairn-core` (`test-hooks`) | non-implementer, deep tier (changes the acceptance judge) | repair loop on the seeds: oracle = the held-out seed run; checker files protected from the implementer |
| 7 | I-U4: docs | `crates/cairn-core/README.md`, `docs/status.md`; claims and threat text applied by the owner | — | single pass |
| 8 | Review of I-U1 to I-U3 (deep tier, separate session), held-out run on `internet-basic` with injected power losses | — | reviewer | — |

**Re-freezes.** None with the inbox off by default. If O-1 makes it default-on: the oracles of section 8 are adjusted by their oracle writer and re-frozen before step 4, and `conformance/Cargo.toml` is re-hashed in f0 as in `145f5b7`.

**Who may not write what.** The I-U1 implementer may add tests and may not edit the I-U1 oracle, the s1a, c8, c9, m4b, f0 or s1 oracles, any `tests/vectors/` file or the frozen specification; a needed change stops the task as "Blocked: needs a human".

## 12. Proposed ruling R7-C11

### R7-C11 The persistent inbox (S1A-1 and the S1 measurement; proposed 2026-11-28 by the inbox design session, round 1; for the controller to record)

**Ruling.** For P=QP, ahead of specification v0.4, a node with the inbox switched on follows `docs/spec-drafts/v0.4/inbox.md` (§8.6). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Same commit.** A received user body (application type 0x00, its content) is added to an inbox section of its session's hot record after every decision row of §7.4 and R7-C8 has passed, and is committed in the receipt's own commit. A receipt whose commit did not return releases nothing in that call; boot decides from the generation it loads.
2. **Handover and id.** The body is output as `Output::Received { peer, id, body }` after that commit, and again by every boot until acknowledged. The id is `th || u32 epoch || u32 counter` (40 bytes) of the entry that opened it; it is never sent on any carrier.
3. **Acknowledgement.** `Node::ack(peer, ids)` removes the listed entries in one hot-record commit; the body is unrecoverable from the flash once that commit's last step, or the next boot, destroyed the superseded key. An acknowledgement whose commit did not return acknowledges nothing. The inbox is a rule of its own: R7-37 (i) concerns outgoing bodies and does not apply to it.
4. **Bound.** At most `capacity` entries per session (default 4 on LoRa profiles, 1 on a fast link). At capacity every frame with a held tag of that session is refused before any trial (row I-01: kept, nothing committed, shown once until an ack); with no held tag it stays silent (M-03). K-04 is checked before I-01.
5. **Deletion.** Deleting or replacing a session discards its unacknowledged bodies in the deletion's commit and shows how many first.
6. **Amended for nodes with the inbox on:** §7.4 step 7 (line 579) "deliver the body" reads "add the body to the inbox in the receipt commit; release it with its id"; M2 (line 613) reads "releases at most one body per id, and may release it again under that id until acknowledged"; line 624 adds the inbox section to the hot record; line 687's bound grows by `1 + capacity x (10 + max_body - 1)`; line 688 adds the discard of item 5; boot (line 676 to 682) gains a last step releasing every entry. No label, frame, size, derivation, key schedule, record version or vector changes. The core codec writes version 3 when the inbox is empty and version 4 otherwise.
7. **Opt-in.** `NodeConfig::inbox`, default `None`, keeps today's behaviour; the product build switches it on.
8. **Checker.** With the inbox on, `cairn-accept` judges deliveries by id, adds `AcceptedLost`, `AckedReleased` and `IdConflict`, and removes the in-doubt class: a held cell is residue if and only if its frame was accepted or its id was released.

**Why.** S1A-1 and the S1 measurement (228 of 43,204 messages lost across 1,499 injected power losses on `internet-basic`): a cut or store error at the receipt commit's last step consumes the entry durably while the body exists only in RAM. Putting the body in the same commit makes "entry consumed" and "body durable" one fact of one record, by the §8 commit's existing one-loadable-generation property, with no reconciliation, no randomness per message and no change to the store.

**Cost.** Plaintext of accepted, unacknowledged messages on the flash under wrapping keys on the same flash, until the acknowledgement commits (P11, residual risk 12), at most `capacity` per session. One extra hot commit per acknowledged batch. The receipt record grows by 10 bytes plus the content; the hot record bound grows by up to 753 bytes on Meshtastic, 549 on MeshCore, 1,681 on Reticulum and 65,491 on a fast link; every commit of a session with a waiting body rewrites it. A full inbox stops that session's whole receive side; on LoRa a frame refused then is a receiver drop, shown at the receiver. A downgrade while bodies wait loses that session (`SessionLost`).

**Units (conformance, oracle written before the code by a session that does not implement, deep tier):** the sixteen units of section 11.1.

**Reversal.** Switch `NodeConfig::inbox` off: no new entry is added, waiting entries are still released and can be acknowledged. Removing the code afterwards costs the version-4 records (sessions holding entries show `SessionLost` on a build without it) and the I-U1 to I-U3 units, retired with the ruling; the checker returns to the in-doubt class.

**Status.** Proposed. Not reviewed. v0.3 is not edited.

**Owner items:** O-1 (product on; default off), O-2 (P11 and residual risk 12), O-3 (capacities), O-4 (what a full inbox stops), O-5 (the LoRa drop), O-6 (deletion), O-7 (frame digest), O-8 (v0.4 placement). Cryptographer: C-1 to C-4.

# The persistent inbox: design note

**Unit.** None yet; proposed here as plan units I-U1 to I-U4 (section 11). Written 2026-11-28 by the inbox design session, which writes no code and edits no existing specification, test or source file. The owner approved designing it on 2026-11-28 ("Yes, design it"). Branch `pqp/inbox-design`, cut from `origin/pqp/s1-u1-build` with `origin/P=QP` merged.

**State.** Round 1. Not reviewed by anyone. Nothing here is built. Draft specification text: `docs/spec-drafts/v0.4/inbox.md`. Proposed ruling R7-C11: the last section. Every property below is **by design, not reviewed**: it is argued by walking the store mutations, not shown by a test or a model.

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

### 3.F Comparison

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

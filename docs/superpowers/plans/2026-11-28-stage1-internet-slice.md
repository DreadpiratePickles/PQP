# Stage 1: the experimental internet slice, build plan (2026-11-28)

**Source.** Stage 1 of `docs/superpowers/plans/2026-11-25-p-eq-qp.md` (section 4) and its exit gate. Draft text: `docs/spec-drafts/v0.4/internet-slice.md` ("the draft"). Design note: `stages/00_design/output/s1_internet_slice_design.md` ("the note"). Written by the Stage 1 design session; not reviewed; not started.

**When it may start.** The v0.4 specification work of Stage 1 may start once the U5 build is merged into `P=QP`, alongside U11 (ruling 3 of 2026-11-27, on branch `pqp/session-2026-11-27`). Stage 1 code lands on `P=QP` only. `main` receives `P=QP` only at the Stage 0 exit gate.

**Experimental; do not rely on this for safety.** Alpha limits: text only, one device, no hosted backup, no push, in-person pairing, self-hosted relay, nothing deployed.

**Standing rules that bind every unit.** Tests never touch the network: transports are in-process (loopback sockets only after the owner answers note O1). Nothing is deployed. No install without the owner's approval. Every crate except host-only ones is `#![no_std]`, builds for `riscv32imac-unknown-none-elf`, and has `#![forbid(unsafe_code)]`. Fail closed: every failure on a decision path returns an error and delivers nothing; commit before release; no counter, entry, generation, capability or key reuse; nothing delivered twice. Protected: `tests/vectors/`, frozen oracles, existing tests, the frozen v0.3 text and `capabilities.md` (the C8 oracle reads it); a needed change stops the unit as "Blocked: needs a human". Explicit `git add` of named files only. Model tier set on every agent.

## 1. Crates

| Crate | Kind | Job |
|---|---|---|
| `cairn-mailbox` (new) | `no_std` with `alloc`, `forbid(unsafe_code)`, bare-metal build | The client that runs on a node: mailbox control messages (draft §2), descriptor state and its region (§7.4), cell envelope (§3), queue client state machine and fetch passes (§4.6), link client (§5), rotation (§6.3). Sans-I/O: it takes a `Transport` trait object and a clock value; it owns no socket |
| `cairn-relay` (new) | Host only (`std`), excluded from the bare-metal build like `cairn-sim` and `cairn-accept` | The self-hosted mailbox service: queue store with commit before acknowledge (§4.3), link server (§5), an in-memory store with crash injection, later a file store. No metrics or logs of IP addresses by default |
| `cairn-core` | existing | Draft §1: type 0x02, feature bit 0, `send_control`, K-10, K-11, the receive disposition, one narrow draw for the mailbox layer |
| `cairn-delivery` | existing | `Carriers::MAILBOX` (draft §7.1); possibly a read-only call for a sealed entry's frames (draft §7.2, to verify) |
| `cairn-accept` | existing, host only | Internet and cross-carrier cells; the checker learns cells, rotation and the relay |
| `cairn-sim` | existing, host only | Unchanged; the LoRa channel of the cross-carrier cell |

The Makefile's bare-metal line (`cargo build --workspace --exclude cairn-sim --exclude cairn-accept ...`) gains `--exclude cairn-relay`; `cairn-mailbox` is built by it with no change.

## 2. Units, in dependency order

"Oracle" means tests written first by a session that does not implement the unit, frozen with a hash, then implemented against; used for every unit that is a state machine or handles keys. "Test-first" means the implementer writes the failing test first; used for plumbing. Tiers follow `CLAUDE.md` (deep tier for every review) and the owner's instruction of 2026-11-05 (standard or bulk tier for most work; deep tier only where the task needs deep reasoning). Every unit ends with `make verify` green and an independent review by a deep-tier session that did not write it.

### S1-U0 Review of the draft and the note (documents only)

- **Job.** A separate deep-tier session reviews the draft and the note against v0.3, `capabilities.md`, R7-C7, R7-C8, R7-C9 and the threat model: re-derives every Total, checks every citation, checks the commit points for a power-loss gap, and checks the claims wording. Also runs the four checks the draft marks "to verify" that need only reading: (a) whether `Node::on_carrier` makes every failed receive commit visible (draft §1.3); (b) whether `cairn-delivery` can return a sealed, not carried entry's frames without a boot (draft §7.2); (c) whether any `conformance/tests/c8*` unit asserts that 0x02 is K-07 under a statement with feature bit 0 set (draft P8, P9); (d) which second implementation of AES-256-GCM-SIV and X-Wing is available for vectors without a new install (draft §10).
- **Output.** `stages/03_verify/output/s1_draft_review.md`: PASS, PASS WITH FIXES or FAIL, findings numbered S1D-n; the draft is revised by its author in a round 2.
- **Tier.** Deep (review). **Loop check:** single pass; no executable oracle for a document.

### S1-U1a The receive disposition (draft §1.3), before S1-U1

- **Why first.** S1-U0 check (a) found that the disposition cannot be derived from `on_carrier`'s outputs (S1D-4): `Status::StoreError` is also shown after a receipt commit that succeeded, and "no output" covers M-03, M-04, M-05 to M-07 and a rolled-back refusal alike. S1-U1 needs `Accepted` apart from everything else, so the disposition comes first, alone.
- **Job.** In `cairn-core` only: the node's carrier entry point returns one disposition per frame, as a new return value beside its outputs: `Accepted` (this frame's receipt commit returned, including a frame refused by a row that erases its entry and commits: M-05, M-06, M-07 and the erasing K-rows, and a byte-identical RESYNC that reopened the kept entry, which commits nothing by v0.3 §7.4 step 7's exception; a later store error in the same call does not change it), `NoTag` (M-01, M-02, M-03; nothing committed), `Kept` (M-04, K-04, or a refusal after AEAD-Open that the session rolled back; nothing committed, entries kept), `NotCommitted` (this frame's receipt commit failed or was not tried: M-09, a refused commit, a stopped store). Exactly one per frame. The outputs, statuses, rows and stored records do not change: the existing `on_carrier` keeps its signature and behaviour and is implemented over a new call that also returns the disposition (the name is the implementer's), so no existing test or oracle is touched.
- **Not in it.** Nothing else of S1-U2: no type 0x02, no feature bit, no `send_control`, no K-10 or K-11, no narrow draw.
- **Tests first.** Oracle by a **deep-tier session that does not implement** (it reads the receive path's commit points), written and frozen with a hash before the code: one scripted frame per row and its disposition (an accepted DATA, DATA_RK and RESYNC; M-01; M-02; M-03; M-04; M-05; M-06; M-07; an erasing K-row; K-04; a rolled-back refusal after AEAD-Open where a test hook reaches one, otherwise recorded as unreachable on valid state); each of the three cases of check (a) (failed RESYNC emission commit, failed promotion table commit, failed halt mirror) returns `Accepted` while still showing `StoreError`; a failed receipt commit by store fault injection and a stopped store each return `NotCommitted`; a power loss at every store mutation of a receive: after reboot the frame's entry is erased exactly when the disposition returned was `Accepted`; for every case the outputs and statuses are byte-identical to today's `on_carrier` (compared in the test). Existing C7, C8 and C9 oracles stay green unchanged; if one cannot, stop as "Blocked: needs a human".
- **Tier.** Oracle: deep. Implementation: standard. Review: deep, with a mutation pass (report `Accepted` before the commit; report `Accepted` for M-04; report `NoTag` for M-06): each must be killed.
- **Verification.** `make verify`, `make conformance-done`, `make accept-smoke` unchanged.
- **Loop check:** build-down loop. Oracle: the frozen units; one row per unit; a bad round is a branch; more than four rounds expected (four values, a dozen rows).

### S1-U1 The thinnest end-to-end path

- **Job.** Two `Node`s in one process exchange messages through an in-process relay over an in-process transport, reusing the existing session, the outbox and the acceptance checker, so that `cairn-accept` gains an internet cell now. Contents: in `cairn-mailbox`, the cell codec (draft §3: `k_env` and `k_nonce` from `queue_secret`, the AAD over `send_id` and `cell_len`, with the labels of ruling R7-C10) and a minimal queue client (PUT, FETCH with `after_seq`, DELETE by (seq, digest), the fetch cycle of draft §4.6 with the delete rule below); in `cairn-relay`, an in-memory relay with CREATE, PUT (deduplication by cell digest, quota refusal), FETCH and DELETE, each with the ordered checks of draft §4.3, and commit before acknowledge on its in-memory store; an in-process `Transport` (a pair of byte queues in one process, compiled only for tests and the host harness) that carries requests and responses **without the link of §5**; in `cairn-accept`, a carrier option `mailbox` that replaces the per-direction `cairn-sim` channel by a relay queue per direction, with each side's descriptor installed by the harness through a test hook (control messages come in S1-U3).
- **Needs first.** S1-U1a merged. Ruling R7-C10 recorded by the controller (the six labels and the cell envelope; design note, end). If either is missing, the unit does not start.
- **Carrier bit.** The outbox entries of S1-U1 use `Carriers::MESH` as a stand-in bit for "the carrier the harness gives this direction". No outbox record format, no `Carriers` value and no frozen C9 unit changes in S1-U1; `Carriers::MAILBOX` (ruling proposal P11) comes in S1-U6 only, after the C9 re-freeze (S1D-7).
- **Cell length.** The `internet-basic` cell uses, for each direction, `cell_len >= profile max_frame + 30` of the receiving side's profile, so every frame the core seals fits a cell (draft §6.2, S1D-22). The codec's own tests also use 212.
- **Delete and pass rule (draft §4.6, S1D-2, S1D-4).** Per queue, per fetch cycle:
  1. Fetch a queue only while the node serves its session (Paired or Pending; not halted; not unavailable). A queue of a session the node does not serve is not fetched, so none of its cells is deleted.
  2. FETCH with `after_seq` = 0, then with the highest sequence number of the previous page, until a page returns 0 cells.
  3. For each page: open each cell. An E-refused cell goes on the delete list. A cell whose digest is in the queue's deleted-digest set (RAM, the last 256 digests deleted after `Accepted`) goes on the delete list without being offered.
  4. Offer every other frame to the core in sequence order, one per call, and record the S1-U1a disposition. `Accepted`: on the delete list. `NoTag` and `Kept`: kept; never deleted on that disposition. `NotCommitted`: send DELETE for the list as it stands (only cells already `Accepted` or E-refused), then end the cycle; retry at a later poll.
  5. Passes: while the last pass made at least one frame `Accepted`, offer again every kept frame of the page, in sequence order; at most `max_cells` passes.
  6. DELETE every (seq, digest) on the list, only after each listed frame's disposition was returned; on DONE, add the `Accepted` digests to the deleted-digest set.
  **Pass rule of the unit:** a cell is deleted only if its frame returned `Accepted`, its digest is in the deleted-digest set, or the envelope refused it; any other deletion is a failure. In S1-U1 the delete list is RAM only (point M8, which commits it, comes with the mailbox region in S1-U3); a cell accepted just before a power loss stays kept.
  **What bounds the relay's storage for kept cells and for an unserved session:** the queue's `quota_cells` (then QUOTA to the sender, whose frames stay in its outbox, bounded by its capacity, 8 per peer, and its 72-hour not-sent retention, shown) and `retention_s`. In S1-U1, which has no retention (S1-U5), the in-memory relay's quota alone bounds it.
- **What it deliberately leaves out.** The link (S1-U4), control messages and generations (S1-U2, S1-U3), CLOSE, DESTROY, retention, lifetime and `expired_total` (S1-U5), rotation (S1-U7), the mailbox region and M8 (S1-U3). The in-process transport is not a network transport and is never built into a node image: it exists only behind `cfg(test)` or a host-only feature, stated in both READMEs.
- **Tests first.** Oracle (cell codec handles keys; relay queue is a state machine), by a standard-tier session that does not implement. Known answers: HKDF, HMAC and SHA-256 computed outside the crate with `python3.11`; AES-256-GCM-SIV from the system OpenSSL through `ctypes` in a committed `python3.11` script, as a vector-generation tool only (controller's ruling on S1D-26): the script first reproduces the 26 RFC 8452 cases of `crates/cairn-primitives/tests/vectors/aes_256_gcm_siv_rfc8452.json` and refuses to write if one fails, and records beside the vectors the library's version string, the SHA-256 of the library file, and its own SHA-256; the tests read the vector files and never call OpenSSL. Units: cell known answers at `cell_len` 212 and one larger value; round trip; E-01, E-02 (every byte position flipped, and a cell sealed under another `send_id` or `cell_len`), E-03 (frame_len 20, `cell_len - 29`, a non-zero padding byte); determinism (same frame and queue, same cell; different frame, different cell); the same queue's cells open whatever generation announced it (S1D-1). Relay, each check of draft §4.3 in its order with its answer (SIZE, NOQUEUE before SIZE on PUT, CONFLICT, the CREATED repeat for an equal request after a policy change); PUT then FETCH returns it; the same cell twice is stored once (`dup` = 1); QUOTA at `quota_cells` with nothing evicted; FETCH does not delete; FETCH with `after_seq` skips lower cells; DELETE with a matching seq and a wrong digest erases nothing; DELETE of an unknown entry is ignored; sequence numbers strictly increase; the store's crash between store and answer gives a stored cell and a repeat PUT answers `dup` = 1. Client: each step of the delete rule, including a `NoTag` cell kept across cycles and accepted at a later one, a cell of an unserved session never fetched, and `NotCommitted` deleting only the cells already `Accepted`. Acceptance cell `internet-basic`: 200 seeded conversations, both directions, ratchet steps, no violation of the existing checker's invariants; at the end every relay queue is empty except kept cells whose frame the checker's audit shows was already accepted (each listed with its seed; a kept cell whose frame was never accepted is a violation).
- **Tier.** Oracle: standard. Implementation: standard. Review: deep.
- **Verification.** `make verify`; the new cell in `make accept-smoke` (four cells today, five after); the checker's planted faults still fail as today; planted faults "delete before the core's commit", "delete on `NoTag`" and "fetch an unserved session" must each fail the cell or a unit.
- **Loop check:** build-down loop. Oracle: the frozen unit tests and the acceptance cell; units checkable one by one; a bad round is a branch; more than four rounds expected (codec, relay, client, harness). Runner: `stages/02_build/loop/` as for Stage 0.

### S1-U2 Core control channel (draft §1)

- **Job.** In `cairn-core`: application type 0x02 (output `Control` after the commit, never delivered; K-07 when the own feature bit 0 is clear); feature bit 0 set from a new `NodeConfig` field and stated through the existing C8 change rule; `send_control` through the §9.2 SEND row with K-10 and `BodyTooLong` refusals before any state change (not K-09: draft §1.1, S1D-6); K-11; one narrow 32-byte draw for the mailbox layer and the link client that refuses while the RNG test has failed. The receive disposition is S1-U1a's, already merged; S1-U2 adds `Control` outputs to it and changes no disposition.
- **Tests first.** Oracle by a deep-tier session that does not implement (it changes the session's send and receive rows): 0x02 with bit 0 clear is K-07 exactly as today; with bit 0 set it is output once, after the commit, and never as `Deliver`; empty content K-11; `send_control` accepted while the exchange gate is shut (no K-09), refused with either bit clear (K-10) and too long (`BodyTooLong`), each refusal with no state change (compare the stored records byte for byte); a control frame counts toward the send cap; a valid 0x02 body in a halting DATA_RK still halts, and an empty one (K-11) never reaches a §9 row (draft §1.1, S1D-27); a power loss at every mutation around a control receive gives at most one `Control` output and never a `Deliver`; the feature bit changes the own statement's generation once; a 0x02 frame returns the same S1-U1a disposition as any frame of its row. The existing C8 oracle must stay green unchanged (S1-U0 check (c)); if it cannot, stop as "Blocked: needs a human".
- **Tier.** Oracle: deep. Implementation: deep (session rows). Review: deep, with a mutation pass.
- **Verification.** `make verify`, `make conformance-done`, the heap scan (no new key material, but the draw is new), `make accept-smoke` unchanged.
- **Loop check:** build-down loop (oracle exists, units checkable, cheap, more than four rounds).

### S1-U3 Mailbox control and descriptor state (draft §2, §7.4, §7.5 M2 to M4)

- **Job.** In `cairn-mailbox`: encode and check DESCRIPTOR and NONE (§2.1, §2.2, D-01, D-02); the per-session state machine (creation at NONE generation 1, change, owed, resend interval, answer to `wants_ack`, order, own rollback D-05, D-06; §2.3); the mailbox region over `cairn_store::Store` with format version 0x01 and marker `cairn-mailbox` (§7.4), strict, commit before release; the sender rule "only the highest accepted generation, never back"; D-09. Replaces S1-U1's harness-installed descriptors by real control messages.
- **Tests first.** Oracle by a deep-tier session that does not implement (generations, rollback, secrets in a region): every check row in order, each length and field boundary; a resend changes nothing; an older or conflicting generation is D-03 and changes nothing; own rollback (restore the region to an older image, then accept the peer's acknowledgement) moves the own generation above every acknowledged one; a late frame with an older descriptor (delivered after a newer one, through the skipped-key path) is D-03 and the sender keeps the newer queue; power loss at every mutation of the region, plain and torn, at every commit point M2 to M4, gives no generation used twice with other fields and no queue used below the accepted generation; an unreadable record makes the session's mailbox unavailable, never generation 1 again; heap scan: no `queue_secret` or `recv_cap` in a freed block (as the outbox's `outbox_` heap tests do). Known-answer encodings from `python3.11`.
- **Tier.** Oracle: deep. Implementation: standard (against the frozen oracle). Review: deep, with a mutation pass.
- **Verification.** `make verify`, the new conformance units, bare-metal build of `cairn-mailbox`.
- **Loop check:** build-down loop.

### S1-U4 The link (draft §5)

- **Job.** Client side in `cairn-mailbox` (`no_std`), server side in `cairn-relay`: KEY_REQUEST and KEY with the pin check (L-01); HELLO and HELLO_R; `th_link`, `Combine`, the three Expand outputs, `confirm_r` (L-02, L-05); records with counter nonces, the 2^20 limit and the close before 2^32 (L-03, L-04); erasure of every handshake secret after use; one link per queue batch. Replaces S1-U1's bare in-process transport for requests: from here the in-process transport carries link bytes.
- **Tests first.** Oracle by a deep-tier session that does not implement (keys): handshake known-answer vectors for fixed X-Wing seeds and encapsulation randomness, the X-Wing parts from the implementation S1-U0 (d) found and the combiner, HKDF and HMAC parts from `python3.11`, generated by a script whose SHA-256 is recorded, stored under a new `tests/vectors/` directory (then protected); a wrong pin, a substituted `relay_ek`, a flipped bit in each field of HELLO and HELLO_R, a reordered, dropped, replayed or truncated record, an oversize stream message: each closes the link with the right L-row and acts on nothing; a client never sends a request before `confirm_r` verified; the relay decapsulates nothing for a pin that is not its own; heap scan for `esk_c`, `ss_s`, `ss_e`, `K_link`, `k_conf` after the handshake.
- **Blocked on nothing to build; experimental until reviewed.** The construction is note question C1 for the cryptographer. Until an answer, the link is labelled "construction not reviewed" in both READMEs.
- **Tier.** Oracle: deep. Implementation: deep (handshake). Review: deep.
- **Verification.** `make verify`; vectors pass; bare-metal build of the client part.
- **Loop check:** build-down loop (known-answer vectors are an executable oracle; more than four rounds expected).

### S1-U5 The full queue protocol (draft §4)

- **Job.** In `cairn-relay` and the client: CREATE idempotent on `recv_verifier` with CONFLICT and REFUSED (Q-08), CLOSE, DESTROY, the uniform NOQUEUE, retention with the `expired` count (Q-07), lifetime governing writes only, `remaining_s`, RATE and BUSY (Q-04), every response check (Q-01, Q-06); the relay's storage trait with an in-memory implementation and a crash-injecting one; a file-backed implementation for the host behind a feature, tested on a temporary directory only (no network). Client recovery of a `Creating` queue after a power loss (§4.1, M1).
- **Tests first.** Oracle by a standard-tier session that does not implement, from the draft's tables: one unit per request and response row; a relay crash between every storage step and its answer, followed by the client's retry, gives exactly the state one request would have given; NOQUEUE answers are byte-identical for unknown, wrong capability, closed and expired; retention erases and counts, quota never evicts; a queue past its lifetime refuses PUT and still serves FETCH and DELETE; a client power loss after M1 resends the same CREATE and gets the same identifiers.
- **Tier.** Oracle: standard. Implementation: standard. Review: deep.
- **Verification.** `make verify`; a fuzz target for the relay's request parser and one for the client's response parser under `fuzz/`, run for a bounded time in a manual job (not in `make verify` unless it already runs fuzz targets).
- **Loop check:** build-down loop.

### S1-U6 Carrier coordination with the outbox (draft §6.2, §7.1 to §7.3)

- **Needs first: a C9 re-freeze (S1D-7). Until it is done the unit stops as "Blocked: needs a human".** Ruling proposal P11 moves here from S1-U1. It changes behaviour a frozen oracle asserts: `c9_accept_commits_before_the_core_is_asked` (`conformance/tests/c9/units.rs` lines 761 to 767) expects `MESH | 0x02` to be refused with `DeliveryError::Carrier`, and `record::decode_hot` (`crates/cairn-delivery/src/record.rs` lines 129 to 131) refuses any stored `carriers` other than `MESH`, so a region written with the new bit is unreadable by an older build. Before any code: the controller records P11 and decides the outbox record format (a new region format version, or an older build that treats such a region as unavailable); then a session that does not implement S1-U6 re-freezes `ORACLE_c9` with P11 as the reason. The implementer never edits the C9 units.
- **Job.** In `cairn-delivery`: `Carriers::MAILBOX` accepted (ruling proposal P11, after the re-freeze above); eligibility `MESH` or `MESH | MAILBOX`, never `MAILBOX` alone (draft §7.1, S1D-8). In `cairn-mailbox` and the host harness: the delivery coordinator that takes outbox events and node outputs, chooses carriers (§6.2 defaults), puts, reports `carried` only after STORED, keeps refused frames in a RAM queue and retries with the outbox's backoff, and, if S1-U0 (b) found it necessary, the read-only call for a sealed entry's stored frames. The node's own statement uses the smaller of its carriers' limits (§6.2).
- **Tests first.** Oracle by a deep-tier session that does not implement (it decides when a message counts as carried): `carried` never before STORED; NOQUEUE, QUOTA, RATE, BUSY and a link failure each leave the entry not carried and its frames retried, never re-sealed; a power loss after STORED and before `carried` re-releases a byte-identical frame, which the relay stores once; a frame longer than `cell_len - 30` is never put; an entry eligible for MESH only never goes to the mailbox and the reverse; the statement of a node with both carriers carries the smaller limits; every acceptance invariant (no body sent twice, no entry sealed twice) holds under all of these.
- **Tier.** Oracle: deep. Implementation: standard. Review: deep.
- **Loop check:** build-down loop.

### S1-U7 Rotation and expiry (draft §6.3, §7.5 M5 to M7)

- **Job.** The rotation state machine on the recipient (Live, Overlap, Closing, Destroying; margin; overlap bound; forced rotation on Q-05; withdrawal to NONE), and the sender's switch to the higher generation.
- **Tests first.** Oracle by a deep-tier session that does not implement: a rotation with the peer online, offline for longer than the overlap bound, and rebooting at every commit point M2 to M7; cells put between the recipient's last fetch and CLOSE are fetched in the drain; PUT after CLOSE is NOQUEUE and the frames stay with the sender; never three queues; a forced rotation while one queue is in Overlap closes it first; an expired descriptor (relay lifetime passed) stops writes and loses no stored cell; withdrawal stops every PUT after the peer accepts NONE.
- **Tier.** Oracle: deep. Implementation: standard. Review: deep, with a mutation pass (delete before drain, skip CLOSE, accept a lower generation, keep three queues: each must be killed).
- **Loop check:** build-down loop.

### S1-U8 The acceptance matrix of the exit gate

- **Job.** In `cairn-accept`, the cells below, each at 2,000 conversations (the Stage 0 `make accept` size) and in the 10,000-per-cell run, with a held-out seed set the implementers never saw; and the checker's new invariants: no cell delivered as two messages; no message lost while the relay held its cell within retention and the recipient fetched within it; the adopted peer generation never goes back; never more than two receive queues; no frame put larger than its cell allows; every relay queue empty or destroyed at the end.

| Cell | What it does | Passes when |
|---|---|---|
| `internet-offline` | The recipient is stopped (no fetch) for a seeded time below retention while the sender sends up to its per-peer outbox limit; then it starts and drains | Every message delivered once, in the order the outbox's C9B-3 rule gives; no violation |
| `internet-reboot` | Power loss, plain and torn, on either node at every commit boundary in turn: the node's store (§7.3, §7.4), the outbox region (O1, O2), the mailbox region (M1 to M7), and the relay's store (every storage step) | No loss, no duplicate delivery, no counter, generation or capability reuse; every session recovers without re-pairing |
| `internet-dup-reorder` | The relay (a test relay, not the honest one) duplicates every cell with a seeded probability, returns each FETCH's cells in a seeded order, and replays deleted cells later | Every message delivered once; reordering within one fetch loses nothing (the passes of §4.6); replays find no tag |
| `internet-expiry` | Descriptors whose relay lifetime runs out during the conversation, with and without the recipient rotating in time | No loss of a stored cell; writes after expiry wait with the sender and go after the next descriptor; shown statuses as the rows say |
| `internet-rotation` | Seeded rotations on both sides, overlap bound reached and not reached, withdrawals, forced rotations | No loss, no duplicate, no rollback of a generation, never three queues |
| `cross-carrier` | One session on both a `cairn-sim` LoRa channel (Meshtastic profile, bursty 20% loss) and the mailbox; the coordinator moves the session between them on a seeded schedule (mailbox only, LoRa only, both), including moves while capped, mid-ratchet-step and across reboots | The same session throughout (same `th`, no re-pairing); ratchet steps continue on both sides; no loss beyond what the LoRa loss and windows make unrecoverable, each such loss shown as not delivered and never duplicated; no duplicate delivery; no key or counter reuse |
| `internet-retention-loss` (control) | The recipient is offline beyond retention | Lost cells are reported through `expired` (Q-07); nothing is delivered twice; the session recovers through RESYNC and delivers later messages |

- **Tests first.** The cells and the checker's new invariants are written by a standard-tier session that did not implement S1-U1 to S1-U7; planted faults (ack before commit, evict on quota, adopt a lower generation, destroy before drain, random cell nonces, a relay that drops CLOSE) must each fail a cell.
- **Tier.** Cells: standard. Review: deep.
- **Verification.** `make accept` and the 10,000-per-cell run on the held-out seeds; `make accept-smoke` gains the five-cell subset at its smaller size.
- **Loop check:** build-down loop: oracle is the checker plus planted faults; one cell per round.

### S1-U9 Loopback transport (waits for owner question O1)

- **Job.** A host-only TCP transport bound to 127.0.0.1 for `cairn-relay` and a host client, for a two-process demonstration (`cairn-accept`'s `demo` with `--carrier mailbox`). Never a non-loopback address in any test; the bind address is a constant in the test code, not configuration.
- **Tests first.** Test-first by the implementer (plumbing): framing across partial reads and writes; a closed socket is a link failure; the same scenario as `internet-basic` over loopback.
- **Tier.** Standard. Review: deep.
- **Loop check:** single pass: few rounds expected and the logic is S1-U4's, already oracle-tested.

### S1-U10 Documents and claims drafts

- **Job.** READMEs of the two new crates (status, the label, what it does not give, one line per dependency); drafts of the threat-model additions and the "balanced internet (alpha)" claims block (note section 2.5) handed to the controller and the owner, not applied; status pages show every unit merged ahead of its review as "built, review owed" (2026-11-27 instruction).
- **Tier.** Standard. **Loop check:** single pass; no executable oracle.

### S1-U11 Model queries (note section 6)

- **Job.** Write MB1 to MB7 as ProVerif models under `model/proposals/` or beside the existing ones, record results.
- **Tier.** Deep (writing), deep (review by another session). **Loop check:** single pass with review: the queries are the worker's own artifact, so there is no oracle independent of the worker; the controls (expected-false queries) and a separate reviewer are the check.

### S1-U12 Exit

- **Job.** The Stage 1 exit gate: S1-U8's matrix on held-out seeds, the planted-fault run, the new vectors, the model results, and a whole-slice review by a deep-tier session that wrote none of it.
- **Tier.** Deep. **Loop check:** single pass; it is the acceptance step.

### Later, not in this plan: remote single-use invitations

Outline in the note, section 7. Not started until the owner decides note question O10 and its queries exist.

## 3. Order and parallelism

S1-U0 first (it gated the draft's round 2, now applied). Then S1-U1a (the disposition, alone). S1-U1 after S1-U1a and after the controller records ruling R7-C10; it depends on draft §3.1 to §3.3, §4.2 to §4.4 and §4.6 as revised in round 2. Then S1-U2 and S1-U5 in parallel (core and relay are independent). S1-U3 after S1-U2. S1-U4 any time after S1-U1, in parallel with S1-U3. S1-U6 after S1-U2 and S1-U5, and after the C9 re-freeze of P11. S1-U7 after S1-U3 and S1-U6. S1-U8 grows a cell with each unit and is completed last. S1-U10 and S1-U11 any time after S1-U0. S1-U9 when the owner answers O1. S1-U12 last. At most six agents at once, as Stage 0.

## 4. Exit gate (the P=QP plan's words)

Offline send and receive, reboot at every commit boundary, duplicated and reordered mailbox delivery, expired descriptors and rotation all pass without loss, duplication or rollback; plus the cross-carrier cell (the differentiator) and the retention control. Then the slice is "built, experimental": no claim, no deployment, no public relay, until the owner decides.

## 5. Dependencies

One direct dependency is new for S1-U1 to S1-U8, and only in the host-only relay: an operating-system entropy source (first row below). Everything else is in the tree: the cryptography is `cairn-primitives` (X-Wing, ML-KEM through it, HKDF, HMAC, AES-256-GCM-SIV, SHA-256), storage is `cairn-store`, constant-time comparison is `subtle` (already a dependency of `cairn-primitives`), wiping is `zeroize`, and the relay is plain `std` with threads.

| Candidate | For | Licence | `no_std` | Status |
|---|---|---|---|---|
| `getrandom` 0.4.3 | The relay's (host) entropy source for its X-Wing seed, identifiers and encapsulation randomness, behind `cairn-primitives`' `Entropy` trait | MIT OR Apache-2.0 (checked in the crate's own `Cargo.toml` in the local registry; allowed) | Irrelevant (host only); to verify | Already in `Cargo.lock` transitively (0.2.17 and 0.4.3); a direct dependency of `cairn-relay` only. Needs the owner's install approval only if not already resolvable offline |
| `clatter` | Alternative link handshake (post-quantum Noise), only if the cryptographer prefers a published pattern (note C1) | MIT (reported by an earlier research note; to verify) | Reported yes; to verify | Not adopted |
| `tokio` | An async relay, if threads do not scale | MIT (to verify) | No | Not needed for Stage 1; not adopted |
| `tungstenite` | WebSocket outer transport for networks that block raw TCP | MIT OR Apache-2.0 (to verify) | No | Not adopted; Stage 2 at the earliest |
| `socket2`, `mio` | Lower-level sockets | to verify | No | Not needed; `std::net` suffices |

Each adopted candidate gets one line in the owning crate's README and passes `cargo deny`. A build-script review is added to the gate for any new crate (proposal 2026-11-25 section 5).

## 6. What is the owner's alone

Any relay deployment (public, test or testnet); spending; any security claim, including the claims block; edits to the frozen v0.3 specification or to vector files already protected; sending the review packet (note questions C1 to C8 go into it after S1-U0); the licence of `cairn-relay`; whether loopback sockets count as network access (O1); every item of note section 5.2.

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

### S1-U1 The thinnest end-to-end path (first unit)

- **Job.** Two `Node`s in one process exchange messages through an in-process relay over an in-process transport, reusing the existing session, the outbox and the acceptance checker, so that `cairn-accept` gains an internet cell now. Contents: in `cairn-mailbox`, the cell codec (draft §3, with `k_env` and `k_nonce` from `queue_secret`) and a minimal queue client (PUT, FETCH, DELETE, the fetch passes and delete-after-commit of §4.6); in `cairn-relay`, an in-memory relay with CREATE, PUT (deduplication by cell digest, quota refusal), FETCH and DELETE (§4.3) and commit before acknowledge on its in-memory store; an in-process `Transport` (a pair of byte queues in one process, compiled only for tests and the host harness) that carries requests and responses **without the link of §5**; in `cairn-accept`, a carrier option `mailbox` that replaces the per-direction `cairn-sim` channel by a relay queue per direction, with each side's descriptor installed by the harness through a test hook (control messages come in S1-U3).
- **What it deliberately leaves out.** The link (S1-U4), control messages and generations (S1-U2, S1-U3), CLOSE, DESTROY, retention and lifetime (S1-U5), rotation (S1-U7). The in-process transport is not a network transport and is never built into a node image: it exists only behind `cfg(test)` or a host-only feature, stated in both READMEs.
- **Core use.** Until S1-U2 adds the disposition, the harness derives "do not delete" from `Status::StoreError` in the call's outputs, as far as S1-U0 check (a) found that sound; if it found it unsound, S1-U1 deletes only after the next successful call and records the gap.
- **Tests first.** Oracle (cell codec handles keys; relay queue is a state machine), by a standard-tier session that does not implement, with known-answer values for HKDF, HMAC and SHA-256 computed outside the crate with `python3.11` and the AES-256-GCM-SIV values from the second implementation S1-U0 (d) found (if none, the cell KATs are round-trip and fixed-input tests only, recorded as a gap): cell round trip at `cell_len` 212 and one larger value; E-01, E-02 (every byte position flipped), E-03 (frame_len 20, `cell_len - 29`, a non-zero padding byte); determinism (same frame, same cell; different frame, different cell); relay: PUT then FETCH returns it; the same cell twice is stored once (`dup` = 1); QUOTA at `quota_cells` with nothing evicted; FETCH does not delete; DELETE of an unknown sequence number is ignored; sequence numbers strictly increase; the store's crash between store and answer gives a stored cell and a repeat PUT answers `dup` = 1. Acceptance cell `internet-basic`: 200 seeded conversations, both directions, ratchet steps, no violation of the existing checker's invariants, every relay queue empty at the end.
- **Tier.** Oracle: standard. Implementation: standard. Review: deep.
- **Verification.** `make verify`; the new cell in `make accept-smoke` (four cells today, five after); the checker's planted faults still classified; a planted fault "delete before the core's commit" must fail the cell.
- **Loop check:** build-down loop. Oracle: the frozen unit tests and the acceptance cell; units checkable one by one; a bad round is a branch; more than four rounds expected (codec, relay, client, harness). Runner: `stages/02_build/loop/` as for Stage 0.

### S1-U2 Core control channel (draft §1)

- **Job.** In `cairn-core`: application type 0x02 (output `Control` after the commit, never delivered; K-07 when the own feature bit 0 is clear); feature bit 0 set from a new `NodeConfig` field and stated through the existing C8 change rule; `send_control` through the §9.2 SEND row with K-09, K-10 and `BodyTooLong` refusals before any state change; K-11; the per-frame receive disposition `Accepted`, `NoTag`, `Kept`, `NotCommitted`; one narrow 32-byte draw for the mailbox layer that refuses while the RNG test has failed.
- **Tests first.** Oracle by a deep-tier session that does not implement (it changes the session's send and receive rows): 0x02 with bit 0 clear is K-07 exactly as today; with bit 0 set it is output once, after the commit, and never as `Deliver`; empty content K-11; `send_control` refused before the gate (K-09), with either bit clear (K-10), and too long (`BodyTooLong`), each with no state change (compare the stored records byte for byte); a control frame counts toward the send cap; a power loss at every mutation around a control receive gives at most one `Control` output and never a `Deliver`; the feature bit changes the own statement's generation once; every disposition from a scripted frame of each kind (accepted, M-03, M-04, M-06, K-04, a failed commit). The existing C8 oracle must stay green unchanged (S1-U0 check (c)); if it cannot, stop as "Blocked: needs a human".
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

- **Job.** In `cairn-delivery`: `Carriers::MAILBOX` accepted (R7-C9 O-9 amended, ruling proposal P11). In `cairn-mailbox` and the host harness: the delivery coordinator that takes outbox events and node outputs, chooses carriers (§6.2 defaults), puts, reports `carried` only after STORED, keeps refused frames in a RAM queue and retries with the outbox's backoff, and, if S1-U0 (b) found it necessary, the read-only call for a sealed entry's stored frames. The node's own statement uses the smaller of its carriers' limits (§6.2).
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

S1-U0 first (it gates the draft's round 2). S1-U1 next (it does not need round 2: it uses only the cell and the core queue operations, which the review may adjust in place). Then S1-U2 and S1-U5 in parallel (core and relay are independent). S1-U3 after S1-U2. S1-U4 any time after S1-U1, in parallel with S1-U3. S1-U6 after S1-U2 and S1-U5. S1-U7 after S1-U3 and S1-U6. S1-U8 grows a cell with each unit and is completed last. S1-U10 and S1-U11 any time after S1-U0. S1-U9 when the owner answers O1. S1-U12 last. At most six agents at once, as Stage 0.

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

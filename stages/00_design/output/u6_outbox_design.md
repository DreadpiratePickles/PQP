# U6: the persistent outbox (`cairn-delivery`), design and oracle note

**Unit.** U6 of `docs/superpowers/plans/2026-11-25-p-eq-qp.md`, finding F6 of the outside assessment (`research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`, row F6 and "Internet delivery flow" step 4). Written 2026-11-26 by the design and oracle session, which does not implement. Branch `pqp/u6-design`. The oracle is `conformance/tests/c9.rs` with `conformance/tests/c9/units.rs`; the loop files are `stages/02_build/loop/c9/`.

**State.** Round 2. The oracle review (`stages/03_verify/output/c9_oracle_review.md`, ACCEPT WITH CHANGES, C9O-1 to C9O-9) and the controller's rulings on it are applied; section 13 lists what changed for each finding. Ruling R7-C9 (the last section) is proposed, not yet recorded. The crate does not exist, so the oracle does not compile yet (section 10). The `cairn-delivery` path dependency in `conformance/Cargo.toml` is authorised by the controller; the builder adds it.

"Line N" is line N of `docs/spec/cairn-wire-v0.3.md`, as in `revision7_rulings.md`.

## 1. What the outbox is, in the rules that already exist

The frozen specification asks for a queue and does not say where it lives: "If entering the next block would break the send cap of §7.6, queue the message and show 'waiting for peer' (M-10)" (line 566); "A capped sender queues outgoing messages" (line 603); M-10 "at the send cap queue the message" (line 1035). Ruling R7-37 (`revision7_rulings.md`, R7-37) gave the queue a home:

- (i) no session state holds a user message; a capped send changes nothing and returns "capped, not taken";
- (ii) a message is taken only by a send whose store commit succeeded (line 569); every other result leaves it with its **holder**, and a message has exactly one holder;
- (iii) the holder keeps each refused message, shows it "waiting for peer", offers its messages again in order, one pass at a time, whenever the session is not capped, and removes a message only when a send of it returns taken;
- (iv) the holder re-reads the capped level after every load and every result;
- (v) a holder whose messages do not survive a power loss must not show them as waiting; when a session halts, is found lost, is deleted or is replaced, every message held for it is shown as not sent;
- (vi) in Phase 1 neither `Session` nor `Node` is a holder: `Node::send` returns the refusal to the application (`crates/cairn-core/src/node.rs:20-23`, `node/carrier.rs:243-254`).

`cairn-delivery` is that holder, with storage that survives a power loss (R7-37 (v), first branch). It sits above `Node` and changes nothing in the core's session state, records or frames. Its rules against the core are stated in section 3.

## 2. The entry

One outbox entry is one user message.

| Field | Stored | Meaning |
|---|---|---|
| `id` | yes (the row key) | `MessageId`, 16 bytes drawn from the node's checked entropy source at accept (`Node::holder_id`, section 9.2). Stable for the life of the entry; the application's handle. Never sent on air (section 5) |
| `seq` | yes | u64. One more than the largest `seq` of any readable entry at accept (0 when there is none). Orders the entries of one peer (R7-37 (iii) "in order") |
| `peer` | yes | The peer's fingerprint (32 bytes) |
| `th` | yes | The **session generation**: the pairing transcript hash of the session the message was accepted for, read with `Node::session_th(peer)` (`node.rs:296-306`: "new at every pairing run, so an application can tell a new session with the same peer from the one it started with"). An entry is never offered or released to another session |
| `carriers` | yes | `Carriers`, a bit set of the carriers that may carry the entry. Only `MESH` (the node's §12 profile carrier, line 986) exists; any other bit is refused at accept (O-9) |
| `state` | yes | `Queued`, `Sealed`, `NotSent(reason)` with the body kept, or `NotSent(reason)` after a seal (no body); see the state machine |
| `not_sent_at` | yes | The `now_ms` of the pump that made the entry not sent; the start of its retention (T13). 0 otherwise |
| body or frames | yes (the entry's cold record) | `Queued` and `NotSent` before a seal: the body. `Sealed` and `NotSent` after a seal: the frames the core released for it, in order; the body is gone |
| `attempts` | RAM only | Retryable refusals since the outbox was opened |
| `next_retry` | RAM only | The earliest `now_ms` of the next offer after a retryable refusal |
| `waiting` | RAM only | The last pump found the session capped, at LIMIT, Pending or unavailable |
| `released` | RAM only | This open has handed the `Sealed` entry's frames to the platform |

**Why attempts and next retry are not stored.** They are rate state. The monotonic clock restarts at boot (§7.6 uses it "for rate only, never for a security decision", line 606), so a stored `next_retry` has no meaning after a boot; and writing them on every refusal would cost one flash commit per refusal for no safety gain. The precedent is the reply limiter, whose state "lives in RAM only; it is not part of any store record and restarts at 60 seconds when the node boots" (line 606, decision v0.3 r4). After a boot every `Queued` entry is due at once. `not_sent_at` is stored because it bounds how long a body stays on flash (section 7), and there erasure wins over the clock (T13).

### The session an entry belongs to (C9O-2)

At every decision the outbox classifies the entry's session from the node's table, never from `session_th` alone:

| Class | Test | Meaning |
|---|---|---|
| **Gone** | `Node::sessions()` lists no row for `peer` | Deleted (`Node::delete_session`, §8) |
| **Replaced** | `Node::session_th(peer)` is `Some(t)` with `t != th` | A new pairing with the peer is the send row |
| **Unavailable** | a row is listed and `session_th(peer)` is `None` | Out of service or lost at this boot (a read error, R7-22, R7-20), or not loaded. **Unavailable is not gone**: it may be served at the next boot |
| **Available** | `session_th(peer) == Some(th)` | The entry's own session is served |

Only Gone and Replaced make an entry not sent. Unavailable makes it wait and decides nothing.

### State machine

States: (none), `Queued`, `Sealed`, `NotSent(r)` with body, `NotSent(r)` after seal, `Unreadable`, (erased). "Commit" is one store call on the outbox region (section 6); every transition marked so writes nothing to RAM before its commit returns `Ok`.

| # | From | Event | Guard | Action | To |
|---|---|---|---|---|---|
| T1 | (none) | `accept(peer, body, carriers)` | outbox not poisoned; `node.rng_ok()`; `carriers` is exactly `MESH`; body not empty and `len <= max_body`; the session is Available (`session_th(peer)` is `Some`); fewer than `capacity` entries in all and fewer than `per_peer` for the peer | Draw `id` (`Node::holder_id`); **commit** the entry (create, `Node::holder_create`); return `Ok(id)` | `Queued` |
| T1r | (none) | `accept` | any guard fails | Refuse with the guard's error; nothing is written or drawn | (none) |
| T2 | `Queued` (head of its peer) | `pump` | session Available, not Halted, served, not Pending, not capped, not at LIMIT; `next_retry` passed | `node.send(peer, body)` returns `Ok(outputs)`; **commit** `Sealed` with the outputs' frames for the peer (the body is erased by this commit, section 7); then emit the frames | `Sealed` |
| T2f | `Queued` | T2's seal commit fails | | Drop the **message** frames (DATA, DATA_RK: never emitted); hand the outputs' other frames (RESYNC) to the platform as `Event::Node`; report the error. Not poisoned: count an attempt as T4. Poisoned: the next open decides | `Queued` |
| T3 | `Queued` | `pump` | session Unavailable, Pending, capped or at LIMIT; or `node.send` returns `Capped` or `Pending` | Show `Waiting` once per episode; no write; `attempts` unchanged | `Queued` |
| T4 | `Queued` | `pump` | `node.send` returns a retryable refusal (any error not named in T3 or T5) | `attempts += 1`; `next_retry = now + min(retry_base_ms * 2^(attempts-1), retry_max_ms)`; no write | `Queued` |
| T5 | `Queued` | `pump` | session Gone, or `send` returns `UnknownPeer` (r = `NoSession`); Replaced (`Replaced`); the send row is Halted or `send` returns `HaltedBy` (`Halted`); `send` returns `EpochLimit` (`EpochLimit`); `send` returns `BodyTooLong` or `BodyEmpty` (`TooLong`, a profile changed between boots) | **Commit** `NotSent(r)` with `not_sent_at = now` (hot record only; the body stays); show `NotSent` | `NotSent(r)` with body |
| T6 | `Sealed` | `open` | session Available | Return its frames, byte-identical and in order, among the recovered events; no write | `Sealed` |
| T6p | `Sealed`, not yet released by this open | `pump` | session Available | Emit its frames (the session became Available after `open`) | `Sealed` |
| T6u | `Sealed` | `open`, `pump` | session Unavailable | Nothing: no frame, no write, nothing shown. Retried at every later open | `Sealed` |
| T7 | `Sealed` | `pump` | session Gone (`NoSession`) or Replaced (`Replaced`) | **Commit** `NotSent(r)` after seal, `not_sent_at = now` (hot record only; the frames stay as its cold record); show `NotSent`, never `Erased` | `NotSent(r)` after seal |
| T8 | `Sealed` | `carried(id)` | | **Commit** the erase (`Node::holder_delete`) | (erased) |
| T9 | `Queued`, `NotSent`, `Unreadable` | `cancel(id)` | | **Commit** the erase | (erased) |
| T10 | any listed row | `open` | its records do not load (lost or unavailable at this boot), or its plaintext is not version `0x01` of section 6 | Nothing written or destroyed by the outbox (R7-20); listed `NotSent(Unreadable)`; never offered, never expires; the next open reads it again | `Unreadable` |
| T11 | `Sealed` | `cancel(id)` | | Refuse `WrongState`, nothing written: its frames are out; use `carried` | `Sealed` |
| T12 | `Queued`, `NotSent`, `Unreadable` | `carried(id)` | | Refuse `WrongState`, nothing written | unchanged |
| T13 | `NotSent` (either kind) | `pump` | `now - not_sent_at >= not_sent_retention_ms`, or `now < not_sent_at` (the clock went back) | **Commit** the erase; show `Expired` | (erased) |

"Head of its peer" is the readable `Queued` entry of that peer with the lowest `seq`. A pump offers at most one entry per peer (R7-37 (iii) "one pass at a time"), every peer with a `Queued` entry in the same pump, the peers in `seq` order of their heads. An entry is offered only when every `Queued` entry of its peer with a lower `seq` has left `Queued`. `Sealed` and `NotSent` entries do not block their peer. An `Unreadable` entry has no readable peer and blocks no one. Within one pump the order is T7 and T6p, then T13, then the heads.

The session row the outbox reads for a peer is the one `Node::send` uses: the served row that is not Pending when the table lists the peer twice, otherwise the first (`node/rows.rs:311-321`). Its status and levels come from `Node::sessions()` (`SessionRow::capped`, `SessionRow::limit`, `view` `None` for a row out of service).

`next_retry` "passed" uses the node's timer rule: a timer that went back counts as passed, so it restarts the interval and never blocks longer than the bound (`node/carrier.rs:16-21`). The retry bound (unit `c9-retry-timing-obeys-its-bound`): after a retryable refusal at `t` with `attempts = a`, the entry is not offered at any pump with `t <= now < t + d`, and is offered at the first pump with `now >= t + d`, where `d = min(retry_base_ms * 2^(a-1), retry_max_ms)`; a pump with `now < t` offers it. Defaults: `retry_base_ms` 1,000, `retry_max_ms` 3,600,000 (one hour, the ceiling of the §7.6 reply limiter, line 606). Waiting (T3) never counts an attempt: R7-37 (iii) makes the cap a level to wait on, not a failure to back off from.

## 3. Commit before asking the core, and commit before release

The core's rule today: "commit before transmit, so a power loss can skip a counter but never reuse one" (line 569, §7.3 step 4) and "commit before deliver" (line 579, §7.4 step 7). `Node` states it as "Every frame and every body the node outputs was committed by the call that produced it" (`node.rs:5-8`). Nothing in it makes the *message* durable: before U6 a body exists only in the application's RAM until the core's commit seals it (R7-37 (vi)).

The outbox adds two rules, one on each side of the core's commit:

- **O1, commit before asking the core.** A body is offered to `Node::send` only from an entry whose create commit returned `Ok`, and the application is told `Ok(id)` only after that commit. This is the assessment's "Sender commits the message to its outbox before requesting cryptographic output" (assessment, delivery flow step 4) and F6's "Persist a bounded outbox entry before attempting a send ... Acknowledge only after the required persistent commit".
- **O2, commit before release, for bodies.** A message frame (DATA or DATA_RK, line 494 and 495) the core released for an entry is handed to the platform only after the commit that records the entry as `Sealed` with those frames returned `Ok`. If that commit fails, the message frames are dropped. The send's other frames, RESYNCs (a boot RESYNC still held for the session that `Node::send` releases first, `node/carrier.rs` `release`, or a rule (b), (c) or (g) RESYNC), carry no body and were committed by the core: they are handed to the platform even when the seal fails (T2f, C9O-5), so a held boot RESYNC is never dropped.

For one message the order is therefore: outbox commit (`Queued`), core commit (entry used, line 569), outbox commit (`Sealed`, body erased), carrier. O2 is the core's commit-before-transmit applied one layer up, and it is what makes section 5 work: a `Queued` entry found at boot has never had a message frame on air.

## 4. Bounds, backpressure and the region's size

- **Capacity.** `OutboxConfig::capacity` entries in all, 1 to 64, and `per_peer` per peer, 1 to `capacity`. 64 is the store's row limit (`MAX_SESSIONS`, the contact limit of line 62), which the outbox region inherits (section 6). Defaults: 32 and 8. `NotSent`, `Unreadable` and `Sealed` entries count: they hold flash until `cancel`, `carried` or expiry.
- **A full outbox refuses, explicitly.** `accept` returns `Full` or `PeerFull`, draws nothing, writes nothing, and changes no accepted entry. The application keeps the message; it was never the outbox's. Nothing already accepted is evicted (fail closed: backpressure, never loss).
- **Body.** `max_body = profile.max_frame - 21 - 33`: the frame overhead of "Frame: message" (line 484) and the DATA_RK plaintext fixed part (line 516), because any send may have to carry a proposal (R7-11; `session/send.rs` `send_check`). Checked at accept, so a body the core would refuse is never accepted.
- **Work per call.** A pump makes at most one `Node::send` per peer and at most one commit per entry. `open` returns at most one copy of each `Sealed` entry's frames.
- **A refused seal (T2f, C9O-5).** A seal refused with nothing written (`NoErasedLocation` at step 1, which does not poison the store: `poison_from` in `cairn-store/src/commit.rs`, "the caller may make room and call again") counts an attempt and backs off on T4's schedule. *What the core allows:* `Node::send` has no dry run and gives no entry back; every `Ok` has committed one entry (line 569). So one spent entry per allowed offer is the floor, and the backoff is the only lever: no `Node::send`, hence no entry, between offers. Under the one-hour ceiling that is at most 24 entries a day, under one block of 32 (line 53). The held boot RESYNC goes out (O2 above).
- **The region's size.** One entry holds one live key slot, two hot record slots and two cold record slots (section 6). A commit programs the new key slot before it destroys the old one, and the ring keeps one sector's worth of erased locations in reserve for reclaim (`crates/cairn-store/README.md`, "The medium"). The platform must size the region for `capacity + 1` live key slots, one transient slot and the reclaim reserve, and set `capacity` to fit. A smaller region is the store's documented case: it refuses with `NoErasedLocation` and nothing is lost, but a full one can refuse a seal, a `cancel` and the next boot commit alike, so it cannot make room by itself (shown on the prototype: a region of 3 sectors of 2 locations with four entries). The outbox cannot read the geometry through `Medium`. Sizing is a Phase 3 measurement, like §8's (line 617); open point O-13.

## 5. No body delivered twice

**What the core gives.** The core identifies a *frame*, not a *message*. M2 (line 613): the receiver "delivers at most one body for (s, d, c, n)". A replayed message frame "finds no tag because its entry has been erased" (line 581, §7.4 step 3), so a byte-identical copy of a message frame is delivered at most once, whatever the carrier duplicates. But a second `send` of the same body takes "the next unused entry" (line 567): it is a new frame at a new counter n, and the receiver delivers it as a second message. The core has no message identifier and cannot tell two sends of one body from two messages. So:

**What identifies a resend as the same message: the sealed frame itself.** The outbox never asks the core twice for the same entry once a seal of it may have reached the carrier. After a power loss it re-releases the stored frames byte-identically, and the receiver's core accepts at most one copy of every re-released message frame (line 581, M2). No message identifier goes on air, no envelope is added to the body, and the receiver changes nothing. The claim is: **no body is delivered twice, and no entry is used twice.**

**RESYNC frames among the stored frames (C9O-6).** An entry's frames can include RESYNC frames: a boot RESYNC that `Node::send` released first, or a rule (b), (c) or (g) RESYNC sealed by the send. A re-released RESYNC is not always rejected: a second receipt can open as the kept entry ("a retransmission of the kept entry opens again and changes nothing except through rule (f)", §7.6), or, under R7-C7, be accepted fresh once if the receiver took the data of its block but not the RESYNC (only r and k change). Either is harmless: a RESYNC carries no body (M2, line 613), moves no position back (§7.6; R7-C7 item 1), and is never flagged, because an entry is offered only while the session is not capped (a capped session's RESYNCs go out through `Node::tick`). It is the byte-identical retransmission line 600 already allows.

Every write boundary, with the region's store steps of section 6:

| Power lost | Found at the next open | What happens | Copies on air | Delivered |
|---|---|---|---|---|
| During the create commit (T1) | Either no row (the global commit that lists it did not finish; boot step 3, line 680, destroys the unlisted record) or `Queued` (it finished; `accept` may still have returned an error, M1-F13) | Absent: the application holds an error and the message. `Queued`: offered once | 0 or 1 | 0 or 1 |
| After T1, before `Node::send` | `Queued` | Offered | 1 | 1 |
| Inside `Node::send` (the node's own commit) | `Queued`; the node's state is old or new (one loadable generation, §8) | Offered again; at most a skipped counter (line 589) | 1 | 1 |
| After the core's commit, inside the seal commit | `Queued` (the seal's hot record not durable) or `Sealed` (durable even though the call failed, e.g. power lost in step 4, line 672) | `Queued`: offered again under a new counter; the first message frames were never emitted (O2). `Sealed`: frames emitted for the first time by `open` | 1 | 1 |
| After the seal commit, before or after the carrier took the frames | `Sealed` | `open` re-releases the frames byte-identically | 1 or 2 copies of one frame | 1 (line 581) |
| Inside the erase of `carried` | `Sealed` (the global commit without it did not finish) or erased | `Sealed`: re-released, the message frame rejected by the receiver as a replay | 1 or 2 copies of one frame | 1 |
| Inside `cancel`, the T5 or T7 commit, the T13 erase, or the first open's format and marker | The state before or after the commit; an erased row's key slots are destroyed at the latest by the next boot's step 3 (line 680) | Nothing is offered that was not `Queued` | 0 | 0 |

In no row is a body handed to the core twice with a message frame of the first hand-over possibly on air. The guarantee needs O2 and the fact that a message frame is delivered at most once; it does not need the receiver to keep anything.

**What this does not give.** Delivery: LoRa loses frames, and without an end-to-end receipt the sender never knows whether its one message arrived. Retransmitting a sealed frame on a timer would be safe against duplicates (line 581) but costs airtime without a receipt to stop it, so the outbox does not do it (O-4). A re-released frame can also arrive too late to be recognised: its entry may have left the receiver's skipped keys (64, line 586), or the receiver may have moved past its block. That is a lost message, never a duplicate. Whether a re-released frame is still recognised after the sender's boot RESYNC depends on order (O-3). **Physical rollback (C9O-9):** a writer of the outbox region can make one message be delivered twice. One earlier key slot and one record frame of an entry, written back, roll it from `Sealed` or erased back to `Queued` (as U7-S2 for a session); it is offered to the core again, which seals a new frame at a new counter that the receiver delivers as a second message. No counter or key is reused. This is the physical attacker of `docs/pq-claims.md` P7 and P8, not a power loss, so it is outside the claim above, and rollback detection is not provided (section 12).

## 6. Where it lives on flash

**Not in the node's store.** The node's records are fixed by the frozen §8: "record_id: u16: 0 global, 2s+1 hot record of session s, 2s+2 cold record of session s" (line 634), with version byte 0x01 (line 633), and boot step 3 destroys "the key slots and record slots of any record_id that the global record does not list" (line 680). A new record kind there is a change to §8, and its record would be destroyed by every conforming boot. It would also put a message into session state, which R7-37 (i) forbids. So the outbox does not go into the node's store, and no new record format is added to it.

**A separate region the frozen specification does not govern.** The outbox has its own flash region: its own `cairn_store::Medium`, separate from the node's. §8 governs the session state store: "All session state ... is therefore stored only encrypted under wrapping keys" (line 619), "One global record ... the session table ... and node-wide settings" (line 623). It says nothing about other flash. The outbox region is not session state, so §8 does not govern it, and the frozen specification needs no change. **This is not a blocker for the owner.** It is still a design choice he may want to see, because it sets a platform requirement (two flash regions, two key rings), and Phase 3 sizes it.

**The region uses the reviewed store unchanged.** Inside its region, the outbox is a second `cairn_store::Store` instance. The record frame, key ratchet, commit procedure, boot rule and erasure rules are §8's, executed by the code the U7 review and its fix review passed (`crates/cairn-store/README.md`), with no change to `cairn-store`. Only the meaning of the rows and the plaintext inside the records are the outbox's. §8 fixes the record frame, "AES-256-GCM-SIV of the serialized state" (line 636), not the serialization (README, "Plaintext encodings": "§8 fixes the record frame and not the bytes inside it"). The outbox's encoding is new bytes inside an unchanged frame, in a region outside §8. The mapping:

| Store concept | In the outbox region |
|---|---|
| Global record (id 0), plain settings | Region marker `b"cairn-outbox"` followed by the outbox format version `0x01`. Secret settings are always empty |
| Session row s: fingerprint, status | Entry row s: `id` followed by 16 zero bytes; status always `Paired` (not read) |
| Hot record (id 2s+1) | The entry record: `version 0x01 \| seq u64 \| peer 32 \| th 32 \| carriers u8 \| state u8 \| reason u8 \| not_sent_at u64`, 84 bytes, big-endian. `state`: 0 `Queued`, 1 `Sealed`, 2 `NotSent` with body, 3 `NotSent` after seal. `reason`: 0 unless not sent; 1 `NoSession`, 2 `Replaced`, 3 `Halted`, 4 `EpochLimit`, 5 `TooLong`. Any other value: the row is `Unreadable` (T10) |
| Cold record (id 2s+2) | States 0 and 2: the body. States 1 and 3: `count u8 (1 or more)` then, per frame, `len u16 \| frame` |
| `create_session` | T1. One create per accept: key slot, cold, hot, global commit (line 685) |
| `commit_session(s, hot, Some(cold), None)` | T2 (seal: new cold record, so the body's cold key goes with the old hot key) |
| `commit_session(s, hot, None, None)` | T5 and T7 (not sent: the cold record stays) |
| `delete_session` | T8, T9, T13 (line 688) |
| A row whose records do not load at boot | T10 |
| `poisoned()` | The outbox is poisoned with it: every later call refuses, nothing is emitted, and the platform reboots (README "Failures while running") |

The calls that draw (`boot_keeping`, `format_keeping`, `commit_table`, `create_session`, `delete_session`) go through the node's holder methods (section 9.2); `commit_session` without a reseed draws nothing, and the outbox calls it on its own store.

**Opening a region.** `open` refuses `Rng`, with the medium untouched, while `node.rng_ok()` is false. Otherwise it boots the region's store through `Node::holder_boot`. A region that boots as `StoreError::Lost` is offered to `Node::holder_format`, which formats only a blank medium or an interrupted first format and refuses anything that holds a record (`format_keeping`, R7-21). A region whose global record holds no row, no secret settings and empty settings is a first open that a power loss interrupted; the marker is committed (`Node::holder_commit_table`). A region with any other settings, any secret settings, or rows without the marker is refused, `NotAnOutbox`. Nothing of it is destroyed, but the store's boot commits will have run (they are the boot rule, line 679, and leave every record loadable). Marker version other than `0x01`: `NotAnOutbox` too, as U7-S1 makes another version unavailable rather than lost.

**Domain separation.** The two regions use the same AAD label (line 641) and overlapping record ids. Each region's keys are its own (`wk_0` drawn at create, line 659), so a record moved from one region to the other opens under no key. Moving records is a writer of the medium, the physical attacker of `docs/pq-claims.md` P7 and P8. A node region given to `Outbox::open` is refused by the marker check, and an outbox region given to `Node::boot` loads every row as Lost: no row's hot plaintext parses as session state (S-02, line 1069), and nothing is destroyed (R7-20).

## 7. Erasure (R10), retention, and what a seized device shows

Flash "marks deleted data as erased without destroying it" (line 619, review F1), so a body must never be stored where a dump after its erasure recovers it.

- **At rest.** A body is stored only in an entry's cold record, sealed under the cold key, which lives only inside that entry's hot records (README "Plaintext encodings"), which are sealed under wrapping keys that are destroyed when superseded (line 672) or deleted (line 688). No plaintext body is ever programmed.
- **Sent.** T2 writes a new cold record with the frames under a new cold key, and the same commit destroys the wrapping key of the hot record that named the body's cold key (step 4, line 672). From then on no key on the region opens the body. The frames are ciphertext already sent on air.
- **Cancelled, carried or expired.** `delete_session` commits the global record without the row, then destroys every key slot of the entry's hot record (line 688). Its records are left as ciphertext under destroyed keys, and boot step 3 removes them (line 680). After a power loss inside the erase, once the global commit is durable, the entry's key slot stays on flash until the next boot finishes step 3 (the store's backstop).
- **Retention of not-sent entries (C9O-4).** A `NotSent` entry is erased, and shown `Expired`, once `not_sent_retention_ms` of the node's clock have passed since it became not sent (T13). Default `NOT_SENT_RETENTION_MS` = 72 hours (259,200,000 ms). *Reason:* long enough for a user away from the device over a weekend to see "not sent" and copy the text elsewhere; short enough that an undeliverable body does not sit on a device that may be seized for weeks. The platform may set any value; 0 erases at the first pump. `not_sent_at` is stored, so a reboot does not restart the time. **Erasure wins:** a clock below `not_sent_at` (it went back, or restarted at a boot) counts as expired. On a platform whose clock restarts at every boot, every not-sent body is therefore erased at the first pump after a boot; a platform that wants the full retention across boots supplies a clock that does not go back. An `Unreadable` row never expires: its time cannot be read, and nothing is destroyed on a failed read (R7-20).
- **What a holder of the device can read.** The store's encryption gives erasure, not secrecy against whoever holds the device: the wrapping keys live in key slots on the same flash (P7, P8). The bodies of `Queued` entries (which can wait for days while a session is capped, with no bound) and of `NotSent` entries (until they expire or are cancelled) are therefore readable from a flash dump, and after a power loss inside an erase for one more boot. Before U6 such a body lived only in the application's RAM (R7-37 (vi)); R7-37 named this exact cost against its option 3 ("user plaintext is written to flash"). This is stated as a limitation in section 12 and is the owner's to accept.
- **Heap.** Every copy the outbox makes of a body lives in a type that zeroizes on drop: `Body`, and the buffers given to the store (which copies into its own zeroizing `SecretBuf`). `Body` is neither `Clone` nor `Debug`. `load_session` returns plaintext `Vec`s, which the outbox wraps at once. The frames are not secret. **Heap scan (C9O-8):** new tests in `conformance/tests/m2_heap_scan.rs`, as M4bR-1 and M7R-4 added theirs (`decisions.md`, lines 772 and 802), with no new `unsafe`, no new file with an allocator, and no change to the `CLAUDE.md` exception; a `#[path]` module of that test target may hold the bodies. The builder adds: `outbox_body_not_left_in_freed_heap`, a 16-byte marker body taken through `accept`, `body()`, a seal by `pump`, a second marker through `accept`, a session deletion (T5), `body()`, expiry (T13) and `cancel`, and a reboot and `open` of the region, asserting after each step that no freed heap block holds either marker. The scan uses that file's allocator and its existing assertion helpers.

R10 (line 1086) is stated for "deleted key material". The outbox applies it to bodies, because a sent body left recoverable on flash would undo the forward secrecy of M1 (line 611) for that message.

## 8. Open points and the fail-closed choice for each

| # | Point | Choice | Why it fails closed |
|---|---|---|---|
| O-1 | Where the queue lives (line 566, 603) | A separate region with the store unchanged (section 6) | No change to the frozen §8; no message in session state (R7-37 (i)); erasure and power-loss behaviour from reviewed code |
| O-2 | Randomness: the store needs a `CheckedEntropy` to create, boot and delete, and `scripts/check_entropy_sites.py` allows `CheckedEntropy::new` only once, in `node.rs` (threat T7) | `Node` gives the holder narrow store calls that draw from its checked source (section 9.2); no reference to the source leaves `node.rs` (C9O-3). Each refuses while `rng_ok()` is false | A record is created only when the RNG test has passed (line 665). A caller can neither replace nor swap the node's source, nor make `rng_ok()` lie. Messages wait, they are not lost |
| O-3 | Order of recovered frames against the node's boot RESYNC (rule (a), line 602: "after every boot, once per live sending chain, at the leased block, before any other frame") | **Owner item.** The platform hands `open`'s recovered frames to the carrier before the node's boot outputs. This departs from line 602's words (C9O-7) | The literal order cannot be followed per chain with the current core: the node holds the boot RESYNC of every session after the first (`Node::held`, Q-3 in `node.rs`) and releases it through `Node::tick` or before that session's first message, and no `Node` call tells a holder whether one is still held. It can also strand a recovered message whose block needed its own stored RESYNC: the boot RESYNC moves the receiver past it (line 605). Both orders are safe: unit `c9-boot-resync-first-order-delivers-at-most-once` runs the literal order over section 5's rows (at most once; exactly once in all its rows on a lossless channel) |
| O-4 | Retransmitting a sealed frame while running | Not done: frames are emitted once by the seal and once per open until `carried` | No duplicate either way (line 581); without a receipt a timer only spends airtime and duty cycle |
| O-5 | End-to-end receipts and delivery status | Out of scope (section 11) | Nothing claims "delivered"; the display shows waiting, handed to the carrier, not sent, or expired |
| O-6 | A session replaced, deleted or halted | `NotSent`, never offered or released to another `th`, erased at the retention bound or by `cancel`. A queued body is kept until then; a sealed entry keeps only its frames | R7-37 (v); a message is never moved to a new pairing without the user; the time a body stays on flash is bounded (section 7) |
| O-7 | A row of the region that does not load | `Unreadable`: kept, shown not sent, removed only by `cancel`; tested (`c9-unreadable-entry-is-kept-and-loads-later`) | R7-20: nothing destroyed on a failed read; the next open tries again |
| O-8 | `accept` fails after the region may have changed (poisoned store: the create's global commit may already be durable, README M1-F13) | Return `Unknown { id }`; the outbox is poisoned until reboot; after the next `open`, `entries()` is the truth | The message is neither silently lost nor silently sent twice: the application sees the id and can cancel it |
| O-9 | Carrier eligibility before a second carrier exists | One defined bit, `MESH`; any other bit refused at accept; stored for Stage 1 | No entry can claim a carrier that no code checks |
| O-10 | A `cancel` interrupted by power | The entry may be found again at the next open; `cancel` returned an error, and the application cancels again; tested at every mutation | Same contract as the store (README "Failures while running") |
| O-11 | Seal commit refused with nothing written (not poisoned) | T2f: message frames dropped, RESYNC frames released, an attempt counted under T4's backoff | The dropped message frames never reach the platform, so the next seal is the first copy on air; the core spends one entry per allowed offer and none between (section 4) |
| O-12 | The outbox's own heap scan | New tests in `conformance/tests/m2_heap_scan.rs` (section 7), written by the builder | No new `unsafe` and no new exception (C9O-8) |
| O-13 | A region too small for `capacity` | The platform sizes it (section 4); the outbox cannot read the geometry | The store refuses with nothing lost; progress needs a larger region (Phase 3) |
| O-14 | A `Unavailable` session at a boot | Wait: `Queued` entries `Waiting`, `Sealed` entries kept and released at a later open (C9O-2) | Unavailable is not gone: nothing is erased or shown not sent on a read error |

## 9. API

### 9.1 The crate `cairn-delivery`

`#![no_std]` with `alloc`, `#![forbid(unsafe_code)]`, builds for `riscv32imac-unknown-none-elf` (R11). Dependencies, one README line each: `cairn-core` (path: `Node`, `Output`, `SessionRow`, `CoreError`, `Profile`, `Fingerprint`), `cairn-store` (path: `Store`, `Medium`, `StoreError`, `SessionStatus`, `MAX_SESSIONS`), `cairn-primitives` (path: the `Entropy` trait, for the `E: Entropy` bound of `Node<NM, E>`; the crate never names `CheckedEntropy`, unit `c9-the-node-lends-no-entropy-source`), `zeroize` `=1.9.2` with `alloc` (already in the lock file; the same version the store uses). No new crate enters the dependency tree. `cairn-store/test-util` only in `[dev-dependencies]` (M1-F12). The frame type codes it needs (DATA 0x01, DATA_RK 0x02, line 494 and 495) are copied from the specification with their source, per the repository rule.

```rust
pub const MAX_ENTRIES: usize = cairn_store::MAX_SESSIONS; // 64
/// Default retention of a not-sent entry: 72 hours of the node's clock (section 7).
pub const NOT_SENT_RETENTION_MS: u64 = 72 * 3_600_000;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MessageId(pub [u8; 16]);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Carriers(u8);
impl Carriers {
    /// The node's §12 profile carrier.
    pub const MESH: Carriers = Carriers(0x01);
    pub const fn bits(self) -> u8;
    /// Any bits; `accept` refuses unknown ones.
    pub const fn from_bits(bits: u8) -> Carriers;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutboxConfig {
    pub capacity: usize,            // 1..=MAX_ENTRIES
    pub per_peer: usize,            // 1..=capacity
    pub max_body: usize,            // >= 1
    pub retry_base_ms: u64,         // >= 1
    pub retry_max_ms: u64,          // >= retry_base_ms
    pub not_sent_retention_ms: u64, // any; 0 erases at the first pump
}
impl OutboxConfig {
    /// capacity 32, per_peer 8, max_body = profile.max_frame - 21 - 33,
    /// retry_base_ms 1_000, retry_max_ms 3_600_000,
    /// not_sent_retention_ms NOT_SENT_RETENTION_MS.
    pub fn new(profile: cairn_core::Profile) -> Self;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotSentReason { NoSession, Replaced, Halted, EpochLimit, TooLong, Unreadable }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryState { Queued, Sealed, NotSent(NotSentReason) }
// An Unreadable row is EntryState::NotSent(NotSentReason::Unreadable).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntryView {
    pub id: MessageId,
    pub seq: u64,                    // 0 for an Unreadable row
    pub peer: Option<Fingerprint>,   // None for an Unreadable row
    pub th: Option<[u8; 32]>,        // None for an Unreadable row
    pub carriers: Carriers,
    pub state: EntryState,
    pub body_kept: bool,             // Queued, and NotSent before a seal
    pub not_sent_at_ms: Option<u64>, // Some for NotSent (not Unreadable)
    pub waiting: bool,               // RAM
    pub attempts: u32,               // RAM, 0 after open
    pub next_retry_ms: Option<u64>,  // RAM
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// A frame of entry `id`: hand to the carrier in order. Call `carried(id)` once every
    /// frame of `id` has been taken.
    Carrier { id: MessageId, peer: Fingerprint, frame: Vec<u8> },
    /// Another output of `Node::send`, unchanged: a status, or a RESYNC frame of a send
    /// whose seal failed (T2f), which the platform hands to the carrier.
    Node(cairn_core::node::Output),
    Waiting { id: MessageId },
    NotSent { id: MessageId, reason: NotSentReason },
    /// T13: erased at the retention bound; shown "expired, not sent".
    Expired { id: MessageId },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pumped {
    pub events: Vec<Event>,
    /// An error during the pump; events before it stand.
    pub error: Option<DeliveryError>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeliveryError {
    Config,            // OutboxConfig out of range; nothing read or written
    Full,              // capacity reached; nothing written
    PeerFull,          // per_peer reached; nothing written
    BodyEmpty,
    BodyTooLong,
    Carrier,           // not exactly MESH
    NoSession,         // the session is not Available
    Rng,               // node.rng_ok() is false, or a draw was refused
    NotFound,
    WrongState,
    NotAnOutbox,       // section 6, "Opening a region"
    /// The call failed after the region may have changed; the next open decides.
    Unknown { id: MessageId },
    /// The region's store refused; nothing was written.
    Store(StoreError),
    /// An earlier call poisoned the region; reboot.
    Poisoned(StoreError),
}

/// Zeroized on drop; neither Clone nor Debug.
pub struct Body(/* zeroizing Vec<u8> */);
impl Body { pub fn expose(&self) -> &[u8]; }

/// `open` refused: the error and the medium, as `KeptMedium` does for the store.
pub struct Refused<M> { pub error: DeliveryError, pub medium: M }

pub struct Outbox<M: Medium> { /* the region's Store<M>, config, RAM rows */ }

impl<M: Medium> Outbox<M> {
    /// Refuse Rng if !node.rng_ok() (medium untouched); boot or format the region
    /// (section 6); load every row (T10); return the frames of every Sealed entry whose
    /// session is Available (T6), in seq order. Writes only the store's own boot commits,
    /// a format, and the marker.
    pub fn open<NM: Medium, E: Entropy>(medium: M, node: &mut Node<NM, E>, config: OutboxConfig)
        -> Result<(Self, Vec<Event>), Refused<M>>;
    /// T1 / T1r.
    pub fn accept<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, peer: &Fingerprint,
        body: &[u8], carriers: Carriers) -> Result<MessageId, DeliveryError>;
    /// T2 to T7 and T13, at most one offer per peer.
    pub fn pump<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, now_ms: u64) -> Pumped;
    /// T8 / T12.
    pub fn carried<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, id: &MessageId)
        -> Result<(), DeliveryError>;
    /// T9 / T11.
    pub fn cancel<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, id: &MessageId)
        -> Result<(), DeliveryError>;
    /// Every row, in seq order (Unreadable rows first).
    pub fn entries(&self) -> Vec<EntryView>;
    /// The body of an entry with body_kept (WrongState for Sealed and NotSent after a seal;
    /// the store's error for an Unreadable row).
    pub fn body(&self, id: &MessageId) -> Result<Body, DeliveryError>;
    pub fn poisoned(&self) -> Option<StoreError>;
    pub fn medium(&self) -> &M;
    pub fn medium_mut(&mut self) -> &mut M;
    pub fn into_medium(self) -> M;
}
```

Refusal order in `accept`: `Poisoned`, `Rng` (`rng_ok()` false), `Carrier`, `BodyEmpty`, `BodyTooLong`, `NoSession`, `Full`, `PeerFull`, then `Rng` for a refused draw. In `carried` and `cancel`: `Poisoned`, `NotFound`, `WrongState`, `Rng`. `open` refuses `Config` before reading the medium, then `Rng`.

### 9.2 The store calls it needs, and the change to `cairn-core` (C9O-3)

- **Store.** `cairn_store::Medium` for the region, unchanged, and `cairn_store::Store` as it is. The outbox calls `table`, `secret_settings`, `commit_session` (no reseed: it draws nothing), `load_session`, `poisoned`, `medium`, `medium_mut` and `into_medium` itself. No change to `cairn-store`.
- **`cairn-core`: narrow holder methods on `Node`** (the builder adds them in `node.rs`). They replace round 1's `with_holder_entropy`, which handed out `&mut CheckedEntropy` and let the borrower overwrite or swap the node's source (review probe P4). Each makes one store call on the holder's own `Store<HM>` with the node's checked source, inside `node.rs`; no reference to the source is returned or passed to caller code. Each returns `StoreError::Entropy` without touching anything while `rng_ok()` is false (for the two that take a medium, inside `KeptMedium`, so the medium is never dropped). A refused draw (`StoreError::Entropy` from the store) sets `rng_ok` false, as in `install_session`.

  ```rust
  impl<M: Medium, E: Entropy> Node<M, E> {
      pub fn holder_boot<HM: Medium>(&mut self, medium: HM)
          -> Result<(Store<HM>, BootReport), KeptMedium<HM>>;          // Store::boot_keeping
      pub fn holder_format<HM: Medium>(&mut self, medium: HM)
          -> Result<Store<HM>, KeptMedium<HM>>;                        // Store::format_keeping
      pub fn holder_commit_table<HM: Medium>(&mut self, store: &mut Store<HM>,
          table: &SessionTable) -> Result<(), StoreError>;            // Store::commit_table
      pub fn holder_create<HM: Medium>(&mut self, store: &mut Store<HM>, s: u8,
          fingerprint: [u8; 32], status: SessionStatus, hot: &[u8], cold: &[u8])
          -> Result<(), StoreError>;                                  // Store::create_session
      pub fn holder_delete<HM: Medium>(&mut self, store: &mut Store<HM>, s: u8)
          -> Result<(), StoreError>;                                  // Store::delete_session
      /// Fills a holder's identifier from the checked source.
      pub fn holder_id(&mut self, out: &mut [u8; 16]) -> Result<(), StoreError>;
  }
  ```

  `CheckedEntropy::new` stays in `node.rs` alone (threat T7, `check_entropy_sites.py` unchanged). The node's own store is never reachable through them: each takes the holder's store. Unit `c9-the-node-lends-no-entropy-source` checks the source text: no public function of `Node` has `CheckedEntropy` in its signature, and `cairn-delivery` never names it.

### 9.3 Manifests (protected; authorised)

- New `crates/cairn-delivery/Cargo.toml`, workspace member through `crates/*`, `[lints] workspace = true`.
- `conformance/Cargo.toml` `[dependencies]` gains `cairn-delivery = { path = "../crates/cairn-delivery" }`, and `conformance/Cargo.lock` is regenerated (authorised by the controller in round 2; the builder adds it). In the reviewer's prototype the lock differed only by the new package and its four dependency names.
- The bare-metal build (`Makefile`, `cargo build --workspace ... --target riscv32imac-unknown-none-elf`) then includes the crate; `scripts/check_baremetal_graph.py` and `scripts/check_entropy_sites.py` must stay green.

## 10. The oracle

`conformance/tests/c9.rs` (one-line wrappers, `conformance/README.md` layout rule) and `conformance/tests/c9/units.rs` (bodies). The M3 fixtures `conformance/tests/m3/support.rs` are reused read-only through `#[path]`, as C7 and M4b do, for the specification's constants (frame overhead, DATA_RK size, the frame type codes, the cap, the contact limit) and for the epoch-0 key derivations that put a node's session at its cap through the codec (M3's `boot_at`). Inputs are arbitrary test values, not vectors. The units with two peers pair I with R (`fp(2)`) and R2 (`fp(3)`); every receiver hears every frame, as on a broadcast medium.

**It does not compile until the crate exists and `conformance/Cargo.toml` names it** (section 9.3). Until then: `make verify` stays green (it builds named conformance targets only, and rustfmt does not resolve paths); `make conformance-done` stays green (every C9 unit is `pending`); `make conformance` with no milestone, which builds every target, fails to compile at `c9`. The builder's first step is the crate skeleton with the API of section 9.1 and the holder methods of section 9.2; the oracle then compiles and its units fail on the skeleton's refusals.

Checked against a scratch prototype of this design (a copy of the repository outside the worktree, never committed; `stages/02_build/loop/c9/progress.md`): 21 of 21 units pass, and each of 36 mutants of the prototype is killed by at least one unit, including the review's six survivors.

| Unit | Claim |
|---|---|
| `c9-accept-commits-before-the-core-is-asked` | O1. `accept` changes nothing on the node's medium; a power loss at every mutation of `accept` leaves either no entry or the whole entry with its body; an `Ok` accept is found after a reboot |
| `c9-power-loss-at-every-write-boundary` | A script of three messages, with a power loss (plain and torn) at every mutation of the outbox region and at every mutation of the node's medium. The call during which power failed emits no frame (O2). After reboot and recovery, every accepted body is delivered exactly once, an interrupted accept's body at most once, a body not yet offered never; the outbox ends empty |
| `c9-no-body-sent-twice-as-two-messages` | Section 5 row by row: power lost after the core's commit and before the seal (a new frame, delivered once); after the seal before the carrier (recovered frames byte-identical, delivered once); after the carrier (re-released copy rejected, delivered once in all); inside `carried`; and a `Sealed` entry is never offered to the core again |
| `c9-capped-session-keeps-the-body-and-sends-it-after-recovery` | R7-37 (iii): a capped session's entry waits, writes nothing on either medium, survives a reboot while capped, and after `CapReleased` goes out as exactly one message, delivered once |
| `c9-full-outbox-refuses-and-loses-nothing` | `Full` and `PeerFull` write nothing and change no entry; every accepted message is delivered once, in order, after a reboot; the slot is free again after `carried` |
| `c9-retry-timing-obeys-its-bound` | The backoff of T4 and its ceiling, the timer-went-back rule, and that a wait (T3) counts no attempt |
| `c9-cancelled-and-delivered-entries-are-erased` | R10: no body on the region's dump at any time; once sealed, no older wrapping key of the entry is on the dump and no record the store opens on the region holds the body; after `cancel` and after `carried`, no wrapping key the entry ever had is on the dump; `Body` is neither `Clone` nor `Debug` (compile-time) |
| `c9-reboot-resumes-every-pending-entry-exactly-once` | Mixed `Queued` and `Sealed` entries at a power loss: `open` re-releases each `Sealed` entry's frames once, each `Queued` entry is offered once, in `seq` order, and the receiver delivers each body once |
| `c9-ended-session-shows-not-sent-and-keeps-the-body` | R7-37 (v): a deleted session's queued entry becomes `NotSent(NoSession)`, a re-paired peer's `NotSent(Replaced)`; the body stays readable and is never offered to the new session; `cancel` erases it |
| `c9-a-region-that-is-not-an-outbox-is-refused` | `open` on a node's medium is `NotAnOutbox`, and the node then boots from that medium with its session intact; an outbox region booted as a node shows every row Lost and loses nothing |
| `c9-sealed-entry-of-an-ended-session-is-not-sent` | T6, T7 (C9O-1 a, C9O-2): a `Sealed` entry whose session is deleted, or re-paired, across a power loss: `open` releases none of its frames, the pump shows `NotSent(NoSession)` or `NotSent(Replaced)`, never `Erased`; the state is durable, `body` is `WrongState`, `cancel` erases every key; the old message is never delivered |
| `c9-unavailable-session-keeps-a-sealed-entry` | C9O-2, probe P1: with the session out of service at a boot (`ReadFault::Record(1)`), `open` releases nothing, the pumps keep the `Sealed` entry, show the queued one `Waiting` once, and write nothing; the next boot releases the frames byte-identical and both are delivered once, in order |
| `c9-unreadable-entry-is-kept-and-loads-later` | T10 (C9O-1 b): an entry whose hot record does not read is listed `NotSent(Unreadable)`, never offered, never expires (retention 0), keeps its key on the region, and the pumps write nothing; the next open loads it whole and it is delivered once |
| `c9-wrong-state-calls-change-nothing` | T11, T12 (C9O-1 c): `carried` on `Queued` and `NotSent`, `cancel` on `Sealed`: `WrongState`, nothing written on either medium, no entry changed; unknown ids `NotFound` |
| `c9-each-peer-gets-one-offer-per-pump` | C9O-1 d, probe P3: two peers with two entries each; each pump offers the head of every peer, in `seq` order, and nothing more; each receiver delivers its own once, in order |
| `c9-a-failed-rng-refuses-and-writes-nothing` | C9O-1 e, probe P2: with `rng_ok()` false, `accept` and `cancel` return `Rng` and `open` returns `Rng` with the region unchanged; neither medium is written; the next boot opens it whole and delivers once |
| `c9-the-node-lends-no-entropy-source` | C9O-3, probe P4 (static): no public `Node` function has `CheckedEntropy` in its signature, and `cairn-delivery` never names it |
| `c9-power-loss-inside-cancel-not-sent-and-first-open` | C9O-1 f: a power loss, plain and torn, at every mutation of `cancel`, of the T5 commit, of the T7 commit and of the first open of a blank region; after the reboot the entry is in the state before or after, no key of a cancelled entry is on the dump, nothing is delivered, and an interrupted first open leaves a region that opens and works |
| `c9-a-refused-seal-backs-off-and-keeps-the-resync` | C9O-5: on an undersized region the seal is refused with nothing written; the pump releases R2's held boot RESYNC and no message frame, counts an attempt, does not offer again before the backoff, and the node's position moves once per allowed offer; every body stays whole |
| `c9-a-not-sent-body-expires` | C9O-4, T13: a not-sent body is erased and shown `Expired` exactly at the retention bound, not before; the stored time survives a reboot; a clock that went back expires it; a sealed-then-not-sent entry expires the same way; the default is 72 hours |
| `c9-boot-resync-first-order-delivers-at-most-once` | C9O-7: section 5's rows with I's boot outputs sent before the recovered frames (line 602 read literally): at most once in every row, once where R had the frames, and the outbox ends empty |

## 11. Out of scope

- **Internet carrier and mailbox** (plan Stage 1, assessment section 3). `Carriers` reserves bits; the mailbox client, descriptors and fixed-size cells are `cairn-mailbox`.
- **End-to-end receipts, a message envelope and receiver deduplication.** Section 5 needs none of them. Receipts would be application control messages in DATA (decision of 2026-11-25 item 4, for mailbox descriptors), with v0.4.
- **Fragmenting a body larger than one frame**, and authenticated peer limits (U5).
- **Groups, multi-device, backup.** Out of Stage 0.
- **The receiving side.** Unchanged: `Node::on_carrier` commits before it delivers (line 579).
- **A display.** R7-37 (v)'s display duty is the application's; the outbox gives it `entries()` and the events.
- **A retention bound for queued bodies.** A `Queued` body waits as long as its session is capped (R7-37 (iii)); bounding it would drop messages the protocol says to keep. Stated as a limitation (section 12); an owner who wants one can add an age at which a queued entry becomes `NotSent` and then expires.

## 12. Proposed threat text (C9O-4, C9O-9; the builder applies it)

The builder adds the text below when the crate lands. `stages/00_design/output/threat_model.md` is a protected file: the controller re-hashes it in `protected.sha256` in the same commit, as for U7-S2 (`decisions.md`, line 839).

**`docs/pq-claims.md`, a new row after P8:**

| P10 | A message waiting in the outbox cannot be read from a seized device | Physical | Nothing | U6 outbox, R7-C9 | **Not provided.** A message the outbox holds is stored encrypted under wrapping keys kept on the same flash, which gives erasure, not secrecy against whoever holds the device. Its body is readable from a flash dump while it is queued (no time bound: it waits while its session is capped) or not sent (until it expires, `not_sent_retention_ms`, 72 hours of the node's clock by default, or is cancelled), and after a power loss inside an erase until the next boot completes. A sent body is unrecoverable once its entry is sealed (§8 line 672). Rollback is not detected either (P7): one earlier key slot and one record frame of an entry, written back, make the outbox offer that message again, and the receiver delivers it a second time under a new counter; no counter or key is reused | `c9-a-not-sent-body-expires`, `c9-cancelled-and-delivered-entries-are-erased`; Phase 3 flash dump |

**`stages/00_design/output/threat_model.md`, node storage row, appended to the residual-risk cell:** "The outbox region (U6, R7-C9) uses the same store and has the same limits: bodies of queued and not-sent messages are on flash, readable by a holder of the device until they are sealed, expire (not-sent: 72 hours by default) or are cancelled, and for one boot after a power loss inside an erase; a rolled-back outbox entry is offered again and delivered a second time under a new counter (no key reuse)."

**`stages/00_design/output/threat_model.md`, residual risks, new item 11:** "11. Messages waiting in the outbox are readable from a seized device: a queued body for as long as its session is capped, a not-sent body until it expires (72 hours of the node's clock by default) or is cancelled. Writing an earlier outbox entry back to the flash makes one message be delivered twice (no counter or key reuse). Neither is detected (U6, R7-C9; P7, P10)."

## 13. Round 2: the review's findings and what changed

| Finding | Ruling applied | What changed |
|---|---|---|
| C9O-1 (High) | Units so none of the six survivors passes | Ten new units (section 10, units 11 to 20) plus the order unit; two peers, sealed entries across deletion and re-pairing, an unreadable row, `carried` on queued and `cancel` on sealed, a failed RNG, power loss inside `cancel`, T5, T7 and the first open. All six survivors are killed on the prototype (`progress.md`) |
| C9O-2 | Unavailable is not gone | Session classes of section 2; T6u, T6p and T7 decide on the table; T7 commits `NotSent`, never `Erased` (the `Erased` event is removed); `Lost` is no longer a not-sent reason; a queued entry of an unavailable session waits. Probe P1 is unit `c9-unavailable-session-keeps-a-sealed-entry` |
| C9O-3 | No mutable lend of the entropy source | Section 9.2: six narrow holder methods; `with_holder_entropy` is gone; `open` checks `rng_ok()` before it moves the medium. Probe P4 is the static unit `c9-the-node-lends-no-entropy-source`; probe P2 is `c9-a-failed-rng-refuses-and-writes-nothing` |
| C9O-4 | Retention bound and plain statement | T13, `not_sent_retention_ms`, `NOT_SENT_RETENTION_MS` = 72 hours with its reason, `Event::Expired`, stored `not_sent_at` (hot record now 84 bytes); erasure wins on a clock that went back. Section 7 and the proposed threat text of section 12 |
| C9O-5 | Backoff, counters, held RESYNC | T2f counts an attempt under T4; RESYNC frames of a failed seal are released; section 4 says what the core allows. Unit `c9-a-refused-seal-backs-off-and-keeps-the-resync`. The unit also showed that a full region cannot make room by itself: the sizing rule of section 4, O-13 |
| C9O-6 | Reword | Section 5: "no body is delivered twice, and no entry is used twice"; the RESYNC case and why it is harmless; ruling item 5 |
| C9O-7 | Follow line 602 literally, or keep the order as an owner item with a test of the other order | Kept, listed for the owner (O-3, ruling item 9): the literal order cannot be followed per chain without a new core query, and can strand a message. Unit `c9-boot-resync-first-order-delivers-at-most-once` |
| C9O-8 | No new `unsafe` | Round 1's item 8 heap half and its `c9_heap_scan.rs` are dropped; the heap tests go into `conformance/tests/m2_heap_scan.rs` (section 7), written by the builder |
| C9O-9 | Physical rollback | Section 5 "What this does not give" and the threat text of section 12 |

## R7-C8 adjustment (2026-11-27)

Ruling R7-C8 (authenticated per-session capabilities, plan unit U5, draft `docs/spec-drafts/v0.4/capabilities.md` §7.8) was recorded after this note and changes two things the outbox meets: a full session sends no user message until the capability statements are exchanged (the exchange gate, K-09, §7.8.5; statements leave only when the node ticks), and every user body carries a one-byte application type, so the largest user body to a peer is `min(min(own.max_frame, peer.max_frame) - 21 - 33, peer.max_body) - 1` (§7.8.4). The controller ruled on 2026-11-27 (owner-delegated, reversible) that R7-C8 stands and the C9 oracle is adjusted for it. The rules below are the outbox's; they change no rule of sections 1 to 12 except where they say so, and every safety rule (O1, O2, send-once, the power-loss rows of section 5, the sizing rule of section 4, the holder RNG gates of section 9.2, the heap scan of section 7) is unchanged.

1. **K-09 is a wait (T3).** `Node::send` refusing with `CoreError::Capability(K09)` (the peer has not yet acknowledged a statement of this side) is a "cannot send yet" state, like the cap and Pending: the entry stays `Queued` with its body, is shown `Waiting` once per episode, counts no attempt and sets no `next_retry`, and nothing is written on either medium (the core refuses K-09 before any state change, §7.8.5). It is offered again at every pump, so it goes out at the first pump after the exchange completes, as one message frame, delivered once. *Why not T4:* the gate opens on the peer's statement, not on time; a backoff (up to one hour) would delay the first message of every new pairing for no safety gain, and each gated offer spends nothing (no entry is used, line 569). *Why not T5:* the gate is not an ended session; dropping the body would lose a message the protocol will carry. The outbox keeps calling `Node::send` rather than testing the gate first, so a gated send makes the owed statement due at the next tick (§7.8.5, at most once per 60,000 ms), as for any user send. `accept` does not refuse a body because the gate is shut: an application may queue right after a pairing. Unit `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once`.
2. **Sizing (amends section 4 "Body" and `OutboxConfig::new`).** `OutboxConfig::new(profile).max_body = profile.max_frame - 21 - 33 - 1`: the largest user body a session of that profile sends to a peer of the same profile (§7.8.4 with `peer = own`; the 1 is the draft's "Frame: application message" total). 178 on Meshtastic. `accept` refuses `BodyTooLong`, writing nothing and drawing nothing, when the body is longer than `config.max_body`, or when `Node::max_user_body(peer)` is `Some(limit)` and the body is longer than `limit` (the peer's exchanged limit, which may be lower: 127 to a MeshCore peer from Meshtastic). While the gate is shut `Node::max_user_body` is `None`, and only `config.max_body` applies. The refusal order of section 9.1 is unchanged (`BodyTooLong` after `BodyEmpty`, before `NoSession`). Unit `c9-accept-commits-before-the-core-is-asked` (the configured limit) and `c9-a-body-over-the-peer-limit-is-refused-and-blocks-nothing` (the peer's).
3. **A queued body longer than the limit the session now has (T5, widened).** A body accepted before the exchange, or before the peer lowered its limits, that the session then refuses with `BodyTooLong` is committed `NotSent(TooLong)` with its body kept and shown once (T5 already maps `BodyTooLong` to `TooLong`; its reason now also covers "the peer's exchanged limit is lower", not only "a profile changed between boots"). It never wedges the queue: a `NotSent` entry is not `Queued`, so it does not block the entries of its peer behind it (section 2, "head of its peer"), which are delivered once each, in order. It expires at the retention bound or is cancelled as any `NotSent` entry. Unit `c9-a-body-over-the-peer-limit-is-refused-and-blocks-nothing`.
4. **The test world.** The C9 world completes the exchange in its pairing helper (I ticks, then each receiver, then I, every frame carried both ways; design note `u5_capabilities_design.md` section 13 category 1), and after each re-pairing. A statement takes a message entry of its session; no C9 assertion counts I's entries from the pairing, so no expected list changed.

## Proposed ruling R7-C9

**R7-C9 Where queued messages live, and how a message is sent once (adopts the U6 design, round 2; maintainer, owner-delegated, reversible).**

1. **Holder.** `cairn-delivery`'s `Outbox` is the holder of R7-37 for every message the application gives it. It keeps messages in storage that survives a power loss, so R7-37 (v)'s first branch applies: it may show a kept message as waiting after a reboot.
2. **Region.** The outbox keeps its entries in a flash region of its own, separate from the node's state store, and runs `cairn_store::Store` there unchanged. Specification §8 governs the node's state store only (line 619, line 623). The outbox region is not session state, so the frozen text is not edited and nothing is added to the node's records (line 634). The outbox's plaintext encodings (section 6 of `stages/00_design/output/u6_outbox_design.md`) are version `0x01` of the outbox format, behind the region marker `cairn-outbox`. The platform sizes the region for `capacity` (section 4); an undersized region refuses with nothing lost.
3. **Commit before asking the core (O1).** A body is offered to `Node::send` only from an entry whose create commit has returned; `accept` returns the message id only after it.
4. **Commit before release (O2), for bodies.** A message frame (DATA, DATA_RK) the core released for an entry is handed to the platform only after the commit that records the entry as sealed with those frames has returned. If that commit fails, the message frames are dropped; the send's RESYNC frames, which carry no body and which the core committed, are handed to the platform, so a held boot RESYNC is never dropped.
5. **Once to the core, then byte-identical.** The outbox offers an entry to the core only while it is queued. After the seal it re-releases the stored frames byte-identically, once per open, while the entry's own session is served, until the platform reports them carried, and never asks the core again for that entry. No body is delivered twice and no entry is used twice: every re-released message frame finds no tag (line 581, M2 line 613); a re-released RESYNC may be accepted again and carries no body and moves no position back. No identifier is sent on air.
6. **Bounds and backoff.** At most `capacity` entries (at most 64) and `per_peer` per peer. A full outbox refuses with an explicit error and writes nothing; nothing accepted is evicted. Attempts and next retry are RAM state (precedent: line 606, reply limiter); the backoff doubles from `retry_base_ms` up to `retry_max_ms`, one hour by default, for a refused send and for a seal refused without poisoning alike; a wait on the cap or on an unavailable session counts no attempt. The core spends one entry per allowed offer and none between offers.
7. **Erasure, retention and exposure.** A body is stored only in a cold record of the region. It is unrecoverable from the region once the entry is sealed, cancelled, carried or expired, by the destruction of the wrapping keys that open it (line 672, line 688); after a power loss inside an erase, by the next boot's step 3 (line 680). A not-sent entry is erased at `not_sent_retention_ms` of the node's clock (default 72 hours) and shown expired; a clock that went back counts as expired (erasure wins). R10 is applied to message bodies. **Limitation, the owner's to accept:** the bodies of queued and not-sent messages are on flash, readable by a holder of the device until they are sealed, expire or are cancelled, and for one boot after a power loss inside an erase; a writer of the region can roll an entry back and have one message delivered twice (no key or counter reuse). Proposed text for `docs/pq-claims.md` (P10) and the threat model: section 12.
8. **Entropy and heap.** `Node` gives the holder six narrow store calls that draw from its checked source (`holder_boot`, `holder_format`, `holder_commit_table`, `holder_create`, `holder_delete`, `holder_id`), each refusing while the RNG test has failed. No reference to the source leaves `node.rs`; `CheckedEntropy::new` stays there alone. The outbox's heap scan is new tests in `conformance/tests/m2_heap_scan.rs`; no `unsafe` is added and the exception of `CLAUDE.md` is not widened.
9. **Order after a boot (owner item).** The platform hands the frames `Outbox::open` returns to the carrier before the node's boot outputs. This departs from the words of line 602 rule (a) ("before any other frame"): the literal order cannot be followed per chain with the current core, which holds later sessions' boot RESYNCs and offers no query for them, and it can strand a recovered message whose block needed its own stored RESYNC. Both orders deliver at most once (tested).
10. **Not sent.** A message held for a session that is deleted or replaced (another `th`), or that is halted, is shown not sent, kept (a queued one with its body, a sealed one with its frames only) until it expires or the application cancels it, and never offered or released to another session. A session that is listed but not served at a boot (a read error) is unavailable, not gone: its entries wait, and nothing is erased or shown not sent.

**Cost.** Two flash regions and two key rings on the device, sized in Phase 3. One create, one seal and one erase commit per message on the outbox region, beside the core's commit: about three record programs and three key-slot programs more per message than today, and one more when a message becomes not sent. While the node's RNG test fails, the outbox neither opens nor accepts. Waiting and not-sent bodies are readable from a seized device for the times of item 7. A message whose recovered frame comes too late for the receiver's window is lost, not duplicated. Six new public methods on `Node`.

**Reversal.** Drop the ruling and the crate. R7-37 (vi) applies again: `Node::send` returns the refusal and the application holds the message. Items 2 and 7 can be reversed alone by moving the entries into a store of another design, with the same section 5 obligations. Item 9 alone by delivering in the other order (tested safe), at the liveness cost of O-3. The retention of item 7 alone by setting `not_sent_retention_ms` to `u64::MAX`, at the exposure cost of section 7.

**Units.** The twenty-one C9 units of section 10, oracle written before the code by a session that does not implement, reviewed once (`stages/03_verify/output/c9_oracle_review.md`) and revised in round 2 (`stages/02_build/loop/c9/`).

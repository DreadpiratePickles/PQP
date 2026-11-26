# U6: the persistent outbox (`cairn-delivery`), design and oracle note

**Unit.** U6 of `docs/superpowers/plans/2026-11-25-p-eq-qp.md`, finding F6 of the outside assessment (`research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`, row F6 and "Internet delivery flow" step 4). Written 2026-11-26 by the design and oracle session, which does not implement. Branch `pqp/u6-design`. The oracle is `conformance/tests/c9.rs` with `conformance/tests/c9/units.rs`; the loop files are `stages/02_build/loop/c9/`.

**State.** Design proposed; ruling R7-C9 (the last section) not yet recorded by the controller; oracle written, not reviewed. The crate does not exist, so the oracle does not compile yet (section 10).

"Line N" is line N of `docs/spec/cairn-wire-v0.3.md`, as in `revision7_rulings.md`.

## 1. What the outbox is, in the rules that already exist

The frozen specification asks for a queue and does not say where it lives: "If entering the next block would break the send cap of §7.6, queue the message and show 'waiting for peer' (M-10)" (line 566); "A capped sender queues outgoing messages" (line 603); M-10 "at the send cap queue the message" (line 1035). Ruling R7-37 (`revision7_rulings.md`, R7-37) gave the queue a home:

- (i) no session state holds a user message; a capped send changes nothing and returns "capped, not taken";
- (ii) a message is taken only by a send whose store commit succeeded (line 569); every other result leaves it with its **holder**, and a message has exactly one holder;
- (iii) the holder keeps each refused message, shows it "waiting for peer", offers its messages again in order, one pass at a time, whenever the session is not capped, and removes a message only when a send of it returns taken;
- (iv) the holder re-reads the capped level after every load and every result;
- (v) a holder whose messages do not survive a power loss must not show them as waiting; when a session halts, is found lost, is deleted or is replaced, every message held for it is shown as not sent;
- (vi) in Phase 1 neither `Session` nor `Node` is a holder: `Node::send` returns the refusal to the application (`crates/cairn-core/src/node.rs:20-23`, `node/carrier.rs:243-254`).

`cairn-delivery` is that holder, with storage that survives a power loss (R7-37 (v), first branch). It sits above `Node` and changes nothing in the core's session state, records or frames. Its one new rule against the core is stated in section 3.

## 2. The entry

One outbox entry is one user message.

| Field | Stored | Meaning |
|---|---|---|
| `id` | yes (the row key) | `MessageId`, 16 bytes drawn from the node's checked entropy source at accept. Stable for the life of the entry; the application's handle. Never sent on air (section 5) |
| `seq` | yes | u64. One more than the largest `seq` of any readable entry at accept (0 when there is none). Orders the entries of one peer (R7-37 (iii) "in order") |
| `peer` | yes | The peer's fingerprint (32 bytes) |
| `th` | yes | The **session generation**: the pairing transcript hash of the session the message was accepted for, read with `Node::session_th(peer)` (`node.rs:296-306`: "new at every pairing run, so an application can tell a new session with the same peer from the one it started with"). An entry is never offered to another session |
| `carriers` | yes | `Carriers`, a bit set of the carriers that may carry the entry. Only `MESH` (the node's §12 profile carrier, line 986) exists; any other bit is refused at accept (section 8, item O-9) |
| `state` | yes | `Queued`, `Sealed` or `NotSent(reason)`; see the state machine below |
| body or frames | yes (the entry's cold record) | `Queued` and `NotSent`: the body. `Sealed`: the frames the core released for it, in order; the body is gone |
| `attempts` | RAM only | Retryable refusals since the outbox was opened |
| `next_retry` | RAM only | The earliest `now_ms` of the next offer after a retryable refusal |
| `waiting` | RAM only | The last pump found the session capped, at LIMIT, Pending or out of service |

**Why attempts and next retry are not stored.** They are rate state. The monotonic clock restarts at boot (§7.6 uses it "for rate only, never for a security decision", line 606), so a stored `next_retry` has no meaning after a boot; and writing them on every refusal would cost one flash commit per refusal for no safety gain. The precedent is the reply limiter, whose state "lives in RAM only; it is not part of any store record and restarts at 60 seconds when the node boots" (line 606, decision v0.3 r4). After a boot every `Queued` entry is due at once.

### State machine

States: (none), `Queued`, `Sealed`, `NotSent(r)`, `Unreadable`, (erased). "Commit" is one store call on the outbox region (section 6); every transition marked so writes nothing to RAM before its commit returns `Ok`.

| # | From | Event | Guard | Action | To |
|---|---|---|---|---|---|
| T1 | (none) | `accept(peer, body, carriers)` | outbox not poisoned; `carriers` is exactly a set of known bits and holds `MESH`; body not empty and `len <= max_body`; `node.session_th(peer)` is `Some`; fewer than `capacity` entries in all and fewer than `per_peer` for the peer; the node lends its entropy | Draw `id`; **commit** the entry (create); return `Ok(id)` | `Queued` |
| T1r | (none) | `accept` | any guard fails | Refuse with the guard's error; nothing is written or drawn | (none) |
| T2 | `Queued` (head of its peer) | `pump` | session present, `th` equal, not Halted or Lost, served, not Pending, not capped, not at LIMIT; `next_retry` passed | `node.send(peer, body)` returns `Ok(outputs)`; **commit** `Sealed` with the outputs' frames for the peer (the body is erased by this commit, section 7); then emit the frames | `Sealed` |
| T2f | `Queued` | T2's seal commit fails | | Drop the frames (they are never emitted); report the error. The core's entry is spent and never on air: a skipped counter, as a power loss after the core's commit (line 569) | `Queued` (the next open decides, when the region is poisoned) |
| T3 | `Queued` | `pump` | session Pending, out of service, capped or at LIMIT; or `node.send` returns `Capped` or `Pending` | Show `Waiting` once per episode; no write; `attempts` unchanged | `Queued` |
| T4 | `Queued` | `pump` | `node.send` returns a retryable refusal (any error not named in T3 or T5) | `attempts += 1`; `next_retry = now + min(retry_base_ms * 2^(attempts-1), retry_max_ms)`; no write | `Queued` |
| T5 | `Queued` | `pump` | no row lists the peer, or `node.send` returns `UnknownPeer` (r = `NoSession`); `session_th(peer)` differs from `th` (`Replaced`); the send row is Halted or `send` returns `HaltedBy` (`Halted`); the row is Lost (`Lost`); `send` returns `EpochLimit` (`EpochLimit`); `send` returns `BodyTooLong` or `BodyEmpty` (`TooLong`, a profile changed between boots) | **Commit** `NotSent(r)` (hot record only; the body stays); show `NotSent` | `NotSent(r)` |
| T6 | `Sealed` | `open` | the entry's `th` equals `node.session_th(peer)` | Return its frames, byte-identical and in order, among the recovered events; no write | `Sealed` |
| T7 | `Sealed` | `pump` | the entry's `th` differs from `node.session_th(peer)`, or no session | **Commit** the erase; show `Erased`. Its frames can be read by no live session | (erased) |
| T8 | `Sealed` | `carried(id)` | | **Commit** the erase | (erased) |
| T9 | `Queued`, `NotSent`, `Unreadable` | `cancel(id)` | | **Commit** the erase | (erased) |
| T10 | any listed row | `open` | its records do not load (lost or unavailable at this boot, `BootReport`), or its plaintext is not version `0x01` of section 6 | Nothing written or destroyed (R7-20); shown `NotSent(Unreadable)` | `Unreadable` |
| T11 | `Sealed` | `cancel(id)` | | Refuse `WrongState`: its frames are out; use `carried` | `Sealed` |
| T12 | `Queued`, `NotSent` | `carried(id)` | | Refuse `WrongState` | unchanged |

"Head of its peer" is the readable `Queued` entry of that peer with the lowest `seq`. A pump offers at most one entry per peer (R7-37 (iii) "one pass at a time"), and an entry is offered only when every `Queued` entry of its peer with a lower `seq` has left `Queued`. `Sealed` and `NotSent` entries do not block their peer. An `Unreadable` entry has no readable peer and blocks no one.

The session row the outbox reads for a peer is the one `Node::send` uses: the served row that is not Pending when the table lists the peer twice, otherwise the first (`node/rows.rs:311-321`). Its status and levels come from `Node::sessions()` (`SessionRow::capped`, `SessionRow::limit`, `view` `None` for a row out of service).

`next_retry` "passed" uses the node's timer rule: a timer that went back counts as passed, so it restarts the interval and never blocks longer than the bound (`node/carrier.rs:16-21`). The retry bound (unit `c9-retry-timing-obeys-its-bound`): after a retryable refusal at `t` with `attempts = a`, the entry is not offered at any pump with `t <= now < t + d`, and is offered at the first pump with `now >= t + d`, where `d = min(retry_base_ms * 2^(a-1), retry_max_ms)`; a pump with `now < t` offers it. Defaults: `retry_base_ms` 1,000, `retry_max_ms` 3,600,000 (one hour, the ceiling of the §7.6 reply limiter, line 606). Waiting (T3) never counts an attempt: R7-37 (iii) makes the cap a level to wait on, not a failure to back off from.

## 3. Commit before asking the core, and commit before release

The core's rule today: "commit before transmit, so a power loss can skip a counter but never reuse one" (line 569, §7.3 step 4) and "commit before deliver" (line 579, §7.4 step 7). `Node` states it as "Every frame and every body the node outputs was committed by the call that produced it" (`node.rs:5-8`). Nothing in it makes the *message* durable: before U6 a body exists only in the application's RAM until the core's commit seals it (R7-37 (vi)).

The outbox adds two rules, one on each side of the core's commit:

- **O1, commit before asking the core.** A body is offered to `Node::send` only from an entry whose create commit returned `Ok`, and the application is told `Ok(id)` only after that commit. This is the assessment's "Sender commits the message to its outbox before requesting cryptographic output" (assessment, delivery flow step 4) and F6's "Persist a bounded outbox entry before attempting a send ... Acknowledge only after the required persistent commit".
- **O2, commit before release.** A frame the core released for an entry is handed to the platform only after the commit that records the entry as `Sealed` with those frames returned `Ok`. If that commit fails, the frames are dropped.

For one message the order is therefore: outbox commit (`Queued`), core commit (entry used, line 569), outbox commit (`Sealed`, body erased), carrier. O2 is the core's commit-before-transmit applied one layer up, and it is what makes section 5 work: a `Queued` entry found at boot has never had a frame on air.

## 4. Bounds and backpressure

- **Capacity.** `OutboxConfig::capacity` entries in all, 1 to 64, and `per_peer` per peer, 1 to `capacity`. 64 is the store's row limit (`MAX_SESSIONS`, the contact limit of line 62), which the outbox region inherits (section 6). Defaults: 32 and 8. `NotSent`, `Unreadable` and `Sealed` entries count: they hold flash until `cancel` or `carried`.
- **A full outbox refuses, explicitly.** `accept` returns `Full` or `PeerFull`, draws nothing, writes nothing, and changes no accepted entry. The application keeps the message; it was never the outbox's. Nothing already accepted is evicted (fail closed: backpressure, never loss).
- **Body.** `max_body = profile.max_frame - 21 - 33`: the frame overhead of "Frame: message" (line 484) and the DATA_RK plaintext fixed part (line 516), because any send may have to carry a proposal (R7-11; `session/send.rs` `send_check`). Checked at accept, so a body the core would refuse is never accepted.
- **Work per call.** A pump makes at most one `Node::send` per peer and at most one commit per entry. `open` returns at most one copy of each `Sealed` entry's frames.
- **Flash.** One entry costs one key slot live at a time, two hot record slots and two cold record slots in the outbox region (section 6). The ring must hold `capacity + 1` live slots plus the reclaim reserve of one sector (`crates/cairn-store/README.md`, "The medium"). Sizing the region is a Phase 3 measurement, like §8's (line 617).

## 5. No body sent twice as two messages

**What the core gives.** The core identifies a *frame*, not a *message*. M2 (line 613): the receiver "delivers at most one body for (s, d, c, n)". A replayed frame "finds no tag because its entry has been erased" (line 581, §7.4 step 3), so a byte-identical copy of a frame is delivered at most once, whatever the carrier duplicates. A byte-identical retransmission is "the same ciphertext, not a second use" (line 600, said of RESYNC; the reasoning is the frame's, not the type's). But a second `send` of the same body takes "the next unused entry" (line 567): it is a new frame at a new counter n, and the receiver delivers it as a second message. The core has no message identifier and cannot tell two sends of one body from two messages. So:

**What identifies a resend as the same message: the sealed frame itself.** The outbox never asks the core twice for the same entry once a seal of it may have reached the carrier. After a power loss it re-releases the stored frames byte-identically, and the receiver's core accepts at most one copy (line 581, M2). No message identifier goes on air, no envelope is added to the body, and the receiver changes nothing. Every write boundary, with the region's store steps of section 6:

| Power lost | Found at the next open | What happens | Copies on air | Delivered |
|---|---|---|---|---|
| During the create commit (T1) | Either no row (the global commit that lists it did not finish; boot step 3, line 680, destroys the unlisted record) or `Queued` (it finished; `accept` may still have returned an error, M1-F13) | Absent: the application holds an error and the message. `Queued`: offered once | 0 or 1 | 0 or 1 |
| After T1, before `Node::send` | `Queued` | Offered | 1 | 1 |
| Inside `Node::send` (the node's own commit) | `Queued`; the node's state is old or new (one loadable generation, §8) | Offered again; at most a skipped counter (line 589) | 1 | 1 |
| After the core's commit, inside the seal commit | `Queued` (the seal's hot record not durable) or `Sealed` (durable even though the call failed, e.g. power lost in step 4, line 672) | `Queued`: offered again under a new counter; the first frames were never emitted (O2). `Sealed`: frames emitted for the first time by `open` | 1 | 1 |
| After the seal commit, before or after the carrier took the frames | `Sealed` | `open` re-releases the frames byte-identically | 1 or 2 copies of one frame | 1 (line 581) |
| Inside the erase of `carried` | `Sealed` (the global commit without it did not finish) or erased | `Sealed`: re-released, rejected by the receiver as a replay | 1 or 2 copies of one frame | 1 |

In no row is a body handed to the core twice with a frame of the first hand-over possibly on air. The guarantee needs O2 and the fact that a frame is delivered at most once; it does not need the receiver to keep anything.

**What this does not give.** Delivery: LoRa loses frames, and without an end-to-end receipt the sender never knows whether its one message arrived. Retransmitting a sealed frame on a timer would be safe against duplicates (line 581) but costs airtime without a receipt to stop it, so the outbox does not do it (open point O-4). A re-released frame can also arrive too late to be recognised: its entry may have left the receiver's skipped keys (64, line 586), or the receiver may have moved past its block. That is a lost message, never a duplicate. Whether a re-released frame is still recognised after the sender's boot RESYNC depends on order (open point O-3).

## 6. Where it lives on flash

**Not in the node's store.** The node's records are fixed by the frozen §8: "record_id: u16: 0 global, 2s+1 hot record of session s, 2s+2 cold record of session s" (line 634), with version byte 0x01 (line 633), and boot step 3 destroys "the key slots and record slots of any record_id that the global record does not list" (line 680). A new record kind there is a change to §8, and its record would be destroyed by every conforming boot. It would also put a message into session state, which R7-37 (i) forbids. So the outbox does not go into the node's store, and no new record format is added to it.

**A separate region the frozen specification does not govern.** The outbox has its own flash region: its own `cairn_store::Medium`, separate from the node's. §8 governs the session state store: "All session state ... is therefore stored only encrypted under wrapping keys" (line 619), "One global record ... the session table ... and node-wide settings" (line 623). It says nothing about other flash. The outbox region is not session state, so §8 does not govern it, and the frozen specification needs no change. **This is not a blocker for the owner.** It is still a design choice he may want to see, because it sets a platform requirement (two flash regions, two key rings), and Phase 3 sizes it.

**The region uses the reviewed store unchanged.** Inside its region, the outbox is a second `cairn_store::Store` instance. The record frame, key ratchet, commit procedure, boot rule and erasure rules are §8's, executed by the code the U7 review and its fix review passed (`crates/cairn-store/README.md`), with no change to `cairn-store`. Only the meaning of the rows and the plaintext inside the records are the outbox's. §8 fixes the record frame, "AES-256-GCM-SIV of the serialized state" (line 636), not the serialization (README, "Plaintext encodings": "§8 fixes the record frame and not the bytes inside it"). The outbox's encoding is new bytes inside an unchanged frame, in a region outside §8. The mapping:

| Store concept | In the outbox region |
|---|---|
| Global record (id 0), plain settings | Region marker `b"cairn-outbox"` followed by the outbox format version `0x01`. Secret settings are always empty |
| Session row s: fingerprint, status | Entry row s: `id` followed by 16 zero bytes; status always `Paired` (not read) |
| Hot record (id 2s+1) | The entry record: `version 0x01 | seq u64 | peer 32 | th 32 | carriers u8 | state u8 (0 Queued, 1 Sealed, 2 NotSent) | reason u8 (0 unless NotSent)`, 76 bytes, big-endian |
| Cold record (id 2s+2) | `Queued`, `NotSent`: the body. `Sealed`: `count u8 (1 or more)` then, per frame, `len u16 | frame` |
| `create_session` | T1. One create per accept: key slot, cold, hot, global commit (line 685) |
| `commit_session(s, hot, Some(cold), None)` | T2 (seal: new cold record, so the body's cold key goes with the old hot key) |
| `commit_session(s, hot, None, None)` | T5 (NotSent: the body stays) |
| `delete_session` | T7, T8, T9 (line 688) |
| `BootReport` lost or unavailable | T10 |
| `poisoned()` | The outbox is poisoned with it: every later call refuses, nothing is emitted, and the platform reboots (README "Failures while running") |

**Opening a region.** `open` boots the region's store through the node's entropy source. A blank region (`StoreError::Lost` with no record, R7-21) is formatted and the marker written. A region whose global record holds no row, no secret settings and empty settings is a first open that a power loss interrupted; the marker is written. A region with any other settings, any secret settings, or rows without the marker is refused, `NotAnOutbox`. Nothing of it is destroyed, but the store's boot commits will have run (they are the boot rule, line 679, and leave every record loadable). Marker version other than `0x01`: `NotAnOutbox` too, as U7-S1 makes another version unavailable rather than lost.

**Domain separation.** The two regions use the same AAD label (line 641) and overlapping record ids. Each region's keys are its own (`wk_0` drawn at create, line 659), so a record moved from one region to the other opens under no key. Moving records is a writer of the medium, the physical attacker of `docs/pq-claims.md` P7 and P8. A node region given to `Outbox::open` is refused by the marker check, and an outbox region given to `Node::boot` loads every row as Lost: no row's hot plaintext parses as session state (S-02, line 1069), and nothing is destroyed (R7-20).

## 7. Erasure (R10) of sent and cancelled bodies

Flash "marks deleted data as erased without destroying it" (line 619, review F1), so a body must never be stored where a dump after its erasure recovers it.

- **At rest.** A body is stored only in an entry's cold record, sealed under the cold key, which lives only inside that entry's hot records (README "Plaintext encodings"), which are sealed under wrapping keys that are destroyed when superseded (line 672) or deleted (line 688). No plaintext body is ever programmed.
- **Sent.** T2 writes a new cold record with the frames under a new cold key, and the same commit destroys the wrapping key of the hot record that named the body's cold key (step 4, line 672). From then on no key on the region opens the body. The frames are ciphertext already sent on air.
- **Cancelled, carried, or erased in T7.** `delete_session` commits the global record without the row, then destroys every key slot of the entry's hot record (line 688). Its records are left as ciphertext under destroyed keys, and boot step 3 removes them (line 680).
- **Heap.** Every copy the outbox makes of a body lives in a type that zeroizes on drop: `Body`, and the buffers given to the store (which copies into its own zeroizing `SecretBuf`). `Body` is neither `Clone` nor `Debug`. `load_session` returns plaintext `Vec`s, which the outbox wraps at once. The frames are not secret. The node's own copies are the core's (heap scan `conformance/tests/m2_heap_scan.rs`).

R10 (line 1086) is stated for "deleted key material". The outbox applies it to bodies, because a sent body left recoverable on flash would undo the forward secrecy of M1 (line 611) for that message.

## 8. Open points and the fail-closed choice for each

| # | Point | Choice | Why it fails closed |
|---|---|---|---|
| O-1 | Where the queue lives (line 566, 603) | A separate region with the store unchanged (section 6) | No change to the frozen §8; no message in session state (R7-37 (i)); erasure and power-loss behaviour from reviewed code |
| O-2 | Randomness: the store needs a `CheckedEntropy` to create, boot and delete, and `scripts/check_entropy_sites.py` allows `CheckedEntropy::new` only once, in `node.rs` (threat T7) | `Node` lends its checked source through a new method (section 9.2), only while `rng_ok()`. Otherwise `open` and `accept` refuse `Rng` | A record is created only when the RNG test has passed (line 665). Messages wait, they are not lost. Cost: while the RNG test fails, the outbox does not open, and a message that `Node::send` could still send directly waits |
| O-3 | Order of recovered frames against the node's boot RESYNC (rule (a), line 602: "after every boot ... before any other frame") | The platform hands `open`'s recovered frames to the carrier before the node's boot outputs. Rule (a) is read as ordering the frames sealed after the boot; a recovered frame was sealed before it and is the late copy of an earlier transmission | Both orders are safe against duplicates (section 5). The other order can lose a recovered message whose block needed its own RESYNC: the boot RESYNC moves the receiver past it (line 605). The oracle delivers in the chosen order |
| O-4 | Retransmitting a sealed frame while running | Not done: frames are emitted once by the seal and once per `open` until `carried` | No duplicate either way (line 581); without a receipt a timer only spends airtime and duty cycle |
| O-5 | End-to-end receipts and delivery status | Out of scope (section 11) | Nothing claims "delivered"; the display shows waiting, handed to the carrier, or not sent |
| O-6 | A session replaced, deleted, halted or found lost | `NotSent` with the body kept until `cancel`; never offered to another `th` | R7-37 (v); a message is never moved to a new pairing without the user |
| O-7 | A row of the region that does not load | `Unreadable`: kept, shown not sent, removed only by `cancel` | R7-20: nothing destroyed on a failed read; the next open tries again |
| O-8 | `accept` fails after the region may have changed (poisoned store: the create's global commit may already be durable, README M1-F13) | Return `Unknown { id }`; the outbox is poisoned until reboot; after the next `open`, `entries()` is the truth | The message is neither silently lost nor silently sent twice: the application sees the id and can cancel it |
| O-9 | Carrier eligibility before a second carrier exists | One defined bit, `MESH`; any other bit refused at accept; stored for Stage 1 | No entry can claim a carrier that no code checks |
| O-10 | A `cancel` interrupted by power | The entry may be found again at the next open; `cancel` returned an error, and the application cancels again | Same contract as the store (README "Failures while running") |
| O-11 | Seal commit refused with nothing written (not poisoned) | T2f: frames dropped, entry stays `Queued`, a later offer seals new frames | The dropped frames never reach the platform, so the next seal is the first copy on air |
| O-12 | The outbox's own heap scan | Not written: a heap scan needs a global allocator, and the `unsafe` exception of `CLAUDE.md` covers two named files only. Proposed in R7-C9 item 8 | No `unsafe` is added without a ruling |

## 9. API

### 9.1 The crate `cairn-delivery`

`#![no_std]` with `alloc`, `#![forbid(unsafe_code)]`, builds for `riscv32imac-unknown-none-elf` (R11). Dependencies, one README line each: `cairn-core` (path, `=0.0.0`: `Node`, `Output`, `CoreError`, `Profile`, `Fingerprint`), `cairn-store` (path: `Store`, `Medium`, `StoreError`), `cairn-primitives` (path: `CheckedEntropy`, `Entropy`), `zeroize` `=1.9.2` with `alloc` (already in the lock file; the same version the store uses). No new crate enters the dependency tree.

```rust
pub const MAX_ENTRIES: usize = cairn_store::MAX_SESSIONS; // 64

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
    pub capacity: usize,    // 1..=MAX_ENTRIES
    pub per_peer: usize,    // 1..=capacity
    pub max_body: usize,    // >= 1
    pub retry_base_ms: u64, // >= 1
    pub retry_max_ms: u64,  // >= retry_base_ms
}
impl OutboxConfig {
    /// capacity 32, per_peer 8, max_body = profile.max_frame - 21 - 33,
    /// retry_base_ms 1_000, retry_max_ms 3_600_000.
    pub fn new(profile: cairn_core::Profile) -> Self;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotSentReason { NoSession, Replaced, Halted, Lost, EpochLimit, TooLong, Unreadable }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryState { Queued, Sealed, NotSent(NotSentReason) }
// An Unreadable row is EntryState::NotSent(NotSentReason::Unreadable).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntryView {
    pub id: MessageId,
    pub seq: u64,                   // 0 for an Unreadable row
    pub peer: Option<Fingerprint>,  // None for an Unreadable row
    pub th: Option<[u8; 32]>,       // None for an Unreadable row
    pub carriers: Carriers,
    pub state: EntryState,
    pub waiting: bool,              // RAM
    pub attempts: u32,              // RAM, 0 after open
    pub next_retry_ms: Option<u64>, // RAM
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// Hand to the carrier in order. Call `carried(id)` once every frame of `id` has been taken.
    Carrier { id: MessageId, peer: Fingerprint, frame: Vec<u8> },
    /// A non-frame output of `Node::send` (a status), unchanged.
    Node(cairn_core::node::Output),
    Waiting { id: MessageId },
    NotSent { id: MessageId, reason: NotSentReason },
    Erased { id: MessageId },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pumped {
    pub events: Vec<Event>,
    /// An error of the outbox region during the pump; events before it stand.
    pub error: Option<DeliveryError>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeliveryError {
    Config,            // OutboxConfig out of range; nothing read or written
    Full,              // capacity reached; nothing written
    PeerFull,          // per_peer reached; nothing written
    BodyEmpty,
    BodyTooLong,
    Carrier,           // unknown carrier bit, or MESH missing
    NoSession,         // node.session_th(peer) is None
    Rng,               // the node does not lend its entropy (rng_ok false), or a draw was refused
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
    /// Boot or format the region (section 6), load every row (T10), and return the
    /// frames of every Sealed entry whose th is current (T6), in seq order. Writes only
    /// the store's own boot commits, a format, and the marker.
    pub fn open<NM: Medium, E: Entropy>(medium: M, node: &mut Node<NM, E>, config: OutboxConfig)
        -> Result<(Self, Vec<Event>), Refused<M>>;
    /// T1 / T1r.
    pub fn accept<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, peer: &Fingerprint,
        body: &[u8], carriers: Carriers) -> Result<MessageId, DeliveryError>;
    /// T2 to T5 and T7, at most one offer per peer.
    pub fn pump<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, now_ms: u64) -> Pumped;
    /// T8 / T12.
    pub fn carried<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, id: &MessageId)
        -> Result<(), DeliveryError>;
    /// T9 / T11.
    pub fn cancel<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, id: &MessageId)
        -> Result<(), DeliveryError>;
    /// Every row, in seq order (Unreadable rows first).
    pub fn entries(&self) -> Vec<EntryView>;
    /// The body of a Queued or NotSent entry (WrongState for Sealed and Unreadable).
    pub fn body(&self, id: &MessageId) -> Result<Body, DeliveryError>;
    pub fn poisoned(&self) -> Option<StoreError>;
    pub fn medium(&self) -> &M;
    pub fn medium_mut(&mut self) -> &mut M;
    pub fn into_medium(self) -> M;
}
```

Refusal order in `accept`: `Poisoned`, `Carrier`, `BodyEmpty`, `BodyTooLong`, `NoSession`, `Full`, `PeerFull`, `Rng`. In `carried` and `cancel`: `Poisoned`, `NotFound`, `WrongState`, `Rng`. `open` refuses `Config` before reading the medium.

### 9.2 The store trait it needs, and the one change to `cairn-core`

- **Store.** `cairn_store::Medium` for the region, unchanged, and `cairn_store::Store` as it is: `boot_keeping`, `format_keeping`, `table`, `secret_settings`, `commit_table`, `create_session`, `commit_session`, `delete_session`, `load_session`, `poisoned`, `medium`, `medium_mut`, `into_medium`. No change to `cairn-store`.
- **`cairn-core`, one method on `Node`** (the builder adds it):

  ```rust
  /// Lends the node's checked entropy source to a holder of messages (R7-37) for its own
  /// store. `CheckedEntropy::new` stays in `node.rs` alone (threat T7). `None` while
  /// `rng_ok()` is false. A `StoreError::Entropy` returned by `f` sets `rng_ok` false, as a
  /// refused draw does in `install_session`.
  pub fn with_holder_entropy<R>(
      &mut self,
      f: impl FnOnce(&mut CheckedEntropy<E>) -> Result<R, StoreError>,
  ) -> Option<Result<R, StoreError>>;
  ```

  The outbox draws its message ids through the same closure (a refused draw maps to `StoreError::Entropy`).

### 9.3 Manifests (protected; the controller authorises)

- New `crates/cairn-delivery/Cargo.toml`, workspace member through `crates/*`, `[lints] workspace = true`, with a `test-util` feature only if its own tests need `cairn_store::mem` (as `cairn-store`'s do).
- `conformance/Cargo.toml` `[dependencies]` gains `cairn-delivery = { path = "../crates/cairn-delivery" }`, and `conformance/Cargo.lock` is regenerated. Not added by this session.
- The bare-metal build (`Makefile`, `cargo build --workspace ... --target riscv32imac-unknown-none-elf`) then includes the crate; `scripts/check_baremetal_graph.py` and `scripts/check_entropy_sites.py` must stay green.

## 10. The oracle

`conformance/tests/c9.rs` (one-line wrappers, `conformance/README.md` layout rule) and `conformance/tests/c9/units.rs` (bodies). The M3 fixtures `conformance/tests/m3/support.rs` are reused read-only through `#[path]`, as C7 and M4b do, for the specification's constants (frame overhead, DATA_RK size, the cap) and for the epoch-0 key derivations that put a node's session at its cap through the codec (M3's `boot_at`). Inputs are arbitrary test values, not vectors.

**It does not compile until the crate exists and `conformance/Cargo.toml` names it** (section 9.3). Until then: `make verify` stays green (it builds named conformance targets only, and rustfmt does not resolve paths); `make conformance-done` stays green (every C9 unit is `pending`); `make conformance` with no milestone, which builds every target, fails to compile at `c9`. The builder's first step is the crate skeleton with the API of section 9.1; the oracle then compiles and its units fail on the skeleton's `todo`-free refusals.

Checked against a scratch prototype of this design (a copy of the repository outside the worktree, never committed; `stages/02_build/loop/c9/progress.md`): 10 of 10 units pass, and each of 16 hand mutants of the prototype is killed by at least one unit.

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
| `c9-ended-session-shows-not-sent-and-keeps-the-body` | R7-37 (v): a deleted session's entry becomes `NotSent(NoSession)`, a re-paired peer's `NotSent(Replaced)`; the body stays readable and is never offered to the new session; `cancel` erases it |
| `c9-a-region-that-is-not-an-outbox-is-refused` | `open` on a node's medium is `NotAnOutbox`, and the node then boots from that medium with its session intact |

## 11. Out of scope

- **Internet carrier and mailbox** (plan Stage 1, assessment section 3). `Carriers` reserves bits; the mailbox client, descriptors and fixed-size cells are `cairn-mailbox`.
- **End-to-end receipts, a message envelope and receiver deduplication.** Section 5 needs none of them. Receipts would be application control messages in DATA (decision of 2026-11-25 item 4, for mailbox descriptors), with v0.4.
- **Fragmenting a body larger than one frame**, and authenticated peer limits (U5).
- **Groups, multi-device, backup.** Out of Stage 0.
- **The receiving side.** Unchanged: `Node::on_carrier` commits before it delivers (line 579).
- **A display.** R7-37 (v)'s display duty is the application's; the outbox gives it `entries()` and the events.

## Proposed ruling R7-C9

**R7-C9 Where queued messages live, and how a message is sent once (adopts the U6 design; maintainer, owner-delegated, reversible).**

1. **Holder.** `cairn-delivery`'s `Outbox` is the holder of R7-37 for every message the application gives it. It keeps messages in storage that survives a power loss, so R7-37 (v)'s first branch applies: it may show a kept message as waiting after a reboot.
2. **Region.** The outbox keeps its entries in a flash region of its own, separate from the node's state store, and runs `cairn_store::Store` there unchanged. Specification §8 governs the node's state store only (line 619, line 623). The outbox region is not session state, so the frozen text is not edited and nothing is added to the node's records (line 634). The outbox's plaintext encodings (section 6 of `stages/00_design/output/u6_outbox_design.md`) are version `0x01` of the outbox format, behind the region marker `cairn-outbox`.
3. **Commit before asking the core (O1).** A body is offered to `Node::send` only from an entry whose create commit has returned; `accept` returns the message id only after it.
4. **Commit before release (O2).** A frame the core released for an entry is handed to the platform only after the commit that records the entry as sealed with those frames has returned. If that commit fails, the frames are dropped.
5. **Once to the core, then byte-identical.** The outbox offers an entry to the core only while it is queued. After the seal it re-releases the stored frames byte-identically, once per open, until the platform reports them carried, and never asks the core again for that entry. A resend is identified to the receiver by being the same frame (line 581, M2 line 613); no identifier is sent on air.
6. **Bounds.** At most `capacity` entries (at most 64) and `per_peer` per peer. A full outbox refuses with an explicit error and writes nothing; nothing accepted is evicted. Attempts and next retry are RAM state (precedent: line 606, reply limiter); the backoff doubles from `retry_base_ms` up to `retry_max_ms`, one hour by default; a wait on the cap counts no attempt.
7. **Erasure.** A body is stored only in a cold record of the region. It is unrecoverable from the region once the entry is sealed, cancelled or erased, by the destruction of the wrapping keys that open it (line 672, line 688). R10 is applied to message bodies.
8. **Entropy and heap.** `Node` lends its checked entropy source to the holder (new method `Node::with_holder_entropy`), only while its RNG test passes; `CheckedEntropy::new` stays in `node.rs` alone. A heap scan of the outbox needs an allocator; this ruling proposes that the `unsafe` exception of `CLAUDE.md` extend to one further host-only test file, `conformance/tests/c9_heap_scan.rs`, with the allocator copied verbatim from `conformance/tests/m2_heap_scan.rs`. That extension is the owner's to reverse, and the file is written only after it is recorded.
9. **Order after a boot.** The platform hands the frames `Outbox::open` returns to the carrier before the node's boot outputs (rule (a), line 602, read as ordering frames sealed after the boot).
10. **Not sent.** A message held for a session that is deleted, replaced (another `th`), halted or found lost is shown not sent and kept, with its body, until the application cancels it. It is never offered to another session.

**Cost.** Two flash regions and two key rings on the device, sized in Phase 3. One create, one seal and one erase commit per message on the outbox region, beside the core's commit: about three record programs and three key-slot programs more per message than today. While the node's RNG test fails, the outbox neither opens nor accepts. A message whose recovered frame comes too late for the receiver's window is lost, not duplicated. One new public method on `Node`.

**Reversal.** Drop the ruling and the crate. R7-37 (vi) applies again: `Node::send` returns the refusal and the application holds the message. Items 2 and 7 can be reversed alone by moving the entries into a store of another design, with the same section 5 obligations. Item 9 alone by delivering in the other order, at the liveness cost of section 8, O-3.

**Units.** The ten C9 units of section 10, oracle written before the code by a session that does not implement (`stages/02_build/loop/c9/`).

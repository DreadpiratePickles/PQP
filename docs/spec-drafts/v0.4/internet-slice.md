# Cairn wire specification v0.4, draft: the experimental internet slice (mailbox)

**Status: DRAFT, not frozen, not reviewed.** Proposed text for specification v0.4, written on 2026-11-28 by the Stage 1 design session of the P=QP plan (`docs/superpowers/plans/2026-11-25-p-eq-qp.md` section 4). Design note: `stages/00_design/output/s1_internet_slice_design.md`. Build plan: `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`. No human cryptographer has seen any of it. No code exists for it. It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md` (SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`), which is not edited, nor of the draft `docs/spec-drafts/v0.4/capabilities.md` (SHA-256 `a3df2a69cecc04a9c2d4373086245efdb844106c2773733e425308d7985cde73`), which is not edited either because the C8 oracle reads it. Every point where either text would change is listed in "Ruling proposals" below; none is adopted by this file.

**Experimental; do not rely on this for safety.** Alpha limits of this slice: text only, one device per person, no hosted backup, no push notifications, in-person pairing only, self-hosted relay only, nothing deployed.

"v0.3 line N" cites the frozen file; "C8 §7.8.x" cites the capabilities draft. Sizes of primitives are copied from v0.3 §2 (lines 34 to 51), which cites the primary sources; a size that v0.3 does not give is written "to be copied from <source>" and is not a number in this file. Policy values (lifetimes, intervals, quotas) are marked "Decision (v0.4 draft)" and are reversible; none is a cryptographic parameter.

## 0. What the slice is

Two devices that already hold a paired, ratcheting session (in person, v0.3 §6) exchange that session's §7 frames through a store-and-forward relay on the internet, as well as, or instead of, a LoRa carrier. The relay keeps fixed-size opaque cells in one-direction queues and deletes them when the recipient acknowledges. Nothing about the session changes: the same frames, the same keys, the same window, resync and ratchet rules. A session can therefore move between LoRa and the mailbox, in either direction, at any frame, with no re-pairing.

Layers, from the inside:

1. **The session** (v0.3 §7, §9; C8 §7.8; R7-C7). Unchanged, except the three core changes of section 1.
2. **The mailbox control channel** (section 2). Mailbox descriptors travel as application messages of type 0x02 inside DATA and DATA_RK ciphertext. No new frame type (ruling 4 of 2026-11-25).
3. **The cell envelope** (section 3). Each §7 frame is padded into one fixed-size cell and sealed under a key the recipient gave the sender in its descriptor. The relay sees only cells.
4. **The queue protocol** (section 4). Create, put, fetch, delete, close, destroy, between a client and a relay, inside the link.
5. **The link** (section 5). A one-way-authenticated, post-quantum hybrid handshake against the relay key pinned in the descriptor, then sealed records.
6. **Carrier choice and the outbox** (section 6, 7). Which carrier a frame goes on, and how `cairn-delivery` and the mailbox client commit.

## 1. Changes to the core

Three changes. Each is the smallest found; the design note gives the alternatives.

### 1.1 Application type 0x02, mailbox control (amends C8 §7.8.1)

C8 §7.8.1 reserves values 0x02 to 0xFF "for later control messages (for example mailbox descriptors)". This draft assigns one:

| Value | Name | Content | Receiver |
|---|---|---|---|
| 0x02 | mailbox control | "Frame: mailbox control message" (§2.1) | If this side's own capability statement has feature bit 0 set (§1.2): output it to the mailbox layer as `Control { peer, content }` after the §7.4 step 7 commit; never delivered to the user. Otherwise K-07, exactly as C8 says today |

The core checks only that the content is at least 1 byte (an empty one is K-01's sibling, row K-11 below); it does not parse it. The mailbox layer parses it (§2.2) and its refusals are the D-rows (§8.1). Because the core commits the entry's erasure before it outputs `Control`, a control message lost between that commit and the mailbox layer's own commit is not acknowledged and is sent again by its sender (§2.3, "owed"); nothing is delivered twice, because the descriptor rules are idempotent for an equal generation with equal fields.

**Sending.** A new sending interface `send_control(peer, content)` seals `0x02 || content` through the §9.2 SEND row (DATA, or DATA_RK where that row sends one), like a capability statement. It is a message frame for the send cap of v0.3 §7.6. Before any state changes it refuses:

- K-09 while the exchange gate (C8 §7.8.5) is shut;
- K-10 (new) when the peer's accepted statement has feature bit 0 clear, or this side's own statement has it clear;
- `BodyTooLong` when `1 + len(content)` exceeds B (C8 §7.8.4).

**New rows, for C8 §7.8.6.**

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| K-10 | §1.1 | Sender: `send_control` while either side's feature bit 0 is clear | Refuse the send | None |
| K-11 | §1.1 | Authentic application message of type 0x02 with empty content, own feature bit 0 set | Drop, count, show | Entry erased |

### 1.2 Feature bit 0 of the capability statement (amends C8 §7.8.2)

C8 §7.8.2 defines `features` (u16) with "none defined in this version", sent as zero and ignored on receipt. This draft defines:

| Bit | Name | Meaning |
|---|---|---|
| 0 (value 0x0001) | mailbox_control | This side accepts application type 0x02 (§1.1) |

Bits 1 to 15 stay reserved. "What a side states" (C8 §7.8.2) becomes: `features` bit 0 is set exactly when the node is configured with a mailbox layer. Turning it on or off is a change of a capability field, so C8's "Change" rule applies unchanged (generation + 1, owed, K-08 at 2^32 - 1). The statement version stays 0x01: an older build ignores the bit (C8 "a bit not understood is a capability not used"), never sends 0x02 to this side, and refuses a 0x02 it receives as K-07, loudly.

### 1.3 A receive disposition (no wire change)

The mailbox client must know whether a frame it fetched was finished with, so that it deletes the cell only after the receiver's commit (§4.6). The node's carrier entry point returns, besides its outputs, one disposition per frame:

| Disposition | When | Cell |
|---|---|---|
| `Accepted` | An entry opened the frame and the §7.4 step 7 commit returned (including a frame refused by a row that erases the entry: M-05, M-06, M-07, K-rows, which also commit) | Delete |
| `NoTag` | M-01 to M-03: no held entry matched, or the frame was refused before any lookup | Hold for a later pass of the same batch (§4.6), then delete |
| `Kept` | M-04 (every candidate failed AEAD; entries kept), K-04 | Delete (it cannot become valid: the envelope already authenticated it, so it is damaged or malicious) and count |
| `NotCommitted` | A commit failed (M-08, M-09 or a store error) | Do not delete; stop the batch; retry after the next boot or the store recovers |

**Assumption to verify:** that today every failed receive commit in `Node::on_carrier` is visible to the caller (as `Status::StoreError` or an error value), so that `NotCommitted` can be derived without guessing. If it is not, the disposition is a new return value of `on_carrier`, not a guess from its outputs.

**Also no wire change: one narrow draw for the mailbox layer.** The mailbox layer draws capabilities and queue secrets (§4.1) from the node's checked source, through one more narrow holder call beside the six of R7-C9 item 8 (a 32-byte draw that refuses while the RNG test has failed). No other entropy source exists on the node (TM-1).

### 1.4 What does not change

No frame type, frame size, key derivation, label of v0.3 §3, window, resync rule, ratchet rule, pairing flight, store record (v0.3 §8) or vector changes. R7-C7 (the late RESYNC) and R7-C8 (statements, the exchange gate) are used as they are; R7-C9 (the outbox) gains one carrier bit (§7). The v0.3 property that a duplicated or replayed frame finds no tag (v0.3 line 581, M-03) is what makes an at-least-once mailbox safe.

## 2. The mailbox control channel

### 2.1 Frame: mailbox control message

The content of an application message of type 0x02. Two kinds. Integers are big-endian (v0.3 §1).

#### Frame: mailbox control header

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 (§2.4) |
| kind | 1 | 0x01 DESCRIPTOR, 0x02 NONE |

Total: 2

#### Frame: DESCRIPTOR

"I receive mail for this session at this queue, from now on, at generation g."

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| kind | 1 | 0x01 |
| flags | 1 | Bit 0 `wants_ack`: the sender has not seen its own generation acknowledged. Bits 1 to 7 zero |
| generation | 4 | u32, this side's mailbox state generation, 1 to 2^32 - 1, per session; never reused with other fields |
| ack_generation | 4 | u32, the highest generation of the peer's mailbox state this side has accepted; 0 for none |
| not_before | 4 | u32 seconds since 1970-01-01T00:00:00Z; 0 means no lower bound is known |
| not_after | 4 | u32 seconds since 1970-01-01T00:00:00Z, larger than not_before; 0xFFFFFFFF means no upper bound is known |
| suite | 1 | Envelope and link suite, 0x01 (§2.4) |
| cell_len | 2 | u16, the length of every cell of this queue (§3) |
| relay_key_hash | 32 | `SHA-256("cairn/v1/mbx/relay-key" \|\| LP(relay_ek))`, the pin of the relay's static key (§5.1) |
| send_id | 16 | The queue's send identifier, assigned by the relay (§4.2) |
| queue_secret | 32 | Random, drawn by this side; the sender derives the send capability and the envelope keys from it (§3.1) |
| addr_kind | 1 | 0x01 IPv4, 0x02 IPv6, 0x03 DNS name |
| addr | variable | addr_kind 0x01: 4-byte address then u16 port (6 bytes). 0x02: 16-byte address then u16 port (18 bytes). 0x03: u8 n (1 to 253), n bytes of name, u16 port (n + 3 bytes) |

Total: 103 plus addr (109 for IPv4, 121 for IPv6, 106 + n for a name)

Arithmetic: 1 + 1 + 1 + 4 + 4 + 4 + 4 + 1 + 2 + 32 + 16 + 32 + 1 = 103.

**Fit.** With its application type byte a DESCRIPTOR is 110 (IPv4), 122 (IPv6) or 107 + n (name) bytes of body. The C8 floor of `max_body` is 128 (C8 §7.8.3), so an IPv4 or IPv6 descriptor, and a name of at most 21 bytes, fits every session that can carry a valid statement. A longer name fits only a session whose B allows it (C8 §7.8.4); otherwise `send_control` refuses `BodyTooLong` and the mailbox layer shows D-09 (§8.1). Time fields are u32 seconds and run until the year 2106.

#### Frame: NONE

"At generation g, I receive no mail for this session." Used at session creation and to withdraw a mailbox.

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| kind | 1 | 0x02 |
| flags | 1 | Bit 0 `wants_ack`. Bits 1 to 7 zero |
| generation | 4 | u32, as in DESCRIPTOR |
| ack_generation | 4 | u32, as in DESCRIPTOR |

Total: 11

### 2.2 Checks, in this order

The first that fails decides the row (§8.1).

1. Content shorter than 2 bytes: D-01.
2. `version` not one this side implements: D-02, whatever the length.
3. `kind` not 0x01 or 0x02: D-01.
4. Length not the kind's Total (for DESCRIPTOR, the Total for its `addr_kind`; an unknown `addr_kind` is D-01): D-01.
5. A flag bit 1 to 7 set: D-01.
6. `generation` is 0: D-01.
7. DESCRIPTOR only: `suite` not one this side implements: D-02. `not_after <= not_before`: D-01. `cell_len < 30 + 182` (30: §3.2 overhead; 182: the floor `max_frame`, C8 §7.8.3): D-01. A port of 0: D-01. A name (kind 0x03) with a byte outside `a-z`, `0-9`, `-` and `.`, a label longer than 63 bytes, an empty label or a leading or trailing `-` in a label: D-01.

A message that passes is **valid**.

### 2.3 State, sending and accepting

The rules are those of the capability statement (C8 §7.8.5), applied to a second, independent generation counter per session. Where this section is silent, C8 §7.8.5 applies with "statement" read as "mailbox state message" and K-01, K-02, K-03, K-06, K-08 read as D-01, D-02, D-03, D-05, D-06.

- **State, per session** (stored in the mailbox region, §7.4, not in the core's hot record): own mailbox generation and own state (NONE, or DESCRIPTOR with its fields); the peer's accepted generation (0 for none) and state; `acked`, the highest own generation the peer has acknowledged. The own state is **owed** while `acked` is below the own generation.
- **Creation.** When the mailbox layer first sees a session (a new pairing, or the first boot of a build with the mailbox layer), its own state is NONE at generation 1, owed. The peer's accepted generation is 0, which the sender reads as NONE.
- **Change.** A new own state (a new DESCRIPTOR after a queue is created or rotated, or NONE to withdraw) takes generation + 1, is committed in the mailbox region before any frame carrying it is released (§7.5), and is owed. At 2^32 - 1 nothing new is stated (D-06).
- **Sending.** The mailbox layer sends an owed own state with `send_control` at its periodic poll, as soon as `send_control` does not refuse; again, as a new frame with the same generation and fields, while owed, no more often than the resend interval (§2.4) since the previous one, held in RAM and restarted at boot; and at the next poll, whatever the interval, after accepting a peer state with `wants_ack` set. The frame goes on every carrier the platform has for the peer, and on the open pairing link while §12 framing is in force there (v0.3 line 258), as C8 §7.8.5 says for statements: two devices left connected after the ceremony exchange mailbox state over the lossless link in the first polls after the statements.
- **Accepting.** On a valid message (generation g, state, acknowledgement a), in this order:
  1. **Own rollback.** If a is above the own generation, this side's mailbox region went back: if a is 2^32 - 1, D-06 and nothing changes; otherwise the own generation becomes a + 1 with the current own state, owed, sent at the next poll whatever the interval; show D-05 once; set `acked` to a.
  2. **Order.** If g is below the accepted generation, or equal with different fields: D-03, nothing taken.
  3. Otherwise, if g is above the accepted generation, store g and the state; raise `acked` to a if a is larger and not above the own generation. An equal generation with identical fields is a resend and changes nothing.
  4. Commit the mailbox region (§7.5) before anything is acted on or acknowledged.
- **The sender never goes back.** A party puts cells only into the queue of the peer's highest accepted generation, and only if that state is DESCRIPTOR. It never uses a queue of a lower generation, even if a frame carrying an older descriptor is accepted late (from a skipped key or a second carrier): that frame is D-03. If the peer's accepted state is NONE, it puts nothing.

### 2.4 Constants

| Constant | Value | Source |
|---|---|---|
| Mailbox control version | 0x01 | Decision (v0.4 draft): first version |
| Kind DESCRIPTOR, NONE | 0x01, 0x02 | Decision (v0.4 draft) |
| Suite | 0x01: link of §5 (X-Wing twice, generic combiner, AES-256-GCM-SIV), envelope of §3 (AES-256-GCM-SIV, HMAC-SHA-256) | Decision (v0.4 draft). The X-Wing draft that suite 0x01 means is the one v0.3 line 107 pins (draft 11); plan unit U8 checks that the pinned library matches it |
| Resend interval | 60000 ms, doubling after each resend up to 3600000 ms | Decision (v0.4 draft): the same as C8 §7.8.3 |
| Overhead of a cell | 30 bytes: nonce 12, length 2, AEAD tag 16 | Nonce and tag: AES-256-GCM-SIV, v0.3 line 48 (RFC 8452). Length: §3.2 |
| Smallest cell_len | 212 = 30 + 182 | §3.2 overhead plus the C8 floor `max_frame` (C8 §7.8.3) |

## 3. The cell envelope

### 3.1 Keys

From the 32-byte `queue_secret` of a DESCRIPTOR, both parties derive three 32-byte values, each `Expand(queue_secret, info, 32)` (Expand of v0.3 §1, HKDF-SHA-256), with `info` the label in the second column:

| Value | info |
|---|---|
| `send_cap` | `cairn/v1/mbx/send-cap` |
| `k_env` | `cairn/v1/mbx/envelope` |
| `k_nonce` | `cairn/v1/mbx/cell-nonce` |

The relay is given only `send_verifier = SHA-256("cairn/v1/mbx/cap-verifier" || send_cap)` (§4.2). The recipient also holds a receive capability `recv_cap`, 32 bytes drawn independently and never sent to the peer; the relay holds `recv_verifier = SHA-256("cairn/v1/mbx/cap-verifier" || recv_cap)`. A holder of the descriptor can therefore put into the queue and seal cells for it, but cannot fetch, delete, close or destroy it.

The new labels are listed in "Ruling proposals", item P1.

### 3.2 Frame: cell

What the relay stores. Exactly `cell_len` bytes, the value in the DESCRIPTOR.

| Field | Bytes | Description |
|---|---|---|
| nonce | 12 | `HMAC(k_nonce, LP(frame))`, first 12 bytes |
| ciphertext | variable | `cell_len - 28` bytes: AEAD-Seal(k_env, nonce, AAD, plaintext) without its tag |
| aead_tag | 16 | AES-256-GCM-SIV tag |

Total: 28 plus the ciphertext, `cell_len` in all

`AAD = "cairn/v1/mbx/cell" || u32(generation) || u16(cell_len)`, where generation is the DESCRIPTOR's. Keys differ per queue already; the AAD also binds a cell to its generation, so a relay cannot replay a cell of one queue into another queue that happens to share a `queue_secret` (which no honest party produces).

#### Frame: cell plaintext

| Field | Bytes | Description |
|---|---|---|
| frame_len | 2 | u16, length of the §7 frame |
| frame | variable | one §7 frame, 21 to `cell_len - 30` bytes |
| padding | variable | zero bytes to `cell_len - 28` in all |

Total: 2 plus the frame and the padding

**Deterministic.** The nonce is a function of the frame, so the same frame sealed twice into the same queue gives the same cell, byte for byte. This is deliberate: the outbox re-releases a frame byte-identically after a power loss (R7-C9 item 5), a capped sender retransmits its RESYNC byte-identically (v0.3 §7.6), and both then produce a cell the relay already holds, which it stores once (§4.3). Two different frames never share a cell. What the relay learns from it: that a put repeats an earlier one (design note, threat model). Whether a nonce derived from the plaintext under AES-256-GCM-SIV is acceptable here is a question for the cryptographer.

### 3.3 Sealing and opening

- **Seal.** The sender seals a frame into the queue of the peer's highest accepted DESCRIPTOR only if `len(frame) <= cell_len - 30`. A longer frame is never put into that queue; it goes by another carrier or waits (§6.2).
- **Open, in this order** (rows §8.2): a cell whose length is not the queue's `cell_len`: E-01. AEAD-Open fails: E-02. `frame_len < 21` or `frame_len > cell_len - 30`: E-03. A padding byte that is not zero: E-03. Otherwise the frame goes to the core's carrier entry point (§1.3).

## 4. The queue protocol

Between a client (the mailbox layer of a node) and a relay, as requests and responses inside the link of section 5. Every request has exactly one response. A relay acts on a request only after the link record carrying it authenticated.

### 4.1 What a recipient draws and commits before it asks

Before CREATE, the recipient draws `recv_cap` and `queue_secret` (32 bytes each, through the node's checked source, §1.3) and commits them in the mailbox region with the queue in state `Creating` (§7.4). A power loss after that commit and before the response is recovered by sending the same CREATE again: CREATE is idempotent on `recv_verifier` (§4.3). The relay never sees `queue_secret`.

### 4.2 Requests

The first byte of a request is its operation.

#### Frame: CREATE

| Field | Bytes | Description |
|---|---|---|
| op | 1 | 0x01 |
| recv_verifier | 32 | `SHA-256("cairn/v1/mbx/cap-verifier" \|\| recv_cap)` |
| send_verifier | 32 | `SHA-256("cairn/v1/mbx/cap-verifier" \|\| send_cap)` |
| cell_len | 2 | u16, at least 212 |
| quota_cells | 2 | u16, the most cells the queue may hold, 1 or more |
| retention_s | 4 | u32, how long a stored cell is kept, seconds |
| lifetime_s | 4 | u32, how long the queue accepts PUT, seconds |
| token_len | 1 | 0 to 64 |
| token | variable | An operator's creation token, or empty (owner question: open or gated creation) |

Total: 78 plus the token

#### Frame: PUT

| Field | Bytes | Description |
|---|---|---|
| op | 1 | 0x02 |
| send_id | 16 | From the DESCRIPTOR |
| send_cap | 32 | §3.1 |
| cell | variable | Exactly the queue's `cell_len` bytes |

Total: 49 plus the cell

#### Frame: FETCH

| Field | Bytes | Description |
|---|---|---|
| op | 1 | 0x03 |
| recv_id | 16 | From CREATED |
| recv_cap | 32 | §3.1 |
| max_cells | 1 | 1 to 16 |

Total: 50

#### Frame: DELETE

| Field | Bytes | Description |
|---|---|---|
| op | 1 | 0x04 |
| recv_id | 16 | |
| recv_cap | 32 | |
| count | 1 | 1 to 16 |
| seqs | 8 x count | u64 sequence numbers from CELLS |

Total: 50 plus 8 per sequence number

#### Frame: CLOSE and DESTROY

| Field | Bytes | Description |
|---|---|---|
| op | 1 | 0x05 CLOSE (refuse every later PUT; FETCH and DELETE still work), 0x06 DESTROY (erase the queue and every cell) |
| recv_id | 16 | |
| recv_cap | 32 | |

Total: 49

Any other first byte, or a length other than the Total, is answered SIZE (§4.4) and changes nothing.

### 4.3 What the relay does

- **CREATE.** If a queue with this `recv_verifier` exists and every other field is equal, answer CREATED with its identifiers again (idempotent). If it exists with any field different: CONFLICT. Otherwise, if the relay's policy refuses (token, limits, rate): REFUSED. Otherwise draw `recv_id` and `send_id`, 16 bytes each, independently and uniformly, store the queue, and answer CREATED only after the store has committed. The relay may lower `quota_cells`, `retention_s` and `lifetime_s` to its own limits and says so in CREATED; it never raises them.
- **PUT.** Look the queue up by `send_id` and compare `SHA-256("cairn/v1/mbx/cap-verifier" || send_cap)` with its `send_verifier` in constant time. Unknown, mismatched, closed, or past its lifetime: NOQUEUE (one answer for all four, so a holder of a wrong or old capability learns nothing about which). A cell of the wrong length: SIZE. If a cell with the same SHA-256 digest is stored in this queue: STORED with `dup` = 1, nothing stored. If the queue holds `quota_cells` cells: QUOTA, nothing stored, nothing evicted. Otherwise assign the next sequence number (u64, from 1, strictly increasing, never reused in the queue's life), store the cell with its arrival time, and answer STORED with `dup` = 0 only after the store has committed (commit before acknowledge).
- **FETCH.** By `recv_id` and `recv_cap` (constant time); unknown or mismatched: NOQUEUE. A queue past its lifetime still answers FETCH and DELETE until its last cell is deleted or expires. Answer CELLS with the stored cells of lowest sequence number, at most `max_cells` and at most what fits the record limit (§5.3), in increasing order. FETCH changes nothing: the same request again returns the same cells until they are deleted.
- **DELETE.** Erase the named cells; a sequence number that is not stored is ignored. Answer DONE with the number erased, after the store has committed.
- **CLOSE.** Mark the queue closed for PUT; idempotent; DONE after commit.
- **DESTROY.** Erase the queue and its cells; idempotent (an unknown queue with a mismatched capability is NOQUEUE; the client treats NOQUEUE after its own DESTROY as done).
- **Retention.** A cell older than `retention_s` is erased. The relay counts the cells it erased this way since the last CELLS it sent for the queue and reports the count in the next CELLS (`expired`), then resets it. It never erases a cell for room.
- **Order.** The relay keeps cells in sequence order and returns them so. A client MUST NOT rely on it (§4.6).

### 4.4 Responses

The first byte of a response is its status.

| Status | Name | Following fields | Bytes in all |
|---|---|---|---|
| 0x81 | CREATED | recv_id 16, send_id 16, cell_len u16, quota_cells u16, retention_s u32, lifetime_s u32 (as granted), remaining_s u32 (lifetime left) | 49 |
| 0x82 | STORED | dup u8 (0 or 1) | 2 |
| 0x83 | CELLS | remaining_s u32, expired u32, count u8 (0 to max_cells), then count times (seq u64, cell) | 10 + count x (8 + cell_len) |
| 0x84 | DONE | n u8 | 2 |
| 0xE1 | NOQUEUE | none | 1 |
| 0xE2 | QUOTA | none | 1 |
| 0xE3 | SIZE | none | 1 |
| 0xE4 | RATE | retry_after_s u32 | 5 |
| 0xE5 | REFUSED | none | 1 |
| 0xE6 | CONFLICT | none | 1 |
| 0xE7 | BUSY | none (the relay's store failed; nothing changed) | 1 |

CREATED arithmetic: 1 + 16 + 16 + 2 + 2 + 4 + 4 + 4 = 49.

### 4.5 Quota, retention, lifetime

Decision (v0.4 draft), reversible; policy, not protocol. A client asks for `lifetime_s` 30 days, `retention_s` 14 days and `quota_cells` 1024; the relay may grant less. A queue accepts PUT for its lifetime; a stored cell stays for its retention, also after the lifetime ended, so an expired descriptor stops new writes and loses nothing already stored. Retention is the one way a stored cell is lost without being fetched, and the recipient is told (`expired`, Q-07). The numbers for a deployed relay are the owner's (design note, owner question 3).

### 4.6 Fetching and acknowledging

The recipient's mailbox layer, for one of its queues:

1. FETCH. Check the response (Q-01, Q-06).
2. Open every cell (§3.3). A cell refused by an E-row is marked for deletion.
3. Give the frames to the core in increasing sequence order, one per call, and record each disposition (§1.3). `NotCommitted`: stop; delete nothing of this batch that is not yet `Accepted` or E-refused; retry later.
4. **Passes.** While the last pass made at least one frame `Accepted`, give the core again, in sequence order, every frame of this batch whose disposition is `NoTag`. A frame that a reordering put ahead of its block (beyond the two-block look-ahead, v0.3 §7.5) is accepted in a later pass once the earlier frames of the batch have moved the window. The passes end after at most `count` rounds; a pass that finds no tag costs no AEAD trial (v0.3 §7.4 step 3).
5. DELETE every cell of the batch whose frame is `Accepted`, `NoTag` after the last pass, `Kept`, or E-refused. A `NoTag` frame after the last pass is a duplicate, a replay, or a frame further out of order than the batch can repair; deleting it loses nothing the session could still accept from this batch.
6. FETCH again until CELLS returns 0 cells.

A power loss between step 3 and step 5 loses no message: the cells are fetched again, every frame already accepted finds no tag (M-03), and they are deleted then. The core's commit before release (v0.3 §7.4 step 7) is the commit that matters; the mailbox layer commits nothing here.

**Acknowledgement means deletion, and nothing else.** The relay deletes a cell only on DELETE from the holder of `recv_cap`. FETCH never deletes.

## 5. The link

The queue protocol runs only inside this link. The link protects the requests (capabilities, identifiers, cells) from the network; the relay is authenticated by its static key, pinned in the DESCRIPTOR; the client is not authenticated (it presents capabilities per request).

### 5.1 The relay key

The relay holds one static X-Wing key pair: `relay_ek` (1216 bytes, v0.3 line 34) and its 32-byte seed. `relay_key_hash = SHA-256("cairn/v1/mbx/relay-key" || LP(relay_ek))`. The client obtains `relay_ek` once per relay with KEY_REQUEST (unauthenticated) and accepts it only if its hash equals the DESCRIPTOR's (or the recipient's own configuration's) `relay_key_hash`; it may keep it.

### 5.2 Handshake

On a reliable, ordered byte stream (§5.3). `XWing.*` as in v0.3 §4.1, unchanged.

#### Frame: KEY_REQUEST (client to relay, before the handshake)

| Field | Bytes | Description |
|---|---|---|
| msg | 1 | 0x10 |
| version | 1 | 0x01 |

Total: 2

#### Frame: KEY (relay to client)

| Field | Bytes | Description |
|---|---|---|
| msg | 1 | 0x11 |
| suite | 1 | 0x01 |
| relay_ek | 1216 | X-Wing encapsulation key (v0.3 line 34) |

Total: 1218

A relay closes the stream after KEY. The client checks the hash (L-01) and opens a new stream for the handshake.

#### Frame: HELLO (client to relay)

| Field | Bytes | Description |
|---|---|---|
| msg | 1 | 0x12 |
| version | 1 | 0x01 |
| suite | 1 | 0x01 |
| relay_key_hash | 32 | The pin the client expects |
| epk_c | 1216 | A fresh X-Wing encapsulation key of the client, for this link only |
| ct_s | 1120 | `XWing.Encapsulate(relay_ek)` ciphertext (v0.3 line 36) |

Total: 2371

#### Frame: HELLO_R (relay to client)

| Field | Bytes | Description |
|---|---|---|
| msg | 1 | 0x13 |
| ct_e | 1120 | `XWing.Encapsulate(epk_c)` ciphertext |
| confirm_r | 32 | Below |

Total: 1153

Arithmetic: HELLO 1 + 1 + 1 + 32 + 1216 + 1120 = 2371; HELLO_R 1 + 1120 + 32 = 1153.

```
ss_s     = shared secret of ct_s     (client: from Encapsulate; relay: XWing.Decapsulate(seed, ct_s))
ss_e     = shared secret of ct_e     (relay: from Encapsulate; client: XWing.Decapsulate(esk_c, ct_e))
th_link  = SHA-256("cairn/v1/mbx/link/transcript" || LP(HELLO) || LP(ct_e))
K_link   = Combine("cairn/v1/mbx/link", 0x01, relay_key_hash, SHA-256(epk_c), th_link, ctx = u8(0x01),
                   [("xwing-relay", ss_s, ct_s, relay_ek), ("xwing-eph", ss_e, ct_e, epk_c)])
k_c2r    = Expand(K_link, "cairn/v1/mbx/link/c2r", 32)
k_r2c    = Expand(K_link, "cairn/v1/mbx/link/r2c", 32)
k_conf   = Expand(K_link, "cairn/v1/mbx/link/confirm-key", 32)
confirm_r = HMAC(k_conf, "cairn/v1/mbx/link/confirm-r" || th_link)
```

`Combine` is v0.3 §4.2, unchanged; in this call its two fingerprint inputs carry `relay_key_hash` and the hash of the client's ephemeral key (they are LP fields of the IKM, so any 32-byte values are encoded unambiguously), and both components carry their full ciphertext and encapsulation key, as v0.3 line 107 requires wherever an X-Wing secret enters a Cairn key. The relay checks `relay_key_hash` against its own key before decapsulating (L-05 on mismatch), and the version and suite (L-05). The client compares `confirm_r` in constant time (L-02); a match shows that the far end decapsulated `ct_s`, so it holds the pinned key's seed. The client erases `esk_c`, `ss_s`, `ss_e`, `K_link` and `k_conf` once `k_c2r` and `k_r2c` are derived and `confirm_r` is checked; the relay erases its copies after sending HELLO_R. The relay draws `ct_e`'s encapsulation randomness from its own source; the client draws `epk_c` and `ct_s`'s from the node's checked source.

Why two encapsulations: `ss_s` authenticates the relay and protects the link against a recorder; `ss_e` keeps a recorded link secret if the relay's static seed is stolen later. Neither is a signature.

### 5.3 Records

After HELLO_R, every message on the stream is a record.

#### Frame: link stream message

| Field | Bytes | Description |
|---|---|---|
| length | 4 | u32 length of what follows, 1 to 1048576 |
| body | variable | KEY_REQUEST, KEY, HELLO or HELLO_R before the handshake; a record after it |

Total: 4

#### Frame: link record

| Field | Bytes | Description |
|---|---|---|
| msg | 1 | 0x14 |
| ciphertext | variable | AEAD-Seal(k_dir, nonce, AAD, request or response) |

Total: 1

`k_dir` is `k_c2r` for client records and `k_r2c` for relay records. `nonce = u32(0) || u64(counter)`, the counter starting at 0 in each direction and rising by one per record; it is not sent. `AAD = u8(0x14) || u32(length)`. A party closes the link before its counter reaches 2^32 (Decision (v0.4 draft)); a new link is a new handshake. Records are strictly request then response; a client sends its next request only after the response to the previous one.

The record limit of 1048576 bytes (2^20, Decision (v0.4 draft)) bounds a CELLS response: the relay returns no more cells than fit, so the client must accept any count from 0 to `max_cells`. At the largest `cell_len` (65535), 16 cells do not fit (10 + 16 x 65543 = 1048698, plus the record's 17 bytes of overhead) and the relay returns at most 15 (10 + 15 x 65543 = 983155).

### 5.4 Connections

Decision (v0.4 draft), reversible: a client uses one link per queue operation batch (all requests for one queue, then close), so the relay cannot link two queues by the link they share. It can still link them by IP address and timing (design note). A relay closes an idle link after a time of its choosing. Neither side keeps anything of a link after it closes, except the client's cached `relay_ek`.

An outer transport (TLS, a proxy, Tor) may wrap the stream. It counts for nothing in any claim of this draft.

## 6. Carriers

### 6.1 The mailbox carrier profile (new §12 row, ruling proposal P3)

| Carrier | Largest Cairn frame | Port or type | Chunk payload P | Allowances (§10.5) | Pacing and burst |
|---|---|---|---|---|---|
| Mailbox (internet, store and forward) | `cell_len - 30` of the receiving side's current DESCRIPTOR; not a fixed number in this draft | Not applicable | `min(249, max_frame - 27)` (249: v0.3 §11 chunk header maximum) | Not set until §10 is built (M5); a reliable carrier may need no parity | No airtime. The relay's RATE answer governs; a capped sender's retransmission is one per `capped_resync_gap_ms` (60 s, `NodeConfig`), and a byte-identical one is stored once (§3.2) |

**The 249-byte LoRa chunk is not carried over.** Nothing on the mailbox is sized by 249: not cells, not user bodies. 249 stays only where frozen §11 puts it, as the largest chunk payload of a §11 object, and only matters when the Braid is built. In this slice a user message is one frame, at most `B - 1` bytes (C8 §7.8.4); there is no application fragmentation.

**What must be measured before `cell_len` is fixed for a deployment** (none of these is known in the repository): the distribution of frame lengths in text use after R7-C8's envelope; relay storage and bandwidth per cell at an expected number of queues and messages a day; the bytes and battery a phone spends per FETCH, and how often it may poll in the background on each mobile platform; whether one cell length per relay leaks less than one per queue (it does in principle; by how much depends on the number of users); and the latency budget for a full CELLS response on a mobile link. Tests use more than one value of `cell_len`, at least the smallest (212), and none of them is a protocol constant.

### 6.2 Which frame goes where

- **One size for all of a session's carriers.** A party states, in its capability statement, the smallest `max_frame` (and body and chunk payload) of the carriers on which it receives for that session: its own §12 profile, and `cell_len - 30` of its own current DESCRIPTOR if it has one. A side that receives on LoRa and the mailbox therefore states its LoRa limits, and every frame the peer seals fits both. This is the C8 rule ("a sender obeys the peer's statement") with one more input; the outbox's byte-identical re-release then never meets a frame too large for the carrier that is up. The cost: a session that may use LoRa sends LoRa-sized bodies over the internet too. Per-carrier statements are an open question (design note).
- **Any frame on any carrier the peer receives on.** A frame may go by the mailbox if the peer's highest accepted state is a DESCRIPTOR that the sender may use (not NONE; `not_before` not later than the sender's clock, if it has one; `not_after` not earlier; not marked unusable by Q-02) and the frame fits its cell; by LoRa if the node has a LoRa carrier; or both. A copy on a second carrier finds no tag (M-03). Default (Decision (v0.4 draft)): the mailbox when it is usable and the link is up, LoRa otherwise; boot RESYNCs on every carrier. A sender cannot tell which copy arrived: v0.3 has no per-message receipt.
- **Reordering across carriers** is what R7-C7 and the two-block look-ahead absorb (v0.3 §7.5, §7.6). Beyond them, rule (b) and rule (g) RESYNCs recover later frames; an overtaken user frame outside every window is lost, never delivered twice.
- **A device without a wall clock** (a LoRa node) states `not_before = 0` and `not_after = 0xFFFFFFFF` in its own descriptors and, as a sender, ignores those fields; it learns about expiry from the relay (NOQUEUE, `remaining_s`).

### 6.3 Rotation, with a bounded overlap

A recipient B rotates a queue when CELLS or CREATED reports `remaining_s` below the rotation margin, when it moves to another relay, when it withdraws, or when its user asks. At most two receive queues exist per session at any time: the current one and one closing.

1. Draw new `recv_cap` and `queue_secret`; commit the new queue `Creating` (§4.1).
2. CREATE on the chosen relay; on CREATED commit the queue `Live` and the own mailbox state DESCRIPTOR at generation + 1, owed, in one commit. The old queue becomes `Overlap` in the same commit. If a queue is already in `Overlap`, B does not start a rotation until that one is destroyed; a forced rotation (Q-05) closes it first.
3. Send the new state (§2.3). Keep fetching both queues.
4. When the peer acknowledges the new generation, or when the overlap bound has passed since step 2, whichever is first: CLOSE the old queue, commit `Closing`.
5. Fetch the old queue until CELLS returns 0 cells after the CLOSE answered DONE; commit `Destroying`.
6. DESTROY; on DONE or NOQUEUE erase the old queue's capabilities and secret from the region and commit.

No cell the relay accepted is lost by a rotation: every PUT after CLOSE is refused (NOQUEUE) and its frames stay with the sender (§7.2), and every cell stored before CLOSE is fetched in step 5. A sender that never learns the new descriptor keeps its frames until it does, or sends them by LoRa, or the outbox's not-sent retention ends them (R7-C9 item 7), shown. Decision (v0.4 draft): rotation margin 7 days; overlap bound 72 hours (the outbox's default not-sent retention); both reversible.

## 7. The outbox, the mailbox layer and commits

### 7.1 One more carrier bit

`cairn-delivery`'s `Carriers` gains `MAILBOX = 0x02` beside `MESH = 0x01` (R7-C9 O-9 refuses unknown bits today, so this is a change to its accept rule). An entry may be eligible for either or both. Eligibility is a user or policy choice (for example "never over the internet for this contact"); size is not a reason, because of §6.2.

### 7.2 "Carried" on the mailbox

The platform reports an entry carried (`Outbox::carried`) once one eligible carrier has taken all of its frames. For the mailbox, a frame is taken when its PUT was answered STORED (with `dup` 0 or 1). NOQUEUE, QUOTA, RATE, BUSY, a link failure or no usable descriptor leaves it not taken.

**Assumption to verify:** R7-C9 item 5 says the outbox re-releases a sealed entry's frames "once per open". A frame not taken must then be held by the mailbox layer in RAM and retried until taken, or until the next boot re-releases it. If the outbox offers no way to ask for the frames again without a boot, the plan adds a read-only call that returns a sealed, not carried entry's stored frames (no state change, no core call).

Frames that do not come from the outbox (RESYNC, capability statements, mailbox control) are put once, retried from RAM with the outbox's backoff, and never tracked as carried; the core's own retransmission rules cover their loss.

### 7.3 Receiving from two carriers

Both carriers feed the same carrier entry point of the same node. Nothing else is needed: the core recognises at most one copy of each frame.

### 7.4 What the mailbox layer stores

In a flash region of its own, through an unchanged `cairn_store::Store`, beside the outbox's region and separate from the node's state store, as R7-C9 item 2 does for the outbox (so v0.3 §8 is not amended). Region marker `cairn-mailbox`, format version 0x01, strict: a record this build cannot read makes that session's mailbox state unavailable (kept, shown, retried at the next boot), never reset to generation 1, which would reuse generations the peer has accepted (D-03 at the peer, then D-05 here, but only after a round trip).

#### Frame: mailbox session record (plaintext inside a store record)

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| peer_fp | 32 | The session's peer fingerprint (v0.3 §5) |
| th | 32 | The session's transcript hash, so a record is never applied to another session of the same peer |
| own_gen | 4 | u32 |
| acked | 4 | u32 |
| peer_gen | 4 | u32; 0 for none |
| peer_state | 1 + n | 0x00 none yet (n = 0); 0x02 NONE (n = 0); 0x01 DESCRIPTOR, followed by the DESCRIPTOR's fields from `not_before` through `addr` (n = 92 plus the addr bytes) |
| queue_count | 1 | 0, 1 or 2 |
| queues | variable | queue_count times "Frame: mailbox queue entry" |

Total: 78 plus peer_state and queues

Arithmetic: 1 + 32 + 32 + 4 + 4 + 4 + 1 = 78 with `peer_state` counted as its first byte only; a DESCRIPTOR peer state adds the DESCRIPTOR's fields from `not_before` through `addr` (4 + 4 + 1 + 2 + 32 + 16 + 32 + 1 = 92 bytes, plus the addr bytes).

#### Frame: mailbox queue entry

| Field | Bytes | Description |
|---|---|---|
| generation | 4 | u32, the own mailbox generation that announced it (0 while `Creating`) |
| state | 1 | 0x01 Creating, 0x02 Live, 0x03 Overlap, 0x04 Closing, 0x05 Destroying |
| recv_cap | 32 | Secret |
| queue_secret | 32 | Secret |
| recv_id | 16 | Zero while Creating |
| send_id | 16 | Zero while Creating |
| requested | 12 | cell_len u16, quota_cells u16, retention_s u32, lifetime_s u32, as sent in CREATE |
| relay_key_hash | 32 | |
| addr_kind, addr | 1 + variable | As in DESCRIPTOR |

Total: 146 plus addr

Arithmetic: 4 + 1 + 32 + 32 + 16 + 16 + 12 + 32 + 1 (addr_kind) = 146. A unit test asserts the encoded length from the field list.

The own DESCRIPTOR is not stored separately: it is the `Live` queue's fields with `own_gen`. NONE is "no Live queue". RAM only: resend intervals, the "answer owed" mark, Q-row "shown" marks, a descriptor marked unusable by Q-02 (cleared at boot: the next PUT finds out again), the RAM send queue of §7.2, backoff timers.

**Exposure.** The region holds `recv_cap` and `queue_secret` of up to two queues per session and the peer's `queue_secret`. A holder of the device can read them (as P10 says for outbox bodies): with them it can fetch, delete and read the envelope of the device's queued cells and put cells into the peer's queue; it cannot open the §7 frames inside without the session's keys, which the same device holds. Rotation is the remedy after a suspected seizure.

### 7.5 Commit points

Every one of these commits returns before the next step's side effect. A power loss at any of them leaves a state from which the next boot continues with no loss, no duplicate delivery and no reuse of a counter, generation, capability or key.

| Point | Commit | Before |
|---|---|---|
| M1 | Queue `Creating` with fresh `recv_cap`, `queue_secret` | CREATE is sent |
| M2 | Queue `Live` (identifiers), old queue `Overlap`, own state DESCRIPTOR at own_gen + 1 | Any frame carrying the new state is released |
| M3 | A peer state accepted (§2.3 step 4), `acked` raised | The peer's new queue is used; the acknowledgement is sent |
| M4 | Own state NONE at own_gen + 1 (withdrawal) | The withdrawal is released; the queue is then closed as in §6.3 steps 4 to 6 |
| M5 | Old queue `Closing` | Draining begins (CLOSE answered DONE first) |
| M6 | Old queue `Destroying` | DESTROY is sent |
| M7 | Old queue removed, its secrets erased | — |
| Core | The node's §7.3 and §7.4 commits | A frame is released; a frame's disposition is `Accepted` |
| Outbox | O1, O2 (R7-C9 items 3, 4) | A body is offered; a frame is handed to a carrier |
| Relay | Cell stored; cells deleted; queue created, closed, destroyed | STORED, DONE, CREATED is answered |

Sealing a cell and PUT need no commit on the client: the cell is a function of the frame and the descriptor, and a repeated PUT is STORED with `dup` = 1. Fetching and deleting need none either (§4.6).

## 8. Failure rows

Every row rejects and delivers nothing (R9). None sends anything to the peer: "show" means the node reports it to its own user for that peer. These rows are for a v0.4 §13 (ruling proposal P5).

### 8.1 Mailbox control (in the mailbox layer)

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| D-01 | §2.2 | Mailbox control message malformed: too short, unknown kind, wrong length, unknown addr_kind, flag bit 1 to 7, generation 0, not_after <= not_before, cell_len below 212, port 0, a bad name | Drop, count, show | None (the core already erased the entry) |
| D-02 | §2.2 | Version or suite not implemented | Drop, show | None; the peer's state stays as it was |
| D-03 | §2.3 | Generation below the accepted one, or equal with different fields | Drop, show | None |
| D-05 | §2.3 | ack_generation above the own generation, below 2^32 - 1 | Own generation set to a + 1 and restated; show once | Own generation a + 1, `acked` a; the message's state taken as for any valid message |
| D-06 | §2.3 | The own generation cannot move (2^32 - 1) | State nothing new; show once per session per boot | None |
| D-09 | §1.1 | Own state owed but `send_control` refuses `BodyTooLong` (a name too long for this session) | Show once per session per boot | None |

### 8.2 Envelope (in the mailbox layer, on fetch)

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| E-01 | §3.3 | Cell length not the queue's cell_len | Delete from the relay, count | None |
| E-02 | §3.3 | Envelope AEAD fails | Delete from the relay, count, show once per queue per boot ("the mailbox returned a damaged message") | None |
| E-03 | §3.3 | frame_len out of range, or a padding byte not zero | Delete from the relay, count | None |

E-02 is not a sign of the peer: only the two parties hold `k_env`, so a cell that fails it was damaged or made by someone else, normally the relay. Its text must not blame the peer.

### 8.3 Queue protocol (in the client)

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| Q-01 | §4.4 | A response malformed, or of a status that does not answer the request | Close the link; act on nothing in it; retry with backoff | None |
| Q-02 | §4.3 | NOQUEUE on PUT | Mark the peer's descriptor unusable (RAM) until a higher generation is accepted or the next boot; frames stay; show once | None |
| Q-03 | §4.3 | QUOTA on PUT | Frames stay; back off; show once ("the contact's mailbox is full") | None |
| Q-04 | §4.3 | RATE or BUSY | Back off (at least retry_after_s for RATE) | None |
| Q-05 | §4.3 | NOQUEUE on FETCH or DELETE of an own `Live` queue | Start a forced rotation (§6.3); show once | Queue state unchanged until the rotation commits |
| Q-06 | §4.4 | CELLS with count above max_cells, a sequence number not strictly increasing, or a cell of the wrong length | As Q-01 | None |
| Q-07 | §4.3 | CELLS with expired above 0 | Show "n messages may have been lost at the mailbox" for that peer | None |
| Q-08 | §4.3 | CONFLICT or REFUSED on CREATE | Never reuse those capabilities: erase the `Creating` queue and its secrets; show; a later attempt draws new ones | Queue removed |

### 8.4 Link

| ID | Where | Condition | Action |
|---|---|---|---|
| L-01 | §5.1 | KEY's `relay_ek` does not hash to the pin, or `XWing.Encapsulate` refuses it | Close; send no request; show once per relay ("the mailbox's key does not match"); never fall back to another key or to no link |
| L-02 | §5.2 | HELLO_R malformed, or `confirm_r` does not match | Close |
| L-03 | §5.3 | A record that fails AEAD, or a stream message of the wrong kind or length | Close |
| L-04 | §5.3 | A stream message longer than 1048576 | Close without reading it |
| L-05 | §5.2 | Version or suite not implemented; at the relay, a pin that is not its key | Close |

Every L-row closes the link and acts on nothing received on it. A request whose response did not arrive is sent again on a new link; every request is idempotent (§4.3), so a repeated one changes nothing that the first did not.

## 9. Properties for the model

Stated for `model/` as v0.3 §6.6, §7.7 and C8 §7.8.8 do. The queries are described in the design note, section 6; none is written.

- **MB1 (descriptor agreement).** If a party adopts a peer mailbox state (g, fields) for session s, the peer issued (g, fields) in session s.
- **MB2 (no rollback).** A party's adopted peer generation only rises, also when a frame carrying an older state is accepted late, and across a reboot of either party.
- **MB3 (descriptor secrecy).** `queue_secret` and `recv_cap` are secret from an attacker without the session's state and without the device; with a pre-capture state copy, a `queue_secret` sent after a post-capture healing epoch is secret again (the H1a and H1b pattern).
- **MB4 (envelope adds nothing to break).** With every `k_env`, `send_cap` and `recv_cap` revealed, M1 and M2 hold unchanged.
- **MB5 (link).** Against an attacker who has broken X25519 but not ML-KEM-768, link requests are secret and a client that accepts `confirm_r` talks to the holder of the pinned key's seed. With the relay's seed revealed after the link closed, its records stay secret. Controls: with both ML-KEM-768 and X25519 broken, both fail.
- **MB6 (put needs the capability).** The relay stores a cell into a queue only for a holder of its `send_cap`; it deletes one only for a holder of `recv_cap`.
- **MB7 (once, across carriers).** A frame delivered by the mailbox and by LoRa is accepted once (M2 with two channels).
- **MB8 (no loss by the protocol, an argument for simulation).** With an honest relay that keeps cells for their retention, a recipient that fetches within the retention, and a sender that keeps frames until STORED, every frame the outbox released is given to the receiving core at least once; rotation, expiry of a descriptor, power loss at any commit point and duplicate or reordered cells within one batch lose none. Liveness and loss are for `cairn-sim` and `cairn-accept`, not ProVerif.

## 10. Test vectors

To be generated, never typed: the DESCRIPTOR and NONE encodings, the cell for a fixed `queue_secret`, generation, `cell_len` and frame, and the link handshake for fixed X-Wing seeds, each computed by a program outside the crate under test (`python3.11` for HKDF, HMAC, SHA-256 and the encodings; the AES-256-GCM-SIV and X-Wing values by a second implementation whose source and version are recorded, **to verify which is available without a new install**), with the generating script's SHA-256 beside them, as v0.3 §16 does. They go under a new `tests/vectors/` directory and are then protected.

## Ruling proposals: where v0.3 and the C8 draft would change

Each item is a proposal for the owner (frozen v0.3) or the controller (the C8 draft, which is oracle-bound). Nothing here is adopted.

- **P1, v0.3 §3 (line 69: "A label not in this table MUST NOT be used").** Register: `cairn/v1/mbx/send-cap`, `cairn/v1/mbx/envelope`, `cairn/v1/mbx/cell-nonce` (HKDF info, §3.1); `cairn/v1/mbx/cap-verifier`, `cairn/v1/mbx/relay-key`, `cairn/v1/mbx/link/transcript` (SHA-256 domains); `cairn/v1/mbx/cell` (AEAD associated-data domain); `cairn/v1/mbx/link` (combiner label); `cairn/v1/mbx/link/c2r`, `cairn/v1/mbx/link/r2c`, `cairn/v1/mbx/link/confirm-key` (Expand); `cairn/v1/mbx/link/confirm-r` (HMAC domain). Prefix check for the registry's own rule (within one use, no label a prefix of another): within Expand, `cairn/v1/mbx/link/c2r`, `.../r2c` and `.../confirm-key` share the prefix `cairn/v1/mbx/link/` and none is a prefix of another; the combiner label `cairn/v1/mbx/link` is a prefix of them but is used in a different function (Combine, not Expand), the case v0.3 line 69 already accepts for `pair/sas` and `pair/sas-commit`. To be checked by the reviewer.
- **P2, v0.3 §2 (line 28) as amended by C8.** Add: "Mailbox suite and cell length are stated inside an established session (§2 of the internet draft); a statement changes no session suite, key, label or derivation."
- **P3, v0.3 §12 (line 995 and the table).** The fast link row's "(USB, Bluetooth, internet)" is kept for live links; a new row "Mailbox (internet, store and forward)" as in §6.1. Profile notes gain §6.2.
- **P4, v0.3 §7.4 step 7 (line 579), as amended by C8.** "Deliver the content of a user message; act on a capability statement as §7.8.5 says; output a mailbox control message to the mailbox layer (§1.1)."
- **P5, v0.3 §13 (line 1022).** Rows K-10 and K-11 (to the C8 list) and D-, E-, Q-, L-rows (§8). The L- and Q-rows concern the client and relay, not the session; v0.4 may put them in a section of their own.
- **P6, v0.3 §15.3 (line 1137, "Frame length is visible; padding is not specified in v0.3").** On the mailbox, length is hidden from the relay and the network by fixed cells; on LoRa it is still visible (C4b remains optional).
- **P7, v0.3 §16.** New vector sets (§10). An addition, no existing vector changes.
- **P8, C8 §7.8.1.** Type 0x02 assigned (§1.1); "any other value is K-07" becomes "any other value, and 0x02 when the own feature bit 0 is clear, is K-07". Re-freezes the C8 oracle only if an existing C8 unit asserts that 0x02 is K-07 under a statement with bit 0 set, which no build can send today. **To verify** against `conformance/tests/c8*`.
- **P9, C8 §7.8.2.** Feature bit 0 defined (§1.2); "What a side states" amended. Same oracle note as P8.
- **P10, C8 §7.8.5 "Over the open pairing link".** Extend from "every frame the node's periodic poll releases" to also the mailbox layer's control frames of the same poll.
- **P11, R7-C9 O-9.** `Carriers::MAILBOX = 0x02` is accepted (§7.1).
- **Not amended:** v0.3 §8 (the mailbox region is not session state, the R7-C9 item 2 precedent); v0.3 §6 (pairing untouched); v0.3 §7.1 frame types (no new type); v0.3 §7.6 (R7-C7 is used as adopted).

# Cairn wire specification v0.4, draft: application messages and capability statements

**Status: DRAFT, not frozen, not reviewed.** Proposed text for specification v0.4, written for plan unit U5 (finding F3) on 2026-11-26. It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md`, which is not edited. On branch P=QP it is adopted ahead of v0.4 by proposed ruling R7-C8 (`stages/00_design/output/u5_capabilities_design.md`, last section). The conformance units `conformance/tests/c8*` read the frame tables and constants of this file; a change here re-freezes that oracle.

Section numbers are those the text would take in v0.4. "v0.3 line N" cites the frozen file. Every number below is taken from the frozen §7.1, §11 and §12 tables, cited beside it.

## Changes to v0.3 text

- **§2, line 28.** "Nothing is negotiated on air." becomes: "No cryptographic parameter is negotiated on air. Carrier limits are stated inside an established session (§7.8); a statement changes no suite, key, label or derivation."
- **§7.1, table "Frame types", DATA row and "Frame: DATA plaintext" (line 504).** The body of a DATA frame, and a non-empty body of a DATA_RK frame, is an application message (§7.8.1). Its length is bounded by §7.8.4, not by "the carrier's frame limit minus 21".
- **§7.4 step 7.** "deliver the body to the user" becomes "deliver the content of a user message (§7.8.1) to the user; act on a capability statement as §7.8.5 says".
- **§8, line 624.** The hot record also holds the capability state of §7.8.7.
- **§13.** Rows K-01 to K-08 of §7.8.6 are added.

## §7.8 Application messages and capabilities

A capability statement tells the peer, inside the authenticated session, what frames and bodies this side accepts. A sender obeys the peer's statement; until one arrives it obeys the floor (§7.8.4). Statements are application messages carried in DATA frames: there is no new frame type.

### §7.8.1 Application message

Every DATA body, and every DATA_RK body that is not empty, is one application message.

#### Frame: application message

| Field | Bytes | Description |
|---|---|---|
| app_type | 1 | Application type, table below; inside the ciphertext |
| content | 0 | variable: the message of that type |

Total: 1

#### Application types

| Value | Name | Content | Receiver |
|---|---|---|---|
| 0x00 | user message | the user's body, at least 1 byte | Deliver the content to the user. An empty content is M-06 |
| 0x01 | capability statement | "Frame: capability statement" (§7.8.2) | Act on it as §7.8.5 says. Never delivered |

Any other value is K-07. Values 0x02 to 0xFF are reserved for later control messages (for example mailbox descriptors).

### §7.8.2 Capability statement

#### Frame: capability statement

| Field | Bytes | Description |
|---|---|---|
| version | 1 | Statement version, 0x01 (§7.8.3) |
| flags | 1 | Bit 0 `wants_ack`: the sender has not seen its own generation acknowledged. Bits 1 to 7 are zero |
| generation | 4 | u32, this side's statement generation: 1 for the first statement of a session, one more at every change of the five capability fields below; never reused |
| ack_generation | 4 | u32, the highest generation of the peer's statements this side has accepted; 0 for none |
| max_frame | 2 | u16, the largest §7 frame this side accepts |
| max_body | 2 | u16, the largest DATA or DATA_RK `body` field this side accepts, the application type byte included |
| chunk_payload | 1 | u8, the largest §11 chunk payload this side accepts |
| fragmentation | 1 | Bit 0: this side reassembles §11 CHUNK objects. Bits 1 to 7 reserved |
| features | 2 | u16 carrier feature bits; none is defined in this version |

Total: 18

The five capability fields are `max_frame`, `max_body`, `chunk_payload`, `fragmentation` and `features`.

**What a side states.** For its carrier profile (§12): `max_frame` is the profile's largest Cairn frame; `max_body` is `max_frame` minus the message frame overhead (§7.1, 21) minus the DATA_RK fixed part (§7.1, 33), so that every body fits DATA_RK (R7-11); `chunk_payload` is the profile's P; `fragmentation` is 0x01; `features` is 0.

**Valid statement.** Content exactly the Total above; flags bits 1 to 7 zero; and, with `floor` the floor of §7.8.4:

- `floor.max_frame <= max_frame`;
- `floor.max_body <= max_body <= max_frame - 21 - 33`;
- `floor.chunk_payload <= chunk_payload <= min(249, max_frame - 21 - 6)` (249: §11 "Frame: CHUNK plaintext"; 6: "Frame: chunk header").

Otherwise K-01. A statement whose version is not one this side implements, or whose fragmentation bit 0 is clear, is K-02. Reserved bits of `fragmentation` and `features` are sent as zero and ignored on receipt: they state optional support, and a bit not understood is a capability not used. A later version keeps the version byte first and accepts the floor.

### §7.8.3 Constants

| Constant | Value | Source |
|---|---|---|
| Statement version | 0x01 | Decision (v0.4): first version |
| Flag wants_ack | 0x01 | Decision (v0.4): bit 0 of flags |
| Fragmentation, reassembles §11 objects | 0x01 | Decision (v0.4): bit 0 of fragmentation |
| Statement resend interval | 60000 ms, doubling after each resend up to 3600000 ms | Decision (v0.4): the reply limiter's 60 seconds and one hour (v0.3 line 606) |
| Floor profile | the §12 profile with the smallest numeric "Largest Cairn frame" | Decision (v0.4): MeshCore, 182 bytes and chunk payload 155 (v0.3 line 993); the QR or text row has no fixed number |

### §7.8.4 Limits a sender obeys

Let `own` be the statement of this side's profile and `peer` the capability fields of the peer's accepted statement, or of the floor if none is accepted.

- Largest frame: `F = min(own.max_frame, peer.max_frame)`. No frame of any type is sent longer than F.
- Largest body field: `B = min(F - 21 - 33, peer.max_body)`. The largest user message content is `B - 1`.
- Chunk payload: `min(own.chunk_payload, peer.chunk_payload, F - 21 - 6)` (§11 lets a sender choose it; the receiver reads it from the first chunk, v0.3 lines 974 and 975).

A user body longer than `B - 1` is refused by the sending interface before any state changes (`BodyTooLong`). The floor is the statement of the floor profile (§7.8.3); every valid statement accepts it, so a frame the floor allows is never refused for its size.

### §7.8.5 Sending and accepting statements

- **State.** Per session: own generation and own capability fields, the peer's accepted generation (0 for none) and capability fields, and `acked`, the highest own generation the peer has acknowledged. The own statement is **owed** while `acked` is below the own generation.
- **Creation.** A new session states generation 1 for its profile; it is owed.
- **Change.** When a session is loaded with a profile whose statement differs from the stored own capability fields, the load commit stores generation + 1 and the new fields before any frame of the session is sent. At generation 2^32 - 1 the change is not stated (K-08).
- **Sending.** An owed statement is sent at the first opportunity at which the session may send a message frame, after any RESYNC owed then: for I, right after its hello (§7.6 rule (d)); for R, after its promotion (§6.4). It is sent again, as a new frame with the same generation and fields, while owed, no more often than the resend interval (§7.8.3) since the previous statement frame of that session; the interval is held in RAM and restarts at boot. A statement is an application message sent through the §9.2 SEND row: DATA, or DATA_RK where that row sends one, and a message frame for the send cap of §7.6.
- **Acknowledgement.** Every statement carries `ack_generation`. A received statement with `wants_ack` set is answered by this side's own statement at the next opportunity, whatever the resend interval; one with `wants_ack` clear is not answered.
- **Accepting.** On an authentic statement (generation g, fields, ack a): K-01 or K-02 if it is not valid; K-06 if a is above the own generation; K-03 if g is below the accepted generation, or equal to it with different capability fields. Otherwise: if g is above the accepted generation, store g and the fields; raise `acked` to a if a is larger; commit (§7.4 step 7) before anything else is released. An equal generation with identical fields is a resend and changes no capability field. A refused statement changes no capability state; its entry is erased as for M-06.
- **Receiving frames.** A frame longer than this side's own `max_frame` whose tag a session holds is K-04, before any AEAD trial; with no held tag it is M-03. An authentic body longer than this side's own `max_body` is K-05.

### §7.8.6 Failure rows

Every row rejects and delivers nothing (R9). "Show" means the node reports the row to the user for that peer.

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| K-01 | §7.8.2 | Capability statement malformed: length, a flag bit 1 to 7, or a field outside its range | Drop, count, show | Entry erased |
| K-02 | §7.8.2 | Statement version not implemented, or fragmentation bit 0 clear | Drop, show | Entry erased; the peer's limits stay as they were (the floor if none) |
| K-03 | §7.8.5 | Statement generation below the accepted one, or equal with different capability fields | Drop, show | Entry erased |
| K-04 | §7.8.5 | Frame longer than the own max_frame, its tag held by a session | Reject before any AEAD trial, count, show once per peer until a frame from it is accepted | None; entries kept |
| K-05 | §7.8.5 | Authentic body longer than the own max_body | Drop, count, show | Entry erased |
| K-06 | §7.8.5 | Statement ack_generation above the own generation | Drop, show | Entry erased |
| K-07 | §7.8.1 | Application type not 0x00 or 0x01 | Drop, count, show | Entry erased |
| K-08 | §7.8.5 | Own capability change at generation 2^32 - 1 | Do not state it; show | None |

### §7.8.7 Stored state

The hot record (§8) holds, per session, 28 bytes: own generation (4), own capability fields (8), the peer's accepted generation (4) and capability fields (8), and `acked` (4). The resend interval, the answer owed, the K-04 count and its "shown" mark are RAM only. The §8 state record version (0x01) frames the record's ciphertext and is unchanged.

### §7.8.8 Properties for the model

- **K1 (no silent size loss).** If both sides follow §7.8.4, every frame a sender emits is at most the receiver's own max_frame at the time of the statement the sender obeys; a body the sender cannot send is refused at the sending interface.
- **K2 (statement order).** A party's view of the peer's capability fields only moves to a higher generation; no replayed, reordered or older statement moves it back, including across a reboot of either party.
- **K3 (liveness, an argument).** If every statement frame is lost with probability below 1, each owed statement is eventually acknowledged; until then both parties send at the floor.

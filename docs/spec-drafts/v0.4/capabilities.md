# Cairn wire specification v0.4, draft: application messages and capability statements

**Status: DRAFT, not frozen.** Proposed text for specification v0.4, written for plan unit U5 (finding F3) on 2026-11-26. Round 2 of the same day applies the oracle review `stages/03_verify/output/c8_oracle_review.md` (findings C8O-1 to C8O-16); round 3 applies its delta review (C8O-17 to C8O-25). Both follow the controller's rulings. It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md`, which is not edited. On branch P=QP it is adopted ahead of v0.4 by proposed ruling R7-C8 (`stages/00_design/output/u5_capabilities_design.md`, last section). The conformance units `conformance/tests/c8*` read the frame tables and constants of this file; a change here re-freezes that oracle.

Section numbers are those the text would take in v0.4. "v0.3 line N" cites the frozen file, whose SHA-256 at the time of writing is `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` (`shasum -a 256 docs/spec/cairn-wire-v0.3.md`). Every number below is copied from the frozen §7.1, §11 and §12 text, cited beside it. Nothing here changes a frozen key derivation, label, frame size, failure row or vector: the pairing (§6) and every derivation are untouched.

## Changes to v0.3 text

- **§2, line 28.** "Nothing is negotiated on air." becomes: "No cryptographic parameter is negotiated on air. Carrier limits are stated inside an established session (§7.8); a statement changes no suite, key, label or derivation."
- **§7.1, table "Frame types", DATA row and "Frame: DATA plaintext" (line 504).** Amended for full sessions: the body of a DATA frame, and a non-empty body of a DATA_RK frame, is an application message (§7.8.1). Its length is bounded by §7.8.4, not by "the carrier's frame limit minus 21".
- **§7.4 step 6.** Amended for full sessions: the application message checks of §7.8.1 and the rows K-01 to K-03 and K-05 to K-09 are evaluated at step 6, after the AEAD. They decide the body only; the §9 ratchet rows run on every authentic DATA_RK as in v0.3, and a §9 halt decides over the body (§7.8.1).
- **§6.2 revision 6 and §6.4 (the pairing link).** While §12 framing is in force on a pairing link, every frame the node's periodic poll releases for the peer of that pairing run also goes over the link, as the hello does (§7.8.5 "Sending"). This is a wiring rule: no frame, label or derivation changes.
- **§7.4 step 7.** Amended for full sessions: "deliver the body to the user" becomes "deliver the content of a user message (§7.8.1) to the user; act on a capability statement as §7.8.5 says".
- **§8, line 624.** The hot record also holds the capability state of §7.8.7.
- **§13.** Rows K-01 to K-09 of §7.8.6 are added.
- **Ruling R7-11** ("Receivers are unchanged and still accept a DATA body up to the frame limit minus 21"): amended for full sessions by K-05 (§7.8.6).

## §7.8 Application messages and capabilities

A capability statement tells the peer, inside the authenticated session, what frames and bodies this side accepts. A sender obeys the peer's statement, and no user message is sent or delivered before the two sides have exchanged statements (the exchange gate, §7.8.5). Statements are application messages carried in DATA frames: there is no new frame type. This section applies to full sessions, those created by a pairing; the retired epoch-0 sessions keep v0.3 bodies.

### §7.8.1 Application message

Every DATA body, and every DATA_RK body that is not empty, is one application message. So is every object that §11 reassembles and delivers to the user (when §11 objects carry user messages): its first byte is the application type, and an unknown type is K-07.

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

The checks of this section, and K-01 to K-03 and K-05 to K-09, run at §7.4 step 6, after the AEAD. They decide the body only. The §9 ratchet rows run on every authentic DATA_RK, whatever its body and whatever K-row the body meets, as in v0.3. If a §9 row halts (R-01 to R-03, "Drop; halt"), the halt decides: the body is not acted on (no statement is taken, no capability state changes, nothing is delivered) and the session halts. Otherwise the ratchet part is processed and the body is acted on as this section and §7.8.5 say, in the one commit of §7.4 step 7. So a halting DATA_RK halts whether it carries a user message, a valid statement (accepted, K-03, K-06 or K-08) or a body refused by K-01, K-02, K-05, K-07 or K-09. (Round 3, C8O-19: round 2 let a K-row body skip the §9 rows, so a halting DATA_RK with a K-06 statement did not halt.)

### §7.8.2 Capability statement

#### Frame: capability statement

| Field | Bytes | Description |
|---|---|---|
| version | 1 | Statement version, 0x01 (§7.8.3) |
| flags | 1 | Bit 0 `wants_ack`: the sender has not seen its own generation acknowledged. Bits 1 to 7 are zero |
| generation | 4 | u32, this side's statement generation, 1 to 2^32 - 1: 1 for the first statement of a session, higher at every change of the five capability fields below; never reused with other fields |
| ack_generation | 4 | u32, the highest generation of the peer's statements this side has accepted; 0 for none |
| max_frame | 2 | u16, the largest §7 frame this side accepts |
| max_body | 2 | u16, the largest DATA or DATA_RK `body` field this side accepts, the application type byte included |
| chunk_payload | 1 | u8, the largest §11 chunk payload this side accepts |
| fragmentation | 1 | Bit 0: this side reassembles §11 CHUNK objects. Bits 1 to 7 reserved |
| features | 2 | u16 carrier feature bits; none is defined in this version |

Total: 18

The five capability fields are `max_frame`, `max_body`, `chunk_payload`, `fragmentation` and `features`.

**What a side states.** For its carrier profile (§12): `max_frame` is the profile's largest Cairn frame; `max_body` is `max_frame` minus the message frame overhead (§7.1, 21) minus the DATA_RK fixed part (§7.1, 33), so that every body fits DATA_RK (R7-11); `chunk_payload` is the profile's P; `fragmentation` is 0x01; `features` is 0.

**Checks, in this order.** The first that fails decides the row.

1. Content empty: K-01.
2. `version` is not one this side implements: K-02, whatever the content's length. A later version keeps the version byte first.
3. Content length not the Total above: K-01.
4. A flag bit 1 to 7 set: K-01.
5. `generation` is 0: K-01.
6. A field outside its range, with `floor` the floor of §7.8.3: `floor.max_frame <= max_frame`; `floor.max_body <= max_body <= max_frame - 21 - 33`; `floor.chunk_payload <= chunk_payload <= min(249, max_frame - 21 - 6)` (249: §11 "Frame: CHUNK plaintext"; 6: "Frame: chunk header"). Otherwise K-01.
7. Fragmentation bit 0 clear: K-02.

A statement that passes is **valid**. Reserved bits of `fragmentation` and `features` are sent as zero and ignored on receipt: they state optional support, and a bit not understood is a capability not used. A later version accepts the floor.

### §7.8.3 Constants

| Constant | Value | Source |
|---|---|---|
| Statement version | 0x01 | Decision (v0.4): first version |
| Flag wants_ack | 0x01 | Decision (v0.4): bit 0 of flags |
| Fragmentation, reassembles §11 objects | 0x01 | Decision (v0.4): bit 0 of fragmentation |
| Statement resend interval | 60000 ms, doubling after each resend up to 3600000 ms | Decision (v0.4): the reply limiter's 60 seconds and one hour (v0.3 line 606) |
| Floor max_frame | 182 | v0.3 line 993, MeshCore row, "Largest Cairn frame": "182 bytes" (file SHA-256 above) |
| Floor max_body | 128 | 182 - 21 - 33: v0.3 §7.1 "Frame: message" Total 21 and "Frame: DATA_RK plaintext" Total 33 |
| Floor chunk_payload | 155 | v0.3 line 993, MeshCore row, "Chunk payload P": "155 = 182 - 21 - 6" |

The floor bounds every valid statement from below (§7.8.2), so a statement frame (40 bytes, 73 as DATA_RK) and every RESYNC fit any carrier that can carry a valid statement. It is fixed by these three numbers, not by reference to §12: a later §12 row, or a correction of line 993, does not move it. A carrier whose limits are below the floor cannot carry a valid statement of version 0x01 and needs a new statement version.

### §7.8.4 Limits a sender obeys

Let `own` be the statement of this side's profile and `peer` the capability fields of the peer's accepted statement. User messages are sent only once the exchange gate (§7.8.5) is open, so a peer statement is always accepted by then; the floor (§7.8.3) is `peer` for any other frame a session sends before it.

- Largest frame: `F = min(own.max_frame, peer.max_frame)`. No frame of any type is sent longer than F.
- Largest body field: `B = min(F - 21 - 33, peer.max_body)`. The largest user message content is `B - 1`.
- Chunk payload: `min(own.chunk_payload, peer.chunk_payload, F - 21 - 6)` (§11 lets a sender choose it; the receiver reads it from the first chunk, v0.3 lines 974 and 975).

A user body longer than `B - 1` is refused by the sending interface before any state changes (`BodyTooLong`). Every valid statement accepts the floor, so a frame the floor allows is never refused for its size.

### §7.8.5 Sending and accepting statements

- **State.** Per session: own generation and own capability fields, the peer's accepted generation (0 for none) and capability fields, and `acked`, the highest own generation the peer has acknowledged. The own statement is **owed** while `acked` is below the own generation.
- **Creation.** A new session states generation 1 for its profile; it is owed.
- **Change.** When a session is loaded with a profile whose statement differs from the stored own capability fields, the own generation becomes generation + 1 with the new fields, and the statement is owed. The new generation is committed no later than the commit that seals the first frame carrying it; a reboot before that commit derives the same generation and fields again. At generation 2^32 - 1 the change is not stated (K-08).
- **Sending.** Statements are sent only by the node's periodic poll (the timer call of §7.6), never in the outputs of a pairing, a boot, a user send or a receipt; so the hello is the only frame of I's pairing outputs (§6.4) and a Pending R sends nothing. An owed statement is sent at the first poll of the session at which it may send a message frame, after any RESYNC owed then. It is sent again, as a new frame with the same generation and fields, while owed, no more often than the resend interval (§7.8.3) since the previous statement frame of that session; the interval doubles after each such resend, is held in RAM and restarts at boot. A statement is an application message sent through the §9.2 SEND row: DATA, or DATA_RK where that row sends one (§9.1 line 727; while Proposing every statement is a DATA_RK repeating the proposal), and a message frame for the send cap of §7.6, so a capped session holds its statement, and sends no statement frame, until the cap is released; the first poll after the release sends it.
- **Early statements.** Some events make an owed statement due at the next poll, whatever the resend interval: an answer owed (below), a K-06 restatement (below), a K-04 or K-05 (below), and a user send refused by the exchange gate (K-09, below). Each such event allows one statement frame; several events before one poll give one frame at that poll. An early frame does not double the interval, and the next resend is measured from it. So statement frames are bounded by the resend schedule plus one per event: for K-09, plus one per refused user send, never more than one per poll.
- **Over the pairing link.** While §12 framing is in force on the pairing link of a pairing run (§6.2 revision 6: from this device's Done until its next START or the link's closing), every frame the poll releases for the peer of that run is also sent over the link as a §12 record, the same bytes as the carrier copy (one ciphertext, as for the hello, §6.4). The phones ask the users to keep the devices connected until R shows "paired" (v0.3 line 428), so in the common case the exchange completes over the link before the users part: I's statement at I's first poll, R's answer at R's next poll (after the hello promotes R), and I's answer at I's next poll. A copy sent on a link already closed is lost and changes nothing; the carrier copy still goes. Nothing else changes: the pairing outputs still hold only the hello, the gate is unchanged, and frames from receipts or user sends do not go over the link.
- **Exchange gate (K-09).** A session sends no user message until the peer has acknowledged one of this side's statements (`acked` above 0): a user send before that is refused by the sending interface before any state changes (K-09). A session delivers no user message from a peer whose statement it has never accepted: such a message is K-09, dropped and shown, and nothing of it is delivered. A peer acknowledges only after it has accepted this side's statement, and this side accepts the statement that carries the acknowledgement, so between two conforming sides the gate is open at both ends before the first user message and no user message is refused by it. A user send refused by the gate makes the owed statement due at the next poll ("Early statements" above), so once statement frames get through again the gate opens within a poll at each side of the user's next attempt, not at the next scheduled resend (up to the ceiling of §7.8.3). The phone's text for K-09 says that the exchange with this contact is not complete; it must not say that the peer runs an old build, which this side cannot know. The gate keeps a build without the envelope from ever exchanging a user message with this one: that build never sends a statement, so every body it sends is refused loudly here (K-09 for one that starts with 0x00, K-07 or K-01 to K-03 otherwise), nothing of it is delivered, and this side's user sees every send refused at once (K-09). The one exception is a body from that build that happens to be a valid statement: 19 bytes, starting 0x01 0x01, with every field in range (property K5). No text body starts so (0x01 is a control character), but a binary application's body may: the wallet link's ferry pieces start 0x01 0x01 (version, kind; `crates/cairn-wallet-link/src/ferry.rs`), and a 19-byte last piece of a 256-piece message can pass every check. A statement version other than the one this side implements (K-02) leaves the gate shut too. Statements, RESYNC and every other frame are not gated.
- **Receiver rollback (silent at the sender).** The gate is read from stored state, so a rollback of this side's store to a state before the exchange (§8; `docs/pq-claims.md` P7: such a rollback is not detected) shuts it again here while the peer's stays open. Until the peer's next statement is accepted here, every user message from the peer is refused here (K-09, shown here) and shown as sent at the peer. This side's own statement is owed again after the rollback and leaves at its first poll, asking for an answer. If the peer accepts it (the same generation with the same fields is a resend), it answers; the answer is accepted here, and an acknowledgement in it above the rolled-back generation is K-06, which heals this side's generation (step 2 below). If the rolled-back generation is stated again with other fields (the profile changed since the snapshot), the peer refuses it (K-03, property K4) and does not answer, and the window lasts until the peer states a new generation of its own or the users pair again. Messages sent in the window are lost without notice at the peer, as in K1's window.
- **Acknowledgement.** Every statement carries `ack_generation`. An **accepted** statement (below) with `wants_ack` set is answered by this side's own statement at the next poll, whatever the resend interval (an early statement); one with `wants_ack` clear is not answered. A refused statement is not answered and acknowledges nothing: its `ack_generation` is ignored.
- **Accepting.** On an authentic statement (generation g, fields, acknowledgement a), in this order:
  1. The checks of §7.8.2: K-01 or K-02 if it is not valid.
  2. **Own rollback.** If a is above the own generation, this side's own state went back (only a rollback of its store, or a peer that lies, produces it, since the own generation is committed before any statement carrying it leaves). Then: if a is 2^32 - 1, K-08; otherwise set the own generation to a + 1, with the own capability fields unchanged, so that no generation the peer has acknowledged is used again; the own statement becomes owed and is sent at the next poll whatever the resend interval; show K-06 once for this statement. Set `acked` to a: the peer has acknowledged generation a of this side, so it has accepted a statement of this side (the exchange gate opens, below), and the new own generation, a + 1, stays owed. Steps 3 and 4 still apply to its fields; a statement that passes step 3 counts as accepted for the exchange gate.
  3. **Order.** If g is below the accepted generation, or equal to it with different capability fields: K-03, the fields are not taken (when step 2 acted, K-06 is the row shown, and K-03 is not shown as well).
  4. Otherwise: if g is above the accepted generation, store g and the fields; raise `acked` to a if a is larger (when step 2 acted, `acked` is already a). An equal generation with identical fields is a resend and changes no capability field.
  5. Commit (§7.4 step 7) the erased entry and every change above before anything else is released.
  A refused statement changes no capability state; its entry is erased as for M-06.
- **Receiving frames.** A frame longer than this side's own `max_frame` whose tag a session holds is K-04, before any AEAD trial; with no held tag it is M-03. An authentic body longer than this side's own `max_body` is K-05. A K-04 or K-05 for a session whose own statement is owed makes it due at the next poll, whatever the resend interval (an early statement): the peer is sending under limits this side never stated or no longer states. K-04 is not authenticated, so a padded copy of a genuine frame can trigger it; that costs at most one statement frame per poll, and only while the statement is owed.

### §7.8.6 Failure rows

Every row rejects and delivers nothing (R9). No row sends anything on air: "show" means the node reports the row to its own user for that peer, never a reply. "Drop" erases the entry and commits it.

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| K-01 | §7.8.2 | Capability statement malformed: empty, a length other than the Total, a flag bit 1 to 7, generation 0, or a field outside its range | Drop, count, show | Entry erased |
| K-02 | §7.8.2 | Statement version not implemented, or fragmentation bit 0 clear | Drop, show | Entry erased; the peer's limits stay as they were (the floor if none) |
| K-03 | §7.8.5 | Statement generation below the accepted one, or equal with different capability fields | Drop, show | Entry erased |
| K-04 | §7.8.5 | Frame longer than the own max_frame, its tag held by a session | Reject before any AEAD trial, count, show once per session until a frame of that session is accepted | None; entries kept |
| K-05 | §7.8.5 | Authentic body longer than the own max_body | Drop, count, show | Entry erased |
| K-06 | §7.8.5 | Statement ack_generation above the own generation, below 2^32 - 1 | Own generation set above it and restated (§7.8.5 step 2); show once | Entry erased; own generation set to a + 1 and `acked` to a; the statement's fields taken as for any statement |
| K-07 | §7.8.1 | Application type not 0x00 or 0x01 | Drop, count, show | Entry erased |
| K-08 | §7.8.5 | The own generation cannot move: a capability change at generation 2^32 - 1, or an acknowledgement of 2^32 - 1 | Do not state anything new; show once per session per boot | None for the own statement; the received statement's entry is erased |
| K-09 | §7.8.5 | Exchange gate: an authentic user message from a peer whose statement this side has never accepted; or (sender) a user send before the peer has acknowledged one of this side's statements | Receiver: drop, count, show. Sender: refuse the send, and the owed statement is due at the next poll (§7.8.5 "Early statements") | Receiver: entry erased. Sender: none stored |

**K-04 is not authenticated.** It is decided before any AEAD trial, like M-04. Anyone on the carrier who holds a genuine frame the receiver has not yet accepted can pad it past the limit and make the receiver show K-04 for that peer, again after each accepted frame. No entry is consumed, so no message is lost; the harm is a false status. The phone's text for K-04 must not say that the peer is misconfigured, only that an oversize frame for this contact was refused.

### §7.8.7 Stored state

The hot record (§8) holds, per session, 28 bytes: own generation (4), own capability fields (8), the peer's accepted generation (4) and capability fields (8), and `acked` (4). They follow the 12-byte counters row and precede the skipped-key section, in that order; integers are big-endian, and each 8-byte capability field set is max_frame (2), max_body (2), chunk_payload (1), fragmentation (1), features (2), as in the statement. A fresh full session stores own generation 1, peer generation 0 with all 8 peer field bytes zero, and `acked` 0. A legacy epoch-0 session stores 28 zero bytes.

**Strict decoding (round 3, C8O-20).** Only states a run can reach decode. A record is refused at load (S-02) if:
- a legacy session's 28 bytes are not all zero;
- a full session's own generation is 0;
- its own capability fields fail check 6 or 7 of §7.8.2;
- `acked` is above the own generation;
- the peer generation is 0 and any peer field byte is not zero, or `acked` is above 0;
- the peer generation is above 0 and the peer fields fail check 6 or 7 of §7.8.2.

Reserved bits of `fragmentation` and `features` are ignored by these checks, as on receipt. Every state §7.8.5 can produce passes: `acked` only takes the acknowledgement of an accepted statement, which is at most the own generation (step 4), or sets the own generation above it (step 2); and `acked` moves only in a statement that is accepted, which stores a peer generation of at least 1 (any generation is above 0).

The resend interval, the answer owed, the K-04 count, its "shown" mark and the K-08 "shown" mark are RAM only. The exchange gate is read from stored state (the peer's accepted generation, and `acked`), so it survives a reboot. The §8 state record version (0x01) frames the record's ciphertext and is unchanged.

A device that holds sessions written by a build without this state cannot read them; it refuses each such session at load, and its user sees the session as lost and must pair again in person. Both devices should run a build with the envelope before they pair again: a pairing with a device on an earlier build completes (the pairing is unchanged), but the exchange gate (§7.8.5) then refuses every user message in both directions, loudly on this side.

### §7.8.8 Properties for the model

- **K1 (no silent size loss).** If both sides follow §7.8.4, every frame a sender emits is at most the receiver's own max_frame at the time of the statement the sender obeys; a body the sender cannot send is refused at the sending interface. In the window after a receiver lowers its limits and before its new statement is accepted, frames sent under the older statement are refused loudly at the receiver (K-04, K-05) and are shown as sent at the sender: the sender's side is silent in that window until message retry exists. A carrier that drops only statement frames (they are recognisable by length and timing) keeps that window open. A second sender-silent window follows a rollback of the receiver's store to before the exchange (§7.8.5 "Receiver rollback"; P7).
- **K2 (statement order).** A party's view of the peer's capability fields only moves to a higher generation; no replayed, reordered or older statement moves it back, including across a reboot of either party.
- **K3 (liveness, an argument).** If every statement frame is lost with probability below 1, each owed statement is eventually acknowledged, and the exchange gate opens at both ends; until a party's statement is acknowledged, it sends no user message. A relay on the only path that drops exactly the statement frames (it needs no key: before the gate opens they are the only DATA frames of a fresh pair, 40 bytes, or 73 as DATA_RK) keeps both gates shut as long as it stays; its users see K-09 on every send. After the drop stops, the gate opens within a poll at each side of a user's next send attempt (§7.8.5 "Early statements"), and otherwise at the next scheduled resend, at most the ceiling of §7.8.3 later.
- **K5 (no misread body).** Between a side that follows this section and a side that sends v0.3 bodies, no user message of either is delivered by this side, except when a v0.3 body is itself a valid statement (§7.8.5, "Exchange gate"). Text never is. A binary application's body can be: the wallet link's 19-byte last ferry piece of a 256-piece message, with data bytes in range (the review estimates about one in 10^4 of the largest messages, and none of the others). Such a body is taken as a statement: it can open both gates, lower the peer's limits to no less than the floor, and move the own generation (K-06, shown; K-08 at 2^32 - 1). It still delivers no user message in practice: v0.3 text never starts 0x00, v0.3 ferry bodies start 0x01 and are refused as statements, and a user body of this side (`0x00 || content`) fails the v0.3 ferry's version check.
- **K4 (own rollback).** After a rollback of a party's store, the first statement it accepts that acknowledges a generation above its own moves its own generation above every generation the peer has acknowledged. A generation the peer accepted but had not yet acknowledged in that statement can still be stated again with other fields; the peer refuses it (K-03) and keeps the older fields, which are limits this side once stated.

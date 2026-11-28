# Cairn wire specification v0.4, draft: receipt-durable delivery

**Status: DRAFT, not frozen, not reviewed after round 3.** Proposed text for specification v0.4, written on 2026-11-28 by the inbox design session (`stages/00_design/output/inbox_design.md`, which walks every cut point this text relies on). Round 2 applies the review `stages/03_verify/output/inbox_design_review.md` (INB-1 to INB-18) and the controller's direction: the body is removed without an application acknowledgement (design A0, rule (ii)); round 1's acknowledgement, capacity and full-inbox row I-01 are withdrawn from this text and kept in the design note's section 13. Round 3 applies the delta review (INB-19 to INB-23) and the controller's ruling on INB-20: a body is removed only after the platform's signal `kept(id)`, and a session holding an unmarked body refuses every frame before any trial (row H-05). It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md`, which is not edited. On branch P=QP it would be adopted ahead of v0.4 by proposed ruling R7-C11 (the design note, section 12). No conformance unit reads this file yet; the units of the design note's section 11.1 would, and a change here would then re-freeze them.

Section numbers are those the text would take in v0.4. "v0.3 line N" cites the frozen file, whose SHA-256 at the time of writing is `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`. "§7.8" is `docs/spec-drafts/v0.4/capabilities.md`. Every size below is copied from the frozen text, the capabilities draft or the code, cited beside it. Nothing here changes a frozen key derivation, label, frame type, frame size, record version, store envelope version, core codec version or vector. Every property is by design, not reviewed.

This text applies to a full session (one created by a pairing; §7.8) on a node whose platform switched the inbox on (`NodeConfig::inbox`). A node with it off, and a legacy session, follow v0.3 and §7.8 unchanged.

## Changes to v0.3 text (each a ruling proposal for the owner)

- **§7.4 step 7 (v0.3 line 579).** "Deliver the body" becomes: "if the content of a user message (§7.8.1, application type 0x00) fits the byte budget (§8.6.4), add it to the session's record (§8.6.1) in the receipt commit; after that commit returned, release it to the application with its identifier (§8.6.2). A content above the budget is delivered as in v0.3." Commit before release is unchanged. Statements and every other application type are acted on as §7.8 says and are never held.
- **§7.4, after the tag lookup and K-04.** Row H-05 (§8.6.5): a session holding an unmarked body (§8.6.3) is not tried for the frame.
- **M2 (v0.3 line 613).** "The receiver releases at most one body per identifier (§8.6.2), and may release that body again under the same identifier until it is removed (§8.6.3)." M1 (line 611) is unchanged: the message key is erased in the receipt commit.
- **§8, line 624 (hot record contents).** The hot record may also hold one held body (§8.6.1).
- **§8 boot (lines 676 to 682).** A last step: once every boot commit returned, release the held body of every loaded session (§8.6.3).
- **§8, line 687 (record bound).** Unchanged at the default budget: every hot record stays within 11,932 bytes (§8.6.4).
- **R7-37 (i).** Unaffected: it concerns bodies a session sends.

## §8.6 Receipt-durable delivery

A user message a session has accepted is committed, in the same commit that consumes its entry, into that session's hot record. It stays there, released at every boot, until the platform signals that it has stored it; it is then removed by the session's next commit or at the latest at the node's next tick. While it is not signalled the session accepts no frame. A cut or a store failure at any point of the receipt therefore leaves, after boot, either the frame still acceptable or its body held and released again, because the §8 commit leaves exactly one loadable generation at every power-loss point (v0.3 line 674). The body reaches the application if the session loads at a boot; a session that does not load releases nothing.

### §8.6.1 Layout

The core codec (version 3, `crates/cairn-core/src/codec.rs:136`) is unchanged. A record that holds a body carries a wrapper, outside the codec, in front of the codec's bytes:

#### Record wrapper: held body

| Field | Bytes | Description |
|---|---|---|
| tag | 1 | 0x83: held-body wrapper around codec version 3 |
| epoch | 4 | u32, big-endian: the §7.2 epoch of the entry that opened the frame |
| counter | 4 | u32, big-endian: the §7.2 counter of that entry |
| len | 2 | u16, big-endian: length of content, 1 to 65,480 |
| content | len | The user message content: the application message without its application type byte (§7.8.1) |
| inner | variable | The codec's version-3 hot bytes, decoded strictly by the unchanged codec |
| Total | 11 + len + inner | |

65,480 is the largest content of any profile: the fast link's 65,535-byte frame (v0.3 line 995) minus 21 (line 484), minus 33 (line 516), minus the application type byte (§7.8.1).

**Decoding.** A record whose first byte is 0x03 is decoded by the codec as in v0.3 and holds no body. A record whose first byte is 0x83 holds one body: `len` 0 or above 65,480, a truncated wrapper, or inner bytes the codec does not decode make the record fail to decode (S-02, the session is lost, shown), never a partial state. Decoding does not depend on the running configuration or profile. There is no wrapper with no body, so one state has one encoding. A build without this section reads 0x83 as an unknown codec version (S-02).

### §8.6.2 Identifier

| Field | Bytes | Description |
|---|---|---|
| th | 32 | The session's transcript hash (§6.3; SHA-256 output, v0.3 line 49; stored in the cold record, line 625) |
| dir | 1 | Direction of the chain the frame was received on: 0x00 I to R, 0x01 R to I (§1) |
| epoch | 4 | u32, big-endian, as in the wrapper |
| counter | 4 | u32, big-endian, as in the wrapper |
| Total | 41 | |

The identifier is computed by the receiver and never carried by any frame, statement, mailbox message or carrier. It is the same at every release of one body, across reboots and cuts, and differs between the two directions of one session.

### §8.6.3 Commit points, release, the signal and removal

1. **Receipt.** At §7.4 step 7, once every decision row has passed (steps 1 to 6, §7.8's K-rows, the §9 rows including the halting rows) and the content fits the budget, the body is added to the session's hot state. The receipt commit (§8 steps 1 to 4) writes it with the consumed entry in one hot record. The held body and its mark are part of the receipt's undo point, together with the codec state. If the commit did not return, whether refused without stopping the store or failed, the session's held body and mark are restored as they were before the frame, and nothing is released in that call.
2. **Release in the call.** After the receipt commit returned, the content is output as `Received { peer, id, body }`. Commits made later in the same call (the emission commit of a DATA_RK) still carry the body. If such a later commit fails, the release is not withdrawn.
3. **Release at boot.** After boot's commits returned (v0.3 lines 679 to 681), the held body of every loaded session is output, unmarked, in session order, before any other output for that session. The boot commits carry the body.
4. **The signal.** `kept(id)` commits nothing. If a loaded session holds a body under exactly that identifier, it marks that body in RAM; otherwise it changes nothing and reports that the id is not held. The mark is not stored and is lost at a reboot.
5. **No removal before the mark.** Every commit of a session holding an unmarked body writes the body, and every boot releases it again. While it is unmarked, row H-05 applies.
6. **Removal.** The first commit of that session that begins after the mark writes the record without the body. That commit may be the next receipt, which holds the new body in the same commit, a send, or any other commit.
   - At each `tick`, the node makes a hot commit of its own for every loaded session still holding a marked body, whatever the session's state (Pending, Paired, holding a boot RESYNC, halted by a protocol row, capped).
   - It does so before the release of held boot RESYNCs and before any other tick work of that session.
   - A session halted in RAM (its state no longer trusted after a failed restore) makes no commit. Its body stays until the reboot, which releases it again.
   - A removal refused without stopping the store is retried at every tick and shown once (H-02). One that stops the store is resolved by the reboot, whose boot releases the body again (H-03).
7. **The platform's duties.**
   - **Store, then signal.** For each `Received`, the platform stores the body durably (so that it survives a power loss), then calls `kept(id)`. A platform that signals before its write is durable can lose the body. A platform that never signals stalls that session's receive side (H-05), and the body stays on the flash with no time bound.
   - **Recognise repeats.** The platform recognises an identifier it has already stored as the same message and signals again. It remembers durably at least the last released identifier of each session, because only the latest body of a session can be released again.
   - **Mailbox client.** A mailbox client stores and signals each released body before it offers the next cell. One that does not sees `Kept` for the next cell of that session and loses nothing within the relay's retention.
8. **Late redelivery.** A body is released again, under the same identifier, at a boot whose loaded record still holds it. That happens:
   - after a cut before the signal;
   - after a cut between the signal and the removing commit's record program;
   - after a cut in the removing commit before its record program;
   - while a refused removal (H-02) has not been retried with success;
   - when no commit and no tick followed the signal before the reboot;
   - for a session halted in RAM;
   - after a rollback of the flash (P7).

At most one body is held per session at one time. A later body can arrive only in a receipt commit, and a session holding an unmarked body takes no frame. A receipt commit after the mark removes the earlier body and holds the new one.

### §8.6.4 Budget

A content of `len` bytes is held only if `11 + len <= record_plaintext_bytes - hot_bound()`, where `record_plaintext_bytes` is declared by the platform: the largest core hot bytes its hot record slots hold, **excluding** the 27-byte record frame (v0.3 line 639) and the 46-byte hot envelope (`crates/cairn-store/README.md` line 188), so a slot holds `record_plaintext_bytes + 73` bytes; default 11,932 (v0.3 line 687). The node cannot measure its slots: an over-declared figure makes a receipt commit fail at its record program with `Io`, which stops the store, and this section does not prevent it and `hot_bound()` is the core codec's fullest version-3 hot record (10,317 bytes, from `crates/cairn-core/src/codec/hot.rs:26` to `:73`). The check is made before the receipt commit. A record therefore never exceeds the declared figure. A configuration under which no body could be held (`record_plaintext_bytes < hot_bound() + 12`) is refused at boot before any store access.

| Profile | max_frame (v0.3) | Largest content | Held at the default | Fullest hot bytes | Record slot (27-byte record frame, line 639; 46-byte hot envelope) |
|---|---|---|---|---|---|
| Meshtastic | 233 (line 992) | 178 | every body | 10,506 | 10,579 |
| MeshCore | 182 (line 993) | 127 | every body | 10,455 | 10,528 |
| Reticulum | 465 (line 994) | 410 | every body | 10,738 | 10,811 |
| Fast link | 65535 (line 995) | 65,480 | up to 1,604 bytes | 11,932 | 12,005 |

A content above the budget is delivered as in v0.3 (`Output::Deliver`, not held), counted and shown once per session; a power loss at the receipt commit's last step, or before the platform kept it, loses it as in v0.3. On a fast link most bodies may be above the default budget, so few of them are held there.

### §8.6.5 Failure rows

| ID | Where | Condition | Action | Commits |
|---|---|---|---|---|
| H-01 | Receipt, step 7 | The content is above the budget | Deliver as in v0.3; count; show "message not held" once per session | The receipt commit only |
| H-02 | Removal | The removing commit was refused without stopping the store | Keep the body; retry at every tick; show once | None |
| H-03 | Removal | The removing commit stopped the store | As for any commit (reboot); boot releases the body again, unmarked | Unknown until boot |
| H-04 | Boot | The configuration can hold no body | Refuse the configuration before any store access | None |
| H-05 | §7.4, after the tag lookup and K-04, before any trial | A session holding the frame's tag holds an unmarked body | Do not try the frame for that session: no AEAD trial, every entry kept; try the other sessions holding the tag as usual; `Kept` if none takes it; show "waiting for the platform to store a message" once per session until a mark. Not authenticated: the text must not blame the peer | None |

A configuration change between boots (the inbox switched off, the slot figure lowered, the profile changed) is not a failure: a held body is released, waits for its mark (H-05 applies even with the inbox off) and is removed as in §8.6.3; only new bodies follow the new configuration.

While H-05 applies, nothing the session holds changes, so every refused frame can still be opened after the mark. On the mailbox the refused cells stay at the relay (the client never deletes a `Kept` cell), the sender sees QUOTA once the queue's quota is full, and kept cells that outlive the relay's retention are erased and shown to the recipient as expired. On LoRa a refused frame is lost, and the session's later frames are lost too until a RESYNC lands (§7.6), because the sender advances beyond the look-ahead (v0.3 line 585).

### §8.6.6 What is erased and when

| Event | Erased | By |
|---|---|---|
| Removing commit returned | the body in the core's hot state (zeroized) and on the medium: the superseded key slot is destroyed in that commit's last step | §8 step 4 (v0.3 line 672) |
| Power lost in that last step, or the superseded slot failed its check twice there | the key slot that still opens a record holding it | boot (v0.3 line 679) |
| Session deleted or replaced | its held body, marked or not; an unmarked body is shown before the deletion's commit | the deletion (v0.3 line 688) |
| Session halted in RAM | nothing: it makes no commit; the reboot releases the body again | — |

Until one of these events, a held content is plaintext inside a record sealed under a wrapping key kept on the same flash, and if the platform never signals it stays so **with no time bound**: erasure, not secrecy against whoever holds the device (claim P11, not provided). Its erasure relies on the slot destroy (v0.3 line 684, unverified on the ESP32-S3). Copies released to the platform are outside this section. A session that does not load at a boot keeps its held body until it is deleted.

### §8.6.7 Properties for the model

- **IB1.** At every power-loss point of a receipt, after boot, either the frame's entry is held and no body is held for it, or the entry is consumed and the record holds its content (if within the budget), released under its identifier.
- **IB2.** Every release of one identifier carries the same content (absent a rollback of the flash, P7).
- **IB3.** After a removing commit returned, no boot releases that identifier.
- **IB4.** A record holds at most one body.
- **IB5.** Only application type 0x00 content of a full session, within the budget, is held.
- **IB6.** A record never exceeds `record_plaintext_bytes`, if the platform declared it truthfully.
- **IB7.** No commit that began before a body's mark removes it.
- **IB8.** While a session holds an unmarked body, no frame is tried for it and nothing of it changes.
- **IB9.** After a receipt whose commit did not return, the session's held body and mark are as before the frame.

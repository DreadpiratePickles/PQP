# Cairn wire specification v0.4, draft: receipt-durable delivery

**Status: DRAFT, not frozen, not reviewed after round 2.** Proposed text for specification v0.4, written on 2026-11-28 by the inbox design session (`stages/00_design/output/inbox_design.md`, which walks every cut point this text relies on). Round 2 applies the review `stages/03_verify/output/inbox_design_review.md` (INB-1 to INB-18) and the controller's direction: the body is removed without an application acknowledgement (design A0, rule (ii)); round 1's acknowledgement, capacity and full-inbox row I-01 are withdrawn from this text and kept in the design note's section 13. It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md`, which is not edited. On branch P=QP it would be adopted ahead of v0.4 by proposed ruling R7-C11 (the design note, section 12). No conformance unit reads this file yet; the units of the design note's section 11.1 would, and a change here would then re-freeze them.

Section numbers are those the text would take in v0.4. "v0.3 line N" cites the frozen file, whose SHA-256 at the time of writing is `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`. "§7.8" is `docs/spec-drafts/v0.4/capabilities.md`. Every size below is copied from the frozen text, the capabilities draft or the code, cited beside it. Nothing here changes a frozen key derivation, label, frame type, frame size, record version, store envelope version, core codec version or vector. Every property is by design, not reviewed.

This text applies to a full session (one created by a pairing; §7.8) on a node whose platform switched the inbox on (`NodeConfig::inbox`). A node with it off, and a legacy session, follow v0.3 and §7.8 unchanged.

## Changes to v0.3 text (each a ruling proposal for the owner)

- **§7.4 step 7 (v0.3 line 579).** "Deliver the body" becomes: "if the content of a user message (§7.8.1, application type 0x00) fits the byte budget (§8.6.4), add it to the session's record (§8.6.1) in the receipt commit; after that commit returned, release it to the application with its identifier (§8.6.2). A content above the budget is delivered as in v0.3." Commit before release is unchanged. Statements and every other application type are acted on as §7.8 says and are never held.
- **M2 (v0.3 line 613).** "The receiver releases at most one body per identifier (§8.6.2), and may release that body again under the same identifier until it is removed (§8.6.3)." M1 (line 611) is unchanged: the message key is erased in the receipt commit.
- **§8, line 624 (hot record contents).** The hot record may also hold one held body (§8.6.1).
- **§8 boot (lines 676 to 682).** A last step: once every boot commit returned, release the held body of every loaded session (§8.6.3).
- **§8, line 687 (record bound).** Unchanged at the default budget: every hot record stays within 11,932 bytes (§8.6.4).
- **R7-37 (i).** Unaffected: it concerns bodies a session sends.

## §8.6 Receipt-durable delivery

A user message a session has accepted is committed, in the same commit that consumes its entry, into that session's hot record, and is removed by the session's next commit or at the latest at the node's next tick after it was released. A cut or a store failure at any point of the receipt therefore leaves, after boot, either the frame still acceptable or its body held and released again, because the §8 commit leaves exactly one loadable generation at every power-loss point (v0.3 line 674). The body reaches the application if the session loads at a boot; a session that does not load releases nothing.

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

### §8.6.3 Commit points, release and removal

1. **Receipt.** At §7.4 step 7, after every decision row (steps 1 to 6, §7.8's K-rows, the §9 rows including the halting rows) has passed and the content fits the budget, the body is added to the session's hot state. The receipt commit (§8 steps 1 to 4) writes it with the consumed entry in one hot record. If the commit did not return, the hot state is restored as for any failed receipt and nothing is released in that call.
2. **Release in the call.** After the receipt commit returned, the content is output as `Received { peer, id, body }`. Commits made later in the same call (the emission commit of a DATA_RK) still carry the body.
3. **Release at boot.** After boot's commits returned (v0.3 lines 679 to 681), the held body of every loaded session is output, in session order, before any other output for that session. The boot commits carry the body.
4. **Removal.** A body counts as released once the call or the boot that output it returned. The first commit of that session made by a later call writes the record without it. At each `tick`, before its other work, the node makes a hot commit of its own for every session still holding a released body. The removal runs on a live, capped or halted session. A removal refused without stopping the store is retried at every tick and shown once; one that stops the store is resolved by the reboot, whose boot releases the body again.
5. **The platform** keeps every released body, by its own means, before it calls the node again, and treats a repeated identifier as the same message.

At most one body is held per session at one time: a later body arrives only in a receipt commit made by a later call, which is itself the removing commit of the earlier one.

### §8.6.4 Budget

A content of `len` bytes is held only if `11 + len <= record_plaintext_bytes - hot_bound()`, where `record_plaintext_bytes` is declared by the platform (the largest core hot bytes its hot record slots hold; default 11,932, v0.3 line 687) and `hot_bound()` is the core codec's fullest version-3 hot record (10,317 bytes, from `crates/cairn-core/src/codec/hot.rs:26` to `:73`). The check is made before the receipt commit. A record therefore never exceeds the declared figure. A configuration under which no body could be held (`record_plaintext_bytes < hot_bound() + 12`) is refused at boot before any store access.

| Profile | max_frame (v0.3) | Largest content | Held at the default | Fullest hot bytes | Record slot (27-byte record frame, line 639; 46-byte hot envelope) |
|---|---|---|---|---|---|
| Meshtastic | 233 (line 992) | 178 | every body | 10,506 | 10,579 |
| MeshCore | 182 (line 993) | 127 | every body | 10,455 | 10,528 |
| Reticulum | 465 (line 994) | 410 | every body | 10,738 | 10,811 |
| Fast link | 65535 (line 995) | 65,480 | up to 1,604 bytes | 11,932 | 12,005 |

A content above the budget is delivered as in v0.3 (`Output::Deliver`, not held), counted and shown once per session; a power loss at the receipt commit's last step, or before the platform kept it, loses it as in v0.3.

### §8.6.5 Failure rows

| ID | Where | Condition | Action | Commits |
|---|---|---|---|---|
| H-01 | Receipt, step 7 | The content is above the budget | Deliver as in v0.3; count; show "message not held" once per session | The receipt commit only |
| H-02 | Removal | The removing commit was refused without stopping the store | Keep the body; retry at every tick; show once | None |
| H-03 | Removal | The removing commit stopped the store | As for any commit (reboot); boot releases the body again | Unknown until boot |
| H-04 | Boot | The configuration can hold no body | Refuse the configuration before any store access | None |

A configuration change between boots (the inbox switched off, the slot figure lowered, the profile changed) is not a failure: a held body is released and removed as in §8.6.3, and only new bodies follow the new configuration.

### §8.6.6 What is erased and when

| Event | Erased | By |
|---|---|---|
| Removing commit returned | the body in the core's hot state (zeroized) and on the medium: the superseded key slot is destroyed in that commit's last step | §8 step 4 (v0.3 line 672) |
| Power lost in that last step, or the superseded slot failed its check twice there | the key slot that still opens a record holding it | boot (v0.3 line 679) |
| Session deleted or replaced | its held body, already released | the deletion (v0.3 line 688) |

Until one of these events, a held content is plaintext inside a record sealed under a wrapping key kept on the same flash: erasure, not secrecy against whoever holds the device (claim P11, not provided). Its erasure relies on the slot destroy (v0.3 line 684, unverified on the ESP32-S3). Copies released to the platform are outside this section. A session that does not load at a boot keeps its held body until it is deleted.

### §8.6.7 Properties for the model

- **IB1.** At every power-loss point of a receipt, after boot, either the frame's entry is held and no body is held for it, or the entry is consumed and the record holds its content (if within the budget), released under its identifier.
- **IB2.** Every release of one identifier carries the same content (absent a rollback of the flash, P7).
- **IB3.** After a removing commit returned, no boot releases that identifier.
- **IB4.** A record holds at most one body.
- **IB5.** Only application type 0x00 content of a full session, within the budget, is held.
- **IB6.** A record never exceeds `record_plaintext_bytes`.

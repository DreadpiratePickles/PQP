# Cairn wire specification v0.4, draft: the persistent inbox

**Status: DRAFT, not frozen, not reviewed.** Proposed text for specification v0.4, written on 2026-11-28 by the inbox design session (`stages/00_design/output/inbox_design.md`, which walks every cut point this text relies on). It is not part of the frozen specification `docs/spec/cairn-wire-v0.3.md`, which is not edited. On branch P=QP it would be adopted ahead of v0.4 by proposed ruling R7-C11 (the design note, last section). No conformance unit reads this file yet; the units of the design note's section 11.1 would, and a change here would then re-freeze them.

Section numbers are those the text would take in v0.4. "v0.3 line N" cites the frozen file, whose SHA-256 at the time of writing is `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`. "§7.8" is `docs/spec-drafts/v0.4/capabilities.md`. Every size below is copied from the frozen text, the capabilities draft or the code, cited beside it. Nothing here changes a frozen key derivation, label, frame type, frame size, record version, store envelope version or vector. Every property is by design, not reviewed.

This text applies to a node whose platform switched the inbox on (`NodeConfig::inbox`); a node with it off follows v0.3 and §7.8 unchanged.

## Changes to v0.3 text (each a ruling proposal for the owner)

- **§7.4 step 7 (v0.3 line 579).** For a node with the inbox on, "deliver the body" becomes: "add the content of a user message (§7.8.1, application type 0x00) to the session's inbox (§8.6) in the receipt commit; after that commit returned, release it to the application with its identifier (§8.6.2)". Commit before release is unchanged. Statements and every other application type are acted on as §7.8 says and never enter the inbox.
- **§7.4, after step 2 (tag lookup).** Row I-01 (§8.6.5) is evaluated once the frame's tag is found held by a session and after K-04, before any AEAD trial.
- **M2 (v0.3 line 613).** For a node with the inbox on: "The receiver releases at most one body per identifier (§8.6.2), and may release that body again under the same identifier until the application acknowledges it." M1 (line 611) is unchanged: the message key is erased in the receipt commit.
- **§8, line 624 (hot record contents).** The hot record also holds the inbox section (§8.6.1).
- **§8, line 687 (record bound).** The bound of the hot record plaintext grows by `1 + capacity x (10 + max_body - 1)` (§8.6.4).
- **§8, line 688 (deletion).** Deleting or replacing a session also discards its inbox (§8.6.6), shown first.
- **§8 boot (lines 676 to 682).** A last step: once every boot commit returned, release every inbox entry of every loaded session (§8.6.3).
- **§13.** Row I-01 (§8.6.5) is added as a node row, outside `FailureId`, as the K-rows are.
- **R7-37 (i).** Unaffected: it concerns bodies a session sends. The inbox is a rule of its own (§8.6).

## §8.6 The persistent inbox

A user message a session has accepted is committed, in the same commit that consumes its entry, into an inbox section of that session's hot record, and stays there until the application acknowledges it. A cut or a store failure at any point of the receipt therefore leaves either the frame still acceptable or its body in the inbox, because the §8 commit leaves exactly one loadable generation at every power-loss point (v0.3 line 674).

### §8.6.1 Layout

The section follows the last section of the core codec's hot record plaintext (`crates/cairn-core/src/codec/hot.rs`).

#### Record section: inbox

| Field | Bytes | Description |
|---|---|---|
| count | 1 | Entries that follow, 0 to `capacity` (§8.6.4) |
| entry | count x (10 + len) | Entries in strictly increasing (epoch, counter) order, table below |
| Total | 1 + sum of (10 + len) | |

#### Record section: inbox entry

| Field | Bytes | Description |
|---|---|---|
| epoch | 4 | u32, big-endian: the §7.2 epoch of the entry that opened the frame |
| counter | 4 | u32, big-endian: the §7.2 counter of that entry |
| len | 2 | u16, big-endian: length of content, 1 to `max_body - 1` (§7.8.4; K-05) |
| content | len | The user message content: the application message without its application type byte (§7.8.1) |
| Total | 10 + len | |

**Codec version.** A hot record whose inbox is empty is written with the core codec version 3 (`crates/cairn-core/src/codec.rs:136`) and no inbox section, byte for byte as today. A record with at least one entry is written with version 4 and the section. A version-3 record reads as an empty inbox. A build that does not know version 4 shows `SessionLost` for that session (its existing rule). The §8 record version (0x01) and the store's hot envelope are unchanged.

**Decoding.** count above `capacity`, entries out of order or repeated, len 0 or above the session's `max_body - 1`, or bytes left over: the record does not decode, and the session is lost as for any record that does not decode (shown). Never a partial inbox.

### §8.6.2 Identifier

| Field | Bytes | Description |
|---|---|---|
| th | 32 | The session's transcript hash (§6.3; SHA-256 output, v0.3 line 49) |
| epoch | 4 | u32, big-endian, as in the entry |
| counter | 4 | u32, big-endian, as in the entry |
| Total | 40 | |

The identifier is computed by the receiver and never carried by any frame, statement, mailbox message or carrier. It is the same at every release of one entry, across reboots and cuts.

### §8.6.3 Commit points and release

1. **Receipt.** At §7.4 step 7, after every decision row (steps 1 to 6, §7.8's K-rows, the §9 rows) has passed and before the receipt commit, the entry `(epoch, counter, content)` is added to the session's inbox in RAM. The receipt commit (§8 steps 1 to 4) writes it with the consumed entry in one hot record. If the commit did not return, the RAM state is restored as for any failed receipt and nothing is released in that call.
2. **Release.** After the receipt commit returned, the content is released as `Received { peer, id, body }`. The node never releases a body from an entry that is not in a returned commit or a loaded record.
3. **Acknowledgement.** `ack(peer, ids)` removes every listed entry the session holds in one hot-record commit (§8 steps 1 to 4), whether the session is live, capped or halted. Ids not held are counted, not an error. If the commit did not return, nothing is acknowledged.
4. **Boot.** After boot's commits returned (v0.3 lines 679 to 681), every entry of every loaded session is released, in session order, then (epoch, counter) order, before any other output of that boot.
5. **Pull.** `inbox(peer)` lists the session's entries and commits nothing.

### §8.6.4 Bounds

`capacity`: 1 to 16 entries per session; default 4 on the Meshtastic, MeshCore and Reticulum profiles and 1 on the fast link profile (v0.3 lines 992 to 995). The hot record plaintext bound of v0.3 line 687 (11,932 bytes) grows by at most `1 + capacity x (10 + max_body - 1)`, with `max_body = max_frame - 21 - 33` (§7.8.2; 21 from v0.3 line 484, 33 from line 516):

| Profile | max_frame (v0.3) | max_body - 1 | Default capacity | Bound grows by |
|---|---|---|---|---|
| Meshtastic | 233 (line 992) | 178 | 4 | 753 |
| MeshCore | 182 (line 993) | 127 | 4 | 549 |
| Reticulum | 465 (line 994) | 410 | 4 | 1,681 |
| Fast link | 65535 (line 995) | 65480 | 1 | 65,491 |

A platform sizes its hot record slots for the grown bound.

### §8.6.5 Failure rows

| ID | Where | Condition | Action | Commits |
|---|---|---|---|---|
| I-01 | §7.4, after the tag lookup and K-04, before any trial | The session holding the tag has `capacity` inbox entries | Refuse the frame: no AEAD trial, every entry kept, disposition `Kept`; show "inbox full" once per session until an acknowledgement frees an entry. Not authenticated: the text must not blame the peer. With no held tag, M-03 (silent) | None |
| I-02 | `ack` | The ack commit did not return | Nothing acknowledged; the store is poisoned as for any commit; the entries stay listed | Unknown until boot |
| I-03 | Boot | The node's inbox setting differs from the one a loaded session's record was written with, and entries wait | Keep and release the entries; with the inbox off, add none; show it | None |
| I-04 | Session deletion or replacement | Entries wait | Show the count before the deletion's commit; the commit discards them | The deletion's |

I-01 stops the whole receive side of that session (user messages, statements, DATA_RK and §9 frames), so no skipped key is evicted (v0.3 line 586), no RESYNC window moves (line 605) and no ratchet steps while the inbox is full.

### §8.6.6 What is erased and when

| Event | Erased | By |
|---|---|---|
| Ack commit returned | the acknowledged contents, in RAM and on the medium: the superseded key slot is destroyed in that commit's last step | §8 step 4 (v0.3 line 672) |
| Power lost inside the ack commit's last step | the key slot that still opens a record holding them | boot (v0.3 line 679) |
| Session deleted or replaced | every waiting content of that session, unacknowledged (I-04) | the deletion's commit (v0.3 line 688) |

Until one of these events, an accepted content is plaintext inside a record sealed under a wrapping key kept on the same flash: erasure, not secrecy against whoever holds the device (claim P11, not provided).

### §8.6.7 Properties for the model

- **IB1.** At every power-loss point of a receipt, after boot, either the frame's entry is held and no inbox entry exists for it, or the entry is consumed and the inbox holds its content under its identifier.
- **IB2.** Every release of one identifier carries the same content (absent a rollback of the flash, P7).
- **IB3.** After an acknowledgement's commit returned, no boot releases that identifier.
- **IB4.** A session never holds more than `capacity` entries.
- **IB5.** Only application type 0x00 content enters the inbox.

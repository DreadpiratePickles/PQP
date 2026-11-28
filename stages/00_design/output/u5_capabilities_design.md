# U5: authenticated per-session capabilities (design note and proposed ruling R7-C8)

**Plan unit.** U5 of `docs/superpowers/plans/2026-11-25-p-eq-qp.md`, finding F3 of the outside assessment (`research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`, row F3): "`session/send.rs:35-37` checks only the sender's local `profile.max_frame`. `FAST_LINK` ... permits 65,535-byte frames but retains 249-byte chunks. Mismatched peer profiles can silently discard traffic. Fix: authenticate per-session capabilities during establishment or an upgrade exchange ... Fail explicitly on incompatible versions; never silently drop."

**Status.** Design by a session that does not implement (2026-11-26, branch `pqp/u5-design`). Round 2 (same day) applies the oracle review `stages/03_verify/output/c8_oracle_review.md` (ACCEPT WITH CHANGES, findings C8O-1 to C8O-16) and the controller's rulings on it; the "Round 2" section at the end maps every finding. Round 3 (2026-11-27, branch `pqp/u5-round3`) applies the delta review (C8O-17 to C8O-25) and the controller's rulings on it; the "Round 3" section at the end maps them. The controller records the ruling; this note does not edit `revision7_rulings.md` or `decisions.md`. The frozen specification `docs/spec/cairn-wire-v0.3.md` is not edited; the v0.4 text is a draft at `docs/spec-drafts/v0.4/capabilities.md`. Oracle: `conformance/tests/c8.rs`, `conformance/tests/c8/units.rs`, the API target `conformance/tests/c8_api.rs`, loop files in `stages/02_build/loop/c8/`.

**Owner's instruction of 2026-11-25** (`decisions.md`, "Owner instruction, branch P=QP", ruling 4): mailbox descriptors are encrypted application control messages carried in DATA, not a new core frame type. This design follows the approach of ruling 4 for capability statements (C8O-15: the ruling names mailbox descriptors only).

## 1. The defect, in the code and in the text

- **Sender.** `Session::send_check` (`crates/cairn-core/src/session/send.rs`) refuses a body only when `body + 21 + 33 > self.profile.max_frame`, the sender's own profile (R7-11). It knows nothing of the peer.
- **Receiver.** `Session::on_frame` (`crates/cairn-core/src/session.rs`, "Steps 1 and 2") and `Node::on_carrier` (`crates/cairn-core/src/node/carrier.rs`) return before the tag lookup when `frame.len() > self.profile.max_frame`: the node outputs nothing, counts nothing and audits nothing. §13 has no row for this case (M-01 is "Frame shorter than 21 bytes", line 1026), so the code reuses M-01 for it.
- **Result.** A node on the fast link (65,535 bytes, §12 line 995) sending to a node on Meshtastic (233 bytes, line 992) is told "sent" for any body up to 65,481 bytes; the peer drops every frame above 233 bytes with no trace on either side. That is the silent drop F3 names.
- **What the text says.** §7.1 line 504 bounds the DATA body by "the carrier's frame limit minus 21 (§12)", and §12 line 988 says "Each profile fixes the largest Cairn frame". Neither says what a sender does when the two ends sit on different carriers, and §2 line 28 says "Nothing is negotiated on air."

## 2. The design in six lines

1. Each side of a full session sends, inside an ordinary DATA frame, a **capability statement**: version, generation, acknowledged generation, maximum frame, maximum body, chunk payload, fragmentation bits, carrier feature bits. The first byte of every DATA body becomes an **application type** (0x00 user message, 0x01 capability statement), inside the ciphertext.
2. A sender obeys `min(own, peer's stated)` limits. No user body is sent until the peer has acknowledged one of this side's statements, and none is delivered from a peer whose statement this side has never accepted (the **exchange gate**, K-09). Every valid statement accepts the **floor**, three fixed numbers copied from the MeshCore row of §12 (182-byte frames, 128-byte body field, chunk payload 155), so statements and RESYNCs always fit. A body above the limit is `BodyTooLong` at the sender, before any change.
3. A statement is accepted only if its generation is above the last one accepted from that peer (or equal with identical capabilities, a resend); an older or conflicting one is refused with no capability change; an unknown version or a missing required capability is an explicit error that delivers nothing. An acknowledgement above the own generation shows that this side's store went back: the own generation moves above it and is restated. Accepted state is in the hot record, committed before anything is released.
4. Statements leave only at `Node::tick`: the first tick after pairing (I) or promotion (R), resends while unacknowledged at a paced interval, and an answer at the next tick to an accepted statement that asks for one. The install, the pairing wiring and every other output are unchanged.
5. A frame longer than the receiver's own stated maximum whose tag the receiver holds is a counted, shown failure (K-04) instead of a silent return; every other capability failure is a §13-style row (K-01 to K-09) that the node shows as `Status::Capability(id)`.
6. Because of the gate, a build with the envelope never delivers a body from a build without it (that build never states) and never sends one to it; the user sees K-09. No frozen derivation, label, size or vector changes.

## 3. What v0.3 lets us do without a new frame type, and what needs v0.4

**v0.3 allows, with no change to any frame, size, label or failure row:**

- A DATA body is "user message, at least 1 byte" (§7.1 line 494, table "Frame: DATA plaintext" line 504) and travels as AEAD ciphertext with `AAD = type || tag` (§7.1 line 486). Any byte placed first in the body is therefore encrypted, authenticated by the message entry, and invisible on air. That is the "type byte inside the ciphertext" v0.3 permits: an application-level type byte, not a frame type.
- Every DATA frame is used once and a replay finds no tag (§7.4 line 581); a frame is accepted only after the commit (§7.4 step 7); a DATA_RK body may be empty (line 514). An application above the core could already carry a statement in a body under these rules.

**v0.3 does not allow, and v0.4 must say (amendments for full sessions, not readings of v0.3; C8O-15):**

1. The core treating any DATA body as something other than a user message: §7.4 step 7 says "deliver the body to the user". The application type byte, the user/statement split, and "a statement is never delivered" are v0.4 text (draft §7.8.1).
2. A sender limit other than its own carrier's: line 504 says "the carrier's frame limit". The rule "the smaller of the sender's profile and the peer's statement, and the floor before it" is v0.4 text (draft §7.8.4).
3. Anything stated on air: §2 line 28 "Nothing is negotiated on air." A statement changes no suite, key, label or derivation, and is sent only inside an established session; v0.4 must still qualify the sentence (draft "Changes").
4. A receiver refusing an authentic frame or body that v0.3 accepts, and a reported (not silent) refusal of an oversize frame: new failure rows K-01 to K-08 (draft §7.8.6). §13's rows stay as they are; the code keeps the new rows outside `FailureId` (whose list a conformance test pins to §13), as it already does for R-05 and R-06 (`RuledFailure`, `error.rs`).
5. The hot record listing capability state: §8 line 624 lists what a hot record holds ("message chains, entries, windows, leases, resync state and counters"). v0.4 adds "capability state" (draft §7.8.7).
6. Refusing to send or deliver user messages before the statements are exchanged (the exchange gate, row K-09, draft §7.8.5). This is application behaviour inside the session; it changes no derivation.

**Why not a new frame type.** Ruling 4 of 2026-11-25 takes that approach for mailbox descriptors, and this design follows it. With proposal C4a (type inside the ciphertext, `docs/spec/proposals/v0.4-simplification.md`), a new inner type would cost no byte; without C4a, a new outer type would add a type code visible on air and a new §7.4 step 2 range. The application type byte costs one byte of every user body and needs neither.

**Rejected alternative (B): an escape byte.** Reserve one first-byte value (say 0xC0) for control and escape user bodies that start with it. It costs nothing for most messages, but it infers the type from content, makes the largest user body depend on its first byte, and gives every later control message (mailbox descriptors, ruling 4) a parser with two meanings for one byte. Not chosen.

## 3a. Mixed builds (C8O-2, controller's ruling: bind the envelope before the first body)

**The problem.** A build with the envelope and a build without it read each other's bodies wrongly and silently: a v0.3 body that starts with 0x00 is delivered one byte short, one that starts with 0x01 and has 19 bytes moves capability state, and in the other direction every statement reaches the v0.3 user as 19 bytes of text. The codec bump of section 9 forces a re-pairing on an upgraded device, and that re-pairing can be with a device that was not upgraded.

**Constraint (controller, round 2).** No frozen key derivation, label, size or vector may change; that is the owner's. The first round-2 draft bound an envelope revision into the pairing root (`ctx = u8(mode) || 0x01` in §6.3); it changes the frozen pairing derivation and fails the pinned `pairing_derive` test, so it is withdrawn here and kept below only as an option for the owner.

**Mechanism: the exchange gate (draft §7.8.5, row K-09).** Inside a full session:

- *Sender.* No user body is sent until the peer has acknowledged one of this side's statements (`acked > 0`). A user send before that is refused at the interface before any state changes, `CoreError::Capability(K09)`; `send_check`'s order becomes Halted, Pending, BodyEmpty, K-09, BodyTooLong, cap.
- *Receiver.* An authentic user message (type 0x00) from a peer whose statement this side has never accepted (stored peer generation 0) is K-09: dropped (entry erased and committed), counted, shown, nothing delivered.
- *Why it costs a conforming pair nothing.* A peer acknowledges only after it has accepted this side's statement, and this side accepts the statement that carries the acknowledgement. So when a side's gate opens for sending, the peer's gate is already open for delivering, and this side's own receive gate is open too. No user message of a conforming peer is ever refused by K-09. The exchange takes the first ticks after pairing: I's statement, R's answer (I may now send), I's answer (R may now send).
- *Why it closes the silent case.* A build without the envelope never sends a statement. So every body it sends is refused loudly here: K-09 if it starts with 0x00 (not delivered one byte short), K-07 for any byte 0x02 to 0xFF (all text), K-02 or K-01 if it starts with 0x01; nothing of it is delivered. This side's user is refused at the first send (K-09), so nothing this side's user writes reaches a reader that would misread it. The old build still receives this side's statements: a text-only old build shows each to its user as 19 bytes of odd text, and an old wallet-link node hands it to its ferry, which refuses it (the 19 bytes `0x01 0x01 ...` read as a ferry piece whose count exceeds `MAX_PIECES`, `crates/cairn-wallet-link/src/ferry.rs`). That build cannot be changed; what it does is visible or a refusal, and nothing of this side's user is lost to it, because this side sends no user message.
- *Bounded time.* The K-09 is immediate: at this side's first user send, and at the first body from the old peer.
- *What it does not close.* A body from the old build that is itself a valid statement: exactly 19 bytes, starting 0x01 0x01, flags 0 or 1, a non-zero generation, every field in range. It would be accepted as a statement and open the receive gate, and later v0.3 bodies that start with 0x00 would then be delivered one byte short. No text body starts with 0x01 (a control character), but a binary application can: this repository's own wallet link starts every ferry piece with 0x01 0x01 (version 0x01, kind 0x01, `crates/cairn-wallet-link/src/ferry.rs` lines 14 and 50 to 64). The review computed the shape (delta review, "Silent cases and K5"): only the last piece of a message, exactly 19 bytes, index 255 of count 256, of an epoch other than 0, with data bytes in the statement ranges; roughly 10^-4 of the near-32 KB messages and none of the others. What such a piece can do when accepted as a statement: open both gates, lower the peer limits this side obeys to no less than the floor, and move the own generation (its `ack_generation` is almost always above 1, so K-06 is shown; at 2^32 - 1 it is K-08). It delivers nothing in practice: old text never starts with 0x00, old ferry bodies start with 0x01 and are refused as statements, and a new user body (`0x00 || ...`) fails the old ferry's version check. This is the recorded residue (draft property K5); no v0.3 device is deployed (U7-S1 (b)), and every device re-pairs after the upgrade (section 9).
- *Cost.* No user message moves until the statements are exchanged, so the floor no longer carries user traffic; it remains the lower bound of every valid statement, so statements and RESYNCs always fit. A peer with another statement version (K-02) cannot exchange user messages at all until both run one version: the gate stays shut and both users see it (K-02, K-09). This replaces O4's round-1 "continue at the floor".

**Needs owner: changes the frozen pairing derivation. Option for v0.4, not part of R7-C8.** Bind the envelope revision into the pairing root: v0.4 §6.3 line 325 with `ctx = u8(mode) || u8(revision)` instead of `u8(mode)`. A mixed pairing would then fail at R's check of `conf_I` (P-07, line 1059) before either device saves a session, which also closes the residue above. It changes `K_conf`, `S_0` and `B_init` for every pairing, the pinned test `crates/cairn-core/tests/pairing_derive.rs::components_in_the_spec_order_and_keys_from_rk0`, and possibly the §16 vectors, the models and `conformance-pairing`; only the owner can decide it.

**Tests.** Units `c8-no-user-body-before-the-exchange` (the gate between two conforming nodes, step by step) and `c8-old-build-peer-is-never-delivered` (the test plays a build without the envelope: every body refused loudly, none delivered whole or short, every send refused); `c8-mismatched-profiles-deliver-or-fail-loudly` and `c8-statements-leave-only-at-tick` check the gate too; `c8_api_node_views` checks `Node::max_user_body` is `None` while the gate is shut.

## 4. The capability statement

Byte layout (draft §7.8.2, "Frame: capability statement"); integers are big-endian (§1 line 14). The statement is the content of an application message of type 0x01, so a DATA body carrying it is `0x01 || statement`, 19 bytes, and the DATA frame is 40 bytes (21 + 19, §7.1), well under the floor.

| Field | Bytes | Meaning |
|---|---|---|
| version | 1 | 0x01. Any other value: K-02 |
| flags | 1 | bit 0 `wants_ack`: the sender has not yet seen its own generation acknowledged. Bits 1 to 7 must be 0 (K-01) |
| generation | 4 | u32, 1 to 2^32 - 1 (0 is K-01): 1 for the first statement of a session, higher on every change of the capability fields. Never reused with other fields, except in the rollback case of property K4 |
| ack_generation | 4 | u32, the highest generation of the peer's statements this side has accepted; 0 for none |
| max_frame | 2 | u16, the largest §7 frame this side accepts |
| max_body | 2 | u16, the largest DATA or DATA_RK `body` field (the application type byte included) this side accepts |
| chunk_payload | 1 | u8, the largest §11 chunk payload this side accepts |
| fragmentation | 1 | bit 0: this side reassembles §11 CHUNK objects (required: clear is K-02). Bits 1 to 7: reserved, sent as 0, ignored on receipt |
| features | 2 | carrier feature bits: none defined in v0.4 Stage 0; sent as 0, ignored on receipt |

**What each side states.** `Capabilities::of(profile)`: `max_frame` = the profile's largest Cairn frame (§12 table column 2), `max_body` = `max_frame - 21 - 33` (R7-11's sender limit, so every body fits DATA_RK), `chunk_payload` = the profile's P (§12 column 4), `fragmentation` = 0x01, `features` = 0. For the fast link that is 65,535 / 65,481 / 249; for MeshCore 182 / 128 / 155.

**Checks, in this order (C8O-3, C8O-12; draft §7.8.2).** Empty content: K-01. Version not 0x01: K-02, whatever the length (a later version keeps the version byte first, so a longer or shorter later statement is "peer incompatible", not "malformed"). Length not 18: K-01. A flag bit 1 to 7: K-01. Generation 0: K-01 (with "none accepted" stored as 0, a generation-0 statement would otherwise be compared with nothing). A field outside its range: K-01, where the ranges are `floor.max_frame <= max_frame`; `floor.max_body <= max_body <= max_frame - 54`; `floor.chunk_payload <= chunk_payload <= min(249, max_frame - 27)` (249 is the §11 maximum, line 970; 27 is the 21-byte frame overhead plus the 6-byte chunk header, line 963). Fragmentation bit 0 clear: K-02. The lower bounds are what makes the floor safe: no valid statement can ask for less than the sender already uses before it arrives.

**Why a generation, when frames already resist replay.** A frame's entry is erased on use (§7.4 line 581), so a byte-identical replay finds no tag. But frames are accepted out of order: the look-ahead block (§7.5 line 585), up to 64 skipped keys (line 586) and a retained epoch (line 590) all accept an older frame after a newer one, and a store-and-forward relay chooses the order. Without a generation, a statement held back by a relay and delivered after a newer one would roll the peer's view back. Skipped keys survive a reboot (§7.5 line 587), so the accepted generation must be stored too.

**Own rollback (C8O-6, controller's ruling: reverse the round-1 choice).** The own generation is committed before any statement carrying it leaves, so an authentic acknowledgement of a generation above the own one means this side's store went back (§8 line 690, `docs/pq-claims.md` P7), or the peer lies. Then: the own generation becomes the acknowledged value + 1, with the own capability fields unchanged; the own statement is owed and sent at the next tick whatever the interval; the node shows `Capability(K06)` once for that statement; `acked` is set to the acknowledged value, which stays below the new own generation, so the restatement is owed, and which shows the peer has accepted a statement of this side, so the exchange gate opens (controller's ruling of round 2: a K-06 statement is authentic and from a peer with the envelope, and counts as accepted). The statement's capability fields are authentic and only constrain this side, so they are judged by the ordinary generation rule and taken if newer. If the acknowledged value is 2^32 - 1, the own generation cannot pass it: K-08 (section 8). Whole-image rollback is not otherwise addressed and K-06 is not claimed as detection.

**What K4 admits.** After a rollback the node can, before it hears the peer, state again a generation it had already stated with other fields (it cannot know). The peer refuses that as K-03 (equal generation, other fields, or older) and keeps the fields it holds, which are limits this side once stated; frames the peer sends under them that exceed the current limits are refused loudly here (K-04, K-05). The first peer statement that acknowledges a generation above the own one ends this. One case is not ended by it: the peer had accepted, but not yet acknowledged in the statement this side receives, exactly the generation this side moves to. The peer then refuses the restatement (K-03, shown at the peer) and acknowledges that generation as its own; a later profile change or a re-pairing ends it. Draft property K4 states it.

## 5. How it is carried

- **Application envelope (v0.4, draft §7.8.1).** In a full session every DATA body and every non-empty DATA_RK body is `app_type (1) || content`. 0x00: user message, content at least 1 byte (an empty one is M-06, as an empty DATA body is today, line 1031); delivered as `content`. 0x01: capability statement; never delivered. Any other value: K-07, dropped, never delivered (fail closed: an unknown control message from a newer build is not shown to the user as text).
- **Scope.** Full sessions only: every session `Session::establish_full` and the node make. The legacy epoch-0 constructors (`Session::establish`, feature `test-hooks`, never served by the node, "Stored records without a ratchet (the retired epoch-0 path) are not served", `node.rs`) keep v0.3 bodies and v0.3 limits, so the M2, M3 and C7 suites that drive them are unchanged.
- **§11 objects (C8O-10).** An object that §11 reassembles and delivers to the user is an application message too: its first byte is the type, and an unknown type is K-07. M5 builds this; the draft says it now, so M5 cannot deliver objects without the check.
- **Order against the §9 rows (C8O-14).** The envelope checks and K-01 to K-03, K-05 to K-09 run at §7.4 step 6, after the AEAD and before any §9 ratchet row. A DATA_RK body refused by a K-row never reaches a §9 row; a DATA_RK body that passes them (a user message or a valid statement) reaches the §9 rows exactly as in v0.3, so a halting DATA_RK still halts. **C8O-19 (controller's ruling, fail closed):** a valid statement shown as K-06 or K-08 is not a refusal; it reaches the §9 rows like any valid statement, so a halting DATA_RK that carries one still halts (round 2's prototype returned before §9 for K-06; that is wrong). Unit `c8-halting-data-rk-statement-still-halts`, which also pins the contrast: a K-03 statement never reaches a §9 row. The halt tests that seal DATA_RK bodies by hand therefore gain only the type byte and keep `HaltedBy` (section 13).
- **Under the ratchet.** A statement is an application message sent through the §9.2 SEND row like a user body: DATA, or DATA_RK when that row makes a proposal or repeats one (§9.1 "Repetition", line 727, "in every DATA frame"). It is a message frame for the send cap (§7.6 line 603: "for a user frame, chunk or ACK"), so a capped session holds its statement until the cap is released. It counts as a frame wherever §9.1 counts frames sent (cadence (a), line 725), and not as "a frame carrying a user body" for the healing cadence (§2 line 61).

## 6. When it is sent, and loss

Persisted per session (section 9): own generation and own capabilities, the peer's accepted generation and capabilities, and `acked`, the highest own generation the peer has acknowledged. "Own statement owed" means `acked < own_generation`, read from stored state, so it survives a reboot.

1. **Creation.** A new full session starts at own generation 1 with `Capabilities::of(profile)`, no peer statement, `acked` 0: owed.
2. **Only `tick` releases statements (C8O-16).** `Node::install_session`, `Node::boot`, `send` and `on_carrier` never output a statement; `Node::tick` asks each Paired session whether a statement is due. Why: `Node::save` (`crates/cairn-core/src/node/wiring.rs`, lines 726 to 731 at the reviewed tip) stores each `Output::Carrier` of `install` in the single slot `wiring.hello`, so the last one wins, and `PairEffect::SendHello` (lines 665 to 671) sends that one frame over the pairing link as a §12 record and by carrier. The round-1 design put the statement after the hello in the install outputs, so the statement went on the link in place of the hello. Releasing it at the first tick keeps the install outputs, the pairing wiring and §6.4's "the hello goes over the pairing link" exactly as they are, and the existing tests `wiring_replace::the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` and `wiring_pair::r_is_pending_until_the_hello_promotes_it` stay the guard (the builder must not change them). The builder's target: I's first statement leaves at I's first `tick` after the install; R's at its first `tick` after its promotion (a Pending R sends nothing at a tick); after a boot, at the first tick. Unit `c8-statements-leave-only-at-tick`.
3. **Resend while owed.** An owed statement is released again (same generation, same capabilities, a new frame, so a new entry) when `caps_resend_gap_ms` has passed since the last statement frame that session released: 60,000 ms by default, doubling after each resend up to 3,600,000 ms; RAM only, restarting at boot and at a capability change, as the reply limiter of §7.6 (line 606, R7-24). Rate only, never a security decision.
4. **Acknowledgement.** Every statement carries `ack_generation`. Accepting one with `ack_generation > acked` raises `acked` (for a K-06 statement, to the acknowledged value, section 4). An **accepted** statement (C8O-4: "accepted", not "received") with `wants_ack` set leaves a reply owed: this side's own statement (with its `wants_ack` set only if its own is still owed), released at the next tick whatever the resend timer. A statement with `wants_ack` clear is not answered, so two sides that both hold acknowledgements stop: the exchange is two or three frames. A refused statement is not answered and its `ack_generation` is ignored.
5. **After a reboot.** Nothing is sent if the own statement is acknowledged and the profile is unchanged. If the profile changed (`Capabilities::of(config.profile)` differs from the stored own capabilities), the own generation becomes generation + 1 with the new capabilities, and the statement is owed. That generation is committed no later than the commit that seals the first frame carrying it (the boot commit if one is made, else the first commit of the session; review section 4); a second reboot before it derives the same generation and fields again, so nothing is reused. If the own generation is already 2^32 - 1, the change is not stated: K-08 is shown once, the old statement stands, and the session keeps working at the old statement while the receiver enforces its new profile (a re-pairing resets the generation).
6. **A long frame refused while owed (C8O-9).** A K-04 or K-05 for a session whose own statement is owed makes it due at the next tick, whatever the interval: the peer is evidently sending under limits this side no longer states. Unit `c8-refused-long-frame-makes-statement-due`.
7. **Loss.** A lost statement is resent by item 3; a lost reply is answered again when the peer resends (item 4); a lost final reply leaves the peer's own statement owed, so the peer resends and is answered. Until the statements are exchanged no user message moves (the gate, section 3a), and every user send is refused loudly (K-09), so loss delays the first user message and loses none; statements and RESYNCs fit the floor (section 7), so they are always deliverable.
8. **A send refused by K-09 (C8O-23, controller's ruling).** It makes the owed statement due at the next tick, whatever the resend interval, at most once per base resend gap (60,000 ms) since the last statement this rule made due. Without it, a relay that dropped every statement (they are recognisable by size and timing) and then stopped could leave a fresh pair gated until the resend ceiling (1 hour); with it, the exchange resumes at the next tick after a user tries to send. The phone's K-09 text says the exchange with this contact is not complete; it must not say "old build", which this side cannot know. Unit `c8-gated-send-makes-statement-due`.
9. **Over the open pairing link.** See "Exchange over the open pairing link" below.

## 7. Limits the sender obeys

With `own = Capabilities::of(profile)` and `peer` the accepted statement's capabilities (a user message is sent only once the gate is open, so a peer statement is always accepted by then; for every other frame a session sends before it, `peer` is the floor):

- `max_frame = min(own.max_frame, peer.max_frame)`;
- `max_user_body = min(max_frame - 21 - 33, peer.max_body) - 1` (one byte for the application type; R7-11 keeps every body within DATA_RK);
- `chunk_payload = min(own.chunk_payload, peer.chunk_payload, max_frame - 27)`; §11 already lets a sender choose any payload from 32 to 249 and the receiver takes it from the first chunk (lines 974 and 975), so this needs no §11 change. Chunks are M5's; this rule binds when M5 lands.

**The floor (C8O-7)** is three fixed numbers in draft §7.8.3, copied from the frozen specification and not referenced: `max_frame` 182 and `chunk_payload` 155 from the MeshCore row, v0.3 line 993 ("182 bytes: 184-byte payload ... minus a 2-byte MAC"; "155 = 182 - 21 - 6"), and `max_body` 128 = 182 - 21 - 33 (§7.1 "Frame: message" Total 21, "Frame: DATA_RK plaintext" Total 33). Source file `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`. A later §12 row, or a correction of line 993 (whose MAC size is marked UNSOURCED for `RAW_CUSTOM`), does not move the floor; a carrier below it needs a new statement version. The oracle reads the three numbers from the draft and checks them against the MeshCore row they cite. Every statement version must accept the floor (the lower bounds of section 4), which is what makes it safe to fall back to. Before the peer's statement is accepted no user body is sent at all (K-09, section 3a), so the floor bounds only statements, RESYNCs and other control frames.

`send_check`'s order is Halted, Pending, BodyEmpty, K-09, BodyTooLong, cap (section 3a); `BodyTooLong` is computed from these limits and changes nothing (R7-11, R9).

## 8. Receiver behaviour, refusals and loud failures

Every row rejects and delivers nothing (R9, §13 line 1022). No row sends anything on air; "show" means a status to this side's own user, never a reply (C8O-8). "Drop" erases the entry and commits it (§1 line 23, §7.4 step 6).

| Row | Condition | Action | State change |
|---|---|---|---|
| K-01 | Statement malformed: empty, length not 18, a flag bit 1 to 7, generation 0, or a field outside its range (section 4) | Drop, count (M-06's counter), show | Entry erased |
| K-02 | Statement version not supported (any length), or fragmentation bit 0 clear | Drop, show "peer incompatible" | Entry erased; the peer stays at the floor (or its last accepted statement) |
| K-03 | Statement generation below the accepted one, or equal with different capability fields | Drop, show | Entry erased |
| K-04 | A frame longer than this side's own `max_frame` whose tag a served session holds | Reject before any AEAD trial, count (`CapsView::oversize_frames`), show once per session until a frame of that session is accepted | None; entries kept (a forged long copy must not destroy the genuine frame's key, as M-04) |
| K-05 | An authentic DATA or DATA_RK body longer than this side's own `max_body` | Drop, count, show | Entry erased |
| K-06 | Statement `ack_generation` above this side's own generation, below 2^32 - 1 | Own generation set to it + 1 and restated at the next tick; show once; not counted | Entry erased; own generation set to a + 1 and `acked` to a; the statement's fields taken if its generation is newer; the exchange gate opens |
| K-07 | Application type not 0x00 or 0x01 | Drop, count, show | Entry erased |
| K-08 | The own generation cannot move: a capability change at 2^32 - 1, or an acknowledgement of 2^32 - 1 | State nothing new; show once per session per boot | None for the own statement |
| K-09 | Exchange gate (section 3a): an authentic user message from a peer whose statement this side never accepted; (sender) a user send before the peer acknowledged one of this side's statements | Receiver: drop, count, show. Sender: refuse the send | Receiver: entry erased. Sender: none |

- An oversize frame whose tag no served session holds stays silent: it is someone else's frame (M-03, line 1028).
- **K-04 is not authenticated (C8O-8).** It is decided before any AEAD trial, like M-04. Anyone on the carrier who holds a genuine frame the receiver has not yet accepted can pad it and make the receiver show K-04 for that peer, again after every accepted frame. No entry is consumed, so no message is lost; the harm is a false status. The phone's text must not say the peer is misconfigured. "Per session": during a replacing pairing a peer has two rows (`Node::install` with `CreateAs::Beside`), and each keeps its own mark.
- A resend (equal generation, identical capability fields) is accepted: it changes no peer capability, may raise `acked`, and is answered if `wants_ack` is set.
- K-02 does not stop the session, but the exchange gate stays shut, so no user message moves until both run one version; the status tells the user the peer runs an incompatible build. A K-02 statement is not acknowledged, so a newer peer keeps resending at its paced interval and keeps the user informed.
- K-05 amends R7-11's last sentence ("Receivers are unchanged and still accept a DATA body up to the frame limit minus 21") for full sessions only: a full-session receiver accepts what it stated. No conforming sender produces such a body. When the controller records R7-C8, R7-11's sentence should carry a pointer to it.
- The node shows each row as `Output::Status { peer: Some(peer), status: Status::Capability(id) }`. Today `Node::on_carrier` swallows authentic drops ("Authentic and dropped (M-05 to M-07), or halted by it. `Err(_) => {}`"); K-rows are the exception.

## 9. Store: what is persisted, and the record version

- **Hot record, 28 more bytes**: own generation (4), own capabilities (8), peer generation (4, 0 = none), peer capabilities (8), `acked` (4). **Layout, pinned by the adjusted F0 and M4b oracle units:** the 28 bytes follow the 12-byte counters row and precede the skipped-key section; integers big-endian; each 8-byte field set in statement order (max_frame u16, max_body u16, chunk_payload u8, fragmentation u8, features u16). A fresh full session stores own generation 1, peer generation 0, `acked` 0. In the code the state is a field `caps` of `SessionCounters`; the oracle does not pin the field's own members. **Impossible states do not decode (C8O-20, controller's ruling, fail closed):** a stored own generation 0, or `acked` above the own generation, is S-02 at the codec, so `Session::load` refuses the session as any unparseable hot record (draft §7.8.7). Round 3 builds the F0 fixture from a fresh session's stored state (`f0/state.rs::fresh_counters`, own generation 1) instead of `Default::default()`, so no build has to accept an impossible state; unit `c8-impossible-capability-state-does-not-decode`. No frozen unit or rule conflicts with this: K-06 sets own to a + 1 and `acked` to a; K-08 changes neither (draft §7.8.5 step 2, made explicit in round 3); a profile change raises only the own generation; the M4b fixture `limit::exchange` writes own 1, peer 1, `acked` 1. A session whose stored state shows a finished exchange (peer generation 1, `acked` 1) and whose own fields equal the booted profile's releases nothing at `Session::load` (the M4b fixture `limit::exchange` writes exactly that state). RAM only: the resend timer and its doubling, the reply owed, the K-04 count and its "shown" mark, the K-08 "shown" mark.
- **Why the hot record.** Accepting a statement and erasing its entry must be one commit (§7.4 step 7); the hot record is written by every receipt anyway (§8 line 624), and 28 bytes on a record of up to 10,289 bytes (the code's `codec::hot_bound()`, unit `f0-hot-bound-fullest`; 10,317 with them, measured by the review) keeps it well under the frozen bound of 11,932 bytes (§8 line 687), and inside that bound's "at most 100 bytes of status, cadence counters and A values" (counters and capability state are 40 bytes). The cold record would cost a cold program (up to about 7.3 KB) per statement.
- **Record version.** The §8 state record version byte (0x01, line 633, `cairn-store/src/record.rs:25`) and the store's hot envelope version (0x01, `record.rs:32`) do not change, so **nothing here is blocked on the owner.** The core codec's own version byte inside the plaintext (`HOT_VERSION`, now 2, `crates/cairn-core/src/codec.rs`) goes to 3. No migration: no build was released (U7-S1 (b), `decisions.md` 2026-11-26).
- **What an upgraded device shows (C8O-1, corrected).** Round 1 said a record of an unknown inner version makes the session "unavailable, not lost". That is wrong for this byte. The core decoder returns S-02 for any codec version other than its own (`codec/hot.rs`), and `Node::load_rows` maps `Reject(S02)` to `refuse_row` (`node/rows.rs`), which marks the row lost and outputs `Status::SessionLost`. So on a device with codec-2 data, every session shows `SessionLost` at every boot after the upgrade; its records stay until DELETE_SESSION or a new pairing; nothing is sent or delivered for it; the user must pair again in person; both devices should run the envelope first, since a pairing with an earlier build completes but the gate then refuses every user message (section 3a). That is fail-closed: no key is reused and nothing is delivered. It departs from U7-S1 (a) ("outer or inside the ciphertext ... never lost"), which the controller has accepted for this byte (round-2 instruction); the controller records that the core codec version is outside U7-S1 (a) until the v0.4 migration procedure (U7-S1 (c)) exists. A downgrade back to the codec-2 build would load the records again, because they are kept; with an envelope build it would pair, and the gate would refuse every user message (section 3a).
- **README text the builder writes** (in `crates/cairn-core/README.md`, under the store or upgrade heading): "Upgrading to the build with capability statements (R7-C8) changes the session state format (core codec version 3). Sessions stored by an earlier build cannot be read: each shows as lost (`SessionLost`) after the upgrade, its records are kept, and nothing is sent or delivered for it. Pair each contact again in person, after both devices run the new build: a device with the new build paired with a device on an earlier build refuses every message in both directions and shows `Capability(K09)`, because the earlier build never sends a capability statement."

## 10. API the builder implements (the oracle's target)

New module `cairn_core::caps`, re-exported at the crate root as listed. The API target `conformance/tests/c8_api.rs` calls it.

```rust
pub const APP_USER: u8 = 0x00;
pub const APP_CAPS: u8 = 0x01;
pub const STATEMENT_VERSION: u8 = 0x01;
pub const STATEMENT_LEN: usize = 18;
pub const FLAG_WANTS_ACK: u8 = 0x01;
pub const FRAG_CHUNKS: u8 = 0x01;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Capabilities { pub max_frame: u16, pub max_body: u16, pub chunk_payload: u8,
                          pub fragmentation: u8, pub features: u16 }
impl Capabilities {
    pub fn of(profile: &Profile) -> Self;
    pub fn floor() -> Self;                   // the fixed floor, equal to of(&MESHCORE)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Statement { pub version: u8, pub wants_ack: bool, pub generation: u32,
                       pub ack_generation: u32, pub caps: Capabilities }
pub fn encode_statement(s: &Statement) -> [u8; STATEMENT_LEN];
pub fn decode_statement(content: &[u8]) -> Result<Statement, CapsFailure>;   // K-01, K-02 only, in the order of section 4

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapsFailure { K01, K02, K03, K04, K05, K06, K07, K08, K09 }
impl CapsFailure { pub fn as_str(self) -> &'static str /* "K-01" ... "K-09" */; pub fn all() -> &'static [CapsFailure]; }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits { pub max_frame: usize, pub max_user_body: usize, pub chunk_payload: usize }
pub fn limits(own: &Capabilities, peer: Option<&Capabilities>) -> Limits;   // section 7, pure; None = the floor

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapsView { pub own_generation: u32, pub own: Capabilities,
                      pub peer: Option<(u32, Capabilities)>, pub acked: u32,
                      pub limits: Limits, pub oversize_frames: u32 }
```

Changes to existing types:

- `CoreError::Capability(CapsFailure)`: returned by `Session::on_frame` after the commit that consumed the entry (K-01 to K-03, K-05 to K-07, K-09), or before any trial with nothing changed (K-04); returned by `send`/`send_message` for a gated send (K-09), before any change.
- `node::Status::Capability(CapsFailure)`, with `Debug` printing `Capability(K02)` and so on (the oracle reads the status through that form; see section 12).
- `NodeConfig::caps_resend_gap_ms: u64`, set to 60,000 by `NodeConfig::new`.
- `Node::capabilities(&self, peer: &Fingerprint) -> Option<CapsView>`, `Node::max_user_body(&self, peer: &Fingerprint) -> Option<usize>` (`None` with no session or while the gate refuses sends; for applications that size bodies; `cairn-wallet-link`'s `adapters/node.rs` `max_body` computes the limit from the profile today and must switch to it), `Session::capabilities(&self) -> Option<CapsView>` (`None` for a legacy session).
- `pairing::derive` is unchanged.
- `Session::poll`, called from `Node::tick` only, releases owed statements and replies (section 6); `send_check` uses `limits` (section 7); the receive path parses the envelope and runs section 8 at §7.4 step 6; `Session::load` restates on a profile change (section 6 item 5).
- `FailureId` is not extended (unit `m2_failure_ids_equal_table` pins it to §13).

## 11. Open points and the fail-closed choice for each

| # | Point | Choice | Why it is the closed side |
|---|---|---|---|
| O1 | Envelope on every user body (A) or an escape byte (B) | A | No content-based type inference; an unknown type is refused, never shown |
| O2 | Statement at pairing (bound into §6) or in the session | In the session; nothing is bound into §6 (the exchange gate, section 3a; binding an envelope revision into §6.3 is an owner option for v0.4) | A carrier change after pairing needs a restatement anyway, and no frozen derivation changes |
| O3 | What to obey before the peer's statement | No user message (the gate); the fixed floor for every other frame | Every frame the floor allows is accepted by every valid statement |
| O4 | Incompatible version: stop the session or continue at the floor | Round 2: the session stays, K-02 is shown on every refused statement, and the exchange gate stays shut, so no user message moves until both run one version | One frame cannot end the session; no message is misread |
| O5 | Equal generation, different fields | Refuse (K-03), keep the accepted one | Only a bug or a peer rollback produces it |
| O6 | Ack above own generation | Reversed in round 2 (controller): move the own generation above it, restate, show K-06 once, take the authentic fields | The rollback is shown, not masked, and no generation the peer acknowledged is used again with other fields; K4 states what remains |
| O7 | Unknown reserved bits in `fragmentation` and `features` | Ignored (sent as 0) | They state optional support; ignoring them means not using them. `flags` reserved bits stay strict (K-01): they steer the protocol |
| O8 | Unknown application type | Drop, show (K-07) | Never delivered as user text |
| O9 | Oversize frame with a held tag | Refuse before AEAD, count, show once per session until a frame is accepted; entries kept; unauthenticated, said so | Loud without letting a forged long frame consume an entry or flood the phone |
| O10 | A full-session receiver and DATA bodies above its stated `max_body` | Refuse (K-05), amending R7-11 for full sessions | A receiver accepts what it stated; no conforming sender exceeds it |
| O11 | Where the state lives | Hot record, core codec version 3, record versions unchanged; upgraded sessions show `SessionLost` | One commit with the entry erasure; no frozen byte changes |
| O12 | Resend pacing | 60 s doubling to 1 h, RAM, restart at boot; due at once after a K-04 or K-05 while owed | Bounded airtime toward an absent peer, as the §7.6 limiter |
| O13 | Generation exhaustion | Do not restate, show K-08 once per boot | Never reuse a generation with new content |
| O14 | A version a newer node could also speak | Version 1 only; the check order already makes every later version K-02 | A multi-version rule belongs with the version that needs it |
| O15 | Frames sent before a lowered statement arrives | Refused loudly at the receiver (K-04, K-05), and the receiver's statement becomes due at once; not retried by the core; the sender's side is silent in that window until U6 (draft K1). The same holds after a rollback of the receiver's store to before the exchange (C8O-24): the receiver refuses every user message of the peer loudly as K-09 until the peer's next statement lands, and the peer, whose gate is open, shows them as sent (draft K1) | Message retry is the outbox's (U6) |
| O16 | Mixed builds (C8O-2) | The exchange gate (K-09); the pairing-root binding is an owner option for v0.4 (section 3a) | An old build never states, so nothing of it is delivered and nothing is sent to it |
| O17 | When a statement leaves (C8O-16) | Only at `tick` | Keeps the install, the pairing wiring and the hello-on-the-link rule unchanged |

## 12. The oracle

Twenty-five units (round 3: twenty in `conformance/tests/c8/units.rs`, plus `c8-gated-send-makes-statement-due` there and four session-level units in `conformance/tests/c8/session.rs`), wrappers in `conformance/tests/c8.rs`, all `pending`, plus the API target `conformance/tests/c8_api.rs` (five tests, outside the checklist; it compiles only once the API of section 10 exists, and the slice review runs it). The checklist units drive two `Node`s, or one `Node` against frames the test seals itself under entries it derives from the seed by §7.2 and §9.1, and they read the new behaviour through public API that already exists: `Node::boot`, `install_session`, `send`, `on_carrier`, `tick`, `diagnostics`, `into_medium`, `Output`, `seal_frame`, `open_frame`. The new failure ids are read through `format!("{:?}", status)` of `Output::Status` (for example `Capability(K02)`), so **`cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles today**, and every unit fails at run time against the baseline. Sizes come from the frozen specification (§7.1, §12) and from the draft's frame tables and constants (`docs/spec-drafts/v0.4/capabilities.md`), never from the code under test. The draft is listed in `oracle_files.txt`, so a change to it re-freezes the oracle.

| Unit | Asks for |
|---|---|
| `c8-no-user-body-before-the-exchange` | C8O-2: the exchange gate step by step between two nodes, then the peer's limits after the exchange (replaces round 1's `c8-sender-uses-floor-before-statement`) |
| `c8-mismatched-profiles-deliver-or-fail-loudly` | Fast link to Meshtastic and back: before the exchange every send is K-09; after it every send is either delivered once or `BodyTooLong` with nothing written, and no frame exceeds the receiver's frame limit |
| `c8-no-body-above-peer-stated-maximum` | A stated `max_body` and a stated lower `max_frame` bound every body and every frame sent after them |
| `c8-replayed-statement-is-refused` | A byte-identical replay changes nothing; a resend of the same generation is accepted without change |
| `c8-older-statement-is-refused` | Older and conflicting generations are K-03 with no change, also after a reboot |
| `c8-incompatible-version-is-explicit-error` | K-02 for versions 0x00, 0x02, 0xFF and for fragmentation bit 0 clear; nothing delivered; the gate stays shut |
| `c8-statement-survives-reboot` | Both sides keep the peer's limits across a power loss; no restatement when unchanged; a profile change is restated as generation 2 |
| `c8-lost-statement-is-resent` | First statement at the first tick; not before the gap, at the gap, same generation and fields; the acknowledgement exchange; no statement after it |
| `c8-oversize-frame-is-loud` | K-04 shown, entries kept; an unheld oversize frame stays silent; K-05 |
| `c8-invalid-statement-is-refused` | K-01 (empty, length, flags, generation 0, every range), K-07; the gate stays shut; a valid statement then works |
| `c8-statements-leave-only-at-tick` | C8O-16: the install releases the hello alone; a Pending R's tick sends nothing; sends, receipts and boots release no statement; first ticks do |
| `c8-version-checked-before-length` | C8O-3 (review probe): K-02 for a later version of any length |
| `c8-k-rows-erase-the-entry` | C8O-4 (review probe): K-01, K-02, K-03, K-06, K-07 erase the entry |
| `c8-resend-interval-doubles-to-ceiling` | C8O-5 (review probe, rebased on the first tick): 60 s doubling to the 1-hour ceiling |
| `c8-k-rows-counted` | C8O-5 (review probe): K-01, K-05, K-07 counted; K-02, K-03, K-06 not |
| `c8-refused-statement-acknowledges-nothing` | C8O-4 (review probe, rebased): refused statements are not answered and their acknowledgements are not taken |
| `c8-acknowledged-rollback-moves-own-generation` | C8O-6: K-06 moves the own generation above the acknowledgement, restates it, shows once, survives a reboot; K-08 at 2^32 - 1, shown once |
| `c8-store-rollback-is-healed` | C8O-6: a real rollback (a twin image), the reuse K4 admits, then the heal to a generation above every acknowledged one |
| `c8-refused-long-frame-makes-statement-due` | C8O-9: K-05 and K-04 make an owed statement due at once; not once acknowledged |
| `c8-old-build-peer-is-never-delivered` | C8O-2: a peer on a build without the envelope; every body refused loudly (K-09, K-07, K-02), none delivered; every send K-09 |
| `c8-gated-send-makes-statement-due` | Round 3, C8O-23: a send refused by K-09 makes the owed statement due at the next tick, at most once per base gap |
| `c8-impossible-capability-state-does-not-decode` | Round 3, C8O-20: the fresh stored state (own 1, own fields, peer 0, `acked` 0); own 0 or `acked` above own is S-02 at the codec and at load |
| `c8-halting-data-rk-statement-still-halts` | Round 3, C8O-19: a halting DATA_RK carrying a valid, a K-06 or a K-08 statement halts; a K-03 one does not reach §9 |
| `c8-statement-in-data-rk-through-the-exchange` | Round 3, C8O-25: the real exchange through `Session::poll`, then a restatement in a DATA_RK that repeats a proposal; R steps on it, answers under epoch 1, obeys the new limits |
| `c8-capped-session-holds-its-statement` | Round 3, C8O-25: a capped session holds its owed statement (made due by K-06) and releases it at the first poll after the cap is released |

API target `c8_api.rs`: `c8_api_constants_follow_the_draft`, `c8_api_capabilities_floor_and_limits`, `c8_api_statement_codec`, `c8_api_node_views` (`Node::capabilities`, `Node::max_user_body`, the K-04 count), `c8_api_resend_gap_is_configured` (`NodeConfig::caps_resend_gap_ms`).

**Reached in round 3 at the session level (C8O-25).** A statement carried in DATA_RK while Proposing, and a capped session holding its statement, are now units (`c8/session.rs`), driven through `Session::poll` (which `Node::tick` calls) on the F0 pairing with the M3, M4a and M4b fixtures reused read-only. The first runs the real exchange, with no stored state written by the test. These two units, and `c8-halting-data-rk-statement-still-halts`, are **merge conditions** for the slice review: the build is not merged until they pass, and the slice review reads their diffs if the builder reports an assertion it believes the draft does not support. The adjusted M4b units still write the finished exchange into the stored state (section 13, category 1); that is acceptable now that a c8 unit carries a statement beside ratchet traffic. `Session::capabilities` on a legacy session (`None`) is a one-line accessor. Nothing in the oracle touches the pairing (the pairing-link exchange below has no unit in this oracle; the section says why).

## 13. What the build will change in existing tests (for the controller)

**Measured, not predicted (C8O-13).** The reviewer's throwaway prototype, updated to the round-2 rules (statements only at `tick`, the exchange gate K-09, K-06 self-heal, no pairing change; scratchpad, never committed), passes all 20 c8 units and the 5 c8_api tests. **Correction (C8O-25):** the round-2 code in that prototype was written by this design session, in place over the reviewer's round-1 files; so every "passes against the prototype" claim of round 2 rests on the designer's own adaptation, not on an independent build. The prototype no longer exists; round 3 was checked only by compiling and by running against today's code. Against it, the existing suites fail as follows. A minimal correct build causes these failures; the builder's own build will differ in detail. In total there are 170 failing tests, and 156 of them panic on `Capability(K09)`: a user send made right after pairing, before the statements are exchanged. The other categories are small.

| Suite | Failing | Of which K-09 |
|---|---|---|
| `cairn-core` (features `pairing,test-hooks`) | 98 | 92 |
| conformance `m4b` (`ORACLE_m4b`) | 52 of 54 | 49 |
| conformance `m2_heap_scan` (in `make verify`) | 8 | 8 |
| conformance `f0` (`ORACLE_f0`) | does not compile (a `SessionCounters` literal in `f0/state.rs`) | n/a |
| `cairn-wallet-link` | 9 | 7 |
| `cairn-accept` | 3 | 0 |
| conformance `m2`, `m3`, `m4a`, `c7`; `cairn-sim` | 0 | n/a |

**Can the count be brought well below 100 by changing when statements first travel?** No; this was measured. Variant B put I's statement in the install outputs after the hello, made the pairing wiring keep every install frame, and had R's statement and every answer leave in the receipt that prompts them; it gave 172 failures. Variant B2 added the gate condition "a peer statement accepted" on top of B and gave 168. Both also break the oracle (C8O-16's tick-only rule) and the wiring test `the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame`. The reason is structural. The shared helpers (`node_support::pair`, `wiring_support`, the M3 and M4b support code) carry I's install frames to R and never carry R's frames back, so I sends first with nothing from R. No release-time rule can open I's gate without a frame from R. So rule 10 stays as ruled, statements stay tick-only, and the build adjusts the tests by the categories below. In almost every case the adjustment is one change in a shared helper.

**Categories, and the helper change that fixes each:**

1. **Exchange before the first user message (156 tests).** In each shared pairing helper, complete the exchange before returning: three ticks, I, then R, then I again, carrying every frame both ways (I's statement to R; R's answer to I; I's answer to R), as unit `c8-no-user-body-before-the-exchange` shows. A test that plays the peer by hand forges its statement with `ack_generation` 1 and `wants_ack` clear, so the node answers nothing and its send positions do not move; that statement takes one of the peer's entries, which the test must then not reuse. Helpers: `crates/cairn-core/tests/node_support` (`pair` and its callers in `node*.rs`, `m7_*.rs`, `rule_b.rs`, `c7_followups.rs`, `boot_lease_power.rs`, `node_fuzz.rs`), `wiring_support` (after the pairing reaches Paired and the hello is carried), the M4b fixtures (`conformance/tests/m4b/`, done in this round: at the session level no call releases a statement, so `limit::exchange` writes the state a finished exchange leaves into each fresh store and reloads, using no message entry, so no M4b position, count or cadence moves), `m2_heap_scan.rs`'s M4b and M7 fixtures, the session helpers of `m4b_review.rs` and `m4b_session.rs`, and the wallet link's node adapter fixtures. A statement takes a message entry, so frame positions and entry indices after the exchange move by the statements sent: add those frames to expected lists, never drop the check.
2. **Bodies sealed by hand for full sessions** need the 0x00 type byte (`data_under`, `data_rk_under` and their callers). One example is `node_refusals.rs::chunk_and_ack_frames_are_dropped` (line 407).
3. **Limits.** A test that sizes bodies from the profile switches to the R7-C8 limit after the exchange (`min(min(own.mf, peer.mf) - 54, peer.max_body) - 1`), or to `Node::max_user_body`: `m7_review.rs::the_body_limit_of_the_node_is_the_proposal_limit`, the M4b limit units, `cairn-wallet-link/src/adapters/node.rs` (its `max_body`) and its tests.
4. **Frame counts and positions** that move because a statement counts for cadence (a) and the send cap: `node_ratchet.rs`, `node_power.rs`, `smoke.rs::a_long_conversation_steps_three_times_in_each_direction`, the M4b retention and derivation units. Re-base each on the frames the test now sees.
5. **Hot layout** (codec version 3, 28 bytes): `crates/cairn-core/tests/hot_bytes/` and the F0 codec units (done in this round).

**Must not weaken. The pull request lists each of these with its one-line reason, and the slice review checks each diff:**

- **Halt tests.** Only the body gains its type byte, and the exchange is completed first. `HaltedBy`, the stored halt and the empty tag table are kept. This covers: the M4b units R-01 to R-04, `m4_halt_survives_reboot`, `m4_halting_frame_not_delivered_after_reboot`, `m4_release_not_reported_for_halting_frame`, the `m4_s9_2_ratchet_*_c0` units and `m4_s9_2_rows_through_session`; in `m4b_review.rs`, `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable`, `a_halt_on_the_legacy_receive_path_is_stored`, `a_refused_halting_commit_delivers_nothing_and_the_second_copy_halts` and the others with "halt" in the name; `m4b_session.rs::a_halt_under_an_ahead_chain_consumes_the_entry_and_nothing_else`; `node_refusals.rs::a_halt_is_stored_reported_and_silent_after_a_reboot` and `a_halt_cut_by_power_loss_halts_on_the_second_copy`; `node.rs::a_halted_session_sends_and_accepts_nothing`; `m7_review.rs::a_halt_that_could_not_be_stored_is_listed` and `a_held_boot_resync_of_a_halted_session_is_not_sent`.
- **Heap-scan tests.** In `conformance/tests/m2_heap_scan.rs` (8: `m4b_growing_the_chain_list_leaves_no_rsk`, `m4b_popped_absorb_key_leaves_no_copy`, `m7_loaded_session_keeps_no_stale_secret`, `m7_replaced_session_keeps_no_stale_secret` and the other M7 ones), only the fixture completes the exchange. Every scanned secret and every freed-block check stays. `conformance-pairing`'s scan is unaffected, because the pairing is unchanged.
- **Planted-fault tests.** `cairn-accept/tests/checker_sensitivity.rs::a_lost_probe_when_the_healing_resyncs_are_dropped_is_a_violation` and `a_dead_direction_is_a_violation` no longer produce their violation, because the traffic changed. Re-plant the fault (another seed, or drop the frames that now carry the probe) so that the checker is still shown to catch it. Never delete these tests or relax their expectation.
- **Power-loss and commit-before-release tests** (`node_power.rs`, `node_ratchet.rs::a_step_survives_power_loss_at_every_storage_write`, `boot_lease_power.rs::two_boots_without_a_message_never_reuse_an_entry`). The frame counts change, not the property. Check that every write is still cut and every release still follows its commit.
- **The wiring tests** `wiring_replace::the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` and `wiring_pair::r_is_pending_until_the_hello_promotes_it`. Their hello assertions are the C8O-16 guard. Only their later sends gain the exchange.

**Oracle files adjusted in this round** (owner's grant of 2026-11-22, reason R7-C8, as the C7 round adjusted M3). The F0 and M4b units are listed with their reasons in `stages/02_build/loop/f0/progress.md` and `stages/02_build/loop/m4b/progress.md` ("R7-C8 adjustment"), and `ORACLE_f0` and `ORACLE_m4b` are re-frozen. Like M3 part 6, the adjusted units pass against the prototype and fail against today's code wherever they meet the envelope or the gate. So `make conformance-done` fails for those units until the C8 build lands: the controller should merge the adjustment and the build together, or accept the interval. F0's oracle file list also names `crates/cairn-core/src/{lib.rs,error.rs,session/state.rs}`, which the build changes; the build re-hashes those entries, and the controller records that re-freeze. `m2_heap_scan.rs` runs in `make verify` on today's code, so it is not adjusted before the build; the build adjusts it, under the flag above.

**The build runs outside the loop.** The loop's `protected_paths.txt` protects `conformance/**`, and the build must change `m2_heap_scan.rs` and the `crates/*/tests` files above. The build is therefore done outside the loop, or the controller widens the loop's mutable set for it.

The legacy epoch-0 suites (M2, M3, M4a, C7) are not affected, as measured.

## Exchange over the open pairing link (round 3, bounded design item)

**Question (controller).** v0.3 line 258 (§6.2, revision 6: from Done until the next START or the link's closing, the §12 fast link record is in force on the pairing link and a §7 frame on it "is received by §7.4 like a frame from any carrier") and line 428 (neither node closes the link at Done; the phones ask the users to stay connected until R shows "paired"). Can the capability exchange complete over that still-open, lossless link, with no change to any pairing flight, derivation, frozen size, or the rule that statements leave only at `tick`?

**Answer: yes, as a wiring rule; adopted in draft §7.8.5 "Over the open pairing link".** While the §12 framing is in force on the pairing link over which a session was paired, every frame `Node::tick` releases for that session is also output as `Output::PairingLink(fast_link_record(frame))`, the same sealed frame it outputs by carrier, as the wiring already does for the hello (`PairEffect::SendHello`, `crates/cairn-core/src/node/wiring.rs`). Checked against the frozen text and today's code:
- Receiving needs nothing new: `Node::on_pairing_link` already passes each §12 record to `on_carrier` while `Framing::FastLink` is in force. Today's code does not send tick outputs on the link, so this is a builder change in the wiring (not in a frozen text); it is not "the existing wiring" alone.
- No flight, label, derivation, frame or record size changes; §12 records are the format line 258 already puts on the link. The two framings still do not overlap: R sends nothing while Pending (its first statement leaves at its first tick after the hello promotes it), and I's first link frame after Done is still the hello, so line 258's "every §7 frame of that run reaches a peer whose §12 period has begun" holds.
- The install outputs keep the hello alone (C8O-16); `wiring_replace::the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` and `wiring_pair::r_is_pending_until_the_hello_promotes_it` stay the guard. Statements still leave only at `tick`.
- The peer gets each frame twice (link and carrier); the second copy finds no tag (M-03, silent), as for the hello.
- What it buys: two devices left connected complete I, R, I in three ticks after the promotion. What it does not change: line 428's phone guidance ends at "paired", which can come before the exchange completes; changing that guidance would amend frozen text, so it is **not** done (an option for the owner in v0.4). If the users part early, the exchange continues by carrier, and the K-09 send trigger (section 6 item 8) bounds the delay.

**No unit in this oracle, and why.** The conformance package builds `cairn-core` without the `pairing` feature, and driving the wiring needs the certificates, SAS and controller messages of `crates/cairn-core/tests/wiring_support`. Adding the feature or a second target directory is outside this session's bounds. **Merge condition for the slice review:** the builder adds a wiring test beside `wiring_pair.rs` (a new file; existing tests untouched) showing that after the hello promotes R over the link, I's first tick, R's first tick and I's next tick each output their statement on the pairing link as a §12 record and by carrier as one sealed frame, that both gates are then open with no carrier frame carried, and that after a PAIR_START (or with the link closed) tick frames go by carrier only.

## Proposed ruling R7-C8

### R7-C8 Authenticated per-session capabilities (U5, finding F3; proposed 2026-11-26 by the U5 design session, round 2 after the oracle review; for the controller to record)

**Ruling.** For P=QP, ahead of specification v0.4, full sessions follow `docs/spec-drafts/v0.4/capabilities.md` (§7.8). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Envelope.** In a full session every DATA body and every non-empty DATA_RK body is `app_type || content`, inside the ciphertext. 0x00 is a user message (content at least 1 byte; empty is M-06) and is delivered as its content; 0x01 is a capability statement and is never delivered; any other type is K-07. An object §11 delivers to the user is an application message too. The legacy epoch-0 path (`test-hooks`) keeps v0.3 bodies. Line 494's "user message body" and §7.4 step 7's "deliver the body" are amended for full sessions. The envelope checks and K-rows run at §7.4 step 6, before any §9 row.
2. **Exchange gate (mixed builds).** A full session sends no user message until the peer has acknowledged one of its statements, and delivers none from a peer whose statement it has never accepted; either is K-09 (a refused send changes nothing; a refused message is dropped, counted and shown). A build without the envelope never states, so nothing it sends is delivered and nothing is sent to it. Residue: a body of that build that is itself a valid statement (draft K5). No frozen derivation changes; binding a revision into the pairing root is an option for the owner in v0.4 (design section 3a).
3. **Statement.** 18 bytes: version 0x01, flags (bit 0 `wants_ack`), generation u32 (1 to 2^32 - 1), ack_generation u32, max_frame u16, max_body u16, chunk_payload u8, fragmentation u8 (bit 0 required), features u16. Checks in the draft's order: version first (K-02 at any length), then length, flags, generation 0 and ranges (K-01), then fragmentation bit 0 (K-02).
4. **Limits.** A sender obeys `min(own profile, peer's accepted statement)`. The floor, the lower bound of every valid statement, is fixed at 182-byte frames, a 128-byte body field and chunk payload 155 (copied from v0.3 line 993, file SHA-256 `24c5da1c...a894`). The largest user body is `min(max_frame - 54, peer max_body) - 1`. Line 504 and R7-11's sender limit are amended accordingly for full sessions. A longer body is `BodyTooLong` with nothing changed.
5. **Order and rollback.** A statement is accepted only if its generation is above the accepted one, or equal with identical capability fields (a resend, which changes no capability). Older or conflicting is K-03. An acknowledgement above the own generation (K-06) moves the own generation to that value + 1, restates it at the next tick and is shown once; `acked` is set to that value, so the gate opens and the restatement stays owed; its fields are judged as any statement's; at 2^32 - 1 it is K-08. Refusals deliver nothing, change no capability state, acknowledge nothing and are not answered; the entry is erased as for M-06.
6. **Exchange.** Statements leave only at `Node::tick`. A session states generation 1 at creation; restates with a higher generation when its profile changes at load (K-08 at 2^32 - 1); sends the statement at its first tick that may send a message frame (a Pending R sends none), resends it while unacknowledged every `caps_resend_gap_ms` (60 s, doubling to 1 h, RAM), at once after a K-04 or K-05 while owed, and answers an accepted statement with `wants_ack` at the next tick.
7. **Receiver.** A frame longer than the own `max_frame` whose tag is held is K-04: no trial, entries kept, counted, shown once per session until a frame of it is accepted; it is not authenticated and its text must not blame the peer; with no held tag it stays silent (M-03). A full-session receiver refuses a body above its own `max_body` (K-05); this amends R7-11's last sentence for full sessions only. No K-row sends anything on air.
8. **Store.** Own generation and capabilities, the peer's generation and capabilities, and `acked` are hot-record state, committed before any frame carrying them is released. The §8 record version 0x01 and the store's hot envelope version are unchanged; the core codec version becomes 3, without migration (U7-S1 (b)). Sessions stored by an earlier build show `SessionLost` after the upgrade and are re-paired in person; this departs from U7-S1 (a) for the core codec version, as the controller accepted.
9. **Statuses.** The node shows every K-row as `Status::Capability(id)`. K-rows stay outside `FailureId` until a specification revision adds them to §13.

**Why.** F3: with v0.3's local check, a fast-link sender and a LoRa receiver lose every long message with no trace. The statement makes the receiver's limits known to the sender inside the authenticated session, the approach of ruling 4 of 2026-11-25 keeps it out of the frame types, the floor keeps every statement deliverable, and the exchange gate keeps builds that would misread each other from exchanging a user message.

**Cost.** One byte of every user body (the largest Meshtastic user body becomes 178 bytes after the exchange, MeshCore 127; no user body moves before the exchange). One 40-byte DATA frame per side per session after pairing and after each profile change, plus resends while unacknowledged. 28 bytes of hot record. No user message moves in the first ticks after pairing, until the statements are exchanged. Every session stored by an earlier build is lost at the upgrade and re-paired. Behaviour every full-session test can see changes (section 13): the F0 and M4b oracle files are adjusted by the oracle writer (round 2), and the build adjusts the other tests under the owner's grant of 2026-11-22. Two devices on different statement versions exchange no user message.

**Units (conformance, oracle written before the code by a session that does not implement):** the twenty-five units of section 12 (round 3) and the API target `c8_api.rs`.

**Reversal.** Drop the envelope, the statement and the gate; restore the local `profile.max_frame` check and the silent oversize return. The oracle's units are retired with the ruling, and the F0 and M4b adjustments of round 2 are reverted. Reversing after the build costs the core codec version (3 back to 2), a second re-pairing of every device, and the adjusted tests.

**Status.** Proposed. The question goes into `docs/review-packet.md` with C7 (U9). v0.3 is not edited.

## Round 2: the oracle review and what changed

Review: `stages/03_verify/output/c8_oracle_review.md` (`b268426`), with its five probes in `conformance/tests/c8_review_probes.rs`. Controller's rulings: C8O-1, C8O-2, C8O-6, C8O-7, C8O-13, C8O-16 as instructed; every other finding takes the reviewer's change.

| ID | Sev. | What changed |
|---|---|---|
| C8O-1 | M | Section 9 corrected: upgraded sessions show `SessionLost` and are re-paired; README text for the builder; draft §7.8.7; R7-C8 item 8 |
| C8O-2 | M | Section 3a: the exchange gate (K-09) inside the session; the pairing-root binding withdrawn on the controller's correction (it changes a frozen derivation) and kept as an owner option; residue recorded (draft K5); units `c8-no-user-body-before-the-exchange`, `c8-old-build-peer-is-never-delivered`; R7-C8 item 2 |
| C8O-3 | L | Check order written (section 4, draft §7.8.2); unit `c8-version-checked-before-length` |
| C8O-4 | M | "accepted", not "received" (section 6 item 4, draft §7.8.5); units `c8-k-rows-erase-the-entry`, `c8-refused-statement-acknowledges-nothing` |
| C8O-5 | L | Units `c8-resend-interval-doubles-to-ceiling`, `c8-k-rows-counted`, `c8-statements-leave-only-at-tick` (the Pending tick), K-08 in `c8-acknowledged-rollback-moves-own-generation` (reachable from outside since K-06 moves the generation); the API target. DATA_RK and the capped hold are not reached (section 12, with why) |
| C8O-6 | M | Reversed as ruled: section 4 "Own rollback", K-06 and K-08 rows, draft step 2 and property K4; units `c8-acknowledged-rollback-moves-own-generation` and `c8-store-rollback-is-healed` (a real rollback, by a twin image); K-06 removed from `c8-invalid-statement-is-refused` |
| C8O-7 | L | The floor is three fixed numbers copied from v0.3 line 993 with the file's SHA-256 (draft §7.8.3); the oracle reads them and checks them against the MeshCore row |
| C8O-8 | L | K-04 unauthenticated, no K-row sends anything on air (section 8, draft §7.8.6) |
| C8O-9 | L | Draft K1 and O15 say the sender's side is silent in that window; the mitigation is taken (section 6 item 6); unit `c8-refused-long-frame-makes-statement-due` |
| C8O-10 | L | §11 objects delivered to the user are application messages (section 5, draft §7.8.1) |
| C8O-11 | L | K3 reworded |
| C8O-12 | L | Generation 0 is K-01; case added to `c8-invalid-statement-is-refused` |
| C8O-13 | M | Section 13 replaced by the measured list; the F0 and M4b oracle files adjusted in this round and re-frozen; the build runs outside the loop (section 13) |
| C8O-14 | L | K-rows at §7.4 step 6, before the §9 rows (section 5, draft "Changes" and §7.8.1); halt tests keep `HaltedBy` |
| C8O-15 | L | "amended for full sessions"; "follows the approach of ruling 4" |
| C8O-16 | M | Statements leave only at `tick` (section 6 item 2, with the wiring lines); the existing wiring tests are the guard; unit `c8-statements-leave-only-at-tick`; `c8-lost-statement-is-resent` rebased on the first tick |

Review section 7's other points: "per peer or per session" for K-04 is per session (section 8); "committed in the load commit" now reads "no later than the commit that seals the first frame carrying it" (section 6 item 5); "without migration (U7-S1 (a), (b))" now cites (b) only, with the (a) departure stated.

**Check that nothing frozen changes (controller's correction in round 2).** A first round-2 draft bound an envelope revision into the pairing root. That changes the frozen §6.3 derivation, and the pinned test `pairing_derive::components_in_the_spec_order_and_keys_from_rk0` then fails. It is withdrawn and kept only as an owner option (section 3a). Every remaining rule was checked against the frozen text:
- No §3 label, §6 pairing step or derivation, §7.2 entry derivation, or §9 or §10 key schedule changes.
- No frame type or §7.1 frame size changes. A statement is an ordinary DATA body, and the envelope byte lies inside the body field v0.3 already sizes.
- No §8 record version or store envelope version changes. Only the core codec's own version byte moves, from 2 to 3.
- No §13 row changes; the K-rows are new rows.
- No vector under any `tests/vectors/` changes. They are the primitive vectors of `cairn-primitives` and the BIP vectors of `cairn-wallet-link`, none of which involves a session body.
- The floor numbers are copied from line 993 with the file's SHA-256.
- The prototype's `pairing/derive.rs` and `node/wiring.rs` equal the baseline, and `pairing_derive` passes against it.
What does change is v0.3 text that the draft amends for full sessions: line 28, line 504, §7.4 steps 6 and 7, line 624 and R7-11's receiver sentence. All of it is behaviour inside an established session.

## Round 3: the delta review and what changed (2026-11-27)

Review: "Delta review of round 2 (2026-11-26)" in `stages/03_verify/output/c8_oracle_review.md` (ACCEPT WITH CHANGES, C8O-17 to C8O-25). A first round 3 was lost before it was pushed; this one was redone from the review. The round-2 prototype no longer exists, so every round-3 change was checked only by compiling and by running against today's code (where every c8 unit fails, as expected), not against a prototype.

| ID | Sev. | What changed |
|---|---|---|
| C8O-17 | M | `f0-hot-v2-strict` refuses codec versions 0, 1, 2, 4 and 0xFF; the F0 progress note is corrected |
| C8O-18 | L | K-09 cases in `c8-k-rows-counted` and `c8-k-rows-erase-the-entry`; in `c8-acknowledged-rollback-moves-own-generation`, a K-06 statement of an older generation, after generation 2 is accepted, moves the own generation and not the limits |
| C8O-19 | L | Ruled fail closed: draft §7.8.1 and section 5 say a K-06 or K-08 statement reaches the §9 rows; unit `c8-halting-data-rk-statement-still-halts` |
| C8O-20 | L | Ruled fail closed: impossible stored capability states are S-02 (draft §7.8.7, section 9); F0 fixture from a fresh session; unit `c8-impossible-capability-state-does-not-decode`; no conflict found (section 9) |
| C8O-21 | L | (a) O2; (b) section 6 item 7; (c) section 7, the floor and `send_check`'s order; (d) the R7-C8 cost line; (e) section 13 category 1 (three ticks, and the hand-played peer's statement); (f) section 3a, what an old build does with a statement |
| C8O-22 | L | Section 3a and draft K5 name binary applications and say what K5 can do |
| C8O-23 | L | Ruled: a K-09 send makes the owed statement due at the next tick, at most once per base gap (section 6 item 8, draft §7.8.5); the K-09 text must not say "old build"; unit `c8-gated-send-makes-statement-due` |
| C8O-24 | L | Draft K1 and O15: the receiver-rollback silent case |
| C8O-25 | L | Section 13 says the round-2 prototype was the designer's adaptation; session-level units for a statement in DATA_RK through the real exchange and for the capped hold, both merge conditions (section 12) |
| Pairing link | n/a | Adopted as a wiring rule with no frozen change (section "Exchange over the open pairing link"); no oracle unit; a wiring test is a merge condition |

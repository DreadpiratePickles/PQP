# U5: authenticated per-session capabilities (design note and proposed ruling R7-C8)

**Plan unit.** U5 of `docs/superpowers/plans/2026-11-25-p-eq-qp.md`, finding F3 of the outside assessment (`research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`, row F3): "`session/send.rs:35-37` checks only the sender's local `profile.max_frame`. `FAST_LINK` ... permits 65,535-byte frames but retains 249-byte chunks. Mismatched peer profiles can silently discard traffic. Fix: authenticate per-session capabilities during establishment or an upgrade exchange ... Fail explicitly on incompatible versions; never silently drop."

**Status.** Design by a session that does not implement (2026-11-26, branch `pqp/u5-design`). Not reviewed. The controller records the ruling; this note does not edit `revision7_rulings.md` or `decisions.md`. The frozen specification `docs/spec/cairn-wire-v0.3.md` is not edited; the v0.4 text is a draft at `docs/spec-drafts/v0.4/capabilities.md`. Oracle: `conformance/tests/c8.rs`, `conformance/tests/c8/units.rs`, loop files in `stages/02_build/loop/c8/`.

**Constraint from the owner's instruction of 2026-11-25** (`decisions.md`, "Owner instruction, branch P=QP", ruling 4): control messages travel encrypted inside DATA, not as a new core frame type. This note follows it.

## 1. The defect, in the code and in the text

- **Sender.** `Session::send_check` (`crates/cairn-core/src/session/send.rs`) refuses a body only when `body + 21 + 33 > self.profile.max_frame`, the sender's own profile (R7-11). It knows nothing of the peer.
- **Receiver.** `Session::on_frame` (`crates/cairn-core/src/session.rs`, "Steps 1 and 2") and `Node::on_carrier` (`crates/cairn-core/src/node/carrier.rs`) return before the tag lookup when `frame.len() > self.profile.max_frame`: the node outputs nothing, counts nothing and audits nothing. §13 has no row for this case (M-01 is "Frame shorter than 21 bytes", line 1026), so the code reuses M-01 for it.
- **Result.** A node on the fast link (65,535 bytes, §12 line 995) sending to a node on Meshtastic (233 bytes, line 992) is told "sent" for any body up to 65,481 bytes; the peer drops every frame above 233 bytes with no trace on either side. That is the silent drop F3 names.
- **What the text says.** §7.1 line 504 bounds the DATA body by "the carrier's frame limit minus 21 (§12)", and §12 line 988 says "Each profile fixes the largest Cairn frame". Neither says what a sender does when the two ends sit on different carriers, and §2 line 28 says "Nothing is negotiated on air."

## 2. The design in five lines

1. Each side of a full session sends, inside an ordinary DATA frame, a **capability statement**: version, generation, acknowledged generation, maximum frame, maximum body, chunk payload, fragmentation bits, carrier feature bits. The first byte of every DATA body becomes an **application type** (0x00 user message, 0x01 capability statement), inside the ciphertext.
2. A sender obeys `min(own, peer's stated)` limits; until the peer's statement is accepted it uses the **floor**, the smallest §12 profile (MeshCore: 182-byte frames, chunk payload 155). A body above the limit is `BodyTooLong` at the sender, before any change.
3. A statement is accepted only if its generation is above the last one accepted from that peer (or equal with identical capabilities, a resend); an older or conflicting one is refused with no capability change; an unknown version or a missing required capability is an explicit error that delivers nothing. Accepted state is in the hot record, committed before anything is released.
4. A side resends its statement until the peer acknowledges its generation (the peer's statement carries `ack_generation`), at a paced interval from `Node::tick`; a statement that asks for an acknowledgement is answered at the next poll.
5. A frame longer than the receiver's own stated maximum whose tag the receiver holds is a counted, shown failure (K-04) instead of a silent return; every other capability failure is a §13-style row (K-01 to K-08) that the node shows as `Status::Capability(id)`.

## 3. What v0.3 lets us do without a new frame type, and what needs v0.4

**v0.3 allows, with no change to any frame, size, label or failure row:**

- A DATA body is "user message, at least 1 byte" (§7.1 line 494, table "Frame: DATA plaintext" line 504) and travels as AEAD ciphertext with `AAD = type || tag` (§7.1 line 486). Any byte placed first in the body is therefore encrypted, authenticated by the message entry, and invisible on air. That is the "type byte inside the ciphertext" v0.3 permits: an application-level type byte, not a frame type.
- Every DATA frame is used once and a replay finds no tag (§7.4 line 581); a frame is accepted only after the commit (§7.4 step 7); a DATA_RK body may be empty (line 514). An application above the core could already carry a statement in a body under these rules.

**v0.3 does not allow, and v0.4 must say:**

1. The core treating any DATA body as something other than a user message: §7.4 step 7 says "deliver the body to the user". The application type byte, the user/statement split, and "a statement is never delivered" are v0.4 text (draft §7.8.1).
2. A sender limit other than its own carrier's: line 504 says "the carrier's frame limit". The rule "the smaller of the sender's profile and the peer's statement, and the floor before it" is v0.4 text (draft §7.8.4). Reading "the carrier" as the carrier the frame crosses is consistent with it, but the peer's statement as an input is new.
3. Anything stated on air: §2 line 28 "Nothing is negotiated on air." A statement changes no suite, key, label or derivation, and is sent only inside an established session; v0.4 must still qualify the sentence (draft §7.8, first paragraph).
4. A receiver refusing an authentic frame or body that v0.3 accepts, and a reported (not silent) refusal of an oversize frame: new failure rows K-01 to K-08 (draft §7.8.6). §13's rows stay as they are; the code keeps the new rows outside `FailureId` (whose list a conformance test pins to §13), as it already does for R-05 and R-06 (`RuledFailure`, `error.rs`).
5. The hot record listing capability state: §8 line 624 lists what a hot record holds ("message chains, entries, windows, leases, resync state and counters"). v0.4 adds "capability state" (draft §7.8.7).

**Why not a new frame type.** Ruling 4 of 2026-11-25 excludes it. With proposal C4a (type inside the ciphertext, `docs/spec/proposals/v0.4-simplification.md`), a new inner type would cost no byte; without C4a, a new outer type would add a type code visible on air and a new §7.4 step 2 range. The application type byte costs one byte of every user body and needs neither.

**Rejected alternative (B): an escape byte.** Reserve one first-byte value (say 0xC0) for control and escape user bodies that start with it. It costs nothing for most messages and changes fewer existing tests, but it infers the type from content, makes the largest user body depend on its first byte, and gives every later control message (mailbox descriptors, ruling 4) a parser with two meanings for one byte. Not chosen; it remains the fallback if the reviewer judges the one-byte cost or the test changes too high.

## 4. The capability statement

Byte layout (draft §7.8.2, "Frame: capability statement"); integers are big-endian (§1 line 14). The statement is the content of an application message of type 0x01, so a DATA body carrying it is `0x01 || statement`, 19 bytes, and the DATA frame is 40 bytes (21 + 19, §7.1), well under the floor.

| Field | Bytes | Meaning |
|---|---|---|
| version | 1 | 0x01. Any other value: K-02 |
| flags | 1 | bit 0 `wants_ack`: the sender has not yet seen its own generation acknowledged. Bits 1 to 7 must be 0 (K-01) |
| generation | 4 | u32, this side's statement generation: 1 for the first statement of a session, +1 on every change of the capability fields. Never reused |
| ack_generation | 4 | u32, the highest generation of the peer's statements this side has accepted; 0 for none |
| max_frame | 2 | u16, the largest §7 frame this side accepts |
| max_body | 2 | u16, the largest DATA or DATA_RK `body` field (the application type byte included) this side accepts |
| chunk_payload | 1 | u8, the largest §11 chunk payload this side accepts |
| fragmentation | 1 | bit 0: this side reassembles §11 CHUNK objects (required: clear is K-02). Bits 1 to 7: reserved, sent as 0, ignored on receipt |
| features | 2 | carrier feature bits: none defined in v0.4 Stage 0; sent as 0, ignored on receipt |

**What each side states.** `Capabilities::of(profile)`: `max_frame` = the profile's largest Cairn frame (§12 table column 2), `max_body` = `max_frame - 21 - 33` (R7-11's sender limit, so every body fits DATA_RK), `chunk_payload` = the profile's P (§12 column 4), `fragmentation` = 0x01, `features` = 0. For the fast link that is 65,535 / 65,481 / 249; for MeshCore 182 / 128 / 155.

**Validity (K-01).** Content exactly 18 bytes; flags bits 1 to 7 zero; `floor.max_frame <= max_frame`; `floor.max_body <= max_body <= max_frame - 54`; `floor.chunk_payload <= chunk_payload <= min(249, max_frame - 27)` (249 is the §11 maximum, line 970; 27 is the 21-byte frame overhead plus the 6-byte chunk header, line 963). The lower bounds are what makes the floor safe: no valid statement can ask for less than the sender already uses before it arrives.

**Why a generation, when frames already resist replay.** A frame's entry is erased on use (§7.4 line 581), so a byte-identical replay finds no tag. But frames are accepted out of order: the look-ahead block (§7.5 line 585), up to 64 skipped keys (line 586) and a retained epoch (line 590) all accept an older frame after a newer one, and a store-and-forward relay chooses the order. Without a generation, a statement held back by a relay and delivered after a newer one would roll the peer's view back. Skipped keys survive a reboot (§7.5 line 587), so the accepted generation must be stored too.

**Rollback.** Whole-image rollback of a node (§8 line 690, `docs/pq-claims.md` P7) is not addressed. One signal falls out: a peer that acknowledges a generation this side never stated (K-06) means this side's store went back. It is refused and shown; it is not claimed as detection.

## 5. How it is carried

- **Application envelope (v0.4, draft §7.8.1).** In a full session every DATA body and every non-empty DATA_RK body is `app_type (1) || content`. 0x00: user message, content at least 1 byte (an empty one is M-06, as an empty DATA body is today, line 1031); delivered as `content`. 0x01: capability statement; never delivered. Any other value: K-07, dropped, never delivered (fail closed: an unknown control message from a newer build is not shown to the user as text).
- **Scope.** Full sessions only: every session `Session::establish_full` and the node make. The legacy epoch-0 constructors (`Session::establish`, feature `test-hooks`, never served by the node, "Stored records without a ratchet (the retired epoch-0 path) are not served", `node.rs`) keep v0.3 bodies and v0.3 limits, so the M2, M3 and C7 suites that drive them are unchanged.
- **Under the ratchet.** A statement is an application message sent through the §9.2 SEND row like a user body: DATA, or DATA_RK when that row makes a proposal or repeats one (§9.1 "Repetition", line 727, "in every DATA frame"). It is a message frame for the send cap (§7.6 line 603: "for a user frame, chunk or ACK"), so a capped session holds its statement until the cap is released. It counts as a frame wherever §9.1 counts frames sent (cadence (a), line 725), and not as "a frame carrying a user body" for the healing cadence (§2 line 61).

## 6. When it is sent, and loss

Persisted per session (§9 below): own generation and own capabilities, the peer's accepted generation and capabilities, and `acked`, the highest own generation the peer has acknowledged. "Own statement owed" means `acked < own_generation`, read from stored state, so it survives a reboot.

1. **Creation.** A new full session starts at own generation 1 with `Capabilities::of(profile)`, no peer statement, `acked` 0: owed.
2. **First send.** The owed statement is released by the first `poll` at which the session may send a message frame, after any RESYNC that poll owes: for I, the poll `Node::install_session` already makes for the hello (§7.6 rule (d)), so I's install outputs are the hello RESYNC then the statement; for R, the first `Node::tick` after its promotion (R sends nothing while Pending, §6.4). `send_message` never releases a statement, so a user send keeps its present output.
3. **Resend while owed.** `Node::tick` asks each Paired session; an owed statement is released again (same generation, same capabilities, a new frame, so a new entry) when `caps_resend_gap_ms` has passed since the last statement frame that session released: 60,000 ms by default, doubling after each resend up to 3,600,000 ms; RAM only, restarting at boot and at a capability change, as the reply limiter of §7.6 (line 606, R7-24). Rate only, never a security decision.
4. **Acknowledgement.** Every statement carries `ack_generation`. Accepting one with `ack_generation > acked` raises `acked`. A statement with `wants_ack` set leaves a reply owed: this side's own statement (with its `wants_ack` set only if its own is still owed), released at the next poll whatever the resend timer. A statement with `wants_ack` clear is not answered, so two sides that both hold acknowledgements stop: the exchange is two or three frames.
5. **After a reboot.** Nothing is sent if the own statement is acknowledged and the profile is unchanged. If the profile changed (`Capabilities::of(config.profile)` differs from the stored own capabilities), the load commits own generation + 1 with the new capabilities before any frame of that session is released (the boot commit, §8 boot step 2), and the new statement is owed. If the own generation is already 2^32 - 1, the change is not stated: K-08 is shown, the old statement stands, and the session keeps working at the old statement while the receiver enforces its new profile (a re-pairing resets the generation).
6. **Loss.** A lost statement is resent by item 3; a lost reply is answered again when the peer resends (item 4); a lost final reply leaves the peer's own statement owed, so the peer resends and is answered. Until a statement lands, the floor (section 7) keeps every frame deliverable, so loss costs capacity, not messages.

## 7. Limits the sender obeys

With `own = Capabilities::of(profile)` and `peer` the accepted statement's capabilities, or the floor if none:

- `max_frame = min(own.max_frame, peer.max_frame)`;
- `max_user_body = min(max_frame - 21 - 33, peer.max_body) - 1` (one byte for the application type; R7-11 keeps every body within DATA_RK);
- `chunk_payload = min(own.chunk_payload, peer.chunk_payload, max_frame - 27)`; §11 already lets a sender choose any payload from 32 to 249 and the receiver takes it from the first chunk (lines 974 and 975), so this needs no §11 change. Chunks are M5's; this rule binds when M5 lands.

**The floor** is `Capabilities::of(smallest §12 profile)`: MeshCore, 182-byte frames and P = 155 (§12 line 993; the QR or text row has no fixed number and is not a floor). Before the peer's statement arrives, a full session's largest user body is 182 - 54 - 1 = 127 bytes. Every statement version must accept the floor (K-01's lower bounds), which is what makes it safe to fall back to.

`send_check` keeps its order (Halted, Pending, BodyEmpty, BodyTooLong, cap); `BodyTooLong` is computed from these limits and changes nothing (R7-11, R9).

## 8. Receiver behaviour, refusals and loud failures

Every row rejects and delivers nothing (R9, §13 line 1022). "Drop" erases the entry and commits it (§1 line 23, §7.4 step 6); no row changes any capability state.

| Row | Condition | Action | State change |
|---|---|---|---|
| K-01 | Statement malformed: content not 18 bytes, a flag bit 1 to 7 set, or a field outside its range (section 4) | Drop, count (M-06's counter), show | Entry erased |
| K-02 | Statement version not supported, or fragmentation bit 0 clear | Drop, show "peer incompatible" | Entry erased; the peer stays at the floor (or its last accepted statement) |
| K-03 | Statement generation below the accepted one, or equal with different capability fields | Drop, show | Entry erased |
| K-04 | A frame longer than this side's own `max_frame` whose tag a served session holds | Reject before any AEAD trial, count, show once until a frame from that peer is accepted | None; entries kept (a forged long copy must not destroy the genuine frame's key, as M-04) |
| K-05 | An authentic DATA or DATA_RK body longer than this side's own `max_body` | Drop, count, show | Entry erased |
| K-06 | Statement `ack_generation` above this side's own generation | Drop, show | Entry erased |
| K-07 | Application type not 0x00 or 0x01 | Drop, count, show | Entry erased |
| K-08 | (sender) a capability change at own generation 2^32 - 1 | Do not state it; show | None |

- An oversize frame whose tag no served session holds stays silent: it is someone else's frame (M-03, line 1028).
- A resend (equal generation, identical capability fields) is accepted: it changes no peer capability, may raise `acked`, and is answered if `wants_ack` is set.
- K-02 does not stop the session. The floor is accepted by every version, so sending at the floor stays safe; the status tells the user the peer runs an incompatible build. A refused K-02 statement is not acknowledged, so a newer peer keeps resending at its paced interval and keeps the user informed.
- K-05 amends R7-11's last sentence ("Receivers are unchanged and still accept a DATA body up to the frame limit minus 21") for full sessions only: a full-session receiver accepts what it stated. No conforming sender produces such a body.
- The node shows each row as `Output::Status { peer: Some(peer), status: Status::Capability(id) }`. Today `Node::on_carrier` swallows authentic drops ("Authentic and dropped (M-05 to M-07), or halted by it. `Err(_) => {}`"); K-rows are the exception.

## 9. Store: what is persisted, and the record version

- **Hot record, 28 more bytes**: own generation (4), own capabilities (8), peer generation (4, 0 = none), peer capabilities (8), `acked` (4). RAM only: the resend timer and its doubling, the reply owed, the K-04 count and its "shown" flag.
- **Why the hot record.** Accepting a statement and erasing its entry must be one commit (§7.4 step 7); the hot record is written by every receipt anyway (§8 line 624), and 28 bytes on a record of up to 10,289 bytes (the code's `codec::hot_bound()`, unit `f0-hot-bound-fullest`) keeps it well under the frozen bound of 11,932 bytes (§8 line 687), and inside that bound's "at most 100 bytes of status, cadence counters and A values" (the code's counters are 12 bytes). The cold record would cost a cold program (up to about 7.3 KB) per statement.
- **Record version.** The §8 state record version byte (0x01, line 633) frames the ciphertext of "the serialized state" (line 636); v0.3 does not fix the serialization. The capability state is inside the ciphertext, so **the frozen record version 0x01 does not change and nothing here is blocked on the owner.** The implementation's inner codec version (`HOT_VERSION`, now 2, `crates/cairn-core/src/codec.rs`) goes to 3. No migration: the decoder already refuses unknown versions ("there is no migration", `codec.rs`), no build was released (U7-S1 (b), `decisions.md` 2026-11-26), and a record of an unknown inner version makes the session unavailable, not lost (U7-S1 (a)). The version policy and migration procedure remain a v0.4 item (U7-S1 (c)).

## 10. API the builder implements (the oracle's target)

New module `cairn_core::caps`, re-exported at the crate root as listed.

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
    pub fn floor() -> Self;                   // of(&MESHCORE)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Statement { pub version: u8, pub wants_ack: bool, pub generation: u32,
                       pub ack_generation: u32, pub caps: Capabilities }
pub fn encode_statement(s: &Statement) -> [u8; STATEMENT_LEN];
pub fn decode_statement(content: &[u8]) -> Result<Statement, CapsFailure>;   // K-01, K-02 only

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapsFailure { K01, K02, K03, K04, K05, K06, K07, K08 }
impl CapsFailure { pub fn as_str(self) -> &'static str; pub fn all() -> &'static [CapsFailure]; }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits { pub max_frame: usize, pub max_user_body: usize, pub chunk_payload: usize }
pub fn limits(own: &Capabilities, peer: Option<&Capabilities>) -> Limits;   // section 7, pure

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapsView { pub own_generation: u32, pub own: Capabilities,
                      pub peer: Option<(u32, Capabilities)>, pub acked: u32,
                      pub limits: Limits, pub oversize_frames: u32 }
```

Changes to existing types:

- `CoreError::Capability(CapsFailure)`: returned by `Session::on_frame` after the commit that consumed the entry (K-01 to K-03, K-05 to K-07), or before any trial with nothing changed (K-04).
- `node::Status::Capability(CapsFailure)`, with `Debug` printing `Capability(K02)` and so on (the oracle reads the status through that form; see section 12).
- `NodeConfig::caps_resend_gap_ms: u64`, set to 60,000 by `NodeConfig::new`.
- `Node::capabilities(&self, peer: &Fingerprint) -> Option<CapsView>`, `Node::max_user_body(&self, peer: &Fingerprint) -> Option<usize>` (for applications that size bodies; `cairn-wallet-link`'s `adapters/node.rs` `max_body` computes the limit from the profile today and must switch to it), `Session::capabilities(&self) -> Option<CapsView>` (`None` for a legacy session).
- `Session::poll` releases owed statements and replies (section 6); `send_check` uses `limits` (section 7); the receive path parses the envelope and runs section 8; `Session::load` restates on a profile change (section 6 item 5).
- `FailureId` is not extended (unit `m2_failure_ids_equal_table` pins it to §13).

## 11. Open points and the fail-closed choice for each

| # | Point | Choice | Why it is the closed side |
|---|---|---|---|
| O1 | Envelope on every user body (A) or an escape byte (B) | A | No content-based type inference; an unknown type is refused, never shown |
| O2 | Statement at pairing (bound into §6) or in the session | In the session only | §6 is frozen; a carrier change after pairing needs a restatement anyway |
| O3 | What to obey before the peer's statement | The floor (smallest §12 profile) | Every frame the floor allows is accepted by every valid statement |
| O4 | Incompatible version: stop the session or continue at the floor | Continue at the floor, show K-02 on every refused statement | The floor is safe by O3; stopping would let one frame brick a session |
| O5 | Equal generation, different fields | Refuse (K-03), keep the accepted one | Only a bug or a peer rollback produces it |
| O6 | Ack above own generation | Refuse (K-06), show | A sign of this side's rollback; not self-healed so it is not masked |
| O7 | Unknown reserved bits in `fragmentation` and `features` | Ignored (sent as 0) | They state optional support; ignoring them means not using them. `flags` reserved bits stay strict (K-01): they steer the protocol |
| O8 | Unknown application type | Drop, show (K-07) | Never delivered as user text |
| O9 | Oversize frame with a held tag | Refuse before AEAD, count, show once per peer until a frame is accepted; entries kept | Loud without letting a forged long frame consume an entry or flood the phone |
| O10 | A full-session receiver and DATA bodies above its stated `max_body` | Refuse (K-05), amending R7-11 for full sessions | A receiver accepts what it stated; no conforming sender exceeds it |
| O11 | Where the state lives | Hot record, inner codec version 3, outer record version 0x01 unchanged | One commit with the entry erasure; no frozen byte changes |
| O12 | Resend pacing | 60 s doubling to 1 h, RAM, restart at boot | Bounded airtime toward an absent peer, as the §7.6 limiter |
| O13 | Generation exhaustion | Do not restate, show K-08 | Never reuse a generation with new content |
| O14 | A version a newer node could also speak | Not addressed: a v0.4 node speaks version 1 only | A multi-version rule belongs with the version that needs it |
| O15 | Frames sent before a lowered statement arrives | Refused loudly at the receiver (K-04, K-05); not retried by the core | Message retry is the outbox's (U6) |

## 12. The oracle

Ten units in `conformance/tests/c8/units.rs`, wrappers in `conformance/tests/c8.rs`, all `pending`. They drive two `Node`s, or one `Node` against frames the test seals itself under entries it derives from the seed by §7.2 and §9.1, and they read the new behaviour through public API that already exists: `Node::boot`, `install_session`, `send`, `on_carrier`, `tick`, `into_medium`, `Output`, `seal_frame`, `open_frame`. The new failure ids are read through `format!("{:?}", status)` of `Output::Status` (for example `Capability(K02)`), so **`cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles today**, and every unit fails at run time against the baseline. Sizes come from the frozen specification (§7.1, §12) and from the draft's frame tables (`docs/spec-drafts/v0.4/capabilities.md`), never from the code under test. The draft is listed in `oracle_files.txt`, so a change to it re-freezes the oracle.

| Unit | Asks for |
|---|---|
| `c8-sender-uses-floor-before-statement` | Section 7 floor, both directions, then the peer's limits after the exchange |
| `c8-mismatched-profiles-deliver-or-fail-loudly` | Fast link to Meshtastic and back: every send is either delivered once or `BodyTooLong` with nothing written, and no frame exceeds the receiver's frame limit |
| `c8-no-body-above-peer-stated-maximum` | A stated `max_body` and a stated lower `max_frame` bound every body and every frame sent after them |
| `c8-replayed-statement-is-refused` | A byte-identical replay changes nothing; a resend of the same generation is accepted without change |
| `c8-older-statement-is-refused` | Older and conflicting generations are K-03 with no change, also after a reboot |
| `c8-incompatible-version-is-explicit-error` | K-02 for versions 0x00, 0x02, 0xFF and for fragmentation bit 0 clear; nothing delivered; the floor stays |
| `c8-statement-survives-reboot` | Both sides keep the peer's limits across a power loss; no restatement when unchanged; a profile change is restated as generation 2 |
| `c8-lost-statement-is-resent` | Not before the gap, at the gap, same generation and fields; the acknowledgement exchange; no statement after it |
| `c8-oversize-frame-is-loud` | K-04 shown, entries kept; an unheld oversize frame stays silent; K-05 |
| `c8-invalid-statement-is-refused` | K-01 (length, flags, every range), K-06, K-07; the floor stays; a valid statement then works |

## 13. What the build will change in existing tests (for the controller)

The design changes behaviour every full-session test can see. The builder adjusts these tests under the owner's grant of 2026-11-22 (`CLAUDE.md`), each with the reason "R7-C8" and the c8 unit that replaces its old expectation, listed in the pull request; no safety assertion is weakened. Expected categories, from a search of the tree at `3c00981`:

1. **Bodies sealed by hand for full sessions** need the application type byte (helpers `data_under`, `data_rk_under` and their callers): `conformance/tests/f0/{commit,halt,pins,support}.rs`, `conformance/tests/m4b/{epochs,halt,limit,property,retention,rows,rules}.rs`, `crates/cairn-core/tests/{m4b_session,m4b_review,c7_followups}.rs`.
2. **Bodies above the floor before any exchange**: the limit units (`m4-body-limit-is-uniform`, `m4-long-body-refused-without-state-change`, `conformance/tests/m4b/limit.rs`) and node tests sending long bodies (`crates/cairn-core/tests/node.rs`).
3. **Frame counts and send positions after creation and at ticks** (one statement frame from I's install, one from R's first tick, a reply): `crates/cairn-core/tests/node*.rs`, `m7_*.rs`, `wiring_*.rs`, `pairing_e2e.rs`, `boot_lease_power.rs`, `conformance/tests/m2_heap_scan.rs`, and the `cairn-accept` driver and checker (a statement is not a probe message).
4. **The hot record layout** (inner version 3, 28 bytes): `crates/cairn-core/tests/hot_bytes/`, `conformance/tests/f0/codec.rs` (`f0-hot-bound-fullest` gains 28 bytes and stays within 11,932).
5. **Applications sizing bodies from the profile**: `crates/cairn-wallet-link/src/adapters/node.rs` and its tests switch to `Node::max_user_body`.

The legacy epoch-0 suites (M2, M3, C7) are not affected. The controller may split the build: (a) envelope and limits with the floor, (b) statement, generation and persistence, (c) resend and acknowledgement, (d) K-04 and the node statuses.

## Proposed ruling R7-C8

### R7-C8 Authenticated per-session capabilities (U5, finding F3; proposed 2026-11-26 by the U5 design session; for the controller to record)

**Ruling.** For P=QP, ahead of specification v0.4, full sessions follow `docs/spec-drafts/v0.4/capabilities.md` (§7.8). The frozen v0.3 text is not edited; v0.4 carries the text.

1. **Envelope.** In a full session every DATA body and every non-empty DATA_RK body is `app_type || content`, inside the ciphertext. 0x00 is a user message (content at least 1 byte; empty is M-06) and is delivered as its content; 0x01 is a capability statement and is never delivered; any other type is K-07. The legacy epoch-0 path (`test-hooks`) keeps v0.3 bodies. Line 494's "user message body" and §7.4 step 7's "deliver the body" are read accordingly.
2. **Statement.** 18 bytes: version 0x01, flags (bit 0 `wants_ack`), generation u32, ack_generation u32, max_frame u16, max_body u16, chunk_payload u8, fragmentation u8 (bit 0 required), features u16. Validity as in the draft §7.8.2; invalid is K-01; another version or fragmentation bit 0 clear is K-02.
3. **Limits.** A sender obeys `min(own profile, peer's accepted statement)`, and the floor (the smallest §12 profile: 182-byte frames, chunk payload 155) until a statement is accepted. The largest user body is `min(max_frame - 54, peer max_body) - 1`. Line 504 and R7-11's sender limit are read with this frame limit. A longer body is `BodyTooLong` with nothing changed.
4. **Order.** A statement is accepted only if its generation is above the accepted one, or equal with identical capability fields (a resend, which changes no capability). Older or conflicting is K-03; an acknowledgement above the own generation is K-06. Refusals deliver nothing and change no capability state; the entry is erased as for M-06.
5. **Exchange.** A session states generation 1 at creation; restates with generation + 1 when its profile changes at load (K-08 at 2^32 - 1); sends the statement at the first poll that may send a message frame (I: the install poll, after the hello), resends it while unacknowledged every `caps_resend_gap_ms` (60 s, doubling to 1 h, RAM), and answers a statement with `wants_ack` at the next poll. `send_message` never releases a statement.
6. **Receiver.** A frame longer than the own `max_frame` whose tag is held is K-04: no trial, entries kept, counted, shown once per peer until a frame from it is accepted; with no held tag it stays silent (M-03). A full-session receiver refuses a body above its own `max_body` (K-05); this amends R7-11's last sentence for full sessions only.
7. **Store.** Own generation and capabilities, the peer's generation and capabilities, and `acked` are hot-record state, committed in the receipt or load commit before anything is released. The §8 record version 0x01 is unchanged; the code's inner hot codec version becomes 3, without migration (U7-S1 (a), (b)).
8. **Statuses.** The node shows every K-row as `Status::Capability(id)`. K-rows stay outside `FailureId` until a specification revision adds them to §13.

**Why.** F3: with v0.3's local check, a fast-link sender and a LoRa receiver lose every long message with no trace. The statement makes the receiver's limits known to the sender inside the authenticated session, ruling 4 of 2026-11-25 keeps it out of the frame types, and the floor keeps every frame deliverable while the statement is in flight.

**Cost.** One byte of every user body (the largest Meshtastic user body becomes 178 bytes after the exchange, 127 before it; MeshCore 127 throughout). One 40-byte DATA frame per side per session after pairing and after each profile change, plus resends while unacknowledged. 28 bytes of hot record. Behaviour every full-session test can see changes (section 13 of the design note): the build adjusts those tests under the owner's grant of 2026-11-22. Before the exchange completes, two Meshtastic nodes send at the MeshCore floor.

**Units (conformance, oracle written before the code by a session that does not implement):** `c8-sender-uses-floor-before-statement`, `c8-mismatched-profiles-deliver-or-fail-loudly`, `c8-no-body-above-peer-stated-maximum`, `c8-replayed-statement-is-refused`, `c8-older-statement-is-refused`, `c8-incompatible-version-is-explicit-error`, `c8-statement-survives-reboot`, `c8-lost-statement-is-resent`, `c8-oversize-frame-is-loud`, `c8-invalid-statement-is-refused`.

**Reversal.** Drop the envelope and the statement; restore the local `profile.max_frame` check and the silent oversize return. The oracle's units are retired with the ruling. Reversing after the build costs the inner hot codec version (3 back to 2) and the adjusted tests.

**Status.** Proposed. The question goes into `docs/review-packet.md` with C7 (U9). v0.3 is not edited.

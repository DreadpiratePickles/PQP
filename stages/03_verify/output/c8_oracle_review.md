ACCEPT WITH CHANGES (16 findings: 0 High, 6 Medium, 10 Low; prototype passes 10 of 10 units; 17 of 20 mutants killed)

# C8 oracle and U5 design (proposed ruling R7-C8): review before the build

Reviewed: `ORACLE_c8` = `5dc6687` as frozen (`shasum -a 256 -c stages/02_build/loop/c8/oracle.sha256` passes at the reviewed tip), on branch `pqp/u5-design` at `cf5e50d`. Date 2026-11-26. Files: the design note `stages/00_design/output/u5_capabilities_design.md` (with proposed ruling R7-C8), the draft `docs/spec-drafts/v0.4/capabilities.md`, `conformance/tests/c8.rs`, `conformance/tests/c8/units.rs`, `stages/02_build/loop/c8/`. Read for comparison: U5 and F3 in `docs/superpowers/plans/2026-11-25-p-eq-qp.md` and the outside assessment, ruling 4 of "2026-11-25: Owner instruction, branch P=QP" and U7-S1 in `stages/00_design/output/decisions.md`, R7-11 in `revision7_rulings.md`, the precedent `c7_oracle_review.md`, the frozen `docs/spec/cairn-wire-v0.3.md` at every line the design cites (28, 61, 486, 494, 504, 514, 575 to 590, 603, 606, 624, 633, 636, 687, 690, 725, 727, 963 to 975, 988 to 996, 1022 to 1031), and the code the design changes (`session.rs`, `session/{send,receive,compose,create,load,state}.rs`, `codec.rs`, `codec/hot.rs`, `node.rs`, `node/{carrier,rows}.rs`, `cairn-store/src/record.rs`).

Who: one Claude session (Opus) that wrote neither the design, the draft nor the oracle, and will not build C8. This is a review by an AI session. No human has checked it. Nothing here is a claim about the security of the design; it says what was read, run and found.

**Summary.** The design meets U5's test column in the cases it covers, and the oracle is sound: a throwaway prototype written from the design note passes all ten units with no change to the oracle, so no unit asks for something the design does not say, and every later assertion of every unit is reachable (section 6). Seventeen of twenty mutants fail at least one unit. The three that survive (no doubling of the resend interval, length checked before version, K-rows that keep their entry) are gaps, closed by five review probes in `conformance/tests/c8_review_probes.rs`. The findings that need a change before the build are about the text around the oracle, not the units: the upgrade from codec 2 shows `SessionLost`, not "unavailable" as the note says (C8O-1); a pre-envelope build paired with a post-envelope build alters messages silently (C8O-2); K-06 refuses an authentic, newer statement and can leave a rolled-back node on stale limits for good (C8O-6); the pairing wiring would send the statement in place of the hello (C8O-16); and section 13 misses the F0 and M4b oracle files the build must change, which the build loop cannot touch (C8O-13).

## Findings

| ID | Severity | Finding | Evidence | Change wanted |
|---|---|---|---|---|
| C8O-1 | Medium | **A device with codec-2 data shows `SessionLost` after the upgrade, not "unavailable".** Design §9 says a record of an unknown inner version "makes the session unavailable, not lost (U7-S1 (a))". There are three version bytes: the frozen §8 record version (0x01, `cairn-store/src/record.rs:25`), the store's hot envelope inside the ciphertext (0x01, `record.rs:32`, which U7-S1 (a) made `Unavailable`, `record.rs:330`), and the core codec's version (`codec.rs:124`, 2 to 3). The core decoder returns S-02 for any other value (`codec/hot.rs:331`); `Node::load_rows` maps `Reject(S02)` to `refuse_row` (`node/rows.rs:109-121`), which sets `lost` and outputs `Status::SessionLost`. The records stay, every boot retries and fails again, and the phone says the session is lost: re-pair in person. That is fail-closed (no key is reused, nothing is delivered), but it is not what the note says, and U7-S1 (a) reads "outer or inside the ciphertext ... never lost". | Read of the code paths above; the prototype bumps `HOT_VERSION` to 3 and the frozen F0 unit `f0-hot-v2-strict` (version 3 must be S-02) and `f0/codec.rs:66` (`hot[0] == 2`) both encode the current mapping. | Either map an unknown core codec version to `Unavailable` (the store path: kept, `Status::StoreError`, retried at boot) with a unit, as U7-S1 (a) asks; or record a ruling that the core codec version byte is outside U7-S1 (a) and correct design §9 and R7-C8 item 7 to say "the session shows `SessionLost` and must be re-paired; its records are kept". |
| C8O-2 | Medium | **Mixed builds alter messages silently.** Nothing on air or in the pairing tells a post-envelope node that its peer runs a pre-envelope build: the pairing is unchanged and R7-C8 binds nothing. A pre-envelope body that starts with 0x00 is delivered one byte short; one that starts with 0x01 and has 19 bytes is taken as a capability statement and moves state; others are K-07 (loud). In the other direction the old build delivers `0x00 || body` with an extra byte, and every statement as 19 bytes of user text. F3 asks to "fail explicitly on incompatible versions". U7-S1 (b) says no build was released, so this hits development devices only, but the codec bump of C8O-1 forces a re-pairing on the upgraded device, and that re-pairing can be with a device that was not upgraded. | Design §3, §5; R7-C8 item 1; no version field in §6 or the envelope. | Record in R7-C8 that pre- and post-envelope builds must not be paired and that both devices are upgraded before re-pairing (a statement of the limit, cheap), or bind the envelope into something both sides check (a §6 change, frozen, so v0.4 work). Say which in the ruling. |
| C8O-3 | Low | **Check order inside a statement is not fixed.** Draft §7.8.2 lists "Content exactly the Total above ... Otherwise K-01" before "A statement whose version is not one this side implements ... is K-02", and also says "A later version keeps the version byte first". A later version of another length is then K-01 ("malformed") under the listed order and K-02 ("peer incompatible") under the stated intent. The mutant that checks the length first passes all ten units. Also open: a statement with fragmentation bit 0 clear and a field out of range (K-01 or K-02?), and generation 0 (C8O-12). | Mutant `len_before_version`, section 6. | Write the order: version (K-02, any length of at least 1 byte; empty content K-01), then length, flags and ranges (K-01), then fragmentation bit 0 (K-02), then K-06, then K-03. Add probe `c8_probe_version_before_length` as a unit. |
| C8O-4 | Medium | **Three refusal properties are untested: K-rows erase their entry, a refused statement acknowledges nothing, and it owes no answer.** Only K-05 checks that the entry is gone. A build that rolls back K-01, K-02, K-03, K-06 and K-07 instead of erasing passes all ten units (mutant `k_rows_keep_entry`). Nothing checks that the `ack_generation` of a refused statement is ignored, or that a refused statement with `wants_ack` is not answered. The draft says "A received statement with `wants_ack` set is answered" (§7.8.5, "Acknowledgement"): "received", not "accepted", so a builder could answer refused ones. | Mutant `k_rows_keep_entry` survives; probes `c8_probe_k_rows_erase_the_entry` and `c8_probe_refused_statement_acknowledges_nothing`. | Change "received" to "accepted" in §7.8.5 and in design §6 item 4. Add both probes as units. |
| C8O-5 | Low | **Units missing for parts the ruling states.** Untested: the doubling of the resend interval and its 1-hour ceiling (mutant `no_double` survives); `NodeConfig::caps_resend_gap_ms`; the counts of K-01, K-05 and K-07 ("Drop, count, show"); the K-04 count; K-08 at all; a statement carried in DATA_RK while Proposing (§9.1 line 727, design §5 "Under the ratchet"); a capped session holding its statement until the cap is released; a Pending R that ticks before promotion sending no statement; the new API (`Node::capabilities`, `Node::max_user_body`, `Session::capabilities`, `CapsView`, `caps::limits`), which `cairn-wallet-link` must switch to. | Section 6 and the survivors; probes `c8_probe_resend_interval_doubles_to_ceiling`, `c8_probe_k_rows_counted`. | Add the two probes as units. Add units for DATA_RK, the capped hold and the Pending tick. Test the API in a target built after the API exists. K-08 needs a codec-level state edit (as `c7-older-report-changes-nothing` does); say in the note if it stays untested. |
| C8O-6 | Medium | **K-06 refuses an authentic, newer statement, and with no self-healing a rolled-back node can stay on stale peer limits for good.** If a node's store went back (§8 line 690; apart from a lying peer, the only way K-06 arises, since the own generation is committed before any statement leaves), every later statement of the peer carries an `ack_generation` above the node's own generation and is refused whole, capability fields included. The node keeps its stale view of the peer (or the floor). If the peer has since lowered its limits, every longer message is refused at the peer (K-04 or K-05) until a new pairing. Worse, the rolled-back node then reuses its own generations with new content: the peer answers K-03 and keeps stale limits for it too. O13 says "never reuse a generation with new content"; the rollback breaks that, and K-06 is exactly the signal that it happened. | Design §4 "Rollback", §8 K-06 row, O6, O13; draft §7.8.5 "Accepting". | Keep K-06 shown, but (a) still take the capability fields of a K-06 statement whose generation is newer (they are authentic and only constrain this side, so obeying them is the closed side for delivery), and do not raise `acked` from it; and (b) on K-06, raise the own generation above the acknowledged value at the next commit and restate, so no generation is reused. If (b) is judged to mask the rollback, keep (a) alone and say in the note that a rolled-back node runs on stale limits until re-pairing. |
| C8O-7 | Low | **The floor is defined by reference, so it moves if §12 changes.** Draft §7.8.3: "the §12 profile with the smallest numeric Largest Cairn frame". R7-C8 item 3 gives numbers (182, 155). §12 line 993 itself marks MeshCore's 182 bytes as resting on a MAC size that is UNSOURCED for `RAW_CUSTOM`. A new, smaller carrier row, or a correction of that line, changes the floor of one build and not the other, and "every valid statement accepts the floor" then fails across builds: an old node refuses the new node's honest statement as K-01. The oracle reads the floor from §12 too, so it would move with the text. | Draft §7.8.3; R7-C8 item 3; v0.3 line 993; `units.rs` `K::read` floor. | Fix the floor as constants in §7.8.3 (182 / 128 / 155, citing line 993) and say that a carrier below it needs a new statement version. |
| C8O-8 | Low | **K-04 is unauthenticated, and the text does not say so.** Anyone on the carrier who holds a genuine frame the receiver has not yet accepted (one the receiver missed, or one captured before delivery) can pad it past the limit and make the receiver show K-04 for that peer, again after every accepted frame. Entries are kept, so no message is lost; the harm is a false status. §13 line 1022 also uses "silent" for "no reply on air": every K-row sends no reply on air, and the draft should say that, since "show" could be read as a reply. | Draft §7.8.6 K-04; design O9; §7.4 step 4 (M-04 has the same property and is only counted). | Say in §7.8.6 that K-04 is not authenticated (as M-04), that the phone's text must not say the peer is misconfigured, and that no K-row sends anything on air. |
| C8O-9 | Low | **Statements can be told apart on air and dropped selectively; after a profile decrease the sender's side is then silent.** A statement is a 40-byte DATA frame (73 as DATA_RK), released right after the hello and then at 60 s, 180 s, 420 s and so on. A carrier that drops only these keeps both sides at the floor (capacity, not loss), or, after one side reboots onto a smaller carrier, keeps the peer on the older, wider statement. The peer's long messages are then refused loudly at the smaller side (K-04, K-05), but the sender's user sees them as sent. K1 (§7.8.8) admits this ("at the time of the statement the sender obeys") and O15 defers retries to U6. U5's test column is met only on the receiving side in that window. | Draft §7.8.3, §7.8.8 K1; design O15; frame sizes §7.1. | Say this in K1 and O15. Cheap mitigation: a K-04 or K-05 refusal while the own statement is owed makes it due at the next poll, whatever the timer. Padding statements to a user-like length is a C4b question. |
| C8O-10 | Low | **The envelope's scope stops at DATA and DATA_RK; §11 objects are not covered.** Long user messages travel as §11 CHUNK objects once M5 lands. The draft does not say whether a reassembled object is an application message. An M5 build that delivers objects without the type check would show an unknown type or a statement to the user (R9). | Draft §7.8.1 ("Every DATA body, and every DATA_RK body that is not empty"); design §7 "Chunks are M5's". | Say now that an object delivered to the user is an application message (type byte first, K-07 otherwise), or that M5 cannot start before a ruling says so. |
| C8O-11 | Low | **K3 is worded wrongly.** "until then both parties send at the floor" (draft §7.8.8). A party obeys the peer's statement as soon as it accepts it, whether or not its own statement is acknowledged; unit `c8-mismatched-profiles-deliver-or-fail-loudly` relies on that (R obeys I's limits before I has R's). | Draft §7.8.8; `units.rs` phase 1 of that unit. | "until a party has accepted the peer's statement, it sends at the floor." |
| C8O-12 | Low | **Generation 0 is not specified.** "1 for the first statement of a session", but validity does not refuse 0. With no statement accepted (stored generation 0, "none"), a generation-0 statement is "equal" and its fields are compared with nothing: one build says K-03, another treats it as a resend and raises `acked` from it, a third stores it. | Draft §7.8.2, §7.8.5 "Accepting"; design §9 "peer generation (4, 0 = none)". | Generation 0 is K-01. Add the case to `c8-invalid-statement-is-refused` when the oracle is re-frozen. |
| C8O-13 | Medium | **Section 13 misses oracle files, and the build loop cannot run this build.** The build must change F0 oracle files: `crates/cairn-core/src/session/state.rs` (the hot state holds the capability state), `error.rs` (`CoreError::Capability`), `lib.rs` (the `caps` module), and the F0 tests `conformance/tests/f0/state.rs` (a `SessionCounters` literal: the target no longer compiles with the prototype), `f0/codec.rs` (version byte 2, strictness cases 0, 1, 3) and the M4b oracle tests. Each re-freezes `ORACLE_f0` or `ORACLE_m4b`. The loop's `protected_paths.txt` protects `conformance/**`, so a loop worker cannot make these changes. Section 13 also predicts changes the prototype did not need (`c7_followups.rs`, `boot_lease_power.rs` pass) and misses some it did (section 5). | Prototype run of the existing suites, section 5; `stages/02_build/loop/f0/oracle_files.txt`; `protected_paths.txt`. | Replace section 13's list with the measured one in section 5 below, name the oracle re-freezes, and say the build is done outside the loop (or the controller widens the loop's mutable set for it). |
| C8O-14 | Low | **Order of K-rows and the §9 halt rows is not stated.** The design treats K-rows as drops "as for M-06" (step 6), so an authentic DATA_RK whose body is K-05 or K-07 never reaches the ratchet row and cannot halt. Existing halt tests (in `m4b_review.rs`, `m4b_session.rs`, `node_refusals.rs`, and by their names the M4b units R-01 to R-04) forge DATA_RK bodies without a type byte; with the prototype they now end in K-07 instead of `HaltedBy`. The safe adjustment adds the type byte and keeps `HaltedBy`; changing the expected result to K-07 would weaken a halt assertion. | `m4b_review.rs:873-884` (`body: b"never"`, expects `HaltedBy`); section 5. | Say in §7.8 that K-rows are evaluated at §7.4 step 6, before the §9 row. In the pull request, say for each halt test that only the body gained its type byte. |
| C8O-15 | Low | **Two wordings of R7-C8 overstate.** Item 1: "Line 494's 'user message body' and §7.4 step 7's 'deliver the body' are read accordingly". This is an amendment for full sessions, not a reading: it changes what an authentic v0.3 body means (C8O-2). The design also cites ruling 4 of 2026-11-25 as a constraint on control messages in general; the ruling names mailbox descriptors only, so R7-C8 extends its approach. | R7-C8 item 1; design header "Constraint from the owner's instruction"; `decisions.md` ruling 4. | "are amended for full sessions"; "follows the approach of ruling 4". |
| C8O-16 | Medium | **The pairing wiring keeps only the last frame of I's install, which becomes the statement, not the hello.** `Node::save` (`node/wiring.rs:726-731`) stores each `Output::Carrier` of `install` into the one slot `wiring.hello`, so the last one wins; `PairEffect::SendHello` then sends that frame over the pairing link as a §12 record and by carrier (`wiring.rs:665-671`). With design §6 item 2 ("I's install outputs are the hello RESYNC then the statement") the statement goes on the pairing link in place of the hello and the hello is never released. R is still promoted by the statement (any accepted frame), and rule (d) re-sends the hello later, so nothing is lost for good, but §6.4's "the hello goes over the pairing link" no longer holds. The c8 oracle cannot see it: it installs sessions without the `pairing` feature. With the prototype `wiring_replace::the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` and `wiring_pair::r_is_pending_until_the_hello_promotes_it` fail. | `wiring.rs` lines above; section 5. | Either (a) the wiring keeps every frame of the install: the hello on the link and by carrier as today, the statement by carrier after it; or (b) I's first statement is released at I's first `tick` rather than in the install outputs, which leaves the install and the pairing wiring unchanged (unit `c8-lost-statement-is-resent` then changes, a re-freeze). Add a unit under the `pairing` feature (a `cairn-core` test) that the link carries the hello and the carrier carries both. |

## 1. U5's test column (question 1)

| U5 test | Met? | Where |
|---|---|---|
| Mismatched profiles deliver or fail loudly, never drop silently | Yes for frames sent under the statement the sender holds: the sender refuses at the interface (`BodyTooLong`, nothing written) and the floor makes every frame deliverable before a statement. Not silent at the receiver in any case (K-04 for an oversize frame with a held tag, K-05 for a long body). Still silent: the sender's side for frames sent before a lowered statement arrives (C8O-9, O15); mixed pre- and post-envelope builds (C8O-2). | Units 1 to 3, 9; prototype |
| A replayed or older statement is refused | Yes. A byte-identical replay finds no tag (entry erased, §7.4 line 581); an older or conflicting generation is K-03 with nothing changed, also after a reboot. Gap: K-rows other than K-05 erasing their entry (C8O-4). | Units 4, 5 |
| Smallest profile before the statement | Yes: the floor, MeshCore 182 / 128 / 155, 127-byte user body. Its definition should be fixed numbers (C8O-7). | Units 1, 2, 6, 10 |
| Incompatible version is an explicit error | Yes for 18-byte statements of another version and for fragmentation bit 0 clear (K-02, shown, nothing delivered, floor kept). Not pinned for a later version of another length (C8O-3). | Unit 6 |

## 2. Security (question 2)

**Carrier attacker, no session keys.** A statement is an ordinary DATA frame: it cannot be forged or altered (AEAD, `AAD = type || tag`, §7.1 line 486). Replays find no tag. Reordering by a relay is caught by the generation (K-03). The attacker can drop statements, so both sides stay at the floor; no message is lost (capacity only). Statements are recognisable by length and timing, so the attacker can drop only them (C8O-9); after a profile decrease that keeps the peer on stale wider limits, loud at the receiver and silent at the sender. The attacker can trigger K-04 statuses with padded copies of genuine frames it holds, without consuming any entry (C8O-8). No lockout: the floor is accepted by every valid statement and K-02 does not stop the session. No state change in the core: K-04 changes nothing; every other K-row needs an authentic frame.

**Peer with the session keys.** `max_body` is a u16 and must lie in [128, max_frame - 54], `max_frame` in [182, 65535], `chunk_payload` in [155, min(249, max_frame - 27)] (K-01 otherwise): a max body of 0 or 2^32 cannot be stated. An acknowledgement above the own generation is K-06. Limit flips are allowed, one generation each; the sender computes the limit at every send, so no stale state. Each statement with `wants_ack` costs this side one reply frame and one hot-record write: 1 to 1, no amplification. A peer that states generation 2^32 - 1 can never restate to this side; it harms only itself. The real weak point is K-06 (C8O-6), which a malicious peer could also use to freeze this side's view of it, by acknowledging a generation this side never stated. That is self-harm too: the peer freezes the limits it is sent under.

**Type byte inside the ciphertext.** Yes, in every case: it is the first byte of the AEAD plaintext of DATA and of a non-empty DATA_RK body (after `ratchet_pk` and `absorb`). An empty DATA_RK body has none. RESYNC, CHUNK and ACK are unchanged. **Unknown type reaching the user (R9):** not in a full session (K-07, unit 10, mutant `deliver_unknown_type` killed). Open: §11 objects once M5 lands (C8O-10) and mixed builds (C8O-2).

## 3. The fifteen open points (question 3)

| # | Point | Design's choice | Verdict |
|---|---|---|---|
| O1 | Envelope (A) or escape byte (B) | A | Agree. One parser meaning per byte, the fixed cost is one byte, and it serves ruling 4's later control messages. B infers the type from content. The price is C8O-2. |
| O2 | Statement at pairing or in the session | Session | Agree. §6 is frozen and a carrier change needs a restatement anyway. |
| O3 | Before the statement | The floor | Agree. Fix it as numbers (C8O-7). |
| O4 | Incompatible version: stop or continue at the floor | Continue at the floor, show K-02 | Agree. Stopping would let one authentic statement from a newer build end a working session; the floor is accepted by every version. |
| O5 | Equal generation, other fields | K-03 | Agree. |
| O6 | Ack above own generation | K-06, refuse, no self-healing | Disagree in part (C8O-6). Keep showing it, but take the newer capability fields and move the own generation past the ack, so the rollback does not lead to generation reuse. |
| O7 | Reserved bits of `fragmentation` and `features` | Ignored; `flags` strict | Agree. |
| O8 | Unknown application type | K-07 | Agree. |
| O9 | Oversize frame with a held tag | K-04 before AEAD, entries kept, shown once per peer | Agree. Say it is unauthenticated (C8O-8). |
| O10 | Bodies above the own `max_body` | K-05, amending R7-11's receiver sentence for full sessions | Agree. No conforming sender produces such a body under R7-11. The legacy unit `m2-receiver-accepts-data-body-to-frame-limit` runs on epoch-0 sessions and still passes with the prototype. |
| O11 | Where the state lives | Hot record, codec 3, record version 0x01 unchanged | Agree on the place. The claim about U7-S1 is wrong (C8O-1). |
| O12 | Resend pacing | 60 s doubling to 1 h, RAM | Agree. Untested (C8O-5). |
| O13 | Generation exhaustion | K-08, do not restate | Agree. Untested; see C8O-6 for the other way a generation can be reused. |
| O14 | Several versions | Version 1 only | Agree, but the parse order must already let later versions be K-02 (C8O-3). |
| O15 | Frames sent before a lowered statement | Refused loudly at the receiver, no core retry | Agree, and say that the sender's side is silent until U6 (C8O-9). |

**The amendment to R7-11's receiver part** is consistent with R7-11's own reasoning (a sender never exceeds frame minus 54) and limited to full sessions. It needs no change to §13 rows. R7-11's "Receivers are unchanged" sentence should carry a pointer to R7-C8 when the controller records it.

## 4. Persistence (question 4)

- **The frozen record version 0x01 is untouched.** The §8 record version (line 633, `record.rs:25`) and the store's hot envelope version (`record.rs:32`) do not change. Only the core codec's own first byte inside the plaintext goes from 2 to 3. With the prototype the 28 bytes sit after the session counters. `f0-hot-bound-fullest` gains 28 bytes (10,289 to 10,317), within the frozen 11,932. Counters plus capability state are 40 bytes, within line 687's "at most 100 bytes of status, cadence counters and A values". The capability state is a new kind of content in that allowance; v0.4's line 624 change (draft "Changes") names it.
- **A device with codec-2 data after the upgrade:** each session's hot record is refused as S-02 at load, the phone shows `SessionLost` for that peer at every boot, the records stay until DELETE_SESSION or a new pairing, nothing is sent or delivered for it, and the user must re-pair in person. Fail-closed, but not the "unavailable" the note describes (C8O-1). A downgrade back to the codec-2 build would load the records again, because they are kept.
- **"Committed in the load commit"** (R7-C8 item 7): today a load commits only when a boot RESYNC is sealed. A session that never sealed has no load commit. Committing the new generation with the first frame that session releases also satisfies "before anything is released", and a second reboot before that frame restates the same generation with the same content, so no generation is reused. The text should allow either.

## 5. Existing tests the build must adjust (question 5, measured)

The prototype (section 6) was run against the existing suites: `cargo test -p cairn-core --features pairing,test-hooks --no-fail-fast`, the conformance targets f0, m2, m3, m4a, m4b, c7 and m2_heap_scan, and the packages cairn-accept, cairn-wallet-link and cairn-sim. These are the failures a minimal correct build causes. The builder's own build will differ in detail.

The design's categories (section 13) are: (1) bodies sealed by hand need the type byte; (2) bodies above the floor before any exchange; (3) frame counts and positions (a statement takes a message entry and counts for cadence (a), so a proposal comes one frame earlier); (4) the hot layout; (5) applications that size bodies from the profile. The category column is the reviewer's reading of each test's name and of two spot checks (`node_refusals.rs:407`, `checker_sensitivity.rs:263`), not a diagnosis of every test.

| Suite (oracle) | Fails with the prototype | Category | Note |
|---|---|---|---|
| conformance `f0` (`ORACLE_f0`) | target does not compile: `f0/state.rs` builds a `SessionCounters` literal | 4 | Also `f0/codec.rs:66`, `:577` (version byte 2) and the strictness cases `[0, 1, 3]` (`:270`), which become `[0, 1, 2]` with S-02 kept for each. F0's oracle files also include `session/state.rs`, `error.rs` and `lib.rs`, which the build changes. Re-freeze. |
| conformance `m4b` (`ORACLE_m4b`), 21 of 54 | `m4_s13_r_01` to `r_04`, `m4_halt_survives_reboot`, `m4_halting_frame_not_delivered_after_reboot`, `m4_release_not_reported_for_halting_frame`, `m4_s9_2_ratchet_17_c0` to `19_c0`, `m4_s9_2_rows_through_session`; `m4_body_limit_is_uniform`, `m4_long_body_refused_without_state_change`, `m4_limit_level_allows_proposal_sends`; `m4_five_derivations`, `m4_proposer_reads_next_epoch_early`, `m4_retention_ends_at_64_or_next_step`, `m4_retained_entries_count_toward_skipped_cap`, `m3_rule_c_watches_acknowledged_chain`, `m3_reply_fresh_when_last_report_is_another_epoch`, `m3_no_boot_resync_after_chain_replaced` | 1 (halts and rows), 2 (limits), 3 (the rest) | The R-01 to R-04 and halt units must keep `HaltedBy` (C8O-14). Re-freeze. |
| conformance `m2`, `m3`, `m4a`, `c7`, `m2_heap_scan` | none | none | The legacy suites are unaffected, as the design says. `m2_heap_scan` also passes, although section 13 lists it. |
| `cairn-core` `m4b_review.rs` | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable`, `a_legacy_proposal_is_durable_in_both_records`, `a_halt_on_the_legacy_receive_path_is_stored`, `a_refused_halting_commit_delivers_nothing_and_the_second_copy_halts`, `a_refused_acceptance_keeps_the_boot_resync_owed` | 1 | The test-hooks `recv` on a full session runs the same receive path, so "legacy" in these names does not mean unaffected. Keep every halt assertion. |
| `cairn-core` `m4b_session.rs` | `a_halt_under_an_ahead_chain_consumes_the_entry_and_nothing_else` | 1 | Keep the halt. |
| `cairn-core` `m7_review.rs` | `a_halt_that_could_not_be_stored_is_listed`, `a_held_boot_resync_of_a_halted_session_is_not_sent`, `a_repeated_refusal_in_tick_is_shown_once`, `a_refused_hello_is_sealed_anew_and_opens`, `a_timer_that_went_back_does_not_block_a_held_boot_resync`, `the_body_limit_of_the_node_is_the_proposal_limit`, `a_held_session_is_not_polled`, `a_session_shows_its_halt_and_does_not_poll_while_pending` | 2, 3 | `the_body_limit_of_the_node_is_the_proposal_limit` becomes the floor before the exchange and `min(...) - 1` after it. |
| `cairn-core` `m7_slice_review.rs` | `a_refusal_in_tick_is_shown_again_after_a_poll_of_the_row_succeeds` | 3 | A `tick` now also releases statements. |
| `cairn-core` `node.rs` | `a_held_boot_resync_precedes_the_first_message`, `a_capped_send_is_refused_and_the_node_holds_nothing`, `pending_sends_nothing_is_promoted_by_the_hello_and_stays_paired`, `reboot_resumes_every_session_and_paces_one_boot_resync_each` | 3 | Keep "held boot RESYNC first" and "Pending sends nothing"; add the statement to the expected frames. |
| `cairn-core` `node_power.rs`, `node_ratchet.rs`, `node_rng.rs` | `send_outputs_only_after_commit`; `a_step_survives_power_loss_at_every_storage_write`, `a_reboot_between_proposal_and_answer_keeps_the_step`; `a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data` | 3 | Commit-before-release and power-loss tests: the frame counts change, not the property. Check that each still cuts power at every write. |
| `cairn-core` `node_refusals.rs` | `a_capped_send_is_refused_and_its_release_is_reported`, `a_halt_is_stored_reported_and_silent_after_a_reboot`, `a_held_boot_resync_goes_with_its_deleted_session`, `chunk_and_ack_frames_are_dropped`, `a_halt_cut_by_power_loss_halts_on_the_second_copy` | 1, 3 | `chunk_and_ack_frames_are_dropped`: the final hand-sealed DATA has no type byte and is now K-07 (`node_refusals.rs:407`); add the byte and keep "the dropped frame consumed nothing". |
| `cairn-core` `wiring_pair.rs`, `wiring_replace.rs` | `r_is_pending_until_the_hello_promotes_it`, `the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` | C8O-16 | A defect of the design, not a test to adjust. |
| `cairn-core` `c7_followups.rs`, `boot_lease_power.rs`, `pairing_e2e.rs`, `m7_fix_review.rs` | none | none | Section 13 lists the first two; they pass. |
| `cairn-accept` `checker_sensitivity.rs` | `a_lost_probe_when_the_healing_resyncs_are_dropped_is_a_violation` | 3 | The planted fault (R's RESYNCs dropped on seed 4008) no longer produces the violation, because the traffic changed. This is a checker-sensitivity test: replace the seed or the fault so that a planted fault is still caught. Deleting it would weaken the harness. |
| `cairn-accept` `smoke.rs` | `a_long_conversation_steps_three_times_in_each_direction` | 3 | Step counts. |
| `cairn-wallet-link` `b1_node_link.rs`, `node_capped.rs`, `node_reboot.rs`, `node_repair.rs` | `b1_more_seeds`, `b1_hundred_pairs_at_twenty_percent_loss`, `capped_bodies_stay_with_the_ferry`, `a_signer_reboot_shows_the_request_again_and_signs_only_on_a_fresh_confirm`, `a_stale_ferry_is_replaced_and_a_stale_display_signs_nothing` | 5, 3 | The adapter sizes from the profile (design §10); with `Node::max_user_body` its ferry bodies must fit 127 bytes before the exchange. The wallet link is parked, but these tests run in `make verify`. |

In all: the F0 target and 58 named tests (21 conformance M4b, 30 `cairn-core`, 2 `cairn-accept`, 5 `cairn-wallet-link`).

**Could an adjustment weaken a safety assertion?** Yes, in two places, and the pull request should be checked for both. (1) The halt tests (C8O-14): the only correct change is to add the type byte to the hand-sealed body and keep `HaltedBy`, the stored halt and the empty tag table. (2) Frame-count and position tests (`node*.rs`, `m7_*.rs`, `wiring_*.rs`): a statement frame takes a message entry, so positions shift by one. An adjustment that drops a "one entry per message" or "commit before release" check, rather than adding the statement to the expected frames, would weaken it. Every other category (body sizes at the floor, hot layout) changes numbers, not properties.

## 6. Prototype check (question 6)

**Prototype.** A throwaway change in a scratch copy of the tree at `cf5e50d` (not committed; `/private/tmp/.../scratchpad/c8proto/`, the session's scratch folder), about 400 lines: a `caps` module (types, statement codec with the draft's validity, `limits`, the 28-byte hot part), the hot codec at version 3 with the 28 bytes after the counters, `CapsHot::new(profile)` at session creation, restatement at load when the profile's statement differs, `send_check` from `limits` with the floor, the 0x00 envelope in `send_message`, `caps_poll` in `Session::poll` (owed statement at the first poll and every interval, doubling to 1 h, an owed reply at the next poll whatever the timer, nothing while capped), the envelope and K-01 to K-07 at §7.4 step 6 in `receive_inner` (erase and commit, then `CoreError::Capability`), the statement applied before the receipt commit and never delivered, `Status::Capability` in the node, and K-04 in `Node::on_carrier` with a shown flag per row reset by an accepted frame. K-08, the new public API and the K-04 count were not built; the K-01, K-05 and K-07 counts were added after the mutant run.

**Result.** `cargo test --manifest-path conformance/Cargo.toml --locked --test c8`: baseline 0 passed, 10 failed; prototype **10 passed, 0 failed**, at the first run, with no change to the oracle. No failure was the oracle's fault. The probes (with the K-01, K-05 and K-07 counts added to the prototype after the mutant run; that change touches no c8 unit): all 5 fail against the baseline (`cf5e50d`) and all 5 pass against the prototype. Each survivor mutant fails its probe: `no_double` fails `c8_probe_resend_interval_doubles_to_ceiling`, `len_before_version` fails `c8_probe_version_before_length`, `k_rows_keep_entry` fails `c8_probe_k_rows_erase_the_entry` and `c8_probe_k_rows_counted`.

**Mutants** (one at a time, switched at compile time; "killed by" lists the units that fail):

| # | Mutant | What it breaks | Killed by |
|---|---|---|---|
| 1 | `keep_entry_on_statement` | Skip the replay check: an accepted statement's entry is not erased | `replayed-statement-is-refused` |
| 2 | `accept_older` | Accept and store an older generation | `older-statement-is-refused` |
| 3 | `accept_conflicting` | Accept an equal generation with other fields | `older-statement-is-refused` |
| 4 | `deliver_unknown_type` | Deliver an unknown application type as user content | `invalid-statement-is-refused` |
| 5 | `ignore_peer_max` | Sender uses its own capabilities, never the peer's | 8 units (all but `lost-statement-is-resent`, `oversize-frame-is-loud`) |
| 6 | `local_profile_before_statement` | Own profile instead of the floor until a statement | `sender-uses-floor`, `mismatched-profiles`, `incompatible-version`, `invalid-statement` |
| 7 | `sender_no_limit` | No `BodyTooLong` from the limits | 8 units |
| 8 | `silent_drop_oversize` | Receiver returns silently on an oversize frame (no K-04) | `oversize-frame-is-loud` |
| 9 | `no_resend` | Owed statement sent once, never resent | `lost-statement-is-resent` |
| 10 | `forget_on_reboot` | Capability state not persisted (zeros in the record) | `older-statement-is-refused`, `statement-survives-reboot` |
| 11 | `no_restate` | No new generation on a profile change at load | `statement-survives-reboot` |
| 12 | `restate_every_boot` | New generation at every boot | `statement-survives-reboot` |
| 13 | `no_reply` | A `wants_ack` statement is never answered | `sender-uses-floor`, `lost-statement-is-resent`, `statement-survives-reboot` |
| 14 | `wants_never` | `wants_ack` never set | `sender-uses-floor`, `lost-statement-is-resent`, `statement-survives-reboot` |
| 15 | `no_k05` | Receiver accepts bodies above its own `max_body` | `oversize-frame-is-loud` |
| 16 | `no_k06` | Acknowledgement above the own generation accepted | `invalid-statement-is-refused` |
| 17 | `k04_every_time` | K-04 shown for every oversize frame | `oversize-frame-is-loud` |
| 18 | `no_double` | Resend interval never doubles | **survives**; probe `c8_probe_resend_interval_doubles_to_ceiling` kills it |
| 19 | `len_before_version` | Length checked before version (a longer later version is K-01) | **survives**; probe `c8_probe_version_before_length` kills it |
| 20 | `k_rows_keep_entry` | K-01, K-02, K-03, K-06, K-07 roll back instead of erasing the entry | **survives**; probe `c8_probe_k_rows_erase_the_entry` kills it |

The eight mutants the brief names are rows 1 (skip the replay check), 2 (accept an older generation), 4 (deliver an unknown type), 5 (ignore the peer's max), 6 (local profile before the statement), 8 (silent drop on oversize), 9 (no resend) and 10 (forget on reboot): all killed. Rows 1 to 4, 8, 9, 11, 12 and 15 to 17 are each killed by one unit only. Six units are the sole killer of at least one mutant. The other four (`sender-uses-floor`, `mismatched-profiles`, `no-body-above-peer-stated-maximum`, `incompatible-version`) kill only mutants that other units also kill, but each makes checks no other unit makes: the floor in both directions between two nodes, the F3 case itself, a stated `max_frame` below the sender's own, and the K-02 rows.

**Assertions after the first failing one** (question 5, the writer's open point). With the prototype every assertion of every unit runs and passes, so each is reachable and consistent with the design. Each unit tests what its comment says, with two small gaps: `assert_accepted` says "no reply" in its comment but checks only deliveries and statuses (it cannot see a reply released later by `tick`, which is what the design wants), and `c8-incompatible-version-is-explicit-error` does not check that a K-02 statement is not acknowledged, which its comment in the design (§8) promises (probe `c8_probe_refused_statement_acknowledges_nothing`).

**Can a wrong implementation pass all ten?** Yes, for the three survivors above and for everything in C8O-5 (counts, K-08, DATA_RK, the capped hold, the API, the 1-hour ceiling). It cannot pass while ignoring the peer's limits, using its own profile before the statement, delivering a statement or unknown type, accepting replays, older or conflicting statements, forgetting the state at a reboot, or dropping an oversize frame silently.

**Probes.** `conformance/tests/c8_review_probes.rs` (with a verbatim copy of the oracle's fixtures in `c8_review_probes/fixtures.rs`, since the oracle's helpers are private). Five probes: `c8_probe_k_rows_erase_the_entry`, `c8_probe_version_before_length`, `c8_probe_resend_interval_doubles_to_ceiling`, `c8_probe_k_rows_counted`, `c8_probe_refused_statement_acknowledges_nothing`. Not checklist units and not in `make verify`; the controller may adopt them into the oracle at its re-freeze.

## 7. Proposed ruling R7-C8 (question 7)

Items 1 to 8 agree with each other and with the draft, with these exceptions and ambiguities:

- Item 1, "are read accordingly": an amendment, not a reading (C8O-15).
- Item 3 gives the floor as numbers; the draft §7.8.3 gives it by reference to §12 (C8O-7). Pick the numbers.
- Item 4: "an acknowledgement above the own generation is K-06" without saying what happens to the statement's fields (C8O-6).
- Item 5: "answers a statement with `wants_ack` at the next poll": with the draft's "A received statement", this does not say a refused statement is not answered (C8O-4).
- Item 6: "shown once per peer until a frame from it is accepted". During a replacing pairing a peer has two rows (`Node::install` with `CreateAs::Beside`). "Per peer" or "per session"? The prototype keeps the flag per row.
- Item 7: "committed in the receipt or load commit": there may be no load commit (section 4). "the frozen ... record version 0x01 is unchanged" is right; "without migration (U7-S1 (a), (b))" mis-cites (a) (C8O-1).
- Item 8 and design §10: K-rows outside `FailureId` as R-05 and R-06 are (`RuledFailure`); consistent with the earlier ruling that pinned `FailureId` to §13.
- Frozen text: §2 line 28 ("Nothing is negotiated on air") and line 504 are amended for full sessions by the draft's "Changes" list. §7.4 step 1 says nothing about long frames, so K-04 fills a gap and does not override M-01. The cost line ("the largest Meshtastic user body becomes 178 bytes after the exchange, 127 before it") matches R7-11's figures less one byte. Consistent with R7-11 (sender limit unchanged in form), R7-27 (K-04 runs no trial, so table order is unaffected) and R7-37 (a capped session holds its statement).

## What this review did not cover

- The build itself: the prototype is throwaway, unreviewed, without K-08, the K-04 count or the new API, and is not committed. It shows the oracle can be passed by a build that follows the design, not that any build is right.
- Statements under the ratchet: the existing M4b suites drove the prototype through proposals, but nothing read a statement carried in DATA_RK, so DATA_RK statements and K-rows in DATA_RK were reasoned about, not checked.
- M5 (chunks and the Braid) and the interplay of `chunk_payload` with §11 when it lands.
- `make verify`, clippy, `cargo fmt`, the riscv32 build, `cargo deny`, the model and the accept harness's statistics were not run with the prototype. The accept harness and the wallet link were run only as test packages (section 5).
- The traffic-analysis side of statements beyond length and timing (C8O-9).
- A second, independent review: this is one AI session's reading. Nothing here is a security claim.

## Delta review of round 2 (2026-11-26)

**Verdict: ACCEPT WITH CHANGES (9 new findings: 0 High, 1 Medium, 8 Low; C8O-1 to C8O-16 closed, C8O-5 in part as recorded; prototype passes c8 20 of 20, c8_api 5 of 5, f0 47 of 47, m4b 54 of 54 (1 ignored as before); 27 of 30 mutants killed, 1 of the 3 survivors equivalent under the gate).**

This delta is an AI review (one session), of `git diff b268426 origin/pqp/u5-design` at tip `3d9532e`, frozen as `ORACLE_c8` = `ORACLE_f0` = `ORACLE_m4b` = `fca4fd9`. The branch merged `origin/pqp/u5-design` first. The controller's rulings are taken as given: C8O-2 closed by the exchange gate K-09, C8O-6 reversed to self-heal, and C8O-13 handled by the oracle writer adjusting F0 and M4b.

### New findings

| ID | Sev. | Finding | Evidence | Change asked |
|---|---|---|---|---|
| C8O-17 | M | `f0-hot-v2-strict` no longer refuses a codec version above the current one. The old list `[0, 1, 3]` included 3, the version above 2. The new list `[0, 1, 2]` has nothing above 3. `f0/progress.md` says "no assertion is removed or loosened", but a decoder that accepts version 4 now passes | `conformance/tests/f0/codec.rs`, `for version in [0u8, 1, 2]` | Test `[0, 1, 2, 4, 0xFF]`, and correct the progress note |
| C8O-18 | L | Two mutants survive the frozen units. `heal_takes_older_fields`: a K-06 statement whose generation is below the accepted one still moves the peer's fields (this breaks K2). `k09_uncounted`: K-09 is not counted. No unit checks K-09's counting or its entry erasure | Mutant table below | In `c8-k-rows-counted` and `c8-k-rows-erase-the-entry`, add a K-09 case. In `c8-acknowledged-rollback-moves-own-generation`, add a K-06 statement with an older generation after generation 2 is accepted, and check that the limits do not move |
| C8O-19 | L | It is unclear whether a K-06 or K-08 statement carried in DATA_RK reaches the §9 rows. Draft §7.8.1 says a valid statement reaches them, and a K-06 statement is valid. But it is also a K-row, and K-rows "never reach a §9 row". The prototype returns before §9, so a halting DATA_RK that carries a K-06 statement does not halt (its entry is erased; the next halting frame halts) | Draft §7.8.1 last paragraph; the prototype's `receive.rs` K-06 arm | Say which. Fail closed: K-06 and K-08 statements reach the §9 rows like any valid statement |
| C8O-20 | L | The F0 fixture `caps: Default::default()` must decode (design §9). That forces the build to accept an impossible full-session state: own generation 0, never owed, the gate shut forever. So no build may make the 28 bytes strict | `f0/state.rs`, design §9 | Either build the fixture with a fresh state (own generation 1), or rule on the decode strictness of the capability bytes (for example, own generation 0 is S-02 and `acked` above own is S-02) |
| C8O-21 | L | Stale round-1 text in the design note: (a) row O2 still binds the envelope revision into §6.3, which section 3a withdraws; (b) §6 item 7 says "the floor keeps every frame deliverable, so loss costs capacity, not messages"; (c) §7 says "or the floor if none" and "127 bytes before the peer's statement", and gives `send_check`'s order without K-09, against §3a; (d) the R7-C8 cost line says "127 before it"; (e) §13 category 1 says "one tick on each side", but the exchange needs I, then R, then I again (unit `c8-no-user-body-before-the-exchange`); (f) §3a says an old build shows a statement "as 19 bytes of odd text", but an old wallet-link node feeds it to its ferry, which refuses it by `MAX_PIECES` | Design §3a, §6, §7, §11, §13, R7-C8 | Correct each |
| C8O-22 | L | K5 understates its residue. "No text body starts so" is true, but the repository's own binary application starts every ferry piece with 0x01 0x01 (`ferry.rs`: version 0x01, kind 0x01). See "Silent cases and K5" below | `crates/cairn-wallet-link/src/ferry.rs` lines 14 and 50 to 64 | Name binary applications in K5, and state what K5 can do: open both gates, lower limits to no less than the floor, and move the own generation (K-06, shown) |
| C8O-23 | L | Liveness under selective drop: with no keys, a relay keeps a fresh pair gated indefinitely (see "Liveness and attack cost" below). Recovery after the drop stops can take up to the 1-hour resend ceiling | Draft §7.8.5; K3 | A send refused by K-09 makes the owed statement due at the next tick, at most once per base gap, as K-04 and K-05 already do. The phone's K-09 text says "exchange with this contact not complete". It must not say "old build" |
| C8O-24 | L | A rollback of the receiver's store to before the exchange loses messages silently at the sender. The receiver drops every peer user message as K-09 (loudly) until the peer's next statement lands. The peer, whose gate is open, shows them as sent | Draft §7.8.5 gate; K1 | State it beside K1's sender-silent window |
| C8O-25 | L | Process. §13 says it measured "the reviewer's throwaway prototype, updated to the round-2 rules". The round-2 code in that scratchpad copy was written by the design session, in place over the reviewer's round-1 files. So the "passes against the prototype" claims rest on the designer's own adaptation. Separately, the M4b fixture writes the exchange into the stored state, so no suite carries a statement alongside ratchet traffic | Scratchpad timestamps (round-1 mutant run 04:02; `caps.rs` and `receive.rs` modified 05:18) | Say so in §13. Make the slice review's DATA_RK and capped-statement test a merge condition, not a suggestion |

### Check 1: C8O-1 to C8O-16

Each is closed as asked, or as ruled.
- C8O-1: §9, the README text and R7-C8 item 8.
- C8O-2: the gate, with units `c8-no-user-body-before-the-exchange` and `c8-old-build-peer-is-never-delivered`. The residue is K5.
- C8O-3, C8O-4 and C8O-12: their units.
- C8O-5: the doubling, the counts, K-08, the Pending tick and the API are covered. DATA_RK statements and the capped hold are not reached, with the reason recorded (see C8O-25).
- C8O-6: self-heal as ruled, with two units, one using a real twin-image rollback.
- C8O-7 to C8O-11, C8O-15: text corrected.
- C8O-13: F0 and M4b adjusted. Check 4 below has the exception.
- C8O-14: done, except the C8O-19 ambiguity.
- C8O-16: statements leave only at the tick, and the wiring tests stay as the guard.

### Check 2: silent cases and K5

Besides K5, two cases lose messages without telling the sender:
- the sender-silent window of K1, already stated;
- C8O-24.

An old build's own side misreads statements, but that build cannot be changed. On the new-build side nothing else is silent: every other old-build body is K-07 (text), K-09 (leading 0x00), or K-01/K-02 (leading 0x01).

**How likely K5 is.** Text never triggers it. A wallet-link piece triggers it only under all of these conditions:
- the piece is exactly 19 bytes, which in practice means it is the last piece of a message;
- its index is 255 and its count is 256, the `MAX_PIECES` bound (for any other index the stated `max_body` exceeds `max_frame - 54`, which is K-01);
- the message's epoch is not 0, so the generation is non-zero;
- the piece's data bytes satisfy data[0] ≥ 128, data[1] in 155..249, and data[2] odd.

That is roughly 10^-4 of the near-32 KB messages, and none of the others. Ferry acks and done-markers carry statement version 0x02 or 0x03, which is K-02.

**What K5 can do when it happens:**
- it is accepted as a statement;
- the peer limits drop, but to no less than the floor;
- its `ack_generation` (position × 256) is almost always above 1, so K-06 is shown and the own generation moves; at 2^32 - 1 it is K-08;
- both gates open.

It still delivers nothing in practice. Old text never starts 0x00, old ferry bodies start 0x01 and are refused as statements, and new user bodies (`0x00 || …`) fail the old ferry's version check.

### Check 3: liveness and attack cost

Before the gate opens, every DATA frame of a fresh pair is a statement: 40 bytes (73 as DATA_RK), sent at a tick. So a relay on the only path, holding no keys, can drop exactly those frames and keep both gates shut for as long as it stays.

The users see `Capability(K09)` at once on every send, and nothing else. No status says the exchange is still pending.

After the drop stops, the gate opens at the next resend, up to 1 hour later (the doubling ceiling). That is the reason for the ask in C8O-23.

Once a pair is open, the gate state is monotonic in stored state, so only a store rollback closes it again. The gate turns "statements dropped", which in round 1 cost capacity, into "no user traffic". The denial is loud, and a path-holding relay can already drop everything.

### Check 4: F0 and M4b against their old text

Every changed unit and fixture line was read against its old text.

**F0.** One case was removed without a replacement (C8O-17). The other changes are a shifted offset and a length 28 bytes longer, which still equals `hot_bound()`.

**M4b.** Nothing is loosened, and three checks are tighter:
- `rows::open_from` now asserts the type byte is 0x00;
- the largest DATA_RK must fill the frame exactly;
- `body_limit` is one byte lower.

`halting_frame` goes through `limit::data_rk_under`, which wraps the body, so `HaltedBy` stays asserted. No unit is retired. No heap-scan, planted-fault, power-loss or wiring test is in these files; they change at build time (§13 list).

The exchange fixture (`limit::exchange`) bypasses the exchange code by writing the stored state directly. That is acceptable here because the c8 units drive the real exchange, but see C8O-25.

### Check 5: the 170 tests

The per-category helper change is sound, with two corrections (C8O-21 (e)):
- the exchange needs three ticks (I, R, I);
- a hand-played peer should forge its statement with `ack_generation` 1 and `wants_ack` clear, so the node answers nothing and its send positions do not move.

That statement takes one of the peer's entries, so the test must not reuse that entry.

**Read test by test:** the halt, heap-scan, planted-fault (re-planted), power-loss and commit-before-release, and wiring tests; category 3 (limits); category 4 (counts and positions); and every test that plays the peer by hand. Categories 1 and 2 can be reviewed through the helper diffs, plus a check that each hand-sealed full-session body gains exactly one 0x00.

**A v0.3-compatible way the designer missed?** Not one that lowers the count. I's send gate needs a frame from R, and the shared helpers never carry R's frames to I. One option is not mentioned, though. v0.3 line 258 (§12 framing after Done, frames received by §7.4) and line 428 (the link is kept open until R shows "paired") already allow tick-released statements to travel over the open pairing link. An in-person pairing could then finish the exchange before the users part. That is a wiring choice, not a specification change, and it keeps the hello alone in the install outputs (C8O-16).

### Check 6: prototype and mutants

The prototype is a copy of the scratchpad prototype (with the design session's round-2 adaptation, C8O-25), holding the 13 changed oracle and draft files byte-identical to `3d9532e`. On it:
- c8 passes 20 of 20, c8_api 5 of 5, f0 47 and m4b 54;
- the round-1 review probes pass 2 of 5. The 3 failures follow the new rules (the gate replaces the floor; statements leave only at the tick).

I read the designer's gate and heal code before running the mutants. Two mutants survive: `heal_takes_older_fields` and `k09_uncounted` (C8O-18). `local_profile_before_statement` also survives, but it is equivalent under the gate: a send needs `acked > 0`, and the statement that carries the ack is accepted in the same receipt.

| Mutant | Killed by (c8 / c8_api units) |
|---|---|
| Round 1's 20 | 19 killed, including `no_double`, `len_before_version` and `k_rows_keep_entry`, which the frozen units now kill. `local_profile_before_statement` is equivalent |
| `gate_send_open` | `no_user_body_before_the_exchange`, `old_build_peer_is_never_delivered` and 5 more |
| `gate_recv_open` | `old_build_peer_is_never_delivered` |
| `k09_uncounted` | **survives** |
| `gate_on_peer_statement` | `no_user_body_before_the_exchange`, `mismatched_profiles_deliver_or_fail_loudly` |
| `max_body_while_shut` | `c8_api_node_views` |
| `heal_keeps_gen` | `acknowledged_rollback_moves_own_generation`, `store_rollback_is_healed` |
| `heal_gen_equals_ack` | the same two |
| `heal_no_ack` | the same two |
| `heal_not_due` | the same two |
| `heal_takes_older_fields` | **survives** |

**The probes are retired in this commit.** The frozen units are their named replacements, and their 3 failures here are rule changes, not defects:

| Probe | Replaced by |
|---|---|
| `c8_probe_version_before_length` | `c8-version-checked-before-length` |
| `c8_probe_k_rows_erase_the_entry` | `c8-k-rows-erase-the-entry` |
| `c8_probe_resend_interval_doubles_to_ceiling` | `c8-resend-interval-doubles-to-ceiling` |
| `c8_probe_k_rows_counted` | `c8-k-rows-counted` |
| `c8_probe_refused_statement_acknowledges_nothing` | `c8-refused-statement-acknowledges-nothing` |

### What this delta did not cover

- `make verify`, the riscv32 build, clippy and the 170 existing tests were not run against the prototype. §13's counts are the designer's measurement.
- Statements in DATA_RK or while capped.
- The pairing-link exchange of check 5, which was not prototyped.
- A second reviewer: this is one AI session's reading, and nothing here is a security claim.

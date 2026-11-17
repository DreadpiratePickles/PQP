# Second independent review: Cairn wire specification v0.3

Reviewer: independent agent, 2026-11-17. I wrote none of the material under review. This is a paper review: nothing was built, run or modelled. Evidence: the specification (`docs/spec/cairn-wire-v0.3.md`, cited "§N" or "spec:line"), the threat model (`stages/00_design/output/threat_model.md`, "tm:line"), design draft 0.2 ("design:line"), the first review ("review1:line"), the author's notes (`task-2b-report.md`, "notes:line"), `docs/roadmap.md`, the research notes (cited `file:line`), the built chunker `crates/cairn-chunk/src/lib.rs` (read, not run), two web fetches (listed at the end) and a short Python check (results in the arithmetic section). Anything marked "reviewer's recollection, unverified" was not checked against a source.

Severities as in the first review: **BREAK** (a stated security goal fails), **FLAW** (a mechanism does not do what the text says, or a practical blocker), **OVERCLAIM**, **GAP** (unspecified but necessary), **NIT**.

## Verdict: FAIL

Question: may v0.3 be frozen as the basis for the model and the Phase 1 implementation?

No. One BREAK is open (N1: a man in the middle can grind the SAS-mode comparison string offline, so SAS pairing gives about nothing of the claimed 1-in-10^6 protection). The fix is small and local: compute the SAS from flights 1 and 2 only. Eight FLAWs are open as well (N2 to N9). Each needs a fix or an explicit acceptance from the owner before the freeze. The biggest are N4: a jammer or a dropping relay can kill a session for good, so it needs re-pairing in person; and N7/N8: the store as written is not erasure-safe after power loss and is not feasible on the target.

The core of v0.3 holds up well under attack. Optical-mode pairing, the generic combiner, the message frame and tag scheme, the turn-based classical ratchet with the one-byte absorb flag, and the Braid adoption are sound as far as a paper review can tell. I found no outsider-triggerable halt, and no honest race that reaches a halt row. Once N1 is fixed and the FLAWs are fixed or accepted, a re-review limited to the changed sections should be enough.

## Findings

| id | severity | section | finding | fix |
|---|---|---|---|---|
| N1 | **BREAK** | §6.3 SAS; tm:29 | **The SAS is grindable through flight 3.** `sas = f(salt = th, n_I \|\| n_R)`, and `th` covers `flight3_head`, which contains `ct_s_R`, an encapsulation whose randomness the sender of flight 3 chooses. A man in the middle M runs two sessions. Toward R, M presents its own certificate, which passes because no identity is pinned, and commits to `n_A1` in flight 1'. M receives R's flight 2 (with `n_R`). Toward I, M sends its own flight 2'. M then receives I's flight 3, which reveals `n_I`, so I's SAS is now fixed and known to M. Before sending flight 3' to R, M tries fresh encapsulations to R's static key, each changing `th` on R's side, until R's SAS equals I's. The expected cost is about 10^6 X-Wing encapsulations plus incremental SHA-256 over a cached prefix. M can precompute the encapsulations as soon as it has `cert_R`, so the search fits inside the 60-second flight timer. Both screens then show equal digits, both users confirm, and M holds both sessions. The commitment stops grinding of `n_I` but not of `th`. The stated property ("one guess per pairing attempt at probability 10^-6", §6.3; "1 in 1,000,000 per attempt", tm:29) fails. A symbolic model will not find this, because it does not model a 20-bit comparison. | Compute the SAS only over values fixed before the last nonce is revealed: `th12 = SHA-256("cairn/v1/pair/transcript" \|\| LP(flight1) \|\| LP(flight2))`, then `sas = Expand(Extract(salt = th12, IKM = n_I \|\| n_R), "cairn/v1/pair/sas", 4)`. This is the ZRTP / Bluetooth numeric-comparison pattern (commitment before the peer's nonce; SAS over committed data). It suffices because equal `th12` means both sides saw the same ephemeral keys, so M cannot compute RK0, and `conf_I`/`conf_R` (over the full `th`) then fail. Register a separate label if `th12` needs its own domain. |
| N2 | FLAW | §5 Expiry; §6.1 Controller link; §6.3 SAS; P-04 | **The controller link as restricted cannot carry what other sections need.** §6.1 says it carries only the 66-byte start message and confirm/cancel. But (a) P-04 and §5 say the phone checks the peer certificate's expiry "by the phone's clock", and the phone never receives `cert_R`/`cert_I`; (b) in SAS mode the six digits are computed on the node and must reach the phone's screen; (c) a device certificate signed by the phone-held identity over the node's `xwing_ek` needs the ek to go to the phone and the certificate to come back. As written, peer expiry is never checked by anyone, and the node cannot check it either, having no clock. | Define the controller-link messages: certificate provisioning (node ek to phone; certificate back), peer certificate or its `not_after` to the phone with a phone verdict back, SAS digits to the phone, and the user's verdict. Keep "no identity secret crosses it". State that sessions never expire after pairing in v0.3, or define what expiry does to a live session. |
| N3 | FLAW | §6.4 R table, last paragraph | **One side saves and the other does not.** In optical mode R saves the session on a valid `conf_I`, before I has seen `conf_R`. An outsider on the pairing link drops flight 4: R's node holds a live session that I never saved. R's user sees success. I's node rejects R's frames silently (M-03). Nothing ever removes R's session, and its key material persists. "Both UIs must show success" is a user instruction with no node-side state behind it. | R saves the session as `pending`. It promotes it to `paired` on the first authenticated frame from I under the session (key confirmation by use, as in TLS 1.3 and Noise). It discards it on the user's cancel or when a replacement pairing completes. Add the `pending` state and its events to the §6.4 and §9.2 tables. |
| N4 | FLAW | §7.6; tm:14 | **Session death by loss or partition, triggerable by an outsider.** The receiver recognises RESYNC entries `r_next .. r_next+15` only. The sender spends one per boot per live chain and one per 32 unanswered frames. A receiver that hears none of 16 consecutive RESYNCs, for example out of range for about 512 frames from the peer, or through 16 peer reboots, or behind a relay that drops Cairn frames, can never recognise the chain again (§7.6 says so). Both sides then need an in-person meeting. Under independent 40% loss this is rare (0.4^16 = 4.3 × 10^-7), but partitions and selective dropping are not independent loss. The threat model says jamming stops delivery (tm:14); here it permanently destroys sessions, which is a larger effect than stated. The roadmap's Phase 1 gate is "no dead session". | Make the RESYNC entry a function of the sender's position rather than of a counter: `resync_entry(c, j) = Expand(RSK, "cairn/v1/resync/msg" \|\| u32(j))`, sent at most once per block. The receiver holds tags for a wide block window (for example b+2 to b+2+255, which is 1 KB of tags per chain, with keys derived on match from the RSK it already keeps). Alternatively cap the sender: after W blocks with no authenticated frame from the peer, stop advancing and queue messages. In either case, restate the jamming row in the threat model. |
| N5 | FLAW | §6.5 vs §8 commit step 1, state record nonce | **Messaging is said to draw no randomness, but every commit does.** §6.5 says messaging continues after an RNG test failure "because it draws no randomness". §8 draws a fresh wrapping key and a random 12-byte nonce on every commit, and a commit precedes every transmit and every delivery. Either messaging stops on RNG failure, or the store is wrapped with failed-RNG output, and the wrapping key is what the forward-secrecy argument of §8 rests on. | Derive the wrapping key by a one-way ratchet: `wk_(g+1) = Expand(wk_g, "cairn/v1/store/next", 32)`, then destroy `wk_g`. A dump at g cannot recover earlier keys. The nonce can be fixed (each key is used once). No randomness is then needed per commit. Register the label. |
| N6 | FLAW | §9.1; §8; §6.3 | **Unstated erasures that M1 and FS depend on.** (a) `RK_c` is never said to be erased after `S_(c+1)` is derived. A later capture with `RK_c`, plus the recorded `X_c`, `X_(c+1)` and a quantum break of X25519, recomputes `S_(c+1)`, then `CK_d,(c+1)`, then every used entry of epoch c+1. That breaks M1. (b) `PRK_rng` and the 32 node-RNG bytes of §6.5 are not in §6.3's erasure list. With them, a later capture re-derives every pairing ephemeral. In SAS mode (no `os`) that gives RK0 and every key until healing. (c) `B_init` is never said to be erased after `InitAlice`/`InitBob`. | Add explicit erase rules: `RK_c` when `S_(c+1)` is computed (proposer at proposal, receiver at acceptance); `PRK_rng` and the node seed at Done or Failed; `B_init` after Braid initialisation; `os` on the phone after the start message is sent. Add each to M1's statement. |
| N7 | FLAW | §8 commit procedure and boot | **The power-loss rule leaves an old wrapping key alive, and the sector layout is unspecified.** (a) Power loss between step 2 and step 3 leaves keys g and g+1 both present. Boot loads g+1 but nothing says to destroy key g, so state g stays recoverable, including the entry just used in g+1. That breaks FS, and if g is ever loaded it is a rollback. (b) If "destroy" is a sector erase and keys g and g+1 share a sector, step 3 also erases the new key and the store has no loadable generation (S-01: every session is lost). | On boot, after loading generation G, destroy every key slot with generation below G before any frame is sent or accepted. Require new and old key slots to be in different erase sectors (for example a ring of at least 2 sectors, with the new key always written to an already-erased sector). State the per-commit erase count so Phase 3 can size wear. |
| N8 | FLAW | §8 state record; §8 Memory | **A single store record of all sessions rewritten on every frame is not feasible.** §8 defines one state record (two slots) holding "all session state". By this reviewer's estimate per contact (look-ahead 64 × 48 B per live receive chain, up to two live chains plus 64 skipped entries, resync entries, the sending block, a 2400-byte Braid dk and up to about 2.1 KB of reassembly), worst case is about 17 KB per contact, about 1.1 MB for 64 contacts. That would be rewritten to flash before every transmit and every delivery. The estimate is this reviewer's; flash write speed and endurance are not in the notes. | Per-session records, each under its own ratcheted wrapping key (N5), with only the touched session committed per frame, plus a small global record for the key ring. Bound and state the per-session record size. |
| N9 | FLAW | §10.5 allowance; §2 row "Chunk budget"; R7; §12 MeshCore | **The enforced budget is not R7's budget, and R7 fails on MeshCore.** R7 and §2 say an epoch completes within 20 (or 30) chunks. §10.5 instead lets each party send N, so an epoch may use 40 (or 60) chunk frames before the refill, which also refills indefinitely. At MeshCore's P = 155 an epoch is 1 + 8 + 7 + 2 = 18 data chunks. Under R7's definition (20 total at 20% loss) it completes with probability 0.206, and 0.579 within 30 at 40%. §10.5 computes only P = 206. The roadmap names MeshCore as a candidate first mesh (roadmap:63). | Choose one: (a) restate R7 as per-party (and fix §2, §12 airtime and the design's 42 to 64 s figure accordingly), or (b) keep R7 and give MeshCore a separate loss class and budget, or a larger effective P (for example by not counting the 6-byte header twice). Tabulate chunk counts and probabilities per profile in §10.5. |
| N10 | FLAW | §11; §10.3 "C or C*" rows; `cairn-chunk` | **The reassembler is not bound safely enough.** The built `Reassembler` has a 16-entry completed set held in RAM, never expires objects (`discard` only), and fixes k, length and payload length from the first chunk (lib.rs:193-243, 249). §11 states authentication ("always inside authenticated CHUNK frames"). It does not state: one `Reassembler` per session with `max_objects = 2`; that the completed set is persisted in the §8 store; when `discard` is called. §10.3 feeds late chunks of completed objects back in ("C or C* of CT1(e)" re-ACK rows). After a reboot that loses the completed set, a late CT1(e) chunk starts a new partial object that never completes. Two such events fill the contact's two slots, and every later chunk is rejected (C-07): healing stalls permanently, with no fault by anyone. | State in §11: one reassembler per session, `max_objects = 2`; push only after §7.4 step 4 (AEAD) and the §10 kind check; the completed set is part of the persisted session state; on every Braid epoch advance discard pending objects of epochs below e-1, and on Halt, session loss or replacement discard the whole reassembler; replay protection is the frame layer's, and the completed set is only duplicate suppression. |
| N11 | GAP | §10.2, §15.3 | **Incremental ML-KEM is not standard ML-KEM, and the spec does not pin which one.** The Braid defines `hek = SHA3-256(ek_seed \|\| ek_vector)` (fetched; §10.2 matches it). In FIPS 203 the encapsulation key is the vector followed by the seed, and `H(ek)` is over that order (reviewer's recollection, unverified). Encaps1 must use some hash of the key in its key derivation, and Decaps must recompute the same one, so the hash, its byte order and the Decaps behaviour are interoperability-critical. `libcrux-ml-kem` has an `incremental` module, feature-gated and documented as "a non-standard API" (fetched); its key layout was not visible. RustCrypto `ml-kem`/`x-wing` cannot serve the Braid. §15.3 discloses the library question honestly but not the standardness question. | Pin the exact incremental functions (by algorithm text or by reference to a named implementation and version) and require known-answer vectors taken from that implementation in §16. State that Braid ML-KEM is not FIPS 203 ML-KEM byte-for-byte, if that is the case. Decide the library before freeze. |
| N12 | GAP | §9.1 Absorption; §9.2 Turn row | The proposer's own pop of the absorb queue (and erasure of the key) is not stated; only the receiver's row pops. If the proposer pops on acknowledgement rather than at proposal, the next proposal can name the same key. | Proposer pops at proposal time, together with computing `S_(c+1)`, in one commit. |
| N13 | GAP | §10.3 "Other → Drop" | "Other" includes `ABS(e)`, `SLOT` and `DUE`, and "Drop" means discard the frame's content. Read literally, a DATA_RK proposal that absorbs a key, arriving in an ek-sending state, is dropped by the Braid table while §9.2 accepts it. | Define the Braid table over chunk and ACK frames only. Route `ABS(e)` to the Braid only in Ct2Sampled. `SLOT`/`DUE` in other states mean "do nothing". |
| N14 | GAP | §6.4 | `Failed` is absorbing, with no transition to Idle. I's WaitF2 guard does not check `n_R` is zero in optical mode, although P-09 says it aborts. A mid-pairing RNG continuous-test failure (P-10) has no event. The pairing-link length is not bounded before buffering. | Add a reset row (a fresh instance per pairing), the `n_R` check, an `RNG_FAIL` event, and "reject a length not equal to the expected flight size before reading it". |
| N15 | GAP | §6.5 draw order | `x_0` (`rk0_R`) is missing from the draw order. `L_i` per draw is unspecified, so §16 pairing vectors cannot be reproduced. | List every draw with its length. |
| N16 | GAP | §11 Caps | The global cap of 128 equals 2 × 64 only if contacts are at most 64, which is not stated. With more contacts one contact's healing can be starved (C-07). | State the contact limit, or set the global cap to 2 × the contact limit. |
| N17 | GAP | §15.1 Revocation deferred | With no revocation and no expiry for live sessions, the only remedy after a device capture is the peer deleting the session locally. No delete-session operation (with §8 erasure) is defined. | Define user-initiated session deletion with erasure. |
| N18 | GAP | §10.5 DUE | "200 DATA frames": it is unclear whether DATA_RK (DATA-bearing) frames count, and while proposing, a party sends only DATA_RK. | Count every frame that carries a user body. |
| N19 | OVERCLAIM | tm:29, §6.3 | "SAS mode: 1 in 1,000,000 per attempt". False as written (N1). | Restate after the N1 fix. |
| N20 | OVERCLAIM | tm:27 | "A 4-byte tag lets an attacker guess with probability about 2^-32 per frame". The hit probability is (held tags)/2^32. At about 18,000 held tags (64 contacts) it is about 4.3 × 10^-6, about 2^-18. Harmless (AEAD still rejects), but misstated. | State it as held tags / 2^32. |
| N21 | OVERCLAIM | tm:31 | Storage row: "T: roll state back to reuse keys" with mitigation "wrapping key... no restore from backup". An attacker who images the whole flash and writes it back later restores a live key and state. Nothing in v0.3 detects that without a monotonic counter (for example eFuse or secure element; reviewer's recollection, unverified). It is then key and tag reuse on send and replay acceptance on receive. | Move whole-image rollback to residual risks, or add an anti-rollback counter in Phase 3. |
| N22 | OVERCLAIM | tm:16, R4 wording | "After a healing epoch completes without the attacker injecting, later messages are secret again". That is true only for an epoch that began after the capture, and only from the classical step that absorbs its key (H1a's own wording). | Use H1a's wording in the threat model. |
| N23 | OVERCLAIM | §12 Amortised cost | The quoted 8% packets and 20% airtime per epoch (design:127) omit the per-party allowance (up to 2N frames), ACK frames and re-ACKs, overshoot (HDR, EK, CT1 and CT2 are emitted until a round trip answers), and the +33 bytes on every DATA_RK repeated while each proposal is outstanding, one proposal per 32 frames (§9.1). | Recompute, or say these are excluded. |
| N24 | OVERCLAIM | §10 intro | "Cairn changes only what the Braid leaves to the implementer". §10.3 also changes the MAC-failure behaviour (halt instead of a new Braid session), the trigger for transition 13 (ACK(CT2) or ABS instead of any epoch+1 message), and the commit order in transition 5. Each is declared as a Decision, so the intro sentence contradicts the body. | Say "changes the following, each listed". |
| N25 | OVERCLAIM | tm:43 (TM-4) | "Mode is fixed by the suite byte inside the card". Pairing mode (optical or sas) is not in the card; it is bound through `ctx = u8(mode)` and `th`. | Correct the sentence. |
| N26 | NIT | §2, §11 | The maximum object length of 16,384 is unreachable: k ≤ 64 and payload ≤ 249 give 15,936, and C-04 rejects anything longer. | State 15,936, or note it. |
| N27 | NIT | §6.3 SAS | `u32 mod 10^6` bias: 967,296 values occur 4,295 times and the rest 4,294 times. Negligible. | None, or use rejection sampling. |
| N28 | NIT | §10 | The spec claims "transitions 1 to 13", but transition 9 never occurs because ek completion is tracked by state. Harmless. | Say so. |
| N29 | NIT | §9.2 | Rows naming `RX_P(c-1)` at c = 0 are undefined. | Say they do not apply at c = 0. |
| N30 | NIT | §7.6, M1 | `RSK_d,c` is held for the whole epoch, and resync entries derive directly from it, so past RESYNC plaintexts (epoch and block numbers) are recoverable from a later capture. Low value, but it is an unstated M1 exception. | List it with the M1 exceptions. |
| N31 | NIT | §12 MeshCore | "184 minus its 2-byte MAC": the notes attribute the 2-byte MAC to v1 encrypted payloads (`lora_constraints.md:81`, with MAC sizes listed as a gap at `:100`). Whether it applies to `RAW_CUSTOM` is not sourced. | Mark UNSOURCED with the type value. |
| N32 | NIT | tm:15, §7.1 | The type byte, frame length and DATA_RK's +33 bytes in clear reveal protocol phase (ratchet proposal outstanding, healing epoch in progress, resync). This does not break "no identity", but "no value that links two frames" is generous. | Add to the traffic-analyst column. |

### Fail-closed versus denial of service, case by case

| Halt or loss trigger | Outsider (no keys)? | Keyed peer or state-copy holder? | Acceptable? |
|---|---|---|---|
| R-01, R-02, R-03 (invalid proposal) | No: needs an AEAD-valid frame | Yes | Yes. I traced every row of §9.2 with reordering and repetition and found no honest path into a halt row. A keyed peer can stop the conversation anyway. |
| B-02, B-03, B-04 (Braid MAC or hash) | No | Yes (residual 4, tm:54) | Yes, as detection. It costs an in-person meeting. |
| B-05 (epoch wrap) | No | No (u64) | Yes |
| M-07, RESYNC walk to j' near 2^19 | No | Yes: forces about 2^19 Expands, and a receive chain at its limit | Yes (keyed only); worth a note |
| Resync window exhaustion (N4) | **Yes**: by jamming or a dropping relay | n/a | **No**: permanent and outsider-triggered |
| Flight 4 loss leaving R paired (N3) | **Yes** | n/a | **No** |
| Reassembly slots filled by stale objects (N10) | No (honest reboots) | n/a | **No**: permanent, with no attacker at all |
| S-01 (no loadable generation) | No, if N7 is fixed; otherwise possible from sector layout plus power loss | n/a | Only after the N7 fix |

## Closure of the first review's findings

The §15.4 mapping table was checked section by section.

| Finding | Verdict | Evidence |
|---|---|---|
| B1 | CLOSED | §10 fresh ek per epoch; no stock. H1a holds on paper: K_pq of an epoch begun after t is secret and enters `S` through Combine. |
| B2 | NOT CLOSED (deferred) | §15.1. No v0.3 section uses cold contact; the threat model drops the row (tm:19). |
| B3 | NOT CLOSED (deferred) | §15.1 records the PQNoise KK+psk fix. Nothing in v0.3 uses introductions. |
| F1 | PARTLY CLOSED | §8 wrapping-key design is right, but N5 (RNG), N7 (boot destroy, sectors) and N8 (granularity) are open. |
| F2 | CLOSED | §9.1 Repetition; §9.2 Proposing rows. |
| F3 | PARTLY CLOSED | Two-level keys, jump cap and resync fix the CPU DoS and gaps of up to about 64. The dead-session limit moved from a gap of 64 to 16 lost RESYNCs (N4). |
| F4 | CLOSED | Turn parity gives one total order. Absorb heads stay equal on both sides (checked: the proposer names only a confirmed key, which the peer already holds), subject to N12. |
| F5 | PARTLY CLOSED | Rateless emission and a budget exist; the budget is not R7's, and MeshCore misses (N9). |
| F6 | NOT CLOSED (deferred) | §15.1 Cold contact. |
| F7 | PARTLY CLOSED | Two-way confirmation, controller link and wording are all present. The "both check before saving" intent fails at node level (N3); the controller link scope is inconsistent (N2). |
| F8 | PARTLY CLOSED | A per-device revocation hash is present, but expiry is never enforced (N2) and distribution is deferred (N17). |
| F9 | CLOSED | §12 per-carrier P; no piggybacking. |
| F10 | CLOSED | §5 static X-Wing key in the device card and certificate. |
| O1 | CLOSED | §6.3 Wording. |
| O2 | CLOSED | design:13 reworded; §15.3. |
| O3 | CLOSED | §7.1, §7.4 per-message tags, no counter. See the N32 note. |
| O4 | CLOSED | tm:16, tm:51; M1 exceptions. N21 and N30 add exceptions not yet listed. |
| O5 | NOT CLOSED (deferred) | §15.1. |
| O6 | PARTLY CLOSED | The Braid is cited where adopted, but the intro overstates fidelity (N24). |
| O7 | PARTLY CLOSED | §12 states a cost, but understates it (N23). |
| O8 | CLOSED | §4.1 X-Wing unchanged, only for ML-KEM-768 + X25519. §4.2 adds ct and pk for X-Wing outputs. |
| O9 | CLOSED | §12 Size limits. |
| G1 | PARTLY CLOSED | Cadences count frames, but expiry is unenforceable as written (N2). |
| G2 | CLOSED | Braid MACs; halt. |
| G3 | CLOSED | §7.5 Retention. |
| G4 | CLOSED | §8 No restore. Whole-image rollback is not covered (N21). |
| G5 | CLOSED | Per-device sessions; lists deferred. |
| G6 | PARTLY CLOSED | Stock gone; memory unmeasured (about 17 KB per contact estimated, N8). |
| G7 | CLOSED | §12 profiles (one UNSOURCED value). |
| G8 | PARTLY CLOSED | N10, N16. |
| G9 | NOT CLOSED | Commit-then-reveal exists but is grindable through `th` (N1). |
| G10 | CLOSED | §2, §6.2. |
| G11 | NOT CLOSED (deferred) | §15.1 Groups. |
| G12 | PARTLY CLOSED | §6.5 exists; the commit-RNG contradiction (N5); PRK_rng erasure (N6). |
| N1-N5 (first review) | CLOSED | N1 §2 sizes (with a stated SHAKE inference); N2 design wording; N3 §7.2 and §8; N4 §12; N5 §7.2. |

**Deferral check.** I found nothing in §1 to §14 that depends on introductions, cold contact, revocation distribution or device lists. `revocation_hash` and `identity_fp` are carried but never read for a decision. The deferral does leave two holes in what v0.3 does claim. First, peers of a captured device have no way to cut it off (N17); v0.3 does not claim one, and design:23's "the device can be cut off" was rightly dropped from tm:16. Second, the only recovery from a lost or dead session is in person, which makes N3, N4 and N10 heavier than they would be with an on-air recovery path.

## Verdict on each Decision (v0.3) that matters

The spec has 47 marked decisions (48 occurrences of the marker, one of them in the preamble). Decisions judged sound without comment: suite identifier; FrodoKEM-SHAKE (needs a KAT to confirm the size inference); no medium-term key in card; no QR checksum (QR carries its own error correction); four flights and fixed codes; five frame types; 2^24 counter; nonce derived; commit before transmit; commit before deliver; at most 4 trials; oldest-first eviction; I is the first ek sender; object_id encoding; chunker replaces the Braid encoder (Braid §3.6, fetched); no piggybacking; Reticulum aspect; fast-link u16; Meshtastic pacing (secondary source, acceptable as a starting value).

| Decision | Verdict | Reason |
|---|---|---|
| §4.2 zero salt, all inputs in IKM, label twice | Sound | Encoding is injective (LP on every variable field; fixed-width u8 suite, u8 n, u32/u64 ctx). The second label is redundant but harmless. |
| §5 expiry enforced by the phone | **Unsound as specified** | The phone never sees the peer certificate (N2). |
| §6.1 I scans, R displays | Sound | `os` reaches both nodes by their own controller links; no transcript branching. |
| §6.1 controller link carries only start and confirm/cancel | **Unsound** | Contradicts expiry, SAS display and provisioning (N2). |
| §6.2 KEM authentication, no static-static X25519 | Sound | Rosenpass/PQNoise style. In optical mode `os` carries authentication anyway; in SAS mode the SAS does. |
| §6.3 transcript covers everything but conf; per-role labels | Sound for conf and RK0 (reflection fails, UKS prevented by fp binding); **unsound as the SAS salt** (N1) | |
| §6.3 SAS six digits, commit-then-reveal | **Unsound** | N1 |
| §6.4 phone owns the 60 s timer | Sound | The node needs no clock; CANCEL arrives over the controller link. |
| §6.4 both UIs must show success | **Insufficient** | Node state diverges (N3). |
| §6.5 RNG parameters deferred, failure behaviour fixed | Acceptable deferral; the behaviour statement is **wrong** (N5) | |
| §6.5 fixed draw order | Sound in intent; incomplete (N15) | |
| §7.2 whole block derived on entry | Sound for FS. It drives state size (N8): an accepted trade-off that should be stated. | |
| §7.5 two blocks of look-ahead | Sound | Covers a lease skip of at most 31 plus a loss run; the tag table stays bounded. |
| §7.5 one retained epoch | Sound | A stated FS exception. |
| §7.6 resync window 16; resync after boot and 32 unanswered | **Unsound** for partitions and reboots (N4) | |
| §8 two slots, new key, record, destroy | Sound ordering; **incomplete** (N7) | |
| §8 recovery only in person | Acceptable for v0.3, but it magnifies N3, N4 and N10 | |
| §9.1 one-byte absorb flag | Sound by my analysis | Both sides pop the same keys in the same totally ordered steps, and the proposer may name only a confirmed key, which the receiver already holds (it appended at transition 7 or 5). It needs N12, and it is the hardest construction to model (see M/H rows below). |
| §9.1 cadence (32 frames, or a confirmed key waiting) | Sound; cost understated (N23) | |
| §9.2 halt on authentic-invalid proposal | Acceptable | Keyed only; no honest race found. |
| §10.3 halt the whole session on Braid MAC or hash failure | Acceptable | Every chunk is already AEAD-authentic, so a failure means a key holder misbehaved. Declared deviation. |
| §10.3 temporary authenticator, commit only after VfyCt | Sound | Observable behaviour matches the Braid, since the session halts on failure. |
| §10.4 no extra confirmation code | Sound | VfyCt under the K-updated authenticator proves the peer holds K, and ACK(CT2) is authentic evidence of transition 5. |
| §10.5 200 DATA cadence | Sound; ambiguous counting (N18) | |
| §10.5 per-party allowance | **Changes R7's meaning** (N9) | |
| §11 payload `min(P, max(32, len))` | Sound | Small objects go as one short chunk. |
| §11 cap 128 total | Incomplete (N16) | |

## Modelability by query

| Query | Precise enough? | Where a modeller must guess |
|---|---|---|
| P1 | Yes | Whether the attacker sees the controller link (it must not, by §6.1); whether `os` on the phone is in scope. X-Wing can be one abstract KEM here. |
| P2a | Partly | The X-Wing decapsulation key is one 32-byte seed. "Every secret except the X25519 halves" is not realisable from a seed, so the modeller must model X-Wing internally (ML-KEM and X25519 halves as separate names, and the X-Wing combiner over ss_M, ss_X, ct_X, pk_X). The spec should say so. |
| P2b | Partly | As P2a, for the ML-KEM halves and ML-KEM-1024. |
| P2c | Yes | Dropped if FrodoKEM is removed (§15.3). |
| P3 | Optical mode: yes. SAS mode: **no** | ProVerif cannot express a 20-bit human comparison. A modeller will treat the SAS as an authentic channel, which hides N1. The spec should exclude SAS mode from P3 or state that it is modelled as an authentic channel. It must also say whether N3's F4-loss run is in scope; as written, R's Done then has no matching I Done, which is fine for the stated direction but leaves a session the model never sees. |
| M1 | Mostly | "Full state" must be enumerated (§8 record contents, including `RK_c`, `RSK`, `PRK_rng`, `B_init`: N6). Window and skipped exceptions need explicit bounds. Eager versus lazy block derivation matters and is stated. |
| M2 | Mostly | Commit ordering across power loss is not expressible in ProVerif (it needs Tamarin-style state, or exclusion). Tag collisions and the 4-candidate rule will be abstracted away. The spec should say both are out of the symbolic model. |
| H1a | Partly | Needs both ratchets, the Braid state machine and the absorb queue over unbounded epochs: termination risk in ProVerif. A modeller will likely name e_abs explicitly instead of modelling the one-byte "oldest" flag, and then the novel part is not verified. It must also say whether the passive attacker may still drop or delay frames ("injects or modifies no frame" is silent on dropping), and define when an epoch "begins" (transition 1, KeyGen). |
| H1b | As H1a | Both directions derive from the same `S`, so H1a and H1b differ only in which chain is queried. |
| H2 | Yes | Expected false trivially: the attacker holds `RK_c` and every X25519 secret. A good sanity control, but a weak one: it does not exercise the Braid. Consider adding H2b: an epoch that began **before** t completes and is absorbed, which should also be false. |

## Implementability and feasibility

- **No-clock rule.** I found no state machine that needs wall-clock time on the node. The pairing timer is on the phone. Pacing needs a monotonic timer only.
- **Missing or ambiguous rows.** These are N13 (Braid "Other"), N14 (pairing reset, RNG failure, length bound), N29 (c = 0) and N12 (proposer pop). With those fixed, §9.2 has a row for every event that can carry a tag in each state: frames under epochs with no held tags never reach the table.
- **Incremental ML-KEM.** The spec is honest that the library is unchecked (§15.3), but not that the operation is non-standard (N11). `libcrux-ml-kem` has a feature-gated `incremental` API described by its authors as non-standard (fetched). Its `no_std` status and key layout were not visible in what I fetched. This must be settled before Phase 1, with vectors.
- **Memory.** About 17 KB per contact worst case (reviewer's estimate, N8), plus FrodoKEM-1344 at pairing (sk 43,088 B, pk 21,520 B, ct 21,696 B; `pq_primitives.md:32`). Phase 3 owns the measurement, but the store format (N8) must change before freeze, because it is a wire-adjacent layout with §16 vectors.

## Arithmetic recheck

The Python check is in the reviewer's scratchpad (not in the project).

| Item | Spec says | Recomputed | Status |
|---|---|---|---|
| Identity public key | 1986 | 1+1+32+1952 = 1986 | OK |
| Radio card | 1290 | 1+1+1216+32+32+8 = 1290 | OK |
| Device certificate | 6655 | 1290+32+1952+8+64+3309 = 6655 | OK |
| Flight 1 / 2 / 3 / 4 | 30993 / 32224 / 1185 / 33 | 30993 / 32224 / 1185 / 33 | OK |
| QR / controller start | 34 / 66 | 34 / 66 | OK |
| Braid objects | 96 + 1152 + 960 + 160 = 2368 | 2368 (HDR 64+32, CT2 128+32) | OK. Matches the fetched Braid sizes for ML-KEM-768 (EK vector 1152, CT1 960, CT2 128, `protocol_prior_art.md:62`). |
| Meshtastic chunk frame | 233 | 21+6+206 = 233 | OK |
| Data chunks at P = 206 / 194 / 155 / 249 | 13 at 206 only | 13 / 13 / **18** / 11 | 155 and 249 are not in the spec |
| P(complete, 20 total, 20% loss), P = 206 | 0.968 | 0.9679 | OK |
| P(complete, 30 total, 40% loss), P = 206 | 0.979 | 0.9788 | OK |
| Same at P = 155 | not given | **0.2061 / 0.5785** | R7 fails (N9) |
| Per-party at P = 155 (N = 20 each) | not given | 0.9998 | Meets the target only at up to 40 total frames |
| Roadmap 12 chunks | 99.0% within 20, 99.2% within 30 | 0.9900 / 0.9917 | OK (roadmap:43) |
| Counter maximum | 2^24 = 32 × 2^19 | 16,777,216 | OK |
| Maximum object length | 16384 | reachable maximum 15,936 | NIT N26 |
| Tag hit per random frame | 2^-32 (tm:27) | about 18,432 held tags / 2^32 = 4.3 × 10^-6 | N20 |
| Collision among held tags (birthday) | "not guaranteed distinct" | about 0.04 for 18,432 tags | Handled by the 4 candidates |
| 16 consecutive RESYNC losses at 40% | not given | 4.3 × 10^-7 (independent loss only) | N4 is about partitions |
| SAS modulus bias | not given | 2^32 mod 10^6 = 967,296 | NIT N27 |
| SAS grinding cost (N1) | n/a | about 10^6 encapsulations, precomputable | BREAK |

## Claims check

The spec's own status line ("no security property stated here is proven") is honest, and §6.6, §7.7 and §10.6 are phrased as statements for the model. Wrong or overstrong statements: tm:29 SAS (N19), tm:27 tag probability (N20), tm:31 rollback (N21), tm:16 healing wording (N22), §12 cost (N23), §10 fidelity (N24), TM-4 mode (N25), §6.5 "draws no randomness" (N5). Nothing is described as proven.

## What I could not assess

- Whether the ProVerif queries terminate or hold; no model exists yet.
- FIPS 203 text (the byte order of `H(ek)`, implicit rejection). Not fetched; I used reviewer's recollection, marked where used. Also the key layout inside libcrux's incremental API (the macro body was not fetched).
- X-Wing internals beyond the spec's own citation (seed expansion, combiner input order). Not re-fetched.
- ESP32-S3 flash sector size, erase granularity under flash encryption, endurance, and write throughput (N7, N8 depend on them). RAM for about 18,000 tag entries plus FrodoKEM.
- Real multi-hop and bursty loss. All probabilities above assume independent loss and instant acknowledgement.
- Meshtastic PKC overhead placement, MeshCore `RAW_CUSTOM` framing.
- Phone UI and the human SAS comparison itself.

## Web fetches used (2 of 10)

1. Signal ML-KEM Braid specification, <https://signal.org/docs/specifications/mlkembraid/>: `hek = SHA3-256(ek_seed || ek_vector)`, `header = ek_seed || hek`; KDF_AUTH, KDF_OK, MacHdr and MacCt inputs; transition 5 order (Decaps, KDF_OK, Update, VfyCt); transition 13 on any epoch+1 message; Init with epoch 1; on MAC failure "should not proceed ... and should negotiate a new ML-KEM Braid session"; no implicit-rejection statement.
2. libcrux `libcrux-ml-kem/src/mlkem768.rs` (GitHub raw): `incremental` module behind feature `incremental`, documented as "a non-standard API"; functions `pk1`, `pk2`, `encapsulate1`, `encapsulate2`, `decapsulate_incremental_key`; key layout not shown.

## Process note

Per the dispatch, I wrote only this file, ran no git command and dispatched no subagent. The global methodology's session-start steps and the wiki log entry were not performed by this reviewer; they are left to the controller.

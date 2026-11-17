# Second review, scoped re-review: Cairn wire specification v0.3, revision 2

Reviewer: the same independent agent that wrote `design_review_2.md`. Date: 2026-11-17. Scope: my own findings N1 to N32, the first-review findings I had marked partly closed or not closed, and the new material. The new material is the 29 "Decision (v0.3 r2)" choices, with the closest look at §7.6, §8 and §6.4. Unchanged text was not re-reviewed.

Evidence used:

- The revised specification (`docs/spec/cairn-wire-v0.3.md`, cited "§N" or "spec:line") and the revised threat model ("tm").
- The author's revision-2 notes (`task-2b-report.md:107-154`, treated as claims).
- `crates/cairn-chunk/README.md` "Security contract for callers" (lines 62-82).
- `docs/roadmap.md:36,43` (restated R7).
- A read-only `git diff --stat 4e0d0ec a810618`.
- A Python recheck: `check2.py` in the session scratchpad, not in the project.

No web fetch was needed this round (0 of 6 used). Statements marked "reviewer's recollection, unverified" were not checked against a source.

Severities are as before: BREAK, FLAW, OVERCLAIM, GAP, NIT.

## Verdict: PASS, with eight open FLAWs for the owner to fix or accept

Question: may revision 2 be frozen as the basis for the model and the Phase 1 implementation?

No BREAK is open. The SAS BREAK (N1) is fixed with a construction that follows the commit, nonce, open shape of the analysed SAS protocols. It holds against a man in the middle who picks its own inputs after seeing the other side's messages; the check is below. Every other finding of the first round is addressed or partly addressed.

The new material has eight FLAWs. None of them weakens a secrecy or authentication property the model will test. They concern liveness and operation:

- §7.6 resync: R2, R3, R4, R5, R6.
- §8 store: R7.
- §6.4 pairing write order: R1.
- §5 provisioning: R8.

Each fix is local. I recommend fixing all eight before Phase 1 starts. Accepting any of them means accepting either silently lost messages, sessions lost to repeated power loss, or a stall that needs user traffic to clear.

Two gates already in the specification also still stand before any freeze: Bobby's decision on the incremental ML-KEM library (§10.1, §15.3), and the Phase 3 feasibility measurement on which §15.3 makes "freeze of §8" conditional (see R10).

**The ProVerif model can start now** on §4, §6, §7.1 to §7.5, §9 and §10. None of the open FLAWs changes what P1, P2a to P2c, P3, M1, M2, H1a, H1b, H2 or H2b say. The §7.6 fixes change only which block a RESYNC names and which epoch it acknowledges.

## 1. Per-finding verdicts on my first-round findings

| id | verdict | section | evidence |
|---|---|---|---|
| N1 BREAK | **ADDRESSED** | §6.3 SAS, §6.4 | `sas = Expand(Extract(salt = th12, IKM = n_I \|\| n_R), ..., 8) mod 10^6` with `th12` over flights 1 and 2 only. I commits to `n_I` in flight 1 and reveals it in flight 3. Check against an adaptive man in the middle M follows this table. |
| N2 | ADDRESSED | §6.1 (nine messages), §5, §6.4 WaitPeer | PEER_CERT and PEER_VERDICT carry expiry to the phone, SAS_SHOW carries the digits, KEY_REPORT and CERT_INSTALL carry provisioning, and the node still checks signatures. New issue R8 on provisioning order. |
| N3 | PARTLY ADDRESSED | §6.4 Session status | Pending state, promotion on I's first accepted frame, and a Pending session sends nothing: all correct. But R sends flight 4 before saving (R1), and the hello that should promote R is outside R's window (R2). |
| N4 | PARTLY ADDRESSED | §7.6 | The 16-RESYNC death is gone: entries are tied to the block they announce, the window is 256 blocks and the send cap is 240. New liveness holes: R3, R4, R5, R6. |
| N5 | ADDRESSED | §8 key ratchet, §6.5 | Commits draw no randomness, and §6.5 is corrected. A side effect of the fix I proposed is listed as R9. |
| N6 | ADDRESSED | §6.3 erasure list, §9.1, §9.2 rows, §10.1, §7.7 | RK_c is erased in the commit that computes S_(c+1). PRK_rng, the node RNG bytes, B_init, n_I, n_R, th12 and the phone's os are all listed. |
| N7 | PARTLY ADDRESSED | §8 Boot, key ring | Boot commits past H and destroys lower slots, and new slots are never in the superseded slot's sector. But boot tries only H and H-1, so a torn slot or a power loss during the boot commit loses a loadable record (R7). |
| N8 | ADDRESSED as layout; feasibility open | §8 Records, size bound | Global, hot and cold records; about 11.9 KB hot (rechecked below). The per-frame rewrite is stated as unmeasured (§8, §15.3), but §15.3 makes the freeze of §8 depend on a Phase 3 measurement (R10). |
| N9 | ADDRESSED | §10.5 rule, formula, table; §12; §14 | Every table cell recomputed and matched (arithmetic section). Small wording issue R14. |
| N10 | ADDRESSED (author's alternative accepted) | §11 binding items 1-5; §10.3 `Late` | Checked against the crate contract (README:64-76). One reassembler per session, never shared ✓. Push only after AEAD ✓. `discard` on epoch advance, Halt, loss, deletion and replacement ✓. The completed set is called only duplicate suppression, not replay protection ✓. Late chunks of objects the persisted §10 state has already completed are never pushed, so the RAM-only completed set may restart empty without new partial objects appearing. The fix is sound and simpler than mine, because the §10 state is the authoritative record of what is complete. |
| N11 | ADDRESSED | §10.1, §15.2, §15.3 | Pins `libcrux-ml-kem` 0.0.11 feature `incremental`, states that FIPS 203 standardness is not claimed, and lists what Phase 1 must verify. The library decision remains a gate for Bobby. |
| N12 | ADDRESSED | §9.1 Absorption, §9.2 Turn row | The proposer pops in the same commit that computes S_(c+1). |
| N13 | ADDRESSED | §10.3 Scope | The table covers CHUNK and ACK only; ABS reaches the Braid only in Ct2Sampled; SLOT and DUE elsewhere do nothing. |
| N14 | ADDRESSED | §6.4, §6.2 | Fresh instance per START; I checks n_R in optical mode; RNG_FAIL event added; length checked before reading. |
| N15 | ADDRESSED | §6.5 draw table | Every draw is listed, x_0 included. Lengths fixed by the pinned implementations are marked UNSOURCED, which is acceptable and honest. |
| N16 | ADDRESSED | §2 contact limit 64; §11 cap of 128 | |
| N17 | ADDRESSED | §6.1 DELETE_SESSION, §8 Session deletion | Power loss mid-deletion is finished by boot step 3. |
| N18 | ADDRESSED | §10.5 | DUE counts frames carrying a user body. |
| N19 | ADDRESSED | §6.3 ("an argument, not a proof"); tm air and pairing rows | |
| N20 | ADDRESSED | §7.4 | 64 × (2·64 + 2·256 + 64) = 45,056 tags; 45,056 / 2^32 = 1.05 × 10^-5 (rechecked). R16 is a NIT on the worst case. |
| N21 | ADDRESSED | §8 Whole-image rollback; tm residual 7 | |
| N22 | ADDRESSED | tm capture row | Follows H1a. |
| N23 | ADDRESSED | §12 Amortised cost | Every exclusion is listed; recomputation goes to Task 4 and Phase 1. |
| N24 | ADDRESSED | §10 intro, items 1-7 | |
| N25 | ADDRESSED | tm TM-4 | |
| N26 | ADDRESSED | §2 | 15,936 reachable. |
| N27 | ADDRESSED | §6.3 | 8 bytes; bias 10^6/2^64 = 5.4 × 10^-14 (rechecked). |
| N28 | ADDRESSED | §10 item 7 | |
| N29 | ADDRESSED | §9.2 note | |
| N30 | ADDRESSED | §7.7 M1 exceptions; tm residual 8 | |
| N31 | ADDRESSED | §12, §15.2 | |
| N32 | ADDRESSED | tm traffic-analyst row | |

### N1: the comparison code against an adaptive man in the middle

Setup. M controls the fast link and runs two sessions: toward I it plays R (sending flight 2', with `n_A2`), and toward R it plays I (sending flight 1', committing to `n_A1`). Then:

- `sas_I = H(th12_I, n_I, n_A2)`, where `th12_I` covers I's flight 1 (carrying `c_I`) and M's flight 2'.
- `sas_R = H(th12_R, n_A1, n_R)`, where `th12_R` covers M's flight 1' (carrying `c_A`) and R's flight 2.

M may order its moves freely.

- **M learns `n_I` first.** M sends flight 2' to I, receives flight 3, and now knows `sas_I`. Only then does it send flight 1' to R. But R draws `n_R` after flight 1' fixes `c_A` and all of `th12_R` except flight 2. Nothing M sends later (flight 3', flight 4') enters `th12_R`, so `sas_R` is uniform to M. P(match) ≈ 10^-6.
- **M learns `n_R` first.** Now `sas_R` is fixed and known. M must still send flight 2' before I reveals `n_I`, and `n_I` is hidden by the commitment, so `sas_I` is uniform to M. P(match) ≈ 10^-6.
- **M relays I's commitment `c_I` to R.** It can later open it with I's `n_I`. But it chooses `n_A2` and flight 2' before `n_I` is revealed, so neither value can be steered. P(match) ≈ 10^-6.
- **The v0.3 grinding path is closed.** `ct_s_R` and every other flight-3 field is outside `th12`.

When the SAS values match (probability about 10^-6), the argument in §6.3 step 4 holds: equal `th12` means both sides saw the same ephemeral keys, M cannot compute RK0, and `conf_I`/`conf_R` over the full `th` fail.

Which construction it follows. This is the three-move commit, nonce, open shape of SAS-based authenticated key agreement:

- Vaudenay's SAS message authentication and Pasini-Vaudenay's SAS-MCA (reviewer's recollection, unverified).
- ZRTP's hash commitment (`hvi`) before the responder's contribution.
- Bluetooth LE Secure Connections numeric comparison, in which the responder rather than the initiator commits (reviewer's recollection, unverified).

Fidelity. It is faithful in structure: commit before the peer's nonce, SAS over committed and transcript data, nonce revealed last. It differs in one respect. The commitment covers only `n_I` (`SHA-256(label || n_I)`), not I's public keys as in ZRTP or Bluetooth. The binding of I's keys to the SAS comes instead from `th12`, which covers flight 1 including the commitment. In the random-oracle reading this is equivalent, and I found no attack from the difference.

The argument depends on `n_I` and `n_R` being fresh uniform 32-byte values (§6.5 draw table: I draw 4, R draw 6), and on the 60-second phone timer bounding parallel attempts to one per pairing instance (§6.4: one instance at a time).

## 2. First-review findings previously partly closed or not closed

| Finding | Status after revision 2 | Evidence |
|---|---|---|
| F1 | PARTLY CLOSED | Wrapping-key ratchet, boot destroy and record split are in place; boot load rule hole (R7); store does not reseed (R9). |
| F3 | PARTLY CLOSED | The fixed-window death is gone; resync liveness holes R3 to R6. |
| F5 | CLOSED | Rule-based budget and per-profile table, recomputed. |
| F7 | PARTLY CLOSED | Pending, controller link and confirmation are in place; write order R1 and hello R2 remain. |
| F8 | CLOSED for v0.3 scope | Expiry at provisioning and pairing (N2); deletion (N17); distribution deferred with a reason. |
| O6 | CLOSED | §10 lists all seven deviations. |
| O7 | CLOSED | Exclusions are stated; recomputation is assigned. |
| G1 | CLOSED | Expiry is enforceable through PEER_VERDICT; no node clock is used. |
| G6 | PARTLY CLOSED | A bound is stated (hot ≤ 11,932 B, cold ≈ 5.2 KB plus UNSOURCED Encaps1 state); measurement in Phase 3. |
| G8 | CLOSED | N10, N16. |
| G9 | CLOSED | N1. |
| G12 | CLOSED | N5, N6, draw table. |
| B2, B3, F6, O5, G11 | Still deferred | §15.1 and §15.4 give reasons. Nothing in revision 2 depends on them; checked against §5, §6.1 and §8, where DELETE_SESSION stands in for revocation and is stated as such. |

## 3. New findings

| id | severity | section | finding | fix |
|---|---|---|---|---|
| R1 | FLAW | §6.4 R rows WaitF3 (optical) and WaitSas (SAS_OK) | **R sends flight 4 before it saves the Pending session.** Both action cells read "send flight 4; save the session as Pending". If R loses power or crashes between the two, I verifies `conf_R` and saves Paired, while R has no session. I's hello and every later frame are then unrecognisable at R. I eventually caps (§7.6) and retransmits a flagged RESYNC indefinitely. This is the N3 asymmetry again, through a crash instead of a lost flight. §7.3's commit-before-transmit rule covers §7 frames, not pairing flights. | Commit the Pending session (§8 creation) before transmitting flight 4, in both rows; state commit-before-transmit for flight 4 explicitly. |
| R2 | FLAW (low impact) | §7.6 Receiver window; §6.4 hello; rule (d) | **The hello cannot be recognised.** I sends the hello as its first frame, at position (0, 0), so it announces block 0 ("at the start of a block it uses that block without skipping"). R's resync window starts at w = 1 + max(b, last accepted RESYNC block) = 1, since b = 0 and none has been accepted, so `resync_entry(0)` has no tag. R rejects the hello silently (M-03) and stays Pending until I's first user frame. The text's "R is promoted without waiting for user traffic" therefore does not hold. The same applies to any RESYNC announcing block 0 of a new epoch. | Let the hello announce block 1 (skip block 0, as a mid-block RESYNC does), or start the window at w = b while no RESYNC has been accepted in that chain. |
| R3 | FLAW | §7.6 When to send | **No rule reacts to a peer that reports it is behind, so asymmetric links black-hole messages.** Take X hearing Y while Y does not hear X (common on LoRa: unequal power, antennas or hop paths) for more than two blocks. X's later frames fall outside Y's message look-ahead (b, b+1) and are rejected unrecognised, even when they do arrive. X sends a RESYNC only under (a) boot, (b) "no authenticated frame from the peer since the previous block", which is never true because X hears Y, (c) X's own receive progress of 64 blocks (2,048 of Y's frames), or (e) its cap at 240 blocks (7,680 of X's frames). Meanwhile Y, hearing nothing from X, sends rule-(b) RESYNCs whose stale `ack_block` tells X exactly this, and X ignores them. Messages that arrive in that window are lost for good, because the later jump treats only blocks b and b+1 as skipped. | Add a rule (g): on accepting a RESYNC from the peer whose `ack_epoch` is X's sending epoch and whose `ack_block` A satisfies j ≥ A + 2, where j is X's current block, send a RESYNC at the next block start (at most once per block). |
| R4 | FLAW | §7.1 `ack_epoch`; §7.6 Send cap; §9.2 Proposing | **The acknowledgement names the wrong epoch while a proposal is pending, which can deadlock a capped sender.** `ack_epoch` is "the newest receive chain the sender holds for the peer's direction". A proposer Y in Proposing (cs = c) has already computed the receive chain for c+1 (§9.1 Repetition), so every RESYNC Y sends, under rules (b), (c) or (f), acknowledges c+1. Peer X, still sending under c because Y's DATA_RK was lost, never raises A: its rule requires `ack_epoch` = X's sending epoch. X caps after 240 blocks. Y's replies to X's flagged RESYNC still name c+1. Y repeats its proposal only inside DATA frames, so if Y's user is silent, X stays capped until Y's user sends a message. | Make `ack_epoch`/`ack_block` refer to the newest epoch in which a frame from the peer has been accepted. In reply-rule (f), acknowledge the epoch named in the flagged RESYNC's `epoch` field. |
| R5 | FLAW | §7.6 Send cap; rules (c), (e), (f) | **Which RESYNC a capped sender retransmits, and whether later ones are flagged, is ambiguous, and the obvious reading stalls.** The text says a capped sender retransmits the rule-(e) frame byte-identically. But while capped it may also send fresh RESYNCs under (c) or (f), and their flag is specified only for (f) replies. Once the peer accepts such a later RESYNC, its kept entry and window floor move past the (e) frame, so the (e) retransmissions find no tag ("any older RESYNC finds no tag"). If the later frame was unflagged, or its single reply was lost, nothing more triggers a reply. X then stays capped until the peer happens to start a block under rule (b), which needs peer user traffic. Claim (3) of §7.6 fails in this reachable case. | A capped sender always retransmits its most recent RESYNC, and every RESYNC sent while capped carries flag 0x01. |
| R6 | FLAW | §7.6 reply rule (f), claim (4); tm air row | **"Bounded airtime" is not bounded.** The kept last-RESYNC entry is replaced only by a newer RESYNC from the peer. If the peer was once capped and then went quiet, its flagged frame stays the kept entry indefinitely. Anyone who recorded that frame can then replay it at will, and each replay makes the victim node transmit a reply. On a flooding mesh every relay re-floods the reply, which drains the victim's duty cycle (360 s/h on EU_868, `lora_constraints.md:111`) and the mesh's airtime. An outsider triggers this with no keys. The spec also does not say whether a no-op reopen of the kept entry commits the store; if it does, each replay is also a flash write. | Reply to a retransmission of the kept entry at most once per new authenticated frame or block progress since the last reply, or at most once per N own frames. Drop the kept entry (or clear its flag) as soon as the peer is seen sending user frames again, since a capped peer sends none. State that a no-op reopen does not commit. |
| R7 | FLAW | §8 Boot step 1 | **The boot load rule tries only H and H-1, so a recoverable record can be declared lost.** (a) Double power loss. A commit g→g+1 stops after step 1. Boot loads g and starts the boot commit to g+2, which stops after its step 1. Next boot: H = g+2, and neither record g+2 nor record g+1 opens, so the session is lost (S-01). Yet record g and key slot g are both intact, because lower slots are destroyed only after the boot commit completes. Brown-out boot loops on battery nodes make this realistic. (b) Torn slot write. Erased NOR flash reads 0xFF and a torn program leaves bits set (reviewer's recollection, unverified). A slot torn in its `generation` field can read as a huge H. One torn in `record_id` can even attach a bogus high generation to another session's record, which that session then fails to load. | Add a validity field to the wrap key slot (a commit byte programmed last, or a check value over `record_id \|\| generation \|\| wrap_key`). At boot, load the highest generation whose record opens under its own valid slot, searching all valid slots of r rather than only H and H-1. |
| R8 | FLAW | §5 Provisioning; §6.1 KEY_REPORT | **Nothing binds KEY_REPORT to the node that holds the seed.** The phone signs whatever `xwing_ek` arrives over the controller link. The node checks that CERT_INSTALL's `xwing_ek` equals its own, so a substituted key would be rejected on install. However, the phone has issued a valid certificate for the substituted key either way, under the user's identity. Since the controller link is assumed authentic (§6.1, §6.6), this matters only if the bond is not, which is why it is a FLAW only by the letter (the mechanism relies on a link assumption that §6.1 states but nobody checks). Impact is low in v0.3, because certificates authenticate nothing on air yet. | State that the controller link's authenticity is a precondition of provisioning, or have the node prove possession (for example by decapsulating a phone-chosen X-Wing ciphertext) before the phone signs. |
| R9 | GAP | §8 Key ratchet | **The store key ratchet never reseeds.** Take an attacker who copies state once at t, the H1 adversary. They hold `wk_t` and can derive every later wrapping key and cold key, until the record is re-created. Records are encrypted under keys that are destroyed, but if record ciphertexts persist physically (§8 does not say where record slots live, or that superseded record slots are erased), a second capture at t2 decrypts every intermediate record. That recovers the look-ahead and skipped entries of messages sent after healing, which M1 at t2 and H1 from t would each protect. This follows from my own N5 proposal; it is a GAP because it needs two captures plus record remnants. | When the RNG test passes, mix fresh randomness into the ratchet at each Braid epoch completion or every N commits (`wk_(g+1) = Expand(wk_g \|\| fresh, ...)`), falling back to the pure ratchet only on RNG failure. Also state that record slots live in raw flash and that a superseded record slot is erased before reuse. |
| R10 | GAP | §15.3 "before freeze of §8"; §8 size bound | The freeze is now, but §15.3 makes the freeze of §8 depend on a Phase 3 measurement. §8 is not an on-air format, so the inconsistency is in scope, not in substance. | Freeze §1 to §7 and §9 to §16 now; mark §8's record layout "provisional until Phase 3" in the freeze record. |
| R11 | GAP | §7.6 claims (1)-(3); §15.3 | §15.3 says "the model ... must check (1) to (3)". Claims (2) and (3) are liveness properties. ProVerif proves reachability, correspondence and equivalence properties, not liveness (reviewer's recollection, unverified). | Assign (2) and (3) to the Phase 1 partition, dropping-relay and reboot simulation only; keep (1), a safety bound, as a Phase 1 assertion. |
| R12 | GAP | §6.4 Pending; §2 contact limit | Pending sessions from failed pairings never leave without a user action, yet they count toward the 64-session limit. | Let the phone send DELETE_SESSION for a Pending session after a timeout it owns, with user notice. |
| R13 | GAP | §8 session creation | The order of writing a new hot record and listing it in the global record is not stated. If the global record is first, a power loss leaves a listed record with no key slot, and the new session is lost (S-01). | Create the hot record first, then commit the global record; boot step 3 then cleans orphans. |
| R14 | OVERCLAIM | §7.6 claim (1) | "Every frame it emits lies inside the receiver's window" is true only of RESYNC frames. Message frames are recognised only in blocks b and b+1 until a RESYNC lands (see R3). | Say "every RESYNC frame". |
| R15 | OVERCLAIM (wording) | §10.5 Enforcement | "Meeting both allowances implies meeting R7 at the 0.95 level." It implies 0.95 completion within n_A + n_B frames (23, 34, 30, 44, 20, 30), not within the R7 budget n. The next clause says so, but the first sentence contradicts it. | "...implies completion with probability at least 0.95 within n_A + n_B frames, which exceeds the R7 budget by ...". |
| R16 | NIT | §3 | `cairn/v1/pair/transcript` is a prefix of `cairn/v1/pair/transcript12`. The two inputs are unambiguous, because the next byte of `th`'s input is 0x00 (the high byte of `u32(30993)`), while `th12`'s is "1". But the registry no longer has prefix-free labels. | Rename to `cairn/v1/pair/sas-transcript` or similar. |
| R17 | NIT | §7.4 tag example | The example counts two live receive chains; a proposer holds three (§9.2). Worst case 64 × (3 × (64 + 256) + 64) = 65,536 tags, about 1.5 × 10^-5. | Note the worst case. |

### The three areas the author flagged

**§7.6 resync.** Each question:

- *Can loss alone kill a session?* No, by the window and cap argument: A ≤ peer b, and a RESYNC is never sent beyond A + 255.
- *Replay as rollback?* None. A, the window floor and b only increase, the kept entry changes nothing except replies, and older RESYNCs have no tag.
- *Replay as amplification?* One reply per replay, unbounded in count and lasting indefinitely (R6).
- *Can an outsider kill a session?* No. An outsider can stall it by jamming, which is recoverable, and drain airtime through R6.
- *Can a single keyed peer kill it?* Yes, but only as before: by walking b toward 2^19, 255 blocks per RESYNC, which stays a keyed-only action.
- *Liveness?* Not as written: R2 (hello), R3 (asymmetric links), R4 (epoch named in acks), R5 (which frame is retransmitted). All four are small rule changes.

**§8 store.**

- *Forward secrecy:* holds as written. Past keys cannot be derived (one-way ratchet), the cold key lives only inside hot records whose keys are destroyed, and boot destroys every lower slot.
- *Power loss losing both old and new state:* yes, through the H/H-1 rule (R7).
- *Resurrecting an erased key:* no path found. Boot step 2 destroys all lower slots, including duplicates left by destroy method (b), provided boot scans every slot.
- *Honesty about cost:* the per-frame rewrite of about 12 KB is honestly stated as unmeasured.

**§6.4 SAS-mode order.**

- *Both tables complete:* I checked every state of I and R against every event (START, F1 to F4, BAD, CANCEL, PEER_OK/NO, SAS_OK/NO, RNG_FAIL), and every pair has a row.
- *One side saved, the other never will:* the only reachable case is R Pending with I Failed (flight 4 lost, or I's user rejects after R's user confirms). A Pending R sends nothing, so it is harmless apart from storage (R12).
- *The converse (I Paired, R nothing):* reachable only through R1's write order.

## 4. Attack on the other Decision (v0.3 r2) choices

| Decision | Verdict |
|---|---|
| Contact limit 64 (Pending included) | Sound; see R12. |
| Phone judges peer expiry; node checks signatures | Sound. A wrong phone verdict admits at most an expired, not a forged, certificate (§6.1). |
| Sessions never expire after pairing | Acceptable for v0.3 and stated (§5). |
| Exactly nine controller messages | Sound. Body lengths are fixed, and unknown types or lengths fail (P-11). See R8 on provisioning. |
| Length checked before reading a flight | Sound. |
| SAS over th12, 8 output bytes | Sound (N1 check). |
| Fresh pairing instance per START | Sound; at most one instance at a time. |
| Pending on R, Paired on I | Sound in design; write order R1. |
| Draw table with skipped indices | Sound; UNSOURCED lengths deferred to the pinned implementations. |
| Stored versus derived look-ahead | Sound: block b+1 never has a used entry, because b advances on the first accepted frame of b+1. |
| RESYNC ack fields and capped flag | Needed, but see R4 and R5. |
| Position-based resync entries | Sound; each `resync_entry(j)` is used for one plaintext, and byte-identical retransmission is not reuse. |
| Send cap 240 with headroom to 255 | Sound bound (A ≤ peer b). |
| Receiver window 256 | Sound: 1 KB of tags per chain; at most 255 Expands per jump. |
| Reply rule | Needs R5 and R6. |
| Record split (global, hot, cold) | Sound; R13. |
| One-way key ratchet, fixed nonce | Sound for forward secrecy; R9 for repeated capture. |
| Slot choice never overwrites the loaded record | Sound. |
| Cold record written between key and hot record | Sound: the old cold record is named only by the old hot record. |
| Boot commit past partial generations | Sound in intent; load rule R7. |
| Proposer pops at proposal | Sound. |
| Braid table scope | Sound. |
| `libcrux` 0.0.11 pin | Honest; still a gate for Bobby. |
| Per-party allowances from the product rule | Sound. Independence of the two directions is assumed and stated; wording R15. |
| Reassembler binding and `Late` routing | Sound against the crate contract. |
| Global cap of 2 × the contact limit | Sound. |

## 5. Modelability, updated

| Query | Modellable without guessing now? | Has revision 2 changed what it must say? |
|---|---|---|
| P1 | Yes | Adds that the attacker never controls the controller link or phones (§6.6), which removes my earlier guess. |
| P2a | Yes | Requires X-Wing modelled internally with separately revealable halves (§6.6 note). |
| P2b | Yes | As P2a. |
| P2c | Yes | No change. |
| P3 | Optical mode: yes. SAS mode: yes, under the stated abstraction | Now ends at "R saved Pending" and "promotion implies I Done", and puts the flight-4-loss run in scope. A modeller must include at least I's first frame under the session to express promotion: model the hello abstractly as "first accepted frame from I" so that R2 does not leak into the model. SAS is modelled as an authentic channel carrying (th12, n_I, n_R), as stated, so the model cannot show grinding resistance; §6.3 says so. |
| M1 | Yes | "Full state" is now enumerated, with the erasures the model must include (§7.7). Two captures (R9) are outside M1 and H1. |
| M2 | Yes | Commit ordering and tag collisions are declared out of the symbolic model. The kept-RESYNC reopen delivers no body, so M2 is unaffected. |
| H1a | Yes, with a stated fallback | "Begins" (transition 1) and dropping are defined. The model is told to represent the one-byte flag and queue, and that naming e_abs instead is a declared weakening. Termination remains a practical risk, not a specification gap. |
| H1b | Yes | Same as H1a, for the other direction. |
| H2 | Yes | No change; expected false. |
| H2b | Yes (new) | Control for an epoch begun before the capture; expected false. This is the control that exercises the Braid. |
| §7.6 claims (1)-(3) | Not ProVerif queries | R11: liveness belongs in the Phase 1 simulation. |

## 6. Arithmetic recheck

Script: `check2.py` in the session scratchpad.

| Item | Spec | Recomputed | Status |
|---|---|---|---|
| Data chunks HDR, EK, CT1, CT2 at P = 206 / 194 / 155 / 249 | 1,6,5,1 / 1,6,5,1 / 1,8,7,2 / 1,5,4,1 | same | OK |
| R7 budget n, 20% loss: Meshtastic, MeshCore, Reticulum | 20 (0.9679; n-1 0.9324), 27 (0.9696; 0.9408), 17 (0.9623; 0.9183) | identical | OK |
| R7 budget n, 40% loss | 28 (0.9501; 0.9257), 38 (0.9591; 0.9414), 25 (0.9656; 0.9465) | identical | OK |
| Allowances, 20% | 12+11 (0.9692), 15+15 (0.9642), 10+10 (0.9610) | identical (smallest sum, balanced tie-break) | OK |
| Allowances, 40% | 17+17 (0.9550), 22+22 (0.9575), 15+15 (0.9571) | identical | OK |
| Roadmap R7 note: MeshCore about 21% under the old fixed 20 | about 21% | 0.2061 | OK |
| RESYNC plaintext and frame | 17; 38 | 4+4+4+4+1 = 17; 21+17 = 38 | OK |
| State record header; wrap key slot | 27; 42 | 1+2+8+16 = 27; 2+8+32 = 42 | OK |
| Hot record bound | 11,932 | 2×1,700 + 3×1,616 + 3,584 + 100 = 11,932; a sending chain computes to 1,638 + counters ≤ 1,700; a receive chain to 1,600 + 16 | OK |
| Cold record | about 5.2 KB | 2,400 + 2,368 + 64 + about 80 + 300 = 5,212 | OK |
| Tag example | 45,056; 1.05 × 10^-5 | 45,056; 1.049 × 10^-5 (about 1 in 95,325) | OK (R17 worst case 65,536) |
| Birthday collisions among 45,056 held tags | not stated | about 0.24 expected pairs; the 4-candidate rule absorbs them | info |
| Send cap | 240 blocks = 7,680 frames | 7,680 | OK |
| SAS bias | about 5.4 × 10^-14 | 5.42 × 10^-14 | OK |
| Flight sizes, unchanged | 30,993 / 32,224 / 1,185 / 33 | unchanged since round 1 | OK |

## 7. What I could not assess

- Whether ProVerif terminates on H1a and H1b with the queue-and-flag model.
- NOR flash torn-write behaviour, erase granularity under ESP32-S3 flash encryption, and whether zero-programming a slot is possible (R7 and R9 rest partly on my recollection of NOR semantics).
- Flash write time and endurance for a 12 KB hot record per frame; RAM for 45,000 to 65,000 tags plus decrypted hot state for 64 contacts.
- Real asymmetric-link and partition behaviour on Meshtastic or MeshCore (R3, R4 and R5 are design-level arguments, not simulations).
- Whether `libcrux-ml-kem` 0.0.11's incremental API matches the Braid header layout and builds `no_std`; the specification leaves this to Phase 1 and Bobby.
- The formal security of the SAS construction beyond the case analysis in §1; there is no proof, as the specification says.

## Process note

I wrote only this file, ran only read-only git commands (`diff --stat`, `diff`, `log`), dispatched no subagent and made no web fetch. The wiki log entry for this session is left to the controller.

## Check of revision 3

Scope: `git diff a810618 980b598` of the specification and the threat model, plus the author's notes ("Revision 3", `task-2b-report.md:156-183`). This check covers only findings R1 to R17 and any damage the fixes themselves introduced. No web fetch was made, and no file other than this one was written.

### Per-finding verdicts

| id | verdict | section | evidence |
|---|---|---|---|
| R1 | ADDRESSED | §6.4 R rows WaitF3 (optical), WaitSas (SAS_OK); §13 P-15 | "save the session as Pending and commit it ... then send flight 4". A failed commit sends no flight 4 and the pairing fails. |
| R2 | ADDRESSED (author's fix) | §7.6 Sending a RESYNC; §6.4 hello; §7.5 lease | A RESYNC never names block 0, and a sender at (0, 0) moves to block 1 first. Checked against the rest of the text below. |
| R3 | ADDRESSED | §7.6 rule (g) | Rule (g) is as proposed, at most once per block. A reopened kept entry "changes nothing except through rule (f)", so a replay cannot trigger (g). |
| R4 | ADDRESSED | §7.1 `ack_epoch`; §7.6 Acknowledgement fields | `ack_epoch` now names the newest epoch in which a frame from the peer was accepted, and a reply names the epoch of the flagged RESYNC it answers. A proposer no longer reports c+1 early. |
| R5 | ADDRESSED | §7.6 Send cap | "Every RESYNC sent while capped carries flags = 0x01 ... the frame retransmitted is always the most recent one." |
| R6 | ADDRESSED for amplification (author's fix); see S2 | §7.6 reply rule; §7.4 step 7; tm air row | Replies to a replayed kept frame are limited by the timer. The kept entry is dropped when the peer next sends DATA, DATA_RK, CHUNK or ACK. A no-op reopen commits nothing. |
| R7 | ADDRESSED | §8 slot `check` (50 bytes); Boot steps 1-2; S-03 | Boot loads the highest generation G whose record opens under its own valid slot, searching every slot. Lower and invalid slots are destroyed only after the boot commit. The double power-loss case is closed. |
| R8 | ADDRESSED (author's fix); NIT S4 | §5 Provisioning; tm controller row | The precondition is stated in §5 and in the threat model's controller-link row, which is where a reader looks for this boundary. The cost is stated as "a substituted key ... gets a valid certificate under the user's identity". |
| R9 | ADDRESSED | §8 key ratchet (reseeding commit); §6.5; §8 Records | Fresh randomness is mixed in (Extract with `wk_g` as salt) at each completed Braid epoch for hot records, and at every global commit. The plain ratchet is used when the RNG test fails. Record slots are in raw flash and erased before reuse. |
| R10 | ADDRESSED | §8 Status PROVISIONAL; §15.3 | Three redesign triggers are given: commit time exceeds the frame interval, flash lifetime is below target, or a flash dump recovers a destroyed key or plaintext. The on-air formats are declared independent of the store layout. |
| R11 | ADDRESSED | §7.6 claims; §15.3 | Claim (1) becomes a Phase 1 assertion; claims (2) and (3) go to the Phase 1 simulation only. |
| R12 | NOT ADDRESSED as designed; new FLAW S1 | §6.4 Session status | The 10-minute deletion reintroduces the state R1 removed. |
| R13 | ADDRESSED | §8 Session creation | Hot record first, then the global record; an orphan is destroyed by boot step 3. |
| R14 | ADDRESSED | §7.6 claim (1) | "every RESYNC frame ... message frames are recognised only in blocks b and b+1". |
| R15 | ADDRESSED | §10.5 Enforcement | The excess is stated as 3/6, 3/6 and 3/5, which matches my recomputation: 23-20, 34-28, 30-27, 44-38, 20-17, 30-25. |
| R16 | ADDRESSED | §3 | Renamed to `cairn/v1/pair/th12`. The remaining prefix pair, `sas` and `sas-commit`, is used in different functions (an HKDF info and a SHA-256 domain), so their inputs never meet. Acceptable. |
| R17 | ADDRESSED | §7.4 | 65,536 tags give 65,536 / 2^32 = 1.53 × 10^-5. |

### The author's own fixes

**R2: "no RESYNC ever names block 0".** This agrees with the rest of the text.

- *Agreement with the rules.* The receiver's window for a new chain starts at w = 1 + max(b = 0, none) = 1. A RESYNC naming block 1 is inside it. Since j' = 1 is not greater than b + 1, R's position is not moved. The window floor rises to 2, and I's next message frame (1, 0) lies in R's look-ahead (blocks 0 and 1).
- *State tables.* The I table's WaitF4 row sends "the hello RESYNC (§7.6)", and §7.6 now says the hello names block 1. The R table has no RESYNC row. The two tables do not conflict.
- *Reboot.* Rule (a) on a chain that was never entered resumes at `send_lease`, so it is also moved to block 1.
- *First block of an epoch.* It remains recoverable. If the sender sent frames in block 0 before a RESYNC, those frames lie in the receiver's look-ahead (b = 0). If the first act is a RESYNC, block 0 is skipped whole. That costs 32 entries and loses no message.

**R6: replies limited by a timer (60 s, doubling to 1 hour).**

- *Clock.* Only a monotonic local interval is needed, and the timer decides only how often to reply, never what is accepted. That is consistent with §5 ("a node never makes a security decision from its own clock").
- *Reboot.* The limiter state is not stored, because a reopen commits nothing. It therefore restarts at 60 s on boot. That is harmless, since an outsider cannot reboot the node, but the text should say so (NIT S3).
- *Can an attacker stall recovery for an hour?* Only partly. The real capped peer X retransmits the very same bytes as a replayer, so its own copies feed the same doubling. The attacker merely gets to the one-hour interval sooner; X's own retransmissions at carrier pacing reach it after about 31 minutes anyway (1,860 s).
- *What the attacker cannot do.* It cannot pre-load the stall. A new capped episode starts with a fresh RESYNC from X, which is not a reopen. Y accepts and answers it without the limit, and it resets the timer.
- *The real cost.* If replies are lost for more than about 30 minutes, recovery proceeds at one attempt per hour, with or without an attacker. This is a latency trade-off, not lost liveness, and the constants are not part of the wire format, so it is GAP S2.

**R8: precondition instead of proof of possession.** The author's reason holds: `os` and PAIR_START already depend on the same link, so a proof of possession would not remove the assumption.

- *Can a reader find it?* Yes. It is in §5 and in the threat model's controller-link row, in both the mitigation and residual columns.
- *What a broken precondition costs.* The text understates it slightly. A device holding a substituted key can present the victim's identity, through its certificate, in later in-person pairings with third parties, until revocation exists (Phase 2). A broken link during pairing also exposes `os`. NIT S4.

**R12: the 10-minute Pending timeout.**

- *Clock.* It runs on the phone's clock, which is consistent with §5.
- *Delay.* One delayed frame can destroy a legitimate pairing. See S1.

**Controller rulings.**

- *§8 provisional.* Correctly written: normative for Phase 1's host implementation, three named redesign triggers, and the on-air sections frozen independently. One trigger depends on "the product target Bobby sets", which does not exist yet. That is acceptable, but it must be set before Phase 3 can apply the trigger.
- *Library gate.* Written into §10.1 and §15.3: no Braid code until a spike shows a maintained, permissively licensed `no_std` implementation of the incremental construction passing known-answer vectors, and otherwise §10 returns to design. The one gap is where the vectors come from: §10.1 lists "known-answer vectors from the crate itself", which only checks the crate against itself (GAP S5).

### New findings

| id | severity | section | finding | fix |
|---|---|---|---|---|
| S1 | FLAW | §6.4 Session status (R12 decision) | **The automatic 10-minute deletion destroys a legitimate pairing when one frame is delayed, and recreates the "I Paired, R has nothing" state that R1 removed.** R is promoted only by I's first accepted frame, normally the hello. The hello travels over the pairing link (which the threat model treats as attacker-controlled) or over the carrier. If it is dropped or delayed for 10 minutes, R's phone deletes the session while I stays Paired. Ordinary causes are enough: the users separate after pairing in person with no carrier path between them, or I's node is switched off. I then sends into the void, caps after 240 blocks, and retransmits a flagged RESYNC indefinitely. Before revision 3 the same delay merely postponed promotion. | Do not delete automatically. On timeout the phone asks the user, warns that the other device may hold the session, and advises deleting it there too. Also keep the pairing link open until R's node reports RESULT paired, so the common case promotes before the ceremony ends. |
| S2 | GAP | §7.6 reply rule | A genuine capped peer's retransmissions and an attacker's replays share one limiter. After about 31 minutes of lost replies, recovery runs at one reply per hour. The cost is not stated, and claim (3) gives no latency. | State the latency bound and have the Phase 1 asymmetric-link simulation measure it. Optionally, let a capped sender send a fresh flagged RESYNC (within its A+255 headroom) each time its retransmissions have gone unanswered for an interval; a fresh frame resets the peer's limiter and cannot be forged. |
| S3 | NIT | §7.6 reply rule | The text does not say that the limiter state lives in RAM and restarts at 60 s on boot. | Say so. |
| S4 | NIT | §5; tm controller row | The cost of a broken precondition omits that the substituted key's device can present the user's identity in later pairings until revocation exists. | Add one clause to the residual. |
| S5 | GAP | §10.1 Library gate | The spike's known-answer vectors include the crate's own, which only checks the crate against itself. | Name an independent source for the standard part (the standard ML-KEM-768 vectors, where ct1 followed by ct2 decapsulates under standard ML-KEM-768), and cross-check the incremental API against a second implementation of the Braid if one exists. |
| S6 | NIT | §6.4 P-15; §8 Session creation | If R's commit fails after the hot record is written but before the global record is, the orphan stays until the next boot. That is harmless. | Destroy it at failure as well as at boot. |

### Arithmetic in the diff

All values match my recomputation:

- Slot size: 2 + 8 + 32 + 8 = 50 bytes.
- Reply times: 0, 60, 180, 420, 900 and 1,860 s are six replies in the first hour; the next comes at 3,780 s.
- Allowance excess over n: 3, 6, 3, 6, 3 and 5 frames.
- Worst-case tags: 64 × (3 × 320 + 64) = 65,536, giving 1.53 × 10^-5 per random frame.

### Queries

None of P1, P2a, P2b, P2c, P3, M1, M2, H1a, H1b, H2 or H2b changed meaning. The SAS label rename (P3) changes a string only. The hello naming block 1 and the commit before flight 4 change behaviour beneath the P3 statement, which the modeller should keep abstract as "first accepted frame from I". Reseeding (§8) is outside M1 and H1. The `ack_epoch` and rate-limit changes are outside every query.

### Freeze

No BREAK is open. One FLAW is open: S1. It is a one-line change to §6.4 (remove the automatic deletion) and does not touch any on-air format or query.

FREEZE: NO

# Review packet for an outside cryptographer

Written 2026-11-24. Design only, no code walkthrough. Cairn is research code, written largely by AI sessions under one person's direction; no human cryptographer has looked at any of it. Every "checked" below means checked by another AI session. Please assume the authors share blind spots.

What would help most is finding what is wrong. Short answers are welcome. How to send them: [CONTRIBUTING.md](../CONTRIBUTING.md).

## 1. What it is

Two people meet, their nodes pair over USB or Bluetooth, and afterwards exchange short messages over links that carry about 200 bytes at a time (LoRa meshes), with loss, reordering and no server. The aim is content secrecy against an attacker who records now and has a quantum computer later, and recovery after a device is copied once.

```
Pairing (§6)   RK0 = Combine( optical secret, X-Wing to each static key, X-Wing ephemeral,
                              ML-KEM-1024 ephemeral, FrodoKEM-1344 ephemeral ; transcript )
               conf_I, conf_R = HMAC under a key from RK0
Epoch c (§9)   S_(c+1) = Combine( RK_c, X25519(x_(c+1), X_c) [, K_pq(e) ] );  RK, two chains, two resync keys from S
Chain (§7)     BK_(j+1) = Expand(BK_j);  32 entries (key, nonce, 4-byte tag) per block; one entry per frame
Frame (§7.1)   type(1) || tag(4) || AES-256-GCM-SIV(key, nonce, AAD = type || tag)
Re-key (§10)   ML-KEM Braid, its four objects erasure-coded into CHUNK frames, each inside an ordinary frame
               K_pq(e) enters the session only when a later classical step absorbs it
Store (§8)     every commit re-encrypts state under a one-way-ratcheted wrapping key; the old key is destroyed
```

There is no per-message signature, no server and no negotiation. Ed25519 and ML-DSA-65 sign device certificates only.

Frozen text: [cairn-wire-v0.3.md](spec/cairn-wire-v0.3.md), SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`. Rulings on points it leaves open: [revision7_rulings.md](../stages/00_design/output/revision7_rulings.md).

## 2. Threat model in one page

Full text: [threat_model.md](../stages/00_design/output/threat_model.md).

| Adversary | Meant to resist | Not resisted |
|---|---|---|
| Records everything, quantum computer later | Reading content | Knowing a transmission happened |
| Active on the radio, now | Forgery, replay, downgrade | Jamming, dropping |
| Traffic analyst | Cairn's bytes carry no sender, counter or epoch | Type byte, length, timing, carrier headers: who talks to whom is visible |
| Copies a device once, then leaves | Erased messages; messages after a healing epoch has been *absorbed* | Up to 64 skipped keys per contact, one retained epoch, stored history |
| Copies a device and then injects | Nothing is promised | Can suppress healing with no halt |
| Breaks one algorithm family | A recorded optical pairing holds while X25519, ML-KEM, FrodoKEM or the unseen optical secret holds | Someone active at pairing who has the optical secret and has broken X25519 and ML-KEM-768 |

Outside scope: side channels, fault injection, flash image rollback (no monotonic counter), compromised phones, anonymity.

## 3. Claims

[pq-claims.md](pq-claims.md) has one row per property, with the model query it rests on and the state of the code. In short:

- Rest on a model query, within bounds: content secrecy of a recorded optical pairing (P1), authentication of DATA frames in classical epoch 0, given that the pairing gave both peers one secret root (P2), forward secrecy in epoch 0 (P3), pairing agreement with X25519 broken (P2p while the optical secret is unseen; P2s with the six-digit comparison taken as ideal), recovery against a passive attacker, classical (P4) or quantum (P5).
- Argued only: secrecy of a recorded SAS pairing (P1s), the six-digit bound itself (P2s), certificates (P2k).
- Not provided: metadata (P6, P6c), recovery against an attacker who injects (P5i), rollback detection (P7).
- In code, recovery after capture does not work today in anything that runs: the classical ratchet has been rebuilt in the core (AI-reviewed only), the node does not use it yet, and the Braid is not rebuilt.

**A gap we found while writing the claims, and closed within bounds.** The agreement query P3 had only been run with X25519 sound and the lattice schemes broken, the opposite of the attacker the project is about. On 2026-11-24 it was run with ML-KEM as the only sound family: true with the optical secret unseen, true in SAS mode with an ideal comparison. With the optical secret seen, an attacker who controls the link can complete a pairing under its **own** identity, with no primitive broken (by argument from the trace of `P3_pq_known_any`, which was run with X25519 and FrodoKEM broken; the threat model states the man-in-the-middle case), but not under the intended peer's device key (`P3_pq_known_peer` is true). Only the identity shown to the user tells the two apart, and that rests on certificates (P2k). A classical-only healing query was added as well. Files, bounds and results: [model/README.md](../model/README.md), "Post-quantum agreement and classical-only healing".

## 4. The symbolic model and its bounds

ProVerif 2.05. [model/README.md](../model/README.md) states every abstraction. The ones most likely to matter:

- Perfect primitives. X25519 as a KEM in the pairing files. X-Wing modelled internally.
- Pairing: unbounded sessions, but certificates abstracted, SAS comparison an authentic channel (the 10^-6 bound is argued in §6.3), attacker-device attempts in one orientation and optical mode only, no SAS secrecy query. In the new agreement files (section 3): A always initiator, and no attacker-device attempts in the SAS and stolen-key files.
- Messages: classical epoch 0 only, three blocks of two entries, distinct tags, no power loss, no resync (§7.6).
- Healing: one session per scenario, fixed schedules, at most two epochs and three classical steps, no injection of re-key objects until the epoch completes.
- Absorb queue: modelled with the one-byte flag and attacker-chosen flags (`healing_queue.pv`), capacity two.
- Liveness is not in the model. Chunking and loss are an attacker-controlled network.

Controls that must come out false (H2, H2b, X_P2c_plain, X_M1_lazy, reachability) do.

## 5. The v0.4 proposal

Full text: [v0.4-simplification.md](spec/proposals/v0.4-simplification.md). Nothing in it is adopted into a specification.

| Item | Change | Our view |
|---|---|---|
| C1 | Plain ML-KEM-768 rekey instead of the Braid | Stopped: loses defence in depth and key confirmation, not healing itself (below) |
| C1a | C1 with the Braid's authenticator kept | Looks simpler at the same properties; question 5 |
| C2 | Name the absorbed epoch in the proposal (7 bytes) | Withdrawn: a state-copy holder rewrites it, and the divergent state stays reachable |
| C3 | Pairing without FrodoKEM and ML-KEM-1024 (18 KB instead of 64 KB) | Undecided: drops the only unstructured-lattice KEM |
| C4 | Frame type inside the ciphertext; optional padding | Adopt the first; padding costs about 25% airtime on an assumed message mix |
| C5 | State that carriers reveal who talks | Adopt |
| C6 | Rotate flash slots | The present layout lasts about half a year at 1,000 frames a day, under assumed endurance |
| C7 | Keep the resync tag of the current block | Cures a liveness gap under reordering; question 6 |

**C1 and C1a.** Re-key objects already travel inside frames whose keys descend from the post-quantum pairing root, so an outsider cannot inject them, and an attacker with a full state copy holds the authenticator too. From that, C1 argued the Braid's MACs add nothing. Our models say otherwise: for an attacker who holds chain keys but not the cold state (L1), in the window after an epoch completes and before it is absorbed (L2), and for the ek sender's agreement on the key (L3, implicit rejection means a wrong ciphertext still yields a key). How serious: healing (H1a, H1b) is true for C1 as well; under L1 the absorbing epoch stays secret because `RK` is not a chain key; under L2 the session stays secret if `K_pq(1)` is absorbed, and if absorption is suppressed the Braid does not heal either. The ek receiver's confirmation is an ACK under chain keys, forgeable by this attacker in all three variants. Results: [model/proposals/README.md](../model/proposals/README.md). C1a sends `ek || MAC` and `ct || MAC`, the second under the authenticator updated with the new key, and gives the same model results as the Braid at 2,336 bytes instead of 2,368, with two objects instead of four and a standard ML-KEM interface.

## 6. Questions

1. **The chunked Braid.** Does carrying the Braid in chunks, each inside its own authenticated frame, keep the properties the Braid text argues for? Cairn departs from it in eight declared places (§10, start). ([§10](spec/cairn-wire-v0.3.md#10-ml-kem-braid), [§11](spec/cairn-wire-v0.3.md#11-chunk-header))
2. **The absorb flag.** A holder of a full state copy can forge the one-byte flag and leave the two queues naming different keys, with no MAC failure and no halt. Is stating that limit enough? We first thought naming the epoch (C2) would help; our model says not. Is C2b (mandatory absorption once a key is confirmed) the right direction?
3. **The resync rules (§7.6).** One reviewer found a path in which the literal text permits a resync entry to be used twice. The rebuild follows a recorded ruling. Is the ruling right?
4. **SAS pairing (§6.3).** Commit-then-reveal, six digits, salt over flights 1 and 2. Is the argument sound? Is the SAS mode worth keeping, given that it has no optical secret?
5. **Is C1a sound?** Specifically: (a) is there a property of the Braid, beyond L1 to L3, that a plain rekey with an authenticator loses in this setting; (b) is it right to key the ciphertext MAC with the authenticator already updated by the decapsulated key, given implicit rejection; (c) should a failed MAC halt the session, when someone holding chain keys can cause it? On (b): none of our queries distinguishes the updated authenticator from the old one.
6. **The resync window under reordering (§7.6).** If a message overtakes the RESYNC that announced its block, the RESYNC is no longer recognised. Delivery can then stop for hours by chance, and without a bound we could measure if a relay always swaps the two. Nothing is exposed, reused or delivered twice. Is C7, keeping the tag of the current block until it is used, sound, or does accepting a RESYNC after messages of its block open something we have not seen?

Smaller questions: the combiner (§4.2) puts every secret into IKM with a zero salt and relies on HMAC-SHA-256 as a random function of the whole input; is that acceptable? Is a 4-byte derived tag per frame, looked up before decryption with at most four trials, acceptable?

## 7. What not to spend time on

Code. The primitives are third-party crates with known-answer tests; two facts matter at design level: the vendored FrodoKEM crate was changed by an AI agent and its author has not seen the change, and the Braid uses `libcrux-ml-kem` 0.0.11, a pre-1.0 release with a non-standard interface. The wallet link and the key registry are parked and out of scope.

The dated record of every review so far, including five that failed, is in [REVIEW_RECORD.md](g3/REVIEW_RECORD.md).

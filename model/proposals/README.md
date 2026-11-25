# Model of proposal C1 (specification v0.4)

Three ProVerif files that differ only in the post-quantum exchange (and, with it, in decapsulation: partial in the Braid file, total in the other two; a total variant of the Braid file gave the same results). They are evidence for [the v0.4 proposal](../../docs/spec/proposals/v0.4-simplification.md), not part of `make model`, and have not been reviewed by a human cryptographer.

| File | Exchange |
|---|---|
| `rekey_braid.pv` | The ML-KEM Braid of specification §10 (reference) |
| `rekey_bare.pv` | C1 as proposed: standard ML-KEM-768 ek and ct, `K_pq = KDF(ss, epoch, SHA-256(ek, ct))`, no MAC |
| `rekey_auth.pv` | C1a: the same, with the Braid's authenticator kept (a MAC on ek under the authenticator, a MAC on ct under the updated authenticator) |

Run one with `proverif model/proposals/rekey_auth.pv`. The recorded run is `results.txt`.

## Results

| Query | Meaning | Braid | C1 | C1a |
|---|---|---|---|---|
| H1a, H1b (4) | Healing, as §10.6 | true | true | true |
| H2, H2b | Controls, must be false | false | false | false |
| L1_S | Attacker holds all epoch-0 chain and resync keys, not `RK_0` and not the authenticator, and injects: the key the ek sender accepts is secret | true | **false** | true |
| L1_R | The same for the ek receiver | true | **not proved** | true |
| L1_STEP | The same attacker: the classical epoch that absorbs the ek sender's key is secret | true | true | true |
| L2_S | Full state copy at t; epoch 1 completes without injection and is not yet absorbed; epoch 2 runs with injection: the key its ek sender accepts is secret | true | **false** | true |
| L2_R | The same for the ek receiver | true | **not proved** | true |
| L3 | With L1's attacker, a key the ek sender accepts was made by the ek receiver | true | **false** | true |
| X_reach (7) | Sanity: the schedules are reachable, must be false | false | false | false |

"Not proved" is ProVerif's "cannot be proved". The attack is immediate by hand (the attacker sends an ek it made), but ProVerif did not rebuild a trace, so it is recorded as not proved and not as false.

## Bounds

As `healing.pv`: perfect primitives, one session per scenario, one schedule, no absorb queue, chunking and loss abstracted, first entry of each chain. ML-KEM decapsulation in `rekey_bare.pv` and `rekey_auth.pv` is total, as implicit rejection requires: a ciphertext not made for the key yields a value only the key holder knows. ML-KEM is otherwise ideal. In `S_CHAIN` and `S_LATE` every injected object comes straight from the attacker, which covers an attacker able to forge any CHUNK frame. The attacker of `S_CHAIN` gets no classical `RK_0`; that is why L1_STEP is true even for C1. L3 is non-injective agreement on the key for one epoch, for the ek sender only. The reverse ("if the ek receiver confirms, the ek sender accepted") is false in the Braid and in C1a, because the confirming ACK is protected only by chain keys. An independent AI reviewer reproduced all 57 results on 2026-11-24 and mutated the files: dropping the CT MAC check turns L1_S, L2_S and L3 false; dropping the ek MAC check turns L1_R and L2_R "cannot be proved"; keying the CT MAC with the old authenticator changes nothing. Nothing here says anything about availability: a failed MAC halts the session, which an attacker holding chain keys can cause in the Braid and in C1a.

## Item C2 (withdrawn)

`absorb_v03.pv` and `absorb_c2.pv` are cut down from `healing_queue.pv` by the independent reviewer: queue contents given directly, `RK_0` and the first queued key known to the attacker. The single query asks whether, at step 2, I can absorb epoch 2 while R absorbs epoch 1. It is reachable (the query is false) with the flag and with `e_abs` on the wire. The header of each file states the reductions.

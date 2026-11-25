# What "post-quantum private" means for Cairn

Written 2026-11-24. One row is one property. Read with the [threat model](../stages/00_design/output/threat_model.md), which lists what may not be claimed. No human cryptographer has reviewed any row.

**Status words.**

- **Holds by design**: the specification text gives the property *and* a named model query came out as expected, inside the bounds stated in [model/README.md](../model/README.md). It is a statement about the symbolic model, not about the code. The last column says what the code does.
- **Argued, not shown**: the specification argues it; no model query or test covers it.
- **Unbuilt**, **failed review**: the design may give it, the code does not.
- **Not provided**: Cairn does not give it.

Attackers: **recorder** = records everything now, has a quantum computer later. **Active quantum** = injects and modifies, and has broken X25519 and Ed25519. **Capture** = takes one copy of a device's state, then leaves.

| ID | Property | Attacker | What gives it | Spec | Design status | Code on `main` today |
|---|---|---|---|---|---|---|
| P1 | Message content stays secret (harvest now, decrypt later), optical pairing | Recorder | ML-KEM-768 (static and ephemeral, in X-Wing) and ML-KEM-1024 in `RK0`; the optical secret, if it was not seen, protects it even if both fail; AES-256-GCM-SIV frame keys descend from `RK0` | §4, §6.3, §7.2 | **Holds by design**, bounded: queries P2b and P1 (`pairing_p2b.pv`, `pairing_p1.pv`) for the root. Message layer: M1 (`messages.pv`) for classical epoch 0 only. Later epochs mix `RK_c` forward (§9.1) but have no undisturbed-recorder query of their own | Pairing and epoch 0 messages run end to end in simulation. Later epochs: see P4 |
| P1s | The same, SAS pairing | Recorder | As P1 without the optical secret | §6.3 | **Argued, not shown.** P2b hands the optical secret to the attacker, which is the SAS case for secrecy; it was run in optical mode only (model README) | As P1 |
| P1f | P1 with ML-KEM broken as well | Recorder | FrodoKEM-1344, or an unseen optical secret | §6.3 | **Holds by design** for a pairing the attacker only recorded: P2c (`pairing_p2c.pv`), matched sessions only. Fails against an attacker active at the pairing who holds the optical secret | FrodoKEM crate is vendored and patched by an AI agent; its author has not seen the patch |
| P2 | A frame that is accepted was sent by the peer, unchanged, once | Active quantum | AEAD keys from `RK0`, each used once | §7.1, §7.4 | **Holds by design**, bounded: M2 (`messages.pv`), classical epoch 0, given a secret `RK0`. Not modelled for later epochs, tag collisions or power loss | Epoch 0 DATA paths; message-chain review passed with fixes. Resync failed review; rebuild in pull request 32 |
| P2p | The pairing itself cannot be impersonated, optical | Active quantum | Optical secret in `RK0`, checked by `conf_I` and `conf_R` | §6.3 | **Argued, not shown.** P3 (`pairing_p3_optical.pv`) was run with X25519 sound and ML-KEM and FrodoKEM broken. No agreement query has X25519 broken. P1 shows `RK0` stays secret with every KEM broken while the optical secret is secret | Built (S1), checked by a separate AI session |
| P2s | The pairing itself cannot be impersonated, SAS | Active quantum | X-Wing static keys (ML-KEM half) and the six-digit comparison | §6.3 | **Argued, not shown**, and weaker: no query with X25519 broken, and the six-digit bound (about 1 in 10^6 per attempt) is outside the symbolic model | As P2p |
| P2k | A device certificate cannot be forged | Active quantum | Ed25519 *and* ML-DSA-65, both must verify | §5 | **Argued, not shown.** Certificates are abstracted away in the model | Built, unaudited libraries |
| P3 | A message whose key was erased stays secret after later capture | Capture | One key per message; block keys erased on entry | §7.2, §7.5, §7.7 | **Holds by design**, bounded: M1 with control X_M1_lazy (`messages.pv`), epoch 0. Stated exceptions: up to 64 skipped keys per contact, two look-ahead blocks, one retained epoch, RESYNC plaintexts of the current epoch | Tests `m2_block_derivation_and_erasure`, `block_key_is_erased_when_the_block_is_entered`. **Best effort in RAM**: Rust may leave copies on the stack. **Unproven on flash** (§8, Phase 3) |
| P4 | Secrecy returns after a one-time capture | Classical, passive after capture | Fresh X25519 in each classical step | §9.1 | **Argued, not shown.** The healing queries give the attacker every X25519 secret, so none of them tests classical-only recovery | **Failed review** (M4, 3 critical). Pure ratchet rebuilt in pull request 32, session wiring in progress |
| P5 | Secrecy returns after a one-time capture | Quantum, injects nothing until the healing epoch completes and is absorbed | The Braid key, absorbed by a classical step | §9.1, §10 | **Holds by design**, bounded: H1a, H1b with controls H2, H2b (`healing.pv`, `healing_queue.pv`). One session, fixed schedules, queue of two | **Failed review** (M5, 5 critical). Test oracle frozen, code not rebuilt. **Does not work today** |
| P5i | The same | Quantum, injects during healing | Nothing | §10.6, threat model risk 4 | **Not provided.** A full state copy yields the authenticator and can suppress absorption without a halt | — |
| P6 | Type, length and timing of a frame are hidden | Any listener | Nothing. The type byte is in clear; lengths and timing are visible; DATA_RK is 33 bytes longer | §7.1, §15.3 | **Not provided.** Only the sender, counter and epoch are absent from Cairn's own bytes | As specified |
| P6c | Who talks to whom is hidden | Any listener, MQTT bridge operator | Nothing. Carrier headers show node ids and hop counts | §12 | **Not provided** | — |
| P7 | An old flash image written back is detected | Physical | Nothing | §8 | **Not provided.** Restored keys are reused (residual risk 7) | — |
| P8 | Side channels, fault injection, jamming | Physical, radio | Nothing | threat model | **Not provided** | Nothing has run on a microcontroller or a radio |

## Gaps this table exposed

1. **No agreement query has X25519 broken** (P2p, P2s). P3 was modelled against an attacker who has broken the lattice schemes, which is the opposite of the attacker the project is about. The queries to add: P3 with ML-KEM the only sound family, in optical mode with the optical secret known, and in SAS mode.
2. **No classical-only healing query** (P4).
3. **M1 and M2 stop at classical epoch 0** (P1, P2, P3).

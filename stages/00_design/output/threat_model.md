# Cairn threat model (Phase 0, for wire specification v0.3)

Status: written 2026-11-17 by the Task 2 author. Not reviewed. Nothing here is proven; the symbolic model (Task 3) and the second review decide what holds. The byte-level rules referred to as "§N" are in `docs/spec/cairn-wire-v0.3.md`.

## Assets

Message content; message keys and every key that can derive them; the pairing root; device static secret keys (X-Wing seeds); identity secret keys (Ed25519 and ML-DSA-65, phone only); the optical secret; the binding between a fingerprint and the session it names; availability of a paired session.

## Adversaries (carried over from design draft 0.2, with v0.3 scope)

| Adversary | Cairn must guarantee | Cairn does not guarantee |
|---|---|---|
| Records all radio traffic now, has a quantum computer later | Content of paired conversations stays secret | That the transmission went unnoticed |
| Active attacker on the radio today | Forged, replayed or downgraded frames are rejected in established sessions | Delivery under jamming, flooding or selective dropping |
| Traffic analyst | Cairn's own frames carry no identity and no value that links two frames (per-message tags, §7) | Who transmits, when, from where, and how long each frame is: carrier headers, RF fingerprints and airtime reveal this |
| Captures a device | Messages whose keys were erased stay secret; after a healing epoch completes without the attacker injecting, later messages are secret again (§9, §10) | An unlocked device; up to 64 stored skipped keys per contact; the current and one retained classical epoch; stored message history; a funded lab that defeats the erasure rule |
| A cryptanalytic break of one algorithm | In-person (optical) pairings keep their root secret while any one of X25519, ML-KEM, FrodoKEM and the optical secret holds | SAS-paired sessions (no optical secret) have one input fewer; ML-KEM and FrodoKEM are both lattice schemes, so they are related assumptions |

Introductions and cold contact are not in v0.3 (spec §15). Rows of the design's table that concern them do not apply to this specification.

## Trust boundaries and STRIDE

S spoofing, T tampering, R repudiation, I information disclosure, D denial of service, E elevation of privilege. "Mitigation" names the spec rule.

| Boundary | Threats | Mitigation in v0.3 | Residual |
|---|---|---|---|
| **The air** (LoRa PHY) | S: inject frames. T: alter frames. R: none claimed. I: record everything for later quantum decryption; link frames by visible fields. D: jamming, flooding, replay of old frames to burn CPU. E: none (no on-air command surface). | Every frame is AES-256-GCM-SIV under a once-used key; tag table lookup before any decryption; at most 4 trial decryptions per frame; replayed frames find no tag (§7, §13). Keys derive from hybrid secrets (§4, §6). No counter, epoch or identity in clear. | Jamming and selective loss stop delivery. Frame length and timing leak. A 4-byte tag lets an attacker guess with probability about 2^-32 per frame that its frame reaches AEAD; AEAD still rejects it. |
| **Carrier mesh** (Meshtastic, MeshCore, Reticulum firmware, MQTT bridges) | S: carrier node IDs are not Cairn identities. T: carrier may truncate, duplicate, reorder. I: carrier headers expose source, destination, hop count; MQTT bridges publish frames on the internet. D: carrier rate limits drop bursts; flooding multiplies airtime. E: carrier bugs (buffer overflows) on the same node. | Cairn trusts nothing from the carrier (§12): frames are opaque bytes, authenticated end to end. Truncation fails AEAD. Duplicates find no tag. Per-carrier MTU, port and burst limits. | Social graph from carrier headers is visible. A carrier firmware compromise on the node is a node compromise (see storage). |
| **Fast pairing link** (USB, BLE, phone relay) | S: man in the middle substitutes cards. T: alter flights. I: record flights. D: block pairing. | The link is treated as attacker-controlled. The root mixes the optical secret, which never crosses this link; both sides check a confirmation MAC over the transcript before saving (§6). SAS mode uses commit-then-reveal. | An attacker who both photographs the QR code and controls the link at that moment pairs in the middle. SAS mode: 1 in 1,000,000 per attempt. |
| **Phone to node controller link** | S: a rogue phone or USB host. I: the optical secret and phone entropy cross this link. E: a rogue controller drives pairing. | USB preferred; BLE only as an authenticated, encrypted bond made by numeric comparison (§6). The controller link carries only the 66-byte pairing start message and user confirmations. | A compromised phone sees the optical secret of pairings it runs. |
| **Node storage** (ESP32-S3 flash, RAM) | I: dump flash for old keys (NVS only marks entries erased, review F1). T: roll state back to reuse keys. D: wear out flash. E: fault injection recovers keys (Espressif AR2026-005, `lora_constraints.md:211`). | State encrypted under a wrapping key replaced on every write; the old key is destroyed in a raw sector (§8). Persist before transmit and before deliver. No restore from backup. Identity keys never on the node. | A lab with physical access may still recover current state. Erasure is unproven until the Phase 3 flash dump. Wear per message is unmeasured. |
| **The phone** (identity holder, pairing UI) | S: fake pairing screens. I: identity secret keys, optical secret, message history. E: other apps. | Identity secret keys live only on the phone and sign device certificates (§5). Expiry is checked by the phone, which has a clock. | Phone compromise allows issuing device certificates for that identity. Out of scope for v0.3 crypto. |
| **Human pairing ceremony** | S: user scans an attacker's QR code, or confirms a SAS without comparing. R: users later dispute who paired. I: shoulder-surfing the QR code. | Both screens must show success; mismatch aborts (§6). Trust level ("optical" or "sas") is shown per session and never upgraded silently. | Users who click through. No deniability or non-repudiation property is claimed in either direction. |
| **Supply chain** (crates, toolchain, firmware images, CI) | T: malicious dependency. I: cloned keys in factory images. E: CI code execution (Meshtastic CVE-2026-44359, `threats_law_funding.md:76`). | Pinned toolchain and crate versions, licence gate (R12), `forbid(unsafe_code)`, keys generated on device after boot entropy, never in images (TM-1). | A compromised upstream crate is not detected by these measures. Reproducible builds and signed releases are Phase 5. |

## Lessons of the 2025 Meshtastic CVEs, as requirements

Root causes from `research_notes/Quantum safe LoRa messaging/threats_law_funding.md`, lines 80 to 83.

- **TM-1 (CVE-2025-52464, duplicate and low-entropy keys, line 80).** Keys are generated on the device after a passed RNG startup test, mixed with phone entropy at pairing (§6), never shipped in an image. A node refuses a peer whose static key equals its own or appears on a known-bad list. RNG test failure blocks key generation and pairing, visibly.
- **TM-2 (CVE-2025-55293, pinned key overwritten by an unauthenticated message, line 81).** A paired session, its fingerprint and its keys change only through an in-person pairing that the user confirms on both devices (§6, §8). No frame on air can clear, replace or re-pin a key. Ratchet keys change only through authenticated proposals (§9).
- **TM-3 (CVE-2025-53627, silent fallback to a weaker mode, line 82).** There is no fallback. Unknown frame types, failed AEAD, failed Braid MACs and failed confirmations reject and deliver nothing (§13). A Braid MAC failure halts the session until re-pairing. The UI shows per session whether it is "optical" or "sas" paired and whether post-quantum healing is running.
- **TM-4 (CVE-2025-55292, identifier not bound to key, line 83).** The only identifier is the fingerprint, a hash of the radio card that contains the keys (§5). Mode is fixed by the suite byte inside the card and bound into every key; nothing on air can change it.

## What may not be claimed (from design draft 0.2)

"Quantum-proof", "unbreakable", "anonymous", "audited" or "verified" before that is true; side-channel, tamper or jamming resistance. Honest wording: hybrid classical and post-quantum key establishment using NIST-standardized ML-KEM, believed secure against known quantum attacks, unaudited. In addition for v0.3: no claim of post-quantum authentication of anything other than in-person pairing; no claim that healing works against an attacker who injects frames during the healing epoch; no claim about metadata beyond Cairn's own frame bytes.

## Residual risks, plainly

1. Device capture by a funded lab can expose current state, including up to 64 skipped keys per contact and any retained epoch (design open question 3).
2. Masked ML-KEM implementations on microcontrollers have reported side-channel breaks; Cairn claims no side-channel resistance (design open question 4).
3. Healing needs two-way traffic. A one-way or very sparse conversation does not heal (`protocol_prior_art.md:70`).
4. An attacker holding a full state copy can impersonate either party and can stop healing by injecting frames; the honest party then sees a Braid MAC failure and the session halts, which is detection, not prevention.
5. Erasure of flash is a hardware property that only the Phase 3 dump test can show.
6. Airtime for healing is spent again by every relay on a flooding mesh.
7. Encrypted traffic is not allowed on amateur allocations in the US; licence-free bands only (general information, not legal advice).

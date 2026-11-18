# Cairn: quantum-safe messaging for LoRa mesh (design proposal, draft 0.2)

**Status: a design on paper. Nothing is built, modelled, measured or audited.** Draft 0.1 was reviewed by an independent agent, which returned "pass with fixes": the architecture is sound, three security goals failed as written, and the ratchets would have fallen out of sync on a lossy link. This draft applies those fixes. **The fixes themselves have not been re-reviewed.** "Cairn" is a working name. Coordinator spot checks are listed at the end; everything else rests on the researchers' citations.

## The idea

PGP performs a public-key operation for every message and keeps one long-lived key with no forward secrecy. A LoRa packet carries about 200 bytes, and one post-quantum key exchange is 1,088 to 2,368 bytes, so that model cannot work on this radio.

Cairn turns it around:

- Two people pair **once, in person**, over a fast link. All large keys move then.
- After that a message is **one packet with 21 bytes of overhead**.
- The secret made at pairing is mixed from four independent inputs, so one broken algorithm does not expose recorded traffic. (In 2026 one post-quantum signature scheme was withdrawn after a key-recovery attack and Germany's BSI advised against another scheme in new designs.)
- Fresh post-quantum key material arrives later as small erasure-coded chunks, on a budget.

## What it protects, and what it does not

| Adversary | Cairn must guarantee | Cairn does not guarantee |
|---|---|---|
| Records all radio traffic now, has a quantum computer later | Content of paired and introduced conversations stays secret | That the transmission went unnoticed |
| Active attacker on the radio today | Forged, replayed or downgraded messages are rejected in established sessions | Delivery under jamming or flooding; a cold-contact first message is replayable until the reply |
| Traffic analyst | Cairn's own frames carry no identity and no value that links two frames | Who transmits, when and from where: the carrier mesh's headers and the radio signal reveal this |
| Captures a device | Messages from closed epochs stay secret; the device can be cut off | An unlocked device; up to 64 stored skipped keys; the current epoch; cold-contact first messages sent to that device; stored message history; a funded lab |
| A cryptanalytic break of one algorithm | In-person contacts keep their secrecy | Contacts never met in person have less margin |

## Design decisions

- **D1. Overlay.** Cairn is an end-to-end format carried as opaque bytes inside Meshtastic, MeshCore or Reticulum, and equally over Bluetooth, the internet or a QR code. Each carrier gets a written profile: payload size, port, pacing, largest burst.
- **D2. Nothing larger than one key or ciphertext goes over LoRa,** and even that is rationed.
- **D3. Hybrid everywhere.** Every key comes from a classical and a post-quantum secret together. X25519 with ML-KEM-768 uses the published X-Wing combiner unchanged. Every other combination uses a generic combiner over all secrets, ciphertexts, public keys, both fingerprints, the suite and a transcript hash, with a label per use.
- **D4. No signatures on the air.** Parties authenticate through key exchange and an authenticated cipher, as Rosenpass, KEMTLS and PQNoise do. The smallest standardized post-quantum signature is 2,420 bytes.
- **D5. One suite per card, fixed at pairing, bound into every key.** Nothing is negotiated over the radio.
- **D6. Fail closed and visibly.** No silent fallback, no pinned key replaced by an unauthenticated message, identifiers derived from keys, random numbers health-checked: the root causes of four 2025 Meshtastic CVEs.
- **D7. Reuse analysed protocols.** Where a published, modelled construction exists, Cairn uses it as specified.

## Suite 1

| Role | Choice | Bytes | Where it travels |
|---|---|---|---|
| Classical key exchange | X25519 | 32 | air |
| Post-quantum key exchange on air | ML-KEM-768 | key 1,184, ciphertext 1,088 | air, in chunks |
| Extra key exchange at pairing | ML-KEM-1024 and FrodoKEM-1344 (key 21,520, ciphertext 21,696), ephemeral | large | fast link only |
| Message encryption | AES-256-GCM-SIV, 16-byte tag | 16 | air |
| Key derivation | HKDF, labelled | none | none |
| Certification | Ed25519 with ML-DSA-65, both must verify | 64 + 3,309 | fast link only |

Rejected: Classic McEliece (96-byte ciphertext, ideal on paper, but see the BSI note). HAWK (withdrawn). SQIsign, MAYO, SNOVA and UOV for on-air signatures (third-round candidates, not standards). ML-KEM-512 (BSI recommends 768 and above).

## The parts

### 1. Identity and device keys

The **identity** is a certification key pair (Ed25519 with ML-DSA-65) that never sits on a radio node. It signs a **device certificate** for each node: that node's static X25519 and ML-KEM-768 keys, a rotating medium-term key for cold contacts, a per-device revocation hash, and a short expiry. The full card is about 6.6 KB. A **radio card** (the device keys without signatures, about 1.3 KB) is what peers use on air; its 32-byte hash is the device **fingerprint**. Sessions are per device.

Revocation: publishing the 32-byte preimage of a device's revocation hash cuts that device off in one packet and needs no signature. Expiry does most of the work; revocations are re-broadcast by store-and-forward. Preimages are kept off the node.

### 2. Pairing in person

1. The devices swap cards over USB or an authenticated Bluetooth link.
2. They run a handshake over that link: static and ephemeral X25519, ML-KEM-768 to each other's static keys, and ephemeral ML-KEM-1024 and FrodoKEM-1344.
3. One screen shows a QR code with a fresh 256-bit **optical secret**; the other side scans it. It is never sent over LoRa.
4. Root key = combiner(optical secret, every handshake secret, both fingerprints, suite, transcript).
5. Both devices exchange a confirmation code computed from the root key and save the pairing only if it matches.

To recover the root key an attacker needs the optical secret **and** every handshake secret. A quantum attacker therefore needs the QR code and breaks of both lattice schemes, or access to one of the devices. ML-KEM and FrodoKEM are both lattice-based, so they are related assumptions; HQC, which is code-based, joins the suite when its standard is published. Without a camera, pairing uses a commit-then-reveal comparison string and is marked "radio-paired".

**Correction from the formal model (2026-11-17).** The paragraph above is true for an attacker who records a pairing and attacks it later. The model found it is not true for an attacker who is active during the pairing: one who has seen the QR code and has already broken both X25519 and ML-KEM-768 can impersonate either device, because FrodoKEM is used only as a one-time key and authenticates nobody. That attacker needs a working quantum computer and a break of ML-KEM at the moment of pairing, in person. The frozen specification (revision 5) states the property with this limit.

### 3. Messages

Frame: 1 byte type, 4 bytes per-message tag, ciphertext, 16 bytes authentication tag: **21 bytes of overhead**.

- **Keys.** A hash chain produces one block key per 32 messages; each message key is derived from its block key and counter. Catching up after a gap costs one hash per 32 messages, and jumps are capped.
- **Tags.** Each message has its own 4-byte tag derived from the chain. The receiver keeps the next few expected tags per contact, so a tag identifies contact and position without a visible counter, and no two frames share a value.
- **Counters** are leased: the node records "counter + 32" before using the next 32, so a power loss skips numbers and never repeats one.
- **Erasure.** ESP32 flash only marks deleted data as erased. Ratchet state is therefore stored encrypted under a wrapping key that changes on every write and lives in a flash sector the firmware explicitly erases. Old state is then ciphertext under a destroyed key. This must be proven by dumping flash.
- **Recovery.** An authenticated resync frame re-aligns two sides after a long gap.

### 4. Healing after a state leak

A hash chain cannot recover if an attacker copies a device's state once. Two ratchets add fresh secrets, each per direction with explicit epoch numbers:

- **Classical.** A new X25519 key (32 bytes) is carried in every frame until the peer answers under it.
- **Post-quantum.** Cairn adopts the ML-KEM Braid from Signal's 2025 sparse post-quantum ratchet as specified: a **fresh** ML-KEM-768 key each epoch, sent in chunks, the ciphertext sent back in chunks, new parity chunks emitted until the epoch completes, and a confirmation code per epoch. One epoch is about 2,368 bytes across both directions.

Because an epoch is expensive, the cadence is a budget, not a clock: a node spends a fixed share of its own airtime on healing (about 20% is the starting value, which gives one epoch per 200 short messages) and counts messages, since most nodes have no trustworthy clock. When two paired devices are next near each other or both online, they re-key over the fast link for free.

### 5. Meeting people you have not met

**Introduction.** Alice is paired with Bob and with Carol. She sends each of them the other's fingerprint and the same fresh 32-byte seed, one packet each. Bob and Carol can talk at once, marked "introducer can read". In the background they fetch each other's radio cards (by any route, checked against the fingerprint), run a handshake authenticated against each other's static keys with the seed mixed in, and the mark changes to "introduced by Alice". From then on Alice would have to break keys she does not hold.

**Cold contact.** With only a card: an ephemeral X25519 key and an ML-KEM-768 ciphertext to the recipient's medium-term key, carrying the sender's fingerprint and encrypted static key. Content is hybrid-encrypted from the first byte. Limits, stated plainly: the first message is replayable until the reply (a replay cache bounds this), it loses secrecy if the recipient's medium-term key is captured before it rotates, the sender is authenticated classically only, and anyone holding the recipient's key could impersonate senders to it. The contact shows as "unverified" until the handshake completes and the fingerprint is checked. Classical-only authentication gets a retirement date in the suite.

### 6. What replaces PGP's machinery

| PGP | Cairn |
|---|---|
| A long-lived key is both identity and encryption key | Identity only certifies device keys; per-message keys do the work |
| Web of trust, key servers | In-person pairing; introductions by fingerprint; cards by any route |
| Public-key operation per message | Per pairing, plus rationed healing epochs |
| No forward secrecy | Per-message keys, two healing ratchets |
| Revocation certificate | A 32-byte preimage, one packet |
| Signed messages | Fast links only; see open questions for broadcast |
| ASCII armour | Any carrier; a QR code or a text blob works |

### 7. Groups

Sender keys: each member has a sending chain, shared over pairwise channels. Removing a member costs on the order of n² packets. Any member can forge a message as another member, and there is no healing inside a group. Small groups only.

## Airtime budget

Computed with Semtech's `sx126x` formula, which reproduces two published reference values. Assumes Meshtastic as carrier (16-byte header, 233-byte payload, 206 bytes per chunk) and a 16-symbol preamble (inferred, not documented). Loss figures assume independent loss; real LoRa loss is bursty, so they are optimistic.

| Item | Packets | Medium Fast (SF9/250) | Long Fast (SF11/250) |
|---|---|---|---|
| 40-byte text | 1 (77 B) | 0.24 s | 0.80 s |
| 120-byte text | 1 (157 B) | 0.43 s | 1.42 s |
| Introduction, per recipient | 1 (101 B) | 0.29 s | 1.01 s |
| Revocation | 1 (69 B) | 0.22 s | 0.76 s |
| Healing epoch, no loss | 12 | 7.6 s | 25.4 s |
| Healing epoch, 20% loss | about 15 | 9.5 s | 31.7 s |
| Healing epoch, 40% loss | about 20 | 12.6 s | 42.3 s |
| Radio card, 20% loss | about 9 | 5.7 s | 19.0 s |
| Cold-contact first message, 20% loss | about 9 | 5.7 s | 19.0 s |
| Introduction handshake, 20% loss | about 14 | 8.8 s | 29.6 s |

**Correction from build planning (2026-11-17).** The "about 15" and "about 20" rows above are the average number of chunks. An average is not a budget: 15 chunks complete an epoch only 65% of the time at 20% loss. Completing 99% of the time needs a budget of 20 chunks at 20% loss and 30 at 40% loss, and a simulation with bursty loss (about 17% loss in bursts of four) completed only 90% of the time with 20 chunks and 99% with 30. The build plan uses those budgets, so a healing epoch on Long Fast should be read as up to 42 to 64 s of airtime, not 32 s.

**Amortised cost.** One healing epoch per 200 forty-byte messages adds about 8% more packets and 20% more airtime; one per 50 messages would add 30% and about 79%. Every relay on a flooding mesh spends that airtime again. In a 10% duty-cycle sub-band a node has 360 s of airtime an hour, so an epoch on Long Fast is about five minutes of budget. On MeshCore a chunk holds about 155 bytes, so every multi-packet count rises by roughly a third.

## What must be proven before anyone trusts it

| Stage | Experiment | Pass |
|---|---|---|
| 0a | Second independent review of this draft | No open break |
| 0b | Symbolic model (ProVerif or Tamarin) of pairing, messages, both ratchets, introduction and cold contact, forked from the public Rosenpass and Signal models | Every claim in the table above has a lemma that holds |
| 1 | Reference implementation on a computer, with test vectors and a simulated bursty channel | 10,000 conversations at 20% and 40% loss: no dead session, no key or counter reuse |
| 2 | Two ESP32-S3 boards with SX1262 radios inside a mesh | Airtime within 15% of the table; a healing epoch completes in at least 95% of attempts at 20% loss within its chunk budget; a flash dump after erasure recovers no old key; time and memory per operation recorded, including FrodoKEM |
| 3 | Pairing through a phone | Two new users pair in under two minutes |
| 4 | External audit | Findings fixed before any public release |

Stage 1 suits an engineered build loop: the test vectors, the model and the simulator are an external check, the work splits into units, and a bad iteration is cheap. Stages 0, 3 and 4 are single passes with a human gate.

## Open questions

1. **Signed broadcasts.** No good post-quantum answer at this packet size. Classical Ed25519 (64 bytes) for now, or delayed key disclosure (as Galileo's navigation authentication uses), which needs loosely synchronised clocks.
2. **State loss.** A recovered session must sit beside the paired one as "unverified" until the user confirms; it must never replace it. Ratchet state is never restored from a backup.
3. **The ESP32 is not a vault.** A June 2026 Espressif advisory describes key recovery by fault injection with physical access. Mitigation is architectural: identity off the node, short device-certificate lifetimes, forward secrecy, revocation.
4. **Side channels.** 2026 preprints report breaks of masked ML-KEM on Cortex-M4. No resistance is claimed.
5. **Denial of service.** Chunk reassembly and trial decryption need caps per contact and overall, and a chunk budget per epoch.
6. **Unmeasured.** FrodoKEM on an ESP32, real multi-hop loss, carrier rate limits on bursts, memory for 64 contacts.
7. **Law.** Encrypted traffic is not allowed on amateur allocations in the US; licence-free bands only. General information, not legal advice.

## What may not be claimed

"Quantum-proof", "unbreakable", "anonymous", "audited" or "verified" before that is true; side-channel, tamper or jamming resistance. Honest wording: hybrid classical and post-quantum key establishment using NIST-standardized ML-KEM, believed secure against known quantum attacks, unaudited.

## What the review found and what changed

| Finding in draft 0.1 | Change in this draft |
|---|---|
| A stock of one-time keys handed over at pairing meant a device copied once could be read for months: no real healing | Stock removed; Signal's ML-KEM Braid adopted with a fresh key each epoch |
| The introducer could sit in the middle permanently and undetectably | The seed is now only a pre-shared input to a handshake authenticated against both parties' static keys |
| Cold-contact first message replayable and exposed by later key capture | Replay cache, rotating medium-term key, limits stated |
| Deleted keys remain in ESP32 flash | Wrapping key in an explicitly erased sector, with a flash-dump test |
| One lost packet desynchronised the classical ratchet; gaps over 64 killed a session; simultaneous steps forked | Key repeated until answered; two-level keys and a resync frame; per-direction epochs with numbers |
| 6-of-9 erasure coding met its own target only 91% of the time at 20% loss | Parity is emitted until the epoch completes |
| Static decryption keys had to live on the node, contradicting "identity off the node"; no device-level revocation | Static keys moved into device certificates with their own revocation hash and expiry |
| "Never touches a radio"; no key confirmation at pairing | Reworded; two-way confirmation added |
| Overclaims: the pairing-secrecy sentence, "two schemes broken", "no stable identifiers", "one packet per message", "past messages stay secret" | Reworded; per-message tags; amortised cost and exceptions stated |
| Introduction packet size wrong (fingerprint omitted); cold contact undercounted | Recomputed |

Not resolved: signed broadcasts, group authentication, and whether the per-message tag scheme and the introduction handshake hold up in a formal model.

## Coordinator spot checks (2026-11-17)

- **BSI note read directly** (dated 29 September 2026): Classic McEliece "should currently no longer be used in new developments"; hybrid use only; no practical attack so far; ML-KEM, FrodoKEM and HQC not affected.
- **HAWK project page read directly:** "Hawk has been withdrawn from the process."
- **liboqs datasheets read directly:** ML-KEM-768 key 1,184, ciphertext 1,088; ML-KEM-512 800 and 768; Classic McEliece 348864 key 261,120, ciphertext 96; ML-DSA-44 signature 2,420; ML-DSA-65 key 1,952, signature 3,309; SQIsign level 1 signature 200; MAYO-2 signature 239.
- **Semtech `sx126x.c` read directly;** the formula gives 61.7 ms (23 bytes, SF7/125 kHz) and 1.483 s (SF12), matching published values. The airtime table was computed by the coordinator from that formula.
- **Not rechecked by the coordinator:** FrodoKEM sizes and the Braid byte count (from the notes), microcontroller timings, CVE details, Signal and Apple parameters, the reviewer's fetched sources (X-Wing draft, ESP-IDF storage documentation, RFC 8452, Noise specification), regulatory limits, and everything else. The reviewer flagged three points as its own unverified recollection: ML-KEM's silent handling of bad ciphertexts, seed-form key storage, and Signal's header layout.

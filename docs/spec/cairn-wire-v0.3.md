# Cairn wire specification, version 0.3

Status: draft for the second independent review (Task 2 Step 6). Not frozen. Nothing in this document is built, modelled, measured or audited, and no security property stated here is proven. Properties are written as statements for the symbolic model (Task 3) to test; the model and the reviews decide whether they hold.

Sources. Design draft 0.2 is `reports/Quantum safe LoRa messaging.md` (cited "design:line"). The first review is `research_notes/Quantum safe LoRa messaging/design_review.md` ("review:line"). Requirements R1 to R12 are in `docs/roadmap.md`. Research notes are cited by file name and line. Pages fetched for this version (2026-11-17): Signal ML-KEM Braid specification <https://signal.org/docs/specifications/mlkembraid/>; draft-connolly-cfrg-xwing-kem-11 (23 September 2026); RFC 5869; RFC 8452; RFC 8032; Meshtastic `portnums.proto`. FIPS 203 was fetched but its text could not be extracted; ML-KEM sizes are taken from the research notes instead.

Every choice this document makes where the design is silent is marked **Decision (v0.3):** with one line of reasoning.

## §1 Notation

- Byte strings are written in hex or as ASCII in double quotes. A label such as `cairn/v1/msg` means its ASCII bytes with no length prefix and no terminator.
- `u8(x)`, `u16(x)`, `u32(x)`, `u64(x)`: unsigned integers, big-endian, of 1, 2, 4 and 8 bytes.
- `a || b`: concatenation.
- `LP(x)` = `u32(len(x)) || x`: length-prefixed encoding. Every multi-field input to a hash or KDF in this document uses LP for each variable field, so no two different field lists encode to the same bytes.
- `SHA-256`, `SHA3-256`: hash functions, 32-byte output (§2).
- `HMAC(K, m)`: HMAC-SHA-256, 32-byte output.
- `HKDF-Extract(salt, IKM)` and `HKDF-Expand(PRK, info, L)`: RFC 5869 with SHA-256. An omitted salt is 32 zero bytes, as RFC 5869 §2.2 defines. `Expand(K, info, L)` is shorthand for `HKDF-Expand(K, info, L)`.
- `AEAD-Seal(K, N, AAD, P)` and `AEAD-Open(K, N, AAD, C)`: AEAD_AES_256_GCM_SIV of RFC 8452. Seal returns ciphertext with the 16-byte tag appended.
- `X25519(k, P)`: the X25519 function. `XWing.*`: X-Wing of draft-connolly-cfrg-xwing-kem-11, unchanged.
- `I` and `R`: the pairing initiator and responder (§6). Directions are `i2r` (I sends, R receives) and `r2i`.
- "Reject" means: discard the input, deliver nothing to the user or to any other state machine, and change no state except where the row in §13 says so. "Drop" is a reject that also consumes the matching key entry because the frame was authentic.
- MUST, MUST NOT and MAY are used in their plain sense.

## §2 Suite 1 constants

Suite 1 has identifier `0x01`. One suite per radio card, fixed at pairing, bound into every key (design:33, D5). Nothing is negotiated on air.

| Constant | Value | Source |
|---|---|---|
| Suite identifier | 0x01 | Decision (v0.3): first suite; values 0x00 and 0x02 to 0xFF are rejected (§13). |
| X25519 public key, shared secret | 32, 32 bytes | X-Wing draft -11 (pk_X and ct_X are the last 32 bytes of pk and ct); `protocol_prior_art.md:34` |
| X-Wing encapsulation key | 1216 bytes | X-Wing draft -11 |
| X-Wing decapsulation key (seed) | 32 bytes | X-Wing draft -11 |
| X-Wing ciphertext | 1120 bytes (ct_M 1088 then ct_X 32) | X-Wing draft -11 |
| X-Wing shared secret | 32 bytes | X-Wing draft -11 |
| ML-KEM-768 ek, dk, ct, ss | 1184, 2400, 1088, 32 bytes | `pq_primitives.md:20` |
| Braid header (ek_seed and hek) | 64 bytes | Braid spec §2.2; `protocol_prior_art.md:62` |
| Braid ek_vector, ct1, ct2 (ML-KEM-768) | 1152, 960, 128 bytes | Braid spec §2.2; `protocol_prior_art.md:62` |
| Braid MAC (HMAC-SHA-256) | 32 bytes | Braid spec recommends HMAC-SHA256; output equals HashLen, 32 octets for SHA-256 (RFC 5869 A.1); 64 bytes per epoch for two MACs, `protocol_prior_art.md:62` |
| Braid epoch | u64, big-endian, starts at 1 | Braid spec §2.2 and §2.6 |
| ML-KEM-1024 ek, dk, ct, ss | 1568, 3168, 1568, 32 bytes | `pq_primitives.md:21` |
| FrodoKEM-1344 pk, sk, ct, ss | 21520, 43088, 21696, 32 bytes | `pq_primitives.md:32` |
| FrodoKEM variant | FrodoKEM-1344-SHAKE | Decision (v0.3): avoids an AES-128 dependency in the KEM; the notes give one size row for FrodoKEM-1344 and label only the 640 row "AES/SHAKE" (`pq_primitives.md:30-32`), so equal sizes for the SHAKE variant are an inference listed in §15. |
| Ed25519 public key, signature | 32, 64 bytes | RFC 8032 §7 |
| ML-DSA-65 public key, signature | 1952, 3309 bytes | `pq_primitives.md:46` |
| AES-256-GCM-SIV key, nonce, tag | 32, 12, 16 bytes | RFC 8452 §6 (K_LEN 32, N_MIN = N_MAX = 12) and §5 (16-byte tag); review:55 |
| SHA-256 and HMAC-SHA-256 output | 32 bytes | RFC 5869 A.1 (PRK of 32 octets for SHA-256) |
| SHA3-256 output | 32 bytes | X-Wing draft -11 (shared secret is SHA3-256 output, 32 bytes) |
| HKDF-Expand maximum L | 8160 bytes (255 x 32) | RFC 5869 §2.3 |
| Frame overhead | 21 bytes = 1 type + 4 tag + 16 AEAD tag | R1, `docs/roadmap.md:30`; design:69 |
| Message keys per block | 32 | design:71 |
| Skipped-key window | 64 stored keys per contact | design:23 |
| Per-message tag | 4 bytes | design:72 |
| Chunk header | 6 bytes | Task 6 brief |
| Maximum k, chunk indices | 64; data 0 to k-1, parity k to 254 | Task 6 brief |
| Maximum object length | 16384 bytes | Task 6 brief |
| Chunk payload length | 32 to 249 bytes | Task 6 brief |
| Chunk budget per healing epoch | 20 chunks (planning loss 20%), 30 chunks (40% or bursty) | R7, `docs/roadmap.md:36`; design:125 |
| Healing cadence | one epoch per 200 DATA frames sent | design:84 |
| Optical secret | 32 bytes (256 bits) | design:61 |

Rejected for suite 1 (design:47): Classic McEliece, HAWK, SQIsign, MAYO, SNOVA, UOV, ML-KEM-512. HQC joins only in a later suite once its standard is published (design:65). A suite without FrodoKEM, if Task 7 removes it, is a different suite identifier, never a silent variant of suite 1 (review G10).

## §3 Label registry

Every key-derivation, hash-domain and MAC label used anywhere in this document is listed here exactly once. A label not in this table MUST NOT be used.

| Label | Used in | Purpose |
|---|---|---|
| `cairn/v1/fp/identity` | §5 | SHA-256 domain for the identity fingerprint |
| `cairn/v1/fp/card` | §5 | SHA-256 domain for the device fingerprint (hash of the radio card) |
| `cairn/v1/cert` | §5 | Signature domain for device certificates (Ed25519 and ML-DSA-65) |
| `cairn/v1/revoke` | §5 | SHA-256 domain for the per-device revocation hash |
| `cairn/v1/pair/rng` | §6 | HKDF info for the pairing randomness stream mixed with phone entropy |
| `cairn/v1/pair/transcript` | §6 | SHA-256 domain for the pairing transcript hash |
| `cairn/v1/pair/root` | §6 | Combiner label for the pairing root |
| `cairn/v1/pair/confirm-i` | §6 | HMAC domain for the initiator's confirmation code |
| `cairn/v1/pair/confirm-r` | §6 | HMAC domain for the responder's confirmation code |
| `cairn/v1/pair/sas-commit` | §6 | SHA-256 domain for the SAS commitment |
| `cairn/v1/pair/sas` | §6 | HKDF info for the short authentication string |
| `cairn/v1/session/classical-root` | §6, §9 | Expand: classical epoch 0 secret from the pairing root |
| `cairn/v1/session/braid-init` | §6, §10 | Expand: Braid authenticator initial secret from the pairing root |
| `cairn/v1/session/confirm-key` | §6 | Expand: confirmation MAC key from the pairing root |
| `cairn/v1/ratchet/step` | §9 | Combiner label for a classical ratchet step |
| `cairn/v1/ratchet/root` | §9 | Expand: classical root key of an epoch |
| `cairn/v1/chain/i2r` | §7, §9 | Expand: first block key of the i2r chain of an epoch |
| `cairn/v1/chain/r2i` | §7, §9 | Expand: first block key of the r2i chain of an epoch |
| `cairn/v1/chain/next` | §7 | Expand: next block key in a chain |
| `cairn/v1/msg` | §7 | Expand: per-message key, nonce and tag from a block key |
| `cairn/v1/resync/i2r` | §7, §9 | Expand: i2r resync key of an epoch |
| `cairn/v1/resync/r2i` | §7, §9 | Expand: r2i resync key of an epoch |
| `cairn/v1/resync/msg` | §7 | Expand: resync frame key, nonce and tag |
| `cairn/v1/braid_mlkem768_hmac-sha256` | §10 | Braid PROTOCOL_INFO; the Braid spec appends ":Authenticator Update", ":SCKA Key", ":ekheader" and ":ciphertext" |
| `cairn/v1/store/record` | §8 | AEAD associated-data domain for state store records |

## §4 Combiners

### §4.1 X-Wing, unchanged

Wherever ML-KEM-768 and X25519 are combined as one KEM, Cairn uses X-Wing as specified in draft-connolly-cfrg-xwing-kem-11: `XWing.GenerateKeyPair`, `XWing.Encapsulate`, `XWing.Decapsulate`, with the draft's combiner, its 6-byte label `5c2e2f2f5e5c`, its key and ciphertext orderings (ML-KEM part first) and its 32-byte seed decapsulation key. Cairn does not alter, re-label or re-order any part of it. The draft states that its combiner cannot be assumed secure with other KEMs (review O8); Cairn never feeds X-Wing anything other than ML-KEM-768 and X25519. X-Wing is used for device static keys (§5) and for the ephemeral-ephemeral exchange at pairing (§6). X-Wing omits the ML-KEM ciphertext from its own hash; wherever an X-Wing secret enters a Cairn key, the generic combiner below also takes the full X-Wing ciphertext and encapsulation key.

### §4.2 Generic combiner

Every other combination uses one construction:

```
Combine(label, suite, fp_I, fp_R, th, ctx, components) -> 32 bytes
  components = list of (name, ss, ct, pk), in the order the calling section lists them
  IKM = LP(label) || u8(suite) || LP(fp_I) || LP(fp_R) || LP(th) || LP(ctx)
        || u8(n) || for each component: LP(name) || LP(ss) || LP(ct) || LP(pk)
  PRK = HKDF-Extract(salt = 32 zero bytes, IKM)
  return HKDF-Expand(PRK, label, 32)
```

- `label` is a registered label (§3). `name` is an ASCII string (not a label) naming the component, for example `xwing-ee`. `n` is the number of components, 1 to 255.
- `ss` is the component's secret; `ct` and `pk` are its public ciphertext and public key, or the empty string where the component has none.
- `fp_I`, `fp_R` are the 32-byte device fingerprints in role order (§5). `th` is the pairing transcript hash (§6). `ctx` is the calling section's context bytes.
- The construction is concatenate-then-HKDF over every secret, every ciphertext and public key, both fingerprints, the suite, the transcript hash and a label, with every field length-prefixed. Its secrecy argument is that HMAC-SHA-256 with a fixed key acts as a random function of the whole input; no property is claimed here beyond what the model shows.
- Decision (v0.3): the salt is fixed zero and all inputs go into IKM, so the combiner has one input path and no ambiguity about which input is the "key"; the label appears twice (in IKM and as HKDF info) so that two calls with different labels and equal IKM cannot collide.
- Reject: `n = 0`; any `ss` of length 0; any length field exceeding 2^32 - 1.

## §5 Identity, device certificate and radio card

The **identity** is a certification key pair: Ed25519 plus ML-DSA-65. Its secret keys live only on the user's phone and never on a radio node (design:53). The identity signs a **device certificate** for each node. The **radio card** is the certificate without the identity keys and signatures; peers use it on air, and its hash is the device **fingerprint**. Sessions are per device (review G5, F10): two people with a phone and a node each pair node with node.

#### Frame: identity public key

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| suite | 1 | 0x01 |
| ed25519_pk | 32 | Ed25519 public key (§2) |
| mldsa65_pk | 1952 | ML-DSA-65 public key (§2) |

Total: 1986

`identity_fp = SHA-256("cairn/v1/fp/identity" || identity public key)`, 32 bytes.

#### Frame: radio card

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| suite | 1 | 0x01; bound into every key derived with this card |
| xwing_ek | 1216 | Device static X-Wing encapsulation key (ML-KEM-768 then X25519) |
| identity_fp | 32 | Fingerprint of the identity that certified this device |
| revocation_hash | 32 | SHA-256 of the label `cairn/v1/revoke` followed by a 32-byte preimage; the preimage is kept off the node |
| not_after | 8 | u64 Unix time in seconds after which the certificate is expired |

Total: 1290

`fp = SHA-256("cairn/v1/fp/card" || radio card)`, 32 bytes. The fingerprint is the only identifier of a device. It is derived from the keys, so no other identifier can be bound to a different key (threat model TM-4).

#### Frame: device certificate

| Field | Bytes | Description |
|---|---|---|
| card | 1290 | The radio card above |
| ed25519_pk | 32 | Identity Ed25519 public key |
| mldsa65_pk | 1952 | Identity ML-DSA-65 public key |
| issued_at | 8 | u64 Unix time in seconds |
| sig_ed25519 | 64 | Ed25519 signature over M |
| sig_mldsa65 | 3309 | ML-DSA-65 signature over M, empty context string |

Total: 6655

`M = "cairn/v1/cert" || card || ed25519_pk || mldsa65_pk || issued_at`. A certificate is valid only if all of the following hold, checked in this order: version and suite are 0x01; `identity_fp` equals the hash of the identity public key rebuilt from version 0x01, suite 0x01 and the two keys; the Ed25519 signature verifies; the ML-DSA-65 signature verifies (both must verify, design:45); `issued_at < not_after`. A failure rejects the certificate (§13 rows P-01 to P-04).

- **Expiry and clocks (review G1).** Radio nodes are assumed to have no trustworthy clock. Decision (v0.3): expiry is enforced by the phone, which has a clock, when it issues a certificate and when the user starts a pairing; a node never makes a security decision from its own clock. Cadences in §7, §9 and §10 count frames, not time.
- **Revocation (review F8).** The revocation hash is carried so that Phase 2 can define revocation; distribution and processing of a revocation are deferred (§15). Nothing in v0.3 reads `revocation_hash` except to include it in the fingerprint.
- **Device static key.** The node holds only its X-Wing 32-byte seed (§2) and its certificate. The seed is generated on the node (§6.5) after the RNG startup test, never in a factory image (threat model TM-1).
- **Multiple devices (review G5).** `identity_fp` lets a user interface group several devices of one person. Certified device lists are deferred (§15).
- Decision (v0.3): no medium-term cold-contact key is in the card, because that key rotates and would change the fingerprint; Phase 2 defines it as a separately signed object (§15).

## §6 Pairing

Pairing runs once, in person. Large objects move over a **pairing link** (USB, Bluetooth, or a relay through the two phones), which is treated as fully attacker-controlled. Authentication comes from an **optical secret** shown as a QR code by one phone and scanned by the other, and from two-way confirmation. The optical secret is never sent over LoRa and never over the pairing link (review F7: the earlier wording "never touches a radio" was wrong, because it crosses the phone-to-node link).

### §6.1 Roles, modes and the controller link

- **I** (initiator) is the device whose user starts pairing; **R** is the other. I's phone scans; R's phone displays. Decision (v0.3): fixing who displays keeps the transcript and the state machines single-path.
- **Mode `0x01` optical:** the optical secret is mixed into the root. Trust level shown: "optical".
- **Mode `0x02` sas:** no camera. A commit-then-reveal comparison string (SAS) authenticates the transcript (review G9). There is no optical secret, so R2's optical input is absent; the trust level shown is "sas" and is never upgraded except by a new optical pairing.
- **Controller link.** Each phone talks to its own node over USB (preferred) or over a Bluetooth LE bond made with numeric comparison, authenticated and encrypted (review F7). Decision (v0.3): the controller link carries only the pairing start message below and the user's confirm or cancel; the identity secret keys never cross it.

#### Frame: optical secret QR

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| purpose | 1 | 0x01 = Cairn pairing |
| os | 32 | Optical secret, 32 random bytes from R's phone |

Total: 34

Encoded as a QR code in byte mode. Decision (v0.3): no checksum field, because a wrong value makes the confirmation in §6.3 fail, which is the required outcome anyway.

#### Frame: controller pairing start

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| mode | 1 | 0x01 optical or 0x02 sas |
| os | 32 | The optical secret in optical mode; 32 zero bytes in sas mode |
| phone_entropy | 32 | 32 random bytes from the phone's RNG |

Total: 66

### §6.2 Flights

The four flights travel over the pairing link, each preceded by its length. Decision (v0.3): four flights, because I can encapsulate to R's static key only after it has R's certificate, and each side needs the other's confirmation; flight types 0x11 to 0x14 are fixed codes.

#### Frame: pairing link record

| Field | Bytes | Description |
|---|---|---|
| length | 4 | u32 length of the flight that follows |
| flight | 0 | variable: one flight below |

Total: 4

#### Frame: pairing flight 1 (I to R)

| Field | Bytes | Description |
|---|---|---|
| flight_type | 1 | 0x11 |
| mode | 1 | 0x01 or 0x02 |
| cert_I | 6655 | I's device certificate (§5) |
| epk_xw_I | 1216 | Ephemeral X-Wing encapsulation key |
| epk_1024_I | 1568 | Ephemeral ML-KEM-1024 encapsulation key |
| epk_frodo_I | 21520 | Ephemeral FrodoKEM-1344 public key |
| sas_commit | 32 | sas mode: SHA-256 of the label `cairn/v1/pair/sas-commit` followed by n_I (§6.3); optical mode: 32 zero bytes |

Total: 30993

#### Frame: pairing flight 2 (R to I)

| Field | Bytes | Description |
|---|---|---|
| flight_type | 1 | 0x12 |
| cert_R | 6655 | R's device certificate |
| ct_s_I | 1120 | `XWing.Encapsulate(I's static xwing_ek)` |
| ct_ee | 1120 | `XWing.Encapsulate(epk_xw_I)` |
| ct_1024 | 1568 | ML-KEM-1024 encapsulation to `epk_1024_I` |
| ct_frodo | 21696 | FrodoKEM-1344 encapsulation to `epk_frodo_I` |
| rk0_R | 32 | R's initial classical ratchet public key X_0 (§9) |
| n_R | 32 | sas mode: 32 random bytes; optical mode: 32 zero bytes |

Total: 32224

#### Frame: pairing flight 3 (I to R)

| Field | Bytes | Description |
|---|---|---|
| flight_type | 1 | 0x13 |
| ct_s_R | 1120 | `XWing.Encapsulate(R's static xwing_ek)` |
| n_I | 32 | sas mode: the value committed in flight 1; optical mode: 32 zero bytes |
| conf_I | 32 | Confirmation code of I (§6.3) |

Total: 1185

#### Frame: pairing flight 4 (R to I)

| Field | Bytes | Description |
|---|---|---|
| flight_type | 1 | 0x14 |
| conf_R | 32 | Confirmation code of R (§6.3) |

Total: 33

All KEMs at pairing other than the device static keys are **ephemeral**: generated for this pairing and erased when it ends (review G10). Decision (v0.3): mutual authentication is by encapsulation to each other's static X-Wing key (KEM authentication as in Rosenpass and PQNoise, design:31), and the static-static X25519 exchange is omitted because X-Wing exposes its X25519 key only through encapsulation.

### §6.3 Transcript, root and confirmation

```
th = SHA-256("cairn/v1/pair/transcript" || LP(flight1) || LP(flight2) || LP(flight3_head))
  flight3_head = flight 3 without conf_I (flight_type || ct_s_R || n_I)

components (in this order):
  ("os",        os,        "",       "")            optical mode only
  ("xwing-s-r", ss_s_R,    ct_s_R,   xwing_ek of R)  I encapsulated to R's static key
  ("xwing-s-i", ss_s_I,    ct_s_I,   xwing_ek of I)  R encapsulated to I's static key
  ("xwing-ee",  ss_ee,     ct_ee,    epk_xw_I)
  ("mlkem1024", ss_1024,   ct_1024,  epk_1024_I)
  ("frodo1344", ss_frodo,  ct_frodo, epk_frodo_I)

RK0 = Combine("cairn/v1/pair/root", 0x01, fp_I, fp_R, th, ctx = u8(mode), components)

K_conf = Expand(RK0, "cairn/v1/session/confirm-key", 32)
conf_I = HMAC(K_conf, "cairn/v1/pair/confirm-i" || th)
conf_R = HMAC(K_conf, "cairn/v1/pair/confirm-r" || th)
S_0    = Expand(RK0, "cairn/v1/session/classical-root", 32)   (§9)
B_init = Expand(RK0, "cairn/v1/session/braid-init", 32)       (§10)
```

Decision (v0.3): the transcript hash covers every flight byte except the confirmation code itself; the component order follows the flights; confirmation is an HMAC under a key separate from the session keys, with a different label per role so that a reflected code fails.

After deriving `K_conf`, `S_0` and `B_init`, both devices erase `RK0`, every pairing shared secret, every ephemeral secret key and `os`. `K_conf` is erased when the pairing reaches Done or Failed. Confirmation codes are compared in constant time.

**SAS (sas mode only).** After flight 3, both devices compute `sas = u32(Expand(HKDF-Extract(salt = th, IKM = n_I || n_R), "cairn/v1/pair/sas", 4)) mod 1000000`, shown as six decimal digits with leading zeros. I checks nothing extra; R checks `SHA-256("cairn/v1/pair/sas-commit" || n_I) == sas_commit` before showing it. Decision (v0.3): six digits with commit-then-reveal, so a man in the middle gets one guess per pairing attempt at probability 10^-6, and the commitment stops it from grinding n_I after seeing n_R.

**Wording (review O1).** Recovering RK0 needs the optical secret and the X-Wing (static and ephemeral), ML-KEM-1024 and FrodoKEM-1344 secrets. A quantum attacker therefore needs the optical secret and breaks of both lattice families used (ML-KEM and FrodoKEM, related assumptions), or access to an endpoint. Endpoint compromise and RNG failure bypass all of it.

### §6.4 State machines

Events: `START` (controller pairing start received), `F1`..`F4` (a flight of that type received and parsed to its exact length), `BAD` (anything else on the pairing link: wrong type, wrong length, out-of-order flight), `CANCEL` (user cancels, or the phone's 60-second timer for the next flight expires; Decision (v0.3): the phone owns the timer because the node has no clock), `SAS_OK` / `SAS_NO` (user confirms or rejects the six digits on that device).

Initiator I:

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Idle | START | RNG startup test passed (§6.5) | Generate ephemerals; send flight 1 | WaitF2 |
| Idle | START | RNG test failed | Show error | Failed |
| Idle | F1, F2, F3, F4, BAD, SAS_OK, SAS_NO | none | Reject | Idle |
| Idle | CANCEL | none | None | Idle |
| WaitF2 | F2 | cert_R valid (§5); cert_R's xwing_ek differs from I's own; all decapsulations and encapsulations succeed | Compute th, RK0, conf_I; send flight 3 | WaitF4 |
| WaitF2 | F2 | any guard fails | Erase all pairing secrets; show error | Failed |
| WaitF2 | F1, F3, F4, BAD | none | Erase; show error | Failed |
| WaitF2 | SAS_OK, SAS_NO | none | Reject | WaitF2 |
| WaitF2 | START, CANCEL | none | Erase | Failed |
| WaitF4 | F4 | conf_R equals expected; mode optical | Save session (trust "optical"); erase K_conf | Done |
| WaitF4 | F4 | conf_R equals expected; mode sas | Show six digits | WaitSas |
| WaitF4 | F4 | conf_R differs | Erase; show "pairing failed" | Failed |
| WaitF4 | F1, F2, F3, BAD, START, CANCEL | none | Erase; show error | Failed |
| WaitF4 | SAS_OK, SAS_NO | none | Reject | WaitF4 |
| WaitSas | SAS_OK | none | Save session (trust "sas"); erase K_conf | Done |
| WaitSas | SAS_NO, CANCEL | none | Erase; show "pairing failed" | Failed |
| WaitSas | F1, F2, F3, F4, BAD, START | none | Erase; show error | Failed |
| Done | any | none | Reject on the pairing link; the session now runs §7 | Done |
| Failed | any | none | Reject; a new pairing starts from Idle with fresh values | Failed |

Responder R:

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Idle | START | RNG startup test passed | Store mode, os, phone entropy | WaitF1 |
| Idle | START | RNG test failed | Show error | Failed |
| Idle | F1, F2, F3, F4, BAD, SAS_OK, SAS_NO | none | Reject | Idle |
| Idle | CANCEL | none | None | Idle |
| WaitF1 | F1 | mode equals controller mode; cert_I valid; cert_I's xwing_ek differs from R's own; in optical mode sas_commit is all zero | Encapsulate; generate rk0_R and n_R; send flight 2 | WaitF3 |
| WaitF1 | F1 | any guard fails | Erase; show error | Failed |
| WaitF1 | F2, F3, F4, BAD, START, CANCEL | none | Erase | Failed |
| WaitF1 | SAS_OK, SAS_NO | none | Reject | WaitF1 |
| WaitF3 | F3 | decapsulation succeeds; conf_I equals expected; in sas mode the commitment opens; in optical mode n_I is all zero | Send flight 4; optical: save session (trust "optical"), erase K_conf | optical: Done; sas: WaitSas |
| WaitF3 | F3 | any guard fails | Erase; show "pairing failed" | Failed |
| WaitF3 | F1, F2, F4, BAD, START, CANCEL | none | Erase | Failed |
| WaitF3 | SAS_OK, SAS_NO | none | Reject | WaitF3 |
| WaitSas | SAS_OK | none | Save session (trust "sas"); erase K_conf | Done |
| WaitSas | SAS_NO, CANCEL | none | Erase; show "pairing failed" | Failed |
| WaitSas | F1, F2, F3, F4, BAD, START | none | Erase; show error | Failed |
| Done | any | none | Reject on the pairing link | Done |
| Failed | any | none | Reject | Failed |

R saves its session after verifying conf_I and before I has verified conf_R. If flight 4 is lost, R holds a session with the genuine I (conf_I proves I derived the same RK0) and I shows "pairing failed"; both users then see different results and pair again. Decision (v0.3): the user interface on both phones must show success before either user treats the pairing as done.

**Re-keying in person.** Running §6 again between the same two devices produces a new session. It replaces the old session only when the new pairing reaches Done on that device and the user confirms the replacement; the old session's state is then erased (§8). No frame on air can replace a session (threat model TM-2).

### §6.5 Randomness (review G12)

- At every boot the node runs a startup test on its hardware RNG and a continuous test on every draw. Decision (v0.3): the exact test parameters are a Phase 3 choice made from the ESP32-S3 documentation, which is not in the research notes (listed in §15); the behaviour is fixed here: any failure blocks key generation, pairing, ratchet proposals (§9) and Braid key generation (§10), and is shown to the user. Messaging under existing keys continues, because it draws no randomness.
- Pairing randomness mixes the phone's entropy: `PRK_rng = HKDF-Extract(salt = phone_entropy, IKM = 32 bytes from the node RNG)`, and the i-th value drawn during this pairing is `Expand(PRK_rng, "cairn/v1/pair/rng" || u32(i), L_i)`, with values drawn in the order: X-Wing ephemeral seed, ML-KEM-1024 key generation, FrodoKEM key generation, then each encapsulation in the order of the flight fields, then n_R or n_I. Decision (v0.3): a fixed draw order makes pairing reproducible from test vectors.
- A device refuses to pair with a certificate whose `xwing_ek` equals its own, and refuses a peer key found on a known-bad list shipped with the firmware (threat model TM-1).

### §6.6 Properties for the model

All roles honest unless stated; "secret" means not derivable by the attacker.

- **P1.** In optical mode, RK0 is secret when the attacker holds every key-exchange secret of the pairing (both static X-Wing seeds, all X25519 and ML-KEM and FrodoKEM secrets) and all flights, but not `os`.
- **P2a.** RK0 is secret when the attacker holds `os` and every key-exchange secret except the X25519 secrets (the X25519 halves of all three X-Wing exchanges).
- **P2b.** RK0 is secret when the attacker holds `os` and every key-exchange secret except the ML-KEM secrets (the ML-KEM-768 halves of the X-Wing exchanges and ML-KEM-1024).
- **P2c.** RK0 is secret when the attacker holds `os` and every key-exchange secret except the FrodoKEM-1344 secret. (Dropped if Task 7 removes FrodoKEM; see §15.)
- **P3.** If I reaches Done, then R reached WaitSas or Done with the same `th`, the same `fp_I` and `fp_R`, the same mode and the same RK0, and each Done of I corresponds to exactly one such run of R (injective agreement); the same holds with I and R exchanged, with R's Done corresponding to I having sent flight 3.

## §7 Messages

### §7.1 Frame

#### Frame: message

| Field | Bytes | Description |
|---|---|---|
| type | 1 | Frame type, table below; sent in clear and authenticated as associated data |
| tag | 4 | Per-message tag; sent in clear and authenticated as associated data |
| ciphertext | 0 | variable: AES-256-GCM-SIV encryption of the type's plaintext |
| aead_tag | 16 | AES-256-GCM-SIV authentication tag |

Total: 21

`AAD = type || tag`. The frame carries no counter, epoch, session identifier or address (review O3). The receiver finds contact, epoch and position by looking the tag up (§7.4).

#### Frame types

All other type values are rejected (§13 M-02). Decision (v0.3): five types with fixed codes; control content (ratchet proposals, chunks, acknowledgements) is told apart by the authenticated type byte rather than by an extra byte inside the plaintext, which keeps R1's 21 bytes.

| Type | Name | Key source | Plaintext |
|---|---|---|---|
| 0x01 | DATA | message chain | user message body, 1 byte or more |
| 0x02 | DATA_RK | message chain | ratchet proposal (§9) then user body, 0 bytes or more |
| 0x03 | CHUNK | message chain | chunk header and payload (§11) |
| 0x04 | ACK | message chain | object acknowledgement (§10) |
| 0x05 | RESYNC | resync chain | resync position (§7.6) |

#### Frame: DATA plaintext

| Field | Bytes | Description |
|---|---|---|
| body | 0 | variable: user message, at least 1 byte; at most the carrier's frame limit minus 21 (§12) |

Total: 0

#### Frame: DATA_RK plaintext

| Field | Bytes | Description |
|---|---|---|
| ratchet_pk | 32 | The sender's proposed X25519 ratchet public key X_(c+1) (§9) |
| absorb | 1 | 0x00 or 0x01 (§9) |
| body | 0 | variable: user message, may be empty |

Total: 33

#### Frame: ACK plaintext

| Field | Bytes | Description |
|---|---|---|
| object_id | 2 | u16 object identifier of a completed object (§10, §11) |

Total: 2

#### Frame: RESYNC plaintext

| Field | Bytes | Description |
|---|---|---|
| epoch | 4 | u32 classical epoch of the sender's current sending chain |
| block | 4 | u32 block index j of the next frame the sender will send in that chain |

Total: 8

### §7.2 Key schedule

Each classical epoch c (§9) gives each direction d a chain key `CK_d,c` and a resync key `RSK_d,c`. A chain is a hash chain of block keys; each block key gives 32 message entries (review F3).

```
BK_0      = CK_d,c
BK_(j+1)  = Expand(BK_j, "cairn/v1/chain/next", 32)
entry(j,i) = Expand(BK_j, "cairn/v1/msg" || u8(i), 48)       i = 0..31
```

#### Frame: message entry

| Field | Bytes | Description |
|---|---|---|
| key | 32 | AES-256-GCM-SIV key, bytes 0 to 31 of the entry |
| nonce | 12 | Nonce, bytes 32 to 43 |
| tag | 4 | Per-message tag, bytes 44 to 47 |

Total: 48

- The message counter is `n = 32 j + i`. It is never sent. Its maximum per chain is `2^24 - 1` (block index `j < 2^19`). Decision (v0.3): 2^24 follows the design's 3-byte counter bound (review N3); reaching it is handled in §9.
- **Erasure inside a block (R3).** On entering block j, a party derives all 32 entries of block j and `BK_(j+1)`, then erases `BK_j`. Each entry is erased when used. Decision (v0.3): this prevents a captured block key from re-deriving entries already used, which a lazily derived block would allow.
- Each entry is used for at most one frame. With a fresh key per frame, AES-GCM-SIV's nonce-misuse resistance matters only if state is rolled back, which §8 forbids (review N5). Decision (v0.3): the nonce is derived rather than random, so no randomness is needed to send.

### §7.3 Sending

1. If the session is Halted (§10, §13), refuse to send.
2. Take the next unused entry `(j, i)` of the current sending chain (§9 says which epoch). If `i = 0` this enters a new block: derive the block as in §7.2, and first write `send_lease = j + 1` to the store (§7.5).
3. Build the plaintext for the type; `frame = type || tag || AEAD-Seal(key, nonce, type || tag, plaintext)`.
4. Erase the entry, advance the position, and commit the state store (§8). Only after the commit succeeds, hand the frame to the carrier. Decision (v0.3): commit before transmit, so a power loss can skip a counter but never reuse one (R5).

### §7.4 Receiving

1. If the frame is shorter than 21 bytes, reject (M-01).
2. If `type` is not 0x01 to 0x05, reject (M-02).
3. Look up `tag` in the tag table: the union, over all contacts, of the tags of every held entry (live chains, look-ahead and skipped) and every held resync entry. No match: reject silently (M-03). This is the common case for frames meant for others.
4. Try `AEAD-Open` with each matching entry, at most 4 candidates in table order. Decision (v0.3): 4 bounds the work an unlucky collision or an attacker's guessed tag can cause per frame. If none opens, reject (M-04) and keep the entries, because a corrupted copy must not destroy the key for the genuine frame.
5. If the key source does not fit the type (a RESYNC type opened with a message entry, or another type with a resync entry), drop (M-05).
6. Validate the plaintext for its type (lengths, §9 proposal rules, §10 object rules, §11 chunk header). Failure: drop (M-06 and §13), erase the entry.
7. Erase the entry, update chain windows (§7.5), update §9 and §10 state, and commit the state store (§8). Only after the commit succeeds, deliver the body to the user. Decision (v0.3): commit before deliver, so a power loss cannot make a frame acceptable twice (R5, M2).

Tags are pseudorandom 4-byte values. They are not guaranteed distinct; step 4 handles collisions. A replayed frame finds no tag because its entry has been erased.

### §7.5 Windows, skipped keys, counter lease

- **Look-ahead.** For each live receive chain the receiver holds the unused entries of its current block b (initially 0) and of block b+1, and `BK_(b+2)`. When it accepts a frame from block b+1, it sets `b := b+1`, derives the new block b+1 from the held block key, erases that block key and holds the next. Recognition therefore reaches 33 to 64 positions ahead. Decision (v0.3): two blocks of look-ahead cover one lease skip (at most 31 counters) plus a run of lost frames, and keep the tag table at most 64 entries per live chain.
- **Skipped keys.** Unused entries of blocks below b are skipped keys. A contact holds at most 64 skipped entries across all its live and retained chains (design:23); when a 65th would be kept, the entry with the lowest counter in the oldest epoch is erased. Decision (v0.3): oldest-first eviction keeps the most likely late arrivals.
- **Jump cap.** A receiver never derives more than one block ahead of b except through a RESYNC frame (§7.6). An unauthenticated frame can therefore cost at most 4 AEAD trials and no hashing (review F3 CPU denial of service).
- **Counter lease.** `send_lease` is the first block not yet entered. On boot, a sender resumes at block `send_lease` of each sending chain, skipping the rest of the block it was in, and sends a RESYNC first (§7.6). This keeps the design's lease (design:73) as a second barrier; because §7.3 commits before every transmission, the lease costs at most 31 skipped counters per reboot.
- **Retention across epochs (review G3).** When a new classical epoch's receive chain accepts its first frame, the previous epoch's receive chain is retained until 64 frames have been accepted in the new epoch, or until a further epoch begins, whichever is first; its unused entries count toward the 64 skipped-key cap. Decision (v0.3): one retained epoch covers store-and-forward reordering across a single ratchet step; each retained epoch is a stated exception to forward secrecy (threat model).

### §7.6 Resync (review F3)

```
resync_entry(r) = Expand(RSK_d,c, "cairn/v1/resync/msg" || u16(r), 48)   same layout as a message entry
```

- The sender keeps a resync index r per sending chain, starting at 0, and uses entry r for its next RESYNC, then increments r. The receiver holds tags for entries `r_next` to `r_next + 15`. Decision (v0.3): a window of 16 survives 15 consecutive lost RESYNC frames.
- **When to send.** After every boot, once per live sending chain, before the first other frame; and once after each run of 32 consecutive frames sent in a chain with no authenticated frame received from the peer since the run began. Decision (v0.3): 32 matches the block, so a resync goes out before the sender can leave the receiver's window.
- **On receipt** of an authenticated RESYNC (epoch c', block j'): if c' is not a live receive epoch, drop (M-07). If `j' <= b + 1`, accept and do nothing else (idempotent; replays are harmless). If `j' > b + 1` and `j' < 2^19`, set `b := j'` by walking the block chain (one Expand per block), derive blocks j' and j'+1, and treat the unused entries of the old blocks b and b+1 as skipped keys. Set `r_next` to the index after the one that matched.
- If more than 15 consecutive RESYNC frames are lost, the receive chain cannot recover on air; the user must re-key in person (§6). This is stated as a limit, not hidden.

### §7.7 Properties for the model

- **M1 (forward secrecy, R3).** Take a frame accepted by the receiver. If both parties' full states are revealed at a time after the sender sent it and the receiver accepted it, the message entry `(key, nonce, tag)` of that frame stays secret. Exceptions the model must not count against M1, because they are stated: entries still held as skipped keys or look-ahead, and chains of a retained epoch.
- **M2 (authentication and no replay, R5, R9).** If a party delivers a body from a frame it accepted under session s, direction d, classical epoch c and counter n, then the peer in session s sent exactly that type, tag and plaintext at (d, c, n), and the party delivers at most one body for (s, d, c, n).

## §8 State store and erasure

ESP32 flash marks deleted data as erased without destroying it (review F1). All session state (chains, entries, ratchet keys, Braid state, windows, leases) is therefore stored only encrypted under a **wrapping key** that is replaced on every commit and destroyed in a region the firmware really erases.

#### Frame: state record

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| generation | 8 | u64, increases by 1 on every commit |
| slot | 1 | 0 or 1, equals generation mod 2 |
| nonce | 12 | Random |
| ciphertext | 0 | variable: AES-256-GCM-SIV of the serialized state |
| aead_tag | 16 | Authentication tag |

Total: 38

`AAD = "cairn/v1/store/record" || version || generation || slot`; key = the wrapping key of that generation.

#### Frame: wrap key slot

| Field | Bytes | Description |
|---|---|---|
| generation | 8 | u64 generation this key encrypts |
| wrap_key | 32 | AES-256-GCM-SIV key, fresh from the RNG |

Total: 40

**Commit procedure for generation g+1** (the store holds generation g):

1. Draw a new wrapping key; write its slot into the key region, into a location that holds no live key.
2. Write the state record for g+1 into record slot `(g+1) mod 2`.
3. Destroy the key slot of generation g.

Decision (v0.3): two record slots and write-new-key, write-record, destroy-old-key in that order, so every power-loss point leaves one loadable generation. On boot, the node loads the highest generation for which both a key slot and a record exist and the record opens. A power loss between any two steps leaves either generation g or g+1 loadable. After step 3, the record of generation g is ciphertext under a destroyed key.

- **Destroying a key slot.** The key region is a raw flash region managed by the application, not NVS. Destroy is either an explicit sector erase of the slot's sector, or programming every byte of the slot to zero where the flash and its encryption mode permit writing over programmed cells. Which applies on the ESP32-S3 with flash encryption is unverified (§15). The rule is fixed: after Destroy, no copy of the key may be recoverable from a full flash dump (R10, Phase 3).
- **No restore and no rollback (review G4).** Ratchet state is never written to backups, never exported, and never restored from an older copy. A node that finds no loadable generation marks each affected session "lost" and requires re-keying in person (§6). Decision (v0.3): a recovered session beside the paired one, as the design proposes, needs cold contact, which is Phase 2; until then the only recovery is in person.
- **Memory (review G6).** There is no stock of pre-shared PQ keys. Per contact the store holds at most: one Braid decapsulation key (2400 bytes, §2) or encapsulation secret, up to two reassembly buffers (§11), the entries of §7.5 (48 bytes each), and the ratchet keys. Measured sizes for 64 contacts are a Phase 3 deliverable (§15).
- **Wear (review N3).** One commit per frame sent or accepted, plus one key-slot destroy per commit. Flash endurance is not in the research notes; it is measured in Phase 3 (§15).

## §9 Classical ratchet

The classical ratchet adds a fresh X25519 secret per step and, at chosen steps, absorbs a confirmed post-quantum key from the Braid (§10). Steps are numbered by a **classical epoch** c (u32, starting at 0), kept in state and never sent. Each epoch gives separate chains for the two directions.

### §9.1 Keys and derivations

- Epoch 0: `S_0` from §6.3. R holds `x_0`, the secret of `X_0 = rk0_R` sent in flight 2.
- The **turn** to propose epoch c+1 belongs to I when c is even and to R when c is odd. Only the turn holder may propose, so two proposals for the same epoch cannot exist (review F4).
- A proposal for c+1 carries `X_(c+1)`, a fresh X25519 public key, and `absorb`.

```
dh_(c+1) = X25519(x_(c+1), X_c)            proposer;  receiver computes X25519(x_c, X_(c+1))
S_(c+1)  = Combine("cairn/v1/ratchet/step", 0x01, fp_I, fp_R, th,
                   ctx = u32(c+1) || u64(e_abs),
                   components = [ ("root",   RK_c,     "",       ""   ),
                                  ("x25519", dh_(c+1), X_(c+1),  X_c  ),
                                  ("braid",  K_pq(e_abs), "",    ""   )  only if absorb = 0x01 ])
  e_abs = the Braid epoch of the absorbed key, or 0 if absorb = 0x00

from any epoch secret S_c (c >= 0):
  RK_c     = Expand(S_c, "cairn/v1/ratchet/root", 32)
  CK_i2r,c = Expand(S_c, "cairn/v1/chain/i2r", 32)
  CK_r2i,c = Expand(S_c, "cairn/v1/chain/r2i", 32)
  RSK_i2r,c = Expand(S_c, "cairn/v1/resync/i2r", 32)
  RSK_r2i,c = Expand(S_c, "cairn/v1/resync/r2i", 32)
```

`S_c` is erased once these five values are derived. `th`, `fp_I`, `fp_R` are the session's pairing values, kept for the session's life (they are public). A dh output of 32 zero bytes rejects the proposal (§13 R-03).

**Absorption.** Both parties keep an ordered queue of Braid output keys not yet absorbed. `absorb = 0x01` means "absorb the oldest key in the queue". The proposer sets it only if that key is **confirmed** for the proposer (§10.4). The receiver must hold that key (confirmed or not); otherwise the proposal is invalid. Decision (v0.3): one flag byte instead of an epoch number works because keys are absorbed strictly in order inside totally ordered steps, so "oldest unabsorbed" names the same key on both sides.

**Cadence (review G1).** The turn holder starts a proposal with its next DATA frame when either (a) it has sent 32 frames in its current sending epoch, or (b) its oldest unabsorbed Braid key is confirmed. Decision (v0.3): (a) bounds the 33 extra bytes to frames sent while a proposal is unanswered, and (b) makes post-quantum healing take effect at the first opportunity.

**Repetition (review F2).** The proposer repeats the same proposal (same `X_(c+1)`, same `absorb`) in every DATA frame, as DATA_RK, until it receives a frame under epoch c+1. The proposer keeps sending under epoch c until then, so the peer can always read it. It computes `S_(c+1)` when it makes the proposal, so it can already recognize the peer's epoch c+1 frames.

### §9.2 State machine

Per party. `cs` is the epoch of its sending chain. Receive chains for the peer's direction are held for every epoch from the retained one (§7.5) to the newest computed. "Frame under c" means a frame whose tag matched an entry of the peer's chain of epoch c. Events: `SEND` (user sends a message), `RX_D(c)` (DATA, CHUNK, ACK or RESYNC accepted under c), `RX_P(c, X, a)` (DATA_RK accepted under c with key X and absorb a), `LIMIT` (sending chain reaches counter 2^24 - 1).

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Wait (cs = c, peer's turn) | SEND | none | Send DATA under c | Wait |
| Wait | RX_D(c) or RX_D(c-1) | none | Deliver per type | Wait |
| Wait | RX_P(c, X, a) | a in {0,1}; if a = 1 the queue is non-empty; X25519(x_c, X) is not all zero | Compute S_(c+1); store X_(c+1) = X; erase x_c; if a = 1 pop the queue; cs := c+1; deliver body | Turn |
| Wait | RX_P(c, X, a) | any guard fails | Drop; halt the session (§13 R-02, R-03) | Halted |
| Wait | RX_P(c-1, X, a) | none (this party proposed c, so the peer has no proposal to send under c-1) | Drop; halt (§13 R-01) | Halted |
| Wait | LIMIT | none | Refuse to send; show "waiting for peer" | Wait |
| Turn (cs = c, own turn, no proposal) | SEND | cadence (§9.1) not met, or RNG test failed | Send DATA under c | Turn |
| Turn | SEND | cadence met and RNG test passed | Generate x_(c+1); fix absorb; compute S_(c+1) and all epoch c+1 chains; send DATA_RK under c | Proposing |
| Turn | RX_D(c) or RX_D(c-1) | none | Deliver per type | Turn |
| Turn | RX_P(c-1, X, a) | X equals the stored X_c and a equals its absorb | Deliver body; no ratchet change | Turn |
| Turn | RX_P(c-1, X, a) | otherwise | Drop; halt | Halted |
| Turn | RX_P(c, X, a) | none (the peer may not propose on our turn) | Drop; halt | Halted |
| Turn | LIMIT | none | Treat cadence as met at the next SEND | Turn |
| Proposing (cs = c, pending c+1) | SEND | none | Send DATA_RK with the same proposal under c | Proposing |
| Proposing | RX_D(c+1) | none | cs := c+1; deliver per type | Wait |
| Proposing | RX_P(c+1, X, a) | none | cs := c+1; then apply the Wait row for RX_P(c+1, X, a) | Turn or Halted |
| Proposing | RX_D(c) or RX_D(c-1) | none | Deliver per type | Proposing |
| Proposing | RX_P(c, X, a) or RX_P(c-1, X, a) | RX_P(c-1) with X equal to the stored X_c and the same absorb | Deliver body | Proposing |
| Proposing | RX_P(c, X, a) or RX_P(c-1, X, a) | otherwise | Drop; halt | Halted |
| Proposing | LIMIT | none | Refuse to send; show "waiting for peer" | Proposing |
| Halted | any | none | Reject; show "re-pair in person" | Halted |

A party's own secret `x_(c+1)` is kept until it receives the proposal for c+2, which needs it, and is then erased. Frames under epochs that are neither live nor retained have no tags and are rejected at §7.4 step 3.

Decision (v0.3): an authentic but invalid proposal halts the session instead of being skipped, because only a party holding the session keys can produce it, and that is either a bug or an attacker with a state copy (fail closed, D6).

## §10 ML-KEM Braid

Cairn adopts the ML-KEM Braid of Signal's sparse post-quantum ratchet as specified (fetched 2026-11-17; design:82; review B1): a fresh ML-KEM-768 key each epoch, the incremental ML-KEM functions `KeyGen`, `Encaps1`, `Encaps2`, `Decaps`, the authenticator with `KDF_AUTH`, `KDF_OK`, `MacHdr`, `VfyHdr`, `MacCt`, `VfyCt`, and the state names and transitions 1 to 13 of the Braid specification. Cairn changes only what the Braid leaves to the implementer: the parameter strings, the transport of its messages, and what the higher-level protocol does with output keys. Signal's code is not used (AGPL-3.0, `docs/roadmap.md:52`).

### §10.1 Parameters

- `PROTOCOL_INFO = "cairn/v1/braid_mlkem768_hmac-sha256"`. The Braid spec defines PROTOCOL_INFO as protocol identifier, KEM name and MAC name joined by `_`, and leaves the strings to the implementer.
- KEM ML-KEM-768 (incremental form); MAC HMAC-SHA-256, MAC_SIZE 32; epoch u64 big-endian (§2).
- Initialisation: I runs `InitAlice` and R runs `InitBob`, both with epoch 1 and shared secret `B_init` (§6.3). Decision (v0.3): I is the first ek sender; roles then alternate every epoch as the Braid specifies.
- Epoch wrap: the epoch is u64; Cairn halts the session before it would wrap (Braid spec §3.8).

### §10.2 Objects

The Braid's four transmitted values travel as four chunked objects (§11).

#### Frame: Braid HDR object

| Field | Bytes | Description |
|---|---|---|
| header | 64 | ek_seed (32 bytes) then hek (32 bytes), where hek is SHA3-256 of ek_seed followed by ek_vector, as the Braid defines |
| mac | 32 | MacHdr(epoch, header) |

Total: 96

#### Frame: Braid EK object

| Field | Bytes | Description |
|---|---|---|
| ek_vector | 1152 | ML-KEM-768 ek vector |

Total: 1152

#### Frame: Braid CT1 object

| Field | Bytes | Description |
|---|---|---|
| ct1 | 960 | First ciphertext part from Encaps1 |

Total: 960

#### Frame: Braid CT2 object

| Field | Bytes | Description |
|---|---|---|
| ct2 | 128 | Second ciphertext part from Encaps2 |
| mac | 32 | MacCt(epoch, ct1 followed by ct2), as the Braid defines |

Total: 160

One epoch moves 96 + 1152 + 960 + 160 = 2368 bytes (design:82).

**Object identifier.** `object_id = (epoch mod 2^14) * 4 + kind`, with kind 0 HDR, 1 EK, 2 CT1, 3 CT2. Decision (v0.3): only epochs e and e-1 are ever live, so 14 epoch bits are unambiguous, and the identifier fits the fixed 2-byte chunk header field.

**Mapping to Braid messages.** A Braid `Hdr`, `Ek`, `Ct1` or `Ct2` message is a CHUNK frame of the corresponding object. The Braid's acknowledgements are ACK frames: `EkCt1Ack` is an ACK of CT1(e) (the ek sender keeps sending EK chunks alongside); the Braid's "message from epoch + 1" that ends transition 13 is an ACK of CT2(e). Receiving the first CT1(e) chunk is transition 2's "Ct1 message". Decision (v0.3): Cairn's chunker replaces the Braid's encoder because the chunk header is fixed by Task 6; the Braid spec allows other encoders (its §3.6).

### §10.3 State machine

Events: `SLOT` (the scheduler offers a chunk transmission and the epoch's chunk allowance is not used up, §10.5), `DUE` (cadence met: 200 DATA frames sent since this party's last completed epoch, or the user asks for healing), `C(K,e)` / `C*(K,e)` (an accepted CHUNK of object K of epoch e that does not / does complete the object), `A(K,e)` (an accepted ACK of object K of epoch e), `ABS(e)` (the peer's accepted proposal absorbs K_pq(e), §9). "Other" in a row means every event of this list not given its own row for that state, including chunks and ACKs of any epoch other than e and e-1. "Drop" means the frame was authentic; its entry is consumed and its content discarded (§13 B-01).

Ek-sending role (Alice in the Braid; I in odd epochs, R in even epochs):

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| KeysUnsampled | DUE | RNG test passed | Braid transition 1: KeyGen; HDR object = header and MacHdr; start emitting HDR(e) | KeysSampled |
| KeysUnsampled | DUE | RNG test failed | Show error | KeysUnsampled |
| KeysUnsampled | Other | none | Drop (includes repeated ACK(CT2,e-1), which this party sent as ek receiver of epoch e-1) | KeysUnsampled |
| KeysSampled | SLOT | none | Send next HDR(e) chunk | KeysSampled |
| KeysSampled | C(CT1,e) | none | Transition 2: buffer; stop HDR, start emitting EK(e) | HeaderSent |
| KeysSampled | C*(CT1,e) | none | Transition 2 then 3: store ct1; send ACK(CT1,e); start EK(e) | Ct1Received |
| KeysSampled | Other | none | Drop | KeysSampled |
| HeaderSent | SLOT | none | Send next EK(e) chunk | HeaderSent |
| HeaderSent | C(CT1,e) | none | Buffer | HeaderSent |
| HeaderSent | C*(CT1,e) | none | Transition 3: store ct1; send ACK(CT1,e) | Ct1Received |
| HeaderSent | Other | none | Drop | HeaderSent |
| Ct1Received | SLOT | none | Send next EK(e) chunk | Ct1Received |
| Ct1Received | C or C* of CT1(e) | none | Send ACK(CT1,e) again | Ct1Received |
| Ct1Received | C(CT2,e) | none | Transition 4: buffer; stop EK | EkSentCt1Received |
| Ct1Received | C*(CT2,e) | none | Transition 4 then the C*(CT2,e) row of EkSentCt1Received | NoHeaderReceived or Halted |
| Ct1Received | Other | none | Drop | Ct1Received |
| EkSentCt1Received | C(CT2,e) | none | Buffer | EkSentCt1Received |
| EkSentCt1Received | C*(CT2,e) | VfyCt passes on the updated authenticator | Transition 5: Decaps; K = KDF_OK(ss, e); Update(e, K); VfyCt; append K_pq(e) = K to the absorb queue, confirmed; erase dk; send ACK(CT2,e); e := e+1 | NoHeaderReceived |
| EkSentCt1Received | C*(CT2,e) | VfyCt fails | Discard the updated authenticator; drop | Halted |
| EkSentCt1Received | Other | none | Drop (SLOT: nothing to send) | EkSentCt1Received |

Ek-receiving role (Bob in the Braid):

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| NoHeaderReceived | C(HDR,e) | none | Buffer | NoHeaderReceived |
| NoHeaderReceived | C*(HDR,e) | VfyHdr passes | Transition 6: store header | HeaderReceived |
| NoHeaderReceived | C*(HDR,e) | VfyHdr fails | Drop | Halted |
| NoHeaderReceived | C or C* of CT2(e-1) | none | Send ACK(CT2(e-1)) again | NoHeaderReceived |
| NoHeaderReceived | Other | none | Drop | NoHeaderReceived |
| HeaderReceived | SLOT | RNG test passed | Transition 7: Encaps1; K = KDF_OK(ss, e); Update(e, K); append K_pq(e) to the absorb queue, unconfirmed; start emitting CT1(e), send first chunk | Ct1Sampled |
| HeaderReceived | SLOT | RNG test failed | Show error | HeaderReceived |
| HeaderReceived | C or C* of CT2(e-1) | none | Send ACK(CT2(e-1)) again | HeaderReceived |
| HeaderReceived | Other | none | Drop | HeaderReceived |
| Ct1Sampled | SLOT | none | Send next CT1(e) chunk | Ct1Sampled |
| Ct1Sampled | C(EK,e) | none | Buffer | Ct1Sampled |
| Ct1Sampled | C*(EK,e) | SHA3-256 of ek_seed followed by ek_vector equals hek | Transition 10: store ek_vector | EkReceivedCt1Sampled |
| Ct1Sampled | C*(EK,e) | hash differs | Drop | Halted |
| Ct1Sampled | A(CT1,e) | none | Transition 8: stop CT1 | Ct1Acknowledged |
| Ct1Sampled | Other | none | Drop | Ct1Sampled |
| Ct1Acknowledged | C(EK,e) | none | Buffer | Ct1Acknowledged |
| Ct1Acknowledged | C*(EK,e) | hash equals hek | Transition 11: Encaps2; mac = MacCt; erase encaps secret; start emitting CT2(e) | Ct2Sampled |
| Ct1Acknowledged | C*(EK,e) | hash differs | Drop | Halted |
| Ct1Acknowledged | Other | none | Drop (repeated A(CT1,e) included) | Ct1Acknowledged |
| EkReceivedCt1Sampled | SLOT | none | Send next CT1(e) chunk | EkReceivedCt1Sampled |
| EkReceivedCt1Sampled | A(CT1,e) | none | Transition 12: Encaps2; mac = MacCt; erase encaps secret; start emitting CT2(e) | Ct2Sampled |
| EkReceivedCt1Sampled | Other | none | Drop | EkReceivedCt1Sampled |
| Ct2Sampled | SLOT | none | Send next CT2(e) chunk | Ct2Sampled |
| Ct2Sampled | A(CT2,e) or ABS(e) | none | Transition 13: mark K_pq(e) confirmed; e := e+1 | KeysUnsampled |
| Ct2Sampled | Other | none | Drop | Ct2Sampled |

Halted (both roles): every event is rejected and the whole session is Halted (§9.2): no frame is sent or accepted, and the user is told to re-pair in person. Decision (v0.3): the Braid spec says not to continue after a MAC failure; because every chunk is already inside an authentic frame, a MAC or hash failure means a party holding the session keys misbehaved, so Cairn halts the session rather than only the Braid (review G2).

The Braid's pseudocode runs `Update` before `VfyCt` in transition 5. Decision (v0.3): Cairn computes the update into a temporary and commits it only if `VfyCt` passes, so a failure leaves no half-updated authenticator in the store. The MAC is still checked under the updated authenticator, exactly as the Braid computes it.

### §10.4 Output keys and confirmation

- The Braid emits `K_pq(e) = KDF_OK(ss, e)`, 32 bytes, at transition 7 (ek receiver) and transition 5 (ek sender).
- A key is **confirmed** for the ek sender when transition 5 passes `VfyCt`, and for the ek receiver when it receives `A(CT2,e)` or `ABS(e)`. Only a confirmed key may be named by a proposal (§9.1).
- The design's "confirmation code per epoch" (design:82) is realised by the Braid's ciphertext MAC (checked at transition 5) together with the ACK of CT2(e), which is itself an authenticated frame. Decision (v0.3): no extra code, because these two already give each side evidence that the other holds K_pq(e).
- A Braid key changes message keys only when a later classical step absorbs it (§9). It is erased when absorbed.

### §10.5 Cadence and chunk budget (R7, review F5, G1)

- A new epoch starts (DUE) after the ek sender has sent 200 DATA frames since its previous completed epoch, or on user request. Decision (v0.3): the design's "one epoch per 200 short messages" (design:84), counted, with no clock.
- Each object is emitted as data chunks, then parity chunks, continuing until the object is acknowledged (or, for HDR, until the first CT1 chunk arrives), so the code is effectively rateless up to index 254; after index 254 emission restarts at index 0, and the receiver ignores duplicates (§11).
- **Allowance.** Per epoch, each party may send at most N chunk frames per allowance, N = 20 for a profile's normal loss class and 30 for its lossy class (§12). When the allowance is used up without the epoch completing, the party sends no more chunks until it has sent 200 more DATA frames, then gets a new allowance of N. ACK frames do not count. Decision (v0.3): a per-party allowance can be enforced locally, which a shared total cannot; the refill after 200 DATA frames keeps healing within the design's airtime share (design:84).
- **Arithmetic, stated plainly.** At a 206-byte chunk payload the four objects need 1 + 6 + 5 + 1 = 13 data chunks (7 from the ek sender, 6 from the ek receiver), against 12 for a single 2368-byte object in the Task 6 test. Computed with the binomial formula under independent loss and instant acknowledgement: 13 data chunks complete within 20 total chunk frames with probability 0.968 at 20% loss and within 30 with probability 0.979 at 40% loss; within each party's own allowance of N the probability is higher (each side needs only 7 or 6). These figures are this author's calculation, not a measurement; the multi-object, lossy-acknowledgement case is verified in Phase 1 (§14, §15).

### §10.6 Properties for the model

The model may abstract chunking and loss as an attacker-controlled network (plan, Task 3).

- **H1a.** Suppose the attacker obtains the full state of both parties once, at time t, and from then on holds every X25519 secret, but injects no frame and modifies no frame between t and the completion of a Braid epoch e that begins after t. Then every message entry of the i2r direction in every classical epoch whose step absorbed K_pq(e), and in every later epoch, is secret.
- **H1b.** As H1a, for the r2i direction.
- **H2 (control, expected false).** As H1a, but with no Braid epoch begun after t completing before the messages are sent. Then the attacker can derive the i2r message entries sent after t. The model must find this attack; if it cannot, its results are void (plan, Task 3).

## §11 Chunk header

Fixed by Task 6 (`cairn-chunk`).

#### Frame: chunk header

| Field | Bytes | Description |
|---|---|---|
| object_id | 2 | u16 big-endian (§10.2 encoding for Braid objects) |
| k | 1 | u8 number of data chunks, 1 to 64 |
| index | 1 | u8: 0 to k-1 data, k to 254 parity; 255 is invalid |
| object_len | 2 | u16 big-endian object length, 1 to 16384 |

Total: 6

#### Frame: CHUNK plaintext

| Field | Bytes | Description |
|---|---|---|
| header | 6 | Chunk header above |
| payload | 0 | variable: chunk payload, 32 to 249 bytes, not carried in the header |

Total: 6

- The chunk payload length is not in the header. The receiver takes it from the first chunk it accepts for an object; a later chunk of the same object with a different length is rejected (C-05), and the earlier state is kept.
- The sender uses payload length `min(P, max(32, object_len))`, where P is the profile's chunk payload (§12), and `k = ceil(object_len / payload)`. The last data chunk is zero-padded; `object_len` truncates the rebuilt object. Decision (v0.3): small objects (HDR at 96 bytes, CT2 at 160) go as a single short chunk instead of one padded to P, which saves airtime. The erasure code (systematic Reed-Solomon, chosen in Task 6 Step 1) rebuilds the object from any k distinct chunks and never from fewer (R6).
- **Braid object checks.** For a Braid object, `object_len` must equal 96, 1152, 960 or 160 for kind HDR, EK, CT1 or CT2, and `k` must equal `ceil(object_len / payload)`; otherwise reject (C-06). An object's kind must be one the receiver's §10 state expects; otherwise drop.
- **Authentication (review G8).** Chunks are always inside authenticated CHUNK frames from a paired peer. An outsider cannot create reassembly state.
- **Caps (review G8, design open question 5).** At most 2 objects in reassembly per contact (the Braid never needs more than two incoming objects at once) and 128 in total. A chunk that would exceed a cap is rejected (C-07) and objects in progress are never evicted for it. Decision (v0.3): 128 in total allows two objects for each of 64 contacts, the design's planning figure (design open question 6). The reassembler remembers the last 16 completed object_ids, so late chunks are not delivered twice (Task 6 Step 4).

## §12 Carrier profiles

Cairn frames are opaque bytes to the carrier (D1). The carrier is trusted for nothing (threat model). Each profile fixes the largest Cairn frame, port, chunk payload P, pacing and burst.

| Carrier | Largest Cairn frame | Port or type | Chunk payload P | Loss class for §10.5 | Pacing and burst |
|---|---|---|---|---|---|
| Meshtastic | 233 bytes: Data payload field (`lora_constraints.md:70`), inside a 16-byte header (`:67`) and the 255-byte LoRa limit (`:11`) | `PRIVATE_APP` = 256; private applications use 256 to 511 (Meshtastic `portnums.proto`, fetched) | 206 = 233 - 21 - 6 | normal (N = 20); lossy (N = 30) when the user selects a busy mesh | Decision (v0.3): at least 900 ms between chunk frames on Long Fast, the pacing a third-party chunker uses (`lora_constraints.md:75`, secondary source); at most 4 chunk frames in a row before a DATA frame or a 10-frame gap, because Meshtastic retransmission and rate limits on bursts are unmeasured (review G7) |
| MeshCore | 182 bytes: 184-byte payload (`lora_constraints.md:81`) minus its 2-byte MAC | `RAW_CUSTOM` payload type (`lora_constraints.md:81`); numeric value UNSOURCED | 155 = 182 - 21 - 6 | as Meshtastic | as Meshtastic |
| Reticulum | 465 bytes (`lora_constraints.md:86`) | Application destination; aspect name "cairn" (Decision (v0.3): any fixed name works; it is not secret) | 249 (the chunk header maximum, §2) | normal | Reticulum pacing applies; not set by Cairn |
| Fast link (USB, Bluetooth, internet) | 65535 bytes (fast link record below); pairing flights use the §6.2 record instead | Not applicable | 249 | normal | None |
| QR or text | One frame per QR code or text blob, as bytes or base64 | Not applicable | 249 | normal | None |

- Frames on the fast link and as QR or text are the same §7 frames; only the carrier framing differs (design table, row "ASCII armour").

Decision (v0.3): on a fast link each frame is preceded by a 2-byte length, enough for any §7 frame.

#### Frame: fast link record

| Field | Bytes | Description |
|---|---|---|
| length | 2 | u16 length of the §7 frame that follows |
| frame | 0 | variable: one §7 frame |

Total: 2

#### Profile notes

- Decision (v0.3): no "spare space" piggybacking of chunks inside DATA frames. Chunks are dedicated CHUNK frames on every LoRa carrier (review F9).
- **Meshtastic PKC overhead.** Whether Meshtastic's 12-byte PKC overhead (`lora_constraints.md:69`) is inside the 233-byte field is not confirmed (`lora_constraints.md:99`). If it is, P drops to 194. Measured in Phase 3 (§15).
- **Amortised cost (review O7).** With one epoch per 200 forty-byte messages, healing adds about 8% more packets and 20% more airtime per hop, and at the budget limit an epoch on Long Fast is up to 42 to 64 s of airtime (design:125-127). Every relay of a flooding mesh spends that again. A DATA_RK frame costs 33 bytes more than a DATA frame.
- **Duty cycle (review N4).** Meshtastic EU_868 uses the 10% sub-band (`lora_constraints.md:111`), 360 s of airtime per hour.
- **MQTT and bridges.** A carrier may publish frames on the internet. That changes nothing in Cairn's security, which never relied on the carrier, but it widens who can record traffic.
- **Size limits (review O9).** Nothing larger than one key or ciphertext travels over LoRa as one object: the largest Braid object is 1152 bytes. Cards and certificates travel only over the fast link in v0.3.

## §13 Failure table

Every row rejects and delivers nothing (R9). "Silent" means no reply is sent, so an attacker learns nothing from the reaction. "Count" means a per-contact counter shown in diagnostics.

| ID | Where | Condition | Action | State change |
|---|---|---|---|---|
| M-01 | §7.4 | Frame shorter than 21 bytes | Reject, silent | None |
| M-02 | §7.4 | Unknown frame type | Reject, silent | None |
| M-03 | §7.4 | Tag matches no held entry | Reject, silent | None |
| M-04 | §7.4 | AEAD fails for every candidate (at most 4) | Reject, silent, count | None; entries kept |
| M-05 | §7.4 | Key source does not fit type | Drop | Entry erased |
| M-06 | §7.4 | Plaintext invalid for type: DATA body empty; DATA_RK shorter than 33; absorb not 0 or 1; ACK not 2 bytes; RESYNC not 8 bytes; CHUNK shorter than 38 | Drop, count | Entry erased |
| M-07 | §7.6 | RESYNC for an epoch that is not live, or block at or beyond 2^19 | Drop | Entry erased |
| M-08 | §7.3 | Store commit fails before transmit | Do not transmit; show error | Entry stays erased in RAM; reload from store on next boot |
| M-09 | §7.4 | Store commit fails before delivery | Do not deliver; show error | As M-08 |
| M-10 | §7.3 | Session Halted or chain at counter limit | Refuse to send | None |
| R-01 | §9.2 | Proposal on the wrong turn, or a repeated proposal that differs from the stored one | Drop; halt | Session Halted |
| R-02 | §9.2 | absorb = 1 with an empty absorb queue | Drop; halt | Session Halted |
| R-03 | §9.2 | X25519 output all zero | Drop; halt | Session Halted |
| R-04 | §9.2 | RNG test failed when a proposal is due | Do not propose; send DATA instead; show error | None |
| B-01 | §10.3 | Chunk or ACK not expected in the current Braid state or epoch | Drop | Entry erased |
| B-02 | §10.3 | VfyHdr fails | Drop; halt | Session Halted |
| B-03 | §10.3 | EK hash differs from hek | Drop; halt | Session Halted |
| B-04 | §10.3 | VfyCt fails | Drop; halt; discard temporary authenticator | Session Halted |
| B-05 | §10.1 | Braid epoch would wrap | Halt | Session Halted |
| C-01 | §11 | CHUNK plaintext shorter than 6 + 32 or payload longer than 249 | Drop | Entry erased |
| C-02 | §11 | k = 0 or k > 64 | Drop | Entry erased |
| C-03 | §11 | index = 255 | Drop | Entry erased |
| C-04 | §11 | object_len = 0, > 16384, or > k x payload | Drop | Entry erased |
| C-05 | §11 | Same object_id with a different k, object_len or payload length | Drop | Entry erased; earlier object state kept |
| C-06 | §11 | Braid object with the wrong object_len or k | Drop | Entry erased |
| C-07 | §11 | Reassembly cap reached (2 per contact, 128 total) | Drop | Entry erased; objects in progress kept |
| C-08 | §11 | Duplicate chunk, or chunk of a recently completed object | Accept without effect; §10 may re-ACK | Entry erased |
| P-01 | §5 | Certificate version or suite not 0x01 | Reject certificate; abort pairing | Pairing Failed |
| P-02 | §5 | identity_fp does not match the identity keys | As P-01 | Pairing Failed |
| P-03 | §5 | Either signature fails | As P-01 | Pairing Failed |
| P-04 | §5 | issued_at not before not_after, or expired by the phone's clock | As P-01 | Pairing Failed |
| P-05 | §6.4 | Flight of wrong type or length, or out of order | Abort | Pairing Failed |
| P-06 | §6.4 | Peer static key equals own, or is on the known-bad list | Abort | Pairing Failed |
| P-07 | §6.4 | conf_I or conf_R mismatch | Abort; show "pairing failed" | Pairing Failed |
| P-08 | §6.4 | SAS commitment does not open, or user rejects the digits | Abort | Pairing Failed |
| P-09 | §6.4 | Optical mode with non-zero sas_commit, n_R or n_I | Abort | Pairing Failed |
| P-10 | §6.5 | RNG startup or continuous test fails | Block key generation and pairing; show error | Pairing Failed |
| S-01 | §8 | No loadable store generation at boot | Mark sessions "lost"; require re-pairing | Sessions lost |
| S-02 | §8 | A record opens but its contents fail to parse | As S-01 | Sessions lost |

## §14 Requirement matrix

| Requirement | Statement | Specified in | Verified by |
|---|---|---|---|
| R1 | frame overhead 21 bytes | §7.1 (Frame: message, Total: 21) | `scripts/check_spec.py` frame sum on "Frame: message"; Phase 1 test that every frame type has 21 bytes outside its plaintext |
| R2 | every session key depends on a classical and a post-quantum secret, and at pairing on the optical secret | §4, §6.3, §9.1 | Model queries P1, P2a, P2b, P2c; Phase 1 Combine test vectors (§16) |
| R3 | message key used once, not recoverable from later state | §7.2, §7.5, §8 | Model query M1; Phase 1 tests that used entries and block keys are erased |
| R4 | secrecy returns after a healing epoch, each direction | §9, §10 | Model queries H1a, H1b, with control H2 expected false; Phase 1 state-copy tests |
| R5 | no key, tag or counter reused, including across power loss | §7.3, §7.4, §7.5, §8 | Model query M2; Phase 1 10,000-conversation suite with power-loss injection |
| R6 | objects rebuilt from any k chunks, never fewer | §11 | Task 6 tests `any_k_chunks_rebuild`, `fewer_than_k_never_rebuild`, `parity_alone_rebuilds` |
| R7 | healing epoch completes in 95% of attempts within 20 chunks at 20% loss, 30 at 40% | §10.5, §11, §12 | Task 6 completion tests (single 2368-byte object); Phase 1 four-object epoch test under independent and bursty loss (§15) |
| R8 | airtime from the Semtech formula | §12 (figures quoted from design) | Task 4 `cairn-airtime` reference tests |
| R9 | every failure on a decision path rejects | §6.4, §7.4, §9.2, §10.3, §11, §13 | Model queries P3 and M2; Task 6 `hostile.rs`; Phase 1 one test per §13 row |
| R10 | deleted key material not recoverable from storage | §8 | Phase 1 store trait host test; Phase 3 flash dump |
| R11 | core builds with no standard library | Whole document: no construction needs an operating system, a clock or a file system | Phase 0 gate `make verify` bare-metal build |
| R12 | dependency licences compatible with MIT firmware | §10 (no Signal code) | Phase 0 gate licence check in `make verify` |

## §15 Deferred to Phase 2, unsourced values and open items

### §15.1 Deferred features

Nothing in §1 to §14 depends on these.

| Feature | What is deferred | Why |
|---|---|---|
| Introductions | Delivering a fingerprint and seed through a mutual contact; the KEM-authenticated handshake between the introduced parties with the seed as a pre-shared key (review B3 fix: PQNoise KK with psk); "introducer can read" and "introduced by" marks | Needs radio cards on air, card fetching by any route, and an on-air handshake; none is in the v0.3 model scope. Review B3's fix is recorded here as the starting point. |
| Cold contact | First message to a card holder: ephemeral X25519 plus ML-KEM-768 to a rotating medium-term key, sender fingerprint and encrypted static key, replay cache, "unverified" mark, KCI and classical-authentication limits with a retirement date (review B2, F6, O5) | Needs the medium-term key object, its signature and rotation, and a persistent replay cache. Its limits (replayable until reply, no secrecy if the medium-term key is captured before rotation, classical sender authentication) are carried in the design and must be restated in Phase 2. |
| Revocation distribution | Broadcasting a 32-byte preimage, matching against stored revocation hashes, store-and-forward re-broadcast, successor binding (review F8) | Needs signed broadcast or flooding rules and peers' handling of offline devices. v0.3 only carries `revocation_hash` in the card (§5). |
| Groups | Sender-key groups; O(n^2) removal cost; no in-group healing; scheduled sender-chain rotation (review G11) | Group seeds over introduced channels inherit B3; groups wait for introductions. |
| Signed broadcast | Ed25519 broadcasts or delayed key disclosure (design open question 1) | No post-quantum answer at this packet size; delayed disclosure needs loosely synchronised clocks, which nodes lack (G1). |
| Device lists and medium-term keys | Identity-certified list of a person's devices (review G5); the rotating medium-term key (§5) | Only needed by introductions and cold contact. |
| State-loss recovery on air | A recovered session beside the paired one, marked "unverified" (design open question 2, review G4) | Needs cold contact. Until then §8 requires re-pairing in person. |

### §15.2 UNSOURCED values and unverified inferences

| Item | Where | Status |
|---|---|---|
| MeshCore `RAW_CUSTOM` numeric payload type value | §12 | UNSOURCED: the notes name the type but not its value (`lora_constraints.md:81`) |
| FrodoKEM-1344-SHAKE sizes equal to the FrodoKEM-1344 row | §2 | Inference: the notes' 1344 row does not name AES or SHAKE (`pq_primitives.md:32`) |
| ML-KEM implicit rejection (a bad ciphertext yields a pseudorandom key, no error) | §10 | Not verified: FIPS 203 text could not be extracted; secondary note only (`protocol_prior_art.md:40`). The design does not depend on it: Braid MACs and halting reject regardless (review G2). |
| RNG test parameters for the ESP32-S3 | §6.5 | Not in the notes (`lora_constraints.md:220`); Phase 3 |
| Flash endurance and whether zero-programming a slot is possible under flash encryption | §8 | Not in the notes; Phase 3 |
| Meshtastic PKC overhead inside the 233-byte field | §12 | Unconfirmed (`lora_constraints.md:99`); P may be 194 |
| Meshtastic 900 ms pacing | §12 | Secondary source (`lora_constraints.md:75`) |
| Completion probabilities 0.968 and 0.979 | §10.5 | Author's binomial calculation; not measured |

### §15.3 Open items for later phases

- **Incremental ML-KEM.** The Braid needs `KeyGen` producing header and vector, and `Encaps1`/`Encaps2`. The roadmap's RustCrypto `ml-kem` 0.3.4 was not checked for these functions; `libcrux-ml-kem`, the named alternative, is the likely candidate. This must be settled before Phase 1 (decision for Bobby). It also adds SHA3-256, which `ml-kem` already depends on.
- **R7 with four objects.** Task 6 verifies one 2368-byte object (k 12). A Braid epoch is four objects with 13 data chunks in two directions and lossy acknowledgements (§10.5). Phase 1 must test this case; if it misses 95%, the remedy is a finding against §10.5, not a change to R7.
- **FrodoKEM.** If Task 7 removes FrodoKEM, suite 1 cannot silently drop it: a new suite identifier is assigned, P2c is dropped (plan Task 3), and the "frodo1344" component and flight fields are removed in a v0.4 of this document.
- **HQC** joins a later suite once its standard is published (design:65).
- **Memory for 64 contacts** and FrodoKEM time on the ESP32-S3 are measured in Phase 3 (design open question 6).
- **Metadata.** Frame length is visible; padding is not specified in v0.3.
- **Design wording (review N2, O2).** These concern the design draft's prose, not the wire format; this document does not repeat the phrases.

Every gap above has a named owner phase or a decision for Bobby.

### §15.4 First-review findings and where they are resolved

| Finding | Resolved in |
|---|---|
| B1 | §10 (fresh ek every epoch; no stock) |
| B2 | §15.1 Cold contact (deferred with limits stated) |
| B3 | §15.1 Introductions (deferred; fix recorded) |
| F1 | §8 |
| F2 | §9.1 Repetition, §9.2 |
| F3 | §7.2, §7.5, §7.6 |
| F4 | §9.1 (turns, absorption order), §10.3 |
| F5 | §10.5, §11 |
| F6 | §15.1 Cold contact |
| F7 | §6 (preamble, §6.1 controller link, §6.3 confirmation, §6.4) |
| F8 | §5 (per-device revocation hash, expiry); §15.1 Revocation distribution |
| F9 | §12 (per-carrier P; no piggyback) |
| F10 | §5 (static keys in the device certificate) |
| O1 | §6.3 Wording |
| O2 | §15.3 Design wording; threat model adversary table |
| O3 | §7.1, §7.4 (per-message tags; no counter on air) |
| O4 | Threat model adversary table and residual risks; §7.7 M1 exceptions |
| O5 | §15.1 Cold contact |
| O6 | §10 (Braid cited only where adopted as specified) |
| O7 | §12 Amortised cost |
| O8 | §4.1, §4.2 |
| O9 | §12 Size limits |
| G1 | §5 Expiry and clocks; §9.1 Cadence; §10.5 |
| G2 | §10.3 Halted; §10.4; §15.2 |
| G3 | §7.5 Retention across epochs |
| G4 | §8 No restore and no rollback; §15.1 State-loss recovery |
| G5 | §5 Multiple devices; §15.1 Device lists |
| G6 | §8 Memory; §15.3 |
| G7 | §12 |
| G8 | §7.4 step 4, §11 Caps and Authentication |
| G9 | §6.3 SAS |
| G10 | §2 (one suite), §6.2 (ephemeral pairing KEMs) |
| G11 | §15.1 Groups |
| G12 | §6.5 |
| N1 | §2 (FrodoKEM-1344 sizes) |
| N2 | §15.3 Design wording |
| N3 | §7.2 (counter maximum), §8 Wear |
| N4 | §12 Duty cycle |
| N5 | §2, §7.2 |

## §16 Test-vector schema

Phase 1 writes test vectors as JSON files under `tests/vectors/`, one file per section, each validated against this JSON Schema (draft 2020-12). All byte strings are lowercase hex. Vectors are protected once committed (`constraints.md`).

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "cairn-wire-v0.3/test-vectors",
  "type": "object",
  "required": ["spec", "section", "kind", "source", "vectors"],
  "additionalProperties": false,
  "properties": {
    "spec": { "const": "cairn-wire-v0.3" },
    "section": { "enum": ["§4", "§5", "§6", "§7", "§8", "§9", "§10", "§11"] },
    "kind": { "enum": ["combine", "fingerprint", "certificate", "pairing", "message_entry",
                       "frame_seal", "frame_open", "resync", "ratchet_step", "braid_transition",
                       "store_record", "chunk"] },
    "source": {
      "type": "object",
      "required": ["generator", "spec_sha256"],
      "properties": {
        "generator": { "type": "string" },
        "spec_sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$" },
        "external_kat": { "type": "string", "description": "URL and SHA-256 of an upstream KAT file, when a primitive's own vectors are reused" }
      },
      "additionalProperties": false
    },
    "vectors": {
      "type": "array",
      "minItems": 1,
      "items": {
        "type": "object",
        "required": ["id", "inputs", "expected"],
        "additionalProperties": false,
        "properties": {
          "id": { "type": "string", "pattern": "^[a-z0-9_-]+$" },
          "comment": { "type": "string" },
          "inputs": { "type": "object", "additionalProperties": { "$ref": "#/$defs/value" } },
          "expected": {
            "oneOf": [
              { "type": "object", "required": ["result"],
                "properties": { "result": { "const": "ok" },
                                "outputs": { "type": "object", "additionalProperties": { "$ref": "#/$defs/value" } } } },
              { "type": "object", "required": ["result", "failure_id"],
                "properties": { "result": { "const": "reject" },
                                "failure_id": { "type": "string", "pattern": "^[MRBCPS]-[0-9]{2}$" } } }
            ]
          }
        }
      }
    }
  },
  "$defs": {
    "hex": { "type": "string", "pattern": "^([0-9a-f]{2})*$" },
    "value": {
      "oneOf": [
        { "$ref": "#/$defs/hex" },
        { "type": "integer", "minimum": 0 },
        { "type": "string", "pattern": "^cairn/v1/[a-z0-9/_-]+$" },
        { "type": "array", "items": { "$ref": "#/$defs/value" } },
        { "type": "object", "additionalProperties": { "$ref": "#/$defs/value" } }
      ]
    }
  }
}
```

Required inputs and outputs per kind (names are keys in `inputs` and `outputs`):

| Kind | Inputs | Outputs |
|---|---|---|
| combine | label, suite, fp_i, fp_r, th, ctx, components (array of objects with name, ss, ct, pk) | ikm, prk, out |
| fingerprint | card or identity | fp |
| certificate | certificate bytes, phone_time | valid fields, or reject with P-xx |
| pairing | mode, os, phone_entropy_i, phone_entropy_r, node_entropy_i, node_entropy_r, static seeds, certificates | flight1 to flight4, th, rk0, conf_i, conf_r, s_0, b_init, sas (sas mode) |
| message_entry | chain_key, block j, index i | bk_j, entry (key, nonce, tag) |
| frame_seal | entry, type, plaintext | frame |
| frame_open | held entries, frame | type, plaintext, consumed entry, or reject with M-xx |
| resync | resync key, r, epoch, block | frame |
| ratchet_step | rk_c, x_c or x_(c+1), X_c, X_(c+1), absorb, k_pq, e_abs, fp_i, fp_r, th, c | s_(c+1), rk, ck_i2r, ck_r2i, rsk_i2r, rsk_r2i |
| braid_transition | role, state, event, Braid state fields, randomness | next state, emitted objects, output key, or reject with B-xx |
| store_record | generation, wrap_key, nonce, state bytes | record bytes |
| chunk | object, object_id, payload length P, indices | chunks; reassembly result, or reject with C-xx |

Every reject row of §13 has at least one vector whose `failure_id` names it.

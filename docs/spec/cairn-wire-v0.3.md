# Cairn wire specification, version 0.3

Revision 6, after the incremental ML-KEM spike

Status: revision 6 of the text frozen at revision 5; the freeze, its conditions and the go-ahead for revision 6 (ruling 2 of "Rulings made under the standing approval", provisional until the owner approves) are recorded in `stages/00_design/output/decisions.md`. Revision 6 corrects the input order of the Braid header hash `hek` (§2, §10.2, §10.3), records the incremental ML-KEM spike and closes the §10.1 library gate, sources the Encaps1 state size (§8) and the ML-KEM sizes (§2), and states how a §7 frame is delimited on the pairing link (§6.2); apart from the `hek` input order (one §10.3 guard), no on-air size, frame field, label, failure row, state-table row or derivation changed (see "Changes in revision 6"). Revision 5 rewords five property statements and one sentence of §6.3 after the review of the symbolic model; no on-air format, state machine, key derivation or constant changed. The second review is `stages/03_verify/output/design_review_2.md` ("review2"); its findings N1 to N32 are mapped in the final section, "Changes in revision 2". Nothing in this document is built, modelled, measured or audited, and no security property stated here is proven. Properties are written as statements for the symbolic model (Task 3) to test; the model and the reviews decide whether they hold.

Sources. Design draft 0.2 is `reports/Quantum safe LoRa messaging.md` (cited "design:line"). The first review is `research_notes/Quantum safe LoRa messaging/design_review.md` ("review:line"). Requirements R1 to R12 are in `docs/roadmap.md`. Research notes are cited by file name and line. Pages fetched for this version (2026-11-17): Signal ML-KEM Braid specification <https://signal.org/docs/specifications/mlkembraid/>; draft-connolly-cfrg-xwing-kem-11 (23 September 2026); RFC 5869; RFC 8452; RFC 8032; Meshtastic `portnums.proto`. FIPS 203 was fetched but its text could not be extracted; ML-KEM sizes are taken from the research notes instead. Pages fetched for revision 2 (2026-11-17): the Braid specification again (§1.2, incremental KEM interface); `libcrux-ml-kem/src/mlkem768.rs` on the libcrux main branch (GitHub raw); the crates.io API record for `libcrux-ml-kem`. Revision 6 (2026-11-18): the Braid specification fetched again (<https://signal.org/docs/specifications/mlkembraid/>, "Revision 1, 2025-02-21, Last Updated: 2025-09-26"; SHA-256 of the page bytes as saved on 2026-11-18, `1406b75fd06392735d0d240bf9e5be7e9808006284b5b6f8839920ef31967bc6`, which a later fetch does not reproduce because the page's bytes vary between fetches (obfuscated e-mail links in the footer); SHA-256 of its text, `a6830a9c7fba09daf1c85fda1e18c3e76f7ea263f4b93c38413b86f8f1f7e5b1`, after these steps, which gave the same value for the reviewer's separate fetch: decode the bytes as UTF-8, delete every `<script>` and `<style>` element with its content, delete every remaining tag (`<` to the next `>`), replace HTML character references by their characters (Python 3.11 `html.unescape`), and hash the result encoded as UTF-8); the ML-KEM sizes are cited from FIPS 203 Table 3 as quoted in `crates/cairn-primitives/tests/kat.rs` with the document's SHA-256 in `crates/cairn-primitives/tests/vectors/SOURCE.md`; the incremental ML-KEM facts come from `spikes/incremental-mlkem/RESULT.md` and its tests (`spikes/incremental-mlkem/tests/kat.rs`).

Every choice this document makes where the design is silent is marked **Decision (v0.3):** with one line of reasoning. Choices added in revision 2 are marked **Decision (v0.3 r2):**, those added in revision 3 **Decision (v0.3 r3):**, and those added in revision 4 **Decision (v0.3 r4):** (the reviewer's "Check of revision 3", findings S1 to S6, mapped in "Changes in revision 4"); those added in revision 6 are marked **Decision (v0.3 r6):**. The re-review is `stages/03_verify/output/design_review_2_rereview.md` ("rereview"); its findings R1 to R17 are mapped in the final section, "Changes in revision 3".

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
| ML-KEM-768 ek, dk, ct, ss | 1184, 2400, 1088, 32 bytes | FIPS 203 Table 3, quoted in `crates/cairn-primitives/tests/kat.rs:364-366` (document SHA-256 `fe1f12f32a7e44ec9fdebbf400cda843a40b506dee676725234dc6f7923b6cac` in `crates/cairn-primitives/tests/vectors/SOURCE.md`); ek, ct and ss asserted by test `mlkem768_sizes_match_datasheet` (revision 6, final review Minor 9) |
| Braid header (ek_seed, then hek) | 64 bytes; hek is SHA3-256 of ek_vector followed by ek_seed, the hash of the ML-KEM-768 encapsulation key in FIPS 203 byte order (§10.2; revision 6) | Braid spec §2.2; `protocol_prior_art.md:62`; `libcrux-ml-kem` 0.0.11 `pk1_len()` = 64, asserted by `spikes/incremental-mlkem/tests/kat.rs` test `sizes_match_spec_table`; hek order: test `keygen_acvp_header_and_vector`, 10 of 10 ACVP cases (`spikes/incremental-mlkem/RESULT.md`, finding 4a) |
| Braid ek_vector, ct1, ct2 (ML-KEM-768) | 1152, 960, 128 bytes | Braid spec §2.2; `protocol_prior_art.md:62`; `libcrux-ml-kem` 0.0.11 `pk2_len()`, `Ciphertext1::len()`, `Ciphertext2::len()`, asserted by test `sizes_match_spec_table` (`spikes/incremental-mlkem/tests/kat.rs`) |
| Braid MAC (HMAC-SHA-256) | 32 bytes | Braid spec recommends HMAC-SHA256; output equals HashLen, 32 octets for SHA-256 (RFC 5869 A.1); 64 bytes per epoch for two MACs, `protocol_prior_art.md:62` |
| Braid epoch | u64, big-endian, starts at 1 | Braid spec §2.2 and §2.6 |
| ML-KEM-1024 ek, dk, ct, ss | 1568, 3168, 1568, 32 bytes | FIPS 203 Table 3, quoted in `crates/cairn-primitives/tests/kat.rs:374-375` (same document and SHA-256 as the ML-KEM-768 row); ek, ct and ss asserted by test `mlkem1024_sizes_match_fips203` (revision 6, final review Minor 9) |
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
| Maximum object length | 16384 bytes in the header field; the reachable maximum is 15,936 bytes (64 x 249), and C-04 rejects anything longer (review2 N26) | Task 6 brief; arithmetic |
| Chunk payload length | 32 to 249 bytes | Task 6 brief |
| Chunk budget per healing epoch | A rule, not a constant: per carrier profile, the smallest total number of chunk frames n with P(complete) of at least 0.95 under independent loss of 20%, and separately of 40%; values per profile in the §10.5 table (Meshtastic 20 and 28, MeshCore 27 and 38, Reticulum and fast links 17 and 25). Burst loss needs more; Phase 1 measures it | R7 as restated by the controller (review2 N9); computation in §10.5 |
| Healing cadence | one epoch per 200 frames carrying a user body | design:84; review2 N18 |
| Contact limit | 64 sessions per node, Pending sessions included | Decision (v0.3 r2): the design's planning figure (design open question 6); the global reassembly cap is twice this limit (§11) |
| Optical secret | 32 bytes (256 bits) | design:61 |

Rejected for suite 1 (design:47): Classic McEliece, HAWK, SQIsign, MAYO, SNOVA, UOV, ML-KEM-512. HQC joins only in a later suite once its standard is published (design:65). A suite without FrodoKEM, if Task 7 removes it, is a different suite identifier, never a silent variant of suite 1 (review G10).

## §3 Label registry

Every key-derivation, hash-domain and MAC label used anywhere in this document is listed here exactly once. A label not in this table MUST NOT be used. Decision (v0.3 r3): within each use (SHA-256 domain, HKDF info, combiner label) no label is a prefix of another; the one prefix pair that remains, `cairn/v1/pair/sas` (HKDF info) and `cairn/v1/pair/sas-commit` (SHA-256 domain), is used in different functions, so their inputs never meet (rereview R16).

| Label | Used in | Purpose |
|---|---|---|
| `cairn/v1/fp/identity` | §5 | SHA-256 domain for the identity fingerprint |
| `cairn/v1/fp/card` | §5 | SHA-256 domain for the device fingerprint (hash of the radio card) |
| `cairn/v1/cert` | §5 | Signature domain for device certificates (Ed25519 and ML-DSA-65) |
| `cairn/v1/revoke` | §5 | SHA-256 domain for the per-device revocation hash |
| `cairn/v1/pair/rng` | §6 | HKDF info for the pairing randomness stream mixed with phone entropy |
| `cairn/v1/pair/transcript` | §6 | SHA-256 domain for the pairing transcript hash |
| `cairn/v1/pair/th12` | §6 | SHA-256 domain for the hash of flights 1 and 2, the SAS salt (revision 2; renamed in revision 3 so that no SHA-256 domain label is a prefix of another, rereview R16) |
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
| `cairn/v1/store/next` | §8 | Expand: next wrapping key of a record's one-way key ratchet (revision 2) |
| `cairn/v1/store/slot` | §8 | SHA-256 domain for the wrap key slot check value (revision 3) |
| `cairn/v1/store/cold` | §8 | Expand: key of a session's cold record, from the hot record's new wrapping key (revision 2) |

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

- **Expiry and clocks (review G1).** Radio nodes are assumed to have no trustworthy clock. Decision (v0.3): expiry is enforced by the phone, which has a clock, when it issues a certificate and when the user starts a pairing; a node never makes a security decision from its own clock. Cadences in §7, §9 and §10 count frames, not time. Revision 2 (review2 N2) makes this enforceable: the node sends the peer's certificate to its own phone over the controller link (PEER_CERT, §6.1), the phone checks the peer's `not_after` against its clock and returns a verdict (PEER_VERDICT), and the node continues the pairing only on "accept". Decision (v0.3 r2): sessions never expire after pairing in v0.3; expiry gates only provisioning and pairing, because a node cannot tell time and a live session has no on-air renewal yet. The user removes a session with DELETE_SESSION (§6.1, §8).
- **Revocation (review F8).** The revocation hash is carried so that Phase 2 can define revocation; distribution and processing of a revocation are deferred (§15). Nothing in v0.3 reads `revocation_hash` except to include it in the fingerprint. Until revocation exists, the remedy after a peer device is captured is local deletion of the session with erasure (DELETE_SESSION, review2 N17).
- **Provisioning (review2 N2).** The node generates its X-Wing seed, sends its 1216-byte `xwing_ek` to the phone (KEY_REPORT), and the phone, holding the identity secret keys, builds the card and returns the signed certificate (CERT_INSTALL). The node checks that the certificate's `xwing_ek` equals its own and that the certificate is valid (§5) before storing it. No identity secret crosses the link. Decision (v0.3 r3): the authenticity of the controller link (USB, or a Bluetooth LE bond made by numeric comparison, §6.1) is a stated **precondition** of provisioning: the phone signs whatever `xwing_ek` arrives on it, so a substituted key on an unauthenticated link would receive a valid certificate (the node would refuse to install it). If that precondition fails, the device holding the substituted key can also present the user's identity, through its valid certificate, in later in-person pairings with other people, until revocation exists (Phase 2, §15.1) (review check S4). A proof of possession by the node was not added, because the same link assumption already carries `os` and PAIR_START (§6.1, §6.6), so a second mechanism would not remove the assumption, and certificates authenticate nothing on air in v0.3 (rereview R8).
- **Device static key.** The node holds only its X-Wing 32-byte seed (§2) and its certificate. The seed is generated on the node (§6.5) after the RNG startup test, never in a factory image (threat model TM-1).
- **Multiple devices (review G5).** `identity_fp` lets a user interface group several devices of one person. Certified device lists are deferred (§15).
- Decision (v0.3): no medium-term cold-contact key is in the card, because that key rotates and would change the fingerprint; Phase 2 defines it as a separately signed object (§15).

## §6 Pairing

Pairing runs once, in person. Large objects move over a **pairing link** (USB, Bluetooth, or a relay through the two phones), which is treated as fully attacker-controlled. Authentication comes from an **optical secret** shown as a QR code by one phone and scanned by the other, and from two-way confirmation. The optical secret is never sent over LoRa and never over the pairing link (review F7: the earlier wording "never touches a radio" was wrong, because it crosses the phone-to-node link).

### §6.1 Roles, modes and the controller link

- **I** (initiator) is the device whose user starts pairing; **R** is the other. I's phone scans; R's phone displays. Decision (v0.3): fixing who displays keeps the transcript and the state machines single-path.
- **Mode `0x01` optical:** the optical secret is mixed into the root. Trust level shown: "optical".
- **Mode `0x02` sas:** no camera. A commit-then-reveal comparison string (SAS) authenticates the transcript (review G9). There is no optical secret, so R2's optical input is absent; the trust level shown is "sas" and is never upgraded except by a new optical pairing.
- **Controller link.** Each phone talks to its own node over USB (preferred) or over a Bluetooth LE bond made with numeric comparison, authenticated and encrypted (review F7). Decision (v0.3): the identity secret keys never cross it. Decision (v0.3 r2): the controller link carries exactly the nine messages listed under "Controller message types" below and nothing else (review2 N2 found that the earlier "start and confirm or cancel only" could not carry expiry checks, SAS digits or provisioning). The controller link is outside the attacker's reach in every model query (§6.6).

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

The phone erases its copy of `os` once the PAIR_START message carrying it has been sent (review2 N6).

#### Frame: controller message

| Field | Bytes | Description |
|---|---|---|
| msg_type | 1 | Controller message type, table below |
| body | 0 | variable: exactly the body length the table gives for that type |

Total: 1

Controller messages travel inside the controller link's own framing (USB or the Bluetooth LE bond), which delimits them. A message whose type is not in the table, or whose body is not exactly the listed length, is rejected (§13 P-11).

#### Controller message types

| Type | Name | Direction | Body | Body bytes | Use |
|---|---|---|---|---|---|
| 0x01 | KEY_REPORT | node to phone | the node's `xwing_ek` | 1216 | Provisioning (§5) |
| 0x02 | CERT_INSTALL | phone to node | device certificate (§5) | 6655 | Provisioning (§5) |
| 0x03 | PAIR_START | phone to node | controller pairing start (above) | 66 | Event START (§6.4) |
| 0x04 | PEER_CERT | node to phone | the peer's device certificate from flight 1 or 2 | 6655 | Phone checks expiry and shows the peer's identity |
| 0x05 | PEER_VERDICT | phone to node | u8: 0x00 reject, 0x01 accept, 0x02 accept and replace the existing session with this device | 1 | Events PEER_OK, PEER_NO (§6.4) |
| 0x06 | SAS_SHOW | node to phone | u32 SAS value, 0 to 999999 | 4 | Phone shows six digits (sas mode) |
| 0x07 | USER_VERDICT | phone to node | u8: 0x00 SAS rejected, 0x01 SAS confirmed, 0x02 cancel | 1 | Events SAS_NO, SAS_OK, CANCEL (§6.4) |
| 0x08 | RESULT | node to phone | u8: 0x00 failed, 0x01 pending (R only), 0x02 paired | 1 | Phone shows the outcome |
| 0x09 | DELETE_SESSION | phone to node | fingerprint of the peer device | 32 | Session deletion with erasure (§8) |

Decision (v0.3 r2): the phone, not the node, judges the peer certificate's expiry, because only the phone has a clock; the node still checks the certificate's signatures and fingerprint itself (§5), so a wrong verdict from the phone can at most admit an expired certificate, not a forged one. (A compromised phone holds the identity keys and is outside every property here.)
### §6.2 Flights

The four flights travel over the pairing link, each preceded by its length. Decision (v0.3): four flights, because I can encapsulate to R's static key only after it has R's certificate, and each side needs the other's confirmation; flight types 0x11 to 0x14 are fixed codes. Decision (v0.3 r2): a receiver reads the 4-byte length first and rejects any length other than the exact size of the flight it expects next (30993, 32224, 1185 or 33) before reading or buffering the flight (review2 N14).

#### Frame: pairing link record

| Field | Bytes | Description |
|---|---|---|
| length | 4 | u32 length of the flight that follows |
| flight | 0 | variable: one flight below |

Total: 4

**§7 frames on the pairing link (revision 6).** Decision (v0.3 r6): on each device, one framing is in force on a pairing link at any time. The fast link record of §12 (a u16 length, then one §7 frame) is in force from the moment this device's pairing run reaches Done (I: on accepting flight 4; R: on sending flight 4, §6.4) until the earlier of the next START this device receives (PAIR_START over the controller link, §6.1) and the closing of that pairing link. At every other time, including on a newly opened pairing link, the §6.2 pairing link record is in force. So a pairing run started again over a link left open (after a lost flight 4, or a re-keying in person, §6.4) reads and sends its flights as §6.2 records, and a hello that cannot be sent before the link closes goes by carrier (§6.4). While §12 records are in force, a §7 frame on the pairing link is not a §6.4 pairing event; it is received by §7.4 like a frame from any carrier. Bytes that arrive in the framing not in force are handled by the rules of the framing in force, and no new rule is needed: under §6.2 framing the length prefix is not the expected flight size or the flight type is wrong, which is the event BAD of §6.4 (Reject in Idle, Done and Failed; Fail, §13 P-05, in every Wait state), and is ignored, changing nothing, when no pairing instance exists (after a Done or Failed instance has been discarded and before the next START); under §12 framing the record is not a valid §7 frame and §7.4 rejects it (M-01 to M-04). Within one pairing run the two framings do not overlap: R sends no §7 frame while its session is Pending (§7.3 step 1), and I sends its first one, the hello (§6.4, §7.6), only after Done, so every §7 frame of that run reaches a peer whose §12 period has begun. Why: §6.4 sends the hello over the pairing link, which until revision 5 had a delimiter only for flights; reusing the §12 record adds no frame format, label or failure row.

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

After deriving `K_conf`, `S_0` and `B_init`, both devices erase `RK0`, every pairing shared secret, every ephemeral secret key and `os`. `K_conf` is erased when the pairing reaches Done, Pending or Failed. Confirmation codes are compared in constant time.

**Erasure list (review2 N6).** In addition: `PRK_rng` and the 32 node-RNG bytes of §6.5 are erased when the pairing reaches Done, Pending or Failed; `B_init` is erased as soon as `InitAlice` or `InitBob` has consumed it (§10.1); `n_I`, `n_R` and `th12` are erased with `K_conf`; the phone erases `os` after sending PAIR_START (§6.1). After Done or Pending a device holds from the pairing only `S_0`-derived state (§9), the Braid state (§10) and the public values `th`, `fp_I`, `fp_R`.

**SAS (sas mode only; revision 2, review2 N1).**

```
th12 = SHA-256("cairn/v1/pair/th12" || LP(flight1) || LP(flight2))
sas  = u64(Expand(HKDF-Extract(salt = th12, IKM = n_I || n_R), "cairn/v1/pair/sas", 8)) mod 1000000
```

The value is shown as six decimal digits with leading zeros. I computes it as soon as it has sent flight 3 (it knows `n_I`, and `n_R` from flight 2); R computes it after flight 3 arrives and `SHA-256("cairn/v1/pair/sas-commit" || n_I) == sas_commit` holds. Both nodes send it to their phones with SAS_SHOW, and the two users compare at the same time.

Decision (v0.3), superseded in revision 2: six digits with commit-then-reveal; the six digits and the commitment are kept, the salt is not. Decision (v0.3 r2): the SAS is computed only over values that are fixed before the last secret contribution is revealed, the commitment pattern of ZRTP and of Bluetooth numeric comparison. Version 0.3 salted the SAS with `th`, which covers flight 3; a man in the middle could then grind the encapsulation randomness in its own flight 3 against R until the two SAS values matched (review2 N1, a BREAK). The argument for the new form, for the model and the next review to test:

1. I commits to `n_I` in flight 1, before it sees anything from R. R chooses `n_R` after it has received the commitment. I reveals `n_I` in flight 3, after it has received `n_R`.
2. Every input to R's SAS (`th12` as R sees it, the `n_I` that opens R's commitment, and `n_R`) is fixed when R sends flight 2: the commitment fixes `n_I`, and `th12` covers only flights 1 and 2. Nothing a sender puts in flight 3 or 4 changes either SAS.
3. A man in the middle M must fix its commitment toward R before R draws `n_R`, and must send its flight 2 toward I (with its `n_R'`) before I reveals `n_I`. Whichever side it completes first, the SAS on the other side then depends on a fresh 32-byte value M could not see when it fixed its own inputs, so M's chance that the two SAS values agree is about 10^-6 per attempt, and each failed attempt is a pairing failure that both users see.
4. If the two users' SAS values agree and both sides saw equal `th12`, both saw the same ephemeral keys and ciphertexts, so M does not hold RK0, and `conf_I` and `conf_R` (over the full `th`) fail.

This rests on SHA-256 being binding and hiding for a 32-byte random `n_I`, and on `n_I` and `n_R` being uniformly random (§6.5). It is an argument, not a proof. Decision (v0.3 r2): 8 bytes of output reduced mod 10^6 instead of 4, so the modulus bias is below 10^6 / 2^64, about 5.4 x 10^-14 (review2 N27).

**Wording (review O1; corrected in revision 5).** Recovering RK0 from a recorded pairing needs the optical secret and the X-Wing (static and ephemeral), ML-KEM-1024 and FrodoKEM-1344 secrets. A quantum attacker who only records the pairing therefore needs the optical secret and breaks of both lattice families used (ML-KEM and FrodoKEM, related assumptions). An attacker active during the pairing who holds the optical secret needs only to break X-Wing's two halves (X25519 and ML-KEM-768) for the device static keys: it can then impersonate either device without breaking FrodoKEM. Endpoint compromise and RNG failure bypass all of it.

### §6.4 State machines

Events: `START` (PAIR_START received from the phone), `F1`..`F4` (a flight of that type received; its length was checked before reading, §6.2), `BAD` (anything else on the pairing link: wrong type, wrong length, out-of-order flight), `CANCEL` (USER_VERDICT cancel, or the phone's 60-second timer for the next step expires; Decision (v0.3): the phone owns the timer because the node has no clock), `PEER_OK` / `PEER_NO` (PEER_VERDICT accept or accept-and-replace / reject), `SAS_OK` / `SAS_NO` (USER_VERDICT on that device), `RNG_FAIL` (the continuous RNG test fails during the pairing, §6.5).

Decision (v0.3 r2): every START creates a fresh pairing instance in Idle with fresh values; an instance in Done or Failed sends its RESULT and is then discarded, so Failed is not a dead end for the device (review2 N14). A device runs at most one pairing instance at a time; a START during a running instance is the START row of that instance's state.

"Replace guard": if this device already holds a session with the peer's fingerprint, PEER_OK must carry verdict 0x02 (accept and replace); if it holds none, it must hold fewer than 64 sessions, Pending sessions included (§2); otherwise the row's "any guard fails" row applies. Decision (v0.3 r4): when the contact limit stops a pairing, the phone shows "contact limit reached: delete a session to pair" and lists the sessions, Pending ones first, each Pending one with the warning given below (review check S1). "Fail" in an action means: erase every pairing secret (§6.3), send RESULT failed, and show the reason.

Initiator I:

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Idle | START | RNG startup test passed (§6.5) | Generate ephemerals; in sas mode draw n_I and compute sas_commit; send flight 1 | WaitF2 |
| Idle | START | RNG test failed | Fail | Failed |
| Idle | F1, F2, F3, F4, BAD, CANCEL, PEER_OK, PEER_NO, SAS_OK, SAS_NO, RNG_FAIL | none | Reject | Idle |
| WaitF2 | F2 | cert_R valid (§5); cert_R's xwing_ek differs from I's own and is not on the known-bad list; in optical mode n_R is all zero; all decapsulations succeed | Send PEER_CERT(cert_R) | WaitPeer |
| WaitF2 | F2 | any guard fails | Fail | Failed |
| WaitF2 | F1, F3, F4, BAD, START, CANCEL, RNG_FAIL | none | Fail | Failed |
| WaitF2 | PEER_OK, PEER_NO, SAS_OK, SAS_NO | none | Reject | WaitF2 |
| WaitPeer | PEER_OK | replace guard | Encapsulate ct_s_R; compute th, RK0, conf_I; send flight 3; in sas mode compute th12 and sas and send SAS_SHOW | optical: WaitF4; sas: WaitSas |
| WaitPeer | PEER_OK | replace guard fails | Fail | Failed |
| WaitPeer | PEER_NO, F1, F2, F3, F4, BAD, START, CANCEL, RNG_FAIL | none | Fail | Failed |
| WaitPeer | SAS_OK, SAS_NO | none | Reject | WaitPeer |
| WaitSas | SAS_OK | flight 4 not yet held | None | WaitF4 |
| WaitSas | SAS_OK | flight 4 held | Process the held flight 4 by the WaitF4 rows | Done or Failed |
| WaitSas | F4 | no flight 4 held yet | Hold it unprocessed (R sends flight 4 after its own user confirms, so it may arrive first) | WaitSas |
| WaitSas | SAS_NO, CANCEL, F1, F2, F3, BAD, START | none | Fail | Failed |
| WaitSas | F4 | a flight 4 is already held | Fail | Failed |
| WaitSas | PEER_OK, PEER_NO, RNG_FAIL | none | Reject | WaitSas |
| WaitF4 | F4 | conf_R equals expected | Save the session as Paired (trust "optical" or "sas"); if replacing, erase the old session (§8); erase K_conf and the §6.3 erasure list; send RESULT paired; send the hello RESYNC (§7.6); keep the pairing link open (Session status below) | Done |
| WaitF4 | F4 | conf_R differs | Fail ("pairing failed") | Failed |
| WaitF4 | F1, F2, F3, BAD, START, CANCEL | none | Fail | Failed |
| WaitF4 | PEER_OK, PEER_NO, SAS_OK, SAS_NO, RNG_FAIL | none | Reject (no randomness is drawn after flight 3) | WaitF4 |
| Done | any | none | Reject on the pairing link; the instance is discarded | Done |
| Failed | any | none | Reject; the instance is discarded | Failed |

Responder R:

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Idle | START | RNG startup test passed | Store mode, os, phone entropy | WaitF1 |
| Idle | START | RNG test failed | Fail | Failed |
| Idle | F1, F2, F3, F4, BAD, CANCEL, PEER_OK, PEER_NO, SAS_OK, SAS_NO, RNG_FAIL | none | Reject | Idle |
| WaitF1 | F1 | mode equals the controller mode; cert_I valid; cert_I's xwing_ek differs from R's own and is not on the known-bad list; in optical mode sas_commit is all zero | Send PEER_CERT(cert_I) | WaitPeer |
| WaitF1 | F1 | any guard fails | Fail | Failed |
| WaitF1 | F2, F3, F4, BAD, START, CANCEL, RNG_FAIL | none | Fail | Failed |
| WaitF1 | PEER_OK, PEER_NO, SAS_OK, SAS_NO | none | Reject | WaitF1 |
| WaitPeer | PEER_OK | replace guard | Encapsulate; draw x_0 and, in sas mode, n_R; send flight 2 | WaitF3 |
| WaitPeer | PEER_OK | replace guard fails | Fail | Failed |
| WaitPeer | PEER_NO, F1, F2, F3, F4, BAD, START, CANCEL, RNG_FAIL | none | Fail | Failed |
| WaitPeer | SAS_OK, SAS_NO | none | Reject | WaitPeer |
| WaitF3 | F3 | decapsulation succeeds; conf_I equals expected; in sas mode the commitment opens; in optical mode n_I is all zero | optical: save the session as Pending and commit it (§8 creation; if the commit fails, Fail, P-15); then send flight 4; erase K_conf and the §6.3 erasure list; send RESULT pending. sas: compute th12 and sas; send SAS_SHOW | optical: Done; sas: WaitSas |
| WaitF3 | F3 | any guard fails | Fail ("pairing failed") | Failed |
| WaitF3 | F1, F2, F4, BAD, START, CANCEL | none | Fail | Failed |
| WaitF3 | PEER_OK, PEER_NO, SAS_OK, SAS_NO, RNG_FAIL | none | Reject (no randomness is drawn after flight 2) | WaitF3 |
| WaitSas | SAS_OK | none | Save the session as Pending and commit it (§8 creation; if the commit fails, Fail, P-15); then send flight 4; erase K_conf and the §6.3 erasure list; send RESULT pending | Done |
| WaitSas | SAS_NO, CANCEL, F1, F2, F3, F4, BAD, START | none | Fail ("pairing failed") | Failed |
| WaitSas | PEER_OK, PEER_NO, RNG_FAIL | none | Reject | WaitSas |
| Done | any | none | Reject on the pairing link; the instance is discarded | Done |
| Failed | any | none | Reject; the instance is discarded | Failed |

**Session status (revision 2, review2 N3).** Decision (v0.3 r2): R saves a new session as **Pending** and I saves it as **Paired**, following key confirmation by first use as in TLS 1.3 and Noise. A Pending session:

- sends no frame of any type (§7.3 step 1), and accepts frames normally (§7.4);
- becomes **Paired** in the same store commit as the first frame from I that R accepts under it (§7.4 step 7); R's node then sends RESULT paired to its phone;
- is erased with §8 erasure on DELETE_SESSION, or when a later pairing with the same peer reaches Done on R;
- counts toward the contact limit (§2), and R's phone shows "waiting for the other device" while it lasts;
- is removed only by promotion or by an explicit user action: DELETE_SESSION, or a later pairing with the same peer that the user accepts as a replacement. Decision (v0.3 r3), superseded in revision 4: a 10-minute automatic deletion, which could delete a session that I had saved when the hello was delayed (review check S1). Decision (v0.3 r4): if the session is still Pending 10 minutes after RESULT pending, measured on the phone's clock, the phone asks the user whether to delete it, warns that the other device may still hold the session and will then be unable to reach this one, and advises deleting it on the other device too; it sends DELETE_SESSION only if the user agrees. The node still decides nothing from a clock.
- Decision (v0.3 r4): neither node closes the pairing link at Done. Both phones tell their users to keep the devices connected until R's phone shows "paired" (RESULT paired after promotion), so in the common case the hello promotes R over the pairing link before the ceremony ends; a user may end it earlier, and R then stays Pending until a frame from I arrives by carrier.

Decision (v0.3 r3): commit before transmit applies to flight 4: R's Pending session is in the store before flight 4 leaves, so a crash between the two cannot leave I Paired and R with nothing; if the commit fails, R sends no flight 4 and Fails (rereview R1). If R saves and then crashes before sending, I fails and R holds a Pending session, the case already covered below.

I reaches Done only after verifying conf_R. R sends flight 4 only after verifying conf_I and, in sas mode, after its own user has confirmed the digits. So I's Done implies that R saved a session with the same RK0, and R's promotion to Paired implies that I reached Done. If flight 4 is lost, I fails, R stays Pending, R never sends, and the user deletes the Pending session (when the phone asks, or at any time) or pairs again; no node is left sending under a session its peer does not hold. I sends a RESYNC as its first frame under the new session (the "hello", §7.6; it announces block 1, because no RESYNC announces block 0), over the pairing link while it is still connected and otherwise over the carrier, so R is promoted without waiting for user traffic.

Decision (v0.3), kept: the user interface on both phones must show success before either user treats the pairing as done; revision 2 adds the node-side Pending state above so that this no longer rests on the users alone (review2 N3).

**Re-keying in person.** Running §6 again between the same two devices produces a new session. It replaces the old session only if the user chose "accept and replace" (PEER_VERDICT 0x02), and only when the new pairing reaches Done on that device (I) or the new session is promoted to Paired (R); the old session is then erased (§8). No frame on air can replace a session (threat model TM-2).

### §6.5 Randomness (review G12)

- At every boot the node runs a startup test on its hardware RNG and a continuous test on every draw. Decision (v0.3): the exact test parameters are a Phase 3 choice made from the ESP32-S3 documentation, which is not in the research notes (listed in §15); the behaviour is fixed here: any failure blocks key generation, pairing, ratchet proposals (§9) and Braid key generation (§10), and is shown to the user. Messaging under existing keys continues, because after revision 2 neither sending, receiving nor a store commit draws randomness: message entries are derived (§7.2) and store wrapping keys are derived by a one-way ratchet with a fixed nonce (§8, review2 N5). The only draws after pairing are ratchet proposals (§9), Braid KeyGen and Encaps1 (§10), the first wrapping key of a new store record, and the fresh input of a reseeding store commit (§8); each is blocked by a failed test, and a reseeding commit falls back to the ordinary ratchet.
- Pairing randomness mixes the phone's entropy: `PRK_rng = HKDF-Extract(salt = phone_entropy, IKM = 32 bytes from the node RNG)`, and the i-th value drawn during this pairing is `Expand(PRK_rng, "cairn/v1/pair/rng" || u32(i), L_i)`. Decision (v0.3): a fixed draw order makes pairing reproducible from test vectors. Decision (v0.3 r2): every draw is listed below with its index and length (review2 N15); a draw that does not apply in the current mode is skipped and its index is not reused.

| Device | i | Value | L_i (bytes) | Source of L_i |
|---|---|---|---|---|
| I | 1 | X-Wing ephemeral key-generation seed (epk_xw_I) | 32 | X-Wing decapsulation key is a 32-byte seed (§2) |
| I | 2 | ML-KEM-1024 key-generation randomness (epk_1024_I) | the length taken by the pinned implementation's derandomised key generation | UNSOURCED (§15.2) |
| I | 3 | FrodoKEM-1344 key-generation randomness (epk_frodo_I) | as above, for the pinned FrodoKEM implementation | UNSOURCED (§15.2) |
| I | 4 | n_I (sas mode only) | 32 | §6.2 flight 3 field |
| I | 5 | X-Wing encapsulation randomness for ct_s_R | the length taken by the pinned X-Wing derandomised encapsulation | UNSOURCED (§15.2) |
| R | 1 | X-Wing encapsulation randomness for ct_s_I | as I's draw 5 | UNSOURCED (§15.2) |
| R | 2 | X-Wing encapsulation randomness for ct_ee | as I's draw 5 | UNSOURCED (§15.2) |
| R | 3 | ML-KEM-1024 encapsulation randomness for ct_1024 | the length taken by the pinned implementation's derandomised encapsulation | UNSOURCED (§15.2) |
| R | 4 | FrodoKEM-1344 encapsulation randomness for ct_frodo | as above, for FrodoKEM | UNSOURCED (§15.2) |
| R | 5 | x_0, the X25519 secret of rk0_R | 32 | X25519 key size (§2) |
| R | 6 | n_R (sas mode only) | 32 | §6.2 flight 2 field |

The UNSOURCED lengths are fixed by the implementations Phase 1 pins and are then recorded in the §16 pairing vectors; this document does not state them from memory.
- A device refuses to pair with a certificate whose `xwing_ek` equals its own, and refuses a peer key found on a known-bad list shipped with the firmware (threat model TM-1).

### §6.6 Properties for the model

All roles honest unless stated; "secret" means not derivable by the attacker. The attacker controls the pairing link and every carrier, and never the controller link or the phones (§6.1).

- **P1.** In optical mode, RK0 is secret when the attacker holds every key-exchange secret of the pairing (both static X-Wing seeds, all X25519 and ML-KEM and FrodoKEM secrets) and all flights, but not `os`.
- **P2a.** In optical mode, RK0 is secret when the attacker holds `os` and every key-exchange secret except the X25519 secrets (the X25519 halves of all three X-Wing exchanges).
- **P2b.** In optical mode, RK0 is secret when the attacker holds `os` and every key-exchange secret except the ML-KEM secrets (the ML-KEM-768 halves of the X-Wing exchanges and ML-KEM-1024).
- **P2c.** In optical mode, when the attacker holds `os` and every key-exchange secret except the FrodoKEM-1344 secret, the RK0 of a pairing in which the honest I and the honest R derived the same RK0 is secret. An attacker who is active during the pairing and holds those secrets can impersonate either device, because FrodoKEM is ephemeral and authenticates neither side; FrodoKEM therefore protects only pairings the attacker recorded without impersonating a device. (Dropped if Task 7 removes FrodoKEM; see §15.)
- **Modelling note for P2a and P2b (review2).** An X-Wing decapsulation key is one 32-byte seed, so "every secret except the X25519 halves" cannot be given to the attacker if X-Wing is one abstract KEM. The model must represent X-Wing internally: the ML-KEM-768 and X25519 parts as separately revealable secrets, and the X-Wing combiner over the ML-KEM shared secret, the X25519 shared secret, ct_X and pk_X as the draft defines it.
- **P3.** In optical mode: if I reaches Done, then R saved a Pending session with the same `th`, the same `fp_I` and `fp_R`, the same mode and the same RK0, and each Done of I corresponds to exactly one such run of R (injective agreement); and if R's session is promoted to Paired, then I reached Done in a run with those same values. In sas mode P3 is stated with the SAS comparison modelled as an authentic channel that carries `(th12, n_I, n_R)` from each device to the other user; the 20-bit comparison itself cannot be expressed in the symbolic model, so the grinding resistance of §6.3 is argued there and not shown by the model (review2 N1, P3 row). The flight-4-loss run (I Failed, R Pending, never promoted) is in scope: P3 must hold with no Done of I matching it, and R must never send under it.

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
| 0x05 | RESYNC | resync chain | resync position and acknowledgement (§7.6) |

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
| block | 4 | u32 block index j that this RESYNC announces; the sender's next message frame in that chain is entry (j, 0) |
| ack_epoch | 4 | u32 classical epoch of the newest receive chain in which the sender has accepted a frame from the peer (in a reply under §7.6 rule (f), the epoch named in the flagged RESYNC) |
| ack_block | 4 | u32 the sender's current block b in that receive chain (§7.5) |
| flags | 1 | 0x00, or 0x01 = "capped: this sender is waiting for your acknowledgement" (§7.6); other values are invalid (M-06) |

Total: 17

Decision (v0.3 r2): the acknowledgement fields and the capped flag let each sender cap how far it runs ahead of what the peer has received, and let a capped sender ask for a fresh acknowledgement (§7.6, review2 N4); 9 more bytes on a rare control frame.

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

1. If the session is Halted (§10, §13) or Pending (§6.4), refuse to send. If entering the next block would break the send cap of §7.6, queue the message and show "waiting for peer" (M-10).
2. Take the next unused entry `(j, i)` of the current sending chain (§9 says which epoch). If `i = 0` this enters a new block: derive the block as in §7.2, and first write `send_lease = j + 1` to the store (§7.5). If the §7.6 rules call for a RESYNC at this block, send it first.
3. Build the plaintext for the type; `frame = type || tag || AEAD-Seal(key, nonce, type || tag, plaintext)`.
4. Erase the entry, advance the position, and commit the state store (§8). Only after the commit succeeds, hand the frame to the carrier. Decision (v0.3): commit before transmit, so a power loss can skip a counter but never reuse one (R5).

### §7.4 Receiving

1. If the frame is shorter than 21 bytes, reject (M-01).
2. If `type` is not 0x01 to 0x05, reject (M-02).
3. Look up `tag` in the tag table: the union, over all contacts, of the tags of every held entry (live chains, look-ahead and skipped) and every held resync entry. No match: reject silently (M-03). This is the common case for frames meant for others.
4. Try `AEAD-Open` with each matching entry, at most 4 candidates in table order. Decision (v0.3): 4 bounds the work an unlucky collision or an attacker's guessed tag can cause per frame. If none opens, reject (M-04) and keep the entries, because a corrupted copy must not destroy the key for the genuine frame.
5. If the key source does not fit the type (a RESYNC type opened with a message entry, or another type with a resync entry), drop (M-05).
6. Validate the plaintext for its type (lengths, §9 proposal rules, §10 object rules, §11 chunk header). Failure: drop (M-06 and §13), erase the entry.
7. Erase the entry, update chain windows (§7.5), update §9 and §10 state, promote a Pending session to Paired (§6.4), and commit the state store (§8). Exception: a reopened kept RESYNC entry (§7.6) changes no stored state, so it commits nothing and writes nothing to flash. Only after the commit succeeds, deliver the body to the user. Decision (v0.3): commit before deliver, so a power loss cannot make a frame acceptable twice (R5, M2).

Tags are pseudorandom 4-byte values. They are not guaranteed distinct; step 4 handles collisions. A replayed frame finds no tag because its entry has been erased. A frame with a random tag matches some held tag with probability (number of held tags) / 2^32; for example 64 contacts, each with two live receive chains of 64 message tags and 256 resync tags plus 64 skipped entries, hold 45,056 tags, about 1.05 x 10^-5 per random frame (review2 N20; this author's arithmetic). The worst case is a proposer, which holds three receive chains (§9.2): 64 x (3 x (64 + 256) + 64) = 65,536 tags, about 1.5 x 10^-5 (rereview R17). A match costs at most 4 AEAD trials and is then rejected (M-04).

### §7.5 Windows, skipped keys, counter lease

- **Look-ahead.** For each live receive chain the receiver holds the unused entries of its current block b (initially 0) and of block b+1, and `BK_(b+2)`. When it accepts a frame from block b+1, it sets `b := b+1`, derives the new block b+1 from the held block key, erases that block key and holds the next. Recognition therefore reaches 33 to 64 positions ahead. Decision (v0.3): two blocks of look-ahead cover one lease skip (at most 31 counters) plus a run of lost frames, and keep the tag table at most 64 entries per live chain.
- **Skipped keys.** Unused entries of blocks below b are skipped keys. A contact holds at most 64 skipped entries across all its live and retained chains (design:23); when a 65th would be kept, the entry with the lowest counter in the oldest epoch is erased. Decision (v0.3): oldest-first eviction keeps the most likely late arrivals.
- **Stored versus derived (review2 N8).** Decision (v0.3 r2): the store holds, per live receive chain, the unused entries of block b and the block key `BK_(b+1)`; on load the node derives the entries of block b+1 and `BK_(b+2)` into RAM only. All entries of block b+1 are unused, so holding `BK_(b+1)` instead of its entries exposes no used entry (R3). When a frame of block b+1 is accepted, the next commit stores the unused entries of the new block b and the new `BK_(b+1)`.
- **Jump cap.** A receiver never derives more than one block ahead of b except through a RESYNC frame (§7.6). An unauthenticated frame can therefore cost at most 4 AEAD trials and no hashing (review F3 CPU denial of service).
- **Counter lease.** `send_lease` is the first block not yet entered. On boot, a sender resumes at block `send_lease` of each sending chain, skipping the rest of the block it was in, and sends a RESYNC announcing that block first (§7.6). This keeps the design's lease (design:73) as a second barrier; because §7.3 commits before every transmission, the lease costs at most 31 skipped counters per reboot.
- **Retention across epochs (review G3).** When a new classical epoch's receive chain accepts its first frame, the previous epoch's receive chain is retained until 64 frames have been accepted in the new epoch, or until a further epoch begins, whichever is first; its unused entries count toward the 64 skipped-key cap. Decision (v0.3): one retained epoch covers store-and-forward reordering across a single ratchet step; each retained epoch is a stated exception to forward secrecy (threat model).

### §7.6 Resync (review F3; revised for review2 N4)

```
resync_entry(j) = Expand(RSK_d,c, "cairn/v1/resync/msg" || u32(j), 48)   same layout as a message entry
```

Decision (v0.3 r2): a RESYNC entry is a function of the block it announces, not of a separate counter. Version 0.3 let the receiver recognise only 16 consecutive RESYNC entries, so 16 lost RESYNCs, through a partition, a dropping relay or 16 reboots, killed the session for good (review2 N4). Decision (v0.3), superseded in revision 2: a receiver window of 16 resync entries. Decision (v0.3), adapted: a RESYNC after 32 unanswered frames, matching the block; it survives as rule (b) below. Revision 2 bounds how far a sender may run ahead of what the peer has acknowledged, and gives the receiver a window wider than that bound, so loss alone never moves a sender out of the receiver's reach.

- **Sending a RESYNC.** A RESYNC always announces the block it starts, and never block 0. Decision (v0.3 r3): a sender at position (0, 0) of a chain moves to block 1 first, because the receiver's window starts at b + 1 = 1 (rereview R2). If the sender is in the middle of block j0, it first moves to block j = j0 + 1 (the rest of j0 is skipped, as with the lease), enters j as in §7.3, and sends RESYNC(epoch c, block j, ack fields) under `resync_entry(j)`; its next message frame is entry (j, 0). At the start of a block (i = 0) it uses that block without skipping. Each resync entry is therefore used for at most one plaintext. A byte-identical retransmission of the last RESYNC frame sent is the same ciphertext, not a second use.
- **Acknowledgement fields.** `ack_epoch` is the newest classical epoch in which this party has accepted a frame from the peer, and `ack_block` is its current b in that chain (§7.5). In a reply under rule (f), they name instead the epoch in the flagged RESYNC's `epoch` field and this party's b in that chain. Decision (v0.3 r3): a proposer has already computed the receive chain for c+1 (§9.1), so "newest chain held" named an epoch the peer might not yet be sending in, and the peer never raised A (rereview R4). Call the `ack_block` of the last RESYNC a party sent its **last report** L.
- **When to send.** (a) After every boot, once per live sending chain, at the leased block, before any other frame. (b) At the start of a block, when no authenticated frame has been received from the peer since the previous block began. (c) When b in the newest receive chain for the peer has advanced 64 or more blocks beyond L. (d) The hello: I's first frame under a new session (§6.4). (e) On becoming capped (below), once, with the capped flag set. (f) The reply rule below. (g) On accepting a RESYNC from the peer whose `ack_epoch` is this party's current sending epoch and whose `ack_block` A satisfies j >= A + 2, where j is this party's current sending block: send a RESYNC at the next block start, at most once per block. Decision (v0.3 r3): rule (g) reacts to a peer that reports it is behind, so a link that works in one direction only does not silently lose this party's later frames outside the peer's look-ahead (rereview R3). Decision (v0.3 r2): (b) uses a block the sender is entering anyway; (c) keeps the peer's view of this side's progress at most 63 blocks stale while frames get through.
- **Send cap.** Let A be the largest `ack_block` received from the peer in a RESYNC whose `ack_epoch` equals this sender's current sending epoch; A = 0 when an epoch begins. A sender MUST NOT enter a block j >= A + 240 for a user frame, chunk or ACK; a sender that would need to is **capped**. A capped sender queues outgoing messages, shows "waiting for peer", sends one fresh RESYNC under rule (e), and then retransmits its most recent RESYNC byte-identically at the carrier's pacing until it is no longer capped. Decision (v0.3 r3): every RESYNC sent while capped carries `flags` = 0x01, whatever rule sent it, and the frame retransmitted is always the most recent one, because the peer's window floor moves past older ones (rereview R5). Fresh RESYNC frames of a capped sender (rules (c), (e) and (f)) may use blocks up to j = A + 255 and no further.
- **Receiver window.** For each live receive chain the receiver holds the tags of `resync_entry(j)` for j from w to b + 256, where w is one more than the larger of b and the last RESYNC block it accepted in that chain; it also keeps the entry of the last RESYNC it accepted from the peer in that chain, as part of the hot record, so that a retransmission of it is recognised. Decision (v0.3 r3): the kept entry is dropped as soon as a DATA, DATA_RK, CHUNK or ACK frame from the peer is accepted in that chain, because a capped peer sends none of these (rereview R6). Tags are kept in RAM; a matching entry's key and nonce are derived from `RSK_d,c` on match. Decision (v0.3 r2): W = 256 blocks is 1 KB of tags per chain (256 x 4 bytes) and costs at most 256 Expand calls to rebuild after a boot or a window move.
- **On receipt** of an authenticated RESYNC (epoch c', block j', ack fields, flags): if c' is not a live receive epoch, or j' >= 2^19, drop (M-07). If `j' > b + 1`, set `b := j'` by walking the block chain (one Expand per block, at most 255), derive blocks j' and j'+1, and treat the unused entries of the old blocks b and b+1 as skipped keys. Otherwise change no position. In every case: raise the window floor past j'; raise A to `ack_block` if `ack_epoch` equals the receiver's current sending epoch and `ack_block` is larger; replace the kept last-RESYNC entry by this one. A retransmission of the kept entry opens again and changes nothing except through rule (f). Any older RESYNC finds no tag.
- **Reply rule (f).** On accepting a RESYNC whose `flags` is 0x01 (fresh or a retransmission), the party replies once per accepted frame: with a fresh RESYNC if its b for that chain is now larger than its last report L, and otherwise with a byte-identical retransmission of its last RESYNC. The reply carries `flags` = 0x01 only if the replying party is itself capped. Replies to retransmissions of the kept entry are rate-limited: at most one reply per 60 seconds of the node's monotonic timer, the interval doubling after each such reply up to one hour, and reset to 60 seconds when any other authenticated frame from the peer is accepted. Decision (v0.3 r3): a timer-based limit keeps a genuine capped peer recoverable (a lost reply is retried at the next interval), while a replayer of a recorded flagged frame gets at most 6 replies in its first hour (at 0, 60, 180, 420, 900 and 1,860 seconds) and one per hour after; the monotonic timer is used for rate only, never for a security decision, like the pacing of §12 (rereview R6). Decision (v0.3 r4): the limiter state lives in RAM only; it is not part of any store record and restarts at 60 seconds when the node boots (review check S3). Recovery speed (review check S2): a genuine capped peer's retransmissions and an attacker's replays are the same bytes and share this limiter, so if every reply is lost for about 31 minutes (the sixth reply falls at 1,860 seconds), further replies come at most once per hour until any other authenticated frame from the peer is accepted or the replying node reboots; a lost-reply episode therefore delays recovery by up to about one hour per further attempt. This is a latency cost, not lost liveness; the Phase 1 asymmetric-link simulation measures it (§15.3). Decision (v0.3 r4): the reviewer's optional mitigation (a capped sender periodically sends a fresh flagged RESYNC, which resets the peer's limiter) is not adopted, because each fresh RESYNC uses one of the 15 headroom blocks above A + 240 that rules (c), (e), (f) and (g) also need, so it would bound recovery attempts by headroom rather than improve it; it remains an option if Phase 1 measures the latency as unacceptable. Decision (v0.3 r2): replies are sent only to a sender that says it is capped, so two parties that are not capped never answer each other, and two capped parties stop once each reply has raised the other's A.
- **What this gives, stated as claims to test.** (1) A sender never enters a block at or beyond A + 256, and A is never larger than the receiver's b, so every RESYNC frame it emits lies inside the receiver's resync window, whatever is lost in between; message frames are recognised only in blocks b and b+1 until a RESYNC lands (rereview R14). Loss, partitions and dropping relays then delay delivery and may hold a sender at its cap; by this argument they do not make the session unrecoverable on air. (2) A sender that never hears from its peer stops after 240 blocks (7,680 frames) of an epoch. (3) Liveness: a capped sender X keeps retransmitting its flagged RESYNC at block j_X <= A + 255. Once one copy reaches the peer Y, it is inside Y's window, Y's b becomes at least j_X - 1, and Y replies with a RESYNC whose `ack_block` is Y's b; when a reply reaches X, A rises to at least j_X - 1, so X may again enter blocks up to j_X + 238 and is no longer capped. If the reply is lost, X's next retransmission triggers another. This is an argument, not a proof. Decision (v0.3 r3): (1) is a safety bound checked as an assertion in Phase 1; (2) and (3) are liveness claims, which ProVerif does not prove (reviewer's recollection, rereview R11), so they are checked only by the Phase 1 partition, dropping-relay, asymmetric-link and reboot simulation (§15.3). (4) An attacker who replays the kept flagged RESYNC makes the peer answer at most as the rate limit above allows, and not at all once the peer has sent a user frame: a bounded airtime cost, listed as a residual risk in the threat model.

### §7.7 Properties for the model

- **M1 (forward secrecy, R3).** Take a frame accepted by the receiver. If both parties' full states are revealed at a time after the sender sent it and the receiver accepted it, the key and nonce of that frame's message entry stay secret, and so does the entry itself (its tag is public: it travels in clear, §7.1). Exceptions the model must not count against M1, because they are stated: entries still held as skipped keys or look-ahead (at most 64 skipped entries per contact and two blocks of look-ahead per live receive chain, §7.5); chains of a retained epoch (one, §7.5); and RESYNC frames of an epoch whose `RSK_d,c` is still held, because resync entries derive directly from it for the whole epoch, so a later capture recovers past RESYNC plaintexts (epoch, block and acknowledgement numbers, no user data; review2 N30).
- **M1 erasures the model must include (review2 N6).** "Full state" is the content of the §8 records plus RAM. It never contains: `RK_c` after `S_(c+1)` is computed (§9.1); `S_c` after its five values are derived; a used entry; a block key of an entered block; `PRK_rng`, node pairing randomness, `os`, `K_conf`, `B_init`, `n_I`, `n_R` after the points listed in §6.3; a wrapping key of a generation below the loaded one (§8).
- **M2 (authentication and no replay, R5, R9).** If a party delivers a body from a frame it accepted under session s, direction d, classical epoch c and counter n, then the peer in session s sent exactly that type, tag and plaintext at (d, c, n), and the party delivers at most one body for (s, d, c, n). Out of the symbolic model, stated so the modeller does not guess (review2): the commit-before-transmit and commit-before-deliver ordering across power loss (§7.3, §7.4; tested in Phase 1 by power-loss injection), and tag collisions with the 4-candidate rule (§7.4; abstracted as distinct tags). The kept last-RESYNC entry (§7.6) opens a retransmission again; RESYNC delivers no body, so M2 is unaffected.

## §8 State store and erasure

**Status: PROVISIONAL (controller's ruling, revision 3).** The record layout, commit order, boot rule and erasure rules of this section are normative for Phase 1's host implementation. The cost of rewriting a hot record of up to about 12 KB on every frame is unmeasured until Phase 3. A Phase 3 result forces a redesign of this section if any of these holds: a commit (slot program, record program, destroy) takes longer than the shortest interval at which the node must send or accept frames under its §12 profile; the measured flash endurance divided by the commits per frame gives a lifetime below the product target Bobby sets; or the Phase 3 flash dump recovers a destroyed wrapping key or a superseded record's plaintext. The on-air formats of §1 to §7 and §9 to §16 do not depend on this layout.

ESP32 flash marks deleted data as erased without destroying it (review F1). All session state (chains, entries, ratchet keys, Braid state, windows, leases) is therefore stored only encrypted under **wrapping keys** that change on every commit, and an old wrapping key is destroyed in a key region the firmware really erases.

**Records (revision 2, review2 N8).** Decision (v0.3 r2): the store is split so that a frame rewrites only what it touches.

- One **global record** (record_id 0): the session table (peer fingerprint, record index and status for up to 64 sessions, §2) and node-wide settings.
- Per session s (s = 0 to 63) a **hot record** (record_id 2s+1): message chains, entries, windows, leases, resync state and counters. It is rewritten on every frame sent or accepted for that session.
- Per session a **cold record** (record_id 2s+2): the classical ratchet state (§9), the Braid state (§10), the absorb queue, `th`, `fp_I`, `fp_R` and the trust level. It is rewritten only when one of these changes. Its key and slot index are held inside the hot record, so it needs no key slot of its own.

The global record and every hot record each have their own wrapping-key ratchet and key slots. Partial chunk reassembly is never stored (§11). Decision (v0.3 r3): key slots and record slots live in raw flash managed by the application, not NVS, and a record slot is erased before it is written again (rereview R9).

#### Frame: state record

| Field | Bytes | Description |
|---|---|---|
| version | 1 | 0x01 |
| record_id | 2 | u16: 0 global, 2s+1 hot record of session s, 2s+2 cold record of session s |
| generation | 8 | u64; for the global and hot records, the wrapping-key generation; for a cold record, a counter that increases by 1 on every write |
| ciphertext | 0 | variable: AES-256-GCM-SIV of the serialized state |
| aead_tag | 16 | Authentication tag |

Total: 27

`AAD = "cairn/v1/store/record" || version || record_id || generation`; nonce = 12 zero bytes; key = the wrapping key of that generation (global and hot records) or the cold key named in the hot record (cold records). Each record_id has two record slots. A new generation is always written into the slot that does not hold the generation currently loaded, so the loaded record is never overwritten (Decision (v0.3 r2): after a boot that loaded generation H-1, the slot of H holds a damaged record and is the one reused).

#### Frame: wrap key slot

| Field | Bytes | Description |
|---|---|---|
| record_id | 2 | u16 record this key encrypts (global or hot only) |
| generation | 8 | u64 generation this key encrypts |
| wrap_key | 32 | AES-256-GCM-SIV key |
| check | 8 | First 8 bytes of SHA-256 of the label `cairn/v1/store/slot` followed by record_id, generation and wrap_key; a slot whose check does not match is invalid |

Total: 50

Decision (v0.3 r3): a check value over the slot's own fields, so a torn or partly programmed slot is recognised as invalid without relying on what a torn write leaves in flash (rereview R7; erased-flash behaviour is not in the notes). The check reveals nothing useful about wrap_key beyond what the slot itself holds.

**Key ratchet (revision 2, review2 N5).**

```
wk_0     = 32 bytes from the node RNG, drawn when the record is created
wk_(g+1) = Expand(wk_g, "cairn/v1/store/next", 32)                                    ordinary commit
wk_(g+1) = Expand(HKDF-Extract(salt = wk_g, IKM = 32 fresh RNG bytes), "cairn/v1/store/next", 32)   reseeding commit
cold key written together with hot generation g+1 = Expand(wk_(g+1), "cairn/v1/store/cold", 32)
```

Decision (v0.3 r2): a one-way ratchet with a fixed nonce, so a commit draws no randomness and a dump at generation g cannot recover the key of any earlier generation. Every key encrypts exactly one record write; the boot rule below makes sure a generation is never written twice after a power loss, and AES-256-GCM-SIV's nonce-misuse resistance is a second barrier if that rule fails. A record is created only when the RNG test has passed (pairing Done or Pending for a session; first boot for the global record). Decision (v0.3 r3): a hot record's commit is a reseeding commit at each completed Braid epoch of that session, and every commit of the global record is reseeding, whenever the RNG test passes; with a failed test the ordinary ratchet is used. This bounds what one state copy at time t yields: later wrapping keys are derivable only until the next reseed, so a second capture cannot decrypt surviving record remnants written after it (rereview R9).

**Commit procedure for record r from generation g to g+1:**

1. Derive `wk_(g+1)`. Write the slot (r, g+1) into an erased location of the key ring, in a different erase sector from the slot (r, g).
2. If the cold record of this session changes: write it, under the cold key derived from `wk_(g+1)`, into the cold slot that the hot record of generation g does not name.
3. Write the record of generation g+1 (for a hot record, naming the current cold key and cold slot) into the record slot that does not hold generation g.
4. Destroy the key slot (r, g).

Decision (v0.3): new key, record, destroy old key in that order, so every power-loss point leaves one loadable generation. Decision (v0.3 r2): the cold record is written between key and hot record, so a power loss before step 3 leaves the old hot record naming the old cold record, which is untouched; the old cold record is then readable only through a hot record whose key is destroyed at step 4.

**Boot (revision 2, review2 N7).** For each record r in the global record's table (and the global record itself):

1. Consider only valid key slots of r (check matches). Let H be the highest generation among them. Load the highest generation G <= H whose record opens under its own valid slot, searching every valid slot of r, not only H and H-1. If none opens, the record is lost (S-01). Decision (v0.3 r3): a double power loss (a commit stopped after step 1, then the boot commit stopped after its step 1) leaves two newer valid slots with no record, while generation G and its slot are intact, because lower slots are destroyed only after a boot commit completes (rereview R7).
2. Before any frame is sent or accepted, and before any other commit, commit the loaded state as generation H+1 (deriving `wk_(H+1)` from `wk_H`, the highest valid slot), and only after that commit completes destroy every key slot of r with a generation below H+1, and every invalid slot.
3. Destroy the key slots and record slots of any record_id that the global record does not list (left over from an interrupted creation or deletion).

Decision (v0.3 r2): the boot commit always moves past every generation that may have been partly written, so no generation's key is used for two different writes, and no older key survives a boot (review2 N7: in v0.3 a power loss between steps 3 and 4 left key g alive with nothing to destroy it).

- **Destroying a key slot.** The key ring is a raw flash region of at least two erase sectors, managed by the application, not NVS. New slots are written only into erased locations, and never into the sector that holds the slot they supersede. Destroy is either (a) programming every byte of the slot to zero, where the flash and its encryption mode permit writing over programmed cells, or (b) where they do not, copying every other live slot of that sector into erased locations of another sector and then erasing the sector. Which applies on the ESP32-S3 with flash encryption is unverified (§15). The rule is fixed: after Destroy, no copy of the key may be recoverable from a full flash dump (R10, Phase 3).
- **Session creation (rereview R13).** Decision (v0.3 r3): a new session's hot record (generation 0, its key slot and its cold record) is written first, and the global record listing it is committed after; a power loss in between leaves an unlisted record, which boot step 3 destroys. Decision (v0.3 r4): if the commit fails while the node is running (P-15), the node destroys the unlisted record's key slots and record slots at once, and boot step 3 remains the backstop (review check S6).
- **Per-commit flash work (review2 N7), for Phase 3 to size wear.** One slot program (50 bytes), one record program (the record's size, below), plus for a cold change one cold record program; then either one slot zero-program (case a) or up to S - 1 slot copies and one sector erase, where S is the number of slots per erase sector (case b). The boot commit adds the same once per record per boot. Sector size and S are not in the research notes (§15.2).
- **Record size bound (review2 N8; this author's arithmetic from §2 sizes, not measured).** A hot record holds at most: two sending chains (current and proposed), each with up to 32 unused entries of 48 bytes, its next block key, its RSK, its last RESYNC frame (38 bytes) and position counters, at most 1,700 bytes each; three receive chains (retained, current, newly computed), each with up to 32 stored entries, `BK_(b+1)`, its RSK and positions, at most 1,616 bytes each; 64 skipped entries of 56 bytes (entry plus epoch and counter), 3,584 bytes; and at most 100 bytes of status, cadence counters and A values. That is at most 11,932 bytes of plaintext (2 x 1,700 + 3 x 1,616 + 3,584 + 100). A cold record holds at most the Braid decapsulation key (2,400 bytes, the standard form: FIPS 203 Table 3, §2; `libcrux-ml-kem` 0.0.11 `key_pair_compressed_len()`, equal to the ACVP `dk` in `spikes/incremental-mlkem/RESULT.md` check 4a), its own HDR, EK, CT1 and CT2 objects for re-emission (96 + 1,152 + 960 + 160 bytes), the authenticator keys (64 bytes), two queued output keys with their epochs, and about 300 bytes of ratchet state: about 5.2 KB, plus the ek receiver's Encaps1 state of 2,080 bytes (revision 6: `libcrux-ml-kem` 0.0.11 `encaps_state_len()`, `src/mlkem.rs:59`, 1,536 + 512 + 32 bytes for ML-KEM-768, printed by `spikes/incremental-mlkem/tests/kat.rs` test `sizes_match_spec_table`): about 7.3 KB in all. The global record is about 2.2 KB for 64 sessions. Whether rewriting up to about 12 KB per frame is feasible on the ESP32-S3 flash is a Phase 3 measurement (§15.3); the redesign criteria are at the top of this section.
- **Session deletion (review2 N17).** On DELETE_SESSION (§6.1) the node commits the global record without the session, then destroys every key slot of the session's hot record (which makes its hot and cold records unreadable), discards its reassembler (§11) and its RAM state, and sends RESULT. A power loss in between is finished by boot step 3. Deletion is irreversible.
- **No restore and no rollback (review G4).** Ratchet state is never written to backups, never exported, and never restored from an older copy. A node that finds no loadable generation marks each affected session "lost" and requires re-keying in person (§6). Decision (v0.3): a recovered session beside the paired one, as the design proposes, needs cold contact, which is Phase 2; until then the only recovery is in person.
- **Whole-image rollback (review2 N21).** An attacker who copies the entire flash and writes it back later restores an older generation together with its still-valid keys; the node cannot tell, so it would reuse message entries on send and accept old frames again on receive. Nothing in v0.3 detects this. It is a stated residual risk (threat model). Phase 3 must evaluate a monotonic counter outside the flash (for example eFuse or a secure element; their availability and limits on the ESP32-S3 are UNSOURCED here), bound into the global record's AAD.
- **Memory (review G6).** There is no stock of pre-shared PQ keys. RAM per contact holds the decrypted hot and cold state, the tags of §7.4 (up to 64 look-ahead and 256 resync tags per live receive chain, plus skipped entries), and at most two reassembly buffers (§11). Measured sizes for 64 contacts are a Phase 3 deliverable (§15).
- **Wear (review N3).** One hot-record commit per frame sent or accepted, with the flash work listed above. Flash endurance is not in the research notes; it is measured in Phase 3 (§15).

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

`S_c` is erased once these five values are derived. `RK_c` is erased in the same commit that computes `S_(c+1)`: by the proposer when it makes the proposal, and by the receiver when it accepts it (review2 N6). `th`, `fp_I`, `fp_R` are the session's pairing values, kept for the session's life (they are public). A dh output of 32 zero bytes rejects the proposal (§13 R-03).

**Absorption.** Both parties keep an ordered queue of Braid output keys not yet absorbed. `absorb = 0x01` means "absorb the oldest key in the queue". The proposer sets it only if that key is **confirmed** for the proposer (§10.4). The receiver must hold that key (confirmed or not); otherwise the proposal is invalid. Decision (v0.3): one flag byte instead of an epoch number works because keys are absorbed strictly in order inside totally ordered steps, so "oldest unabsorbed" names the same key on both sides. Decision (v0.3 r2): the proposer pops the queue (and erases the popped key once `S_(c+1)` is computed) at proposal time, in the same commit that computes `S_(c+1)`; the receiver pops when it accepts the proposal. Both pops therefore happen at the same step of the total order (review2 N12).

**Cadence (review G1).** The turn holder starts a proposal with its next DATA frame when either (a) it has sent 32 frames in its current sending epoch, or (b) its oldest unabsorbed Braid key is confirmed. Decision (v0.3): (a) bounds the 33 extra bytes to frames sent while a proposal is unanswered, and (b) makes post-quantum healing take effect at the first opportunity.

**Repetition (review F2).** The proposer repeats the same proposal (same `X_(c+1)`, same `absorb`) in every DATA frame, as DATA_RK, until it receives a frame under epoch c+1. The proposer keeps sending under epoch c until then, so the peer can always read it. It computes `S_(c+1)` when it makes the proposal, so it can already recognize the peer's epoch c+1 frames.

### §9.2 State machine

Per party. `cs` is the epoch of its sending chain. Receive chains for the peer's direction are held for every epoch from the retained one (§7.5) to the newest computed. "Frame under c" means a frame whose tag matched an entry of the peer's chain of epoch c. Events: `SEND` (user sends a message), `RX_D(c)` (DATA, CHUNK, ACK or RESYNC accepted under c), `RX_P(c, X, a)` (DATA_RK accepted under c with key X and absorb a), `LIMIT` (sending chain reaches counter 2^24 - 1).

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| Wait (cs = c, peer's turn) | SEND | none | Send DATA under c | Wait |
| Wait | RX_D(c) or RX_D(c-1) | none | Deliver per type | Wait |
| Wait | RX_P(c, X, a) | a in {0,1}; if a = 1 the queue is non-empty; X25519(x_c, X) is not all zero | If a = 1 pop the queue; compute S_(c+1); store X_(c+1) = X; erase x_c, RK_c and the popped key; cs := c+1; deliver body | Turn |
| Wait | RX_P(c, X, a) | any guard fails | Drop; halt the session (§13 R-02, R-03) | Halted |
| Wait | RX_P(c-1, X, a) | none (this party proposed c, so the peer has no proposal to send under c-1) | Drop; halt (§13 R-01) | Halted |
| Wait | LIMIT | none | Refuse to send; show "waiting for peer" | Wait |
| Turn (cs = c, own turn, no proposal) | SEND | cadence (§9.1) not met, or RNG test failed | Send DATA under c | Turn |
| Turn | SEND | cadence met and RNG test passed | Generate x_(c+1); fix absorb; if absorb = 1 pop the queue; compute S_(c+1) and all epoch c+1 chains; erase RK_c and the popped key; commit; send DATA_RK under c | Proposing |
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

Rows that name epoch c-1 do not apply when c = 0 (review2 N29); at c = 0 there is no epoch -1, and frames that would be under it have no tags. A party's own secret `x_(c+1)` is kept until it receives the proposal for c+2, which needs it, and is then erased. Frames under epochs that are neither live nor retained have no tags and are rejected at §7.4 step 3.

Decision (v0.3): an authentic but invalid proposal halts the session instead of being skipped, because only a party holding the session keys can produce it, and that is either a bug or an attacker with a state copy (fail closed, D6).

## §10 ML-KEM Braid

Cairn adopts the ML-KEM Braid of Signal's sparse post-quantum ratchet as specified (fetched 2026-11-17; design:82; review B1): a fresh ML-KEM-768 key each epoch, the incremental ML-KEM functions `KeyGen`, `Encaps1`, `Encaps2`, `Decaps`, the authenticator with `KDF_AUTH`, `KDF_OK`, `MacHdr`, `VfyHdr`, `MacCt`, `VfyCt`, and the state names and transitions of the Braid specification. Signal's code is not used (AGPL-3.0, `docs/roadmap.md:52`).

Cairn changes the following, each declared where it is made (review2 N24 found that v0.3's "changes only what the Braid leaves to the implementer" contradicted the body):

1. Parameter strings (§10.1), which the Braid leaves to the implementer.
2. Transport: Cairn's chunker and CHUNK and ACK frames replace the Braid's encoder and message framing (§10.2; the Braid allows other encoders, its §3.6).
3. Transition 13 is triggered by an ACK of CT2(e) or by the peer's proposal absorbing K_pq(e) (ABS(e)), not by any message of epoch e+1 (§10.2, §10.3).
4. A MAC or hash failure halts the whole Cairn session instead of negotiating a new Braid session (§10.3).
5. In transition 5 the authenticator update is computed into a temporary and committed only if VfyCt passes (§10.3).
6. Output keys are used only through absorption by a later classical step (§9, §10.4).
7. Transition 9 does not occur in Cairn: completion of EK sending is tracked by the ek sender's state, so the Braid transition that marks it is never taken (review2 N28).
8. Revision 6: the header hash `hek` is SHA3-256 of ek_vector followed by ek_seed, not of ek_seed followed by ek_vector as the Braid text writes it (§10.2).

### §10.1 Parameters

- `PROTOCOL_INFO = "cairn/v1/braid_mlkem768_hmac-sha256"`. The Braid spec defines PROTOCOL_INFO as protocol identifier, KEM name and MAC name joined by `_`, and leaves the strings to the implementer.
- KEM ML-KEM-768 (incremental form, pinned below); MAC HMAC-SHA-256, MAC_SIZE 32; epoch u64 big-endian (§2).
- Initialisation: I runs `InitAlice` and R runs `InitBob`, both with epoch 1 and shared secret `B_init` (§6.3), and each erases `B_init` in the same commit (review2 N6). Decision (v0.3): I is the first ek sender; roles then alternate every epoch as the Braid specifies.
- **Library gate (controller's ruling, revision 3).** The Braid needs incremental ML-KEM operations (a key split into header and vector, and encapsulation in two parts) that the standard FIPS 203 interface does not provide. The project's primitives crate currently uses RustCrypto `ml-kem` 0.3.4 for standard ML-KEM and X-Wing (as stated by the controller); that crate is not used for the Braid. `libcrux-ml-kem` is the candidate for which the reviewer and this author found evidence (below). The library question is decided by a spike at the start of Phase 1, not in this document. Decision (v0.3 r3): Phase 1 may not begin the Braid implementation until that spike has shown a maintained, permissively licensed, `no_std` implementation of the incremental construction pinned here passing known-answer vectors; if none exists, §10 returns to design. Decision (v0.3 r4): those vectors must come from a source independent of the crate under test: the standard ML-KEM-768 known-answer vectors for every operation that reduces to standard ML-KEM-768 (key generation from a seed, and decapsulation where ct1 followed by ct2 is a standard ciphertext), and, for the incremental operations, vectors from a second implementation of the incremental construction if one exists; vectors produced only by the crate under test do not satisfy the gate (review check S5).
- **Gate closed (revision 6).** The spike of 2026-11-17 and 2026-11-18 (`spikes/incremental-mlkem/RESULT.md`; re-run by the controlling session, `stages/00_design/output/decisions.md`, "Incremental ML-KEM spike") passed the gate for `libcrux-ml-kem` =0.0.11 with default features off and features `mlkem768` and `incremental`: licence Apache-2.0, releases 0.0.6 to 0.0.11 published on 2026-01-22, 2026-02-12, 2026-03-19, 2026-05-13, 2026-07-15 and 2026-10-07 (`RESULT.md` check 1a), pre-1.0 with no declared minimum Rust version; `cargo build --manifest-path spikes/incremental-mlkem/Cargo.toml --lib --target riscv32imac-unknown-none-elf --locked` exits 0 on Rust 1.99.1 without the standard library and without `alloc` (compile only; nothing ran on a RISC-V core). Independent vectors are the NIST ACVP ML-KEM-768 files committed under `crates/cairn-primitives/tests/vectors/` and RustCrypto `ml-kem` 0.3.4 as a second implementation (`spikes/incremental-mlkem/tests/kat.rs`, 7 passed); no second implementation of the incremental construction with published vectors was found, so the incremental split is checked only through what reduces to standard ML-KEM-768, as the rule above allows. One build-only dependency reached only under a `cfg` that no normal build enables, `libloading` (ISC), needs the licence exception of ruling 3 of "Rulings made under the standing approval" (`decisions.md`). Verified facts: the 64-byte header (`pk1`) is ek_seed, the last 32 bytes of the FIPS 203 encapsulation key, then hek = `SHA3-256(ek_vector || ek_seed)` (10 of 10 ACVP key generation cases; §10.2); the 1152-byte ek vector (`pk2`) is the first 1152 bytes of that key; the ciphertext parts are 960 and 128 bytes; `ct1 || ct2` is a standard ML-KEM-768 ciphertext (with the ACVP randomness it equals the ACVP ciphertext and secret in 5 of 5 cases, and it decapsulates under RustCrypto `ml-kem` in 10 of 10, and the reverse in 10 of 10); the Encaps1 state is 2,080 bytes and the standard-form decapsulation key 2,400 bytes (§8). The exact functions and their signatures are listed in `RESULT.md`, "Exact incremental API".
- **Incremental ML-KEM, candidate (review2 N11).** Decision (v0.3 r2): the Braid's `KeyGen`, `Encaps1`, `Encaps2` and `Decaps` are specified against the incremental ML-KEM-768 interface of `libcrux-ml-kem` version 0.0.11 as the candidate (crates.io record fetched 2026-11-17: published 2026-10-07, licence Apache-2.0, feature `incremental`). Its authors document the incremental module as "a non-standard API" (`libcrux-ml-kem/src/mlkem768.rs`, fetched from the main branch, not from the 0.0.11 tag). Functions seen there: `KeyPairBytes::from_seed`, `pk1`, `pk2`, `validate_pk_bytes`, `encapsulate1`, `encapsulate2`, `decapsulate_incremental_key`, with first and second ciphertext parts of 960 and 128 bytes. Their signatures and key layouts were not visible in what was fetched; revision 6: the spike read them in the 0.0.11 release source (`spikes/incremental-mlkem/RESULT.md`, "Exact incremental API"). What this document does and does not claim:
  - The Braid text cites the FIPS 203 initial public draft, needs only an IND-CPA KEM with an incremental interface, and orders its header as ek_seed then hek with `hek = SHA3-256(ek_seed || ek_vector)` (Braid spec §1.2.1, §2.1 and §2.5, fetched). Revision 6 settles what revision 5 left unchecked: that is not the hash the pinned library computes, and not the one Encaps1 needs. The Braid gives its own reason for hek (§1.2.1): computing ct1 needs "the SHA3-256 hash of the full encapsulation key". The full ML-KEM-768 encapsulation key in FIPS 203 byte order is ek_vector followed by ek_seed (the gate bullet above: each ACVP key splits as the vector, then the seed), and with the hash of that key in the header, Encaps1 reproduces the ACVP ciphertexts and secrets. Cairn therefore defines hek as `SHA3-256(ek_vector || ek_seed)` (§10.2; item 8 of the list above). Cairn's incremental ML-KEM is shown to agree with standard ML-KEM-768 only in what the gate verified: the key split, the header hash, and ct1 followed by ct2 as a standard ciphertext.
  - Phase 1 records, as §16 `braid_transition` vectors with `external_kat` naming the crate and version, the facts the spike verified (gate bullet above): `pk1` is 64 bytes and equals the header of §10.2 (ek_seed, then hek as revision 6 defines it); `pk2` is the 1152-byte ek vector; the two ciphertext parts are 960 and 128 bytes; ct1 followed by ct2 decapsulates under standard ML-KEM-768 (verified: yes); the `incremental` feature builds without the standard library (R11; verified by a bare-metal build, compile only); and the independent known-answer vectors named in the library gate above (vectors from the crate itself may be recorded in addition, never instead).
  - The library choice was made by the spike (gate bullet above); the owner's confirmation is pending with this revision (`decisions.md`, ruling 2 of "Rulings made under the standing approval", provisional). Nothing here claims that the library provides these functions beyond what the spike's source reading and tests show.
- Epoch wrap: the epoch is u64; Cairn halts the session before it would wrap (Braid spec §3.8).

### §10.2 Objects

The Braid's four transmitted values travel as four chunked objects (§11).

#### Frame: Braid HDR object

| Field | Bytes | Description |
|---|---|---|
| header | 64 | ek_seed (32 bytes) then hek (32 bytes), where hek is SHA3-256 of ek_vector followed by ek_seed, the hash of the full encapsulation key in FIPS 203 byte order (revision 6; the Braid text writes ek_seed followed by ek_vector, §10.1) |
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

Events: `SLOT` (the scheduler offers a chunk transmission and this party's chunk allowance is not used up, §10.5), `DUE` (cadence met: 200 frames carrying a user body sent since this party's last completed epoch, or the user asks for healing; §10.5), `C(K,e)` / `C*(K,e)` (an accepted CHUNK of an object K of epoch e that this state expects and has not completed, which, pushed to the reassembler (§11), does not / does complete the object), `Late(K,e)` (an accepted CHUNK of an object this party has already completed; it is not pushed to the reassembler, §11), `A(K,e)` (an accepted ACK of object K of epoch e), `ABS(e)` (the peer's accepted proposal absorbs K_pq(e), §9).

Scope (revision 2, review2 N13). Decision (v0.3 r2): the tables below decide only what happens to CHUNK and ACK frames, plus SLOT, DUE and ABS. "Other" in a row means every CHUNK or ACK event not given its own row for that state, including chunks and ACKs of any epoch other than e and e-1; for those, "Drop" means the frame was authentic, its entry is consumed and its content discarded (§13 B-01). SLOT and DUE in a state with no row for them mean "do nothing". ABS(e) is routed to the Braid table only in Ct2Sampled; in every other state the Braid ignores it, and §9.2 alone processes the proposal frame that carries it, so a DATA_RK frame is never dropped by this table.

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
| Ct1Received | Late(CT1,e) | none | Send ACK(CT1,e) again | Ct1Received |
| Ct1Received | C(CT2,e) | none | Transition 4: buffer; stop EK | EkSentCt1Received |
| Ct1Received | C*(CT2,e) | none | Transition 4 then the C*(CT2,e) row of EkSentCt1Received | NoHeaderReceived or Halted |
| Ct1Received | Other | none | Drop | Ct1Received |
| EkSentCt1Received | C(CT2,e) | none | Buffer | EkSentCt1Received |
| EkSentCt1Received | C*(CT2,e) | VfyCt passes on the updated authenticator | Transition 5: Decaps; K = KDF_OK(ss, e); Update(e, K); VfyCt; append K_pq(e) = K to the absorb queue, confirmed; erase dk; send ACK(CT2,e); e := e+1 | NoHeaderReceived |
| EkSentCt1Received | C*(CT2,e) | VfyCt fails | Discard the updated authenticator; drop | Halted |
| EkSentCt1Received | Other | none | Drop (SLOT here sends nothing) | EkSentCt1Received |

Ek-receiving role (Bob in the Braid):

| State | Event | Guard | Action | Next state |
|---|---|---|---|---|
| NoHeaderReceived | C(HDR,e) | none | Buffer | NoHeaderReceived |
| NoHeaderReceived | C*(HDR,e) | VfyHdr passes | Transition 6: store header | HeaderReceived |
| NoHeaderReceived | C*(HDR,e) | VfyHdr fails | Drop | Halted |
| NoHeaderReceived | Late(CT2,e-1) | none | Send ACK(CT2(e-1)) again | NoHeaderReceived |
| NoHeaderReceived | Other | none | Drop | NoHeaderReceived |
| HeaderReceived | SLOT | RNG test passed | Transition 7: Encaps1; K = KDF_OK(ss, e); Update(e, K); append K_pq(e) to the absorb queue, unconfirmed; start emitting CT1(e), send first chunk | Ct1Sampled |
| HeaderReceived | SLOT | RNG test failed | Show error | HeaderReceived |
| HeaderReceived | Late(CT2,e-1) | none | Send ACK(CT2(e-1)) again | HeaderReceived |
| HeaderReceived | Other | none | Drop | HeaderReceived |
| Ct1Sampled | SLOT | none | Send next CT1(e) chunk | Ct1Sampled |
| Ct1Sampled | C(EK,e) | none | Buffer | Ct1Sampled |
| Ct1Sampled | C*(EK,e) | SHA3-256 of ek_vector followed by ek_seed equals hek | Transition 10: store ek_vector | EkReceivedCt1Sampled |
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

### §10.5 Cadence and chunk budget (R7, review F5, G1; revised for review2 N9, N18)

- A new epoch starts (DUE) after the ek sender has sent 200 frames carrying a user body since its previous completed epoch, or on user request. A frame carries a user body if it is DATA, or DATA_RK with a body of at least 1 byte (review2 N18: a proposing party sends only DATA_RK, so counting only DATA would stall the cadence). Decision (v0.3): the design's "one epoch per 200 short messages" (design:84), counted, with no clock.
- Each object is emitted as data chunks, then parity chunks, continuing until the object is acknowledged (or, for HDR, until the first CT1 chunk arrives), so the code is effectively rateless up to index 254; after index 254 emission restarts at index 0, and the receiver ignores duplicates (§11).

**R7 budget, as a rule (controller's ruling on review2 N9).** For each carrier profile of §12 and each multi-chunk exchange, the budget is the smallest total number of chunk frames n such that the exchange completes with probability at least 0.95 under independent loss at 20%, and separately at 40%. In v0.3 the only multi-chunk exchange on a LoRa carrier is a Braid epoch (cards and certificates go only over the fast link, §12). The probability is computed from the real data chunks of the real objects:

```
k_obj  = ceil(object_len / min(P, max(32, object_len)))        per object, §11
K_A    = k_HDR + k_EK      chunks the ek sender must deliver
K_B    = k_CT1 + k_CT2     chunks the ek receiver must deliver
K      = K_A + K_B
q      = 1 - loss
P(n, K, q) = sum over i from K to n of C(n, i) * q^i * (1 - q)^(n - i)
budget n   = the smallest n with P(n, K, q) >= 0.95
```

Assumptions, stated plainly: chunk losses are independent with the same rate in both directions; acknowledgements arrive instantly and are never lost; each party stops sending an object's chunks as soon as it is complete. Under these assumptions the total number of chunk frames both parties send is a sum of two negative binomial counts with the same q, which is itself negative binomial with K successes, so P(n, K, q) is exact for the total. **Burst loss needs more**, and lost or late acknowledgements add overshoot; Phase 1 measures both (§15.3). These figures are this author's calculation, reproducible from the formula, not a measurement.

Enforcement. A party can count only its own chunk frames. Decision (v0.3), kept: a per-party allowance can be enforced locally, which a shared total cannot. Decision (v0.3 r2): each party enforces a per-party **allowance** (n_A for the ek sender, n_B for the ek receiver), chosen as the pair with the smallest sum such that `P(n_A, K_A, q) * P(n_B, K_B, q) >= 0.95`, preferring the more balanced pair on a tie. Under the same assumptions, meeting both allowances implies completion with probability at least 0.95 within n_A + n_B frames, which exceeds the R7 budget n by 3 or 6 frames on Meshtastic, 3 or 6 on MeshCore and 3 or 5 on Reticulum and fast links (20% or 40% loss), because the allowances cannot borrow from each other (rereview R15).

| Profile (§12) | P | k: HDR, EK, CT1, CT2 | K_A, K_B, K | 20% loss: R7 budget n, P(n), P(n-1) | 20% loss: allowances n_A + n_B, product | 40% loss: R7 budget n, P(n), P(n-1) | 40% loss: allowances n_A + n_B, product |
|---|---|---|---|---|---|---|---|
| Meshtastic | 206 | 1, 6, 5, 1 | 7, 6, 13 | 20, 0.9679, 0.9324 | 12 + 11 = 23, 0.9692 | 28, 0.9501, 0.9257 | 17 + 17 = 34, 0.9550 |
| Meshtastic, PKC overhead inside the field | 194 | 1, 6, 5, 1 | 7, 6, 13 | 20, 0.9679, 0.9324 | 12 + 11 = 23, 0.9692 | 28, 0.9501, 0.9257 | 17 + 17 = 34, 0.9550 |
| MeshCore | 155 | 1, 8, 7, 2 | 9, 9, 18 | 27, 0.9696, 0.9408 | 15 + 15 = 30, 0.9642 | 38, 0.9591, 0.9414 | 22 + 22 = 44, 0.9575 |
| Reticulum, fast link, QR or text | 249 | 1, 5, 4, 1 | 6, 5, 11 | 17, 0.9623, 0.9183 | 10 + 10 = 20, 0.9610 | 25, 0.9656, 0.9465 | 15 + 15 = 30, 0.9571 |

Worked example (Meshtastic, 20% loss): HDR is 96 bytes, sent as one 96-byte chunk; EK is 1152 bytes, ceil(1152 / 206) = 6; CT1 is 960 bytes, ceil(960 / 206) = 5; CT2 is 160 bytes, one chunk. K = 13, q = 0.8; P(20, 13, 0.8) = 0.9679 and P(19, 13, 0.8) = 0.9324, so the budget is 20. For comparison, the single 2368-byte object of the Task 6 test has k = ceil(2368 / 206) = 12.

- **Loss class.** A profile runs at the 20% allowances by default and at the 40% allowances when the user selects a busy mesh (§12).
- **Refill.** When a party's allowance is used up without the epoch completing, it sends no more chunks for that epoch until it has sent 200 more frames carrying a user body, then gets a new allowance of the same size. ACK frames do not count against the allowance. Decision (v0.3): the refill keeps healing within the design's airtime share (design:84); an epoch that needs a refill has missed R7 and is counted in diagnostics.

### §10.6 Properties for the model

The model may abstract chunking and loss as an attacker-controlled network (plan, Task 3).

A Braid epoch e **begins** when its ek sender takes transition 1 (KeyGen) for e (review2). "Injects no frame and modifies no frame" allows the attacker to drop, delay, reorder and replay frames; the properties are conditional on the epoch completing.

- **H1a.** Suppose the attacker obtains the full state of both parties once, at time t, and from then on holds every X25519 secret, but injects no frame and modifies no frame between t and the completion of a Braid epoch e that begins after t. Then the key and nonce of every message entry of the i2r direction in every classical epoch whose step absorbed K_pq(e), and in every later epoch, are secret (tags of sent frames are public).
- **H1b.** As H1a, for the r2i direction.
- **H2 (control, expected false).** As H1a, but with no Braid epoch begun after t completing before the messages are sent. Then the attacker can derive the i2r message entries sent after t. The model must find this attack; if it cannot, its results are void (plan, Task 3).
- **H2b (control, expected false; added in revision 2 at review2's suggestion).** As H1a, but the absorbed epoch e began before t (its ek sender's KeyGen ran before the state capture) and completes after t. Then the attacker can derive the i2r message entries of the epochs that absorbed K_pq(e). This control exercises the Braid, which H2 does not.
- **Modelling note.** The model should represent the one-byte "absorb the oldest key" flag and the queue of §9.1, not an explicit epoch number, because the flag is the construction under test; if that does not terminate, naming e_abs explicitly is a stated weakening of the result (review2 H1a row).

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
- **Binding to the `cairn-chunk` reassembler (revision 2, review2 N10).** The built `Reassembler` authenticates nothing, fixes k, object length and payload length from the first chunk of an object, accepts payloads of 32 to 249 bytes, never expires an object (the caller must call `discard(object_id)`), and keeps a set of the last 16 completed object_ids in memory only, which suppresses duplicates and is not replay protection (`crates/cairn-chunk/README.md`, "Security contract for callers"). Decision (v0.3 r2): Cairn uses it as follows.
  1. One `Reassembler` per session, created when the session is loaded and dropped when it is Halted, lost, deleted or replaced; `max_objects = 2`.
  2. A chunk reaches the reassembler only after §7.4 step 4 (AEAD) and step 6 (header and C-01 to C-06 checks), and only if the §10 state expects that object and has not completed it. A chunk of an object the §10 state has already completed is the `Late` event of §10.3 and is never pushed, so late copies cannot open new partial objects. Any other chunk is dropped (B-01) without being pushed.
  3. Replay is handled by the frame layer: an accepted frame's entry is erased (§7.4), so the same frame is never accepted twice. The completed-id set only suppresses duplicate chunks that arrive in distinct frames.
  4. `discard` is called for every pending object of an epoch below e whenever the Braid epoch advances (e := e+1), and for every pending object when the session is Halted, lost, deleted or replaced. In v0.3 no state stops expecting an incomplete object except through those events.
  5. Across a reboot the reassembler starts empty: partial objects are lost, and the sender's rateless emission (§10.5) refills them. The completed-id set is not persisted; routing by §10 state (item 2) makes persistence unnecessary. Decision (v0.3 r2): this differs from review2's proposed fix (persist the completed set) because the §10 state is already persisted and is the authoritative record of what is complete.
- **Caps (review G8, design open question 5).** At most 2 objects in reassembly per session and 2 x the contact limit (§2), that is 128, in total. In v0.3 a §10 state expects at most one incomplete incoming object at a time, so the per-session cap is headroom, not a limit an honest peer reaches. A chunk that would exceed a cap is rejected (C-07) and objects in progress are never evicted for it. Decision (v0.3): 128 in total allows two objects for each of 64 contacts, the design's planning figure (design open question 6). Decision (v0.3 r2): the global cap is tied to the contact limit so that no contact's healing can be starved by others (review2 N16).

## §12 Carrier profiles

Cairn frames are opaque bytes to the carrier (D1). The carrier is trusted for nothing (threat model). Each profile fixes the largest Cairn frame, port, chunk payload P, pacing and burst.

| Carrier | Largest Cairn frame | Port or type | Chunk payload P | Allowances n_A + n_B at 20% / 40% loss (§10.5) | Pacing and burst |
|---|---|---|---|---|---|
| Meshtastic | 233 bytes: Data payload field (`lora_constraints.md:70`), inside a 16-byte header (`:67`) and the 255-byte LoRa limit (`:11`) | `PRIVATE_APP` = 256; private applications use 256 to 511 (Meshtastic `portnums.proto`, fetched) | 206 = 233 - 21 - 6 | 12 + 11 / 17 + 17; the 40% values when the user selects a busy mesh | Decision (v0.3): at least 900 ms between chunk frames on Long Fast, the pacing a third-party chunker uses (`lora_constraints.md:75`, secondary source); at most 4 chunk frames in a row before a DATA frame or a 10-frame gap, because Meshtastic retransmission and rate limits on bursts are unmeasured (review G7) |
| MeshCore | 182 bytes: 184-byte payload (`lora_constraints.md:81`) minus a 2-byte MAC; the notes give that MAC for v1 encrypted payloads, and whether it applies to `RAW_CUSTOM` is UNSOURCED (review2 N31; MAC sizes are listed as a gap at `lora_constraints.md:100`), so 182 is the conservative value | `RAW_CUSTOM` payload type (`lora_constraints.md:81`); numeric value UNSOURCED | 155 = 182 - 21 - 6 | 15 + 15 / 22 + 22 | as Meshtastic |
| Reticulum | 465 bytes (`lora_constraints.md:86`) | Application destination; aspect name "cairn" (Decision (v0.3): any fixed name works; it is not secret) | 249 (the chunk header maximum, §2) | 10 + 10 / 15 + 15 | Reticulum pacing applies; not set by Cairn |
| Fast link (USB, Bluetooth, internet) | 65535 bytes (fast link record below); pairing flights use the §6.2 record instead | Not applicable | 249 | 10 + 10 / 15 + 15 | None |
| QR or text | One frame per QR code or text blob, as bytes or base64 | Not applicable | 249 | 10 + 10 / 15 + 15 | None |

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
- **Meshtastic PKC overhead.** Whether Meshtastic's 12-byte PKC overhead (`lora_constraints.md:69`) is inside the 233-byte field is not confirmed (`lora_constraints.md:99`). If it is, P drops to 194, which needs the same chunk counts and budgets as 206 (§10.5 table). Measured in Phase 3 (§15).
- **Amortised cost (review O7, review2 N23).** The design estimates that with one epoch per 200 forty-byte messages healing adds about 8% more packets and 20% more airtime per hop, and that an epoch on Long Fast at a 20 to 30 chunk budget is 42 to 64 s of airtime (design:125-127). These figures are quoted, not recomputed, and they exclude: the per-party allowances of §10.5 (up to 23 or 34 chunk frames on Meshtastic, 30 or 44 on MeshCore, before a refill); ACK frames and repeated ACKs; overshoot, because each object is emitted until a round trip answers it; RESYNC frames (§7.6); and the 33 extra bytes on every DATA_RK frame, repeated while each proposal is outstanding, with one proposal per 32 frames sent (§9.1). The true cost is therefore higher than quoted; Task 4's airtime crate and the Phase 1 simulation compute it (§15.3). Every relay of a flooding mesh spends it again.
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
| M-06 | §7.4 | Plaintext invalid for type: DATA body empty; DATA_RK shorter than 33; absorb not 0 or 1; ACK not 2 bytes; RESYNC not 17 bytes or flags not 0x00 or 0x01; CHUNK shorter than 38 | Drop, count | Entry erased |
| M-07 | §7.6 | RESYNC for an epoch that is not live, or block at or beyond 2^19 | Drop | Entry erased |
| M-08 | §7.3 | Store commit fails before transmit | Do not transmit; show error | Entry stays erased in RAM; reload from store on next boot |
| M-09 | §7.4 | Store commit fails before delivery | Do not deliver; show error | As M-08 |
| M-10 | §7.3, §7.6 | Session Halted or Pending, chain at counter limit, or sender at its send cap | Refuse to send; at the send cap queue the message and show "waiting for peer" | None |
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
| C-07 | §11 | Reassembly cap reached (2 per session, 2 x the contact limit in total) | Drop | Entry erased; objects in progress kept |
| C-08 | §11 | Duplicate chunk, or chunk of an object the §10 state has completed (Late) | Accept without effect; a Late chunk is not pushed to the reassembler; §10 may re-ACK | Entry erased |
| P-01 | §5 | Certificate version or suite not 0x01 | Reject certificate; abort pairing | Pairing Failed |
| P-02 | §5 | identity_fp does not match the identity keys | As P-01 | Pairing Failed |
| P-03 | §5 | Either signature fails | As P-01 | Pairing Failed |
| P-04 | §5, §6.4 | issued_at not before not_after, or the phone rejects the peer certificate (PEER_VERDICT 0x00, for example expired by the phone's clock) | As P-01 | Pairing Failed |
| P-05 | §6.2, §6.4 | Flight of wrong type, out of order, or a length prefix other than the expected flight size (rejected before the flight is read) | Abort | Pairing Failed |
| P-06 | §6.4 | Peer static key equals own, or is on the known-bad list | Abort | Pairing Failed |
| P-07 | §6.4 | conf_I or conf_R mismatch | Abort; show "pairing failed" | Pairing Failed |
| P-08 | §6.4 | SAS commitment does not open, or user rejects the digits | Abort | Pairing Failed |
| P-09 | §6.4 | Optical mode with non-zero sas_commit, n_R or n_I | Abort | Pairing Failed |
| P-10 | §6.5 | RNG startup or continuous test fails (START guard or RNG_FAIL event) | Block key generation and pairing; show error | Pairing Failed |
| P-11 | §6.1 | Controller message of unknown type, wrong body length, or wrong direction | Reject the message; during a pairing, Fail | None, or Pairing Failed |
| P-12 | §6.4 | Replace guard fails: a session with this peer exists and the verdict was not "accept and replace", or the peer is new and the contact limit is reached | Abort; at the contact limit the phone shows the message of §6.4 | Pairing Failed |
| P-13 | §5 | CERT_INSTALL certificate invalid, or its xwing_ek differs from the node's own | Reject the certificate; keep the previous one | None |
| P-14 | §6.1, §8 | DELETE_SESSION names no stored session | Reject; send RESULT failed | None |
| P-15 | §6.4, §8 | R's store commit of the Pending session fails before flight 4 | Do not send flight 4; destroy any part of the new session already written (§8 Session creation); Fail | Pairing Failed |
| S-01 | §8 | No loadable store generation at boot | Mark sessions "lost"; require re-pairing | Sessions lost |
| S-02 | §8 | A record opens but its contents fail to parse | As S-01 | Sessions lost |
| S-03 | §8 | Key or record slots for a record_id the global record does not list, or a key slot whose check value does not match | Ignore invalid slots when loading; destroy them after the boot commit (boot steps 2 and 3) | None |
| S-04 | §8 | Store commit at boot (boot step 2) fails | Send and accept nothing for that session; show error; retry at next boot | None |

## §14 Requirement matrix

| Requirement | Statement | Specified in | Verified by |
|---|---|---|---|
| R1 | frame overhead 21 bytes | §7.1 (Frame: message, Total: 21) | `scripts/check_spec.py` frame sum on "Frame: message"; Phase 1 test that every frame type has 21 bytes outside its plaintext |
| R2 | every session key depends on a classical and a post-quantum secret, and at pairing on the optical secret | §4, §6.3, §9.1 | Model queries P1, P2a, P2b, P2c; Phase 1 Combine test vectors (§16) |
| R3 | message key used once, not recoverable from later state | §7.2, §7.5, §8 | Model query M1; Phase 1 tests that used entries and block keys are erased |
| R4 | secrecy returns after a healing epoch, each direction | §9, §10 | Model queries H1a, H1b, with control H2 expected false; Phase 1 state-copy tests |
| R5 | no key, tag or counter reused, including across power loss | §7.3, §7.4, §7.5, §7.6, §8 | Model query M2; Phase 1 10,000-conversation suite with power-loss injection |
| R6 | objects rebuilt from any k chunks, never fewer | §11 | Task 6 tests `any_k_chunks_rebuild`, `fewer_than_k_never_rebuild`, `parity_alone_rebuilds` |
| R7 | per carrier profile and multi-chunk exchange, the chunk budget is the smallest total n of chunk frames with P(complete) at least 0.95 under independent loss of 20%, and separately of 40%, from the real objects (budgets: Meshtastic 20 and 28, MeshCore 27 and 38, Reticulum and fast links 17 and 25); burst loss needs more and is measured | §10.5 (rule, formula, table, allowances), §11, §12 | Reproducible arithmetic from the §10.5 formula (recomputed by the reviewer); Task 6 completion tests (single 2368-byte object); Phase 1 four-object epoch simulation per profile at 20% and 40% independent loss against the §10.5 budgets and allowances, with lossy acknowledgements; Phase 1 burst-loss measurement (§15.3) |
| R8 | airtime from the Semtech formula | §12 (figures quoted from design) | Task 4 `cairn-airtime` reference tests |
| R9 | every failure on a decision path rejects | §6.1, §6.4, §7.4, §7.6, §9.2, §10.3, §11, §13 | Model queries P3 and M2; Task 6 `hostile.rs`; Phase 1 one test per §13 row |
| R10 | deleted key material not recoverable from storage | §8 (key ratchet, boot destroy, key ring, session deletion) | Phase 1 store trait host test, including power loss at every commit step and boot; Phase 3 flash dump |
| R11 | core builds with no standard library | Whole document: no construction needs an operating system, a clock or a file system | Phase 0 gate `make verify` bare-metal build |
| R12 | dependency licences compatible with MIT firmware | §10 (no Signal code) | Phase 0 gate licence check in `make verify` |

## §15 Deferred to Phase 2, unsourced values and open items

### §15.1 Deferred features

Nothing in §1 to §14 depends on these.

| Feature | What is deferred | Why |
|---|---|---|
| Introductions | Delivering a fingerprint and seed through a mutual contact; the KEM-authenticated handshake between the introduced parties with the seed as a pre-shared key (review B3 fix: PQNoise KK with psk); "introducer can read" and "introduced by" marks | Needs radio cards on air, card fetching by any route, and an on-air handshake; none is in the v0.3 model scope. Review B3's fix is recorded here as the starting point. |
| Cold contact | First message to a card holder: ephemeral X25519 plus ML-KEM-768 to a rotating medium-term key, sender fingerprint and encrypted static key, replay cache, "unverified" mark, KCI and classical-authentication limits with a retirement date (review B2, F6, O5) | Needs the medium-term key object, its signature and rotation, and a persistent replay cache. Its limits (replayable until reply, no secrecy if the medium-term key is captured before rotation, classical sender authentication) are carried in the design and must be restated in Phase 2. |
| Revocation distribution | Broadcasting a 32-byte preimage, matching against stored revocation hashes, store-and-forward re-broadcast, successor binding (review F8) | Needs signed broadcast or flooding rules and peers' handling of offline devices. v0.3 only carries `revocation_hash` in the card (§5); the only remedy until then is local deletion with erasure (DELETE_SESSION, §8). |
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
| §10.5 budget and allowance table | §10.5 | Author's calculation under independent loss and instant acknowledgement; reproducible from the stated formula; not measured |
| Pairing draw lengths for ML-KEM-1024, FrodoKEM-1344 and X-Wing derandomised key generation and encapsulation | §6.5 | UNSOURCED: fixed by the pinned implementations and recorded in §16 vectors in Phase 1 |
| Size of the ek receiver's Encaps1 state | §8 | Sourced in revision 6: 2,080 bytes, `libcrux-ml-kem` 0.0.11 `encaps_state_len()` (`spikes/incremental-mlkem/RESULT.md`) |
| Signatures and key layouts of `libcrux-ml-kem` incremental functions | §10.1 | Recorded in revision 6 from the 0.0.11 release source by the spike (`spikes/incremental-mlkem/RESULT.md`, "Exact incremental API"); Phase 1 wraps them |
| Whether the Braid's hek equals the hash FIPS 203 uses over its encapsulation key | §10.1 | Settled in revision 6: it does not. The library's header hash is SHA3-256 of ek_vector followed by ek_seed, the hash of the encapsulation key in FIPS 203 byte order (10 of 10 ACVP cases, `spikes/incremental-mlkem/tests/kat.rs` test `keygen_acvp_header_and_vector`); §10.2 now defines hek so |
| ESP32-S3 flash erase-sector size and key slots per sector (S) | §8 | Not in the notes; Phase 3 |
| Monotonic counter (eFuse or secure element) on the ESP32-S3 | §8 | UNSOURCED (review2's recollection only); Phase 3 |
| MeshCore 2-byte MAC applying to `RAW_CUSTOM` | §12 | UNSOURCED (`lora_constraints.md:81`, `:100`) |

### §15.3 Open items for later phases

- **Incremental ML-KEM (review2 N11; controller's ruling, revision 3).** The Braid needs incremental ML-KEM operations that the standard FIPS 203 interface does not provide. The primitives crate uses RustCrypto `ml-kem` 0.3.4 for standard ML-KEM and X-Wing. `libcrux-ml-kem` 0.0.11, feature `incremental` (a non-standard API by its authors' description), is the candidate with evidence (§10.1). A spike at the start of Phase 1 decides: no Braid implementation begins until a maintained, permissively licensed, `no_std` implementation of the pinned incremental construction passes known-answer vectors from an independent source (§10.1); if none exists, §10 returns to design. If another implementation is chosen, §10.1 and the §16 vectors change with it. It also adds SHA3-256. Revision 6: the spike passed this gate for `libcrux-ml-kem` =0.0.11 (§10.1, "Gate closed"); the owner's confirmation is pending with this revision.
- **R7 with four objects.** Task 6 verifies one 2368-byte object (k 12). A Braid epoch is four objects in two directions with lossy acknowledgements (§10.5). Phase 1 must simulate each profile against the §10.5 budgets and allowances and measure burst loss; if a profile misses 0.95, the remedy is a finding against §10.5 or §12, not a change to the rule.
- **Resync liveness (review2 N4, rereview R11).** The §7.6 claims are arguments. Claim (1), a safety bound, is a Phase 1 assertion; claims (2) and (3), liveness, are checked only by the Phase 1 partition, dropping-relay, asymmetric-link and repeated-reboot simulation, not by the ProVerif model. That simulation also measures recovery latency when replies are lost, including the one-reply-per-hour regime after about 31 minutes (§7.6, review check S2).
- **Store feasibility (review2 N8, rereview R10; controller's ruling).** §8 is frozen as PROVISIONAL: normative for Phase 1's host implementation, with the per-frame rewrite cost of up to about 12 KB, and RAM for up to about 65,536 tags for 64 contacts, unmeasured until Phase 3. The results that force a redesign of §8 are listed at the top of §8. The rest of the specification is frozen independently of §8.
- **Whole-image rollback (review2 N21).** A monotonic counter is evaluated in Phase 3; until then this is a residual risk.
- **Cost (review2 N23).** Task 4's airtime crate and the Phase 1 simulation compute the full healing cost including allowances, ACKs, overshoot, RESYNC and DATA_RK overhead.
- **FrodoKEM.** If Task 7 removes FrodoKEM, suite 1 cannot silently drop it: a new suite identifier is assigned, P2c is dropped (plan Task 3), and the "frodo1344" component and flight fields are removed in a v0.4 of this document.
- **HQC** joins a later suite once its standard is published (design:65).
- **Memory for 64 contacts** and FrodoKEM time on the ESP32-S3 are measured in Phase 3 (design open question 6).
- **Metadata.** Frame length is visible; padding is not specified in v0.3.
- **Design wording (review N2, O2).** These concern the design draft's prose, not the wire format; this document does not repeat the phrases.

Every gap above has a named owner phase or a decision for Bobby.

### §15.4 First-review findings and where they are resolved

The status column records review2's verdict on revision 1 and what revision 2 did. "Deferred" findings are not closed; each reason is given. Rows N1 to N5 here are the first review's findings; the second review's N1 to N32 are mapped in "Changes in revision 2".

| Finding | Resolved in | Status after revision 2 |
|---|---|---|
| B1 | §10 (fresh ek every epoch; no stock) | Closed (review2) |
| B2 | §15.1 Cold contact (limits stated) | Deferred: v0.3 has no cold contact; it needs the medium-term key object, its rotation and a replay cache (Phase 2) |
| B3 | §15.1 Introductions (fix recorded) | Deferred: v0.3 has no introductions; it needs cards on air and an on-air handshake (Phase 2) |
| F1 | §8 key ratchet, boot rule, key ring, per-session records | Was partly closed; revision 2 addresses the three open parts (N5, N7, N8); feasibility measured in Phase 3 (§15.3) |
| F2 | §9.1 Repetition, §9.2 | Closed (review2) |
| F3 | §7.2, §7.5, §7.6 (position-based resync, send cap, reply rule) | Was partly closed; revision 2 replaces the 16-entry window (N4); liveness to be checked (§15.3) |
| F4 | §9.1 (turns, absorption order, proposer pop), §10.3 | Closed (review2), with N12 now stated |
| F5 | §10.5 rule, formula, per-profile table and allowances; §11 | Was partly closed; revision 2 restates the budget per the controller's ruling (N9) |
| F6 | §15.1 Cold contact | Deferred: as B2 |
| F7 | §6.1 controller messages, §6.3, §6.4 Pending state | Was partly closed; revision 2 adds node-side Pending (N3) and the controller message set (N2) |
| F8 | §5 expiry through PEER_CERT and PEER_VERDICT, §8 session deletion; §15.1 Revocation distribution | Was partly closed; expiry and deletion now defined (N2, N17); distribution deferred to Phase 2 because it needs signed broadcast |
| F9 | §12 (per-carrier P; no piggyback) | Closed (review2) |
| F10 | §5 (static keys in the device certificate) | Closed (review2) |
| O1 | §6.3 Wording | Closed (review2) |
| O2 | §15.3 Design wording; threat model adversary table | Closed (review2) |
| O3 | §7.1, §7.4 (per-message tags; no counter on air) | Closed (review2); phase leakage added to the threat model (N32) |
| O4 | Threat model; §7.7 M1 exceptions (RSK added) | Closed (review2); N21 and N30 exceptions now listed |
| O5 | §15.1 Cold contact | Deferred: as B2 |
| O6 | §10 intro (every deviation listed) | Was partly closed; revision 2 lists each deviation (N24) |
| O7 | §12 Amortised cost (exclusions stated) | Was partly closed; revision 2 states what the quoted figures exclude (N23); recomputation in Task 4 and Phase 1 |
| O8 | §4.1, §4.2 | Closed (review2) |
| O9 | §12 Size limits | Closed (review2) |
| G1 | §5 Expiry and clocks (phone verdict), §9.1 Cadence, §10.5 | Was partly closed; expiry now enforceable through the controller link (N2) |
| G2 | §10.3 Halted; §10.4; §15.2 | Closed (review2) |
| G3 | §7.5 Retention across epochs | Closed (review2) |
| G4 | §8 No restore; §8 Whole-image rollback; §15.1 State-loss recovery | Closed (review2) for restore; whole-image rollback is a stated residual risk (N21) |
| G5 | §5 Multiple devices; §15.1 Device lists | Closed (review2) |
| G6 | §8 Records, size bound, Memory; §15.3 | Was partly closed; revision 2 states a bound; measurement in Phase 3 |
| G7 | §12 | Closed (review2) |
| G8 | §7.4 step 4, §11 binding and caps | Was partly closed; revision 2 binds the reassembler (N10) and ties the cap to the contact limit (N16) |
| G9 | §6.3 SAS over th12 | Was not closed (grindable, N1); revision 2 replaces the salt |
| G10 | §2 (one suite), §6.2 (ephemeral pairing KEMs) | Closed (review2) |
| G11 | §15.1 Groups | Deferred: groups need introductions (B3) |
| G12 | §6.5 draw table and RNG scope, §6.3 erasure list, §8 key ratchet | Was partly closed; revision 2 removes per-commit randomness (N5) and lists erasures (N6) |
| N1 | §2 (FrodoKEM-1344 sizes) | Closed (review2) |
| N2 | §15.3 Design wording | Closed (review2) |
| N3 | §7.2 (counter maximum), §8 Wear | Closed (review2) |
| N4 | §12 Duty cycle | Closed (review2) |
| N5 | §2, §7.2 | Closed (review2) |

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
| pairing | mode, os, phone_entropy_i, phone_entropy_r, node_entropy_i, node_entropy_r, static seeds, certificates | every §6.5 draw with its index and length, flight1 to flight4, th, rk0, conf_i, conf_r, s_0, b_init; in sas mode th12 and sas |
| message_entry | chain_key, block j, index i | bk_j, entry (key, nonce, tag) |
| frame_seal | entry, type, plaintext | frame |
| frame_open | held entries, frame | type, plaintext, consumed entry, or reject with M-xx |
| resync | resync key, block j, epoch, ack_epoch, ack_block, flags | entry, frame |
| ratchet_step | rk_c, x_c or x_(c+1), X_c, X_(c+1), absorb, k_pq, e_abs, fp_i, fp_r, th, c | s_(c+1), rk, ck_i2r, ck_r2i, rsk_i2r, rsk_r2i |
| braid_transition | role, state, event, Braid state fields, randomness | next state, emitted objects, output key, or reject with B-xx; `external_kat` names the pinned incremental ML-KEM crate and version (§10.1) |
| store_record | record_id, generation, wrap_key (or cold key), state bytes | next wrap_key, cold key, record bytes |
| chunk | object, object_id, payload length P, indices | chunks; reassembly result, or reject with C-xx |

Every reject row of §13 has at least one vector whose `failure_id` names it.

## Changes in revision 2

Each finding of the second review (`stages/03_verify/output/design_review_2.md`) and where revision 2 resolves it. None is deferred; where a finding leaves work for a later phase, the text resolves the specification question and §15 names the measurement or decision that remains. No finding is disputed; one fix differs from the reviewer's proposal (N10, noted).

| Finding | Class | Resolved in |
|---|---|---|
| N1 | BREAK | §6.3 SAS over `th12` (flights 1 and 2 only) with commit-then-reveal; §3 label `cairn/v1/pair/th12`; §6.4 I shows the SAS after sending flight 3 and R sends flight 4 only after its user confirms; §6.6 P3 sas-mode modelling note |
| N2 | FLAW | §6.1 controller message set (KEY_REPORT, CERT_INSTALL, PAIR_START, PEER_CERT, PEER_VERDICT, SAS_SHOW, USER_VERDICT, RESULT, DELETE_SESSION); §5 expiry, provisioning and "sessions never expire after pairing"; §6.4 WaitPeer states; §13 P-04, P-11, P-13 |
| N3 | FLAW | §6.4 Session status: R saves Pending, promoted on I's first accepted frame, sends nothing while Pending; I's hello RESYNC; §7.3 step 1; §7.4 step 7; §6.6 P3 |
| N4 | FLAW | §7.6 position-based resync entries, 256-block receiver window, send cap at A + 240 with headroom to A + 255, capped flag and reply rule; §7.1 RESYNC plaintext 17 bytes; §13 M-06, M-10; threat model jamming row |
| N5 | FLAW | §8 key ratchet `wk_(g+1) = Expand(wk_g, ...)`, fixed nonce; §3 label `cairn/v1/store/next`; §6.5 corrected statement on which operations draw randomness |
| N6 | FLAW | §6.3 erasure list (`PRK_rng`, node RNG bytes, `B_init`, `os` on the phone, nonces); §9.1 and §9.2 `RK_c` erased with `S_(c+1)`; §10.1 `B_init`; §7.7 M1 erasures |
| N7 | FLAW | §8 Boot rule (boot commit to H+1, destroy all lower slots, orphan cleanup); key ring of at least two sectors with new slots never in the superseded slot's sector; per-commit flash work; record slot never overwrites the loaded generation; §13 S-03, S-04 |
| N8 | FLAW | §8 Records (global, per-session hot and cold), cold key inside the hot record, record size bound; §7.5 stored versus derived; §3 label `cairn/v1/store/cold`; §15.3 feasibility measurement |
| N9 | FLAW | §10.5 R7 budget as the controller's rule, with formula, assumptions, per-profile table at 20% and 40% loss and per-party allowances; §2 budget row; §12 allowances column; §14 R7 row; §15.2, §15.3 |
| N10 | FLAW | §11 binding to `cairn-chunk`: one reassembler per session, `max_objects = 2`, push only after AEAD and only for expected incomplete objects, `discard` rules, reboot behaviour; §10.3 `Late` events. Differs from the reviewer's fix: the completed set is not persisted, because routing by the persisted §10 state makes it unnecessary and the crate keeps it in memory only |
| N11 | GAP | §10.1 pin to `libcrux-ml-kem` 0.0.11 feature `incremental` (fetched evidence only), standardness statement, Phase 1 verification list; §16 `external_kat`; §15.2, §15.3 decision for Bobby |
| N12 | GAP | §9.1 Absorption and §9.2 Turn row: the proposer pops at proposal time in the same commit |
| N13 | GAP | §10.3 Scope: the table covers CHUNK and ACK frames; ABS only in Ct2Sampled; SLOT and DUE elsewhere do nothing |
| N14 | GAP | §6.4 fresh instance per START, I's optical `n_R` check, `RNG_FAIL` event; §6.2 length checked before reading; §13 P-05, P-10 |
| N15 | GAP | §6.5 draw table with index and length for every draw, including `x_0`; UNSOURCED lengths listed in §15.2 and fixed by §16 vectors |
| N16 | GAP | §2 contact limit 64; §11 global cap = 2 x the contact limit; §13 C-07 |
| N17 | GAP | §6.1 DELETE_SESSION; §8 Session deletion with erasure; §13 P-14; §15.1 Revocation row |
| N18 | GAP | §10.5 and §10.3 DUE count frames carrying a user body (DATA, and DATA_RK with a body); §2 cadence row |
| N19 | OVERCLAIM | §6.3 SAS argument restated as an argument, not a proof; threat model SAS row |
| N20 | OVERCLAIM | §7.4 tag-hit probability as held tags / 2^32 with an example; threat model row |
| N21 | OVERCLAIM | §8 Whole-image rollback stated as a residual risk with a Phase 3 counter evaluation; threat model storage row and residual risks |
| N22 | OVERCLAIM | Threat model healing wording now follows H1a (epoch begun after capture, from the absorbing step on) |
| N23 | OVERCLAIM | §12 Amortised cost: quoted figures and every exclusion listed; §15.3 recomputation |
| N24 | OVERCLAIM | §10 intro lists every deviation from the Braid |
| N25 | OVERCLAIM | Threat model TM-4: pairing mode is bound through `ctx` and `th`, not the card |
| N26 | NIT | §2 reachable maximum object length 15,936 bytes |
| N27 | NIT | §6.3 SAS uses 8 bytes before reduction |
| N28 | NIT | §10 intro item 7: transition 9 does not occur |
| N29 | NIT | §9.2 rows naming c-1 do not apply at c = 0 |
| N30 | NIT | §7.7 M1 exception for RESYNC plaintexts under a held RSK |
| N31 | NIT | §12 MeshCore MAC for `RAW_CUSTOM` marked UNSOURCED; §15.2 |
| N32 | NIT | Threat model traffic-analyst row: type byte, length and DATA_RK size reveal protocol phase |

Model notes from the second review also taken up: P2a and P2b require X-Wing to be modelled internally (§6.6); commit ordering and tag collisions are outside the symbolic model (§7.7 M2); "begins" and dropping are defined for H1 (§10.6); control H2b added (§10.6).

## Changes in revision 3

Each finding of the re-review (`stages/03_verify/output/design_review_2_rereview.md`) and where revision 3 resolves it. Nothing marked ADDRESSED in the re-review was redesigned, and no property of §6.6, §7.7 or §10.6 changed meaning. None is deferred or disputed.

| Finding | Class | Resolved in |
|---|---|---|
| R1 | FLAW | §6.4 R rows WaitF3 (optical) and WaitSas (SAS_OK): commit the Pending session before flight 4; commit-before-transmit for flight 4 stated; §13 P-15 |
| R2 | FLAW | §7.6 Sending a RESYNC: never announces block 0; §6.4 hello announces block 1 |
| R3 | FLAW | §7.6 rule (g): RESYNC at the next block start when the peer's `ack_block` is two or more blocks behind, at most once per block |
| R4 | FLAW | §7.1 `ack_epoch` and §7.6 Acknowledgement fields: newest epoch in which a peer frame was accepted; replies name the flagged RESYNC's epoch |
| R5 | FLAW | §7.6 Send cap: every RESYNC sent while capped is flagged, and the most recent one is retransmitted |
| R6 | FLAW | §7.6 Reply rule: timer-based rate limit with doubling; kept entry dropped on the peer's next user frame; §7.4 step 7: a no-op reopen commits nothing; threat model air row |
| R7 | FLAW | §8 wrap key slot check value (Total 50), Boot step 1 searches every valid slot, invalid slots destroyed after the boot commit; §3 label `cairn/v1/store/slot`; §13 S-03 |
| R8 | FLAW | §5 Provisioning: controller-link authenticity stated as a precondition, with the reason a proof of possession was not added; threat model controller row |
| R9 | GAP | §8 reseeding commits at each Braid epoch completion (hot) and every global commit, when the RNG test passes; record slots in raw flash, erased before reuse; §6.5 draws list |
| R10 | GAP | §8 Status PROVISIONAL with redesign criteria; §15.3 Store feasibility |
| R11 | GAP | §7.6 claims: (1) a Phase 1 assertion, (2) and (3) Phase 1 simulation only; §15.3 |
| R12 | GAP | §6.4 Session status: the phone deletes a still-Pending session after 10 minutes, with notice |
| R13 | GAP | §8 Session creation: hot record first, then the global record |
| R14 | OVERCLAIM | §7.6 claim (1): "every RESYNC frame" |
| R15 | OVERCLAIM | §10.5 Enforcement: completion within n_A + n_B, with the excess over n stated |
| R16 | NIT | §3: label renamed `cairn/v1/pair/th12`; the remaining sas and sas-commit prefix pair explained |
| R17 | NIT | §7.4: worst case 65,536 tags, about 1.5 x 10^-5 |

Controller's rulings written in: §8 PROVISIONAL (top of §8, §15.3); the ML-KEM library gate by a Phase 1 spike (§10.1, §15.3).

## Changes in revision 4

Findings of the reviewer's "Check of revision 3" (appended to `stages/03_verify/output/design_review_2_rereview.md`). No on-air format and no property of §6.6, §7.7 or §10.6 changed.

| Finding | Class | Resolved in |
|---|---|---|
| S1 | FLAW | §6.4 Session status: no automatic deletion; the phone asks the user after 10 minutes with a warning; the pairing link stays open until R's phone shows paired; replace guard extended to the contact limit with the message shown; I WaitF4 row; §13 P-12 |
| S2 | GAP | §7.6 reply rule: recovery latency stated; optional mitigation not adopted, with the reason; §15.3 Phase 1 measurement |
| S3 | NIT | §7.6 reply rule: limiter in RAM, restarts at 60 seconds on boot |
| S4 | NIT | §5 Provisioning and the threat model's controller-link row: identity presentation by a substituted key until revocation |
| S5 | GAP | §10.1 library gate and verification list; §15.3: independent known-answer vectors |
| S6 | NIT | §8 Session creation and §13 P-15: destroy the orphan at failure, boot step 3 as backstop |

## Changes in revision 5

Revision 5 follows the review of the symbolic model (Task 3). It changes wording only. The model showed one property statement to be false as written and four to be imprecise; each is corrected to what the protocol gives.

| Statement | Section | Change |
|---|---|---|
| P2c | §6.6 | Was unqualified secrecy of RK0. ProVerif finds an impersonation by an attacker who is active during the pairing, holds the optical secret and has broken both halves of X-Wing, because FrodoKEM is ephemeral and authenticates neither side. Now states secrecy only for an RK0 that both honest devices derived together. |
| Wording (review O1) | §6.3 | Separates the attacker who records a pairing from the attacker who is active during it. |
| P2a, P2b | §6.6 | Begin "In optical mode", since the optical secret exists only in that mode. |
| M1 | §7.7 | The key and nonce of a message entry are secret; the tag is public because it travels in clear. |
| H1a, H1b | §10.6 | The same correction as M1. |

Decision (v0.3 r5): FrodoKEM stays ephemeral in suite 1. Making authentication rest on two lattice families as well (for example a static FrodoKEM key in the device certificate) is a design change for a later version, listed for the owner in `stages/00_design/output/decisions.md`.

## Changes in revision 6

Revision 6 follows the incremental ML-KEM spike (`spikes/incremental-mlkem/RESULT.md`) and the go-ahead for a revision for the header hash (plan D3), which is not the owner's decision: it is ruling 2 of "Rulings made under the standing approval" in `stages/00_design/output/decisions.md`, taken on the owner's behalf by the planning session and provisional until the owner confirms it. The 32 bytes of `hek` on air are computed over a different input order (one §10.3 guard names it); no on-air size, frame field, frame total, label, failure row, state name, property or other derivation changed.

| Item | Section | Change |
|---|---|---|
| Header hash | §2, §10 list item 8, §10.1, §10.2, §10.3 Ct1Sampled row | `hek` is SHA3-256 of ek_vector followed by ek_seed, the second half of the pinned library's 64-byte header and the hash of the full encapsulation key in FIPS 203 byte order; it was SHA3-256 of ek_seed followed by ek_vector, the Braid text's order. Differs from the Braid text because Encaps1 needs the hash of the full encapsulation key, which the Braid itself gives as the reason for hek. |
| Library gate | §10.1, §15.2, §15.3 | The spike's verified facts recorded (header, vector and ciphertext part sizes; ct1 followed by ct2 a standard ML-KEM-768 ciphertext; Encaps1 state 2,080 bytes; bare-metal build without the standard library); the gate closed for `libcrux-ml-kem` =0.0.11; three §15.2 rows settled. |
| Record size bound | §8 | The Encaps1 state size is sourced (2,080 bytes); the cold record bound becomes about 7.3 KB (about 5.2 KB plus 2,080 bytes). The hot record bound (11,932 bytes) and the "up to about 12 KB per frame" figure are unchanged. |
| ML-KEM sizes (final review Minor 9) | §2, Sources | ML-KEM-768 and ML-KEM-1024 sizes cited from FIPS 203 Table 3 as quoted in `crates/cairn-primitives/tests/kat.rs` and hashed in `SOURCE.md`, instead of the research notes. |
| §7 frames on the pairing link | §6.2 | After Done, the pairing link carries §7 frames in the fast link record of §12; the switch point is the last flight. Closes a gap: §6.4 sends the hello there, and §6.2 defined only flight records. |
| FrodoKEM (decision D2) | none | The owner kept FrodoKEM-1344-SHAKE in suite 1 on the node (option 1, `decisions.md`, "FrodoKEM option decided by the owner"), so no suite identifier, flight, component or model query changed. |


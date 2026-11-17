# Protocol prior art for quantum-safe asynchronous messaging over a 200-240 byte LoRa mesh (as of 2026-11-17)

Conventions. Labels: [P] primary (spec, RFC, vendor's own repo/paper/blog about its own design), [S] secondary (third-party write-up, news, search-result summary), [V] vendor-reported (claim by the vendor of the thing, unaudited). "Derived" = my arithmetic from fetched figures, shown as such. Budget used: 24 web searches, 25 page fetches. Additional reads of public GitHub files via `gh api` (rosenpass whitepaper.md, msgs.rs, SPQR README, minisign README) are primary file reads and are not counted as fetches. Nothing below is from memory; blanks are in "Could not verify".

GitHub facts (`gh api`, run 2026-11-17; stars / last push / licence / archived):
- rosenpass/rosenpass 1449 / 2026-11-16 / Apache-2.0 / no
- signalapp/SparsePostQuantumRatchet 75 / 2026-11-12 / AGPL-3.0 / no
- signalapp/libsignal 6159 / 2026-11-13 / AGPL-3.0 / no
- FiloSottile/age 24354 / 2026-08-29 / BSD-3-Clause / no
- jedisct1/minisign 2891 / 2026-10-11 / ISC / no
- meshcore-dev/MeshCore 4084 / 2026-11-16 / MIT / no
- meshtastic/firmware 8598 / 2026-11-17 / GPL-3.0 / no
- markqvist/Reticulum 7736 / 2026-11-17 / NOASSERTION / no
- simplex-chat/simplex-chat 19713 / 2026-11-17 / AGPL-3.0 / no
- cryspen/hax 508 / 2026-11-16 / Apache-2.0 / no
- NicsTr/clatter (PQNoise in Rust) 0 / 2025-02-14 / MIT / no (stale, no SEEC)
- openpgpjs/openpgpjs 5981 / 2026-11-01 / LGPL-3.0 / no
- ProtonMail/go-crypto 426 / 2026-09-29 / BSD-3-Clause / no
- cloudflare/circl 1746 / 2026-11-16 / NOASSERTION / no
- mlswg/mls-implementations 134 / 2026-10-27 / none / no
- signalapp/libsignal-protocol-java 1842 / 2021-10-26 / GPL-3.0 / ARCHIVED (do not use)
- Not found by the API at the slug I tried: sequoia-pgp/sequoia, symbolicsoft/tamarin-prover, bblanche/proverif (slugs wrong or hosted on GitLab; not verified).

---

## 1. OpenPGP and successors: PQ status, composites, sizes, PGP failures, age, minisign

### Takeaway
PQC in OpenPGP is now a Proposed Standard (RFC 9980, June 2026) built as mandatory composites (ML-KEM-768+X25519, ML-DSA-65+Ed25519) on RFC 9580 keys. GnuPG follows the rival LibrePGP and does not implement RFC 9980. A PQ-encrypted-and-signed OpenPGP message carries at least ~4.4 KB of crypto material (derived), about 20+ LoRa packets, and a PQ certificate is tens of KB, so OpenPGP's packet format is the wrong object for the channel; its lessons are about what to avoid.

### Cited Findings
- RFC 9980 "Post-Quantum Cryptography in OpenPGP", Proposed Standard, last updated 2026-06-30, was draft-ietf-openpgp-pqc rev 17; extends RFC 9580; authors Kousidis (BSI), Roth, Strenzke (MTG), Wussler (Proton) — [IETF datatracker, P](https://datatracker.ietf.org/doc/draft-ietf-openpgp-pqc/). A secondary source gives May vs June 2026 for publication (search snippet) — [Sequoia search result, S](https://postquantum.com/security-pqc/post-quantum-openpgp-rfc-9980/).
- Algorithm IDs: 30 ML-DSA-65+Ed25519 (MUST), 31 ML-DSA-87+Ed448 (SHOULD), 32/33/34 SLH-DSA-SHAKE-128s/128f/256s (MAY), 35 ML-KEM-768+X25519 (MUST), 36 ML-KEM-1024+X448 (SHOULD) — [IETF datatracker, P](https://datatracker.ietf.org/doc/draft-ietf-openpgp-pqc/).
- Sizes (octets) from the RFC tables: ML-KEM-768 public key 1184, ciphertext 1088; ML-KEM-1024 public 1568, ciphertext 1568; ML-DSA-65 public 1952, signature 3309; ML-DSA-87 public 2592, signature 4627; SLH-DSA-128s signature 7856, 128f 17088, 256s 29792; Ed25519 signature 64, X25519 key share 32 — [IETF datatracker, P](https://datatracker.ietf.org/doc/draft-ietf-openpgp-pqc/).
- Composite construction: ML-KEM and ML-DSA are always composite with an ECC component (only SLH-DSA is standalone); decrypt/verify succeeds only if every component succeeds; KEM combiner modelled on X-Wing and binds ciphertexts and public keys into the KDF; AES-256 with the modern AEAD packet is required; all new algorithms need v6 keys except ML-KEM-768+X25519 may be a v4 encryption subkey — [postquantum.com, 2026-06-30, S](https://postquantum.com/security-pqc/post-quantum-openpgp-rfc-9980/).
- Sequoia: PQC only in the OpenSSL backend as of the 2025-11-15 post; pre-releases `sq 1.4.0-pqc.1`, `sequoia-openpgp 2.2.0-pqc.1`; example PQC certificate ~42 KB vs 2.3 KB for EC-only; interoperability pain expected; suggested workaround is two certificates (classical plus PQ) — [Sequoia blog, 2025-11-15, P](https://sequoia-pgp.org/blog/2025/11/15/202511-post-quantum-cryptography/). Fedora updates mention sequoia-sq 1.4.0 with RFC 9980 PQC, release dates not shown — [Fedora Bodhi via search, S](https://bodhi.fedoraproject.org/updates/FEDORA-2026-e29a5d24d9).
- OpenPGP.js (LGPL-3.0, pushed 2026-11-01) and Proton GopenPGP are listed as RFC 9980 implementers; Proton committed to hybrid PQ in Oct 2023 — [postquantum.com, S](https://postquantum.com/security-pqc/post-quantum-openpgp-rfc-9980/). I did not read the Proton/OpenPGP.js repos' own release notes.
- GnuPG: 2.5.0 (2024-07-05) added composite Kyber+ECC, experimental; GnuPG follows LibrePGP (Werner Koch, late 2023), does not implement RFC 9580/9980; RNP and Gpg4win back LibrePGP; LibrePGP KEM matches the RFC's except the "fixed info" string and adds Brainpool composites; GnuPG PQ signature support absent — [postquantum.com, S](https://postquantum.com/security-pqc/post-quantum-openpgp-rfc-9980/). Another snippet dates GnuPG 2.5.19 Kyber to 2026-04-24 (search snippets only, S) — [elcsoft.cl via search](https://elcsoft.cl/en/blog/tech/2026/04/26/gnupg-2519-ml-kem-kyber-openpgp-technical-guide/).
- Latacora (2019-07-16) failure list: no forward secrecy ("breaches are a question of when, not if"); web of trust/keyserver distribution is "theater"; key IDs leak metadata and who talks to whom; long-term keys "almost never what you want"; MDC can be stripped and the reference implementation released plaintext on MDC failure; usability so poor a quoted study lost users in two hours — [Latacora, P-opinion](https://www.latacora.com/blog/2019/07/16/the-pgp-problem/).
- age spec: header `age-encryption.org/v1`, stanzas, header MAC = HMAC-SHA-256 keyed by HKDF of the file key; 16-byte file key; X25519 recipient: fresh ephemeral per stanza, wrap key = HKDF(salt = ephemeral share || recipient), file key wrapped with ChaCha20-Poly1305 and a zero nonce; payload: 16-byte nonce, HKDF payload key, 64 KiB STREAM chunks with ChaCha20-Poly1305 and last-chunk flag; PQ recipient is MLKEM768-X25519 (X-Wing) via HPKE SealBase, `age1pq` / `AGE-SECRET-KEY-PQ-` prefixes, must not be mixed with non-PQ recipients; tagged `mlkem768p256tag` for hardware keys — [C2SP age.md, P](https://github.com/C2SP/C2SP/blob/main/age.md). The fetched page has no "what we omit" section; that age has no signatures or sender authentication is my inference from the spec's contents, not a quote. Go implementation label `age-encryption.org/mlkem768x25519`, implicit rejection noted — [Debian sources pq.go via search, S](https://sources.debian.org/src/age/1.3.1-3/pq.go).
- minisign: Ed25519-only "dead simple" sign/verify tool, compatible with signify; deliberately one job — [jedisct1/minisign README, P](https://github.com/jedisct1/minisign). I did not fetch signify docs; what they leave out is not sourced beyond the README's "minimal, one thing well".

### Inferences
- Derived: a PQ OpenPGP message to one recipient, signed, carries PKESK KEM material >= 1088 + 32 = 1120 B plus the signature >= 3309 + 64 = 3373 B, so >= ~4.5 KB before packet headers, wrapped key, and payload; at ~200 B per packet that is >= ~23 packets. A recipient's encryption public key alone is 1184 + 32 = 1216 B (6+ packets).
- The v4/v6 and LibrePGP/RFC 9580 split is itself a lesson: format optionality and algorithm agility produced an ecosystem fork. A closed system with one fixed ciphersuite avoids that.
- age's design shows what a small tool can omit (signatures, identity, keyservers, algorithm negotiation); it supports PQ only as a single hybrid recipient type with a mixing prohibition, which is a good downgrade-resistance pattern.

### Gaps
- Actual byte size of a real RFC 9980 encrypted+signed message (measured) — not found; only the derived lower bound above.
- Signify's and minisign's documented omissions; age's own "non-goals" text.
- Primary release notes for OpenPGP.js/Proton PQ support; primary GnuPG announcement dates.

---

## 2. Signal: PQXDH and SPQR / Triple Ratchet

### Takeaway
SPQR sends ML-KEM-768 keys and ciphertexts as Reed-Solomon erasure-coded chunks spread across ordinary messages, so any N received chunks reconstruct the object and loss is tolerated. It is the single most transferable mechanism, with open-source AGPL Rust code, ProVerif models, and hax/F* machine-checked panic-freedom and field arithmetic.

### Cited Findings
- SPQR blog 2025-10-02 (Connell, Schmidt): ML-KEM-768 EK 1184 B, CT 1088 B, shared secret 32 B; split into 64-byte EK1 (32-byte seed + 32-byte hash(EK)); full EK = 37 chunks, CT = 34 chunks; EK1 2 chunks, EK2 36, CT1 30, CT2 4 (these counts correspond to the page's example chunk size, real size not given there); ProVerif used to model roughly a dozen candidate protocols; hax translates Rust to F* on every CI run, proving the optimized code panic-free and pre/postconditions hold; partner Cryspen — [Signal blog, P](https://signal.org/blog/spqr/).
- ML-KEM Braid spec: recommends Reed-Solomon over GF(2^16) with chunk size w; alternative RaptorQ (~4% more messages per epoch); systematic encoding; examples use 32-byte codewords for ML-KEM-768: ~3 messages header, 30 ct1, 36 ek vector, 5 ct2+MAC; header 64 B (32 B seed + 32 B SHA3-256 of full ek); MAC 64 B per epoch (HMAC-SHA256); epoch recommended u64 big-endian; parameters for 512/768/1024: EK 768/1152/1536, CT1 640/960/1408, CT2 128/128/160 B; GF(2^16) means an attacker must block >99.9% of messages to stall, GF(2^8) ~86%; authenticator is ratcheted with HKDF; ProVerif models "reportedly" prove correctness, forward secrecy, PCS and mutual authentication (the page's wording is hedged) — [Signal ML-KEM Braid spec, P](https://signal.org/docs/specifications/mlkembraid/). Spec page undated.
- Repo: signalapp/SparsePostQuantumRatchet (AGPL-3.0); modules `chain.rs` (symmetric ratchet), `encoding/polynomial.rs` (Reed-Solomon systematic erasure codes, any N of N-chunk message), `v1` (ML-KEM Braid); machine-verified panic-free via hax+F*, finite-field arithmetic machine-verified correct, in CI; handwritten ProVerif models of the Braid and symmetric ratchet are in the repo, "can be used to prove" properties (the README does not claim a result); external contributions accepted with CLA — [repo README via gh api, P](https://github.com/signalapp/SparsePostQuantumRatchet).
- Triple Ratchet paper (ePrint 2025/078, EUROCRYPT 2025, revised 2025-03-13; Dodis, Jost, Katsumata, Prest, Schmidt): PQ3 amortizes about every 50 messages, but in other scenarios 2272 B of Kyber key plus ciphertext is retransmitted over many messages; erasure codes make PQ-ratchet communication "provably balanced"; authors found a critical flaw in earlier lattice ratchet-size optimizations and fix it relying on hint-MLWE; Katana shrinks the combined 2272 B to 1416 B at 192-bit security; goal is hybrid security (at least as strong as Double Ratchet and PQ-secure). Signal chose ML-KEM for rollout; Katana not deployed — [ePrint 2025/078, P](https://eprint.iacr.org/2025/078); sparse CKA follow-up ePrint 2025/2267 — [search result, S](https://eprint.iacr.org/2025/2267). A NIST talk says Katana depends on hint-MLWE and wants more public scrutiny — [NIST slides via search, S](https://csrc.nist.gov/csrc/media/presentations/2025/post-quantum-ratcheting-for-signal/post-quantum_ratcheting-schmidt_1.14.pdf).
- PQXDH blog 2023-09-19; spec rev 3 (2023-05-24, updated 2024-01-23): initial message carries identity key, ephemeral key, KEM ciphertext, prekey identifiers, AEAD ciphertext; XEdDSA signatures on signed EC prekey, last-resort KEM prekey, and each one-time KEM prekey; offline deniability classical only; authentication is NOT quantum-secure (an active quantum attacker gets no authentication guarantee; PQ deniable mutual authentication called an open problem); not designed to resist active quantum attackers — [Signal PQXDH spec, P](https://signal.org/docs/specifications/pqxdh/), [blog, P](https://signal.org/blog/pqxdh/).
- PQXDH formal analysis (Bhargavan, Jacomme, Kiefer): ProVerif symbolic (authentication, secrecy, with attacker conditions) and CryptoVerif computational (secrecy and authentication under GapDH for X25519 plus other assumptions); a full joint GapDH + UF-CMA proof for X25519 and XEdDSA is still needed — [Signal PQXDH spec, P](https://signal.org/docs/specifications/pqxdh/). Model repository location not verified.

### Inferences
- Derived: for ML-KEM-768 the EK+CT payload is ~1184 + 1088 = 2272 B (matches the paper's figure) and with a 64 B header and two 32 B MACs ~2.4 KB per ratchet epoch. At ~200 B payload per LoRa packet, that is ~12 packets per epoch, each of which can be piggybacked on a message instead of a standalone packet.
- Key limitation for the mesh: SPQR assumes a two-way flow of ordinary messages to carry chunks; a store-and-forward, one-way, or sparse conversation may stall PCS. PQ authentication at Signal is still classical, so a PQ-signature-free design must find authentication elsewhere (see section 3).

### Gaps
- Production chunk size (the spec gives only 32-byte examples), exact wire format, and measured overhead percentage — the blog gives no percentage.
- Whether Signal's ProVerif models are complete proofs vs partial; the models exist in the repo but I did not run them.

---

## 3. KEM-only authentication: KEMTLS, PQNoise, Rosenpass, WireGuard hardening

### Takeaway
Replacing signatures with KEM ciphertexts to authenticate (KEMTLS, PQNoise, Rosenpass) saves bytes when signatures are large, because a static ML-KEM-768 key costs 1184 B once (out-of-band) and one 1088 B ciphertext per handshake instead of a 3309 B signature plus key. Rosenpass shows the extreme: static Classic McEliece with a 524 KB public key distributed out-of-band so only a 188 B ciphertext crosses the wire. Proofs are symbolic (ProVerif) for Rosenpass and a generic fACCE-model proof for PQNoise.

### Cited Findings
- Rosenpass whitepaper (repo markdown, changelog entries through 2025-08-10): static KEM Classic McEliece 460896 (NIST round 3): ciphertext 188 B, secret key 13568 B, public key 524160 B, never sent on the wire; ephemeral KEM Kyber-512 (round 3): ciphertext 768, public key 800, secret key 1632 B; authenticity rests on Classic McEliece alone; forward secrecy rests on Kyber plus zeroization; optional PSK makes the protocol authenticate and output a key even if all asymmetric primitives fail; combination keeps all messages within a single IPv6 frame; responder stateless via an encrypted "biscuit"; rekey every ~2 minutes (initiator 130 s, responder 120 s); all symmetric keys/hashes 32 B — [whitepaper.md in rosenpass repo via gh api, P](https://github.com/rosenpass/rosenpass/blob/main/papers/whitepaper.md).
- Verification status in the whitepaper: symbolic analysis in ProVerif; a CryptoVerif computational proof "in progress" at the time of the text; whitepaper changelog admits implementation/spec mismatches (BLAKE2b vs BLAKE2s, an improper HMAC) that were then reconciled — [whitepaper.md, P](https://github.com/rosenpass/rosenpass/blob/main/papers/whitepaper.md). An issue notes the implementation used round-3 liboqs KEMs rather than final standards — [GitHub issue via search, S](https://redirect.github.com/rosenpass/rosenpass/issues/68).
- Rosenpass repo (Apache-2.0 and MIT dual files, active) contains `analysis/` ProVerif files (`01_secrecy.entry.mpv`, `02_availability.entry.mpv`, `crypto`, `prelude`, `rosenpass`) and `analyze.sh` running `proverif` — [rosenpass repo via gh api, P](https://github.com/rosenpass/rosenpass).
- Wire constants in code: session ID 4 B, biscuit ID 12 B, envelope 1+3+16+16 = 36 B (marked "TODO verify" in source), MAC 16 B, max message buffer 2500 B (marked "TODO fix") — [rosenpass msgs.rs via gh api, P](https://github.com/rosenpass/rosenpass/blob/main/rosenpass/src/msgs.rs). Exact InitHello/RespHello byte totals are not stated in what I read; derived lower bounds: InitHello >= epki 800 + sctr 188 = 988 B; RespHello >= ecti 768 + scti 188 = 956 B, plus AEAD tags, biscuit and the 36 B envelope.
- PQNoise (Angel, Dowling, Hülsing, Schwabe, Weber, ACM CCS 2022): generic recipe to replace Noise DH with KEMs; KEM keys cannot be combined like DH so randomness-hardening (static-ephemeral entropy combination, SEEC) is used; patterns achieve confidentiality and authenticity in the fACCE model with a generic proof for any valid PQNoise pattern; 13 patterns implemented in a 2026 C++ paper; Rust crate Clatter implements the handshakes but not SEEC — [search-result summary of CCS 2022 paper and eprints, S](https://www.cryptojedi.org/papers/pqnoise-20220519.pdf), [Clatter repo, P](https://github.com/NicsTr/clatter). The PDF could not be text-extracted; handshake sizes per pattern not obtained.
- KEMTLS (Schwabe, Stebila, Wiggers; ePrint 2020/534): authenticate the server with a KEM instead of signatures; size-optimized post-quantum KEMTLS needs "less than half the bandwidth" of size-optimized PQ TLS 1.3 and server CPU cycles fall ~90% (speed-optimized) — [ePrint 2020/534 abstract, P](https://eprint.iacr.org/2020/534). Successor IETF AuthKEM draft tables (draft marked to remove figures before publication): Kyber-768 with Falcon-512 chain 4564 B, with Dilithium-2 chain 8424 B authentication-plus-cert bytes; latest revision -07, May 2026 — [IETF AuthKEM drafts via search, S](https://datatracker.ietf.org/doc/html/draft-celi-wiggers-tls-authkem-07). KEMTLS security-proof details were not on the fetched page.
- A USENIX Security 2025 paper analyzes a hybrid WireGuard variant using Classic McEliece plus ML-KEM with ProVerif among tools — [USENIX 2025 paper via search snippet, S](https://www.usenix.org/system/files/usenixsecurity25-lafourcade.pdf). Not read.
- Post-Quantum WireGuard (2020) is the lineage of Rosenpass per the developer post (search snippet) — [pqc-forum post, S](https://groups.google.com/a/list.nist.gov/g/pqc-forum/c/bY2jwmvzfqk). WireGuard-style PSK hardening: the Rosenpass whitepaper uses the Rosenpass output key as WireGuard's PSK and requires the WG PSK to be initialised to a random value so no insecure key is established first — [whitepaper.md, P](https://github.com/rosenpass/rosenpass/blob/main/papers/whitepaper.md).

### Inferences
- A mesh node can pre-load a peer's static KEM public key by QR/NFC/SD only if the key is small: ML-KEM-768 at 1184 B (the OpenPGP table value) is plausible; McEliece's 524 KB is not. Rosenpass's trick (large static key, tiny ciphertext) therefore does not carry over; the small-ciphertext half does only if a small-ciphertext KEM existed — ML-KEM-768 ciphertext is 1088 B, ~6 packets.
- Rosenpass/PQNoise are interactive handshakes (2-3 flights); in a store-and-forward channel each flight can be a separate delayed delivery, so a 1-RTT-then-data design needs a PQXDH-like prekey mode.

### Gaps
- PQNoise per-pattern message sizes; KEMTLS handshake size tables from the paper; precise proven-property list for KEMTLS (not on fetched page); Rosenpass total handshake bytes.

---

## 4. Other post-quantum messengers

### Takeaway
Every deployed PQ messenger keeps classical signatures for authentication and only makes key agreement hybrid; each amortizes the 1-2.4 KB PQ payload over ordinary traffic (50-message cadence at Apple, 16 KB padded blocks at SimpleX, erasure chunks at Signal). None of the ones I verified is designed for 200-byte links; Briar is the delay-tolerant one but I found no PQ roadmap.

### Cited Findings
- Apple iMessage PQ3 (2024-02-21): each device registers a Kyber-1024 public key beside a P-256 key so the first message works while the recipient is offline; periodic Kyber-768 ratchet "approximately every 50 messages" and at least every 7 days; encryption keys signed with ECDSA P-256 in the Secure Enclave, plus a per-message ECDSA signature; ECDH ratchet 32 B per message, PQ ratchet >2 KB per rekey event, Padmé padding up to 12%; Tamarin symbolic proofs by ETH Zürich (Basin, Linker, Sasse) and game-based proofs by Stebila — [Apple Security blog, P](https://security.apple.com/blog/imessage-pq3/). Public availability of the Tamarin models: not verified.
- SimpleX (2024-03-14, v5.6 beta): sntrup761 added to the double ratchet; two KEM agreements run in lock-step because the KEM is non-interactive-incapable; PQ material (~2.2 KB) rides inside fixed 16 kB message blocks with zstd compression for large messages; no signatures at ratchet steps; design post mentions no formal verification; audits planned — [SimpleX blog, P](https://simplex.chat/blog/20240314-simplex-chat-v5-6-quantum-resistance-signal-double-ratchet-algorithm.html). A third-party mirror claims a Trail of Bits protocol review in July 2024 (unverified) — [search snippet, S](https://mintlify.wiki/simplex-chat/simplex-chat/security-and-privacy). Repo AGPL-3.0, active.
- MLS: X-Wing ciphersuite 0x004D (MLS_256_XWING_CHACHA20POLY1305_SHA256_Ed25519) merged in OpenMLS with no IANA code point; Cryspen 2024-04-11 sizes, X-Wing vs X25519: key package 2669 vs 299 B, Welcome 5457 vs 716 B, ratchet tree 4007 vs 408 B, self update 3954 vs 495 B (group size not stated on the page) — [Cryspen blog, V](https://cryspen.com/post/pq-openmls/). IETF draft-mahy-mls-pq-00 (March 2025): ML-KEM and hybrid suites give PQ confidentiality only, signatures stay classical — [IETF draft via search, S](https://www.ietf.org/archive/id/draft-mahy-mls-pq-00.html).
- Session: removed PFS in 2021; planned V2 protocol restores PFS with rotating keys and plans ML-KEM; not finalized as of the Dec 2025 report — [Privacy Guides 2025-12-03, S](https://www.privacyguides.org/news/2025/12/03/session-messenger-adds-pfs-pqe-and-other-improvements/).
- Delta Chat/Autocrypt v2: a March 2026 OpenPGP summit report says Delta Chat has PQC building blocks and plans production rollout later in 2026; Autocrypt v2 introduces clock-based rotation of key material — [LWN via search, S](https://lwn.net/Articles/1072870/). Threema is exploring ML-KEM (IBM collaboration, RWC March 2026), not shipped — [The Quantum Insider 2026-03-10, S](https://thequantuminsider.com/2026/03/10/ibm-signal-threema-quantum-safe-research/).
- Briar: described as Bramble-based, delay-tolerant (BLE/Wi-Fi Direct/USB), hours of delay in sparse networks — [low-quality guide via search, S](https://privacy-tools-guide.pages.dev/briar-messenger-offline-mesh-review/). No PQ roadmap found for Briar or Cwtch. Nothing found on Matrix PQ plans.

### Inferences
- PQ3's trick of registering a KEM key per device so the first message needs no round trip is directly relevant to offline use; its cost, a 1568 B Kyber-1024 key (OpenPGP table value for ML-KEM-1024) per device, must be delivered once out-of-band.
- Fixed-size blocks (SimpleX) are the opposite of LoRa's constraint, but the principle (piggyback PQ material on traffic) transfers.

### Gaps
- Matrix, Briar, Cwtch, Threema, Autocrypt v2 PQ details from primary sources; Apple Contact Key Verification; whether PQ3 Tamarin models are public.

---

## 5. Low-bandwidth and delay-tolerant precedents

### Takeaway
Reticulum is the best-designed prior art for tiny links (ephemeral-key per-packet encryption, 19 B minimum header, 297 B link setup) but is classical only and uses AES-CBC+HMAC. Meshtastic and MeshCore show what goes wrong when overhead is squeezed (no integrity, 2-byte MAC, ECB, fallback to legacy). UMSH is a newer LoRa-oriented design with SIV and 4-16 B MICs. LoRaWAN/BPSec are symmetric/key-hierarchy designs with no PQ.

### Cited Findings
- Reticulum manual: identity = Ed25519 signing + X25519 ECDH; token encryption based on Fernet with ephemeral Curve25519 ECDH-derived key, AES-256-CBC with PKCS7, HMAC-SHA256, no version/timestamp fields; each single-destination packet uses a new ephemeral key; link setup: Link Request 83 B, Link Proof 115 B, RTT packet 99 B = 297 B over 3 packets; keepalive 20 B; announce 167 B; minimum packet overhead 19 B derived by the fetcher (2 header + 16 address + 1 context), 35 B with two addresses; IFAC adds 1-64 B; physical MTU 500 B; links forward-secret by default, link-less packets only with ratchets enabled, plain/group destinations cannot have forward secrecy; pure-Python crypto fallback caution — [Reticulum manual, P](https://reticulum.network/manual/understanding.html). Page undated; repo pushed 2026-11-17.
- Meshtastic: channels AES-CTR (128/256-bit PSK), nonce = packet ID 64-bit | sender 32-bit | counter 32-bit, 0 B overhead, no integrity; experimental AES-CCM channels (firmware 2.8.1+, off by default) with 12 B tag and 4-byte sender/destination AD; DMs: X25519 shared secret hashed with SHA-256 to 32 B, AES-256-CCM, 8 B tag plus 4 B random nonce = 12 B overhead, no AD; optional XEdDSA 64 B signature (66 B encoded), absent on STM32WL, packets over 255 B go unsigned; ack proof HMAC-SHA256 truncated to 8 B (10 B encoded); node number = CRC-32 of public key; TOFU with spoofing edge cases; DMs not signed so they do not prove authorship to third parties; keys 1-255 derive from published defaults (obfuscation only); one-byte channel hash — [Meshtastic encryption technical reference, P](https://meshtastic.org/docs/development/reference/encryption-technical/). Security advisory: missing `pki_encrypted` flag silently falls back to legacy channel AES-CTR allowing someone holding the channel key to inject DMs that look PKC-encrypted (status not checked) — [GHSA-377p-prwp-4hwf via search, S](https://github.com/meshtastic/firmware/security/advisories/GHSA-377p-prwp-4hwf). A PR proposing ephemeral Curve25519 forward secrecy exists, merge status unknown — [PR 9116 via search, S](https://github-users.yhajoa.workers.dev/meshtastic/firmware/pull/9116).
- MeshCore: AES-128-ECB with zero padding, HMAC-SHA256 truncated to 2 bytes (encrypt-then-MAC), AES key = first 16 B of a 32 B ECDH secret and HMAC uses the full 32 B (no key separation); 1-byte source/destination and channel hashes — [spec/wiki pages via search, S](https://swaits.github.io/meshcore-spec/v0.1.0/14-crypto.html). The UMSH author's critique: ECB "textbook-insecure", 2-byte MAC = 1/65536 forgery chance per attempt, non-constant-time `memcmp`, 160-entry replay cache can wrap, group sender names unverified, padding wastes 0-15 B — [UMSH comparison page, P-for-UMSH / S-for-MeshCore, undated](https://umsh.dev/docs/protocol/meshcore-comparison.html). A PR proposes ChaCha20-Poly1305 (AEAD-4) plus session keys for forward secrecy, merge status unknown — [PR 1677 via search, S](https://worker-github.zxx930427.workers.dev/meshcore-dev/MeshCore/pull/1677).
- UMSH (LoRa-oriented mesh protocol): AES-SIV-style (nonce-misuse-resistant) AES-256-CTR with S2V/AES-CMAC MIC of 4, 8, 12 or 16 B; HKDF-SHA256 separate K_enc/K_mic; 4-byte monotonic frame counter; unicast header 1 B FCF + 3 B destination hint + 3 B source hint (or 32 B full key) + 5 B security info + MIC: 16 B total with 4 B MIC, 28 B with 16 B MIC, 45-57 B with full key; optional 64 B frame signature for multicast; Ed25519/X25519 identities; "optional PFS sessions" (mechanism not given) — [UMSH page, P-for-UMSH](https://umsh.dev/docs/protocol/meshcore-comparison.html).
- LoRaWAN 1.1: root keys NwkKey and AppKey; session keys FNwkSIntKey, SNwkSIntKey, NwkSEncKey, AppSKey (all AES-128); 4-byte MIC from AES-CMAC (1.1 uplink MIC is two 2-byte halves from two keys); 32-bit counter with only the low 16 bits transmitted but all 32 used in the MIC; JoinEUI replaces AppEUI — [ThingPark/TTN/MDPI via search, S](https://mdpi.com/1424-8220/22/10/3717). Primary LoRaWAN spec not read.
- BPSec: RFC 9173 defines BIB-HMAC-SHA2 (HMAC-256/384/512) and BCB-AES-GCM as default contexts, interoperability baseline; datatracker says January 2022, PDF header says November 2021 (conflict) — [RFC 9173 via search, S](https://datatracker.ietf.org/doc/rfc9173/). Details not read.
- Comcast Internet-Draft (2026-09-04, expires 2027-03-08) on PQC key fragmentation in low-power protocols: MTUs 40-127 B on IEEE 802.15.4; PQC objects 1-3 KB+; recommends authenticating fragments individually or verifying the whole reassembled object before acting, encrypting PQC objects at an inner layer before fragmenting, binding fragments to session/sequence/handshake step, bounding fragment count/buffers/timeouts, padding against fragmentation-pattern leakage; notes PQC objects have no internal redundancy so one lost fragment kills the object and selective loss is a DoS vector; does not discuss erasure coding; does not name LoRaWAN — [IETF draft, P (informational draft)](https://www.ietf.org/archive/id/draft-rfcxml-pqc-key-fragmentation-00.html).
- A 2025 PUCRS thesis on ML-KEM-style key exchange for LoRaWAN and an SBSeg paper on PQ root-key renewal for LoRaWAN exist (search snippets only) — [PUCRS thesis, S](https://tede2.pucrs.br/tede2/bitstream/tede/11682/2/GABRIEL_ROSSI_FIGLARZ_TES.pdf).

### Inferences
- Meshtastic's 12 B DM overhead and UMSH's 16 B header with 4 B MIC set the realistic floor for an authenticated, non-PQ frame: roughly 16-30 B of the 200-240 B packet before any PQ material.
- The mesh designs' failures (ECB, 2-byte MAC, CTR without integrity, silent downgrade, replay cache wrap, public default PSKs) are a checklist of what a new design must avoid.

### Gaps
- Military/space low-rate messaging precedents (nothing searched or found); Reticulum security audits; LoRaWAN and BPSec primary specs; MeshCore primary doc fetch.

---

## 6. Authentication without large signatures on air

### Takeaway
TESLA-style delayed key disclosure (RFC 4082; Galileo OSNMA) gives broadcast authentication with a short MAC plus a disclosed hash-chain key, signing only a root once. It needs loose time synchronization and buffering, and OSNMA's root signature is classical ECDSA P-256, so a PQ version needs a one-time PQ-signed root. KEM-based authentication (section 3) and out-of-band SAS/QR pairing are the other no-signature routes; PQ PAKEs are still drafts.

### Cited Findings
- TESLA (RFC 4082, June 2005): MACs with keys revealed after a delay; one-way chain K_i = F(K_{i+1}); per-interval MAC key K'_i = F'(K_i); packet = message, interval index, MAC, disclosed key K_{i-d}; receiver needs an upper bound on clock skew (loose sync, authenticated sync exchange); safe-packet condition x < i + d; d = ceil(2m/T_int) + 1, at least 2; security does not depend on network delay assumptions, too-short delay only causes authentic packets to be rejected; byte sizes are not given in the RFC — [RFC 4082, P](https://www.rfc-editor.org/rfc/rfc4082).
- Galileo OSNMA (secondary snippets): OSNMA data is 40 bits per I/NAV page (8 bit HKROOT + 32 bit MACK), 600 bits per 30 s subframe; initial configuration tag 40 bits, TESLA key 128 bits; root key authenticated by ECDSA P-256/SHA-256 signature, MACs HMAC-SHA-256; public key ID 2 effective 2025-12-10 — [EUSPA/GSC material via search, S](https://www.euspa.europa.eu/sites/default/files/documents/OSNMA%20definition%2C%20status%20and%20future%20developments.pdf). The EUSPA PDF could not be text-extracted; ICD not read.
- PQ PAKE: draft-vos-cfrg-pqpake (CPaceOQUAKE+, Vos, Jarecki, Wood) at -02, July 2026, individual draft not adopted; claims OPAQUE and SPAKE2+ fail against quantum attackers; -02 frames use cases as device pairing and long-lived passwords — [IETF draft via search, S](https://ftp.kaist.ac.kr/ietf/draft-vos-cfrg-pqpake-02.html). I found no CFRG adoption or RFC for CPace or any PQ aPAKE.
- Shortcake (Rust crate): 3-move SAS-based authenticated key agreement with an X-Wing (X25519+ML-KEM-768, SHA3-256) ciphersuite, users compare a SAS out-of-band — [docs.rs via search, S](https://docs.rs/crate/shortcake/0.1.0-pre.4/source/src/lib.rs). Maturity unknown (pre-release).
- Signal key transparency: automatic key verification layered on safety numbers, Merkle-style log audited by Cloudflare and Trail of Bits; does not prove phone number/username control; often not supported for chats you initiate — [Signal blog and TNW via search, S](https://signal.org/blog/automatic-key-verification/).
- Meshtastic DMs are deliberately not signed (either party could have produced the tag) — [Meshtastic reference, P](https://meshtastic.org/docs/development/reference/encryption-technical/); PQXDH offline deniability is classical-only — [Signal PQXDH spec, P](https://signal.org/docs/specifications/pqxdh/).

### Inferences
- OSNMA per-message cost is ~5 B tag + ~16 B key at those parameters (derived from 40 and 128 bits) plus periodic root distribution. Over store-and-forward with very delayed delivery, TESLA's safe-packet test needs a trustworthy clock bound; if radios lack synchronized clocks and messages arrive hours later, TESLA fits broadcast/beacon authentication, not mailbox messages.
- The root-signature step is the PQ gap: it needs one hash-based or ML-DSA signature per chain, sent rarely (one-time bootstrap), not per message.

### Gaps
- Sealed sender (not researched), one-time/few-time signature schemes (XMSS/LMS/SPHINCS+ variants) sizes and state-management caveats (not researched), CPace RFC status, QR/NFC pairing practice beyond Shortcake, a primary OSNMA ICD figure.

---

## 7. Trust and key management without the web of trust

### Takeaway
The converging practice is TOFU plus optional out-of-band verification (safety numbers/QR), with a transparency log where a server exists; offline meshes cannot run a log, so TOFU with key-change warnings and in-person pairing is the realistic base. I found little sourced material on signed introductions or revocation for offline devices.

### Cited Findings
- Latacora: web of trust and keyservers "theater"; long-term identity keys discouraged — [Latacora, P-opinion](https://www.latacora.com/blog/2019/07/16/the-pgp-problem/).
- Meshtastic uses TOFU: no signing authority, first key heard for a node number is bound to it, key changes can be surfaced but spoofing edge cases remain — [Meshtastic reference, P](https://meshtastic.org/docs/development/reference/encryption-technical/).
- Signal automatic key verification (transparency log with third-party auditors); client warns if auditor signatures are missing — [Signal blog via search, S](https://signal.org/blog/automatic-key-verification/).
- Apple ties PQ3 authentication keys to Contact Key Verification and signs encryption keys with timestamp-limited validity — [Apple Security blog, P](https://security.apple.com/blog/imessage-pq3/).
- Autocrypt v2 introduces clock-based rotation of key material — [LWN summit report via search, S](https://lwn.net/Articles/1072870/).
- PQ3 requires PQ rekey at least every 7 days — [Apple, P](https://security.apple.com/blog/imessage-pq3/) (a bounded-key-lifetime pattern).

### Inferences
- Short key lifetimes (Autocrypt clock rotation, PQ3's 7-day bound, Rosenpass's 2-minute rekey) are the practical substitute for revocation in offline systems: expiry replaces revocation lists.

### Gaps
- Signed introductions/vouching in deployed systems, revocation for offline devices, Apple CKV primary doc.

---

## 8. Group messaging at low bandwidth

### Takeaway
No source gave per-membership-change bytes for sender keys vs TreeKEM at these parameters. Asymptotics: TreeKEM costs O(log N) per update message and O(N log N) total; PQ MLS sizes are an order of magnitude larger than classical (Welcome 5457 vs 716 B). For a 200 B channel, pairwise fan-out or a shared symmetric group key rekeyed by a creator is more plausible than TreeKEM, but this is inference.

### Cited Findings
- TreeKEM commit messages carry ceil(log N) encryption keys and at least as many ciphertexts; total Omega(N log N) — [MLS cost summary via search snippet, S](https://infoscience.epfl.ch/record/304710/files/2022-1411.pdf).
- RWC 2024 slide example: N = 256, Kyber-512/Dilithium-2, 1 MB for the sender and 4 kB per downloader per update, relative to a pairwise baseline — [RWC 2024 slides via search, S](https://iacr.org/submit/files/slides/2024/rwc/rwc2024/122/slides.pdf).
- Sender keys described as TreeKEM of arity N (depth 1); crossover depends on parameter sizes — [USPTO filing via search, S (weak)](https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/12445416).
- Measured MLS (classical) per-update costs are only given in figures; Welcome/GroupInfo are "significantly larger than any handshake message" because they carry the full ratchet tree; experiments assume an ideal, ordered, always-available delivery service (loss and reordering not modelled) — [arXiv 2502.18303v2, 2026-02-27, P](https://arxiv.org/html/2502.18303v2).
- OpenMLS PQ sizes (Cryspen, 2024-04-11, vendor): key package 2669 B, Welcome 5457 B, self-update 3954 B — [Cryspen, V](https://cryspen.com/post/pq-openmls/).
- Meshtastic/MeshCore/UMSH groups use a single symmetric channel key (32 B in UMSH), which cannot authenticate individual senders without per-frame signatures — [UMSH page, P](https://umsh.dev/docs/protocol/meshcore-comparison.html); MeshCore group sender names unverified.

### Inferences
- Derived: a PQ self-update alone is 3954 B (~20 packets); MLS on this channel requires an ordered delivery service that a lossy mesh does not provide. A group design needs per-member PQ ciphertexts (1088 B each with ML-KEM-768) on any rekey, so fan-out cost is ~1088 B x members unless amortized.

### Gaps
- Per-membership-change byte counts for sender keys and TreeKEM at N = 5, 20, 100; MLS over lossy/unordered delivery in the literature.

---

## 9. Formal verification: public, forkable models and realistic effort

### Takeaway
Forkable today: Signal's SPQR (ProVerif models + hax/F* proofs, in repo), Rosenpass (ProVerif models in repo, Apache-2.0/MIT, with a README-level workflow), hax (Apache-2.0). PQXDH has published ProVerif/CryptoVerif analyses; I did not locate the model files. PQ3's Tamarin models, MLS and PQNoise/KEMTLS models were not confirmed public.

### Cited Findings
- SPQR: ProVerif models plus hax/F* extraction in CI, with documented local commands (`python3 hax.py extract`, `python3 hax.py prove`); AGPL-3.0 — [SPQR README via gh api, P](https://github.com/signalapp/SparsePostQuantumRatchet). Signal's own spec text is hedged ("reportedly prove"). Design-time ProVerif used for ~12 candidate protocols — [Signal blog, P](https://signal.org/blog/spqr/).
- Rosenpass: ProVerif symbolic model in `analysis/`, run by `analyze.sh`; CryptoVerif proof was in progress in the whitepaper text; code/spec drift found and fixed over time (BLAKE2b/2s, HMAC) — [rosenpass repo and whitepaper, P](https://github.com/rosenpass/rosenpass). This is a small team (nlnet-funded per a search result) maintaining a symbolic model beside a Rust implementation.
- PQXDH: ProVerif + CryptoVerif analysis by Bhargavan, Jacomme, Kiefer, with an acknowledged remaining gap in the joint X25519/XEdDSA assumption — [Signal PQXDH spec, P](https://signal.org/docs/specifications/pqxdh/).
- PQ3: Tamarin (ETH Zürich) and game-based proofs (Stebila) — [Apple blog, P](https://security.apple.com/blog/imessage-pq3/).
- PQNoise: generic fACCE proof; Clatter implementation lacks SEEC so it does not match the proven patterns exactly — [search summary, S](https://github.com/NicsTr/clatter).
- Triple Ratchet/Katana: security proof depends on hint-MLWE, still wanting public scrutiny — [ePrint 2025/078, P](https://eprint.iacr.org/2025/078).
- MLS formal analysis models: not found in this research.

### Inferences
- A realistic small-team scope: a ProVerif model of the handshake/ratchet only (secrecy, authentication, forward secrecy, PCS, key-compromise-impersonation cases), forked from SPQR's ProVerif files or Rosenpass's, with the implementation tested against the model's states. Rosenpass's history shows spec/code drift is the main risk, so pin protocol text to test vectors.

### Gaps
- Locations and licences of PQXDH, PQ3, KEMTLS, PQNoise and MLS model files; ProVerif/Tamarin repo stats (slugs not resolved).

---

## Synthesis (requested end sections)

### (a) Design ideas that transfer best to a 200-byte, lossy, offline-tolerant channel
1. Erasure-coded trickle of KEM material (source: SPQR / ML-KEM Braid; Triple Ratchet paper). Systematic Reed-Solomon over GF(2^16), any N of N chunks reconstruct, chunks ride in ordinary messages. Cost: ML-KEM-768 EK 1152 B + header 64 B + CT 1088 B + 2 x 32 B MAC per epoch (spec parameters), ~2.4 KB (derived) = ~12 packets of ~200 B; loss tolerance via extra chunks. Verified: ProVerif models, hax/F* panic-freedom; PCS needs two-way traffic.
2. Sparse (amortized) PQ ratchet instead of per-message PQ (source: PQ3, SPQR). PQ3: ~every 50 messages, at least every 7 days, >2 KB per rekey; ECDH ratchet 32 B per message. For a mesh, replace "50 messages" with a time- and count-bounded rule tolerant of days of offline.
3. KEM-only authentication with transcript-bound combiner, no signatures on air (source: Rosenpass, PQNoise, KEMTLS, X-Wing combiner in RFC 9980). Cost: one ML-KEM-768 ciphertext 1088 B per authenticated key agreement vs 3309 B ML-DSA-65 signature (+1952 B public key); static pk 1184 B must be pre-shared out-of-band. Do not use McEliece (524160 B pk).
4. Minimal authenticated frame with small, misuse-resistant overhead (source: UMSH, Meshtastic DM, Reticulum). UMSH 16 B total (1 FCF + 3 dest hint + 3 src hint + 5 sec info + 4 MIC), 28 B with 16 B MIC; Meshtastic DM 12 B; Reticulum min 19 B. Use a 4+ byte MIC (not MeshCore's 2 B), nonce-misuse-resistant SIV, a counter-based nonce, key separation via HKDF.
5. Out-of-band pairing to bind identity keys (source: Signal safety numbers, Shortcake SAS, Rosenpass pre-distributed keys, Meshtastic TOFU as baseline). Cost: a hash fingerprint (32 B per this survey's 32 B hashes) plus the 1184 B static ML-KEM key delivered by QR/NFC/storage, not radio.
6. Fragment-level authentication and whole-object verification, with bounded reassembly (source: Comcast key-fragmentation draft; SPQR per-epoch MAC). Bind each chunk to session/epoch/type; verify the reassembled object with a 32 B MAC (SPQR) before use; cap buffers and timeouts.
7. TESLA-style delayed-disclosure MACs for broadcast/beacons and group announcements (source: RFC 4082, OSNMA). Cost ~5 B tag + ~16 B disclosed key per message at OSNMA's parameters (derived); needs a loose clock bound and a one-time PQ-signed root (not on air per message). Conditional: poor fit for deeply delayed mailbox messages.
8. Short key lifetimes plus expiry in place of revocation (source: PQ3 7-day PQ rekey bound, Autocrypt v2 clock rotation, Rosenpass 2-minute rekey). Cost: a timestamp/epoch counter (SPQR recommends u64 epoch, 8 B; smaller epochs wrap, an 8-bit epoch repeats after 256 keys).

### (b) PGP failures a new design must not repeat
- No forward secrecy and long-lived keys as identity (Latacora). Use ratcheted/ephemeral keys with expiry.
- Web of trust and keyserver key distribution (Latacora: "theater"). Use in-person/QR pairing and TOFU with loud key-change warnings.
- Metadata leakage via key IDs/recipient IDs (Latacora). Use short hashed hints knowingly (UMSH 3 B, Meshtastic 1 B) and treat them as a privacy trade-off.
- Malleability and optional integrity (MDC stripped, plaintext released on failure; Meshtastic CTR has no integrity). Authenticated encryption only; reject failing packets, never release plaintext, never silently downgrade (Meshtastic advisory).
- Size blow-up: PQ OpenPGP cert ~42 KB (Sequoia example); keys/signatures in the format on the wire are unusable here.
- Format optionality and ecosystem fork (v4/v6, LibrePGP vs RFC 9580): one fixed ciphersuite, no negotiation. age's no-mixing rule for PQ recipients is a good model.
- Poor usability: pairing and verification must be one scan, not a ceremony.
- Over-signing (non-deniability) is a design choice, not a given: Meshtastic DMs are deliberately unauthored to third parties, and PQXDH has classical-only deniability, which is stated as an open problem for PQ.
- Mesh-specific failures to avoid: ECB, 2-byte MAC, no key separation, non-constant-time MAC comparison, replay cache that wraps, public default PSKs (all documented above).

### (c) What I could not verify
- PQNoise per-pattern handshake byte sizes and KEMTLS paper tables and proof statements (PDF not extractable; only abstract-level and draft-table figures).
- Exact Rosenpass InitHello/RespHello/InitConf byte totals (only derived lower bounds); Rosenpass whitepaper PDF was unreadable by the fetch tool, I used the repo's markdown source.
- Real measured size of an RFC 9980 encrypted+signed message; Proton/OpenPGP.js/GnuPG primary release notes; GnuPG PQ dates (secondary only).
- Signal's production chunk size and wire format; whether SPQR ProVerif models fully verify (README does not say).
- Public availability and location of PQXDH, PQ3, KEMTLS, PQNoise and MLS formal models; ProVerif/Tamarin repo stats.
- Primary specs for LoRaWAN 1.1, BPSec (algorithm details), Galileo OSNMA ICD (figures from secondary snippets).
- Matrix PQ plans, Briar/Cwtch PQ, Threema detail, Autocrypt v2 PQ detail, Apple Contact Key Verification.
- Military/space low-rate messaging precedents, sealed sender, one-time/few-time signature sizes and statefulness, signed introductions/vouching, revocation for offline devices, per-membership-change bytes for sender keys vs TreeKEM, MLS over lossy delivery.
- Merge status of Meshtastic PR 9116 and MeshCore PR 1677; whether the Meshtastic advisory is fixed; MeshCore primary encryption doc (used mirrored specs through search).
- SimpleX's 2024 Trail of Bits cryptographic review (third-party mirror only).

---

## Source register (access status)

| Source | Date | Label | Access |
|---|---|---|---|
| IETF datatracker RFC 9980 (draft-ietf-openpgp-pqc) | 2026-06-30 | P | fetched, first 100k chars of ~796k read (tables only) |
| postquantum.com RFC 9980 article | 2026-06-30 | S | fetched |
| Sequoia blog PQC | 2025-11-15 | P | fetched |
| Latacora "The PGP Problem" | 2019-07-16 | P-opinion | fetched |
| C2SP age.md | undated | P | fetched |
| minisign README | undated | P | gh api |
| Signal SPQR blog | 2025-10-02 | P | fetched |
| Signal ML-KEM Braid spec | undated | P | fetched |
| SPQR repo README | 2026-11 | P | gh api |
| ePrint 2025/078 Triple Ratchet | 2025-03-13 rev | P | fetched |
| Signal PQXDH blog and spec | 2023-09-19; rev 2024-01-23 | P | both fetched |
| Rosenpass whitepaper.md, msgs.rs, analyze.sh, repo tree | whitepaper entries to 2025-08-10 | P | gh api (PDF fetch failed: unreadable) |
| ePrint 2020/534 KEMTLS | undated | P | fetched (abstract) |
| PQNoise PDF (cryptojedi) | 2022-05-19 | P | fetched, unreadable binary; summary via search only |
| IETF AuthKEM drafts | 2024-2026 | S | search snippets only |
| Apple PQ3 blog | 2024-02-21 | P | fetched |
| SimpleX v5.6 blog | 2024-03-14 | P | fetched |
| Cryspen PQ OpenMLS | 2024-04-11 | V | fetched |
| draft-mahy-mls-pq-00 | 2025-03 | S | search snippet only |
| arXiv 2502.18303v2 MLS efficiency | 2026-02-27 | P | fetched |
| Reticulum manual | undated | P | fetched |
| Meshtastic encryption technical reference | undated | P | fetched |
| Meshtastic advisory and PR 9116 | undated | S | search snippets only |
| MeshCore spec/wiki, PR 1677 | undated | S | search snippets only |
| UMSH comparison page | undated | P-for-UMSH | fetched (two fetches counted) |
| RFC 4082 TESLA | 2005-06 | P | fetched |
| EUSPA OSNMA PDF | undated | P | fetched, unreadable binary; figures from search snippets (S) |
| draft-vos-cfrg-pqpake-02 | 2026-07 | S | search snippet only |
| Shortcake crate | pre-release | S | search snippet only |
| LoRaWAN security sources (MDPI, ThingPark, TTN) | various | S | search snippets only |
| RFC 9173 BPSec contexts | 2021/2022 conflict | S | search snippet only |
| Comcast key fragmentation draft | 2026-09-04 | P (informational draft) | fetched |
| Signal key transparency coverage | 2026 | S | search snippets only |
| Session (Privacy Guides) | 2025-12-03 | S | search snippet only |
| Delta Chat/Autocrypt (LWN), Threema (Quantum Insider) | 2026-03 | S | search snippets only |
| RWC 2024 slides, EPFL MLS paper, USPTO filing | various | S | search snippets only |

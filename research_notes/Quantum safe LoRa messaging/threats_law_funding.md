# Threat model, known failures, legal position and review/funding routes for a quantum-safe LoRa-mesh messenger on ESP32-class devices (as of 2026-11-17)

Scope note: defensive design research. General information, not legal advice. Labels: [P] primary (the issuing body or the advisory itself, read in full or via `gh api`), [S] secondary (commentary, news, aggregator, or a search-tool summary of a page I did not read directly), [V] vendor-reported. Search budget: 25 of 25 searches and 24 of 25 fetches used. Several topics got one search only, so coverage is uneven; see Gaps in each section and the final "could not verify" list.

---

## 1. Why radio makes "record now, decrypt later" practical; what guidance bodies say

### Takeaway
LoRa is a broadcast medium: anyone in range can record frames without the sender or receiver knowing, so the captured ciphertext is a permanent artefact. The published LoRa-sniffing work I found uses low-cost SDRs, but I found no paper that measures passive capture range. Guidance bodies converge on 2030-2035 migration dates; BSI and ANSSI favour hybrid constructions, NSA does not require them, and BSI withdrew its support for Classic McEliece for new designs on 1 Oct 2026.

### Cited Findings
**Radio capture**
- CloakLoRa (ICNP 2020) built its covert-channel decoder on a low-cost receive-only SDR dongle (RTL-SDR class) [S, search summary of paper] — [CloakLoRa](https://www4.comp.polyu.edu.hk/~csyqzheng/papers/CloakLoRa-ICNP20.pdf)
- SDR-LoRa (Computer Networks) is an open-source, full software-defined LoRa implementation covering modulation, demodulation and preamble detection [S] — found via the search at [alphaxiv TEMPEST-LoRa](https://www.alphaxiv.org/abs/2506.21069.md); I did not fetch the SDR-LoRa paper itself.
- A PMC article citing LoRadar notes SDRs were "deemed unsuitable due to high SNR requirements" for some passive monitoring [S] — [PMC10490483](https://pmc.ncbi.nlm.nih.gov/articles/PMC10490483). This conflicts in tone with CloakLoRa; the two are about different goals (wide-area monitoring vs. decoding a known link).
- TEMPEST-LoRa (arXiv 2506.21069, ACM CCS 2025) shows existing LoRa nodes and gateways can be used to receive exfiltrated data, and notes low-cost SDRs can receive the signal [S] — [arXiv](https://arxiv.org/html/2506.21069v1)
- LoRaWAN offers confidentiality, integrity and device authentication but no privacy: every message carries an identifying device address [S, search summary of Robyns et al., WiSec 2017] — [Robyns 2017](https://documentserver.uhasselt.be/bitstream/1942/24046/1/robyns2017physical.pdf)

**NIST**
- NIST IR 8547 final page lists "10/27/26: IR 8547 (Final)" after the initial public draft of 11/12/24 [P] — [NIST CSRC](https://csrc.nist.gov/pubs/ir/8547/final). The page itself shows no deprecation dates; I could not extract the PDF text.
- Per a secondary summary: published 27 Oct 2026, draft withdrawn same day; quantum-vulnerable public-key algorithms deprecated from 1 Jan 2031, disallowed after 2035; final report extends deprecation to 128-bit parameters such as P-256 and RSA-3072; a hybrid with at least one approved input (e.g. ML-KEM) can be validated under FIPS 140 even if other inputs are disallowed [S] — [postquantum.com](https://postquantum.com/security-pqc/nist-ir-8547-final/). A different secondary source says NIST's Regenscheid stated the 2035 disallowance was not intended to apply to hybrid modes [S] — [search summary, quantumcomputingreport etc.](https://quantumcomputingreport.com/nist-releases-final-ir-8547-establishing-definitive-post-quantum-cryptography-transition-timeline-and-deprecation-schedules/)

**NSA CNSA 2.0** (primary FAQ returned HTTP 403; all below is secondary)
- ML-KEM-1024 (Category 5) for key establishment at all classification levels; smaller ML-KEM/ML-DSA sets do not satisfy CNSA 2.0 [S] — [nhimg.org guide](https://nhimg.org/cnsa-2-0-transition-guide)
- NSA will not require hybrid products; reservations cite complexity and compatibility, and hybrids are called an interim measure [S] — [Entrust, May 2024](https://www.entrust.com/blog/2024/05/nsa-announces-update-to-commercial-national-security-algorithm-suite-2-0-and-quantum-computing-faq)
- Milestones reported: first procurement milestone 1 Jan 2027; CNSA 2.0 mandated by 31 Dec 2031; all NSS quantum-resistant by 2035 [S] — [nhimg.org](https://nhimg.org/cnsa-2-0-transition-guide). Entrust (2024) predates these dates, so the sources may reflect different FAQ versions.

**BSI**
- BSI note dated 1 Oct 2026: Classic McEliece should not currently be used for new developments or planning of new cryptographic applications; current results do not enable a practical attack on the TR-02102-1 parameter sets [P] — [BSI note PDF](https://www.bsi.bund.de/SharedDocs/Downloads/EN/BSI/Crypto/Notes_Classic_McEliece.pdf). The note page itself did not mention hybrids or preferred alternatives.
- Reporting on the advisory: ML-KEM and FrodoKEM are not affected and should be preferred; hybrids with a classical scheme still give at least classical security; TR-02102-1 Classic McEliece entries to be revised in early 2027 [S] — [postquantum.com](https://postquantum.com/security-pqc/classic-mceliece-key-recovery-bsi/)
- Cryptanalysis cited by that article (all IACR ePrint, unreviewed preprints, bit-operation estimates, memory not charged unless stated): Ghoshal–Ishai–Jain–Sun ePrint 2026/1630 (about 2^130 to 2^149); Saarinen 2026/1786 (about 2^127 to 2^145); Weis 2026/1984 (about 2^94 to 2^102, or 2^110 to 2^128 with memory charged); claimed levels 2^143 / 2^207 / 2^272 for Categories 1/3/5. No practical attack run, no key recovered [S] — same article. I did not open the ePrints.
- TR-02102-1 version 2026-01 (Feb 2026): fixed end dates for stand-alone classical public-key use (end 2031 generally, end 2030 for very high protection need), after which classical must run alongside PQC [S] — [search summary, postquantum.com BSI pages](https://postquantum.com/security-pqc/bsi-tr-02102-cryptographic-guideline-update/). Not verified against the PDF.

**ANSSI**
- Follow-up position paper dated 21 Dec 2023: ANSSI "still strongly emphasizes the necessity of hybridation" and encourages prototyping hybrid solutions [S, from search summary of primary doc] — [ANSSI follow-up paper](https://cyber.gouv.fr/en/publications/follow-position-paper-post-quantum-cryptography). The search summary notes "mandatory" in some blogs is overstated relative to the official wording.
- ANSSI's 11 Oct 2023 guide page mentions hybrid and planned first security visas for hybrid-PQC products, and does not mention FrodoKEM, Classic McEliece or store-now-decrypt-later [P] — [messervices.cyber.gouv.fr](https://messervices.cyber.gouv.fr/guides/en-follow-position-paper-post-quantum-cryptography)

**NCSC UK**
- Milestones: by 2028 define goals, discovery, initial plan; by 2031 highest-priority migration; by 2035 all systems; published 20 Mar 2025, v1.0, page modified 3 Aug 2026 per structured data [P] — [NCSC](http://www.ncsc.gov.uk/guidance/pqc-migration-timelines)
- Page does not use the term store-now-decrypt-later; it tells owners to record each dataset's expected lifetime and adversary value; it notes the hybrid ML-KEM mechanism is not yet standardised and may change [P] — same.

### Inferences
- A mesh messenger's ciphertext is cheap to record by anyone nearby, with no access to infrastructure; its confidentiality lifetime requirement is set by the user's secrets, not by the radio. For long-lived secrets the guidance dates (2030-2035) are not a safe horizon; design as if recorded traffic will be attacked.
- BSI and ANSSI point toward hybrid (classical plus PQC); NSA is the outlier and is targeting national security systems, not field consumer devices. A hybrid ML-KEM plus X25519 key exchange is the position consistent with BSI, ANSSI and NIST's FIPS 140 allowance. This is my reading, not a quoted recommendation.
- Of the "conservative" schemes, Classic McEliece is now disfavoured for new designs by BSI; FrodoKEM is the conservative choice that BSI says is unaffected, but its ciphertext and public-key sizes are large for a 255-byte LoRa frame (size figures not verified here).

### Gaps
- No measured passive-capture range for LoRa with SDR/directional antennas; no peer-reviewed passive-sniffing-at-range paper found.
- NSA CNSA 2.0 FAQ primary not read (HTTP 403). NIST IR 8547 dates only secondary. BSI TR-02102-1 PDF and ANSSI follow-up PDF not read in full.
- No NCSC, ANSSI or NSA statement found that recommends Classic McEliece or FrodoKEM specifically for long-term secrets (only BSI discussed them, per secondary reports).

---

## 2. Security failures found in LoRa mesh messengers (2023-2026)

### Takeaway
Meshtastic has a long record of key-management, identity-binding and downgrade bugs, plus 2024-2026 availability bugs; MeshCore has a third-party audit listing weak symmetric design; Reticulum states it is experimental and unaudited. Root causes recur: weak or duplicated keys, identity not bound to the public key, silent fallback to weaker modes, unauthenticated group channels, and unbounded parsing.

### Cited Findings
**Meshtastic firmware advisories** (from `gh api repos/meshtastic/firmware/security-advisories`, read 2026-11-17, [P]):
| GHSA / CVE | Published | Severity | Summary |
|---|---|---|---|
| GHSA-gq7v-jr8c-mfr7 / CVE-2025-52464 | 2025-06-18 | critical | Repeated public/private keypairs |
| GHSA-95pq-gj5v-4fg2 / CVE-2025-55293 | 2025-08-16 | critical | Crafted NodeInfo packets overwrite any publicKey saved in NodeDB |
| GHSA-377p-prwp-4hwf / CVE-2025-53627 | 2025-12-29 | medium | Forged DMs with no PKC show up as encrypted |
| GHSA-45vg-3f35-7ch2 / CVE-2025-55292 | 2026-01-27 | high | Attacker can spoof licensed-amateur flag for a node |
| GHSA-c967-qc39-3hf5 / CVE-2025-21608 | 2025-02-15 | medium | Forged packets over MQTT appear as DMs without PKC |
| GHSA-vqcq-wjwx-7252 / CVE-2024-47078 | 2024-09-25 | high | Authentication/authorization bypass via MQTT |
| GHSA-h8mh-p4r3-4jv7 / CVE-2024-47079 | 2024-10-07 | medium | Remote hardware module lacked channel verification |
| GHSA-xfmq-5j3j-vgv8 / CVE-2024-51500 | 2024-11-04 | medium | No check for broadcast-address source; DDoS amplification |
| GHSA-4q84-546j-3mf5 / CVE-2025-24798 | 2025-07-10 | medium | Unimplemented routing reply crashes node |
| GHSA-33hw-xhfh-944r / CVE-2025-24797 | 2025-04-11 | critical | Malformed packet handling gives controlled buffer overflow |
| GHSA-4hjx-54gf-2jh7 / CVE-2024-47065 | 2025-07-11 | low | Traceroute responses not rate-limited |
| GHSA-7ph5-2mjv-69h8 / CVE-2026-42566 | 2026-07-09 | high | Malformed User.long_name over LoRa breaks client decode |
| GHSA-mjx5-98jq-q736 / CVE-2026-44359 | 2026-04-20 | critical | CI workflow code execution via pull_request_target (supply chain) |
| GHSA-6mwm-v2vv-pp96 / CVE-2025-53637 | 2025-07-10 | medium | Command injection in GitHub Action |

Root causes and lessons:
- **Duplicate/low-entropy keys (CVE-2025-52464).** Two causes: vendor flashing procedures cloned keypairs across devices; the rweather/crypto library did not initialise its randomness pool on some platforms. Affected versions after 2.5.0; fixed in 2.6.11 (warns on compromised keys, delays key generation until the LoRa region is set, adds entropy sources); 2.6.12 wipes known-compromised keys. CVSS v4 9.5. Workaround: factory reset, and the advisory warns this may still give low-entropy keys on some platforms [P] — [GHSA-gq7v-jr8c-mfr7](https://github.com/meshtastic/firmware/security/advisories/GHSA-gq7v-jr8c-mfr7). Lesson: generate keys on-device after first user entropy, test RNG health at boot, never provision identical images with pre-generated keys, detect and refuse known-bad keys.
- **Key substitution (CVE-2025-55293).** A node's key could be cleared by sending NodeInfo with an empty key, then replaced with an attacker's key [P] — advisory via `gh api`. Lesson: key pinning must not be clearable by an unauthenticated message; key changes need an explicit, authenticated or user-confirmed path.
- **Downgrade and spoofing (CVE-2025-53627).** When asymmetric decryption fails the firmware falls back to legacy AES-256-CTR channel encryption; clients could not tell PKC-encrypted from legacy DMs, so anyone knowing the channel key could inject forged "DMs" [P] — advisory via `gh api`. Lesson: no silent fallback; the UI must show the cryptographic mode per message; a downgrade must fail closed.
- **Node ID not bound to key (CVE-2025-55292).** NodeID is derived from MAC address, not the public key; a forged NodeInfo claiming amateur "HAM mode" (which disables encryption) made peers drop to the channel key [P] — advisory via `gh api`. Lesson: derive identifiers from public keys; make mode changes non-forgeable.
- **Meshtastic's own documented limits:** channel PSK encryption "does not include authentication" so any PSK holder can impersonate anyone; AES-CTR keystream derived from sender node number and packet ID; TOFU for DM keys with NodeDB of 120 entries on nRF52840/ESP32 so fake nodes can push out real ones; packet signature (XEdDSA) takes 66 of 255 bytes of a frame so large broadcasts go unsigned; default policy COMPATIBLE accepts unsigned packets; forward secrecy and replay protection are not discussed on that page [P] — [Meshtastic limitations page](https://meshtastic.org/docs/about/overview/encryption/limitations/). The project's older comments page states its developers are not cryptography experts and an outside commenter called lack of forward secrecy worrying [S, search summary] — [Meshtastic comments page](https://meshtastic.org/docs/about/overview/encryption/comments/).
- **Talk:** "Meshtastic Attacktastic" (HOPE 16, speaker Dave Schwartzberg) covers physical attacks, privacy leaks, key management, jamming and encryption/authentication weaknesses [S, abstract only; date not listed] — [Thinkst Citation](https://citation.thinkst.com/talk/99769)

**MeshCore**
- A GitHub search of `meshcore-dev/MeshCore` security-advisories via `gh api` returned no advisories [P, empty result; may mean none public or access restricted].
- An independent audit hosted on a personal Debian page (April 2026) lists an out-of-bounds write on maximum-length messages, a CLI buffer overflow, trace-flood denial of service, a one-byte group-channel hash enabling message injection, and describes AES-128-ECB with no IV and 2-byte truncated HMAC-SHA256 [S, unofficial, unverified against source] — [MeshCore audit](https://people.debian.org/~winnie/meshcore/BugOverview.html). A third-party wiki states ECB was chosen for code size and RAM and that group messages carry no sender authentication [S] — [eastmesh wiki](https://wiki.eastmesh.au/meshcore/encryption/). A researcher blog says advisories were never configured and a reported flaw was not communicated [S, one author's claim] — [alainx277](https://hn.jakechampion.name/reader/https://alainx277.com/posts/meshcores-problem-with-security/). No CVEs for MeshCore found.

**Reticulum**
- `gh api` for `markqvist/Reticulum` security-advisories returned empty [P].
- Release notes: 1.1.9 fixed a bz2 decompression-bomb issue in Resource transfers; 1.3.9 labelled a critical security update for the rnsh remote shell with details withheld [S, release-aggregator pages] — [1.1.9](https://newreleases.io/project/github/markqvist/Reticulum/release/1.1.9), [1.3.9](https://newreleases.io/project/github/markqvist/Reticulum/release/1.3.9).
- The project manual says Reticulum is experimental and needs a thorough review by independent cryptographers; it invites audit sponsorship [S, mirror of docs] — [manual mirror](https://git.willy.club/William/Reticulum/blame/commit/1fd59f1a02e060d63a744568e83affe7d43de841/docs/manual/whatis.html).

### Inferences
- The dominant failure pattern is not broken primitives but key lifecycle, identity binding, fallback and parsing: all are design decisions a new project controls from day one.
- Packet-size pressure (66 of 255 bytes for a signature) is why mesh projects skip authentication; a PQ design will face a much worse version of this trade-off. A post-quantum signature in every packet will not fit; authentication must be amortised (session keys, MACs after an authenticated handshake).
- An unauthenticated group/channel key is the weakest link in all three projects; a new design should avoid shared-key group sender impersonation.

### Gaps
- LoRaWAN attack literature (join-procedure, replay, key-management flaws): I did not search for it specifically; only the Robyns privacy point is cited. Listed as unverified.
- No Meshtastic or MeshCore academic paper on cryptographic design found in the one search; the CVE record is the main evidence.
- Whether the MeshCore audit claims hold against current source is unverified.

---

## 3. Metadata and traffic analysis on a broadcast mesh

### Takeaway
Meshtastic-style packets expose sender, destination, packet ID, hop limit and channel hash in the clear, and RF fingerprinting can identify a physical transmitter regardless of higher-layer crypto. Radio presence, timing and signal strength cannot be hidden.

### Cited Findings
- Cleartext header exposes sender and destination node numbers, packet ID, hop limit and channel hash in Meshtastic (describing the project's design; the official limitations page does not list the fields, so the field list comes from a search summary of secondary write-ups) [S] — [Meshtastic overview/limitations context](https://meshtastic.org/docs/about/overview/encryption/limitations/); [eoffice.net write-up](https://eoffice.net/is-meshtastic-encrypted/)
- Robyns et al. (WiSec 2017): fingerprinting 22 LoRa devices across 3 chipsets using inexpensive SDRs at 1 Msps; fingerprints arise from analog hardware imperfections; datasets and code released [S, search summary] — [Robyns 2017](https://documentserver.uhasselt.be/bitstream/1942/24046/1/robyns2017physical.pdf)
- Later deep-learning fingerprinting (25 devices, IQ/FFT inputs) reports accuracy degrades when operating environment changes [S] — [arXiv 2208.14964](https://arxiv.org/pdf/2208.14964v1.pdf)
- A self-jamming scheme to confuse an eavesdropper has been validated on SDR hardware (physical-layer defence; not a messenger design) [S] — [HAL Brest](https://hal.univ-brest.fr/hal-04802774v1/document)
- Meshtastic AES-CTR keystream is derived from sender node number and packet ID (so those fields are inherent to decryption, not hideable without redesign) [P] — [limitations page](https://meshtastic.org/docs/about/overview/encryption/limitations/)

### Inferences (not sourced; designer reasoning)
- What an observer learns even with perfect payload encryption: that a transmission occurred, when, how long (airtime reveals length class), on which channel, signal strength and direction (enabling location with several receivers), the RF fingerprint of the transmitter, and, unless headers are encrypted, the sender/receiver IDs and hop count from which the mesh topology and social graph can be built.
- Mitigations and cost on a duty-cycle-limited channel: padding to fixed length (costs airtime), rotating or per-session pseudonymous identifiers and encrypted headers (costs a few bytes and key-management state), sealed-sender style addressing (costs a handshake and bytes), cover traffic (directly consumes the duty-cycle budget and battery; cost not measured here). None of these hides RF presence, timing-of-activity bursts, signal direction or the RF fingerprint. The system cannot hide that a particular radio is transmitting.

### Gaps
- No LoRa-specific traffic-analysis or metadata-privacy paper found. No quantified cost for padding or cover traffic at LoRa data rates. Direction-finding range and accuracy for LoRa not found.

---

## 4. Device capture and physical attacks (ESP32, nRF52)

### Takeaway
Espressif has published fault-injection and side-channel bypasses of secure boot and flash encryption on older ESP32 revisions and on ESP32-C3/C6; ESP32-S3 is stated to have countermeasures against the 2023 EMFI attack but is listed as theoretically exposed to CPA on XTS-AES. Assume a captured field device can be dumped by a well-equipped adversary; store keys accordingly.

### Cited Findings
- CVE-2019-15894 (Sept 2019): fault injection bypasses Secure Boot digest verification; impact minimised if Flash Encryption is also enabled [V/P, Espressif advisory] — [Espressif advisory](https://www.espressif.com/en/news/Espressif_Security_Advisory_Concerning_Fault_Injection_and_Secure_Boot)
- CVE-2019-17391 (Nov 2019): fault injection during reset corrupts eFuse reads and can expose Flash Encryption and Secure Boot keys; ESP32-D0WD-V3 has ROM checks; no software mitigation for other revisions [V/P] — [Espressif advisory](https://espressif.com/en/news/Security_Advisory_Concerning_Fault_Injection_and_eFuse_Protections)
- AR2023-005 / CVE-2023-35818 (July 2023): EMFI redirects execution into ROM UART download mode, bypassing Secure Boot V2 and Flash Encryption; applies to ESP32 chip revisions v3.0 and v3.1; ESP32-S2, -C3, -S3 and future chips have countermeasures [V/P] — [AR2023-005](https://documentation.espressif.com/AR2023-005%20Security%20Advisory%20Concerning%20Bypassing%20Secure%20Boot%20and%20Flash%20Encryption%20Using%20EMFI%20EN.pdf) (via search summary)
- AR2023-007 (issued 2024-01-05): combined CPA, voltage glitch and buffer overflow on ESP32-C3/C6 recovers flash content; needs about 600,000 traces and roughly 5 days, about 128 bytes per run; per-device keys mean it does not scale to a class of devices; no software or hardware fix; ESP32-S3 not listed as affected but listed among XTS-AES chips where CPA "can theoretically be applicable" [V/P, read in full] — [AR2023-007](https://documentation.espressif.com/AR2023-007%20Security%20Advisory%20Concerning%20Bypassing%20Secure%20Boot%20and%20Flash%20Encryption%20using%20CPA%20and%20FI%20attack%20on%20ESP32-C3%20and%20ESP32-C6%20EN.html)
- Meshtastic's own documentation lists physical attacks as a weakness class [S, talk abstract] — [Thinkst](https://citation.thinkst.com/talk/99769)

### Inferences
- Treat flash encryption as a delay, not a guarantee, against a lab adversary. Mitigations that do not rely on hardware: wrap long-term keys with a user passphrase (strong KDF) so a flash dump yields ciphertext; use forward secrecy so a captured device does not expose past traffic; support revocation by peers and a duress/wipe action; keep identity key separate from session keys. A secure element reduces but does not remove risk; not evaluated here.

### Gaps
- nRF52 readout-protection bypass publications: not searched; unverified. ESP32-S3 specific published key-extraction attack not found. Secure-element options and costs not researched.

---

## 5. Implementation attacks on post-quantum code on microcontrollers

### Takeaway
Timing and power side channels on ML-KEM on Cortex-M4 are well documented, and first-order masking has been broken at second order. Any on-device PQ implementation needs constant-time code, masking if the attacker can observe power/EM, and fault countermeasures, and should be treated as leaking until independently tested.

### Cited Findings
- KyberSlash (TCHES 2025 issue 2; CHES 2025 Best Paper per project site): secret-dependent division timings in Kyber implementations including the reference code; attack on Cortex-M4 recovered Kyber768 keys within 4 minutes in 10 of 10 experiments; patched; Valgrind-based detection applied to over 1,000 SUPERCOP implementations [P/S, paper abstract via search] — [ePrint 2024/1049](https://eprint.iacr.org/2024/1049)
- Second-order attack on a first-order masked Kyber768 on Cortex-M4 recovered the long-term key from about 2,200 decapsulation power traces [S, search summary of ePrint 2026/2448, preprint] — [ePrint 2026/2448](https://eprint.iacr.org/2026/2448); Ledger Donjon blog reports a second-order CPA against mkm4 [S] — [Donjon](https://donjon.ledger.com/blog/second-order-side-channel-attack-masked-kyber768/)
- Plaintext-checking-oracle attacks on masked Keccak used in ML-KEM, up to 7 shares, on Cortex-M4 builds [S, ePrint 2026/777] — [ePrint](https://eprint.iacr.org/2026/777)
- A fine-shuffling countermeasure defeated by template attack; shuffling overhead about 25% on ML-KEM-768 decapsulation [S, ePrint 2026/934; venue AFRICACRYPT 2026] — [ePrint](https://eprint.iacr.org/2026/934)
- Simple power analysis shows post-KyberSlash patched code still leaks: key recovery in about 30 seconds on the standard implementation and about 3 hours on a shuffled one [S, ePrint 2024/2051] — [ePrint](https://eprint.iacr.org/2024/2051.pdf)
- Related masked-FrodoKEM work on Cortex-M4 (ePrint 2025/1065, CHES 2025 poster) and a side-channel attack on masked ML-DSA (CRYPTO 2025 talk) exist [S, titles only] — [ePrint 2025/1065](https://eprint.iacr.org/2025/1065)

### Inferences
- Standard protections (my summary, not individually sourced here): constant-time code, masking, shuffling, implicit rejection and re-encryption checks in decapsulation for CCA security, hardware RNG health checks. The preprints show masking and shuffling both have published breaks, so none is a proof of side-channel resistance.
- Threat relevance depends on the adversary: a remote radio attacker cannot measure power; an adversary who captures a device and can trigger decapsulations could. This argues for limiting what a stolen unlocked device can be made to decrypt.

### Gaps
- Falcon / FN-DSA, Classic McEliece and hash-based signature (SLH-DSA, LMS/XMSS) fault and side-channel papers: not searched. ML-DSA covered by title only. RNG-failure and decapsulation-failure/misuse specifics beyond Meshtastic's RNG bug: not researched. Preprints (2026 ePrints) are unreviewed.

---

## 6. Protocol-level risks specific to this channel

### Takeaway
I found no source dedicated to these protocol risks on LoRa; this section is design inference tied to evidence from Sections 2-3.

### Cited Findings
- Meshtastic's DM fallback to legacy encryption is a real-world downgrade (CVE-2025-53627) — [GHSA via gh api, P]
- NodeInfo/key-overwrite and licensed-mode spoofing show unknown-key-share and mode-switching attacks in practice (CVE-2025-55293, CVE-2025-55292) — [GHSA via gh api, P]
- A MeshCore audit alleges no IV/nonce and a 1-byte group hash (replay/injection exposure) — [S] [audit](https://people.debian.org/~winnie/meshcore/BugOverview.html)
- Meshtastic unauthenticated packet handling produced DDoS amplification and rate-limit gaps (CVE-2024-51500, CVE-2024-47065) — [P, gh api]
- The 66-byte signature in a 255-byte LoRa frame (Meshtastic) quantifies the size pressure — [Meshtastic limitations](https://meshtastic.org/docs/about/overview/encryption/limitations/) [P]

### Inferences (design reasoning; unsourced)
- A large PQ handshake over a shared duty-cycle budget gives an attacker a cheap denial-of-service lever (forcing handshakes or re-keying). Require a cheap proof of work or cookie before expensive state, rate-limit per peer, and make re-keying peer-initiated and authenticated.
- Nonce reuse after power loss on a device with no reliable counter: use random or synthetic nonces, or persist counters before use with a safety margin; reuse of AES-CTR-like keystreams leaks plaintext XOR.
- Ratchet state loss and desynchronisation after reset is a normal field event; design recovery without silently dropping to non-forward-secret mode.
- Downgrade to classical-only must fail closed and be visible in the UI, per CVE-2025-53627.
- Group membership: avoid shared symmetric group keys with no sender authentication (Meshtastic, MeshCore); membership changes need re-keying, which is expensive on duty-cycle.

### Gaps
- No empirical or published analysis of PQ handshake airtime or DoS cost on LoRa found. No source for KCI or unknown-key-share analysis of specific PQ messenger protocols (e.g. PQXDH, ML-KEM ratchets) fetched.

---

## 7. Law (general information, not legal advice)

### Takeaway
US export rules treat published open-source encryption as not subject to the EAR; a 2021 rule dropped the email notice except for non-standard cryptography, though the BIS web pages I read still describe a notice. Amateur-radio rules in the US ban encoding to obscure meaning, so encrypted payloads cannot go over amateur allocations. EU dual-use, Wassenaar and national bans on civilian encryption/LoRa were not researched.

### Cited Findings
- BIS page: publicly available encryption source code "is not subject to the EAR once the email notification per section 742.15(b) is sent"; notices made before September 2016 under TSU remain valid; page shows no date and does not mention non-standard cryptography [P] — [BIS](https://www.bis.gov/learn-support/encryption-controls/encryption-items-not-subject-to-ear)
- Snell & Wilmer alert: BIS final rule issued 26 Mar 2021, effective 29 Mar 2021 (FR 2021-05481) eliminated the email notification for publicly available encryption source code except code using "non-standard cryptography" (described as proprietary or unpublished encryption); licensing and classification requirements for non-standard items unchanged [S, law-firm alert] — [swlaw](https://www.swlaw.com/publication/legal-alerts/2936)
- Conflict: BIS-hosted text of 742.15 (last updated 4 Feb 2025) still requires notice for public source code providing non-standard cryptography [S, search summary] — [BIS notice pages](https://bis.gov/node/6731). Whether a novel hybrid PQ construction counts as "non-standard cryptography" was not found in any source; the rule applies fact-specifically. I did not retrieve the Federal Register text.
- 47 CFR 97.113(a)(4) prohibits "messages encoded for the purpose of obscuring their meaning, except as otherwise provided herein"; also bars communications in which the licensee has a pecuniary interest, with listed exceptions [P] — [Cornell LII](https://www.law.cornell.edu/cfr/text/47/97.113); most recent amendment listed 20 Jun 2014 (eCFR shows Title 47 updated 9/03/2026; current text per eCFR not confirmed).
- Origin: WRC-03 Article 25.2A text (transmissions between amateur stations of different countries shall not be encoded to obscure meaning, with a space-station control exception) adopted into US rules in 2006 [S, search summary of FCC 2006 rule] — [FCC final rule, 71 FR 25982](https://www.govinfo.gov/content/pkg/FR-2006-05-03/pdf/06-4028.pdf)
- Meshtastic itself has a licensed "HAM mode" that disables encryption, and a spoofing bug on it (CVE-2025-55292) — [GHSA via gh api, P]

### Inferences
- A product intended for amateur bands must not offer content encryption there (authentication/signatures that do not obscure meaning are a distinct question for counsel). ISM-band LoRa (unlicensed) is a different regime from amateur allocations.
- A project run commercially or with sold hardware has different obligations than a pure open-source repo; I did not research licensing, product liability or consumer-protection duties.

### Gaps
- EU dual-use regulation (Reg. 2021/821) treatment of open-source crypto, Wassenaar category 5 part 2 text, countries restricting civilian encryption or LoRa use, and liability/licensing points: not researched. FR citation text and current eCFR 742.15 not read. Any claim about these must be filled by counsel.

---

## 8. Honest claims

### Takeaway
Reputable bodies avoid saying PQC is "proven secure against quantum computers"; they speak in NIST categories, "hybrid", and conservative-assumption language. Commentary calls "quantum-proof" and "future-proof" red flags.

### Cited Findings
- A PostQuantum blog argues no post-quantum algorithm has a proof of security against quantum attack, and that NIST, ETSI and IETF RFC 9794 avoid the word "quantum-proof"; labels the term a "yellow flag" [S, commentary; the standards-wording claim is the author's and unverified here] — [postquantum.com Q-FUD](https://postquantum.com/post-quantum/q-fud/)
- Kaspersky blog "Quantum of Lies" covers hype and says cryptographers repeatedly demanded proof of a vendor's claims but received excuses [S, vendor commentary; one subject named only as Gerck in the summary] — [Kaspersky](https://www.kaspersky.com/blog/quantum-cryptography-2024-hype/52884/)
- BSI's note on Classic McEliece shows a standardised-track scheme's security level was revised substantially downward within a year of being recommended [P/S as in Section 1]
- NIST IR 8547 and CNSA 2.0 speak of "quantum-vulnerable" and "quantum-resistant" (terminology, per search summaries) [S]

### Inferences
- Defensible wording: "Hybrid key exchange (X25519 + ML-KEM-768, a NIST Category 3 KEM per FIPS 203 -- parameter claim not verified here) intended to resist known quantum attacks; not independently audited; implementation not side-channel hardened." Avoid "unbreakable", "quantum-proof", "military-grade", "future-proof", "anonymous", "untraceable".

### Gaps
- No standards-body or peer-reviewed statement on the "quantum-proof" term found. NIST category definitions and FIPS 203 text not fetched.

---

## 9. Independent review and funding

### Takeaway
NLnet's NGI Zero Commons Fund is closed (final call 1 Jun 2026); NLnet reopens later with new programmes (next deadline reported as 3 Jan 2027). OTF Security Lab offers free design, cryptographic and code review to internet-freedom projects. ARDC funds open-source amateur-radio digital work but only for nonprofit applicants. Sovereign Tech Fund needs a base-technology case and over EUR 50,000 of work.

### Cited Findings
**Audit cost and providers**
- OSTIF example: an unscoped $143,000 firm quote became $71,000 after scoping and competitive discount; AWS-funded 10 audits in 2022-2023 averaged $74,000 per audit; 2024 average $3,700 per found-and-fixed vulnerability; overhead 13% [V, OSTIF self-reported] — [OSTIF reports](https://ostif.org/wp-content/uploads/2025/02/2024-OSTIF-Annual-Report.pdf), [2025 report](https://ostif.org/wp-content/uploads/2026/01/OSTIF-2025-Annual-Report.pdf)
- No Trail of Bits, NCC Group, Cure53, Least Authority, Radically Open Security or 7ASecurity price list found. Trail of Bits has worked with OTF (blog, Jan 2024) [S] — [Trail of Bits](https://blog.trailofbits.com/2024/01/15/internet-freedom-with-the-open-technology-fund/)
- OTF Security Lab: independent audits including early-stage design assessments, cryptographic design reviews and code reviews; OTF-supported projects eligible and non-OTF projects relevant to internet freedom may apply; contact security_lab@opentech.fund; cost, timeline not stated; findings published after responsible disclosure [P, docs] — [OTF Security Lab](https://docs.opentech.fund/otf-application-guidebook/our-labs/security-lab)
- OTF Rapid Response Fund: $1 to $50,000 for efforts under six months, average awards $5,000-$25,000; no deadlines; for people facing digital attacks by repressive state actors; includes emergency decentralized communications and patches; technical services including security audits through partners [P] — [OTF guidebook](https://docs.opentech.fund/otf-application-guidebook/our-funds-and-fellowships/rapid-response-fund)
- OTF Internet Freedom Fund: reported $10,000-$900,000 for up to 24 months; schedule conflicts between sources (rolling vs every 2 months); no official 2026 call found [S, aggregators] — [grantedai](https://grantedai.com/grants/internet-freedom-fund-open-technology-fund-41f4c781)

**Grants**
- NLnet NGI Zero Commons Fund: thirteenth and final call closed 1 Jun 2026; grants roughly EUR 5,000 to 50,000; fund planned EUR 21.6 million through 2027; NLnet paused new submissions pending evaluation of NGI Zero; says regular calls resume after summer with three new programmes under the Open Internet Stack (Restack, CodeSupply, ELFA); NGI Taler and Fediversity continue [P] — [Commons Fund page](https://www.nlnet.nl/commonsfund), [NLnet stocktaking](https://nlnet.nl/news/2026/20260612-NGIZero-stocktaking.html). A later NLnet news page (16 Jun 2026) shows a next deadline of 3 Jan 2027, an office hour on 25 Nov 2026, and Restack and CodeSupply as open for proposals [P] — [NLnet news](https://nlnet.nl/news/2026/20260616-67-new-projects.html). Which programme fits a messenger, and the amounts for the new programmes, are not stated in what I read; the earlier page said the pause conflicts with the sidebar saying they are already open.
- Sovereign Tech Fund: eligible activities develop or maintain open digital base technologies; security audits can be included; estimated cost of work must exceed EUR 50,000; OSI/FSF licences; not for prototypes and currently not seeking user-facing applications; about 6 months from submission to contract; no deadline shown (application platform) [P] — [sovereign.tech/programs/fund](https://sovereign.tech/programs/fund). A news item said the platform had been paused during a transition and reopened [S, unconfirmed date] — [search summary].
- ARDC: deadlines listed as Jan 15, Apr 1, Jul 1, Sep 1 (2027 schedule; applications after 1 Sep 2026 reviewed 15 Jan 2027); evaluation 60-120 days; contract and funds release about four months from deadline; US 501(c)(3) and international nonprofits eligible, for-profits not; individuals need a fiscal sponsor; all outputs must be freely available (GPL/AGPL/MIT/BSD/LGPL; CERN OHL) [P] — [ARDC apply](https://www.ardc.net/apply/). Priority areas include R&D on open hardware/software such as SDRs and new modulation techniques [S, 2025 annual report via search] — [ARDC annual report](https://www.ardc.net/wp-content/uploads/2025-Annual-Report.pdf). A May 2026 award of $21,200 to the Deep Space Exploration Society is listed [S] — search summary. Typical grant size not stated on the page.
- Prototype Fund, Mozilla, ARDC-adjacent Signal foundations: not researched.

### Inferences
- A realistic sequence: (1) request an OTF Security Lab design and cryptographic review at the specification stage if the project can credibly serve internet-freedom users (censorship or surveillance resistance); (2) apply to NLnet's new programme call due 3 Jan 2027 if scope fits (check programme text); (3) ARDC for the radio/open-hardware angle through a nonprofit sponsor, with the next listed deadline in the schedule being 15 Jan 2027 as the first of the 2027 dates. A commercial audit from an OSTIF-style scoped engagement implies a five-figure to low-six-figure order of magnitude based on the OSTIF figures only; firm-specific quotes unknown.

### Gaps
- Typical NLnet amount in the new programmes, Sovereign Tech Fund application deadlines in 2026-27, OTF IFF official 2026 terms, Prototype Fund and Mozilla details, audit-firm pricing, Least Authority/ROS/7ASecurity/NCC/Cure53 availability: unverified.

---

## FINAL DELIVERABLES

### (a) Threat table
| Adversary | Capability | Must guarantee | Cannot guarantee |
|---|---|---|---|
| Passive recorder (SDR in range, no infrastructure) | Records all frames indefinitely; later attacks them with future cryptanalysis or quantum computers | Payload confidentiality via hybrid classical+PQ KEM; forward secrecy; per-message keys | That transmissions are unobserved; RF presence, timing, frame length class |
| Active radio attacker (replay, inject, jam, forge node info) | Injects frames, replays after long delays, forges identity or mode | Authenticated key binding, replay protection, no silent downgrade, bounded cost of handshakes | Availability against deliberate jamming |
| Traffic analyst (multi-receiver) | Builds contact graph from headers, timing, signal strength, direction finding, RF fingerprints | Minimise cleartext identifiers, rotating pseudonyms, padding where affordable | Hiding who transmits where; physical location of a transmitter; linking by RF fingerprint |
| Captured device (lab or field) | Flash dump, fault injection, side-channels; ESP32 advisories show bypasses on some silicon | Passphrase-wrapped keys, forward secrecy, peer revocation, optional wipe/duress | Protection of keys in RAM of an unlocked device or against a funded lab with the device |
| Malicious or compromised group member | Holds shared keys, impersonates or injects | Per-sender authentication if group messages exist; re-keying on membership change | Confidentiality from a current legitimate member |
| Implementation attacker (timing/power/fault on PQ code) | Recovers keys from leaking code on a device they can probe | Constant-time code, masking as feasible, fault checks, independent test | Proof of resistance (published masked-Kyber breaks exist) |
| Supply chain (CI, library, vendor flashing) | Poisoned build, cloned keys | Reproducible builds, on-device key generation, no pre-provisioned keys | Trust in third-party silicon or compilers |

### (b) Must-not-claim list
- "Quantum-proof", "unbreakable", "future-proof", "military-grade", "NSA/CNSA compliant" (CNSA 2.0 requires ML-KEM-1024 per secondary sources and does not endorse unreviewed hybrids).
- "Anonymous", "untraceable", "metadata-free" or "cannot be tracked" (RF presence, timing, direction and fingerprints remain).
- "Audited", "independently reviewed" or "formally verified" before it has happened and with scope stated.
- "Secure against side-channel / physical attacks" or "tamper-proof keys" on ESP32-class hardware.
- "Forward secrecy / post-compromise security" without stating the conditions (ratchet state intact, no state loss).
- "Compliant with export law / legal in all countries / legal on amateur bands" (encrypted content is prohibited on US amateur allocations).
- "Resistant to jamming or denial of service."
- That Classic McEliece is recommended by BSI (withdrawn for new designs 1 Oct 2026).
- Any NIST/FIPS "certified" or "validated" language for the implementation.

### (c) Three most realistic review and funding routes
1. **OTF Security Lab (free design and cryptographic review, code review).** Apply by online form or security_lab@opentech.fund; no published deadline, cost not stated; eligible if relevant to internet freedom. Pair with OTF Rapid Response Fund ($1-$50,000; average $5,000-$25,000; no deadline) only if the use case is an active emergency need under repressive state actors.
2. **NLnet, programmes reopening under the Open Internet Stack (Restack, CodeSupply).** Next deadline reported 3 Jan 2027; office hour 25 Nov 2026. The closed NGI Zero Commons Fund gave roughly EUR 5,000-50,000; new-programme amounts unverified. Check which programme accepts a messenger before applying.
3. **ARDC (via a nonprofit applicant or fiscal sponsor).** Listed 2027 deadlines 15 Jan, 1 Apr, 1 Jul, 1 Sep; decision 60-120 days; funds about four months from deadline; open-source and open-access required; for-profits ineligible. Typical amount not published on the page read. Sovereign Tech Fund is the fallback only if the project grows into widely used base technology (work cost over EUR 50,000, no prototypes, about 6 months to contract).
   - Paid audit fallback: OSTIF-style scoping suggests roughly $71,000 to $74,000 per engagement in the examples cited, vendor-reported; no price found for the named firms.

### (d) What I could not verify
- NSA CNSA 2.0 primary FAQ (403) and its hybrid and timeline wording; BSI TR-02102-1 PDF and ANSSI follow-up PDF text; NIST IR 8547 dates from NIST itself; ANSSI view on FrodoKEM/Classic McEliece.
- The 2026 ePrints behind the BSI Classic McEliece advisory (read only via a news article); the 2026 masked-ML-KEM attack preprints (via search summaries).
- Passive LoRa capture range; LoRa traffic-analysis and direction-finding studies; costs of padding and cover traffic.
- LoRaWAN attack literature; nRF52 readout-protection bypasses; ESP32-S3 key-extraction attacks; Falcon, Classic McEliece and hash-based signature implementation attacks; RNG-failure literature beyond Meshtastic.
- MeshCore audit claims against source; any MeshCore advisories; Reticulum advisories (empty `gh api` result).
- Federal Register text of the 2021 BIS rule and current eCFR 742.15; whether novel PQ designs are "non-standard cryptography"; EU dual-use, Wassenaar, national bans; liability and licensing points.
- Audit pricing for Trail of Bits, NCC Group, Cure53, Least Authority, Radically Open Security, 7ASecurity; Prototype Fund, Mozilla, Sovereign Tech Fund 2026-27 deadlines and typical grant amounts; NLnet new-programme amounts and scope; OTF Internet Freedom Fund 2026 terms; ARDC typical grant size.
- Verification of the "quantum-proof" wording claims about NIST, ETSI and RFC 9794; NIST category definitions.

---

## Source access log
Read in full via fetch: GHSA-gq7v-jr8c-mfr7; nlnet.nl/commonsfund; NLnet stocktaking (2026-06-12); NLnet news (2026-06-16); csrc.nist.gov IR 8547 final page; BSI Classic McEliece note; messervices.cyber.gouv.fr guide; ncsc.gov.uk timelines; Meshtastic limitations page; Thinkst talk page; BIS encryption-items page; Snell & Wilmer alert; Cornell LII 97.113; sovereign.tech/programs/fund; ARDC apply page; OTF Rapid Response and Security Lab guidebook pages; Espressif AR2023-007; postquantum.com (NIST IR 8547 final; BSI Classic McEliece). `gh api` read-only: meshtastic/firmware advisories and six descriptions; meshcore-dev/MeshCore and markqvist/Reticulum returned empty.
Failed: NSA CNSA 2.0 FAQ PDF (403); nvlpubs NIST IR 8547 PDF (unreadable binary); cyber.gouv.fr PDF (redirect, followed only to the guide page).
Search-summary only (not opened): all other links above marked [S], including CloakLoRa, Robyns 2017, KyberSlash, 2026 masked-ML-KEM ePrints, MeshCore audit, Reticulum releases, OSTIF reports, OTF aggregator pages, ARDC annual report, ANSSI follow-up PDF, Espressif AR2023-005 and earlier advisories, Kaspersky and PostQuantum commentary.

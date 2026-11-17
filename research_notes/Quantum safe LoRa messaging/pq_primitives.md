# Post-quantum primitives for a very low-bandwidth (LoRa, ~200-240 B packet) messenger, as of 2026-11-17

Conventions. All sizes in bytes. Labels: [P] primary (spec, standard, project site, official datasheet), [S] secondary (news, aggregator, search-result snippet that I could not open in full), [V] vendor-reported. "liboqs datasheet" = raw `docs/algorithms/<kem|sig>/<name>.md` from `open-quantum-safe/liboqs` main, fetched 2026-11-17 with curl; it is a datasheet of the specification version named in each file (cited per row). Packets column = ceil(bytes/200), arithmetic only, assumes 200 B usable payload. Nothing here is written from memory; blanks are listed under "Gaps".

Budget note: the 25-search / 25-fetch budget was spent. Several items were only seen as search-result snippets and are labelled [S] and listed in Gaps for confirmation.

---

## Q1. Exact sizes table (KEM, signature, hash-based, additional-signature candidates)

### Takeaway
Only ML-KEM-512 (800 B pk, 768 B ct), sntrup761 (1158/1039) and Classic McEliece (ct 96-208 B but pk 261 KB-1.36 MB) have ciphertexts or keys that can plausibly be sent over LoRa at all; for signatures, only the additional-signature candidates SQIsign (sig 200), MAYO-2 (239), SNOVA (272-388) and the multivariate UOV family (sig 96-135 with huge or compressed pk) approach one packet. Standardized signatures are 666 B (Falcon-512 padded) to 7856 B (SLH-DSA-128s).

### Cited Findings

#### KEMs (liboqs datasheets, [P] datasheet of the named spec version; fetched 2026-11-17)
| Scheme / set | NIST cat. | pk | sk | ct | ss | Packets (pk / ct) | Source (spec version in datasheet) |
|---|---|---|---|---|---|---|---|
| ML-KEM-512 | 1 | 800 | 1632 | 768 | 32 | 4 / 4 | [ml_kem.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/ml_kem.md) (FIPS 203) |
| ML-KEM-768 | 3 | 1184 | 2400 | 1088 | 32 | 6 / 6 | same |
| ML-KEM-1024 | 5 | 1568 | 3168 | 1568 | 32 | 8 / 8 | same |
| mceliece348864 (and "f") | 1 | 261120 | 6492 | 96 | 32 | 1306 / 1 | [classic_mceliece.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/classic_mceliece.md) (SUPERCOP-20221025) |
| mceliece460896 (and "f") | 3 | 524160 | 13608 | 156 | 32 | 2621 / 1 | same |
| mceliece6688128 (and "f") | 5 | 1044992 | 13932 | 208 | 32 | 5225 / 2 | same |
| mceliece6960119 (and "f") | 5 | 1047319 | 13948 | 194 | 32 | 5237 / 1 | same |
| mceliece8192128 (and "f") | 5 | 1357824 | 14120 | 208 | 32 | 6790 / 2 | same |
| HQC-1 | 1 | 2241 | 2321 | 4433 | 32 | 12 / 23 | [hqc.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/hqc.md) (spec dated 2025-08-22) |
| HQC-3 | 3 | 4514 | 4602 | 8978 | 32 | 23 / 45 | same |
| HQC-5 | 5 | 7237 | 7333 | 14421 | 32 | 37 / 73 | same |
| FrodoKEM-640 (AES/SHAKE) | 1 | 9616 | 19888 | 9752 | 16 | 49 / 49 | [frodokem.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/frodokem.md) (ISO prelim. proposal 2023-03-14) |
| FrodoKEM-976 | 3 | 15632 | 31296 | 15792 | 24 | 79 / 79 | same |
| FrodoKEM-1344 | 5 | 21520 | 43088 | 21696 | 32 | 108 / 109 | same |
| eFrodoKEM-640 / 976 / 1344 (ephemeral variants) | 1/3/5 | 9616 / 15632 / 21520 | 19888 / 31296 / 43088 | 9720 / 15744 / 21632 | 16/24/32 | - | same |
| BIKE-L1 (IND-CPA only in datasheet) | 1 | 1541 | 5223 | 1573 | 32 | 8 / 8 | [bike.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/bike.md) (spec 5.1) |
| BIKE-L3 | 3 | 3083 | 10105 | 3115 | 32 | 16 / 16 | same |
| BIKE-L5 | 5 | 5122 | 16494 | 5154 | 32 | 26 / 26 | same |
| sntrup761 | 2 | 1158 | 1763 | 1039 | 32 | 6 / 6 | [ntruprime.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/kem/ntruprime.md) (supercop-20200826) |
| X25519 (comparison) | - | blank | blank | blank | blank | - | not fetched this session; see Gaps |

Note: Classic McEliece "f" variants differ only in key-generation method (same sizes per datasheet). The liboqs mceliece sk of 6492 B for 348864 is the datasheet value.

#### Signatures: standardized / near-standard (liboqs datasheets, [P])
| Scheme / set | NIST cat. | pk | sk | sig | Packets (sig) | Source (spec version) |
|---|---|---|---|---|---|---|
| ML-DSA-44 | 2 | 1312 | 2560 | 2420 | 13 | [ml_dsa.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/ml_dsa.md) (FIPS 204) |
| ML-DSA-65 | 3 | 1952 | 4032 | 3309 | 17 | same |
| ML-DSA-87 | 5 | 2592 | 4896 | 4627 | 24 | same |
| Falcon-512 (compressed, variable length; datasheet gives max) | 1 | 897 | 1281 | 752 | 4 | [falcon.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/falcon.md) (Falcon spec 20211101, pre-FIPS 206) |
| Falcon-padded-512 | 1 | 897 | 1281 | 666 | 4 | same |
| Falcon-1024 | 5 | 1793 | 2305 | 1462 | 8 | same |
| Falcon-padded-1024 | 5 | 1793 | 2305 | 1280 | 7 | same |
| SLH-DSA-SHA2-128s (SHAKE-128s same size) | 1 | 32 | 64 | 7856 | 40 | [slh_dsa.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/slh_dsa.md) (FIPS 205) |
| SLH-DSA-SHA2-128f | 1 | 32 | 64 | 17088 | 86 | same |
| SLH-DSA-SHA2-192s / 192f | 3 | 48 | 96 | 16224 / 35664 | 82 / 179 | same |
| SLH-DSA-SHA2-256s / 256f | 5 | 64 | 128 | 29792 / 49856 | 149 / 250 | same |

- FN-DSA final-spec sizes (FIPS 206) were not fetched; the Falcon rows above come from the 2021 Falcon spec as packaged in liboqs and may differ in the final FIPS 206 text.
- NIST SP 800-230 (IPD, "Additional SLH-DSA Parameter Sets for Limited Signature Use Cases"): six extra parameter sets for levels 1/3/5, signing key limited to 2^24 signatures, comment period closed 2026-06-12; names seen in a 2025 NIST slide deck are rls128cs1 / rls192cs1 / rls256cs1; exact signature sizes NOT retrieved — [S] [search result summarizing NIST news](https://www.nist.gov/news-events/news/2026/04/nist-releases-initial-public-draft-ipd-sp-800-230-additional-slh-dsa), [NIST CSRC news](https://csrc.nist.gov/news/2026/nist-releases-draft-sp-800-230).

#### Stateful hash-based (LMS/HSS, XMSS; SP 800-208)
- Sizes: BLANK (could not retrieve a sourced table). A search returned only that NIST approves a subset of RFC 8391/8554 parameter sets using SHA-256 or SHAKE256 with 192- or 256-bit outputs, and that RFC 9858 adds HSS/LMS parameter sets that "reduce the size of the signature significantly" — [S] [search hits incl. NIST CSRC SP 800-208 pages](https://csrc.nist.gov/projects/stateful-hash-based-signatures), [RFC 9858 diff page](https://ftp.nic.ad.jp/rfc/authors/rfc9858-xmldiff1.html).

#### NIST additional-signature candidates (liboqs datasheets, [P]; "L" = category)
| Scheme / set | L | pk | sk | sig | Spec version in datasheet |
|---|---|---|---|---|---|
| SQIsign-p324-3 | 1 | 83 | 270 | 200 | 3.0 ([sqisign.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/sqisign.md)) |
| SQIsign-p500-27 | 3 | 129 | 417 | 306 | same |
| SQIsign-p664-17 | 5 | 169 | 549 | 406 | same |
| MAYO-1 | 1 | 1456 | 24 | 464 | NIST Round 3 (Sept 2026) ([mayo.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/mayo.md)) |
| MAYO-2 | 1 | 2928 | 24 | 239 | same |
| MAYO-3 | 3 | 2986 | 32 | 681 | same |
| MAYO-5 | 5 | 5554 | 40 | 964 | same |
| OV-Is (UOV) | 1 | 412160 | 348704 | 96 | NIST Round 3 ([uov.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/uov.md)) |
| OV-Ip | 1 | 321300 | 278087 | 135 | same |
| OV-Is-pkc (compressed pk) | 1 | 66576 | 348704 | 96 | same |
| OV-Ip-pkc | 1 | 46591 | 278087 | 135 | same |
| OV-Is-pkc-skc (seed sk) | 1 | 66576 | 32 | 96 | same |
| OV-Ip-pkc-skc | 1 | 46591 | 32 | 135 | same |
| OV-III / OV-III-pkc-skc | 3 | 1347912 / 189232 | 1167440 / 32 | 209 | same |
| OV-V / OV-V-pkc-skc | 5 | 3232320 / 446992 | 2801024 / 32 | 275 | same |
| SNOVA_I_K / _B / _S | 1 | 376 / 656 / 1016 | 96 | 528 / 388 / 272 | 3.0 ([snova.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/snova.md)) |
| SNOVA_III_K / _B / _S | 3 | 912 / 1416 / 2032 | 96 | 688 / 532 / 456 | same |
| SNOVA_V_K / _B / _S | 5 | 1216 / 1891 / 2716 | 96 | 896 / 691 / 591 | same |
| QRUOV-1q31L3 | 1 | 23641 | 32 | 157 | NIST Round 3 ([qruov.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/qruov.md)) |
| QRUOV-1q127L3 | 1 | 24256 | 32 | 200 | same |
| QRUOV-1q127L10 | 1 | 11041 | 32 | 541 | same |
| MQOM3 cat1 gf2-shorter | 1 | 52 | 72 | 2492 | NIST Round 3 ([mqom.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/mqom.md)) |
| MQOM3 cat1 gf16-short | 1 | 64 | 96 | 2932 | same |
| SDitH3-L1-gf2-short | 1 | 70 | 147 | 3721 | NIST Round 3 ([sdith.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/sdith.md)) |
| CROSS-rsdpg-128-small | 1 | 54 | 32 | 8960 | 2.2 ([cross.md](https://github.com/open-quantum-safe/liboqs/blob/main/docs/algorithms/sig/cross.md)) |
| CROSS-rsdp-128-small | 1 | 77 | 32 | 12432 | same |
| HAWK-512 (WITHDRAWN 2026-07-29) | 1 | 1024 | 184 | 555 | [hawk-sign.info](https://hawk-sign.info/) [P] (size table fetched 2026-11-17) |
| HAWK-1024 (WITHDRAWN) | 5 | 2440 | 360 | 1221 | same |
| FAEST, LESS | - | blank | blank | blank | no datasheet fetched; see Gaps |

- The UOV trade (confirmed from datasheet): OV-Is signature 96 B vs public key 412160 B (66576 B in compressed "pkc" form, secret key 32 B in "pkc-skc" form). MAYO-2 sits in the middle: sig 239 B, pk 2928 B. SQIsign has both small (pk 83, sig 200) — but see cost in Q4.
- liboqs datasheet shows MAYO now at "NIST Round 3 (September 2026)" spec and SNOVA at 3.0, SQIsign 3.0 — [P] same datasheets. Parameter sets in these datasheets are the submitters' tweak-in-progress; the NIST candidate documents themselves were not opened.

### Inferences
- Packet counts (at 200 B) for an ephemeral ML-KEM-512 exchange: 800 B pk + 768 B ct = 1568 B = ~8 packets; ML-KEM-768: 2272 B = ~12 packets; sntrup761: 2197 B = ~11 packets; HQC-1: 6674 B = ~34 packets; FrodoKEM-640: 19368 B = ~97 packets.
- Classic McEliece's 96-208 B ciphertext is the only KEM message that fits one or two packets, but its public key (261 KB minimum) can never be sent over this radio (1306+ packets); it has to be pre-loaded off-air.
- BIKE datasheet lists IND-CPA only, so it is unsuitable for a static key; its sizes are not better than ML-KEM anyway.

### Gaps
- X25519 sizes (32 B each is common knowledge, but I did not fetch RFC 7748; left blank by instruction).
- LMS/HSS and XMSS parameter-set sizes (SP 800-208, RFC 8554/8391/9858): not retrieved.
- FN-DSA final-spec sizes (FIPS 206), SP 800-230 limited-signature sizes, FAEST and LESS sizes, ML-KEM/ML-DSA "seed form" key sizes: not retrieved.
- The NIST submission PDFs for round-3 candidates were not opened; sizes are from liboqs datasheets only.

---

## Q2. Standardization status as of November 2026

### Takeaway
FIPS 203/204/205 are final (Aug 2024); FN-DSA (FIPS 206) was still reported as draft; HQC is selected but the BSI note implies its standard is unpublished as of Sept 2026; Classic McEliece is ISO-standardized (June 2026) but BSI now advises against new deployments after a wave of 2026 cryptanalysis; HAWK withdrew from the NIST on-ramp on 2026-07-29 after a new attack; the on-ramp is in Round 3 (announced 2026-05-14) with nine candidates.

### Cited Findings
- FIPS 203, 204, 205 released August 2024 — [P] [NIST CSRC PQC project page](https://csrc.nist.gov/projects/post-quantum-cryptography) (page updated 2026-10-27; fetched).
- FIPS 206 (FN-DSA): submitted for approval 2025-08-28; a May 2026 IETF draft still refers to "forthcoming" FIPS 206; vendors expect final late 2026/early 2027; I found no confirmation of an Initial Public Draft — [S] [search result summarizing DigiCert blog and IETF draft](https://www.ietf.org/archive/id/draft-ietf-lamps-fn-dsa-certificates-00.html), [NIST Perlner slides Oct 2025](https://csrc.nist.gov/csrc/media/presentations/2025/fips-206-fn-dsa-%28falcon%29/images-media/fips_206-perlner_2.1.pdf). Treat as "draft/unconfirmed".
- HQC: selected March 2025 as fifth algorithm; NIST said draft about a year later and final in 2027 — [S] [thequantuminsider 2025-03-11](https://thequantuminsider.com/2025/03/11/nist-selects-hqc-as-fifth-algorithm-for-post-quantum-encryption/). The BSI note (Sept 2026) says HQC is recommended "once the corresponding standard has been published", implying no final standard then — [P] [BSI note](https://www.bsi.bund.de/SharedDocs/Downloads/EN/BSI/Crypto/Notes_Classic_McEliece.pdf?__blob=publicationFile&v=2) (read by local PDF text extraction). Whether a draft "FIPS 207" is out for comment: NOT confirmed.
- Classic McEliece at ISO: BSI note states it "was standardized by ISO/IEC in June 2026" — [P] same BSI note; secondary: ISO/IEC 18033-2 Amd 2:2026 alongside ML-KEM and FrodoKEM — [S] [thequantuminsider 2026-07-15](https://thequantuminsider.com/2026/07/15/classic-mceliece-iso-standard-post-quantum-cryptography/).
- BSI (dated September 2026): Classic McEliece "should currently no longer be used in new developments"; for key agreement use FrodoKEM, ML-KEM or HQC (once standardized); TR-02102-1 recommendation for Classic McEliece is limited to hybrid use; revision expected in TR-02102 early 2027; no practical attack currently possible on TR-02102-recommended parameter sets; ML-KEM, FrodoKEM and HQC "not affected" — [P] BSI note, link above.
- Cryptanalysis cited by BSI (complexity claims, not peer-reviewed, for TR-02102-recommended sets): [Ran24] distinguisher >= 2^683; [HW26] >= 2^550; [BLRT26] >= 2^742; [GIJS26] distinguisher 2^120-2^124 and heuristic key recovery 2^140-2^148; [Wei26] key recovery 2^99-2^102; [Saa26b] used the [GIJS26] approach to break a specific TII key-recovery challenge; BSI says cost models (e.g. memory access) need scrutiny — [P] BSI note. Which exact parameter sets TR-02102 recommends was not stated in the extracted text; whether mceliece348864 is covered: NOT verified.
- Classic McEliece team posted a June 2026 note rejecting an earlier claimed 2^610 key recovery for mceliece348864 — [S] [classic.mceliece.org note title/URL seen in search](https://classic.mceliece.org/mceliece-610-20260623.pdf) (not opened). An arXiv assessment (2610.31196) separates proved distinguishers from conditional cost estimates — [S] [arXiv listing](https://arxiv.org/abs/2610.31196). Hemmert key-recovery paper: [S] [ePrint 2026/1339](https://eprint.iacr.org/2026/1339.pdf).
- ANSSI position on Classic McEliece: no primary document found (only a forum claim) — see Gaps.
- NIST additional signatures: Round 3 announced 2026-05-14; round 2 ran to May 2026; NIST IR 8610 is the round-2 status report; page updated 2026-10-13 — [P] [NIST CSRC dig-sig page](https://csrc.nist.gov/projects/pqc-dig-sig) (fetched). Round-3 list: HAWK, MAYO, MQOM, QR-UOV, SDitH, SNOVA, SQIsign, UOV, FAEST (nine; round ~2 years; 7th PQC conference planned late spring/early summer 2027) — [S] [pqc-forum announcement](https://groups.google.com/a/list.nist.gov/g/pqc-forum/c/LXoTAe5AN78/m/FKlHk7uoCgAJ) via search summary. CROSS and LESS are absent from that list (and liboqs lists CROSS 2.2 only), i.e. apparently not advanced; I did not open NIST IR 8610 to confirm.
- HAWK: withdrawn 2026-07-29 because a new attack "approximately halves the block size required in lattice reduction to recover an (equivalent) private key"; doubling parameters makes it uncompetitive; site says it "is insecure and should not be used" — [P] [hawk-sign.info](https://hawk-sign.info/) (fetched). Press reports say an Anthropic AI model helped find the attack (disclosed 2026-07-28) and that figures differ between outlets (2^150 to 2^108 for HAWK-512 in one) — [S] [Leiden University news 2026-08](https://www.universiteitleiden.nl/en/news/2026/08/ai-helps-uncover-weakness-in-cryptographic-method-of-leiden-researchers), [yellow.com](https://yellow.com/news/claude-cracked-post-quantum-hawk). Primary team statement on the NIST forum not opened.
- SP 800-232 (Ascon): final published 2025-08-13 — [P] [NIST CSRC](https://csrc.nist.gov/pubs/sp/800/232/final).

### Inferences
- With HAWK withdrawn, the only on-ramp candidates with sig <= 300 B are SQIsign, MAYO-2, SNOVA-I-S, QR-UOV and UOV; all are Round 3 research-grade and not standards. Multivariate schemes have a record of attacks; NIST was reported as expecting a longer timeline for them (secondary).
- For a messenger designed today, McEliece's ISO status does not offset BSI's "no new developments" advice; if used at all, use as one half of a hybrid.

### Gaps
- Whether FIPS 206 IPD or HQC draft (FIPS 207) have been published by Nov 2026: not confirmed.
- ANSSI statements on McEliece/HQC/ML-KEM: not found.
- NIST status for CROSS and LESS (dropped?), FAEST sizes: not confirmed.
- Whether any 2025-26 attack weakened SNOVA, MAYO, UOV, SQIsign: not searched specifically (HAWK and Classic McEliece only).

---

## Q3. Huge-key trade: Classic McEliece and UOV on microcontrollers

### Takeaway
Confirmed numbers: mceliece348864 ct 96 B vs pk 261120 B; mceliece460896 ct 156 B vs pk 524160 B; OV-Is sig 96 B vs pk 412160 B (66576 B compressed). Published Cortex-M4 work stores the McEliece pk in flash or streams it, and encapsulation is cheap (hundreds of thousands of cycles) while keygen and decapsulation are the costly steps.

### Cited Findings
- Chen and Chou, "Classic McEliece on the ARM Cortex-M4" (TCHES 2021): constant-time implementation; target stm32f4-Discovery lacks SRAM for even the smallest public key so the key is stored in flash; for level-1 parameter sets encapsulation 582,199 cycles and decapsulation 2,706,681 cycles, including the time to read/write the public key from/to flash; they note streaming is also possible when flash is insufficient; the authors' slides say all optimizations work when streaming — [S] snippet via search of [TCHES article page](https://tches.iacr.org/index.php/TCHES/article/view/8970), [ePrint 2021/138](https://eprint.iacr.org/2021/138), [slides](https://classic-mceliece-org.viacache.net/talks/20210609-m4mceliece.pdf) (none opened in full). Which level-1 set (348864?) and keygen cycles were not retrieved.
- Roth, Karatsiolis, Kramer (CARDIS 2020) implement Classic McEliece on a Cortex-M4 under memory constraints; they fetch the public key ad hoc and stream it instead of storing it, and say this reduces DoS risk — [S] same search; [core.ac.uk record](https://core.ac.uk/works/154733268).
- Classic McEliece project implementation page lists an unofficial `mceliece-arm-m4` implementation covering keygen, encaps, decaps (not endorsed) — [S] [classic.mceliece.org/impl.html](https://classic.mceliece.org/impl.html).
- liboqs datasheet flags the McEliece "clean" reference as NOT claimed branching-free on secrets ("No branching-on-secrets claimed: False") — [P] classic_mceliece.md above. A side-channel key-recovery on McEliece Berlekamp-Massey decoding exists on ResearchGate (title only) — [S] [ResearchGate](https://www.researchgate.net/publication/414380374_Key-Recovery_Side-Channel_Attack_on_the_Berlekamp-Massey_Decoding_Algorithm_in_the_Classic_McEliece_KEM).
- BSI: McEliece "has particularly small ciphertexts but very large public keys" and is "usually used for long-lived static keys in which many ciphertexts have to be exchanged" — [P] BSI note.

### Inferences
- 261,120 B of pk fits in ESP32 external/partition flash (a 4 MB flash is typical per Espressif's esp-pqc page, which says its TLS examples need 4 MB) but not in on-chip SRAM; streaming from flash during encapsulation is the sensible design, matching the Cortex-M4 papers. A contact's pk must be loaded off-air (QR/SD/USB); 100 contacts at 261 KB = ~26 MB, which exceeds typical ESP32 flash, so McEliece only works for a very small contact set or with an SD card.
- UOV (pk 66.5-412 KB, 32 B sk in pkc-skc form) has the same distribution problem, plus verification must read the whole pk.

### Gaps
- Exact keygen cycles / RAM / time on Cortex-M4, ESP32 or phone for McEliece: not retrieved. No ESP32-specific McEliece work found.
- UOV on microcontrollers: not searched.

---

## Q4. Microcontroller performance

### Takeaway
Little sourced data was retrievable: the strongest items are HAWK-512 Cortex-M4 cycles (now moot, withdrawn), Espressif's ML-DSA-65 verify on ESP32-C5, McEliece encaps/decaps on Cortex-M4, and SQIsign level-1 verify of 54 Mcycles on a Cortex-M4 arithmetic generator (round 2 spec). No pqm4 ML-KEM/ML-DSA/FN-DSA tables could be retrieved.

### Cited Findings
- HAWK on Cortex-M4 (project site, [P] self-reported, before withdrawal): HAWK-512 keygen 52,316,870 cycles, sign 2,801,495, verify 1,418,539; RAM keygen 14,336 B, sign 4,096 B, verify 6,144 B (platform not labelled); HAWK-1024 sign 6,179,673, verify 3,006,983 — [hawk-sign.info](https://hawk-sign.info/). HAWK uses no floating point, which was its advantage over Falcon on FPU-less devices — [S] search snippet of spec/2026 paper.
- Espressif esp-pqc (October 2026 blog, [V]): ESP32-C5 at 80 MHz; ML-DSA-65 verify ~22 ms in a FreeRTOS example, ~44 ms (3,533,980 cycles) in the bootloader; RSA-PSS-3072 verify ~13 ms; TLS handshake ~300 ms with X25519MLKEM768 (key share 1,216 B); no ML-KEM or ML-DSA sign figures published; no statement on constant-time/side-channel; supports all Espressif SoCs, ESP-IDF >= 6.0; "designed for evaluation and benchmarking"; future SoCs expected to add PQC hardware acceleration — [Espressif blog](https://developer.espressif.com/blog/2026/10/esp32-post-quantum-cryptography/) (fetched). ESP32-C5 is a RISC-V part, not Xtensa ESP32/S3.
- ML-KEM-512 DTLS 1.3 handshake 313 ms on average on ESP32 using wolfSSL — [S] [arXiv 2603.10274 via search](https://arxiv.org/abs/2603.10274).
- SQIsign on Cortex-M4: TCHES 2025 paper (Aardal et al.) gives first SQIsign M4 benchmarks integrated into pqm4 (figures not seen); a separate 2025 Cortex-M4 arithmetic-generator paper reports level-1 verification improving from 123 to 54 Mcycles (SQIsign round-2 submission); the SQIsign v3.0 spec has a Cortex-M4 section — [S] [TCHES page](https://bmt.ub.rub.de/index.php/TCHES/article/view/11938), [ePrint 2025/1322](https://eprint.iacr.org/2025/1322), [sqisign-20260901 spec](https://sqisign.org/spec/sqisign-20260901.pdf) (none opened). SQIsign signing cost on embedded: not found. liboqs flags SQIsign refs as not claimed branching-free on secrets — [P] sqisign.md.
- pqm4: measures cycles (-O3 builds), stack and code size (-Os builds); an Arm learning-path sample shows ML-KEM-768 keypair stack 2048 B (illustrative only); an arXiv RP2040 (Cortex-M0+) study covers ML-KEM and ML-DSA latency and memory — [S] [Arm learning path](https://learn.arm.com/learning-paths/embedded-and-microcontrollers/pqc_pqm4/running-tests-and-benchmarks/), [arXiv 2603.19340](https://arxiv.org/pdf/2603.19340). Also a wolfSSL STM32 benchmark post exists — [V] [wolfSSL](https://www.wolfssl.com/updated-post-quantum-benchmarks-for-ml-kem-and-ml-dsa-on-stm32/) (not opened).
- McEliece Cortex-M4 encaps 582,199 / decaps 2,706,681 cycles (level 1): see Q3, [S].

### Inferences
- At 240 MHz, 54 Mcycles of SQIsign verify would be about 0.23 s if cycles transferred 1:1 from Cortex-M4 to Xtensa LX6/LX7 (unverified assumption); acceptable for a radio with seconds-long airtime per packet, but the round-2 figure may be outdated for spec 3.0.
- Cycle counts for the ESP32 (Xtensa) and nRF52840 (Cortex-M4F @ 64 MHz) will differ from pqm4's STM32/L4 boards; no nRF52840 PQC numbers were found.

### Gaps
- pqm4 cycle/stack tables for ML-KEM, ML-DSA, SLH-DSA, FN-DSA, Falcon-512 without FPU: not retrieved. nRF52840, ESP32 (Xtensa) and ESP32-S3 PQC numbers: not found. SQIsign sign time on MCU, MAYO/SNOVA/UOV MCU numbers: not searched.

---

## Q5. Implementations, licences, hardening

### Takeaway
Espressif's esp-pqc is new, Apache-2.0 and explicitly evaluation-grade; mlkem-native/mldsa-native and liboqs are actively maintained; PQClean is archived; Rust options exist but audit status was not verified.

### Cited Findings (GitHub API, run 2026-11-17: stars, last push, SPDX as reported, archived)
- espressif/esp-pqc: 5 stars, created 2026-08-20, pushed 2026-10-05, Apache-2.0, not archived; ships an Espressif fork of liboqs (ML-KEM-768, ML-DSA-65) and an mbedTLS override — [GitHub](https://github.com/espressif/esp-pqc), [Espressif blog](https://developer.espressif.com/blog/2026/10/esp32-post-quantum-cryptography/).
- open-quantum-safe/liboqs: 3130 stars, pushed 2026-11-17, SPDX NOASSERTION (mixed; per-algorithm licences in datasheets, e.g. ML-KEM/ML-DSA MIT or Apache-2.0 or ISC, SLH-DSA MIT or ISC or Apache-2.0, HQC public domain, UOV CC0 OR Apache-2.0), not archived — [GitHub](https://github.com/open-quantum-safe/liboqs).
- pq-code-package/mlkem-native: 260 stars, pushed 2026-11-15, NOASSERTION (liboqs datasheet gives MIT or Apache-2.0 or ISC); pq-code-package/mldsa-native: 122 stars, pushed 2026-11-17, NOASSERTION — [mlkem-native](https://github.com/pq-code-package/mlkem-native), [mldsa-native](https://github.com/pq-code-package/mldsa-native). liboqs datasheet marks ML-KEM and ML-DSA "ref" implementations as claimed and validator-checked branch-free on secrets (True/True); aarch64 not checked.
- PQClean/PQClean: 958 stars, ARCHIVED, last push 2026-08-04, no SPDX reported — [GitHub](https://github.com/PQClean/PQClean).
- mupq/pqm4: 464 stars, pushed 2026-11-09, no licence reported by API (per-algorithm licences), not archived — [GitHub](https://github.com/mupq/pqm4).
- wolfSSL/wolfssl: 2991 stars, pushed 2026-11-17, GPL-3.0 per API (commercial licence exists, not verified here) — [GitHub](https://github.com/wolfSSL/wolfssl). Mbed-TLS/mbedtls: 7066 stars, pushed 2026-11-17, NOASSERTION; PSA/mbedTLS PQC status not verified.
- RustCrypto/KEMs 126 stars and RustCrypto/signatures 673 stars (both pushed 2026-11-16/17, no SPDX at repo level; per-crate licences not checked) — [KEMs](https://github.com/RustCrypto/KEMs), [signatures](https://github.com/RustCrypto/signatures). libcrux (verified ML-KEM, hax/HACL* based; GitHub shows celabshq/libcrux 272 stars, Apache-2.0, pushed 2026-11-17; cryspen/libcrux returned 404 so the repo moved) — [GitHub](https://github.com/celabshq/libcrux), [S] [Cryspen post](https://cryspen.com/post/ml-kem-implementation/). classic-mceliece-rust: `prosecco/classic-mceliece-rust` returned 404 — not located.
- liboqs constant-time flags (claimed / checked): ML-KEM ref True/True; ML-DSA ref True/True; sntrup761 True/True; BIKE True/True; FrodoKEM True/True; HQC ref True/False; Classic McEliece clean False/False; SLH-DSA (slhdsa-c) False/False; SQIsign False/False; MAYO, UOV, SNOVA opt/ref True/True; CROSS True/True — [P] liboqs datasheets.
- The Symbolic Software "Crucible" test study reports mlkem-native passes its conformance battery — [S] [symbolic.software](https://www.symbolic.software/blog/2026-03-23-crucible/). Audits/formal verification of RustCrypto ml-kem/ml-dsa/slh-dsa: not found.

### Gaps
- Whether liboqs/mlkem-native build and run on Xtensa ESP32/ESP32-S3 outside Espressif's fork; RustCrypto crate no_std/audit status; classic-mceliece-rust location; mbedTLS PSA PQC status; mlkem-native/mldsa-native formal-verification claims (CBMC, HOL-Light): not verified.

---

## Q6. Symmetric layer, KDF, Grover margin

### Takeaway
Little could be sourced. SP 800-232 (Ascon-AEAD128, Ascon-Hash256, XOF128, CXOF128) was published 2025-08-13; AES-GCM short tags are officially constrained and academically criticized.

### Cited Findings
- SP 800-232 final 2025-08-13, covers Ascon-AEAD128, Ascon-Hash256, Ascon-XOF128, Ascon-CXOF128 — [P] [NIST CSRC](https://csrc.nist.gov/pubs/sp/800/232/final). Key/nonce/tag sizes (secondary implementations say 128/128/128 bits) and any truncated-tag option were NOT confirmed in the standard — [S] [Botan doc](https://botan.randombit.net/doxygen/ascon__aead128_8cpp_source.html); an IETF COSE draft refers to an Ascon-AEAD128/32 (32-bit tag) variant attributed to the NIST document — [S] [draft-ochkas-cose-ascon](https://datatracker.ietf.org/doc/draft-ochkas-cose-ascon/03/); a draft-stage comment said truncated-tag constraints were unsafe — [S] [lwc-forum](https://groups.google.com/a/list.nist.gov/g/lwc-forum/c/_3bTiKENuaA).
- AES-GCM short tags: SP 800-38D Appendix C allows 32 and 64-bit tags with limits on message length and key lifetime; criticized by CFRG slides (Mattsson, GCM-SST) and an ePrint (2015/477) arguing forgery feedback undermines NIST assumptions; an ePrint (2024/1928) reports a universal forgery costing about 2^33.6 for 32-bit tags — [S] [CFRG slides](https://datatracker.ietf.org/meeting/119/materials/slides-119-cfrg-galois-counter-mode-with-secure-short-tags-gcm-sst), [ePrint 2015/477](https://eprint.iacr.org/2015/477), [ePrint 2024/1928](https://eprint.iacr.org/2024/1928.pdf). Specific Appendix C numbers not verified against NIST's PDF.

### Inferences
- A 32-bit tag on a lossy radio gives an attacker repeated forgery attempts at ~2^-32 each; the 2024 attack claim suggests 32-bit GCM tags are poor; if airtime forces short tags, a design reviewed for it (GCM-SST or an AEAD with a specified short-tag mode) is needed. Design judgement, not a sourced rule.

### Gaps (all blank, not verified)
- ESP32 hardware acceleration of AES-GCM/CCM/SHA (Espressif docs); ChaCha20-Poly1305/XChaCha spec facts; AES-GCM-SIV; nonce strategies across power loss (RFC/NIST guidance); published minimum tag-length reasoning beyond the above; KDF/hash choices (SHAKE, SHA-3, BLAKE3, HKDF) and Grover-margin guidance (NIST/BSI/ANSSI: whether 128-bit keys suffice).

---

## Recommendations (design inference from the sourced numbers above; ranked)

(a) Ranked shortlist by bytes on air
1. Static long-term key exchange (key pre-shared off-air): (1) ML-KEM-512, pk 800 + ct 768 (~8 packets one-time, ~4 per message); (2) ML-KEM-768 (ct 1088, ~6 packets) if category 3 needed; (3) Classic McEliece mceliece348864 ONLY as a hybrid second half: ct 96 B (1 packet) but pk 261120 B must be loaded off-air and BSI (Sept 2026) says not for new developments; sntrup761 (1158/1039) is an equal-size alternative with no 2026 weakness found in my sources (no search done).
2. Ephemeral key exchange for forward secrecy: (1) ML-KEM-512 (1568 B total, ~8 packets); (2) sntrup761 (2197 B); HQC-1 (6674 B) and FrodoKEM-640 (19368 B) are impractical.
3. Signatures for on-air use (per-message): (1) SQIsign-p324-3 sig 200 / pk 83 (one packet; costly verification, spec 3.0, still Round 3, signing cost unknown); (2) MAYO-2 sig 239 / pk 2928 (pk pre-shared); (3) SNOVA_I_S sig 272 / pk 1016; (4) Falcon-512 padded sig 666 / pk 897 (standard track, but needs FPU or software floating point and final FIPS 206 not confirmed); (5) ML-DSA-44 sig 2420 (13 packets). HAWK excluded (withdrawn). Prefer authenticating via a KEM/AEAD session and signing rarely over per-message signatures.
4. Signatures for off-air key certification: (1) SLH-DSA-128s pk 32 / sig 7856 (FIPS 205 final, conservative, only the verifier cost matters; SP 800-230 limited sets unknown size); (2) ML-DSA-44 (1312/2420); (3) Falcon-512 padded (897/666).
5. Symmetric encryption: not sourced; design default would be an AEAD with a full 128-bit tag; Ascon-AEAD128 (SP 800-232) is the standardized lightweight option; 32/64-bit tags are a risk per the criticism above.

(b) What I could not verify (consolidated)
- X25519 sizes; LMS/HSS/XMSS sizes; FN-DSA FIPS 206 final sizes and draft status; HQC draft FIPS 207 status; SP 800-230 sizes; FAEST and LESS sizes and fate; NIST IR 8610 text; ANSSI position.
- pqm4 tables; any ESP32/ESP32-S3/nRF52840 PQC timings (only ESP32-C5 ML-DSA-65 verify); McEliece keygen cost; SQIsign embedded sign cost and M4 verify for spec 3.0; Falcon/FN-DSA on FPU-less MCUs.
- Whether BSI's Sept 2026 McEliece set list includes mceliece348864, and whether the cited attacks are correct (not peer-reviewed).
- Rust crate audit status; mbedTLS PSA PQC; ESP32 AES hardware; ChaCha/Ascon/AES-GCM tag guidance and nonce strategy; KDF and Grover margin.

## Source access log (all accessed 2026-11-17)
- Fetched OK: liboqs datasheets (kem: ml_kem, classic_mceliece, hqc, frodokem, bike, ntruprime; sig: ml_dsa, falcon, slh_dsa, mayo, uov, snova, cross, sqisign, mqom, qruov, sdith) via curl; GitHub API repo facts; NIST CSRC dig-sig page; NIST CSRC PQC project page; hawk-sign.info; Espressif blog; NIST SP 800-232 page (no detail); BSI note PDF (saved binary, text extracted locally).
- Failed: liboqs `sig/sphincs.md` (404, file is `slh_dsa.md`); NIST SP 800-232 page gave no tag detail; `cryspen/libcrux` and `prosecco/classic-mceliece-rust` repos 404.
- Snippet-only ([S]): all web-search results cited as [S].

# Vector sources

Every file here is untrusted data from a primary source and is protected: a
worker may add vectors and may not edit or delete these files. `tests/kat.rs`
asserts that each file's SHA-256 equals the "File SHA-256" column below, so a
change to a file fails the tests until a human re-records the hash.

All downloads were made on 2026-11-17. Raw downloads were saved to a scratch
folder outside the repository; only the files below are committed. The
"Upstream SHA-256" column is the hash of the file as downloaded.

| File | Primary source | Retrieved | File SHA-256 | Upstream SHA-256 | How produced |
|---|---|---|---|---|---|
| `aes_256_gcm_siv_rfc8452.json` | RFC 8452 Appendix C.2 and C.3 (AEAD_AES_256_GCM_SIV), https://www.rfc-editor.org/rfc/rfc8452.txt | 2026-11-17 | `c8beca719fcb903382450f166f89b43a9654198a1f454676b3e06843d848142b` | `ca48ec466b401ce5d68d6d1628127a1800adcc16f2573646aaa3d7df284d3c17` (rfc8452.txt) | Extracted by `extract/extract_rfc8452.py`. 26 cases (C.2: 24, C.3: 2). |
| `x25519_rfc7748.json` | RFC 7748 section 5.2 (X25519 vectors and 1 and 1,000 iterations) and section 6.1 (Alice and Bob), https://www.rfc-editor.org/rfc/rfc7748.txt | 2026-11-17 | `5fce9de6c409da7fdcc94053b5d52a2a836b1bb0f625ee2e861da30a48f1360b` | `279ca0ecc5e92e2962e27b846986aeb74729d9dd34bd4a04a362f80dcb596ad3` (rfc7748.txt) | Extracted by `extract/extract_rfc7748.py`. The 1,000,000-iteration vector is not extracted (too slow for a unit test). |
| `x25519_wycheproof.json` | Project Wycheproof `testvectors_v1/x25519_test.json`, https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/x25519_test.json | 2026-11-17 | `35c3f5231cf25cc640b524d403461deee9e49441d5d915a3a25b2c8ff5adbe7d` | same | Downloaded as-is (254 KB, under the 300 KB limit). |
| `hkdf_sha256_rfc5869.json` | RFC 5869 Appendix A.1 to A.3 (HKDF with SHA-256), https://www.rfc-editor.org/rfc/rfc5869.txt | 2026-11-17 | `8d36a641003662f580707ebcc17067d0cd34e4c17787388f40d4ad4b31ff6ce8` | `7a40eb3835b35fc947eb12a2ed614db079d43b26e50dbc537c31fba16397089c` (rfc5869.txt) | Extracted by `extract/extract_rfc5869.py`. 3 cases (the SHA-1 cases A.4 to A.7 are skipped); each has ikm, salt, info, length, prk and okm. |
| `hkdf_sha256_wycheproof.json` | Project Wycheproof `testvectors_v1/hkdf_sha256_test.json`, https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/hkdf_sha256_test.json | 2026-11-17 | `bb2b462a38b251cb52a2aede706d6d4b62b26864f4e80c95497507ddb07c5f1e` | same | Downloaded as-is (92 KB). 83 valid and 3 invalid cases (output size 255 * 32 + 1). |
| `hmac_sha256_rfc4231.json` | RFC 4231 section 4, test cases 1 to 7, HMAC-SHA-256 lines only, https://www.rfc-editor.org/rfc/rfc4231.txt | 2026-11-17 | `04439c2ec6e7998dab026ae5b8c92d47bf6902168e12e7e63d47f0470df68874` | `72178527ce93500e730bc8eb182b857e583096d652b64ece0879c52ba1df973b` (rfc4231.txt) | Extracted by `extract/extract_rfc4231.py`. 7 cases; case 5 is the RFC's 128-bit truncation and is flagged `truncated`. |
| `hmac_sha256_wycheproof.json` | Project Wycheproof `testvectors_v1/hmac_sha256_test.json`, https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/hmac_sha256_test.json | 2026-11-17 | `2d201cfa61d1bf95e6f5d07d96634b4a348b31e8eaa277ad7c8d09677b7a743f` | same | Downloaded as-is (69 KB). 174 cases: 66 valid and 108 invalid, with 256-bit and 128-bit (truncated) tags. |
| `mlkem_keygen_acvp.json` | NIST ACVP-Server `gen-val/json-files/ML-KEM-keyGen-FIPS203/{prompt,expectedResults}.json`, https://github.com/usnistgov/ACVP-Server/tree/master/gen-val/json-files/ML-KEM-keyGen-FIPS203 | 2026-11-17 | `f09cfb86f16df7a534bce0da2b945a4f8a734d477f9cf49608698ea814506437` | prompt `3f9ce34f6c836c77958bad2729e837c3b213f44ac36c3065976e7acca6389523`, expectedResults `a253d0ad91c95ebea5b409673defef0aa49d65d4ed72286399e2e798ddf073a4` | Deterministic subset by `extract/subset_acvp.py` (upstream 544 KB): ML-KEM-768 and ML-KEM-1024 only, first 10 cases of each. Each case merges prompt inputs (`d`, `z`) with expected results (`ek`, `dk`) by `tcId`. |
| `mlkem_encapdecap_acvp.json` | NIST ACVP-Server `gen-val/json-files/ML-KEM-encapDecap-FIPS203/{prompt,expectedResults}.json`, https://github.com/usnistgov/ACVP-Server/tree/master/gen-val/json-files/ML-KEM-encapDecap-FIPS203 | 2026-11-17 | `76b93be2bb51f21ee9a2a98f6bb27810b63fc111137a771f3dd5fd434d988e2c` | prompt `998e22dfb12efb14ce9fdff911ca634b13612819a1806f25da69adba7e16db91`, expectedResults `9089ec6ff2424da9f2782b89b2f831a329a3e28d6e5e24b802b78ff36ac61cdf` | Deterministic subset by `extract/subset_acvp.py` (upstream 625 KB + 191 KB): ML-KEM-768 and ML-KEM-1024 only; first 5 encapsulation cases of each, and all decapsulation and encapsulationKeyCheck cases (the invalid-key and implicit-rejection edge cases). decapsulationKeyCheck groups are dropped (the wrapper does not expose that check). |
| `xwing_draft11.json` | draft-connolly-cfrg-xwing-kem-11, Appendix C, https://www.ietf.org/archive/id/draft-connolly-cfrg-xwing-kem-11.txt (datatracker shows rev 11 as the current revision, expires 2027-03-27) | 2026-11-17 | `0daf66b03ff156a63f5db51c858a2edbffcf765293f5d75633cf1da247845d6d` | `1353f61f0d706199d86b6802eab83cabbb5195b2d99fb35bca20f5e4f83db786` (draft text) | Extracted by `extract/extract_xwing.py`. 3 vectors (seed, sk, pk, eseed, ct, ss). |
| `frodokem1344_shake_kat.json` | FrodoKEM team reference KATs, microsoft/PQCrypto-LWEKE `FrodoKEM/KAT/PQCkemKAT_43088_shake.rsp` (FrodoKEM-1344-SHAKE), https://github.com/microsoft/PQCrypto-LWEKE/tree/master/FrodoKEM/KAT | 2026-11-17 | `e2aa389d5fc26100cf506293993669b4247564fd6552189199ec953e5b309b0f` | `05cdb3dad681f448da3b86eaa8404e6555593199b4311b6738fcfabf79f288dd` | Deterministic subset by `extract/subset_frodo.py` (upstream 17 MB): record `count = 0`; fields pk, sk, ct, ss. Used only by the `pairing-frodo` feature test. |
| `ed25519_rfc8032.json` | RFC 8032 section 7.1 (Ed25519 test vectors: TEST 1, 2, 3, 1024, SHA(abc)), https://www.rfc-editor.org/rfc/rfc8032.txt | 2026-11-18 | `698cf0bb51978590b6d2f0cdfd828cfb65fdcfb7ad4a87b114298ed7b491d9e4` | `ed63657ff389301282b169b0abde9b5dd2c7e4d524fdfa5da6ff3094fc93c4c3` (rfc8032.txt) | Extracted by `extract/extract_rfc8032.py`. 5 cases (sk, pk, msg, sig). |
| `ed25519_wycheproof.json` | Project Wycheproof `testvectors_v1/ed25519_test.json`, https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/ed25519_test.json | 2026-11-18 | `ea80ffebac085e21cb9d3e903e7fa2b448d96702da5b31f061d0b83b430b74b3` | same | Downloaded as-is (173 KB). 210 cases: valid, invalid, and "acceptable" (small-order and mixed-order public keys). |
| `mldsa65_sigver_acvp.json` | NIST ACVP-Server `gen-val/json-files/ML-DSA-sigVer-FIPS204/{prompt,expectedResults}.json`, https://github.com/usnistgov/ACVP-Server/tree/master/gen-val/json-files/ML-DSA-sigVer-FIPS204 | 2026-11-18 | `05c226d6ebf1d6e806b9f8696cd872359e2cc0a2bcf97e7b5e55435357a5f174` | prompt `e2cba4589389756fa0bea1a7e6837138bf0a81f9d14234c9ee8f6d33caa1654e`, expectedResults `e1d84ef1b2f35196278ab0b0ed6a46ec62cc03d2dfa92c564199e1999bfb8ea6` | Deterministic subset by `extract/subset_mldsa.py` (upstream 3.1 MB): ML-DSA-65, external interface, pure, all 15 cases (each has its own context; only tcId 39 has an empty context and it expects failure). Prompt and expected results merged by (tgId, tcId). |
| `mldsa65_wycheproof.json` | Project Wycheproof `testvectors_v1/mldsa_65_verify_test.json`, https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/mldsa_65_verify_test.json | 2026-11-18 | `b4257851a190562cf857037eccd3561a03363da23422bce660ddb0aafb9b58d8` | `1ca235f61928421a173a171780beb00264ae9155dc33c52a11e1766cc7979034` | Deterministic subset by `extract/subset_mldsa.py` (upstream 1.66 MB, 210 cases): the first case of every class (result, flags, empty or non-empty context), in file order: 17 cases (7 valid and 8 invalid with the empty context, 2 with a non-empty context). Second source beside ACVP, which has no valid empty-context ML-DSA-65 case. |
| `sha_acvp_aft.json` | NIST ACVP-Server `gen-val/json-files/SHA2-256-1.0` and `SHA3-256-2.0` `{prompt,expectedResults}.json`, https://github.com/usnistgov/ACVP-Server/tree/master/gen-val/json-files | 2026-11-18 | `5360eb39e2e98440fb083b1ad34195667b1e8164f8a41f4e2c04ae8df74cf187` | SHA2-256 prompt `9c4ec74e526cced84cd6dfdf130f2908e2d340b45ea5d9ea0a4019987ee49dac`, expectedResults `776688ef7b6e4dd18ce203ee7d9ee45c6c597248f6c00ec70bdbd59176109e05`; SHA3-256 prompt `1dd47c747b93dfdef583d62074a2097f207753d94969766a84ce3e917a1e1446`, expectedResults `f3d600d1cd031bb339f8d32ff94e19a6ab5f4e82d3f6115e564ebbf521d22e70` | Deterministic subset by `extract/subset_sha.py`: the first 40 byte-aligned AFT cases of each algorithm. |

## Sizes quoted from primary documents (not vector files)

| Document | SHA-256 | Quoted in |
|---|---|---|
| FIPS 203, https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.203.pdf, Table 3 (text read with macOS PDFKit) | `fe1f12f32a7e44ec9fdebbf400cda843a40b506dee676725234dc6f7923b6cac` | `tests/kat.rs`, size tests |
| FrodoKEM standard proposal (2023-03-14), https://frodokem.org/files/FrodoKEM-standard_proposal-20230314.pdf, Table A.5 (text read with macOS PDFKit) | `4688192bf5f5ac29e622ef359860890d2e97c224216baea2216dc42ef8d1547f` | `tests/frodo_kat.rs`, size test |
| draft-connolly-cfrg-xwing-kem-11, section 5.1 | `1353f61f0d706199d86b6802eab83cabbb5195b2d99fb35bca20f5e4f83db786` | `tests/kat.rs`, size tests |
| FIPS 204, https://nvlpubs.nist.gov/nistpubs/FIPS/NIST.FIPS.204.pdf, Table 2 (text read with macOS PDFKit; ML-DSA-65 row: 4032, 1952, 3309) | `57239b9f84c03227eda3ca0991204dc7764c79af9ce2e6824eda774918d46b6b` | `tests/phase1_kat.rs`, `sig_constants_match_primary_sources` |
| Braid specification, https://signal.org/docs/specifications/mlkembraid/, constants table (ML-KEM 768 column: HEADER_SIZE 64, EK_SIZE 1152, CT1_SIZE 960, CT2_SIZE 128; HTML as downloaded 2026-11-18) | `5c2834a7091c8c4f48d065dd93157eb50a67d3c89a9a78005a7b66a8c6f37d1a` | `tests/phase1_kat.rs`, `sizes_match_spec_table` |

## Reproducing

Download the upstream files into a scratch folder and run, with `python3.11 -I`:

```
extract/extract_rfc8452.py rfc8452.txt aes_256_gcm_siv_rfc8452.json
extract/extract_rfc7748.py rfc7748.txt x25519_rfc7748.json
extract/extract_xwing.py draft-connolly-cfrg-xwing-kem-11.txt xwing_draft11.json
extract/extract_rfc5869.py rfc5869.txt hkdf_sha256_rfc5869.json
extract/extract_rfc4231.py rfc4231.txt hmac_sha256_rfc4231.json
extract/subset_frodo.py PQCkemKAT_43088_shake.rsp frodokem1344_shake_kat.json
extract/subset_acvp.py keyGen/prompt.json keyGen/expectedResults.json encapDecap/prompt.json encapDecap/expectedResults.json mlkem_keygen_acvp.json mlkem_encapdecap_acvp.json
extract/extract_rfc8032.py rfc8032.txt ed25519_rfc8032.json
(ed25519_wycheproof.json is the downloaded ed25519_test.json, unchanged)
extract/subset_sha.py sha2/prompt.json sha2/expectedResults.json sha3/prompt.json sha3/expectedResults.json sha_acvp_aft.json
extract/subset_mldsa.py sigVer/prompt.json sigVer/expectedResults.json mldsa_65_verify_test.json mldsa65_sigver_acvp.json mldsa65_wycheproof.json
```

The extraction scripts assert field lengths as they go (key, nonce, pk, ct and
so on) and print the count of cases they produced.

## Notes

- Wycheproof flags the low-order X25519 public keys `LowOrderPublic`; the
  expected shared secret of those cases is all zeros, and they also carry the
  flag `ZeroSharedSecret`. `tests/negative.rs` uses every case whose expected
  shared secret is all zeros.
- The X-Wing crate used (`x-wing` 0.1.1) documents itself as implementing
  draft 06; the vectors here are from draft 11. The test result shows whether
  the two agree (see the task report).

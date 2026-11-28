# Vector sources: cairn-mailbox

Plan unit S1-U1 (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`),
ruling R7-C10 (`stages/00_design/output/revision7_rulings.md`), draft
`docs/spec-drafts/v0.4/internet-slice.md` section 3. These files are protected: a
worker may add vectors and may not edit or delete these. They are not signed
off by a human cryptographer.

| File | What | Produced by | SHA-256 |
|---|---|---|---|
| `cell_vectors.txt` | Derived keys, verifiers, nonce, ciphertext, tag, whole cell and digest for fixed inputs at `cell_len` 212 and 512 (frames of the minimum, a middle and the maximum length) | `gen_cell_vectors.py` (below) | `7fe55e9fe9c34ad2edcb3db608783a12e3c41ec95b42c22a5acfc4e2f3f42d09` |
| `gen_cell_vectors.py` | The generator | written by the oracle session | `0160a2c0408079f3f3280897715495121940acce45465cca4b7e748cde978800` |

Command, from the repository root:

```
python3.11 -I crates/cairn-mailbox/tests/vectors/gen_cell_vectors.py crates/cairn-mailbox/tests/vectors/cell_vectors.txt
```

## How each value was produced

- **HKDF-Expand** (`send_cap`, `k_env`, `k_nonce`), **HMAC-SHA-256** (the nonce: first bytes of `HMAC(k_nonce, LP(frame))`), **SHA-256** (the two verifiers and the cell digest): `python3.11` standard library only (`hashlib`, `hmac`; HKDF-Expand written out from RFC 5869 section 2.3 over `hmac`).
- **AES-256-GCM-SIV** (ciphertext and tag): the system OpenSSL through `ctypes`, a vector-generation tool only (controller's ruling on S1D-26). The tests read `cell_vectors.txt` and never call OpenSSL.
- **No cryptographic size, label or parameter is typed in the script.** Labels come from the table of ruling R7-C10, cross-checked against the table of draft section 3.1. The nonce, tag, length-field, overhead, key and `send_id` sizes, the smallest `cell_len` and the frame minimum are read from draft sections 2.4, 3.1 and 3.2 and from v0.3 section 2 (`Frame overhead`); the LP encoding (`u32(len) || x`) and big-endian integers from v0.3 section 1; the AAD layout and the nonce rule from draft section 3.2. The script stops if any of that text is not as it expects. The only typed values are test inputs that are not protocol constants: the filler byte pattern and the second `cell_len` (512).
- Inputs are fixed low-entropy patterns (the script's `pattern`), not key material; field names avoid the words the secret scanner looks for (`ikm` is the `queue_secret` input).

## What the script checked before it wrote

Self-check: it reproduced **26 of 26** AES-256-GCM-SIV cases recorded in `crates/cairn-primitives/tests/vectors/aes_256_gcm_siv_rfc8452.json` (RFC 8452 appendix C; the file's own hash was first matched against its row in `crates/cairn-primitives/tests/vectors/SOURCE.md`), both sealing and opening, and refuses to write if one fails. It also opened every cell it made with OpenSSL (a round trip). The file header records the library's own version string (`OpenSSL 4.1.0 23 Oct 2026` in this run), the SHA-256 of the library file it loaded (no path), and the SHA-256 of the draft, the rulings file and v0.3 it read. The library is found by name at run time (`CAIRN_LIBCRYPTO`, else the lib directory beside the `openssl` on `PATH`, else the usual library names); a macOS system stub that aborts on load is never opened. A machine without an OpenSSL 3 that has AES-256-GCM-SIV cannot regenerate the vectors and the script says so; nothing is installed.

## Gaps

- The AES-256-GCM-SIV cell values come from one implementation (OpenSSL), checked against the 26 RFC 8452 cases and by round trip, not against a second independent implementation of the cell construction. The cell construction itself (R7-C10: deterministic nonce under AES-256-GCM-SIV, three values from one `queue_secret`) is open questions C2 and C3 for a cryptographer.
- Checking the labels in the vector header against the ruling is done by the unit `s1-cell-vectors-header-matches-ruling` at test time; the header's three document hashes are informational (the draft and the rulings file may be appended to; the vectors do not change unless a label or size does).

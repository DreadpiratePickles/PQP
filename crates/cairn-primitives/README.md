# cairn-primitives

Fail-closed wrappers over maintained cryptographic libraries. This crate
implements no primitive: every operation is a call into a vetted library, behind
an interface where a failure returns a `PrimError` and delivers no output.
`no_std` with `alloc`, no `unsafe`, no operating-system random source (all
randomness enters through the `Entropy` trait, so it builds for
`riscv32imac-unknown-none-elf`).

## Interface

| Item | What it is |
|---|---|
| `PrimError` | `Entropy`, `InvalidLength`, `InvalidPublicKey`, `AuthenticationFailed`, `OutputTooLong`. Unit variants only, so an error cannot carry plaintext or key material. |
| `SecretBytes<N>` | Secret bytes, zeroized on drop; `Debug` prints `SecretBytes(..)`; equality is constant-time; no `Clone`. |
| `Entropy`, `CheckedEntropy` | The platform supplies an `Entropy`. `CheckedEntropy` wraps one and refuses (and wipes) a draw of 16 or more bytes whose bytes are all equal, or that repeats one of the last eight draws. It is a sanity check against a stuck source, not a randomness test. |
| `hkdf_sha256`, `hkdf_extract_sha256`, `hkdf_expand_sha256` | HKDF (RFC 5869) with SHA-256, the KDF the specification uses everywhere: one call, or Extract (returns the PRK as `SecretBytes<32>`) and Expand separately. More than 255 * 32 = 8160 bytes of output is `OutputTooLong` and `out` is wiped. |
| `hmac_sha256`, `hmac_sha256_verify` | HMAC-SHA-256 for any key length. `hmac_sha256_verify` accepts a full 32-byte tag only (`InvalidLength` otherwise) and compares in constant time with `subtle` (`AuthenticationFailed`). The tag is returned as a plain array because a MAC tag is public once sent; a caller that uses a tag as a key wraps it in `SecretBytes`. |
| `aead` | AES-256-GCM-SIV (RFC 8452): `seal` returns `ciphertext \|\| tag`; `open` returns `InvalidLength` below 16 bytes and `AuthenticationFailed` for any bad tag, ciphertext, nonce or AAD. |
| `x25519` | `keygen`, `dh`. An all-zero shared secret (a low-order public key) is `InvalidPublicKey`, compared in constant time. |
| `mlkem768`, `mlkem1024`, `xwing` | `keygen`, `encaps`, `decaps` with fixed-size arrays. `encaps` rejects a public key that fails the FIPS 203 encapsulation-key check with `InvalidPublicKey`. `decaps` of a modified ciphertext returns a different secret (implicit rejection), never an error. The ML-KEM modules also have `DecapsKey::from_expanded_bytes`, used for the NIST decapsulation vectors. |

Draw sizes: ML-KEM key generation draws 64 bytes (`d || z`), encapsulation 32;
X-Wing key generation draws 32 bytes, encapsulation 64; X25519 draws 32.
Lengths of the ML-KEM-1024 and X-Wing items come from the libraries' type-level
constants and are asserted in `tests/kat.rs` against the quoted tables in FIPS 203
and the X-Wing draft.

The generic combiner of specification section 4 is not here; it is built in Phase 1.

## Dependencies

Each is pinned exactly (`=`) because a primitive's version is a security decision.

| Dependency | Why |
|---|---|
| `aes-gcm-siv` 0.12.1 | RustCrypto's AES-256-GCM-SIV (RFC 8452); nonce-misuse-resistant AEAD for the payload. |
| `aes` 0.9.4, `polyval` 0.7.3 | Listed directly only to switch on their `zeroize` feature, so the AES key schedule and POLYVAL state that `aes-gcm-siv` builds are wiped on drop (both are already in the tree). |
| `x25519-dalek` 3.0.0 | The widely used X25519 (RFC 7748) implementation, for the classical half of the hybrid and for plain DH. |
| `hkdf` 0.13.0 | RustCrypto HKDF (RFC 5869). |
| `hmac` 0.13.0 | RustCrypto HMAC, for `hmac_sha256`; already in the tree as a dependency of `hkdf`, listed directly so the wrapper does not rely on a transitive crate. |
| `sha2` 0.11.1 | SHA-256 for HKDF, HMAC and the `CheckedEntropy` repeat check. The specification uses no SHA-512, so nothing here does. |
| `ml-kem` 0.3.4 | RustCrypto ML-KEM (FIPS 203). It performs the FIPS 203 encapsulation-key check itself (`EncapsulationKey::new`, modulus check), so no check is written here. |
| `x-wing` 0.1.1 | RustCrypto X-Wing (X25519 + ML-KEM-768). It declares itself draft 06; the draft 11 vectors in `tests/vectors/xwing_draft11.json` pass. |
| `zeroize` 1 | Wipes secrets on drop and wipes buffers on failure. |
| `subtle` 2 | Constant-time comparison for tags, secrets and the zero-secret check. |
| `frodo-kem-rs` 0.9.2 (optional, feature `pairing-frodo`) | FrodoKEM-1344-SHAKE evaluation (`frodo1344shake` only); std only, excluded from the bare-metal build. See `stages/00_design/output/decisions.md`. |
| `serde_json`, `hex` (dev only) | Read the vector files in the tests. |

`default-features = false` everywhere; `ml-kem` keeps `alloc` so its large keys
sit on the heap rather than the stack of a small device.

## Evidence

- `tests/kat.rs`: one test per vector file. Vectors come from RFC 8452, RFC 7748,
  RFC 5869, RFC 4231, the X-Wing draft, Project Wycheproof and NIST ACVP; `tests/vectors/SOURCE.md`
  lists the URL, retrieval date and SHA-256 of each, and each test asserts the file
  hash against it. The vector files are protected.
- `tests/negative.rs`: tag and ciphertext bit flips, wrong AAD, short input, low-order
  X25519 points, malformed ML-KEM keys, implicit rejection, bad entropy, HKDF limit, every single-bit flip of an HMAC tag and wrong-length tags.
- `tests/frodo_kat.rs`: FrodoKEM-1344-SHAKE sizes (against the specification's Table A.5) and decapsulation known answers, only with
  `--features pairing-frodo`.

## What this does not claim

Residual limits on wiping, which this crate cannot remove: secrets are zeroized
where this crate and the libraries it calls do so (`SecretBytes`, the decapsulation
keys, the AES key schedule, POLYVAL state, the local seed buffers), but values the
libraries copy internally, values moved by value (a Rust move or `Copy` can leave
bytes on the stack), HKDF's PRK, and temporary arrays built for encapsulation
randomness are not guaranteed to be wiped. Zeroization is best-effort against
memory disclosure after the fact; it is not a defence against a live attacker on
the device.

Passing known-answer and negative tests shows the wrappers call the libraries
correctly. It does not show the libraries are constant-time on the target, free of
side channels, or audited; `x-wing` 0.1.1 and `ml-kem` 0.3.4 are young crates and
nothing here has been audited. `CheckedEntropy` cannot tell a weak source from a
good one. No radio, protocol or Cairn message format uses these yet.

# Security hardening

Written 2026-11-20 after the owner delegated the two open rulings and asked for Cairn to be as secure as it can be. This is a plan, not a claim that any of it is done beyond the items marked started. Nothing here has been audited, and nothing has run on a radio.

The frozen wire specification is not edited by this plan. A change to bytes on the air still needs a revision, a review and an entry in `stages/00_design/output/decisions.md`.

## Already in force

- `#![forbid(unsafe_code)]` on every workspace crate, and on the vendored FrodoKEM build Cairn actually compiles (`frodo1344shake`). Decision 2026-11-20.
- Fail closed: a decision-path error returns an error and delivers nothing (R9).
- Commit before transmit and before deliver, in the store and in the epoch-0 session.
- Absorb queue of at most two keys; a third key halts the session and a new Braid epoch is not started at length two. Decision 2026-11-20. Not yet implemented (plan Tasks 12 and 13).
- The threat model no longer says that every interference with healing is detected. Residual risk 4 is the accurate statement.
- Known-answer tests for the primitives, including FrodoKEM-1344-SHAKE, and negative tests that bad lengths do not panic.
- `cargo deny` for licences and advisories. `make verify` builds the bare-metal target.

## Priority

| Order | Item | Why this order | State |
|---|---|---|---|
| 1 | Fuzz every decoder and the store | A panic or a partial accept on attacker bytes is the cheapest break to find, and the decoders already exist | Started: `crates/cairn-core/tests/decode_fuzz.rs`, `crates/cairn-store/tests/decode_fuzz.rs`, and `fuzz/` for `cargo fuzz` when a nightly toolchain is available. `make verify` runs the in-tree tests. It does not run libFuzzer |
| 2 | No `unsafe` on the node | Pairing parses 21.7 KB of attacker-controlled input | Done for the Cairn FrodoKEM configuration. AES and OpenSSL features of that crate still have `unsafe` and must stay off |
| 3 | Miri and sanitizers on the host | Catches the aliasing bugs the safe rewrite was meant to remove, and use-after-free in the safe code | Pinned nightly `nightly-2026-11-18` (`rustc 1.102.0-nightly`, 59cbdee2e). Miri is not in the 1.99.1 channel. Store `decode_fuzz` and `store` (23 tests) passed under Miri. The FrodoKEM round trip is run with `cargo +nightly-2026-11-18 miri test -p cairn-primitives --features pairing-frodo --test phase1_frodo frodo_derand_is_deterministic_and_round_trips` |
| 4 | Constant-time checks on host and, later, on the target | Tag compare, MAC verify and secret selection must not branch on secret bits | Not started. First host target: the primitives' compare and the Braid MAC verify, with a statistical test (dudect-style) over fixed-length inputs. The target measurement waits for Phase 3 hardware. Cairn still claims no side-channel resistance |
| 5 | Monotonic counter against flash rollback | Residual risk 7: a whole-image restore reuses keys. The threat model already says v0.3 has no counter | Not started. The counter has to live in a flash area the record restore cannot roll back, and the boot scan has to halt if the stored generation is below it. That is a specification change for §8 and a Phase 3 measurement. Do not add it as a silent store change |
| 6 | Extend the formal model | The healing model is one schedule, three classical steps, and two Braid epochs. The store and rollback are not modelled | Not started. Next model, when ProVerif is available: the queue bound as an explicit halt event (the reduction already fails a third push), then a second session, then the store's commit order. Keep the existing controls |
| 7 | Length padding | Frame length leaks protocol phase (threat model, traffic analyst) | Not started. Padding changes the frame size rules and the carrier budgets in §12, so it is a specification revision. Until then, do not pad in the codec |
| 8 | Dependency review | Pinned versions are not a review | Not started. Read the diff of each direct crate at the pinned version, record the commit, and re-check `cargo deny` at every bump. The vendored FrodoKEM crate is the first, because it is unaudited and has one maintainer |
| 9 | Reproducible builds | A third party should rebuild the firmware image and get the same bytes | Not started. Phase 5 in the threat model. Record the toolchain, `Cargo.lock`, and the vendor tree hash. No release is being cut |
| 10 | External audit | The honest end state of this list | Not started. The packet an auditor needs is below |

## Fuzzing

The in-tree tests draw a few hundred inputs from a fixed generator and call the decoders. They assert that the call returns. They do not assert that every rejection is the right failure id; that is the conformance tests' job. Coverage today:

- `cairn-core`: `open_frame`, `Plain::parse` for every frame type, `split_fast_link`, `combine`, `decode_hot`, `decode_cold`
- `cairn-store`: `decode_slot`, `open_record`, including a bit flip of a sealed record

`fuzz/fuzz_targets/` repeats those calls as libFuzzer targets (`frame_decode`, `store_decode`). They are not a workspace member, so `make verify` does not compile them. Run them with a nightly toolchain and `cargo install cargo-fuzz`, from `fuzz/`:

```
cargo fuzz run frame_decode
cargo fuzz run store_decode
```

Add a target in the same style when a new decoder lands (resync plaintext is already inside `Plain::parse`; the certificate and flight parsers arrive with Task 14).

## Constant time

Host, first: compare of the 4-byte frame tag, Ed25519 verify reject path, ML-DSA verify reject path, and the Braid header MAC once Task 13 exists. Reject a test that branches on a secret length. The public frame length is not a secret; padding, if a revision adds it, is what would hide it.

Target, later: the same operations on ESP32-S3, with the measurement method written down before the run. A pass on the host is not a pass on the core.

## Miri and sanitizers

When a toolchain that can compile edition 2024 ships Miri:

```
cargo miri test -p cairn-core --test decode_fuzz
cargo miri test -p cairn-store --test decode_fuzz
cargo miri test -p cairn-primitives --features pairing-frodo --test phase1_frodo frodo_derand_is_deterministic_and_round_trips
```

The FrodoKEM-1344 run is large. A sanitizer build of the same tests (`-Zsanitizer=address` on nightly, host only) is the cheaper net for the safe code. Neither runs in `make verify` today.

## Formal model

Do not weaken H1a, H1b, H2, H2b or `X_reach_healing`. A new query gets a new expected line and a run that matches before `expected.json` or `expected_phase1.json` changes. The store's power-loss argument is still a test (`crates/cairn-store/tests/power.rs`), not a proof. Rollback is residual risk 7 until the counter exists and a model or a test shows a restored image fails boot.

## Monotonic counter

Sketch, not a decision: one counter per device, stored outside the record slots, advanced only after a commit succeeds, checked at boot against the loaded generation. A restored image whose generation is below the counter is `Lost` for the whole store, not a silent reload. The counter itself has to survive the restore, which means a storage medium the attacker cannot roll back, or a user-held value. Phase 3 has to say which. Until then the threat model keeps the sentence that whole-image rollback is not prevented.

## Length padding

Not in the codecs. A revision would fix the padded size per profile in §12 and say which bytes are padding so the peer strips them before the plaintext parser. Padding that the peer does not know about would be M-06.

## Dependency review

For each direct dependency, at the version in `Cargo.lock`: the crate's stated licence, whether `unsafe` is in the build Cairn enables, the last advisory scan, and one sentence on what we use it for. The primitives README already has the justification line. The review is the reading, not the line. FrodoKEM first.

## Reproducible builds

No image is published. When one is, the inputs are the pinned toolchain, `Cargo.lock`, the vendor tree, and the target triple. The output hash is recorded next to the release. A rebuild that differs is a failed release, not a warning.

## Preparing for an audit

The packet, when someone is hired:

- This file, the threat model, the frozen specification and `decisions.md`
- `make verify` on a named commit, and the model results with their bounds (`model/README.md`)
- The list of `unsafe` that remains: AES and OpenSSL features of the vendored FrodoKEM crate, not compiled
- What is explicitly not claimed: side channels, tamper resistance, detection of every healing failure, metadata, audit
- The open reversals: revision 6 is provisional; the queue bound and the FrodoKEM rewrite are reversible as their decision entries say

## What this change started

The in-tree decoder fuzz tests, the `fuzz/` libFuzzer targets, the safe FrodoKEM XOF path, and the two rulings above. The rest of the table is not implemented.

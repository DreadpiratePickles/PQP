# Decisions

## 2026-11-17: FrodoKEM pairing option (frodo-kem-rs 0.9.2, FrodoKEM-1344-SHAKE)

Task 7 evaluated FrodoKEM as the optional pairing KEM behind the cargo feature
`pairing-frodo` of `cairn-primitives`, at the parameter set the design names:
FrodoKEM-1344 with SHAKE (wire specification section 2 and 6). An earlier round
evaluated 976 by mistake; that dependency features, test and vector file are
removed.

Outcome: KEPT, as a feature only.

- Crate: `frodo-kem-rs` 0.9.2, licence Apache-2.0 OR MIT (allowed), published size
  53,752 bytes. Built with `default-features = false` and only `frodo1344shake`
  (the SHAKE variants do not pull in `aes`). Added to the build by the feature:
  `frodo-kem-rs`, `thiserror`, `serdect`, `base16ct`, `serde`, `serde_core` and the
  proc-macro chain `thiserror-impl`, `syn`, `quote`, `proc-macro2`,
  `unicode-ident` (covered by a scoped licence exception in `deny.toml`).
- Sizes: public key 21,520, secret key 43,088, ciphertext 21,696, shared secret 32
  bytes. `tests/frodo_kat.rs` asserts the crate's `params()` values against Table
  A.5 of the FrodoKEM standard proposal
  (https://frodokem.org/files/FrodoKEM-standard_proposal-20230314.pdf) and the
  KAT record lengths match too. This also confirms the sizes the wire specification
  uses for FrodoKEM-1344 (21520, 43088, 21696, 32), including for SHAKE.
- Known-answer test: FrodoKEM-1344-SHAKE, record 0 of the FrodoKEM team's reference
  KAT file (microsoft/PQCrypto-LWEKE `FrodoKEM/KAT/PQCkemKAT_43088_shake.rsp`;
  URL and SHA-256 in `crates/cairn-primitives/tests/vectors/SOURCE.md`, subset made
  by `extract/subset_frodo.py`). It decapsulates the KAT ciphertext with the KAT
  secret key and compares the shared secret, checks the public key derived from the
  secret key equals the KAT public key, and round-trips a deterministic
  encapsulation. Passes: `cargo test -p cairn-primitives --features pairing-frodo`.
- Excluded from the bare-metal build: the dependency chain needs `std`
  (`thiserror`: "can't find crate for `std`" on `riscv32imac-unknown-none-elf`). The
  Makefile builds `cairn-primitives` for bare metal without the feature and runs the
  frodo test on the host.
- Not checked: constant-time behaviour, side channels, stack and heap use, speed on
  the target; only one of the 100 upstream KAT records is committed (size limit);
  the 2023 standard proposal and the KAT file are the FrodoKEM team's own
  publications, and ISO/IEC 18033-2 Amd 2 itself was not read.

For Bobby: at about 21.5 KB for the key and 21.7 KB for the ciphertext, FrodoKEM-1344
is roughly 18 times the ML-KEM-768 sizes; whether it belongs in the suite is yours.

## Specification freeze (2026-11-17)

Wire specification v0.3, revision 4, is frozen as the basis for the symbolic model and the Phase 1 implementation.

- File: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `362afc08a2de94d3c55cb86d732a2ef455cef91d84625e50a66521c5de615ceb`, at commit `000dcf2`.
- Threat model: `stages/00_design/output/threat_model.md`, SHA-256 `c712ef14d5341874f0bd326c7e5fb60c0a03aa37103929599f8e82a402ad263f`.
- Review history: first design review (three breaks) on draft 0.1; second independent review FAIL on the first v0.3 text (one break, nine flaws); re-review PASS on revision 2 with eight new flaws; check of revision 3 found one new flaw (S1) and five small items; revision 4 fixes those. Verdict files: `stages/03_verify/output/design_review_2.md` and `design_review_2_rereview.md`.
- **How this freeze was approved.** The owner did not inspect the text. On 2026-11-17 he pre-approved the steps needed to complete the project, and the controlling session took the freeze under that approval once the independent reviewer had no open break. The reviewer did not re-check revision 4: it had stated the exact fix for S1 and that nothing else blocked the freeze, and the controlling session read the revision 4 diff against that fix (automatic deletion removed; the phone asks the user with a warning; the pairing link stays open until the responder shows paired). The final whole-branch review still covers the specification.
- **Provisional:** section 8 (state store). Its layout and erasure rules are normative for the Phase 1 host implementation; the per-frame flash rewrite cost is unmeasured until Phase 3 and may force a redesign.
- **Open gate before any Braid code:** a Phase 1 spike must show a maintained, permissively licensed, no-standard-library implementation of the pinned incremental ML-KEM construction passing known-answer vectors from an independent source. `libcrux-ml-kem` is the candidate. If none exists, section 10 returns to design.
- **Deferred to Phase 2** (specification section 15): introductions, cold contact, revocation distribution, groups, signed broadcast.
- **What the freeze does not mean:** nothing in the specification is proven, implemented, measured or audited.

From this commit the specification is protected: a change needs a new revision, a review, and an entry here.

## Specification revision 5 (2026-11-17), supersedes the freeze of revision 4

The review of the symbolic model showed that property P2c was false as written in revision 4, and that four other statements were imprecise. Revision 5 corrects the wording. No on-air format, state machine, key derivation or constant changed, so nothing built from revision 4 is affected.

- File: `docs/spec/cairn-wire-v0.3.md`, revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9`, at commit `69c80d4`. Threat model SHA-256 `7faf350b99803641b2414af148da4e77e6ee461c9eaef8a46398968ce9624b11`.
- What was wrong: revision 4 said the pairing root key stays secret from an attacker who holds the optical secret and every key-exchange secret except FrodoKEM's. ProVerif found the counterexample: an attacker active during the pairing, holding the optical secret and having broken X25519 and ML-KEM-768, plays one device towards the other. FrodoKEM is ephemeral and authenticates neither side, so it protects only pairings the attacker recorded.
- How the wording was produced and approved: the corrected statements are the model reviewer's, transcribed by the controlling session with a script that required each old sentence to match exactly once. They were not sent back to the specification's author or the design reviewer. The freeze is carried forward under the owner's pre-approval of 2026-11-17.
- Section 8 remains provisional and the Phase 1 library gate remains open, as recorded above.

### Decision for the owner

Authentication at pairing rests on X25519 and ML-KEM-768 static keys only. FrodoKEM adds a second lattice assumption for secrecy of recorded pairings, not for authentication. Adding a static FrodoKEM-1344 key to each device certificate (about 21.5 KB more per card, moved only over the fast link) would make an active attacker need to break both lattice families too. It is a design change (new suite, new revision, new model run) and is not made here.

## Recorded after the final review (2026-11-17)

Facts recorded from the final whole-branch review (`stages/03_verify/output/phase0_final_review.md`) and the work around it. The sections above are unchanged.

1. **Private repository.** On 2026-11-17 the owner instructed that a private GitHub repository `PQP` be created and that work keep being pushed to it (remote `origin`). Merging to `main`, making the repository public, publishing and releases remain his decisions.
2. **Pre-approval and its reading.** On 2026-11-17 the owner stated that installs and the steps needed to complete the project were pre-approved. The controlling session read this as not covering making the repository public, publishing, spending, radio transmission, merging to `main` or security claims.
3. **Freeze taken under that pre-approval.** The specification freeze (revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9`) was taken under the pre-approval, not after the owner read the text. The final reviewer recommends that the owner approve revision 5 explicitly before any merge to `main`.
4. **Known inconsistency: Reticulum carrier profile.** The specification's Reticulum profile has 276-byte chunk frames (21 + 6 + 249), which exceed the 255-byte LoRa PHY limit. `cairn-sim` and `cairn-airtime` cannot simulate that profile until the simulator models link-layer fragmentation or the profile is revised.
5. **Open gate: FrodoKEM-1344 and the no-standard-library rule.** FrodoKEM-1344 is part of the frozen suite (section 2) and pairing runs on the node (section 6), but `frodo-kem-rs` builds only with the standard library (see the FrodoKEM entry above), while requirement R11 forbids the standard library in the core. Before pairing code is written, Phase 1 must port or find a no-standard-library FrodoKEM-1344, move that step to the phone, or define a suite without it.
6. **Deviation from the plan.** The plan says every review is deep tier. The task reviews of Tasks 1, 2a, 4, 5, 6 and 7 were done at the standard tier to conserve usage. The deep-tier final review covered those tasks afterwards.

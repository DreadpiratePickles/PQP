# Cairn build roadmap

This page is the phase plan and the requirements. It does not say where the work stands: that is the status table in the [README](../README.md#status), with detail in [status.md](status.md). In one line, on 2026-11-21: Phase 0 is on `main`, Phase 1 is in progress and its five built units failed review, and Phases 2 to 5 have not started.

Every review this page mentions was done by an AI model session separate from the session that wrote the work. No human cryptographer has reviewed anything yet.

The design this implements began as `reports/Quantum safe LoRa messaging.md` (draft 0.2, a dated record; the specification supersedes it). Research notes are in `research_notes/Quantum safe LoRa messaging/`.

## Outcome

Two people who paired in person can exchange messages over a LoRa mesh whose content stays secret from someone who records the traffic today and has a quantum computer later. Success is measured, not asserted: a model whose lemmas hold, a reference implementation that survives 10,000 simulated conversations at 20% and 40% packet loss with no dead session and no key reuse, and two boards whose measured airtime is within 15% of the budget.

Not goals: a new radio network, anonymity, jamming resistance, a product, or any public claim of security before an external audit.

## Why six plans and not one

The design covers independent subsystems. Each plan below ends in working, testable software or a signed-off document, and each later plan argues from an artifact the earlier one freezes. A detailed plan for a later phase written now would be guesswork, because its byte formats do not exist until Phase 0 freezes them.

| Phase | Delivers | Gate that ends it | Loop check |
|---|---|---|---|
| **0. Foundations** (planned in detail: `docs/superpowers/plans/2026-11-17-cairn-phase0-foundations.md`) | Repository and gate command; threat model; byte-exact wire specification v0.3; a second design review (by a separate AI session); symbolic model of pairing, messages and healing; airtime calculator; lossy-channel simulator; erasure-coded chunker; primitives with known-answer tests | Review verdict with no open break; every model lemma true; `make verify` green; Bobby approves the specification freeze | Single pass per task: seven tasks, each done once and reviewed. No loop. |
| **1. Protocol core** | Paired messaging on a computer: pairing handshake, message chain, per-message tags, counter lease, erasable state store, classical ratchet, ML-KEM Braid, resync; test vectors in JSON | 10,000 conversations at 20% and 40% loss (independent and bursty): no dead session, no key, tag or counter reuse; a held-out conversation suite the implementers never saw; a PASS from a verifier that did not write the code (so far that has meant a separate AI session) | **Build-down loop.** Oracle: `make verify` plus the conversation suite. Units: one state-machine transition per iteration. Contract written when Phase 1 is planned. |
| **2. Contacts** | Device certificates, radio cards, introductions, cold contact with replay cache and rotating key, revocation, small groups; model extended to cover them | Model lemmas for introduction and cold contact true; verifier PASS | Build-down loop, same oracle shape |
| **3. Firmware** | The core on two ESP32-S3 boards with SX1262 radios, carried inside one mesh; flash-backed erasable store | Airtime within 15% of budget; healing epoch completes in at least 95% of attempts at 20% loss within its chunk budget; a flash dump after erasure recovers no old key; time and memory per operation recorded | Repair loop for bring-up only. Loads the hardware method, not the security-tool method. |
| **4. Pairing app** | Phone-side pairing with the optical secret; identity kept off the node | Two new users pair in under two minutes; identity key never present in a node dump | Single pass; usability is a human judgment |
| **5. Audit and release** | External audit, fixes, release record | Audit findings closed; Bobby publishes | Single pass |

## Requirements

Each has an ID that tasks, tests and lemmas cite.

| ID | Requirement | First verified in |
|---|---|---|
| R1 | A message frame has 21 bytes of overhead: 1 type, 4 tag, 16 authentication tag | Phase 0 spec lint; Phase 1 tests |
| R2 | Every session key depends on a classical and a post-quantum secret, and at pairing also on an optical secret | Phase 0 model |
| R3 | A message key is used once and cannot be recovered from later state | Phase 0 model; Phase 1 tests |
| R4 | After a one-time state copy, secrecy returns once a healing epoch completes, in each direction | Phase 0 model; Phase 1 tests |
| R5 | No message key, tag or counter value is ever used twice, including across power loss | Phase 1 tests |
| R6 | Any object sent in chunks is rebuilt from any k of its chunks, and never from fewer | Phase 0 chunker tests |
| R7 | For each carrier profile and each multi-chunk exchange, the chunk budget is the smallest total number of chunks that completes at least 95% of the time under independent loss of 20%, and separately of 40%, computed from the real number of data chunks in the exchange. Burst loss needs more and is measured in Phase 1. | Specification §12 table; Phase 0 chunker tests for one object; Phase 1 for a whole healing epoch |
| R8 | Airtime figures come from the Semtech formula and match its reference values exactly | Phase 0 airtime tests |
| R9 | Every failure on a decision path rejects: bad tag, bad chunk, unknown type, full buffer, failed confirmation | Every phase |
| R10 | Deleted key material cannot be recovered from storage | Phase 1 (trait and host test); Phase 3 (flash dump) |
| R11 | The core builds with no standard library for a bare-metal target | Phase 0 gate command |
| R12 | No dependency is under a licence incompatible with shipping inside MIT firmware | Phase 0 gate command |

R7 was first written as fixed numbers (20 chunks at 20% loss, 30 at 40%), derived from one 2,368-byte object on one carrier. The second design review showed that a healing epoch is several objects in two directions and that on MeshCore the fixed numbers complete only about 21% of the time, so R7 is now a rule and the specification's §12 holds the per-carrier table. The design's own airtime table quoted averages (about 15 chunks at 20% loss), which complete only 65% of the time.

## Decisions taken, with the reason

| Decision | Choice | Reason |
|---|---|---|
| Language of the core | Rust, `no_std`, `forbid(unsafe_code)`, C interface added in Phase 3 | The core parses hostile radio bytes. Bobby's own precedent: a `no_std` Rust core with a hardware trait seam, built in CI for bare metal. Toolchain 1.99.1 and the `riscv32imac-unknown-none-elf` target are installed. |
| ML-KEM and X-Wing | RustCrypto `ml-kem` 0.3.4 and `x-wing` 0.1.1 for pairing; `libcrux-ml-kem` 0.0.11 for the Braid | `x-wing` builds on `ml-kem`. The Braid needs an incremental ML-KEM-768 interface that `ml-kem` does not have, so since Phase 1 the primitives crate depends on both (`spikes/incremental-mlkem/RESULT.md`). `libcrux-ml-kem` is a pre-1.0 release. No claim is made here about which parts of it are formally verified. |
| Other primitives | `x25519-dalek` 3.0.0, `aes-gcm-siv` 0.12.1, `hkdf` 0.13.0, `sha2` 0.11.1, `zeroize`, `subtle` | Maintained and permissively licensed. Versions and licences read from crates.io on 2026-11-17. The full list, with the libraries added in Phase 1, is in `crates/cairn-primitives/README.md`. |
| Signal's ratchet code | Implement the ML-KEM Braid from its published specification; do not copy Signal's code | Signal's repository is AGPL-3.0. |
| Licence | Apache-2.0 OR MIT | Lets the core ship inside MeshCore (MIT). Every chosen dependency is MIT, Apache-2.0 or BSD-3-Clause. |
| FrodoKEM | `frodo-kem-rs` 0.9.2 behind a feature, pairing only, as a vendored copy patched in this repository (`vendor/README.md`) | Low adoption (about 12,000 downloads), never audited, one maintainer. The patch has not been seen by the upstream author. If the crate cannot be justified, pairing ships with ML-KEM-768, ML-KEM-1024, X25519 and the optical secret, and the gap is stated. |
| Symbolic model tool | ProVerif | Rosenpass's public models are ProVerif and permissively licensed. Installed through opam (ProVerif 2.05, 2026-11-17); see `model/README.md`. |
| Radio in Phases 0 to 2 | None. Everything runs against a simulator. | No transmission, so no authorization record is needed until Phase 3. |

## Decisions for Bobby

1. **Where the repository lives.** Settled: the GitHub repository `DreadpiratePickles/PQP`. It was private until 2026-11-21, when the owner made it public (`docs/history-rewrite-2026-11-21.md`).
2. **Licence.** Settled: Apache-2.0 OR MIT.
3. **Installing ProVerif.** Settled: the owner approved the install; ProVerif 2.05 through opam.
4. **First mesh for Phase 3.** MeshCore matches TOTEM and has the smaller payload (about 155 bytes per chunk against 206); Meshtastic has the larger network. Not needed until Phase 3.
5. **Usage.** Phase 0 needs deep-tier agents twice (the second design review and the model). Everything else runs on the standard tier.

## How the work runs

- **Workspace.** The security-tool method's stage folders (`stages/00_design` to `stages/05_wiki`), each with a contract. Design documents and review verdicts are stage output; `docs/spec/` holds the frozen specification; `crates/` holds code; `model/` holds the symbolic model, which is a bounded argument about the specification and not a proof of the code.
- **Model routing.** The session's top model plans and synthesises. Standard-tier agents implement. Deep-tier agents review the design, write the model and review security boundaries. Every agent gets an explicit model.
- **No creator grades its own work.** Each task has a fresh reviewer, which so far has always been another AI session. Phase 1 Tasks 9 to 13 were written without this step and failed when it was applied afterwards (`docs/status.md`). Known-answer vectors and the frozen specification are protected: implementers may add tests and may not edit vectors, the specification or an existing test. A needed change to any of them stops the task and goes to Bobby.
- **Gates held for Bobby.** Merging to `main`, any release, any radio transmission, any spend, any security claim. He made the repository public on 2026-11-21. The freeze of specification revision 5 was ratified by the merge of Phase 0 on 2026-11-18; revision 6 is adopted provisionally and he has not yet read or ratified it (`stages/00_design/output/decisions.md`). Feature branches may be pushed after the secret scan passes.
- **A false lemma or a failed review is a finding against the specification.** It goes back to the specification task; it is never patched in the model or the code.

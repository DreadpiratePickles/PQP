# Cairn

[![verify](https://github.com/DreadpiratePickles/PQP/actions/workflows/verify.yml/badge.svg)](https://github.com/DreadpiratePickles/PQP/actions/workflows/verify.yml)
[![licence](https://img.shields.io/badge/license-Apache--2.0%20OR%20MIT-blue)](LICENSE-APACHE)

> **Unaudited. Do not rely on this yet.** Nothing in this repository has been on a radio, and nothing has had an external audit. The ProVerif model is a bounded argument about the specification, not a proof of the code. Do not use Cairn to protect a real conversation.

Cairn is a quantum-safe session protocol for people who meet in person and then write to each other over a LoRa mesh.

## Why this exists

Someone can record every packet today and decrypt it later, once a quantum computer can break X25519. That is harvest-now-decrypt-later, and it applies to any mesh that still encrypts with only classical keys.

The radio does not have room for the usual fix. A Meshtastic frame in suite 1 is at most 233 bytes, and a MeshCore frame is at most 182 bytes ([specification §12](docs/spec/cairn-wire-v0.3.md)). An ML-KEM-768 ciphertext is 1,088 bytes. A FrodoKEM-1344 ciphertext is 21,696 bytes. A healing key does not fit in one packet, so Cairn chunks it, authenticates every chunk, and only then lets a classical ratchet step absorb it. Message frames stay small: 21 bytes of overhead, then the body ([requirement R1](docs/roadmap.md)).

The design is [the draft](reports/Quantum%20safe%20LoRa%20messaging.md). The byte rules are [the frozen specification](docs/spec/cairn-wire-v0.3.md). Where they disagree, the specification wins.

## How a session moves

Pairing, ordinary messages, and healing are three stages of one session. Healing is what puts a post-quantum secret into the keys used for later messages. The picture is the specification. The code does not run all three stages yet. See [Status](#status-and-roadmap).

```mermaid
flowchart LR
  subgraph pairing [1. Pair in person]
    os[Optical secret]
    cert[Device certificates]
    kems[Suite 1 key exchanges]
    os --> root[Shared root]
    cert --> root
    kems --> root
  end
  subgraph messages [2. Messages]
    root --> chains[Chain keys]
    chains --> frame[One frame, one key]
  end
  subgraph healing [3. Healing]
    frame --> chunks[Braid objects, in chunks]
    chunks --> pq[Confirmed post-quantum key]
    pq --> step[Classical step absorbs the oldest confirmed key]
    step --> chains
  end
```

Pairing mixes an optical secret (a QR code, scanned in person) with the suite 1 key exchanges. The two devices then derive chain keys. Each message frame consumes one entry. On a cadence, a Braid epoch carries a fresh ML-KEM secret in chunks that fit the carrier. A later classical step absorbs the oldest confirmed Braid key, so a recording made before that epoch does not open the messages that follow. The exact rules, and the cases they do not cover, are [§6](docs/spec/cairn-wire-v0.3.md), [§7](docs/spec/cairn-wire-v0.3.md), [§9](docs/spec/cairn-wire-v0.3.md) and [§10](docs/spec/cairn-wire-v0.3.md).

## Suite 1

Suite 1 has identifier `0x01`. A radio card names one suite, and nothing is negotiated on the air. Sizes and the rejected algorithms are [§2](docs/spec/cairn-wire-v0.3.md).

| Primitive | What it does in suite 1 | Why it is there |
|---|---|---|
| X25519 | Classical half of X-Wing, and the per-epoch ratchet | 32 byte public keys and secrets. A later quantum break is why it is never the only secret. |
| ML-KEM-768 | The post-quantum half of X-Wing, and the Braid healing KEM | NIST standard. The ciphertext is 1,088 bytes, so healing is chunked. |
| X-Wing | Device static keys, and the ephemeral exchange at pairing | A specified combiner of ML-KEM-768 and X25519. Cairn does not alter the draft. |
| ML-KEM-1024 | An extra ephemeral KEM at pairing | A larger ML-KEM parameter, used where the pairing link can carry it. |
| FrodoKEM-1344-SHAKE | An extra ephemeral KEM at pairing | A second lattice family for secrecy of a recorded pairing. It does not authenticate either device. The ciphertext is about 21 KB. |
| Ed25519 and ML-DSA-65 | Signatures on device certificates | One classical signature and one post-quantum signature. Identity secrets stay on the phone. |
| AES-256-GCM-SIV | Encrypts each frame | Nonce misuse resistant. The tag is 16 bytes. |
| SHA-256, HMAC-SHA-256, HKDF-SHA-256, SHA3-256 | Domain separation, MACs, the combiner, X-Wing, the Braid header | The hash functions [§2](docs/spec/cairn-wire-v0.3.md) and [§3](docs/spec/cairn-wire-v0.3.md) name. |

## What makes it different

These are differences of job, not a ranking. Cairn is unfinished. The other systems are doing work Cairn does not do.

**PGP and OpenPGP** protect stored messages and mail with long term keys and a choice of algorithms. Post-quantum OpenPGP is its own design. Cairn is a session for a live, lossy mesh: one fixed suite, keys that move, and an in person pairing. It does not replace mail, keyservers, or a format for arbitrary files.

**Signal (PQXDH and the ML-KEM Braid)** already ships a post-quantum handshake, PQXDH, on an internet service. The ML-KEM Braid specification is Signal's published design for continued healing, and Cairn's [§10](docs/spec/cairn-wire-v0.3.md) follows that text. Signal's source is AGPL-3.0, so this repository does not copy it. Signal assumes a service and a transport that can carry a KEM ciphertext. Cairn assumes neither: there is no server, and a healing object is split across many small frames. Cairn's Braid and classical ratchet are specified and partly modelled. They are not implemented. This is not a claim that Cairn matches Signal's review or its deployment.

**Meshtastic** is mesh firmware: routing, radios, and its own payload encryption. Cairn does not route. [§12](docs/spec/cairn-wire-v0.3.md) only sets a carrier profile (233 byte frames, a port number, pacing). A Cairn frame would be opaque bytes inside that payload. There is no firmware integration, and nothing here has transmitted.

**Reticulum** is a cryptography based network stack for difficult links, with its own identities and destinations. Cairn can name a Reticulum profile in [§12](docs/spec/cairn-wire-v0.3.md) (465 byte payloads, chunking capped by the chunk header rather than by LoRa). It does not implement Reticulum, and it does not claim Reticulum's transport.

## Status and roadmap

The honest record is [docs/status.md](docs/status.md). The phase plan is [docs/roadmap.md](docs/roadmap.md).

Phase 0 is complete and reviewed, and it is on `main`. That includes the specification, the threat model, the ProVerif model, and the airtime, simulator, chunk, and primitive crates. The specification text in the tree is revision 6. Revision 6 was adopted under a provisional ruling the owner can reverse. Revision 5 was ratified when pull request 1 merged.

Phase 1 is in progress. Tasks 1 to 8 are on `main`. On this line of work, and not yet reviewed or merged, the state store ([§8](docs/spec/cairn-wire-v0.3.md)), epoch 0 message frames and hash chains, the resync rules ([§7.6](docs/spec/cairn-wire-v0.3.md)), and the classical ratchet ([§9](docs/spec/cairn-wire-v0.3.md)) are implemented. A session built with `establish_ratcheted` proposes on the 33rd frame. `Session::establish` without that seed still sends DATA only. The node is what will call `take_resync` first. Pairing and the Braid are not implemented. The 10,000 conversation gate in the roadmap has not been run.

Phases 2 to 5 have not started. They are contacts, firmware on two radios, a phone pairing app, and an external audit. "Cairn" is a working name.

An internet carrier is not started. The frames already treat the carrier as untrusted, and [§12](docs/spec/cairn-wire-v0.3.md) already has a fast link profile, but mailbox addressing and remote pairing are not in the frozen text. They will be a v0.4 draft, with model queries, before any such code. The order and the reversible defaults are in [decisions.md](stages/00_design/output/decisions.md). v0.3 stays frozen.

## Security model

Read [the threat model](stages/00_design/output/threat_model.md) before quoting this project. It lists what must not be claimed, including side channels, anonymity, and a guarantee that healing survives an attacker who injects frames during the healing epoch.

The symbolic model is [model/README.md](model/README.md). `make model` and `make model-phase1` match their expected files under ProVerif 2.05. The results are bounds: perfect cryptography, a small number of sessions and epochs, and stated controls that are false on purpose. One limit matters in ordinary language. An attacker who already holds a full copy of both devices' state can forge the one byte absorb flag and desynchronise the two absorb queues without a Braid MAC failure. The threat model states that. A third unabsorbed Braid key is not stored. The session halts. That ruling is in [decisions.md](stages/00_design/output/decisions.md).

Further work, including fuzzing and what Miri has and has not run, is [docs/security-hardening.md](docs/security-hardening.md).

## Repository layout

| Path | What it is |
|---|---|
| [docs/spec/](docs/spec/) | Frozen wire specification, v0.3. |
| [docs/status.md](docs/status.md) | Where the work stands. |
| [docs/roadmap.md](docs/roadmap.md) | Phases, requirements R1 to R12, decisions. |
| [stages/00_design/output/](stages/00_design/output/) | Threat model and the decisions log. |
| [model/](model/) | ProVerif models and what they do not show. |
| [crates/](crates/) | `cairn-primitives`, `cairn-chunk`, `cairn-airtime`, `cairn-sim` (host only), `cairn-store`, `cairn-core`. |
| [conformance/](conformance/) | Tests that read numbers from the specification. |
| [vendor/](vendor/) | Vendored FrodoKEM. The build Cairn uses forbids `unsafe`. See [vendor/README.md](vendor/README.md). |
| [reports/](reports/) | Design draft. |

Every crate except `cairn-sim` is `no_std` and is built for `riscv32imac-unknown-none-elf`. The toolchain is Rust 1.99.1. The interpreter is `python3.11`.

## Quick start

```sh
make verify
make conformance
make model
```

`make verify` is the gate: formatting, clippy, tests, the FrodoKEM feature tests, the bare metal build, licence and advisory checks, the Python tests, the specification lint, and the frozen file hashes.

`make conformance` runs the milestone tests. They stay out of `make verify` on purpose. Details are in [conformance/README.md](conformance/README.md).

`make model` runs ProVerif and checks [model/expected.json](model/expected.json). It is not part of `make verify`, because ProVerif is not on every machine. Install steps and the meaning of each query are in [model/README.md](model/README.md). A full run is on the order of 15 minutes. `make model-phase1` is the absorb queue model and is separate.

## Contributing

Open a pull request against the current line of work. Run `make verify` first.

Do not edit the frozen specification, the threat model, the expected model files, existing tests, or the files under `crates/cairn-primitives/tests/vectors/`. Those are listed in [protected.sha256](protected.sha256). A needed change stops for the owner and is recorded in [decisions.md](stages/00_design/output/decisions.md).

Before you push, run `make push-check` and then `git push`. Do not pipe `make push-check` or `gitleaks` into another command. A pipe can hide a finding. The method is described in [CONTEXT.md](CONTEXT.md).

## Licence

Apache-2.0 OR MIT, at your option. See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT).

Dependencies in the build Cairn enables are MIT, Apache-2.0, or BSD-3-Clause, with the exceptions recorded in `deny.toml` and [docs/status.md](docs/status.md). Signal's repositories are AGPL-3.0 and are not copied.

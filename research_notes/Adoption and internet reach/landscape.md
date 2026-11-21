# Landscape and positioning: post-quantum messaging, and the LoRa mesh gap

Researched 2026-11-21. **Every external URL in this note was retrieved on 2026-11-21** unless a line says otherwise. Sources are tagged: **[P]** primary (the project's own repository, issue tracker, documentation or blog, read directly through the GitHub API, a raw file fetch or a page fetch), **[S]** secondary (search-result summary or third-party article; treat as a lead, not a fact). "Not verified" means I looked and could not confirm. Star counts and repository dates are GitHub REST API values on 2026-11-21. Hacker News figures are from the Algolia HN API on the same day.

Earlier notes already cover much of the protocol detail. This note cites them instead of repeating them:

- `research_notes/Quantum safe LoRa messaging/protocol_prior_art.md` (2026-11-17), cited as **PPA §n**.
- `research_notes/Quantum safe LoRa messaging/threats_law_funding.md` (2026-11-17), cited as **TLF §n**.
- `research_notes/Adoption and internet reach/repo_completeness_audit.md` (2026-11-21), cited as **RCA Fn**.

The project name was not sent to any outside service.

## 1. Who does post-quantum messaging today

"Healing" below means ongoing post-quantum re-keying after the first handshake (post-compromise security against a later quantum attacker), as opposed to a post-quantum handshake only.

| System | What is post-quantum | Carrier | Licence | Review status | Fits 200-byte frames? |
|---|---|---|---|---|---|
| **Signal** | Handshake (PQXDH, 2023) and healing (SPQR, the "Triple Ratchet", announced 2025-10-02). Authentication stays classical (PPA §2). | Internet, central service with prekey server | AGPL-3.0 (PPA §2) | PQXDH: ProVerif and CryptoVerif analysis (PPA §2). SPQR: ProVerif models; Rust translated to F* with hax on every CI run; designed with PQShield, AIST, NYU, verified with Cryspen [P] https://signal.org/blog/spqr/ | The Braid's chunking idea does; that is what Cairn borrows. Signal as a system does not: it assumes a server and a channel that carries a prekey bundle. |
| **Apple iMessage PQ3** | Handshake (Kyber-1024) and healing (Kyber-768 roughly every 50 messages) (PPA §4) | Internet, Apple service | Proprietary | Tamarin and game-based proofs (PPA §4) | No. Over 2 KB per re-key event, sent whole. |
| **SimpleX** | Handshake and healing: sntrup761 added to the double ratchet in v5.6 (2024-03), on by default for direct chats from v5.7 (2024-04) [S, project blog via search] https://www.github.com/simplex-chat/simplex-chat/blob/stable/blog/20240426-simplex-legally-binding-transparency-v5-7-better-user-experience.md | Internet relays | AGPL-3.0 [P, API] | Trail of Bits: implementation review 2022; one-week cryptographic design review July 2024 (3 medium, 1 low, 3 informational). The post does not say the post-quantum ratchet was in scope [P] https://simplex.chat/blog/20241014-simplex-network-v6-1-security-review-better-calls-user-experience.html | No. Fixed 16 KB blocks (PPA §4). |
| **Session** | Planned only. Protocol V2 (announced 2025-12-01) uses ML-KEM for key agreement plus rotating keys for forward secrecy; the page says "The V2 Session Protocol is still undergoing design" [P] https://getsession.org/session-protocol-v2. A later trade article says a specification is published and one-to-one encryption exists in libsession, with no release date [S] https://cyberinsider.com/session-implements-quantum-resistant-encryption-in-protocol-v2/ | Internet onion network | Not verified | Not verified for V2 | No |
| **Threema** | Nothing shipped. Research partnership with IBM on ML-KEM, "no concrete timetable" [S] https://heise.de/-11190932, https://threema.com/bp/quantum-secure-future | Internet service | Not verified | n/a | No |
| **Wire / MLS** | IETF drafts only: `draft-ietf-mls-pq-ciphersuites-05` (July 2026) and `draft-ietf-mls-combiner-02` [S] https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/05/, https://datatracker.ietf.org/doc/draft-ietf-mls-combiner/. OpenMLS has an X-Wing suite (PPA §4). Whether Wire has deployed any of it: **not verified**. | Internet | n/a | n/a | No. An X-Wing key package is 2,669 bytes (PPA §4). |
| **Matrix** | Nothing shipped upstream. Direction is MLS; a 2026 conference talk describes a downstream post-quantum wrapper around vodozemac for a Brazilian government messenger [S] https://cfp.2026.matrix.org/matrix-conference-2026/talk/TZ8ZYX/, https://github.com/matrix-org/matrix-spec/issues/975 | Internet, federated | n/a | n/a | No |
| **Briar, Cwtch, Berty** | Nothing found for any of the three in one search each; treat as **not verified**, not as "no plans". | Tor / Bluetooth / Wi-Fi | Not verified | n/a | Briar is delay-tolerant but not designed for 200-byte links (PPA §4). |
| **Rosenpass** (VPN key exchange, same audience) | Full post-quantum key exchange (Classic McEliece static, Kyber ephemeral), re-run about every two minutes, output fed to WireGuard's pre-shared key (PPA §3) | UDP over IP | Apache-2.0 and MIT (PPA §3) | ProVerif symbolic analysis in the repository; a third-party audit report: **not found** (one search) | No. Handshake messages are about 1 KB each (PPA §3). |
| **Meshtastic** | Nothing. X25519 plus AES-CCM for direct messages since 2.5; the documentation says it has no forward secrecy (PPA §5, TLF §2). | LoRa mesh | GPL-3.0 [P, API] | Long CVE record (TLF §2) | Native |
| **MeshCore** | Nothing. AES-128-ECB with a 2-byte MAC (PPA §5). | LoRa mesh | MIT [P, API] | One unofficial audit (TLF §2) | Native |
| **Reticulum / LXMF** | Nothing, by stated choice (section 3). | Any, including LoRa | "Reticulum License", not an OSI licence (section 3) | Self-described as needing review (TLF §2) | Native (500-byte MTU) |
| **Bitchat** | Nothing. Noise for private messages [P] https://raw.githubusercontent.com/permissionlesstech/bitchat/main/README.md. Three issues asking for post-quantum key exchange are closed (section 2). | Bluetooth mesh, Nostr fallback | Unlicense [P, API] | Public teardown at launch (see `launch_and_adoption.md`) | Not a LoRa system |
| **goTenna** | **Not verified.** Proprietary; no public statement found. | Proprietary radio | Proprietary | n/a | n/a |

Three observations that hold across the table:

1. Everyone who has shipped post-quantum messaging kept classical authentication and made only key agreement hybrid (PPA §4). Cairn's in-person pairing with hybrid signatures on certificates is unusual and is a real differentiator, as long as the limit the ProVerif model found (FrodoKEM authenticates nobody) stays in the text.
2. Every shipped system assumes a server or a channel that carries at least 1 KB at once. None could run inside a 182 to 233 byte frame as designed.
3. Healing is the frontier. Only Signal, Apple and SimpleX ship it. Cairn's claim to it is, today, a specification and partly reviewed code.

## 2. Is "post-quantum end-to-end messaging over LoRa mesh" unoccupied?

**Short answer: no credible occupant, several tiny ones, and one adjacent project with a better first-run experience than Cairn has.** No project found has all of: a written specification, a security model, healing, and operation in sub-250-byte frames. Nothing found has a paper.

### Attempts inside the mesh projects

| Where | What happened | Source |
|---|---|---|
| Meshtastic firmware PR #7854, "introducing Kyber as an optional encryption layer for post quantum protection" (2025-09-04) | Opened with the PR template unfilled, CLA unsigned, closed by its own author the same day, within a minute of the CLA bot's comment. No maintainer comment. | [P] https://github.com/meshtastic/firmware/pull/7854 |
| Meshtastic issue #7028 / discussion #7031, "Zero-Trust Features" (2025-06-13) | Proposal to add Kyber, XMSS and McEliece through another project. Author estimated 100 to 150 bytes of overhead per message. No maintainer engagement on the cryptography. | [P] https://github.com/meshtastic/firmware/discussions/7031 |
| Meshtastic PR #9116, "Add optional Perfect Forward Secrecy for direct messages" (2025-12-29) | Classical triple-DH. Author had one device. Build at "95.8% flash usage" on a T-Beam. Closed by the stale bot twice (2026-03-05, 2026-10-08) without a maintainer review of the cryptography. | [P] https://github.com/meshtastic/firmware/pull/9116 |
| Meshtastic discussion #9528, "Forward Secrecy" (2026-01-26) | Maintainer response quoted below. | [P] https://github.com/meshtastic/firmware/discussions/9528 |
| MeshCore issue #259, "Security issues in encryption!" (2025-05-07) | Open, 93 comments. Quotes below. | [P] https://github.com/meshcore-dev/MeshCore/issues/259 |
| MeshCore PR #1450, "Cryptography overhaul for V2" (ChaCha20-Poly1305), 2026-01-22 | Closed 2026-10-19, not merged. Its author's note on store-now-decrypt-later: meet in person, exchange keys by QR, "Never advertise". | [P] https://github.com/meshcore-dev/MeshCore/pull/1450 |
| MeshCore PR #1677, AEAD plus ephemeral X25519 session keys (2026-02-12) | Still open after nine months. | [P] https://github.com/meshcore-dev/MeshCore/pull/1677 |
| Reticulum discussion #181, "Consider Crystals Kyber..." (2023-01-12, revived 2025) | Maintainer rejects post-quantum for now. Quotes below. | [P] https://github.com/markqvist/Reticulum/discussions/181 |
| Bitchat issues #28, #80, #225 (July 2025) | All closed. #28 was closed as "completed" on 2026-07-10; a user objected on 2026-11-08 that Noise still uses Curve25519 and that a project file mentions "Kyber integration plans". | [P] https://github.com/permissionlesstech/bitchat/issues/28 |

GitHub search of issues and discussions for "quantum" returned zero results in `meshcore-dev/MeshCore` discussions, `markqvist/LXMF` and `markqvist/Reticulum` issues (the Reticulum repository is now a mirror; development happens elsewhere, per its README).

### Hobby repositories (GitHub repository search, 2026-11-21)

| Repository | Stars | What it is | Relevance |
|---|---|---|---|
| `keshavashiya/signet` | 1 | "A post-quantum authenticity layer for off-grid mesh networks", Rust, MIT, alpha. Signs with FN-DSA, **does not encrypt**, and says so. Rides inside Meshtastic, Bluetooth mesh, Reticulum or plain LoRa payloads. Has a documentation site, `cargo run --bin signet -- sim` and a two-node lossy demo. [P] https://github.com/keshavashiya/signet | The closest thing to a peer. Same overlay idea, same language, same 233-byte figure, opposite half of the problem (authenticity, not secrecy), and it already has the one-command demo Cairn lacks (RCA F8). Worth contacting, not competing with. |
| `c0d3craft3r13/zamolxis` | 2 | Android messenger for Reticulum claiming "hybrid post-quantum encryption (X25519 + ML-KEM-768)". Russian-language README with promotional video. [P] https://github.com/c0d3craft3r13/zamolxis | Shows the claim is already being made by app-first projects with no specification. Not analysed here. |
| `TheNotEvan/MLKEM-over-LoRa` | 0 | Two Heltec V3 boards do an ML-KEM plus X25519 handshake over raw LoRa with retransmission of lost fragments, using the author's own ML-KEM. [P] https://github.com/TheNotEvan/MLKEM-over-LoRa | A student-scale demo, but it **has transmitted**, which Cairn has not. |
| `cosechat/cosechat-c` | 1, archived | ML-KEM-512 plus ML-DSA-44 mesh chat library for microcontrollers. [P, API] | Abandoned within four months. |
| `krewdev/meshchain`, `pqhyperfastreticulum/...`, `SURYA20062005/EdgeLock-...`, `karthicksgs-23/pq-lorawan-rekey` | 0 to 1 | Wallets, an "agentic reference implementation" of Reticulum, a secure-element demo, a LoRaWAN simulation. [P, API] | Noise. The second is the kind of project Reticulum's README warning is aimed at (section 3). |
| GhostWire (dev.to posts), Peers (`x0net/peers`, MLS over MeshCore) | not checked | Mentioned in search summaries only. [S] https://dev.to/phantomojo/i-put-ml-kem-768-post-quantum-crypto-in-a-mesh-network-heres-what-broke-1495, https://github.com/x0net/peers | **Not verified.** |

### Papers

One search found no paper on post-quantum key establishment over a LoRa mesh. Nearest: energy cost of ML-KEM over Bluetooth Low Energy (arXiv 2602.18708) [S] https://arxiv.org/html/2602.18708v1; the Comcast Internet-Draft on fragmenting post-quantum objects over low-power links (PPA §5); two LoRaWAN re-keying items (PPA §5). A real literature search (IEEE, ACM, ePrint) was not done. **Treat "no paper exists" as not verified.** A short ePrint or arXiv note from Cairn would probably be the first in the exact niche, which is an opening.

### Verdict on the gap

The gap is real and is narrower than "nobody has thought of this". People in all three mesh communities have asked for it. The asks failed for three reasons that are visible in the threads: no one showed the byte and airtime cost, no one had two radios and a test, and the maintainers do not want handshakes in firmware. Cairn's airtime table and chunk budgets answer the first. Nothing in the repository answers the second.

## 3. What the maintainers said, and whether Cairn can be adopted inside those ecosystems

### Meshtastic

- Maintainer `fifieldt` (MEMBER), 2026-02-04, on forward secrecy: "what impact do you envision for storage usage on nodes (we count bytes for some devices!) and how much additional traffic on the air would it need. They're the main considerations when adding to the firmware." [P] https://github.com/meshtastic/firmware/issues/9527
- Collaborator `jp-bennett`, same thread, named there as "the resident expert for the current encryption code": "For regular channel messages, forward secrecy is probably not going to be feasible on these devices." [P] https://github.com/meshtastic/firmware/discussions/9528
- 2023, contributor `thebentern` on replacing AES-CTR: "We're definitely amenable to implementing some alternative algos, as long as we can use them across platforms and they don't overly strain the lower power MCUs." [P] https://github.com/meshtastic/firmware/issues/2348
- A community voice in 2024 (not a maintainer) gives the view Cairn will meet from experienced users: for a nation-state threat "the Meshtastic node should be presumed insecure, and radio emissions should be used sparingly if at all." [P] https://github.com/meshtastic/firmware/discussions/4027

Integration facts:

- Firmware is GPL-3.0 and requires a signed contributor licence agreement [P] https://raw.githubusercontent.com/meshtastic/firmware/master/CONTRIBUTING.md. Cairn's Apache-2.0 OR MIT code can be linked into GPL-3.0 firmware; the reverse is not possible.
- Modules are compiled in. The documented route is to copy a template module into `src/modules/`, register it in `setupModules()`, and "Rebuild with your new module and install on the device". No runtime plugin system is described [P] https://meshtastic.org/docs/development/device/module-api/
- Flash is the binding limit. A small classical forward-secrecy patch reached 95.8% of flash on one ESP32 board (PR #9116 above). ML-KEM, ML-DSA verification and FrodoKEM will not be accepted into mainline firmware on those boards.
- **There is a route that needs no firmware change.** Port numbers 256 and above are reserved for private applications ("Private applications should use portnums >= 256", `PRIVATE_APP = 256`) [P] https://raw.githubusercontent.com/meshtastic/protobufs/master/meshtastic/portnums.proto, and the official Python client's `sendData` takes bytes and defaults to `portNum=PRIVATE_APP` [P] https://raw.githubusercontent.com/meshtastic/python/master/meshtastic/mesh_interface.py. A program on a phone or computer can therefore hand Cairn frames to a **stock** Meshtastic radio over USB or Bluetooth and receive them on the far side. The radio is a modem; the Cairn state lives on the host.
- Trademark: a third-party product name may not contain the mark ("You may not use any of Meshtastic Trademarks in either the primary or secondary branding"), and domain names with it are not allowed [P] https://meshtastic.org/docs/legal/licensing-and-trademark/. "Cairn for Meshtastic" is not an available name. "Works over Meshtastic radios" as a description needs the attribution line and no implied endorsement.
- The firmware repository itself ships `AGENTS.md` and Claude Code commands [P] https://raw.githubusercontent.com/meshtastic/firmware/master/AGENTS.md, so AI assistance as such is not a barrier there.

### MeshCore

- Founder `ripplebiz` (MEMBER), 2025-05-19, on moving off ECB in stages: "Yes, this is probably the least disruptive way to introduce it. Once things settle down a bit, I'll try introducing this". Eighteen months later the issue is open. [P] https://github.com/meshcore-dev/MeshCore/issues/259
- Contributor `kallanreed`, 2026-03-14: "I disagree with proposal that would bloat the wire protocol and introduce two-way handshakes and other unnecessary overhead. If security is a requirement for your use case, build something at the app layer." and "In person handshakes are fine because it's still out of band of the protocol." [P] same issue. This is not a core-team member, but it is the clearest statement in either project that an overlay with in-person pairing is the acceptable shape.
- Contributor `nextgens`, 2026-03-11, sketching what a real fix needs: space for key exchanges ("ECDH means 32bytes ephemerals but also PQ-proof schemes ~600bytes"), tolerance of loss and reordering through "reed solomon & fountain codes", AEAD, and authenticated key exchange. [P] same issue. This is Cairn's design in outline, written independently by someone in the target community. He is the most likely informed reader.
- PR author `weebl2000`, 2026-02-14, on Signal's ratchet: "I don't think double ratchet is practical, we would need to send a new key every message and rely on strict ordering of messages. With LoRa packet limits and out-of-order delivery it would be a disaster." [P] https://github.com/meshcore-dev/MeshCore/pull/1677. Cairn's skipped-key window and resync frame are the answer; the simulator has to show it.

Integration facts:

- MIT licence, which is why Cairn chose Apache-2.0 OR MIT (`docs/roadmap.md`).
- Contribution rules: no dynamic allocation after setup, "Think embedded", open an issue before anything "impactful" [P] https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/README.md
- There is a payload type for this: `PAYLOAD_TYPE_RAW_CUSTOM`, "Custom packet (raw bytes, custom encryption)", maximum payload 184 bytes [P] https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/docs/packet_format.md. The companion-radio firmware exposes `CMD_SEND_RAW_DATA` to the connected app [P] https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/examples/companion_radio/MyMesh.cpp
- **Limit found in the source:** raw custom packets are sent with `sendDirect` along a supplied path, and the receive path has flood routing commented out ("don't flood route these (yet)"; the companion returns "flood, not supported (yet)") [P] https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/src/Mesh.cpp. A Cairn overlay on stock MeshCore works only where a path is already known. That should be in the carrier profile.
- The frozen specification uses 182 bytes for a MeshCore frame (README) and MeshCore's own document says 184. I did not reconcile the two; someone should, since the conformance tests read that number.
- The security process is weak: no advisories configured, fixes shipped silently [S, one researcher] https://alainx277.com/posts/meshcores-problem-with-security/ (also TLF §2).
- **The community split in April 2026 was partly about undisclosed AI-written code.** The core team's post says of the departing member's apps and tools: "he's kept that _small_ detail a secret - that it's all majority _vibe coded_" and "We have always been wary of AI generated code." [P, one side's account] https://blog.meshcore.io/2026/04/23/the-split. The Hacker News thread reached 285 points [P] https://news.ycombinator.com/item?id=47878117. An AI-written cryptography pull request to MeshCore firmware would land in the middle of this.
- A commenter in that thread says the official client app is closed source. **Not verified.**

### Reticulum / LXMF

- Maintainer, 2025-05-12: "There's a very significant probability that current 'post-quantum cryptography' will be broken way before an actually usable quantum computer arrives. By classical computers." and "it's not even worth looking at seriously for implementation into actual systems until at least a few years down the line." and, of post-quantum security claims, "That **does not curretly exist**. We are at no point where anyone can claim that, without it being marketing BS." He also says a migration path is "basically ready to be dropped in whenever it's *actually* necessary." [P] https://github.com/markqvist/Reticulum/discussions/181
- A community member in the same thread states the overlay option exactly: "You could certainly put PQC stuff _inside of_ Reticulum packets, but at the Reticulum level the *entire network* has to use the same cryptographic primitives". [P] same
- Licence: the "Reticulum License" is MIT text plus two restrictions: no use in systems that "purposefully do harm to human beings", and no use "in the creation of an artificial intelligence, machine learning or language model training dataset" [P] https://raw.githubusercontent.com/markqvist/Reticulum/master/LICENSE. It is not an OSI licence and Cairn's dependency gate (R12) would reject it.
- Contribution: "Patches and code contributions are *generally* only welcomed from developers already known to the community"; issues cannot be filed over the internet; and "**Including material generated using LLMs or other 'AI' programs in Reticulum is, almost without exception, prohibited.**" Unknown contributors using such tools must supply "the *entire*, unaltered session log". [P] https://raw.githubusercontent.com/markqvist/Reticulum/master/Contributing.md
- The README opens with a warning about "entirely LLM-generated fakes of Reticulum implementations" and calls their licence grants void [P] https://raw.githubusercontent.com/markqvist/Reticulum/master/README.md (also RCA, exemplar table).
- The manual's "Brandolini's Reference" chapter gives the community's test for third-party projects: "Can the person whose name is on the work answer for it fully?", and warns "Inventions that change behaviour on a shared network are not features; they are forks of the airwaves." It says the protocol itself is public domain and honest independent implementations are welcome. [P, first 100,000 characters read] https://reticulum.network/manual/brandolinis.html

### Verdict on adoption path

**Cairn must be a separate library plus its own app or command-line tool. It will not be adopted into any of the three firmwares in the foreseeable future,** for different reasons: Meshtastic has no flash and counts bytes; MeshCore's contributors are split and its core team distrusts AI-written code; Reticulum's maintainer rejects post-quantum cryptography for now and closes contribution to unknown developers and to LLM output.

The good news is that all three ecosystems already offer an opaque-payload door that needs no one's permission:

| Carrier | Door | Needs firmware change? | Constraint |
|---|---|---|---|
| Meshtastic | `PRIVATE_APP` port through the client API (USB serial, Bluetooth, TCP) | No | Host device holds all state. Name and branding rules. |
| MeshCore | `PAYLOAD_TYPE_RAW_CUSTOM` through the companion protocol | No | Direct routes only, no flood. |
| Reticulum | An LXMF message or a Reticulum packet carrying Cairn bytes, sent by a program that uses a user-installed Reticulum | No | Do not translate, vendor or port Reticulum code. Expect a cold reception. Leave for last, as `decisions.md` already does. |

This changes what "Phase 3" should mean. See "Build order" at the end.

## 4. The first hundred users

Militaries are out of scope. Estimates of group size are judgment, not data.

| Group | Why they would care | What they need before they can try it | Likely share of first 100 |
|---|---|---|---|
| **Protocol and cryptography people** (the Rosenpass, Signal, Cryspen, RustCrypto, IETF circle; r/crypto; ePrint readers) | A second implementation of the ML-KEM Braid, outside Signal, on a hostile channel, with a ProVerif model. That is interesting to them whether or not a radio is involved. | A short paper or design note, a readable specification with normative references, the model with a one-command reproduction, test vectors another implementation can consume, and a plain statement of what is AI-written and what a human has checked. No hardware. | 10 to 20, but they decide whether anyone else trusts it |
| **Rust embedded developers** (r/rust, This Week in Rust, embedded Rust Matrix rooms) | `no_std`, `forbid(unsafe_code)`, a flash-erasure store, a chunker. Reusable parts. | `cargo test` that works from a clean clone, a runnable example, published rustdoc, crates with metadata. No hardware. | 20 to 30 |
| **Mesh tinkerers who already own radios** (Meshtastic, MeshCore, Reticulum users; r/meshtastic; mesh Discords) | "Encrypted properly" is a recurring ask in all three trackers (section 2). | **A command-line tool that talks to two stock radios they already own**, on Linux, macOS and a Raspberry Pi, with a five-minute guide. Then an Android app. They will not flash custom firmware for a messaging experiment, and most will not build from source. | 30 to 40 |
| **Privacy enthusiasts without radios** (Privacy Guides forum, r/privacy, the SimpleX and Briar audience) | Post-quantum, no server, in-person verification. | An internet carrier and an app. Without both, nothing. They also expect an audit before they will say a good word in public. | 10 to 20, later |
| **Preppers and off-grid groups** | Private family or group channels when networks are down. | An app, groups, and a hardware shopping list. They are the largest market and the last to arrive: they buy finished things, usually after a YouTube video. | Near zero in the first 100 |
| **Emergency communications (ARES, RACES, AREDN)** | Little. Encrypted content is not permitted on United States amateur allocations (TLF §7), and these groups operate under amateur licences. | Not a target. Authenticity without secrecy (what `signet` does) is what they can use. Say so in the FAQ so nobody wastes time. | 0 |
| **Journalists and NGOs** | The real need. | An audit, an app a non-technical person can use, and a support organisation. Recruiting them before an audit would be irresponsible; the README already says do not rely on this. Their funders (OTF and similar) are the route, not the users themselves. | 0 until audited |

So the first hundred are developers and tinkerers. What they need, in order: something to run with no hardware (simulator demo), then something to run with hardware they already have (host bridge to stock radios), then an app.

## 5. Positioning

**Two sentences.**

> Cairn is an open specification and Rust `no_std` library for end-to-end encrypted messaging between people who have met in person, built for links that carry about 200 bytes at a time: it carries the hybrid post-quantum re-keying that Signal designed for the internet across a lossy LoRa mesh in authenticated, erasure-coded chunks, and it runs on top of existing mesh radios without changing their firmware. It is an unaudited research implementation written largely by AI agents under one person's direction, it has not yet run on a radio, and it is published to be broken.

The second sentence is not modesty. It is the only version of the story that survives the first hostile reader, and section 3 shows the mesh communities are primed to look for exactly what it discloses.

**Three things Cairn must not claim.**

1. **An unqualified security adjective.** Not "quantum-safe", "quantum-proof", "secure" or "Signal-grade". The approved wording is already in the threat model: hybrid classical and post-quantum key establishment, believed secure against known quantum attacks, unaudited (RCA F24; TLF "must-not-claim list"). Cairn follows the Braid specification text; it is not Signal's implementation and has none of its review.
2. **"Reviewed", "independent", "verified" or "proven" for work that only AI sessions have checked.** The ProVerif result is a bounded symbolic argument about the specification. No human cryptographer has reviewed anything (RCA F4, F5). The Reticulum maintainer's phrase for unbacked post-quantum claims is "marketing BS", and that is the reception to expect.
3. **That it works with, for or inside Meshtastic, MeshCore or Reticulum, or that it hides who is talking.** Until two radios have exchanged a frame the honest phrase is "designed to be carried by". None of the three projects has endorsed it, one forbids its name in product branding, and the radio layer reveals who transmits and when (threat model).

**Five absences that make it look like a toy to this audience.**

1. **It has never run on a radio.** This is the audience's first and only test. A student repository with zero stars has passed it (section 2).
2. **No app, and not even a command-line chat.** The mesh audience uses phone apps; the developer audience wants one command.
3. **No way to try it without buying hardware, and no way to reach a contact who is not in radio range.** An internet carrier with remote pairing. Bitchat's reach came from needing no hardware.
4. **No human review.** Not necessarily a full audit at first: a named cryptographer's design review of the specification would change the conversation. A full audit is the price of the journalist and NGO audience.
5. **No groups.** Mesh use is channel-first. Pairwise-only messaging reads as a demo to people whose daily use is a shared channel. The design's sender-key groups (small, no healing, stated limits) are enough if the limits are stated.

Multi-device is deliberately not on this list. Sessions are per device by design, the audience is used to one radio per person, and Signal took years to get it right. Say "one device per identity for now" and move on.

## 6. Naming

**From my own knowledge, not checked against any registry, so every line here is unverified.**

"Cairn" is a crowded name. Uses I am aware of: a tabletop role-playing game; a 2025-2026 climbing video game; the French academic publishing portal Cairn.info; Cairn Energy (now Capricorn Energy); and several small software projects across package registries over the years. It is one letter from **Cairo**, which is both the widely used graphics library and the StarkNet smart-contract language, so search results, autocorrect and spoken mentions will collide constantly. A short common English noun is very likely taken on crates.io, npm and PyPI, and `cairn-*` crate names may be partly taken. I expect search-engine findability for "cairn messaging" or "cairn protocol" to be poor.

"PQP" has its own problems: it reads as a typo of PGP or of Apple's PQ3, it says nothing, and in Brazilian Portuguese it is a common abbreviation of a vulgar expletive, which matters for a project that wants international users.

The Hacker News thread for a post-quantum messenger called "Qt" (2026-10-11) is a small case study: the only substantive comments were about the name collision, including "People please google your project name before naming it" [P] https://news.ycombinator.com/item?id=50049425.

A name check before going public should cover, for the final name and for obvious misspellings:

1. crates.io (the bare name and every `name-*` crate planned), npm, PyPI, Maven Central, pub.dev, and the F-Droid and Google Play and Apple app listings.
2. GitHub and Codeberg organisation and repository names; whether the organisation name is free.
3. Domains (`.org`, `.dev`, `.chat`, `.im`) and the handles on Mastodon, Bluesky, Matrix and Reddit.
4. Trademarks in classes 9, 38 and 42 at USPTO, EUIPO and WIPO Global Brand Database.
5. Search-engine results for the name with "messenger", "protocol", "LoRa", "mesh", "encryption" and "crypto" (the last to catch cryptocurrency tokens, which poison a security project's search results).
6. Collisions inside the target communities: existing Meshtastic or MeshCore apps, Reticulum programs, IETF drafts and protocol names.
7. Meaning and slang in at least Spanish, Portuguese, German, French, Russian, Mandarin and Hindi.
8. The Meshtastic trademark rules above, which forbid their mark in a product name or domain.
9. Pronounceability over a voice radio, since this audience says product names out loud on air.

Decide the name before the repository is public. Renaming a public repository breaks every inbound link and splits the search history. Reserve the crate names the same day.

## What I could not verify

- Briar, Cwtch, Berty, goTenna, Wire and Threema post-quantum status beyond the lines above (one search each; no primary documents read).
- Session, Threema and Briar licences; whether Rosenpass has had a third-party audit; whether the MeshCore official app is closed source.
- Whether Meshtastic's client API imposes rate limits or size limits on `PRIVATE_APP` payloads below the 233 bytes the specification assumes, and what the direct-message encryption overhead does to that number. Not tested; nothing was transmitted.
- The 182 versus 184 byte MeshCore payload figure.
- Academic literature on post-quantum LoRa mesh messaging (one web search only).
- GhostWire and Peers (search summaries only).
- Any community sentiment on Discord servers, where most Meshtastic and MeshCore development talk happens. Discord was not read.
- Everything in section 6.

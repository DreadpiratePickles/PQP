# What makes a cryptography or protocol project take off, and what gets one dismissed

Researched 2026-11-21. **Every external URL in this note was retrieved on 2026-11-21.** Tags: **[P]** primary (the thread, repository, policy or blog itself, read directly), **[S]** secondary (search-result summary or third-party article). "Not verified" means I looked and could not confirm, or did not look. Hacker News points and comment counts are from the Algolia HN API on 2026-11-21; star counts are GitHub REST API values on the same day.

Companion notes: `landscape.md` (same folder) for the ecosystem and the maintainers' statements; `repo_completeness_audit.md` (same folder, cited as **RCA Fn**) for the 29 repository findings; `research_notes/Quantum safe LoRa messaging/threats_law_funding.md` §9 (cited as **TLF §9**) for audit prices and funder detail as of 2026-11-17. This note extends them and does not repeat them.

The project name was not sent to any outside service.

## 1. Case studies

### What the numbers say first

| Project | First notable HN thread | Best HN thread | Stars now | Age |
|---|---|---|---|---|
| Rosenpass | 285 points, 80 comments, 2023-02-28 https://news.ycombinator.com/item?id=34969760 | same | 1,452 | 3.7 years |
| SimpleX | Show HN for v1: **8 points**, 2022-01-12 https://news.ycombinator.com/item?id=29913096 | 26 points (2026-03) | 19,737 | 6.9 years |
| Reticulum | 95 points, 2022-03-31 https://news.ycombinator.com/item?id=30870187 | 349 points, 2026-01-19 https://news.ycombinator.com/item?id=46686273 | 7,759 | 8.6 years |
| Meshtastic | 329 points, 2021-01-31 https://news.ycombinator.com/item?id=25981327 | 524 points, 2026-05-08 https://news.ycombinator.com/item?id=48061566 | 8,618 (firmware) | 6.8 years |
| MeshCore | 101 points, 2025-04-15 https://news.ycombinator.com/item?id=43693406 | 285 points, for its team split, 2026-04-23 https://news.ycombinator.com/item?id=47878117 | 4,109 | 1.8 years |
| iroh | 268 points, 2025-06-25 https://news.ycombinator.com/item?id=44379173 | 1,398 points for 1.0, 2026-06-15 https://news.ycombinator.com/item?id=48542480 | 13,067 | 4.7 years |
| age | **1 to 4 points** on four submissions, 2019-2020 (for example https://news.ycombinator.com/item?id=21185288) | none found above 4 | 24,403 | 7.5 years |
| WireGuard | not searched | 982 points, "WireGuard is now in Linus' tree", 2020-01-29 https://news.ycombinator.com/item?id=22176032 | n/a | about 10 years |
| Noise | 243 points, 2017-01-15 https://news.ycombinator.com/item?id=13404292 | same | n/a (a specification) | about 10 years |
| Bitchat | 795 points, 424 comments, 2025-07-07 https://news.ycombinator.com/item?id=44485342 | same | 37,195 | 1.4 years |

Two things follow. **A Hacker News launch is neither necessary nor sufficient.** The two projects with the most stars that are not attached to a celebrity (age and SimpleX) both had launch threads that sank. And **time is the main ingredient**: apart from Bitchat and MeshCore, every project here took four to ten years.

### Rosenpass: the nearest model

- Launched with four things on day one: a whitepaper, a Rust implementation, a ProVerif analysis in the repository, and a named funder (RCA exemplar table; `protocol_prior_art.md` §3). Funded by NLnet's NGI Assure from 2022-08, before launch [S] https://nlnet.nl/project/Rosenpass/; a later Sovereign Tech Fund investment of EUR 269,000 for 2024-2025 is reported [S] https://community.ngi.eu/posts_d/announcements/congratulations-rosenpass.html
- Announced on NIST's pqc-forum as well as to the press [S] https://groups.google.com/a/list.nist.gov/g/pqc-forum/c/bY2jwmvzfqk
- The HN title was "formally verified post-quantum WireGuard". The top comments show what that phrase buys and costs [P] https://news.ycombinator.com/item?id=34969760:
  - "Why not just use PresharedKey in Wireguard?" (the "why does this exist" question)
  - "Does formal verification protect against buffer overflows? (it's a serious question)"
  - A quote of the README's own hedge, "We are working on a cryptographic proof of security, but we already provide a symbolic analysis", followed by doubt about what "prove" means.
  - "How does this compare to the work done by the Netherlands group ... and the Kudelski group" (prior art, with links).
- Outcome: modest stars, but integrated into NetBird [S] https://netbird.io/knowledge-hub/how-we-integrated-rosenpass and packaged by Arch, NixOS and FreeBSD [S] https://wiki.archlinux.org/title/Rosenpass. **Its adoption came from being embeddable in something people already ran, not from end users.**
- Lesson for Cairn: the same four artefacts, the same honest hedge about symbolic versus computational proof, and a ready answer to the three questions above ("why not Meshtastic's built-in direct-message encryption", "what does the model not cover", "how does this differ from Signal's SPQR and from PR #1677 in MeshCore").

### SimpleX: shipping and audits, not launches

- v1 Show HN: 8 points. It reached 19,700 stars by releasing continuously, shipping apps on every platform, and buying credibility: Trail of Bits implementation review (2022) and design review (July 2024), both published with findings [P] https://simplex.chat/blog/20241014-simplex-network-v6-1-security-review-better-calls-user-experience.html. The audit logo is on the README (RCA exemplar table).
- It was first to ship a post-quantum ratchet outside Signal and Apple (2024-03), and said plainly that the design had no formal verification yet (`protocol_prior_art.md` §4).
- It also shows the reputational tail of a privacy tool: the best-known press about it in 2024 was Wired's "Neo-Nazis head to encrypted SimpleX Chat app" [P, thread] https://news.ycombinator.com/item?id=41753116. A project aimed at preppers and off-grid groups should expect a version of this and decide its answer in advance.

### Reticulum: a manual, a decade, and one person

- 95 points in 2022, 349 in 2026. Ten years of work by one maintainer; the manual is the product (website, PDF, EPUB; RCA exemplar table). It says of itself that it needs independent review (TLF §2).
- Its users arrived through third-party apps, not the stack: MeshChat (1,330 stars), Sideband (1,924), and Columba, a native Android app that reached 1,312 stars in thirteen months and 135 points on HN [P] https://news.ycombinator.com/item?id=47327473 (stars: GitHub API).
- Lesson: a protocol library gets users when someone builds the app. If nobody else will, the project has to.

### Meshtastic and MeshCore: works on a radio beats everything

- MeshCore went from nothing to 4,109 stars in 22 months while using AES-128-ECB with a two-byte MAC, with an issue titled "Security issues in encryption!" open for 18 months (`landscape.md` §2). The audience forgave the cryptography because the routing worked better on their radios.
- Both spread through hardware vendors and YouTube. A third-party tracker lists one MeshCore-focused channel at 161,000 subscribers [S, may be stale] https://sponsorradar.com/brands/meshcore. That channel's owner is the person the MeshCore core team split from in April 2026 (`landscape.md` §3), so the YouTube route into MeshCore now runs through a dispute.
- An overview post, "I'm Getting into Mesh Networks (Meshtastic, MeshCore, and Reticulum)", reached 377 points [P] https://news.ycombinator.com/item?id=48299638. 2026 is a high point of general interest in this hobby.
- What this audience says about itself, from the split thread: "most of the chatter seems to be around people who just want to send Hello World type texts back and forth" and, from an engineer who tried to contribute tests to MeshCore, "They don't even have automated tests and ignore attempts to add them." [P] https://news.ycombinator.com/item?id=47878117
- Security handling is noticed and remembered. A researcher praised Meshtastic's advisory process and wrote of MeshCore, "I cannot recommend using MeshCore for private or sensitive communication", because fixes were silent [S, one author] https://alainx277.com/posts/meshcores-problem-with-security/

### iroh: examples and a 1.0

- 1,398 points for the 1.0 announcement after four years. The README has `cargo add` and a complete working example inline; there is a separate examples repository; and an explicit AI policy (RCA exemplar table; policy text in section 2).
- Lesson: a library's front page is its example. Cairn has none (RCA F8).

### age: small scope, a specification, an author people trust

- Four HN submissions in 2019-2020 got between 1 and 4 points. It has 24,403 stars. The design was a public Google Doc first [P] https://docs.google.com/document/d/11yHom20CrsuX8KQJXBBw04s80Unjv8zCg_A7sPAX_9Y/mobilebasic, then a specification at a stable URL that is the first line of every file.
- It took criticism in public and answered it on the mailing list, including the long-running complaint that it does not authenticate senders: the author's reply was to restate the scope, not widen it [P] https://groups.google.com/g/age-dev/c/r-gwwcN3L-0
- The specification now lives under the C2SP community project with shared test vectors (from my knowledge; **not verified** this session).
- Lesson: say what it is not for, keep the format small enough to re-implement in a weekend, and publish vectors so that others do. Second implementations are what made age a format instead of a tool. Cairn's conformance suite that parses constants out of the specification is the right raw material; it needs to be exported as language-neutral vectors (the roadmap already says "test vectors in JSON").

### WireGuard and Noise: papers, then one very large adopter

- WireGuard's biggest moment was the kernel merge, about four years after it appeared; an academic paper and formal analysis preceded that, and the "favourable early review from Linus Torvalds" is reported by a secondary source [S] https://www.wikiwand.com/en/WireGuard. The NDSS 2017 paper and the symbolic proofs are from my knowledge; **not verified** this session.
- Noise has no implementation of its own. It is a specification with named patterns that others (WhatsApp, WireGuard, Lightning, and since July 2025 Bitchat) adopted. That list is from my knowledge and **not verified**, except Bitchat [P] https://raw.githubusercontent.com/permissionlesstech/bitchat/main/README.md
- Lesson: for a protocol, the unit of adoption is another project choosing to embed it. Design the artefacts for the embedder.

### Bitchat: reach without credibility, then a partial recovery

- 795 points and 424 comments in a day; 37,195 stars; celebrity author; needs no hardware. Top HN comments were about the idea, not the cryptography [P] https://news.ycombinator.com/item?id=44485342
- Within 48 hours a researcher showed that contact verification could be bypassed and suspected the code was AI-written; his post is titled "agentic insecurity vibes on Bitchat" [P, URL from TechCrunch] https://www.supernetworks.org/pages/blog/agentic-insecurity-vibes-on-bitchat. The "not received external security review" warning was added **after** launch. The researcher's reply: "I'd argue it has received external security review, and it's not looking good." and "Security is a great feature to have for going viral." [P] https://techcrunch.com/2025/07/09/jack-dorsey-says-his-secure-new-bitchat-app-has-not-been-tested-for-security
- Trail of Bits wrote the measured version: the flaws were "fundamental design flaws that compromise the core security promises of an encrypted messaging app"; what was done right was open source, prominent warnings, a patch within about four hours, and moving to Noise instead of defending a home-made handshake; and "Users should absolutely not rely on Bitchat for sensitive communications in its current state." [P] https://blog.trailofbits.com/2025/07/18/building-secure-messaging-is-hard-a-nuanced-take-on-the-bitchat-security-debate/
- It survived. Later threads ("Bitchat for Gaza", 517 points; a government takedown order, 543 points) are about use, not flaws [P] https://news.ycombinator.com/item?id=45929358, https://news.ycombinator.com/item?id=49036433
- Lesson: the word "secure" in a launch is what was punished. The disclaimers and the fast, non-defensive response are what was credited. Cairn already has the disclaimer and has no celebrity to carry it past a bad first impression.

### Launches that were dismissed or ridiculed

| Case | What happened | What it was punished for | Source |
|---|---|---|---|
| **Converso** (2023) | Marketed as more private than Signal. A researcher's post, "Testing a new encrypted messaging app's extraordinary claims", found the keys and messages exposed. The company removed its claims and pulled the app. | Extraordinary claims, closed source, comparison with Signal. | [P] https://crnkovic.dev/testing-converso/, [S] https://www.theregister.com/2023/05/17/converso_e2ee_app/ |
| **XChat** (2025) | Matthew Green: keys stored with the provider behind a short PIN is "a pretty game-over type of vulnerability"; no forward secrecy; "until it gets a full audit by someone reputable, I would not trust this any more than I trust current unencrypted DMs." | Calling something end-to-end encrypted without forward secrecy or an audit. | [P] https://blog.cryptographyengineering.com/2025/06/09/a-bit-more-on-twitter-xs-new-encrypted-messaging/ (quotes via search summary and TechCrunch [S]) |
| **Cloudflare's "serverless, post-quantum Matrix homeserver"** (2026-01-27) | A company blog post claimed a working implementation. The debunking thread reached 579 points. The code had "TODO: Validate PDU signature" style gaps; after the thread the author's next commit removed the TODO comments. The README was later changed to say it was built with an AI coding tool and is an "example prototype". Matrix.org published a response. | Present-tense claims for unbuilt things; "post-quantum" in the title; undisclosed AI authorship; cleaning up evidence instead of fixing it. | [P] https://news.ycombinator.com/item?id=46781516, https://matrix.org/blog/2026/01/28/matrix-on-cloudflare-workers/; [S] https://www.infoq.com/news/2026/02/cloudflare-matrix-homeserver-ai |
| **rscrypto** Show HN (2026-06-03) | A pure-Rust cryptography crate with benchmark claims. The designer of Rosenpass asked eight questions, then posted a signed advisory against using it. | See the quotes in section 2. | [P] https://news.ycombinator.com/item?id=48386343 |
| **"Qt" post-quantum messenger core** (2026-10-11) | 14 points. The substantive comments were about the name colliding with the GUI framework. | The name. | [P] https://news.ycombinator.com/item?id=50049425 |
| **The long tail** | PhantomChat (3 points, 0 comments), Quldra (2 points), Ouroboros "post-quantum P2P messenger with zero servers" (1 point), Coldwire (1 point), all 2025-2026. | Nothing. They were ignored. | [P] HN Algolia search for "post-quantum messenger", for example https://news.ycombinator.com/item?id=47263869 |

**The base rate matters more than the horror stories.** A new post-quantum messenger posted to Hacker News in 2026 gets one to three points and no comments. Ridicule is the outcome for projects that already have attention and overclaim. The likely failure for Cairn is silence, and the defence against silence is a concrete, checkable, slightly surprising artefact (two radios, measured airtime, a chunked Braid epoch completing at 40% loss) and an author who is present in the thread.

The standing checklist cryptographers apply to messengers, from a widely read practitioner blog: open source; end-to-end only, with any plaintext fallback an automatic failure; how you encrypt and manage keys; "I Will Heavily Scrutinize Your Group Messaging Protocols"; and an audit by a cryptography firm at least yearly [P] https://soatok.blog/2024/07/31/what-does-it-mean-to-be-a-signal-competitor/. Cairn should not present itself as a Signal competitor at all, which sidesteps most of that list; the README already declines the comparison.

## 2. The climate around AI-written code in security projects

### Where policy stands

- A 2026 study of 1,000 popular GitHub repositories found 118 with an AI policy: 78% allow AI-assisted contributions, 22% discourage them, 51% require disclosure, 74% require a human in the loop (Hora and Robbes, "AI Policy, Disclosure, and Human in the Loop") [P, abstract] https://arxiv.org/abs/2605.16706. A maintained list of policies: [S] https://github.com/melissawm/open-source-ai-contribution-policies
- **LLVM** adopted a "human in the loop" policy in January 2026 after nuisance contributions [S] https://www.devclass.com/ai-ml/2026/01/21/llvm-project-adopts-human-in-the-loop-policy-following-ai-driven-nuisance-contributions/4079585
- **NLnet Labs** (the DNS and routing software organisation, not the NLnet grant foundation): "We do not accept LLM-generated contributions." [S, snippet] https://igor.nlnetlabs.nl/llm-policy/
- **EFF**: contributors must "understand the code they submit to us"; "comments and documentation be authored by a human"; disclosure requested; "We do not completely outright ban LLMs." [P] https://www.eff.org/deeplinks/2026/02/effs-policy-llm-assisted-contributions-our-open-source-projects
- **iroh**: every pull request must follow an issue with "prior human discussion"; "Excessive AI-looking prose will not be allowed"; "You are responsible for everything you submit, regardless of how it was produced. You must be able to explain your motivation for every change". [P] https://raw.githubusercontent.com/n0-computer/iroh/main/AI_POLICY.md
- **Reticulum**: "Including material generated using LLMs or other 'AI' programs in Reticulum is, almost without exception, prohibited." Disclosure is "mandatory" and takes the form of a header naming "the framework, exact model used and reviewer". Unknown contributors must provide "the *entire*, unaltered session log". [P] https://raw.githubusercontent.com/markqvist/Reticulum/master/Contributing.md
- **Meshtastic firmware** ships agent instruction files and an MCP test harness [P] https://raw.githubusercontent.com/meshtastic/firmware/master/AGENTS.md. **MeshCore**'s core team: "We have always been wary of AI generated code." [P] https://blog.meshcore.io/2026/04/23/the-split
- A panel at the OpenSSL Conference 2026 is reported under the headline "AI in Open-Source Cryptography: Auditor, Not Author" [S, not read] https://cybermagazine.com/news/ai-in-open-source-cryptography-auditor-not-author
- Whether the NLnet grant foundation has a written generative-AI policy for proposals and funded work: I believe it does, but the page returned empty. **Not verified. Check before applying**, because a project whose code is largely AI-written must know the funder's position first.

So the general open-source position is "allowed, disclosed, with a human who answers for it". The cryptography position is stricter, and in two of Cairn's three target communities it is hostile.

### What cryptographers actually object to

The clearest recent statement is from Karolin Varner, who designed Rosenpass, advising against an AI-assisted Rust cryptography crate on 2026-06-04 [P] https://news.ycombinator.com/item?id=48386343 (comment 48394475). Her reasons, verbatim:

- "Lack of third-party reviews/existing review processes"
- "Somewhat evasive/defensive answers about LLM usage in this thread"
- "if it's pre-v1 and thus not yet at quality, don't advertise it for use. This is cryptography."
- "Publishing this and then forcing everyone else to review this is extracting free labor from cryptographers. Code duplication in the code base extracts extra labor from cryptographers checking this. It's simply not good neighborly behavior."
- "Given that this code is partially LLM-generated, I am dubious about whether every line of the code that is claimed to be constant-time secure is actually so."

And the questions she asked first, which are the questions Cairn will be asked [P] same thread, comment 48387427: "What motivated you to write the library? Why not contribute to existing rust crypto libraries instead? How is the work financed? What peer review strategy are you following with the library? Who else but yourself has verified this code?" Another commenter: "The readme has strong LLM smells. Was the code written by an LLM as well? What is your experience with cryptographic engineering ...? Are the primitives tested against Wycheproof vectors".

Note what is and is not on that list. AI use by itself is not the charge. The charges are **evasiveness about it, asking to be used before being reviewed, and asking reviewers to do unpaid work on a large body of machine-written code.**

The other patterns that were punished: hiding it (MeshCore: "kept that small detail a secret"; Cloudflare: disclosed only after the thread), removing the evidence (Cloudflare's TODO-deleting commit; the Reticulum manual cites a project with "a commit hook that blocks attribution of machine generation" [P] https://reticulum.network/manual/brandolinis.html), and a name on the work who cannot explain it (Reticulum's test: "Can the person whose name is on the work answer for it fully?").

A counter-example in the same niche: Krypteia, a pure-Rust post-quantum library announced on the Rust users forum, whose announcement states it is AI-assisted, written largely with Claude, "unaudited, pre-1.0, not production-ready", and that its origin makes a quick approval review risky [S, summary of the post] https://users.rust-lang.org/t/krypteia-0-1-pure-rust-post-quantum-classical-cryptography-side-channel-hardened-pre-1-0-unaudited/140966. How it was received: **not verified.**

### What good disclosure looks like for this project

Derived from the above. Each item answers a specific objection that was actually made.

1. **Say it first, in the README, in plain words.** A "How this was built" section: which parts were written by AI agents, which models, under whose direction, and over what period. RCA F4 and F6 already recommend this. Do it before anyone asks; every punished case disclosed after being caught.
2. **Say what the human has and has not read.** The repository currently records that the owner has not read the frozen specification (RCA F5). This is the one item that disclosure cannot fix. The owner has to read the specification and the threat model and be able to explain every design decision in a comment thread without a tool. Until then the honest status of the project is "nobody answers for this", and it should not be public.
3. **Never use "reviewed", "independent" or "verifier" for a second AI session.** Say "checked by a separate automated session". Reserve "reviewed" for a named human (RCA F4).
4. **Keep the provenance, do not launder it.** Keep the `Co-Authored-By` trailers, or state clearly in the README that a squashed history replaced one that carried them and that the original is retained. The option in RCA F6 of a fresh history is acceptable only with that statement; a clean human-looking history with no statement is the Prns pattern the Reticulum manual describes.
5. **Offer the audit trail.** The project keeps session logs, plans and decision records. Publishing a curated `process/` folder (RCA F12) turns the largest liability into evidence: this is what Reticulum's policy demands from an unknown contributor, and no other AI-assisted cryptography project found here offers it.
6. **Lead with the mechanical checks, because they do not depend on trusting the author.** Known-answer tests against published vectors with source URL and hash; conformance tests that read constants from the specification; the ProVerif model with expected results and deliberate-failure controls; `forbid(unsafe_code)`; the licence and advisory gate. Then say what they do not show (side channels, the unmodelled parts, the bounded sessions).
7. **Do not ask for free review of a large surface.** Pay for it or get it funded (section 4), and make it cheap: a specification short enough to read in an evening, a model that runs with one command, and a statement of exactly which two or three questions the author most wants attacked. Asking "please review my 14,000 lines" is the "extracting free labor" complaint.
8. **Do not ask anyone to use it.** "Do not rely on this yet" stays at the top. Varner's objection was to a README that "does beg users to employ this library" while calling itself pre-1.0.
9. **Human-written prose where humans will read it.** The README, the announcement post, issue replies and the paper should be written by the owner. Two policies above require this of contributors (EFF, iroh), and "LLM smells" in a README was the first thing a reader raised about rscrypto.
10. **Disclose the two riskiest specifics by name:** the vendored FrodoKEM code path that was rewritten in this repository (RCA F11), and the dependence on a 0.0.x release of `libcrux-ml-kem` (RCA F10). A reader who finds either without being told will stop reading.
11. **State an AI policy for incoming contributions** (RCA F18): allowed, disclosed, the contributor must be able to explain every change, protected files excepted.

What disclosure will not do: it will not make the Reticulum community or MeshCore's core team receptive. Plan for those two to be the last audiences, approached with a working overlay and a human who can answer questions, not with a pull request.

## 3. What credible projects have on day one

| Artefact | Who had it at launch | Cairn today | Gap |
|---|---|---|---|
| Paper or whitepaper | Rosenpass (whitepaper in the repository), WireGuard, Noise (the specification is the paper), Signal (blog plus specification plus ePrint) | A design draft marked stale (RCA "candour" item 8) | A 6 to 10 page design note: problem, threat model, protocol, airtime budget, model results and limits, related work (Signal Braid, Rosenpass, PQNoise, the Comcast fragmentation draft, MeshCore #259). Post to IACR ePrint or arXiv cs.CR. |
| Specification at a stable URL | age (`age-encryption.org/v1`), Noise, Signal, Rosenpass | Byte-level specification, hash-pinned, in the repository; cites internal notes for sizes and records a failed fetch (RCA F15); owner has not read it (RCA F5) | Normative references, anchors, a rendered page. A stable URL can wait for the name. |
| Formal model with one-command reproduction | Rosenpass (`nix build .#proof-proverif`), Signal SPQR (ProVerif plus hax/F* in CI [P] https://signal.org/blog/spqr/) | `make model`, expected-results file, false-on-purpose controls. This is ahead of most launches. | Runs only where ProVerif is installed through opam. Provide a container or Nix recipe so a reviewer runs it in one line. |
| Test vectors | age (C2SP, not verified), Noise, every NIST scheme | Known-answer tests for primitives; protocol-level JSON vectors planned in Phase 1, not present | Protocol vectors: pairing transcript, message frames, one ratchet step, one Braid epoch with chunks. This is what lets a second implementation exist. |
| Interoperability target | WireGuard (kernel and userspace), age (Go and Rust), MLS (interop events) | None | Realistic first target: Cairn frames crossing a **stock** Meshtastic radio pair through the client API (`landscape.md` §3). A second implementation is a later goal; vectors make it possible. |
| Reproducible demonstration | iroh (inline example), Rosenpass (quick-start), `signet` (`cargo run -- demo --loss 30`, `landscape.md` §2) | None; `make accept` exits 1 (RCA F8) | One command: two parties across the simulator at 20% and 40% loss, a ratchet step, a Braid epoch, printed frame sizes and airtime. Recorded as a terminal cast. |
| Security policy | libsignal, rustls, Reticulum, Meshtastic (RCA exemplar table) | None (RCA F14) | `SECURITY.md` with GitHub private vulnerability reporting. |
| Audit, or an audit plan with a funder | SimpleX (audit logo on README), rustls (`audit/` directory), Rosenpass (funder named, symbolic analysis, proof "in progress") | "Phase 5: external audit", no plan | A dated plan: what will be reviewed first (specification and model, not code), by whom it will be sought, and how it is funded (section 4). |
| A person and a place | All of them (RCA F20) | A pseudonymous handle and no venue | Named maintainer or a stable pseudonym with a contact, and Discussions or a Matrix room. |
| A release | All of them | Version 0.0.0, no tag (RCA F16) | `0.1.0-alpha.1` tag at publication. |

Cairn is unusually strong on the middle rows (specification, model, tests that read the specification) and has nothing on the rows a visitor meets first (demonstration, paper, person, release). RCA reaches the same conclusion from inside the repository.

## 4. Audit plan and funding routes

TLF §9 has the detail as of 2026-11-17, including audit price points (OSTIF examples of USD 71,000 to 74,000 per engagement). What follows is rechecked or new.

| Funder | What it funds | Amount | Cycle | Eligibility and fit | Source |
|---|---|---|---|---|---|
| **NLnet, Restack fund** (Open Internet Stack) | "core internet infrastructure", "alternatives to closed online technologies", "full stack security ... and trust enhancing technologies". Results under a recognised free licence. | EUR 5,000 to 50,000, scalable for "proven potential". Fund total EUR 7 million through 2030. | **Next deadline 2027-01-03, 12:00 CET.** A deadline on the 3rd of every odd month. | Individuals may apply. A messaging protocol or post-quantum library is not named; plausible fit. AI projects are out of scope (the fund's topic, not a rule about how code is written). NLnet's own policy on AI-written deliverables: **not verified**. | [P] https://nlnet.nl/restack/, https://nlnet.nl/funding.html |
| **NLnet support services** | Funded projects get "practical help ... ranging from accessibility scans and security audits to reproducible packaging". Under NGI Zero the security audits were done by Radically Open Security; Servo, Fractal, Peergos and Galene published theirs. | Included with a grant | With the grant | Whether Restack uses the same audit partner and what depth a cryptographic protocol would get: **not verified**. The published examples are code audits and penetration tests, not cryptographic design reviews. | [P] https://nlnet.nl/restack/; [S] https://nlnet.nl/NGI0/review/, https://servo.org/blog/2025/02/26/servo-security-report/ |
| **OTF Security Lab** | "early design reviews, cryptographic design reviews, and code reviews"; "projects that are not receiving OTF support but are otherwise relevant to internet freedom may apply for an audit". | Free to the project | Rolling; whether it is accepting requests now is not stated | OTF's federal funding was terminated in March 2025, OTF sued, and a judge is reported to have found the termination unlawful; FY2026 status of OTF's own line is unclear. **Capacity in 2026-2027: not verified.** Requires a credible internet-freedom use, which Cairn gets from the internet carrier and shutdown-resilience story, not from hobby radio. | [P] https://docs.opentech.fund/otf-application-guidebook/our-labs/security-lab; [S] https://news.bgov.com/federal-contracting/open-technology-prevails-in-grant-dispute-with-us-media-agency |
| **Sovereign Tech Fund** (Sovereign Tech Agency) | Open digital base technologies. Six criteria: "Prevalence, Relevance, Vulnerability, Public Interest, Activities, and Expertise". | Minimum EUR 50,000 per contract | Applications open; first response about 10 weeks; about 6 months to contract | Not a fit now: "Prevalence" comes first and Cairn has no users. Rosenpass received it in its second year. A route for year two or three. | [P] https://sovereign.tech/news/new-proposals-criteria-process-timeline (2024-06-17), https://sovereign.tech/programs/fund |
| **OSTIF** | Scopes the audit, runs a bidding process among audit firms, manages it, publishes the report. Says initial audits cost roughly USD 30,000 to 200,000 and that it has "helped many projects raise funds and source sponsors to cover the entire costs or to split them". | Brokered; the project or a sponsor pays | Contact any time | Useful once there is something worth a paid audit and a sponsor to approach. Not a source of money by itself. | [P] https://ostif.org/get-an-audit/ |
| **ARDC** | Amateur-radio digital communications research and development | Not published | Four deadlines a year (TLF §9) | Needs a non-profit applicant or fiscal sponsor. Awkward fit: encrypted content is not permitted on amateur allocations. | TLF §9 |
| **Prototype Fund, Mozilla, others** | Not researched | | | **Not verified** | |

### A sequenced audit plan that fits the project's state

1. **Now, unfunded:** the owner reads the specification and the threat model and ratifies or reverses them (RCA F5). No outside reviewer should be asked to read what the author has not.
2. **Before or at publication:** write the design note; ask two or three named people for comments on the **design**, privately and specifically (the Braid adaptation to lossy carriers; the absorb-queue rule; the pairing combiner). Candidates are people who have already thought about this in public: the MeshCore contributor who sketched the same design in issue #259, the authors of the Signal Braid specification and its ProVerif models, the Rosenpass team (whose ProVerif models Cairn's tooling choice follows). Expect most not to answer. Do not ask for code review.
3. **2027-01-03:** apply to NLnet Restack for a scoped milestone plan: finish Phase 1, host bridge to stock radios, protocol vectors, internet carrier draft, and a security audit through NLnet's support services. Confirm the AI-authorship position with NLnet first. NLnet's next deadline after that is 2027-03-03 by the stated pattern.
4. **When the internet carrier exists:** request an OTF Security Lab cryptographic design review, if the Lab is operating.
5. **Only after a design review and the Phase 1 gate (10,000 simulated conversations):** a paid implementation audit, scoped and tendered through OSTIF, in the USD 30,000 to 75,000 range for the core crates. A code audit before the design has had human eyes wastes the money.

The roadmap puts the audit in Phase 5, after firmware and a phone app. The design review should move to the front: it is the cheapest item, it is the one that can invalidate later work, and it is what the first audience asks for.

## 5. Distribution channels and what each punishes

| Channel | Evidence it moves projects like this | What it punishes | Use for Cairn |
|---|---|---|---|
| **Hacker News** | Rosenpass 285, Signal SPQR 637 [P] https://news.ycombinator.com/item?id=45451527, Reticulum 349, mesh overview 377. But age and SimpleX got single digits. | The word "secure"; "post-quantum" as decoration; AI-flavoured prose; an absent author; a name collision; claims the first commenter can falsify. Default outcome is silence. | One shot, when two real radios have carried a Braid epoch. Title should state the surprising concrete fact, not the category. Author answers every comment for a day. |
| **Lobsters** | Not measured here | Invitation-only; new users cannot post their own work for 70 days; "self-promo should be less than a quarter of one's stories and comments" [P] https://lobste.rs/about | Only if the owner is already a participant, or someone else posts it. Do not join in order to post. |
| **r/crypto** (cryptography) | Not measured | From my knowledge, **not verified**: strict moderation against "I made a new cipher/app, is it secure" posts; rewards specifications and papers. | Post the design note, ask a narrow question. |
| **r/rust, This Week in Rust, users.rust-lang.org** | Krypteia announced on the users forum (section 2) | Crates that reimplement primitives; missing docs; "why not RustCrypto". Cairn reimplements no primitive, which is the right answer. | The `no_std` store and chunker crates are the hook, more than the protocol. |
| **r/meshtastic, r/meshcore, mesh Discords** | The communities live there; member counts **not verified** | Anything that needs custom firmware; anything that adds airtime to a shared channel; anything that cannot be bought or flashed today. Meshtastic's trademark rules. MeshCore's current sensitivity about AI-written code. | Only with a working tool for stock radios and airtime numbers measured on the default presets. Lead with "this adds X% airtime per 200 messages and nothing on the public channel". |
| **Reticulum's on-network forums** | Columba got 135 HN points from this ecosystem | LLM-written anything; unknown authors; inventions on top of the protocol | Last, if at all (`landscape.md` §3). |
| **YouTube radio channels** | MeshCore's growth is tied to one (section 1) | Nothing to film without hardware and an app | After the app exists. Send two radios, not a pitch. |
| **IACR ePrint / arXiv cs.CR** | Signal's Triple Ratchet paper; the pqc-forum post for Rosenpass | Overclaiming; no related work; no threat model. ePrint editors reject non-scholarly submissions (from my knowledge, **not verified**). | The design note. It gives cryptographers something citable and makes the Braid-over-lossy-links contribution findable. |
| **NIST pqc-forum, IETF lists (CFRG, the fragmentation draft's authors)** | Rosenpass announced there | Announcements without technical content | A short technical post once the note exists; the Comcast fragmentation draft (`protocol_prior_art.md` §5) does not discuss erasure coding, which is a concrete thing to contribute. |
| **Real World Crypto 2027** | Signal and Threema's IBM work was presented at RWC 2026 [S] https://thequantuminsider.com/2026/03/10/ibm-signal-threema-quantum-safe-research/ | n/a | **Missed for 2027**: Seattle, 2027-04-05 to 04-07; contributed-talk deadline was 2026-10-15; affiliated-event proposals 2026-10-31 [P] https://rwc.iacr.org/2027/. Lightning talks: not mentioned on the page. Target RWC 2028 with radio results. |
| **FOSDEM 2027** (2027-01-30 and 01-31, Brussels) | Reticulum community meetup at FOSDEM 2026 [S] https://fosdem.org/2026/events/attachments/9NCWUR-reticulum_community_meetup_implementations_migration_and_future/slides/262533/reticulum_dimz1j8.pdf; Autocrypt 2 post-quantum talk at FOSDEM 2026 [S] https://fosdem.org/2026/schedule/event/TV7GCC-autocrypt_2_post-quantum-cryptography_and_reliable_deletion_forward-secrecy/ | n/a | **Missed by one day**: the Decentralised Messaging devroom deadline was 2026-11-20 [S] https://matrix.org/blog/2026/10/30/fosdem-devroom/. Lightning talks and other devrooms (security, radio, Rust): **not verified**; check https://fosdem.org/2027/news/ this week. Attending without a talk is still the cheapest way to meet the Rosenpass, Matrix, Delta Chat and Reticulum people in one place. |
| **RustConf, EuroRust, HOPE, CCC, DEF CON radio villages** | "Meshtastic Attacktastic" at HOPE 16 (TLF §2) | Not researched | **Not verified.** 2027 targets once there is hardware. |
| **Blog posts** | Signal's SPQR post is the model: problem, design alternatives rejected, verification, limits | Marketing voice | Two posts worth writing: "What it costs to heal a session over LoRa" (the airtime and chunk-budget tables, including the 65% versus 95% correction in the roadmap) and "What the ProVerif model found" (FrodoKEM authenticates nobody; the forged absorb flag). Both show the project finding its own flaws, which is the most persuasive thing in the repository. |

## 6. Launch-readiness checklist

Ordered by importance within each tier. "RCA Fn" points at the finding with the fix already described. Items marked **(owner)** cannot be delegated to an agent.

### A. Must exist before the repository is made public

1. **The owner has read the specification and threat model, can explain them unaided, and the record says he ratified them (owner).** Everything else on this list is presentation. This is the one thing that, if missing, makes every other disclosure worthless (RCA F5; section 2, item 2).
2. **A "How this was built" section in the README: AI-written under human direction, which models, what the human checked, what no human has checked. "Reviewed" and "independent" removed wherever they mean another AI session (owner approves wording).** (RCA F4.)
3. **One command that shows the protocol working on the simulator, with a recording.** Two parties, 20% and 40% loss, a ratchet step, a completed Braid epoch, frame sizes and airtime printed. Without this the repository is a specification with tests, and the default reception is silence (RCA F8; section 1).
4. **The unrelated material is out of the tree and personal data is out of the history: the two unrelated reports and note folders, home-directory paths, the third party's name and hostname in commits, billing remarks (owner decides on history).** If history is rewritten, the README says so and that the original is retained (RCA F1, F6, F27; section 2, item 4).
5. **One true status table, and every stale or contradictory sentence fixed.** The README currently says the ratchet both is and is not implemented (RCA F2, F3). Present-tense claims for unbuilt things reworded (RCA F24). "Vetted" and "proves" removed from crate metadata (RCA F10).
6. **The name is decided and checked, the repository renamed, crate names reserved (owner).** (`landscape.md` §6; RCA F17.) Do this before any link exists.
7. **`SECURITY.md`, a green CI run on the default branch, and the reviewed work merged so `main` matches the README (owner for the merge).** (RCA F7, F14, F29.)
8. **The vendored FrodoKEM change and the 0.0.x ML-KEM dependency disclosed in one prominent place; FrodoKEM off by default until upstream has seen the patch (owner).** (RCA F10, F11.)
9. A clean-clone quick start that works with only `rustup` (`cargo test --workspace --locked`), with the heavier gates listed as optional (RCA F9).
10. Process material moved to one labelled `process/` folder or kept private; the specification no longer says "controller's ruling" (RCA F12). A short `CONTRIBUTING.md` that invites specification critique first and states an AI-contribution policy (RCA F18).
11. A plain-language threat-model summary at a findable path, and a FAQ that answers: why not Meshtastic's own direct-message encryption; why not Reticulum; why not Signal's code; is this legal on amateur bands (no); who wrote this (RCA F13, F21).
12. A tag (`0.1.0-alpha.1`), crate metadata, `publish = false` until decided (RCA F16).

### B. Must exist before asking people to try it

13. **Two stock radios exchanging Cairn frames through a host-side bridge**, on Meshtastic first (the `PRIVATE_APP` port through the client API; `landscape.md` §3), with measured airtime against the budget. This replaces "has never run on a radio" with a number, and needs no firmware.
14. **A command-line chat** over that bridge and over the simulator: pair (QR shown in the terminal or a file exchange for the test), send, receive, show session state. Linux, macOS, Raspberry Pi. Prebuilt binaries.
15. **Phase 1 finished and its gate run:** pairing implemented, the Braid wired into the session, 10,000 simulated conversations at 20% and 40% loss with no dead session and no reuse. The roadmap already requires this; it has not been run.
16. **The design note published** (ePrint or arXiv), with related work and the model's limits.
17. **Protocol-level test vectors in JSON**, and the model runnable in one line from a container.
18. **At least one named human's comments on the design, published with their permission**, or a dated statement of who was asked and that a funded review has been applied for. "We asked and are waiting" is acceptable. Silence about review is not.
19. **A funding application submitted** (NLnet Restack, 2027-01-03) with the audit as a named milestone.
20. A place to talk (Discussions or a Matrix room) and a maintainer who answers within a day during launch week.
21. A way to try it with no hardware beyond the simulator: the internet carrier, even as a minimal relay with in-person or file-based pairing only. This can slip to tier C if item 13 lands first, but the privacy audience cannot participate without it.

### C. Can follow

22. Android app (the first thing non-developers need; an app is what turned Reticulum from a stack into something people use).
23. Remote pairing (specification v0.4 with model queries first, as `decisions.md` already orders).
24. Small groups with stated limits.
25. MeshCore bridge (direct routes only) and, last, a Reticulum carrier.
26. Firmware on ESP32-class boards, flash-dump erasure test, on-device timings including FrodoKEM.
27. Paid implementation audit; published report in an `audit/` directory.
28. Introductions, cold contact, revocation (roadmap Phase 2).
29. A second implementation of the wire format, by anyone, in any language. This is the real marker that the specification is a specification.
30. Conference talks with radio results: RWC 2028, FOSDEM 2028, a radio or hacker conference in 2027.

## 7. What should change in the build order

The current order (README, `docs/status.md`): finish Phase 1, simulate one session over two carriers, draft specification v0.4 for the internet, then write an internet carrier; firmware on two ESP32 boards is Phase 3, a phone pairing app Phase 4, audit Phase 5.

1. **Insert a host-side radio bridge immediately after Phase 1, ahead of the v0.4 internet draft and far ahead of firmware.** All three target meshes accept opaque payloads from a connected computer or phone with no firmware change (`landscape.md` §3). A Rust command-line tool speaking Meshtastic's client protocol to two stock boards puts Cairn on the air with hardware the audience already owns, removes the single most damaging line in the README, and tests the carrier profile's real numbers (233 bytes, pacing, rate limits) before v0.4 is drafted around assumptions. It also needs the owner's go-ahead for the first radio transmission, which is a held gate.
2. **Treat ESP32 firmware as optional, later work, not as the path to users.** Nobody in the first hundred users will flash custom firmware for this, and no mainline firmware will take it. The node-side properties (flash erasure, identity off the node) remain worth proving, but they are research results, not adoption steps. The "identity secrets stay on the phone" design already assumes a host device; lean into it.
3. **Move human review of the design to the front.** The owner's own read first, then outside comments on the specification, before more code is written against it. The audit as Phase 5 is right for the code and wrong for the design.
4. **Write the simulator demonstration now, not as Phase 1 Task 17.** It is the cheapest item on the list, it is a precondition for publication, and it is the thing the nearest peer project already has.
5. **Keep the internet carrier, but scope its first version as the no-hardware trial path** (a dumb relay, in-person or file pairing), and keep remote pairing behind the v0.4 draft and its model queries as already decided. Its second job is funding eligibility: the internet-freedom funders care about the internet path, not the hobby radio.
6. **Choose Meshtastic, not MeshCore, as the first real carrier.** The roadmap leaves this open and leans to MeshCore for its smaller payload and licence. For adoption the facts point the other way: Meshtastic has the larger network, a documented private port, a client library, and no current dispute about AI-written code; MeshCore's raw payloads are direct-route only and its community split over exactly Cairn's authorship model in April 2026. MeshCore's 184-byte frame remains the worst-case profile to simulate.
7. **Do not publish until tier A is done, and do not announce until tier B item 13 is done.** Publishing quietly (tier A) and announcing later (tier B) are different events. A quiet public repository lets the design note, the funding application and the private review requests link to something; the one-shot channels (Hacker News, the mesh subreddits) should be spent only once two radios have talked.

## What I could not verify

- NLnet's policy on generative AI in proposals and deliverables; whether Restack's audit support covers cryptographic design review.
- OTF Security Lab's operating status and capacity for 2026-2027.
- Sovereign Tech Fund's current exclusions (prototypes, user-facing applications), beyond what TLF §9 recorded.
- Whether Rosenpass has had a third-party audit; the reception of Krypteia; the content of the OpenSSL Conference panel.
- WireGuard's and Noise's early history (paper dates, formal proofs, adopters), stated from memory.
- age's C2SP vectors and the SOPS integration figures.
- Subscriber and member counts for any YouTube channel or subreddit; r/crypto and ePrint submission rules.
- FOSDEM 2027 lightning talks and other devroom deadlines; RWC 2027 lightning talks; RustConf, HOPE, CCC and DEF CON 2027 dates.
- Discord and Reddit sentiment in the mesh communities; neither was read.
- Radocea's Bitchat post and Green's XChat post were not opened directly; quotes are from TechCrunch, Trail of Bits and search summaries.
- Prototype Fund, Mozilla and other funders: not researched.

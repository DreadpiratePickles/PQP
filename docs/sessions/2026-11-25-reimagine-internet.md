# Session 2026-11-25: reimagining Cairn for the internet

Owner instruction (chat, 2026-11-25): consider an outside review (pasted), reimagine the project as post-quantum privacy over the internet as well as LoRa, send Sonnet research agents out on current cryptography news, reconsider the design and bring the result to him.

This session is research and a proposal only. No code, no specification edit, nothing merged.

## Log

- Read `docs/RESUME.md`, the status block of the pause of 2026-11-25, `docs/roadmap.md`, `docs/pq-claims.md` and the owner instruction of 2026-11-24 in `decisions.md`.
- Wiki handoff is stale (generated 2026-11-12) and says a weekly review is due.
- Launched six Sonnet research agents (web only, no file writes): (1) standards and cryptanalysis, (2) post-quantum messaging protocols, (3) metadata privacy, (4) internet transports and Rust crates, (5) competitors, funding and law, (6) endpoint and identity threats.
- Agent 1 returned. Most of its findings are search snippets, not read at source; they are leads, not facts.
- Local `main` was 77 commits behind `origin/main` (M3, M4a, M4b and corrections merged this morning by another session). Fast-forwarded and rebased this branch. The current status block is in `2026-11-25-m3-m4b-landing.md`; nothing in this session touches the M7 slice.
- All six agents returned. Most findings are search snippets; the agents said so. They are treated as leads.
- Wrote `research_notes/Internet privacy reimagining/proposal-2026-11-25.md`: scope change (one session over any carrier; post-quantum metadata privacy in three tiers), consequences of the 2026 news for the suite, refusals for version 1, building blocks against the licence gate, order of work, six decisions for the owner.

## Leads to check (one hour each, not done)

- `x-wing` crate implements draft 06 (agent's reading of crates.io); the specification pins draft 11. Compare combiner and vectors.
- RustCrypto `frodo-kem` 0.1.0 as a replacement for the vendored patched crate: `no_std`, `unsafe`, licence.
- Bernstein's post of 2026-06-30 on ephemeral FrodoKEM.
- libcrux repository provenance and 0.0.12.

## Parked for the owner

- The six decisions in section 9 of the proposal.
- Reminder (once per session): the review packet was due to go to the cryptographer today, 2026-11-25. G3 has a long lead time.
- The wiki handoff says a weekly review is due (handoff generated 2026-11-12, stale).

## State

done-unverified: a proposal document. No code, no specification change, no claim changed. Branch `docs/reimagine-internet-2026-11-25`, pushed, not merged.

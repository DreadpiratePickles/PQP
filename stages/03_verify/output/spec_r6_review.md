**PASS** (re-review, fix round 1): F1, F2 and F3 are addressed and no new fault was found. The first-round verdict was **FAIL** with three faults: F1 at line 258, F2 at line 1370, F3 at line 782. It is kept below as history.

Re-reviewed files: specification SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`; `stages/00_design/output/threat_model.md` SHA-256 `117729a2f6f751a3c27824723b7c7c44d34d3b7d6976d56956a28399fd9cc638`.

# Review of specification revision 6 (plan Task 1, Step 3)

| Item | Value |
|---|---|
| Reviewed | Uncommitted change in worktree `cairn-wt-task1`, branch `task1-spec-r6`, to `docs/spec/cairn-wire-v0.3.md` and `model/README.md` (diff identical to `.superpowers/sdd/2026-11-18-cairn-phase1-protocol-core/task-1-spec-r6.diff`, checked with `cmp`) |
| Base commit | `7afb3f9` (revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9`) |
| Date | 2026-11-18 |
| Reviewer tier | deep; independent of the author; read-only on the repository except for this file |
| Specification as reviewed | SHA-256 `2b44fceea73bcd7953476553cb1bf4afeec7354e86b34919d927150c600ed365` |
| Braid text as fetched by the reviewer | <https://signal.org/docs/specifications/mlkembraid/>, HTTP 200, 76,492 bytes, "Revision 1, 2025-02-21, Last Updated: 2025-09-26". Page bytes SHA-256 `ca1bf7c292f48afb0f89ffb891c57fe8a843b422cb4b65922d67be11165f7902`. Tag-stripped text SHA-256 `a6830a9c7fba09daf1c85fda1e18c3e76f7ea263f4b93c38413b86f8f1f7e5b1`, identical for the author's saved copy (see Note N1). Signal's code repositories were not read. |

## Hunks

Line numbers are revision 6 lines.

| # | Line(s) | Change | Verdict | Evidence checked |
|---|---|---|---|---|
| 1 | 3 | Revision marker | correct | Brief (h) and the controller's instruction |
| 2 | 5 | Status: revision 6, go-ahead by ruling 2 (provisional), the list of changes, "apart from the hek input order (one §10.3 guard), no on-air size, frame field, label, failure row, state-table row or derivation changed" | correct | `decisions.md:167` (ruling 2, "provisional until he says otherwise", `:164`). The mechanical table diff below confirms the "nothing else changed" part. |
| 3 | 7 | Sources: Braid fetched again with a page hash; ML-KEM sizes from FIPS 203 Table 3 via `kat.rs` and `SOURCE.md`; spike as source | correct (see N1, N6) | The title and revision string match my fetch. `1406b75f…` is the SHA-256 of the author's saved file (I recomputed it). It is not reproducible byte for byte (N1). `SOURCE.md:30` names FIPS 203 Table 3 with `fe1f12f3…6cac`. |
| 4 | 9 | Decision marker "(v0.3 r6)" | correct | Used once, at line 258 |
| 5 | 38 | ML-KEM-768 sizes re-cited (Minor 9). Values unchanged. | correct | `crates/cairn-primitives/tests/kat.rs:364-366` quotes Table 3 "1184 2400 1088 32". The test `mlkem768_sizes_match_datasheet` (`:368-372`) asserts ek, ct and ss; dk only appears in the quote, which the row says correctly. |
| 6 | 39 | Braid header: "ek_seed, then hek"; hek = SHA3-256(ek_vector ‖ ek_seed); sources `pk1_len()`, `sizes_match_spec_table`, `keygen_acvp_header_and_vector` 10 of 10 | correct | Spike `tests/kat.rs:43-48` (asserts PK1_LEN = 64) and `:55-78` (10 of 10 FIPS order, 0 of 10 Braid order). `RESULT.md:45-50`. My own re-run of `cargo test --locked` printed "equals FIPS H(ek)=SHA3(t\|\|rho) in 10/10; equals Braid SHA3(rho\|\|t) in 0/10". |
| 7 | 40 | ek_vector, ct1, ct2 sources gain `pk2_len()`, `Ciphertext1::len()`, `Ciphertext2::len()`. Values unchanged. | correct | Spike `src/lib.rs:8-10` and `tests/kat.rs:45-47`. Braid §2.2 table (EK_SIZE 1152, CT1_SIZE 960, CT2_SIZE 128, HEADER_SIZE 64) in my fetch. |
| 8 | 43 | ML-KEM-1024 sizes re-cited (Minor 9). Values unchanged. | correct | `kat.rs:374-375` quote and `:377-381` test `mlkem1024_sizes_match_fips203` |
| 9 | 258 | (g) §7 frames on the pairing link, a new Decision (v0.3 r6) | **fault F1** | §6.4 lines 364, 389, 393, 411, 415, 418, 428, 432; §7.3 step 1; §12 lines 995, 1000-1009; §13 |
| 10 | 687 | (c) cold record: dk "standard form" cited; Encaps1 state 2,080 bytes; "about 7.3 KB in all" | correct | Registry source `libcrux-ml-kem-0.0.11/src/mlkem.rs:59-67` gives `RANK*16*32 + 16*32 + 32`, which is 1,536 + 512 + 32 = 2,080 for rank 3. It is printed (not asserted) by `sizes_match_spec_table`, which the text says correctly. `key_pair_compressed_len()` (`mlkem.rs:54-55`) is 2,400 and equals the ACVP dk in 10 of 10 (`tests/kat.rs:73-74`). Arithmetic redone below. |
| 11 | 774 | (ii) deviation item 8 | correct | The list at 765 claims to be complete (review2 N24). The Braid text's order is in my fetch at §1.2.1, §2.1 and §2.5. |
| 12 | 782 | (b) "Gate closed" bullet | **fault F3** in one phrase; rest correct | `RESULT.md:19-30`, `decisions.md:87-101`, ruling 3 at `:168`. My bare-metal build re-run exited 0 (below). My `cargo test --locked` run: 7 passed. crates.io versions API: licence Apache-2.0, 0.0.11 published 2026-10-07. Registry `Cargo.toml`: no `rust-version`. |
| 13 | 783 | Candidate bullet: "the spike read them in the 0.0.11 release source" | correct | `RESULT.md:32-43` |
| 14 | 784 | (a) The Braid's order and reason; "not the hash the pinned library computes, and not the one Encaps1 needs"; FIPS order; hek redefined | correct | The Braid §1.2.1 quote matches my fetch word for word (`braid.txt:166`). The Braid cites the FIPS 203 ipd (reference [1]). "Not the one Encaps1 needs" was only implied in the author's evidence; **I tested it directly** (below): with a Braid-order header, `validate_pk_bytes` rejects 10 of 10, and the secret from Encaps1 differs from the decapsulated secret in 10 of 10, both through incremental decaps and through RustCrypto `ml-kem`. |
| 15 | 785 | Phase 1 vector list restated as "facts the spike verified" | correct | The same list as revision 5 with outcomes filled in. The independent-vectors clause is kept word for word. |
| 16 | 786 | Library choice made; owner confirmation pending (ruling 2, provisional) | correct (see N3) | `decisions.md:164-167` |
| 17 | 797 | §10.2 HDR header field description. Bytes (64) and Total (96) unchanged. | correct | Table diff below |
| 18 | 879 | §10.3 Ct1Sampled C*(EK,e) guard: input order swapped | correct | Table diff below: the only state-table row that differs. Lines 880, 884 and 885 ("hash equals/differs") and §13 B-03 refer to it and are unchanged. |
| 19 | 1119-1121 | §15.2: three rows settled | correct | As hunks 10, 13 and 6 |
| 20 | 1128 | §15.3 incremental ML-KEM: "Revision 6: the spike passed this gate…; the owner's confirmation is pending" | correct (judgment call i, see N3) | As hunk 12 |
| 21 | 1368-1380 | (h) "Changes in revision 6" | **fault F2** in the intro sentence; table rows correct | `decisions.md:162-167`, `:173-175` |
| 22 | `model/README.md` 51-60 | Note that `healing.pv` models hek only abstractly; no query changed; not re-run | correct | `model/healing.pv:23-24, 30-32, 154-161, 213-216`. `grep -rIl -i 'hek\|sha3' model/` finds only `healing.pv` and `README.md`. `git diff --stat 7afb3f9 -- model/` shows only README.md changed. |

## Mechanical comparison

Revision 5 was exported with `git -C <worktree> show 7afb3f9:docs/spec/cairn-wire-v0.3.md` and `git -C <worktree> archive 7afb3f9 scripts docs | tar -x` into scratch.

1. **Tables.** A scratch script printed every table row (`|` lines) and every `Total` line, each prefixed with its section or `#### Frame:` heading, for both files. Then `diff t5.txt t6.txt` (678 against 687 lines). The only differing rows:
   - §2: ML-KEM-768, Braid header, Braid ek_vector/ct1/ct2 and ML-KEM-1024. In all four, only the source or description cell changed; every size is unchanged.
   - Frame "Braid HDR object", the `header` row: only the description changed; bytes 64; Total 96 unchanged.
   - §10.3 Ct1Sampled C*(EK,e): only the guard changed (input order).
   - §15.2: three rows.
   - The new "Changes in revision 6" table.

   No frame field, frame total, §3 label, §13 failure row, §10.5 or §12 row, state name or other state-table row differs. Every difference is one that brief items (a) to (d) and (h) permit.
2. `python3.11 scripts/check_spec.py docs/spec` exits 0 on revision 6 and on revision 5.
3. `python3.11 scripts/r7_budget.py docs/spec/cairn-wire-v0.3.md` exits 0 on both, with identical output (n = 20, 20, 27, 17 at 20% loss).
4. `python3.11 scripts/gen_checklist.py <m>` for m1 to m7 (the script accepts these; m0 and m8 exit 2 on both), on revision 6 and with `--spec` on the revision 5 copy. Unit lists with `spec_line` removed are **identical** for every milestone (4, 9, 1, 25, 58, 58 and 0 units). `spec_line` shifts only by +2 or +4, from the inserted lines.
5. Spike, re-run by the reviewer: `cargo test --locked --offline -- --nocapture --test-threads=1` in `spikes/incremental-mlkem` (target dir in scratch) gives 7 passed and prints `key_pair_len=7392 encaps_state_len=2080 compressed_len=2400`. `cargo build --lib --target riscv32imac-unknown-none-elf --locked --offline` on rustc 1.99.1 exits 0.
6. Reviewer's added negative test, on a scratch copy of the spike outside the worktree: build a header with `SHA3-256(ek_seed ‖ ek_vector)` from each of the 10 ACVP key generation seeds. Result: `validate_pk rejects=10`, `incremental decaps differs=10`, `rustcrypto decaps differs=10`. So a Braid-order header does not work with this library's Encaps1, confirmed by test and not only by inference.

## Findings

### Faults

**F1 (line 258, §6.2 "§7 frames on the pairing link").** The delimiting rule switches framing at Done and never switches back. That contradicts §6.4, and the paragraph's own claim "The two framings therefore never meet" is false in a case the specification provides for:

- Flight 4 is lost, or I's conf_R check fails. I goes to Failed while R has sent flight 4 and reached Done (§6.4 line 432: "If flight 4 is lost, I fails, R stays Pending … or pairs again").
- Neither node closes the pairing link at Done (line 428).
- If the users pair again over the same link, R's new START creates a fresh instance (line 364) that must read flight 1 as a §6.2 record (a u32 length). But the r6 rule says that after Done "every further record it sends or reads on the pairing link is the fast link record of §12" (a u16 length).
- The same happens on I after any Done followed by a re-keying in person (line 436) over a link still open.

An implementer cannot tell whether a new START, or a new pairing-link connection, returns the link to §6.2 framing.

It also helps that the rule is keyed to "a device's pairing instance has reached Done", while line 364 discards a Done instance once it has sent RESULT. Tying the switch to the link connection or to the next START removes that ambiguity as well.

Fix: state when the switch ends, for example "until the pairing link is closed or the device receives START, after which the next record is read as a §6.2 record". Alternatively, require a new pairing-link connection for every pairing. Either way, correct the "never meet" sentence.

Everything else in the paragraph checks out:
- who writes and who reads (both sides);
- the switch points (I after accepting flight 4, which is where the WaitF4 row sends the hello; R after sending flight 4);
- the fact that R sends nothing while Pending;
- routing to §7.4;
- no new §13 row needed: a short frame is M-01 and an unknown type M-02. A truncated stream has no row on any fast link, which is pre-existing (N5).

**F2 (line 1370, "Changes in revision 6", intro sentence).** "…and the owner's decision D3 (a revision for the header hash; ruling 2 …, provisional until the owner approves)". `decisions.md:164-167` records D3 as ruling 2, "taken on the owner's behalf by the planning session" and "provisional". The owner's own recorded decision on 2026-11-18 is D2, not D3 (`:173-175`). The sentence attributes an approval the owner has not given and contradicts its own parenthesis. The Status line (line 5) states it correctly. Fix: "and ruling 2 (plan D3) of …, provisional until the owner approves".

**F3 (line 782, "Gate closed").** "a release every one to two months since January 2026" is false against its own sources. `RESULT.md:19` gives 0.0.10 on 2026-07-15 and 0.0.11 on 2026-10-07, 84 days apart; the crates.io versions API I fetched gives the same dates. The phrase is carried from `decisions.md:89`, which has the same error. This is a low-severity wording fault, but the gate's "maintained" condition rests on it. Fix: "a release every one to three months" or list the dates. Correct `decisions.md` in the same commit.

### Unverified

None open. Each factual claim of the changed lines was checked against a file, a test I ran, the Braid text I fetched, or the crates.io API. The only open items are ones the revision itself marks as pending or unchecked:
- the owner's confirmation of the library choice and of revision 6;
- no execution on a RISC-V core;
- no second implementation of the incremental construction.

FIPS 203 was not read by me (see N2).

### Notes

- **N1.** The page-bytes SHA-256 in Sources (line 7, `1406b75f…`) is correct for the author's saved copy, but the page is not byte-stable. Two fetches minutes apart differ only in Cloudflare e-mail-obfuscation tokens (8 changed lines in the footer), so a later reader cannot reproduce the hash. The tag-stripped text hashes identically (`a6830a9c…`) for both copies. Consider also recording a text hash and saying the bytes vary.
- **N2.** "FIPS 203 byte order" and "the hash FIPS 203 takes over its encapsulation key" rest on NIST ACVP vectors, not on reading FIPS 203: ek splits as vector then seed in 10 of 10, and Encaps with `SHA3-256(ek)` reproduces ACVP c and k in 5 of 5, which fixes the G input. I accept this as evidence. Sources (line 7) and §15.2 line 1112 still say the FIPS 203 text "could not be extracted", while `SOURCE.md:30` says Table 3 was read with PDFKit. That is a stale pre-existing statement, outside the brief.
- **N3, judgment call (i).** The §15.2 "Signatures and key layouts" row and the §15.3 item are updated so that they do not contradict the closed gate. That stays within the intent of brief item (b) and changes no behaviour. The heading says "Gate closed" while revision 5's rule said the choice is "confirmed by Bobby" and the text now says that confirmation is pending. "Gate passed; owner confirmation pending" would match the evidence more exactly. Not a fault, because the pending state is stated in three places.
- **N4, judgment call (iv).** Redone: 2,400 + (96 + 1,152 + 960 + 160) + 64 + 2 × (32 + 8) + 300 = 5,212 bytes, "about 5.2 KB". Adding 2,080 gives 7,292 bytes, "about 7.3 KB". No other statement depended on the old figure: grep for `5.2 KB`, `cold record`, `12 KB`, `slot size` and `2.2 KB` finds no flash budget, record count or slot size derived from it. A pre-existing point, not caused by revision 6: "up to about 12 KB per frame" (lines 617, 1131) counts the hot record only, while a commit with a cold change also writes the cold record (line 686). A Braid frame can therefore cost about 11.9 + 7.3 KB. Phase 3 should size wear with both. "Standard form" for the dk is consistent with `decapsulate_compressed_key` (ACVP 10 of 10). An implementer who stores the 7,392-byte `KeyPairBytes` for `decapsulate_incremental_key` instead would exceed the bound.
- **N5, judgment call (iii), apart from F1.** The paragraph carves §7 frames out of §6.4's events without editing §6.4. Read alone, §6.4's `BAD` ("anything else on the pairing link") and the Done row ("any → Reject on the pairing link") would cover a §7 frame. A cross-reference from §6.4 to line 258 would help the reader. No §13 row is needed, beyond the pre-existing absence of a row for a truncated fast-link record on any fast link.
- **N6.** The `Changes in revision 6` table and the hunks agree. Judgment call (ii), deviation item 8, is required by the list's completeness claim and is correct.
- **N7.** The libc `std` feature is enabled in the bare-metal dependency tree (through `libcrux-platform`). The build succeeds on `riscv32imac-unknown-none-elf`, which has no `std`, so the "without the standard library" claim holds by the build. Phase 1 should re-check this when the crate enters the workspace.
- **N8.** `model/healing.pv:30` still writes revision 5's order in a comment, as the README note says. It is harmless: `hek_ok` is order-free.

## Security reading of the hash-order change

In the Braid text, hek has two jobs:

1. **Binding the vector to the authenticated header.** MacHdr is computed over the 64-byte header, which carries hek. The ek receiver checks VfyHdr at NoHeaderReceived C*(HDR,e) (§10.3, line ~866). At Ct1Sampled or Ct1Acknowledged C*(EK,e) (lines 879 and 884) it recomputes the hash over its stored ek_seed and the received ek_vector and compares it with hek; a mismatch halts (B-03).
2. **The value Encaps1 uses as H(ek)** in ML-KEM's Fujisaki-Okamoto step (Braid §1.2.1). The Braid credits this for key binding beyond IND-CCA (§1.2.1, §3.2).

On job 1: ek_vector (1,152 bytes) and ek_seed (32 bytes) have fixed lengths, so both orders encode the pair injectively. Comparing the MAC-protected hek with a recomputed SHA3-256 binds ek_vector to the header under the same collision and second-preimage assumption on SHA3-256 in either order. Neither MacHdr nor MacCt covers anything else that depends on the order: MacCt covers ct1 ‖ ct2.

On job 2: the FIPS order is the one under which hek equals ML-KEM's H(ek). The reviewer's negative test shows that with the Braid's literal order, encapsulation does not agree with decapsulation (10 of 10 mismatches). So revision 6's order is the one under which the Braid's stated rationale (§1.2.1) and its "uses ML-KEM as specified" (§3.2) actually hold.

What I could not establish:
- that no other part of the Braid's analysis or formal verification (its §3.7) assumes the literal seed-first order;
- what order Signal's own implementation uses (its code is AGPL-3.0 and was not read);
- any computational security property.

The symbolic model abstracts hek as an order-free check, so it says nothing about this either. This is a reading of the text, not a proof, and nothing here says the construction is secure.

## Re-review, fix round 1 (2026-11-18)

| Item | Value |
|---|---|
| Reviewed | The worktree after the author's fix round 1, still uncommitted. `git diff` is identical to the refreshed `task-1-spec-r6.diff` (`cmp`). The diff touches three files: specification, `model/README.md` (unchanged since round 1) and `threat_model.md`. |
| Specification as re-reviewed | SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` |
| Threat model as re-reviewed | SHA-256 `117729a2f6f751a3c27824723b7c7c44d34d3b7d6976d56956a28399fd9cc638` |
| Reviewer tier | deep |

### Verdict per fault

| Fault | Line | Verdict | Evidence |
|---|---|---|---|
| F1 | 258 | **ADDRESSED** | See below |
| F2 | 1370 | **ADDRESSED** | It now reads "the go-ahead for a revision for the header hash (plan D3), which is not the owner's decision: it is ruling 2 …, taken on the owner's behalf by the planning session and provisional until the owner confirms it". This matches `decisions.md:164-167`. |
| F3 | 782 | **ADDRESSED** | It now lists "releases 0.0.6 to 0.0.11 published on 2026-01-22, 2026-02-12, 2026-03-19, 2026-05-13, 2026-07-15 and 2026-10-07 (`RESULT.md` check 1a)". The dates equal `RESULT.md:19` and the crates.io versions API I fetched in round 1. The false summary phrase is gone. `decisions.md:89` still carries it (N11). |

### F1 in detail

**The framing in force, per device.** On each device, §12 records are in force from that device's Done until the earlier of its next START and the closing of that link. At every other time §6.2 records are in force, including on a newly opened link. START is a controller-link event (§6.1), so every device can determine it alone, and the rule no longer depends on the instance that line 364 discards.

**Flight 4 lost, then a second pairing on the same link.**
- I failed, so §6.2 stays in force on I throughout.
- R reached Done, so §12 is in force on R, until R's next START puts it back on §6.2.
- The new run's flights are therefore §6.2 records on both sides once both have received START.
- If I's new flight 1 arrives before R's own START, R parses it under §12 and §7.4 rejects it, so the run stalls until the phone's timer (CANCEL). Revision 5 gives the same outcome: no instance, or R Idle with F1 gives Reject (line 402). So this is no new behaviour.
- Re-keying in person (line 436) behaves the same way.
- A hello that cannot go out before the link closes goes by carrier, which is consistent with line 432.

**Every §6.4 row that mentions Done, Failed, Pending, START or BAD**, checked against the paragraph:
- I: Idle START/BAD (372-374); WaitF2 (377); WaitPeer (381); WaitSas (383-387); WaitF4 (389, 391); Done (393); Failed (394).
- R: Idle (400-402); WaitF1 (405); WaitPeer (409); WaitF3 (411, 413); WaitSas (415-416); Done (418); Failed (419).
- Session status: lines 421-432.

Results:
- "Reject in Idle, Done and Failed; Fail, P-05, in every Wait state" matches the BAD entries: I rows 374, 377, 381, 386, 391, 393, 394 and R rows 402, 405, 409, 413, 416, 418, 419.
- The switch points match the transitions to Done: I at 389 (and 384 via a held flight 4), R at 411 (optical) and 415.
- R Pending sends nothing (line 423, §7.3 step 1).

No sentence of §6.2, §6.4, §7 or §12 is contradicted. The §12 table row "pairing flights use the §6.2 record instead" (line 995) still holds.

**Bytes in the framing that is not in force.** These go to existing rows:
- §6.2 in force: BAD, or §13 P-05 in Wait states.
- §12 in force: §7.4 with M-01 to M-04.

The one case with no row is bytes arriving while §6.2 is in force and no instance exists. The paragraph says they are "ignored, changing nothing". It adds no §13 row, and that is consistent with §13's lead-in ("rejects and delivers nothing") and with line 364. Its parenthetical, "after a Done or Failed instance has been discarded", is exact only together with "under §6.2 framing". After a discarded Done with the link still open, §12 is in force instead, so the clause is reached only after a Failed instance or after the link was reopened. This reads correctly in context (N9).

**What an implementer of `Node::on_pairing_link` could still find unclear** (no fault, N10): the text does not say what happens to a record that is partly read when the framing changes, for example a START that arrives mid-record. Every outcome is a reject or a Fail that delivers nothing (R9), so this is a robustness detail for Phase 1, not a gap in the decision path.

### Further checks of the fix diff

**Braid hash wording (Sources, line 7).** The text now says what was hashed: the page bytes as saved on 2026-11-18. It says the bytes vary between fetches, gives the text hash `a6830a9c…e5b1` and lists the normalisation steps. I applied those exact steps to my own fetched copy (page bytes `ca1bf7c2…7902`):
1. Decode the bytes as UTF-8.
2. Delete each `<script>` and `<style>` element with its content (the page has 3 `<script>` elements and no `<style>`).
3. Delete each remaining `<…>`.
4. Apply Python 3.11 `html.unescape`.
5. SHA-256 the result encoded as UTF-8.

All three pattern variants I tried give **`a6830a9c7fba09daf1c85fda1e18c3e76f7ea263f4b93c38413b86f8f1f7e5b1`**: the author's, my round-1 one, and one that allows whitespace in the closing tag. The value matches. N1 is resolved.

**`threat_model.md`.** `git diff -- stages/00_design/output/threat_model.md` shows exactly one changed line, the "Captures a device" row. Its "Cairn must guarantee" cell gains exactly ` (model bounds: `model/README.md`)` after "(§10.6 H1a, H1b)". The other cells and every other line are byte-identical to `7afb3f9`. This is correct as the controller ruling on final-review Minor 10. `protected.sha256` is not yet updated, which is expected: plan Step 5.

**No new fault.** Re-run on the current file:
- **Table extraction and diff:** the table rows equal round 1's exactly (`diff t6.txt t6b.txt` exits 0). The comparison against revision 5 therefore shows the same permitted rows only.
- `python3.11 scripts/check_spec.py docs/spec`: exit 0.
- `python3.11 scripts/r7_budget.py docs/spec/cairn-wire-v0.3.md`: exit 0, with the same four OK lines.
- `gen_checklist.py` m1 to m7: unit lists identical to revision 5's (4, 9, 1, 25, 58, 58, 0 units).
- **Stale-statement search:** `never meet`, `one to two months`, `owner's decision D3`, `hek`, `unchecked`, `revision 5`. Nothing stale remains in the specification, apart from the summary row in N12.

### Notes added in fix round 1

- **N9.** In the line 258 parenthetical "(after a Done or Failed instance has been discarded and before the next START)", the Done case applies only once the link has closed and reopened, because otherwise §12 is in force. Optional rewording: "when §6.2 records are in force and no pairing instance exists".
- **N10.** Consider one sentence for Phase 1: "a change of framing discards any partly received record". This is not required for correctness: all outcomes reject and deliver nothing.
- **N11.** `stages/00_design/output/decisions.md:89` still says "a release every one to two months since January 2026". The author leaves it to the controller. It should be corrected before or in the adoption commit.
- **N12.** The "Changes in revision 6" row for §7 frames (line 1378) still says only "After Done … the switch point is the last flight". It is not false, but it omits the new end of the §12 period (the next START or the link closing). Updating it would keep the summary complete.

# Phase 0 final whole-branch review

Range: `e4b496f..45c4787` (branch `phase0-foundations`, 27 commits). Reviewer: deep tier, a different session from every author. Date: 2026-11-17. The branch was not changed by this review; the only file written is this one.

## Evidence I gathered myself

| Command | Result |
|---|---|
| `make verify` (clean working tree at `45c4787`) | exit 0, 56 s wall. fmt, clippy, workspace tests, `pairing-frodo` tests, bare-metal build, `cargo deny` ("advisories ok, licenses ok"), 54 Python tests, spec lint all passed |
| `cargo deny --all-features list -l crate` compared with `cargo deny list -l crate` | `frodo-kem-rs`, `thiserror`, `thiserror-impl`, `serdect`, `base16ct`, `serde`, `serde_core` appear **only** with `--all-features`. The gate's licence and advisory check does not see the `pairing-frodo` tree (all are MIT or Apache-2.0 today) |
| `cargo tree --target riscv32imac-unknown-none-elf -p cairn-airtime -p cairn-chunk -p cairn-primitives -e normal,build` | no `getrandom`, no `std` crate in the bare-metal graph |
| Recomputed the §10.5 R7 table from its formula (scratch script, Python `math.comb`) | every k, K, budget n, P(n), P(n-1), allowance pair and product matches the specification exactly, for all four profiles at 20% and 40% |
| Wider label scan of the frozen spec (case-insensitive `cairn/v1/` up to the next delimiter) against the lint's `LABEL_RE` | 29 distinct labels; the lint captures every one exactly. The only miss is the bare prefix in the §16 JSON Schema pattern (line 1242), which is not a label |
| `shasum -a 256` on the spec and threat model | `7dabdba8...` and `7faf350b...`, equal to the revision 5 entry in `decisions.md` |
| `git diff --stat 71f9e33..45c4787 -- model scripts Makefile` | only `model/README.md` and `model/results.txt` changed after the clean `make model` run, so the recorded run covers the committed `.pv` files and checker |
| `git grep` for personal absolute paths | none in files this branch added; one pre-existing in the base commit (see Minor 12) |

`make model` was not run (seventeen minutes; instructed not to).

## Strengths

- **The gate is real.** Each `make verify` line stops the build on failure, and the bare-metal line really does prove `no_std` for the three crates it names: the target has no `std`, and `getrandom` is not in its graph. The spec lint fails closed when no specification exists (ruling in Task 2a), and the model checker treats "cannot be proved", missing files, wrong sub-query counts and unrecognised output as mismatches.
- **The primitives are thin and honest.** Unit-only `PrimError`, no `Clone` on secrets, constant-time equality and zero checks, zeroize switched on in the AES key schedule and POLYVAL, wipe-on-failure everywhere entropy is drawn, and a README that lists exactly what is not wiped and what is not claimed. The known-answer tests come from primary sources (RFC 8452, RFC 7748, Wycheproof, NIST ACVP, the X-Wing draft, the FrodoKEM team's KAT), are reproducible by committed extraction scripts, assert counts so a vector file cannot quietly shrink, and check each file's SHA-256 against `SOURCE.md`.
- **The chunker fails closed.** Every hostile header in Review Focus 2 is a typed error; duplicates and late chunks change nothing; held memory is bounded and tested at its maximum; the caller contract is written down, and specification §11 binds it to the protocol (one reassembler per session, chunks only after AEAD and §10 routing, `discard` on epoch change).
- **The simulator separates its random streams**, so lost sets do not depend on reordering, duplication or call pattern, and that is tested.
- **The written record is mostly candid.** `decisions.md` says plainly that Bobby did not inspect the frozen text, how revision 5's wording was produced, and that nothing is proven. `model/README.md` states every bound, including that the one-off role-mixed runs are "the implementer's report, not evidence". The model found a real overclaim (P2c) and the specification, threat model and design report were corrected rather than the query weakened.
- **R7's arithmetic is right.** I recomputed the whole §10.5 table and it matches to four decimals.

## Issues

### Critical

None. Nothing I found makes the branch unsafe to build on, and no written security claim is stronger than the model and tests support once the stale files below are fixed (they understate the state, they do not overstate security).

### Important

**I-1. The primitives crate does not offer the KDF the frozen specification uses.** `crates/cairn-primitives/src/kdf.rs:12` exposes only `hkdf_sha512`, and `README.md` says `sha2` is there "for SHA-512 for HKDF". The specification fixes HKDF with **SHA-256** everywhere (`docs/spec/cairn-wire-v0.3.md:19`, §1 notation; `:51`, L max 8160 = 255 x 32; §4.2 combiner; §6.3, §8 and every key schedule) and HMAC-SHA-256 for the Braid MACs. No HKDF-SHA-256, HMAC-SHA-256 or SHA-256 function is wrapped or tested, and nothing in the spec uses SHA-512. *Why it matters:* the first Phase 1 key-schedule task will reach for the only KDF there is. If Phase 1 then makes the §16 test vectors with its own code, a SHA-512 implementation passes its own tests and does not conform to the specification. The plan's interface (`hkdf_sha512`) came before the spec author chose SHA-256, and nobody reconciled the two. *Fix:* add `hkdf_sha256` and `hmac_sha256` wrappers with Wycheproof `hkdf_sha256_test.json` / RFC 5869 A.1 to A.3 and RFC 4231 vectors, collected under the usual vector rules. Either remove `hkdf_sha512` or mark it "not used by suite 1". If this does not go in the one fix dispatch, write it into `decisions.md` and `docs/status.md` as a gate in front of Phase 1's first task.

**I-2. The licence and advisory gate does not cover the optional `pairing-frodo` tree that the gate itself builds and tests.** `Makefile:11` runs `cargo deny check licenses advisories` with default features, and `Makefile:8` tests `--features pairing-frodo`. cargo-deny builds its graph from default features, so `frodo-kem-rs` and its six dependencies are not checked (confirmed with `cargo deny list`). The `deny.toml` comment ("thiserror-impl under the pairing-frodo feature") implies they are checked. *Why it matters:* R12 is "verified by the Phase 0 gate licence check", and a dependency added under any feature would escape it. *Fix:* `cargo deny --all-features check licenses advisories` (today it passes: I checked the licences). While there, add `sources` (deny unknown registries and git) and `bans` (`wildcards = "deny"`) so a git or unpinned dependency cannot enter in Phase 1 unseen.

**I-3. The gate does not cover crates added later.** The bare-metal line (`Makefile:10`) lists packages by name, so a Phase 1 `cairn-core` that is never added there is never built for bare metal, and R11 silently stops being checked. Likewise `#![forbid(unsafe_code)]` is a per-file convention that nothing enforces, and the Python line passes with zero tests if the test files are renamed (`unittest discover` in Python 3.11 exits 0 on "Ran 0 tests"). *Fix:* `cargo build --workspace --exclude cairn-sim --target riscv32imac-unknown-none-elf`; `[workspace.lints.rust] unsafe_code = "forbid"` with `lints.workspace = true` in each crate; `--locked` on every cargo line so a stale `Cargo.lock` is not silently rewritten; an explicit pattern on the Python line plus a minimum test count.

**I-4. The written record contradicts the repository about what exists.** These files are stale or false at head:
- `README.md:7`: "The only crate is an empty `cairn-airtime` placeholder." Four crates exist. `README.md:16` describes the gate without the Frodo test, the Python tests, the spec lint or `make model`. This is also exit criterion 5's file.
- `crates/cairn-airtime/README.md:3` ("Placeholder crate ... no code yet") and the `description` in `crates/cairn-airtime/Cargo.toml` ("placeholder in Task 1").
- `docs/status.md:13-14,19-20,24`: specification "Not frozen", model "Not started", "The specification has failed one review and has not passed any. The model does not exist yet."
- `docs/roadmap.md:3` ("Status: a plan. Nothing is built."), `:55` (ProVerif "Not installed"), `:71` ("Gates held for Bobby: ... any push"), and "Decisions for Bobby" items 1 to 3, which are now settled.
- `CLAUDE.md:15` and `stages/02_build/CONTEXT.md:28`: "no push ... without Bobby's approval". Bobby's standing instruction to push after each reviewed task, and his blanket pre-approval, exist only in the git-ignored ledger. A fresh clone sees a rule the branch's own history breaks.
- `stages/00_design/CONTEXT.md:22` puts review verdicts in `stages/00_design/output/`; they are in `stages/03_verify/output/`. `:31` ("one re-review per revision, then escalate") matches neither the plan (three FAILs) nor what ran.
- `CONTEXT.md:16` says per-target output is git-ignored, but `.gitignore` ignores only `stages/*/output/*/private/`. `stages/03_verify/CONTEXT.md:20` names `output/<slug>/verdict.md`, while the real verdicts are flat files.

*Fix:* one documentation pass over these files. Record Bobby's two standing instructions (push after each reviewed task; the 2026-11-17 pre-approval and the limits the controller read into it) in `decisions.md`, and point `CLAUDE.md` at that entry.

**I-5. The simulator and airtime crates cannot represent the specification's Reticulum profile, and the oversize ruling makes that silent.** Spec §12 gives Reticulum a 465-byte largest frame and P = 249, so a CHUNK frame is 21 + 6 + 249 = 276 bytes. `cairn-airtime` takes a `u8` PHY length and `cairn-sim` caps at `MAX_PHY_PAYLOAD = 255` (`crates/cairn-sim/src/lib.rs:25,132-139`). With `radio: Some(..)`, every Reticulum chunk frame would be counted as `oversize`, sent and lost with zero airtime. A Phase 1 profile test that forgets `assert_eq!(oversize(), 0)` would then measure a channel that loses all of them, or, with retries, would report airtime that is simply wrong. The spec and roadmap never mention `oversize()`; only the sim README and a doc comment do. *Fix (Phase 1, before the conversation suite):* either model split packets for carriers whose MTU exceeds one LoRa packet (RNode splits up to about 508 bytes), or state in the spec that Reticulum airtime is out of scope for the sim. In either case make an oversize frame impossible to miss (see the ruling triage).

**I-6. The suite 1 the specification froze cannot be built for the node today, and no document says so.** Pairing runs on the node (§6; node RNG, X-Wing seeds on the node), and suite 1 includes FrodoKEM-1344 (§2). `decisions.md` records that `frodo-kem-rs` needs `std` and is left out of the bare-metal build, and R11 requires the core to build without `std`. The spec defers only FrodoKEM's speed and memory to Phase 3 (`:1132`). *Why it matters:* Phase 1 will build a pairing core that either leaves FrodoKEM out (a different suite under §2's own rule), runs it somewhere other than the node (which changes the trust model), or breaks R11. *Fix:* add a decision for Bobby next to the existing FrodoKEM one in `decisions.md`, and a line in `docs/status.md`. Neither needs a spec change yet.

**I-7. The freeze and the vectors are protected by convention only.** Nothing in the gate checks the specification's SHA-256 against `decisions.md`. The vector check (`tests/common/mod.rs`, `row.contains(&digest)`) compares against `SOURCE.md`, which the same worker can edit. The rulebook (principle 17, Git rule 13) requires mechanical protection for an oracle, and Phase 1 is planned as a build-down loop whose oracle is `make verify`. *Fix (before Phase 1's loop starts):* add a gate line that checks a committed manifest of frozen hashes (spec, threat model, vector files, the existing test files), plus a pre-commit or Stop hook, or a protected checkout, so that a change to the manifest stops the loop for a human.

**I-8. R1's Phase 0 verification is vacuous for the value it names.** §14 says R1 is verified by "`scripts/check_spec.py` frame sum on 'Frame: message'". The lint checks only that the Bytes column sums to whatever `Total:` says. A specification that changed the tag to 5 bytes and `Total:` to 22 would pass. *Fix:* the lint asserts that the "Frame: message" table exists and totals 21 (one check and one test fixture).

### Minor

1. `crates/cairn-chunk/README.md:5` cites R7 for "rebuilds from any k"; that is R6. `:60` ("which is why the budget is 30") predates the restated R7: the specification's Meshtastic 40% budget is 28, and burst budgets are measured in Phase 1.
2. `crates/cairn-chunk/README.md:66` says "one `Reassembler` per authenticated peer or session", and the Task 6 ruling says "per authenticated peer". Spec §11 says one per session, dropped when the session is replaced, which is stricter and right: with one per peer, pending objects would survive an "accept and replace" re-pairing. Align the README with §11. The roadmap does not state the contract at all; that is fine, because §11 is the authority.
3. Spec §10.5 says emission "restarts at index 0" after index 254, but `Chunker::next_chunk` returns `None` forever. Phase 1 must build a new `Chunker`, which is deterministic and gives the same chunks, or the crate needs a cyclic mode. Note it in the Phase 1 plan.
4. The reassembler accepts any `k` with `object_len <= k * payload`, so `k` may be larger than `ceil(object_len / payload)`. This is harmless behind AEAD, and spec C-06 checks it for Braid objects in Phase 1. Note it in the Phase 1 plan.
5. `Chunker::next_chunk` returns `None` both after index 254 and if parity encoding fails, so the caller cannot tell the two apart. Parity encoding cannot fail for valid `k`; leave it, or return a `Result` in Phase 1.
6. `.gitleaks.toml:9`: `crates/cairn-primitives/tests/vectors/.*\.json` is unanchored and matches subdirectories and names such as `x.json.bak`. Use `^crates/cairn-primitives/tests/vectors/[a-z0-9_]+\.json$`. Also, the ledger's lesson that the secret scan must gate the push has no mechanism in the repository (no hook, no Makefile target).
7. `clippy` never sees `tests/frodo_kat.rs`, because it is cfg'd out without the feature. Add `cargo clippy -p cairn-primitives --all-targets --features pairing-frodo -- -D warnings`.
8. Version requirements outside `cairn-primitives` are caret ranges (`reed-solomon-erasure = "6.0.0"`, `rand_chacha = "0.10.0"`, `proptest = "1"`; the plan fixed 1.12.0). `Cargo.lock` pins all of them at the planned versions, so this matters only together with I-3's `--locked`.
9. Spec §2 sources the ML-KEM sizes from the research notes, against the constraint "copy from the cited primary source". The crate's `kat.rs` confirms them against FIPS 203 Table 3, with its hash in `SOURCE.md`. Cite that in the next revision.
10. The threat model's "Cairn must guarantee" cell for device capture cites H1a and H1b without their bounds (one session, one schedule, absorb queue not modelled). Add "(model bounds: `model/README.md`)".
11. `docs/status.md:28` and `stages/05_wiki/CONTEXT.md:9` carry machine-specific paths (`~/.opam/...`, `~/Documents/wiki`). They are acceptable as instructions, but the status path should become "on the build machine, see model/README".
12. Outside the range, pre-existing in `e4b496f` and already pushed: `research_notes/Quantum safe LoRa messaging/lora_constraints.md:49` contains an absolute scratch path with the user's login name and points to a script that is not in the repository.
13. `Makefile:3-4`: the comment still says "Task 2 adds the two python lines".

## Triage of deferred minors

| Ledger item | Verdict | Note |
|---|---|---|
| T6 pre-flight: `MAX_OBJECT_LEN` 16,384 unreachable (64 x 249 = 15,936) | leave | Spec §2 documents it (review2 N26); C-04 rejects anything longer |
| T1: cargo-deny `license-not-encountered` for BSD-3-Clause | leave | Resolved: today's run prints "licenses ok" |
| T1: Makefile comment omits the python lines | fix before merge | Part of the I-4 documentation pass (Minor 13) |
| T1: stage 00 retry rule disagrees with the plan | fix before merge | Part of I-4; make it match what ran |
| T4: no doc comments on `AirtimeError` and three `LoraParams` fields | leave | Polish |
| T4: dead branches in `packets_per_hour`; `duty_cycle_ppm` > 1,000,000 not rejected | fix in Phase 1 | Reject values above 10^6 before budgets are computed from it |
| T4: no test of CRC off or implicit header; no sweep proving every valid combination is `Ok` | fix in Phase 1 | A cheap sweep over sf, bw, cr, flags and lengths 0..=255 (R9) |
| T5: reorder bound tested on one seed and without loss; statistical tests on one seed; ppm > 10^6 saturates silently | fix in Phase 1 | The Phase 1 suite leans on the sim; add multi-seed checks and reject ppm > 10^6 |
| T5: stream seeds are `seed ^ tag` | leave | Two seeds collide only if they differ by the XOR of two 64-bit tags; sequential seed ranges never do |
| T2a: `LABEL_RE` stops at the first non-matching character (FALSE-PASS RISK) | **fix before merge** | My scan shows revision 5 has no label the lint mis-handles, so the fix will not break the gate. A gate known to pass `cairn/v1/msgV` should not be inherited by Phase 1. Match `cairn/v1/` up to a delimiter, case-insensitively, and report any token outside `[a-z0-9/_-]` as `label_malformed`; add the `msgV` and `MSG` fixtures |
| T2a: `Verified by` accepts `-`, `n/a`, `none` (FALSE-PASS RISK) | **fix before merge** | All twelve §14 cells are substantive today, so the fix is safe. Reject cells made only of dashes or the words n/a, none, tbd or later. Add I-8's R1 check in the same change |
| T2a: an H1 after §15 stays inside §15; a dash-only row is dropped as a separator; no tests for backticked labels, `R01`, `##§3` | fix in Phase 1 | The spec has a single H1, at the top. Add the tests with the next lint change |
| T6: rebuild failures reported as `InconsistentHeader`; payloads cloned during rebuild; code matrix rebuilt on every completion; random proptest rarely passes header validation | fix in Phase 1 | CPU and transient memory matter on the ESP32-S3: cache the matrix per k and move payloads instead of cloning; add an `Internal` error. The header proptest is partly covered by `arbitrary_headers_with_long_streams_never_panic` |
| T6: README "roughly 70 KB" sums to about 74 KB | fix before merge | One word, in the documentation pass |
| T7: temporary `Array` copies of encapsulation randomness not wiped | leave | Stated in the README residuals; upstream API |
| T7: `from_expanded_bytes` is public on a deprecated constructor and maps a secret-key check failure to `InvalidPublicKey` | fix in Phase 1 | Put it behind a `kat` feature or `#[doc(hidden)]`, and give it its own error |
| T7: `keygen`/`encaps` accept any `impl Entropy`, so a caller can skip `CheckedEntropy` | fix in Phase 1 (first task) | Nothing in the type system stops it. Phase 1 should construct the platform source once, wrapped, inside the core, never expose a raw `Entropy`, and add a gate grep that finds exactly one non-test `impl Entropy for`. Changing the signature now would break protected tests that use constant seeds |
| T7: HKDF PRK left on the stack | leave | Upstream; documented |
| T7: `seal` returns an empty `Vec` on failure | fix in Phase 1 | Return `Result`; it cannot fail today, but a frame layer must not be able to transmit an empty "ciphertext" |
| T7: weak vacuity guards in `kat.rs` (the iterated X25519 loop asserts nothing if `iterated` is empty) and `common/mod.rs` (`row.contains(digest)` also matches the upstream column) | fix in Phase 1 | Add new, stricter tests instead of editing protected ones, or get Bobby's approval to edit them |
| T7: `SOURCE.md` notes the FrodoKEM PDF was read with a one-off tool | leave | Sizes are also cross-checked against the KAT record lengths |
| T2: unsourced choices in the frozen text (60 s reply timer doubling to 1 h, 10-minute Pending prompt, S2 mitigation not adopted); reviewer did not re-check revision 4 | fix in Phase 1 | The Phase 1 simulation should measure them; list them in the Phase 1 plan |
| T3: README should list all tables and phases in one place; M1 queries the whole entry; "identifier sid rebound"; P1/P2 optical only; DH-as-KEM; Combine omits ct/pk; co-author line | leave | Each is stated as a bound or judged safe by the model reviewer |
| T3: `make model` rewrites the committed `results.txt` even on a failed run; `compare()` accepts plain booleans | fix in Phase 1 | Write to `target/model/` and copy only on MATCH; remove the bool path |

## Triage of rulings

| Ruling | Agree? | Note |
|---|---|---|
| 1. `git init` on `main`, work on `phase0-foundations` | agree | |
| 2. Task 2 split into 2a, 2b, review, freeze | agree | |
| 3. 2b runs in parallel, restricted paths, no git | agree | |
| 4. Standard tier for implementers **and task reviewers** of Tasks 1, 2a, 4 to 7 | **disagree for the Task 6 and Task 7 reviews** | The plan says "deep tier ... for every review". The owner's usage instruction justifies standard-tier implementers, but the reviews of the hostile-input parser and the cryptographic wrappers are where the plan put deep-tier judgment. The miss in I-1 (KDF hash) is the kind a deep-tier cross-check catches. This review partly compensates; record the deviation in the plan or `CLAUDE.md` |
| 5. Co-Authored-By trailer | agree | |
| T4: delete the placeholder test | agree | |
| T5: oversize frame counts as sent-and-lost, `oversize()` counter | **disagree** | R9 governs the product's decision paths, not a test harness. In a simulator an oversize frame is a caller bug, and silent loss can hide it (see I-5, where it hides a whole carrier profile). Prefer `send` returning `Result`, or a `strict` default that panics, with lossy-oversize as opt-in. At minimum, the Phase 1 harness must assert `oversize() == 0` after every run |
| T5: definition of "overtaken"; buffer drains on `deliver` | agree | |
| T5: `deliver` releases a held frame when nothing is ready | agree | |
| T2a: `check_spec.py` fails when no specification exists | agree | Fail-closed is right |
| T2a: trailer naming the model that wrote the commit | agree | |
| T6: `max_objects` 0, completed-id behaviour, at most k payloads | agree | |
| T6: malformed chunk is `BadHeader` whatever its id | agree | |
| T6: object_id attacks left to the frame layer | agree | Carried into spec §11 items 1 to 3 as required |
| T6: `discard`, 32-byte receive floor, caller contract | agree | Align the "peer or session" wording (Minor 2) |
| T7: RFC-text vectors transcribed by script; large files committed as scripted subsets | agree | |
| T7: a crate or licence problem stops the task for the controller | agree | |
| T2b: §14 column split by script | agree | |
| Freeze under Bobby's blanket pre-approval | agree, with a condition | Reasonable as the working baseline, and `decisions.md` is honest about it. But plan exit criterion 3 and `stages/00_design/CONTEXT.md` say "Bobby approves the freeze", and his open decision (a static FrodoKEM key) could force v0.4. Ask Bobby to ratify revision 5 explicitly before the merge to `main` |
| R7 restated as a rule | agree | I recomputed the table; it is exact |
| Revision 3 by the author, then a scoped check | agree | |
| Task 3 starts in parallel with revision 3 | agree | No query changed, as the reviewer predicted |
| §8 provisional; ML-KEM library decided by a Phase 1 spike | agree | Add I-6 (FrodoKEM std-only) to the same Phase 1 gate list |
| Freeze revision 4 without another reviewer round | agree, with reservation | Proportionate for a one-line S1 fix, but nobody independent has read that diff, including me (outside my scope). The Phase 1 pairing state-machine tests should include the S1 scenario |
| T7: `unicode-ident` per-crate Unicode-3.0 exception | agree | Proc-macro only, so not linked; scoped by name. Combine it with I-2 so the frodo tree is checked too |
| T7: FrodoKEM evaluated at 1344-SHAKE only | agree | |
| `.gitleaks.toml` allowlist by path | agree | Anchor the regex (Minor 6) |
| Revision 5 wording applied by script, freeze carried | agree | I compared the revision 5 statements of P2a, P2b, P2c, M1, H1a and H1b with `model/README.md`; they match what the queries check |
| Task 3 fix round 2 to a standard-tier agent | agree | |
| Role mixing accepted as a stated bound | agree | Carry it into the Phase 1 plan as stated: re-run the role-mixed files with a longer budget and commit the logs |

## Phase 0 exit criteria

| Criterion | Status | Evidence |
|---|---|---|
| `make verify` exits 0 on a fresh clone | met on this checkout; fresh clone not run | Exit 0 at `45c4787` on a clean tree, 56 s. Not run from a fresh clone. On an offline machine with no cached advisory database, the `cargo deny advisories` line may fail closed |
| `make model` exits 0, with H2 false | met by recorded evidence (not re-run) | `model/results.txt`: MATCH on `71f9e33`, H2 and H2b false; no model or checker file changed since |
| `design_review_2.md` has no open BREAK | met | Re-review PASS (N1 closed); later findings were FLAWs, fixed in revisions 3 and 4 |
| `decisions.md` records Bobby's approval of the freeze with its SHA-256 | partly met | The SHA-256 is recorded and matches the file. The approval is the controller's, under Bobby's blanket pre-approval, and `decisions.md` says he did not inspect the text. Needs Bobby's explicit ratification |
| Every R1 to R12 row of spec §14 names a test, a lemma or a later phase | met | Every named test and query exists under that name (table below). R1's lint check is weaker than it reads (I-8) |
| The README states what has not run | not met as written | It has the three statements but also says "the only crate is an empty `cairn-airtime` placeholder", which is false (I-4) |
| An independent verifier writes `phase0_verdict.md` | not met yet | Scheduled after the fix dispatch; the file does not exist |

The plan's "v0.3" is now "v0.3 revision 5", and its fixed R7 numbers became the §10.5 rule. Both changes are recorded in the roadmap, the specification and `decisions.md`, and I do not count either as a miss.

## Requirement traceability

| ID | §14 names | Exists under that name? | Comment |
|---|---|---|---|
| R1 | `check_spec.py` frame sum on "Frame: message"; Phase 1 test | yes | Checks internal consistency only, not the value 21 (I-8) |
| R2 | P1, P2a, P2b, P2c; Phase 1 Combine vectors | yes (`expected.json`, `pairing_p*.pv`) | P2c is matched-session only (revision 5); P2a and P2b run in one orientation without attacker devices |
| R3 | M1; Phase 1 erasure tests | yes (`messages.pv`) | 3 blocks x 2 entries, epoch 0 |
| R4 | H1a, H1b, control H2; Phase 1 state-copy tests | yes (`healing.pv`, plus H2b) | One session, one schedule, absorb queue not modelled |
| R5 | M2; Phase 1 10,000-conversation suite with power loss | yes / deferral | M2 abstracts power loss and tag collisions, so R5's "across power loss" rests on Phase 1 |
| R6 | `any_k_chunks_rebuild`, `fewer_than_k_never_rebuild`, `parity_alone_rebuilds` | yes (`crates/cairn-chunk/tests/roundtrip.rs`) | |
| R7 | §10.5 arithmetic; Task 6 completion tests; Phase 1 epoch simulation and burst measurement | yes (`tests/completion.rs`) | The completion tests use one 12-chunk object at 20 and 30, not the §10.5 budgets. The arithmetic recomputes exactly |
| R8 | Task 4 `cairn-airtime` reference tests | yes (`tests/reference.rs`) | Reference values only; no sweep (deferred minor) |
| R9 | P3, M2, Task 6 `hostile.rs`, Phase 1 one test per §13 row | yes | |
| R10 | Phase 1 store host test; Phase 3 flash dump | deferral | Correct |
| R11 | Phase 0 gate bare-metal build | yes (`Makefile:10`) | Only for the named crates (I-3); the frozen suite's FrodoKEM cannot meet it (I-6) |
| R12 | Phase 0 gate licence check | yes (`Makefile:11`) | Misses feature-gated dependencies (I-2) |

## Declined to judge

- The specification's protocol design line by line (pairing, resync, store, Braid): instructed not to; it had its own reviews. That includes the revision 4 S1 diff.
- The correctness of the ProVerif encodings in `pairing_lib.pvl`, `messages.pv` and `healing.pv` beyond the README's stated bounds: these had their own deep-tier review over two rounds.
- The test-vector JSON contents: they are protected, the tests assert their hashes and counts, and I did not re-download the upstream files.
- Whether `ml-kem` 0.3.4, `x-wing` 0.1.1 and `x25519-dalek` 3.0.0 are constant-time on RISC-V or ESP32: the README disclaims it, and it is a Phase 3 measurement.
- `make model` re-run: instructed not to.
- Whether the advisory database fetch needs the network on a fresh machine: not testable here without changing machine state.
- FrodoKEM's suitability for the suite: Bobby's open decision.
- Performance of chunk rebuild on the target: Phase 3.
- The base commit's research notes and design draft, apart from the one revision 5 paragraph this branch added: outside the range.

## Recommendations for Phase 1

1. First task: reconcile `cairn-primitives` with the spec's hash choices (I-1) and run the incremental ML-KEM library spike. Make FrodoKEM's place in the suite a gate alongside it (I-6).
2. Before the build-down loop starts: mechanical protection of the frozen spec, the vectors and the existing tests (I-7), the gate changes in I-2 and I-3, and the `oversize` decision (I-5 and the ruling).
3. One place constructs `CheckedEntropy` around the platform source; no raw `Entropy` crosses the core's API; a gate check enforces it.
4. Build the §10.5 epoch simulation per carrier with lossy ACKs as the R7 oracle, and compute the expected budgets with the same formula I used (it reproduces the table) as a committed script, so the arithmetic becomes executable evidence.
5. Re-run the role-mixed pairing files with a longer budget and commit their logs; model the absorb queue with a second Braid epoch.
6. Hold back part of the conversation suite from the implementers (roadmap, principle 17); the visible suite will be overfit.

## Assessment

**Ready to merge? With fixes.** The code is sound, fails closed and has honest evidence, and nothing found is unsafe to build on. Before `main`: fix the stale and false records (I-4), make the gate cover what it claims (I-2, I-3, and the two lint false-pass items with I-8), get Bobby's explicit ratification of revision 5, and either land HKDF-SHA-256 or record its absence as Phase 1's first gate (I-1), together with the FrodoKEM bare-metal gap (I-6).

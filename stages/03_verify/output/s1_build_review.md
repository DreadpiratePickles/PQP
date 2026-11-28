# S1-U1 build review (pull request 64): the first internet path

Verdict: PASS WITH FIXES. Reviewed at build tip `24c9cc4` (the fix of S1B-1 to S1B-4). S1B-2 and S1B-3 are closed; S1B-1 and S1B-4 are closed for the faults reported, and the two gaps left are S1B-5 and S1B-6 (Medium). No Critical or High finding is open. Seven new Low findings (S1B-7 to S1B-13).

The interim sections below (tasks 1 and 2, findings S1B-1 to S1B-4) are kept as written at build tip `145f5b7`; their status after the fix is in "Delta review of the fix".

Reviewer: an independent deep-tier session that wrote none of the oracle, the vectors or the build. Not a cryptographer: nothing here certifies the construction.

## Task 1: the delete rule

Every path that puts a (seq, digest) on the delete list or sends DELETE, in `crates/cairn-mailbox/src/client.rs`:

| Path | Line | Condition | Allowed? |
|---|---|---|---|
| deleted-digest set hit | 206-208 | digest equal to one deleted after `Accepted` on an earlier DONE | yes (draft 4.6 step 3) |
| envelope refused | 211-214 | `open_cell` returned E-01, E-02 or E-03 | yes |
| `Accepted` | 233-236 | the core returned `Accepted` | yes |
| `NoTag`, `Kept` | 238 | kept, never listed | yes |
| `NotCommitted` | 239-241 | stops the passes; the list as it stands is sent | yes: only rows above are on it |
| DELETE sent | 252, 263-272 | once per page, after every offer of the page returned | yes |
| digests added to the set | 282-287 | only on DONE, only digests that were `Accepted` | yes |

No path deletes on `NoTag`, `Kept`, `NotCommitted`, after a transport error (a lost FETCH returns before anything is listed; a lost DELETE returns `Link` and adds nothing to the set), after a partial page (cells after a `NotCommitted` are never offered and never listed), or for a cell never offered (only the two pre-offer rows above list one). A power loss in the harness turns every later offer of the cycle into `NotCommitted` (`crates/cairn-accept/src/driver.rs` `Sink::offer`), so nothing more is listed. Termination: `after_seq` takes the last sequence number of each page before the page is processed, and the client refuses a page whose numbers are not strictly above it (Q-06), so each FETCH moves forward; passes stop on a pass without `Accepted` or at `max_cells`; pages stop at 65536.

Evidence (all new probe tests, committed; they pass):
- `crates/cairn-mailbox/tests/s1u1_review_probes.rs`, `review_fuzz_client_against_an_evil_relay_keeps_the_delete_rule`: 400 seeded runs of 12 cycles against a relay that returns mutated answers, wrong statuses, false sequence numbers, damaged cells and random DONE counts, with a core that answers random dispositions (13521 offers, 12349 DELETE entries checked). Every DELETE entry names a cell the relay actually showed, and that cell either fails `open_cell` or carries a frame the core returned `Accepted` for. No panic.
- `review_forty_kept_cells_do_not_starve_a_newer_one`: 40 `NoTag` cells then one acceptable cell; one cycle reaches it through three pages and deletes only it.
- `review_a_lost_delete_never_turns_into_a_later_delete_of_a_notag_cell`; `review_not_committed_deletes_only_what_came_before_it` (Accepted, E-02, NotCommitted, then an acceptable cell: only the first two are deleted, one FETCH).

Task 1 found no deletion the rule forbids. What the rule costs is in S1B-2 and S1B-3.

## Task 2: the end audit's "in doubt" class

Method. A temporary instrumentation of `crates/cairn-accept/src/driver.rs` (reverted with `git checkout -- crates/cairn-accept/src/driver.rs`; not committed). For every offer it recorded the number of medium mutations the call made, the index inside the call at which the seeded power cut struck, whether it was torn, and every later disposition of a frame once it was marked in doubt. Run: the controller's held-out set, `accept --conversations 600 --base-seed 900000 --cell internet-basic` (exit 0, 43204 messages sent, 42976 delivered, 229 cells held, all in doubt).

### (a) Is every in-doubt cell the known case?

Yes, on this run, for the 229 held cells. A receipt commit that returns makes 3 medium mutations (44575 calls) or 4 (767 calls). 744 offers were marked in doubt. Grouped by where the cut struck and what the core said at every later offer of the same frame:

| Cut at mutation (0-based) | Torn | Later dispositions | Offers |
|---|---|---|---|
| 0 | no / yes | `Accepted` | 147 / 129 |
| 1 | no / yes | `Accepted` | 115 / 117 |
| 2 | no / yes | `Accepted` (4-mutation commits) | 6 / 1 |
| 2 | no / yes | `NoTag` only | 106 / 120 |
| 3 | no / yes | `NoTag` only | 2 / 1 |

The 229 offers that were `NoTag` at every later offer are exactly the 229 held cells, and each was cut at the last mutation of its commit (index 2 of a 3-mutation commit, or 3 of a 4-mutation one): the destruction of the old key slot, after which the new state is durable (the core's own comment on `on_carrier_with_disposition`, `crates/cairn-core/src/node/carrier.rs` lines 50-55). After the reboot the frame's tag is no longer held, so the body is never released. 515 in-doubt offers were cut earlier, re-offered after the reboot and accepted; they are not held at the end. On this run the class held nothing else.

Two corrections to the builder's wording: the class is not about torn writes (107 of the 229 were not torn), and there is no doubt left at the end: every one of them was `NoTag` when offered again.

### (b) Can a real defect hide in the class?

Yes. The class excuses any frame whose offer returned `NotCommitted` in a call that rebooted, whatever happens to it afterwards. Five faults were planted in the same temporary instrumentation (environment switch, reverted) and run on 200 held-out seeds (900000 to 900199). Honest baseline on those seeds: exit 0, 14845 sent, 14759 delivered, 87 held in doubt.

| Fault | Delivered | Held | Violations | Caught? |
|---|---|---|---|---|
| F1: a frame that met a power cut during its offer is never offered to the core again (the client's view is `NoTag`) | 14599 (160 more lost) | 253, all "in doubt" | 0, exit 0 | **No** |
| F2: the first frame accepted after each reboot is reported `Kept` to the client, so its cell is never deleted | 14759 | 571 (484 of an accepted frame) | 0, exit 0 | **No** (allowed residue by the plan's text) |
| F3: the first frame offered after each reboot is dropped for good by the core (often the in-doubt frame itself) | 14540 | 183 | 136 of 200 conversations | Partly: the drop is hidden whenever the dropped frame was the in-doubt one |
| F4: as F3, but never the in-doubt frame | 14494 | 87 | 200 of 200 | Yes |
| F5: `NotCommitted` in a rebooting call reported to the client as `Accepted` (deleted) | 14599 | 0 | 151 of 200 (`CellDeletedUnaccepted`) | Yes |

F1 is the case the task names: a frame the core would still accept after the reboot, which the client never re-offers. It loses 160 more messages than the honest run and the cell reports "0 conversations with violations". F5 shows the second invariant (`CellDeletedUnaccepted`) is sound and is not loosened by the class.

### (c) Is "in doubt" an honest name?

No. Every in-doubt cell at the end is a lost message: its body was never delivered and never can be. On the 600 held-out seeds, 229 cells were in doubt and 43204 - 42976 = 228 messages were not delivered (one held frame is presumably not an application message; not traced). The probe `review_in_doubt_cells_are_undelivered_messages` (committed, passes) shows on seeds 1 to 40 that a conversation without an in-doubt cell delivers every message, and that the shortfall equals the in-doubt count within one. The summary line says "229 in doubt after a power loss in their receipt" and does not say "lost". `crates/cairn-accept/README.md` says the frame's cell "stays until retention (draft 4.6 "Residue")", but draft 4.6's residue is a frame that was delivered; these were not. No README says that a message can be lost at a power cut during its receipt.

For scale, the loss is not new in S1-U1: the sim carrier on the same 200 seeds (`accept --loss 0 --model independent`) delivers 14595 of 14845, fewer than the mailbox's 14759, because the sim channel does not keep a frame after a failed receipt. It is the core's "NotCommitted and consumed" case (S1-U1a decision 2). What S1-U1 adds is an audit class that hides it and a summary that does not name it.

## Findings (so far)

### S1B-1 (High). The in-doubt class can hide lost messages that are not the known case.
- Where: `crates/cairn-accept/src/driver.rs`, `Sink::offer` (the `NotCommitted && client_reset` branch) and the audit loop that pushes `MailboxHeld { accepted: held.accepted || held.in_doubt }`; `crates/cairn-accept/src/mailbox.rs` `held()`.
- Evidence: planted fault F1 above (160 extra messages lost, exit 0); F3 partly hidden.
- What to do: excuse a held cell only when the known case is shown, not assumed. For example, at the end offer each in-doubt frame to its node once more and require `NoTag` (any `Accepted` or `Kept` is a violation: a frame the core would still take), or record that the cut struck the last mutation of the commit. Count these cells as lost messages, not as held cells.

### S1B-2 (Medium). "In doubt" names a lost message; no summary or README says messages are lost.
- Where: `crates/cairn-accept/src/bin/accept.rs` (the `held_note` line), `crates/cairn-accept/README.md` (the "in doubt" paragraph), `crates/cairn-mailbox/README.md` and `crates/cairn-relay/README.md` ("What it does not give").
- Evidence: (a) and (c) above.
- What to do: rename the class (for example "lost at a power cut in the receipt commit"), print it as lost messages in the summary, correct the README's "torn" and "Residue" wording, and add one sentence to each crate README: a message can be lost for good when the power is cut in the last step of its receipt commit.

### S1B-3 (Medium, for the controller). Draft 4.6's "a power loss anywhere in the cycle loses no message" and property MB8 are false with today's core.
- Where: `docs/spec-drafts/v0.4/internet-slice.md` section 4.6 (paragraph after step 7) and section 9 MB8.
- Evidence: 228 of 43204 messages lost on the 600 held-out seeds, each at a cut in the last mutation of the receipt commit.
- What to do: either the core releases (or makes recoverable) a body whose commit is durable although the call reported failure, or the draft states the loss. Not the builder's to fix.

### S1B-4 (Low). The end audit cannot see a client that never deletes accepted cells.
- Where: as S1B-1.
- Evidence: F2 (484 held cells of accepted frames, exit 0). The plan allows such residue, but no honest held-out conversation produced one (0 of 229).
- What to do: report the accepted-held count as a number to watch, or fail when it is above the residue the draft names (a re-put after a reboot).

## Delta review of the fix (build tip `24c9cc4`, merged into this branch)

Read: `crates/cairn-accept/src/{driver,mailbox,checker}.rs`, `src/bin/accept.rs`, the new `tests/internet_audit.rs`, the three READMEs, and the draft's two dated corrections (draft 4.6 and MB8). The design note `stages/00_design/output/s1_internet_slice_design.md` has no correction and needs none: it does not repeat the "loses no message" sentence. Run: `accept --conversations 600 --base-seed 900000 --cell internet-basic` on the fix, exit 0, 43204 sent, 42976 delivered, 229 held, all "lost at a power cut in the last step of their receipt's commit", 0 re-put, 0 unexplained. This matches my interim measurement cell for cell.

The new rule (`mailbox::classify`): after the drain every held, never-accepted frame is offered to its node once more. Accepted before and still held is `CellNeverDeleted`, unless the cell was re-put after a delete and the reader's RAM set no longer holds it (`RePutResidue`, allowed). Accepted at the end is `CellNotReoffered`. `NoTag` at the end with a recorded cut at mutation index 2 or later (`COMMIT_MIN_MUTATIONS - 1`) is `LostAtCommit`, allowed and counted. Anything else is `CellNeverAccepted`.

### Status of S1B-1 to S1B-4

| Finding | Status | Evidence |
|---|---|---|
| S1B-1 | **Closed for the faults reported; narrowed, not closed, in general** | F1 is now caught on 112 of 200 seeds and F3 on 181 (`tests/internet_audit.rs` pins caught seeds). The new probe `review_uncaught_f1_and_f3_seeds` (committed, passes) checks every uncaught seed against the honest run: of F1's 88 uncaught seeds, 87 deliver the same and hold the same cells (F1 had nothing to do there: no cut at index 0 or 1), and **one, seed 900115, is a miss**: F1 leaves cell (queue 1, seq 1) held that the honest run accepted, and the audit excuses it as lost at commit. F3's 19 uncaught seeds are all harmless (same delivery, same held cells). See S1B-5. |
| S1B-2 | Closed | The summary line now says "frames lost at a power cut in the last step of their receipt's commit, each a message or a RESYNC (state saved, body never released ...)". All three READMEs carry a "A message can be lost at a power cut during its receipt" paragraph. The "torn" and "Residue" wording is gone. The field `HeldCell::in_doubt` keeps its old name, documented as kept for committed tests (cosmetic). |
| S1B-3 | Closed (documentation) | Dated corrections in draft 4.6 and MB8 state the loss and the measured 228 of 43204. The loss itself remains (core, v0.3 7.4); not this unit's to fix. |
| S1B-4 | **Closed for F2; reopened in another form** | F2 now fails 200 of 200. But the new re-put excuse is unbounded: see S1B-6. |

### Two new planted faults of my own

Both by temporary, environment-gated edits of `crates/cairn-accept/src/driver.rs` (and, for G2, one line of `crates/cairn-mailbox/src/client.rs`), reverted with `git checkout -- <file>`; not committed. Run on the 600 held-out seeds; honest baseline as above.

| Fault | Aimed at | Result | Caught? |
|---|---|---|---|
| G1: a frame whose offer met a cut at mutation index 2 or later is never offered to the core again | the threshold | exit 1: 2 conversations with `CellNotReoffered` (seeds 900075, 900174); 5 more cells excused as "lost at commit" that the honest run accepted (seeds 900115, 900349, 900401, 900486, 900563). Messages delivered unchanged (42976), so on these seeds the excused frames were not application messages (most likely RESYNCs) | 2 of 7 |
| G2: the sender re-puts every frame once more later (an outbox re-release, which the draft allows), and the reader's client never fills its deleted-digest set (`self.deleted.push_back` removed) | the re-put excuse | exit 0, 0 violations, **44059 cells held as "copies of accepted frames re-put after a delete"**. With the honest client and the same re-puts: 12 such cells (after reboots, the legitimate residue). The client mutant alone, without re-puts, is invisible to the cell (honest runs re-put nothing: 0 of 600). | No |

### Is "mutation 2 or later" right for every committing frame?

No. The constant is the shortest receipt commit (3 mutations), so index 2 is the last step only for a 3-mutation commit. On the held-out run, 767 accepted receipts made 4 mutations, and my interim measurement saw 7 offers cut at index 2 of a 4-mutation commit that were accepted when re-offered: the frame was still acceptable. The s1a build's per-cut record (a DATA_RK proposal of 7 mutations, consumed from cut 3; halting frames and promotions of 6, consumed from cut 2) makes the same point. The rule leans on the end re-offer to catch a client that skips such a frame (`CellNotReoffered`), and that works only while the frame is still acceptable at the end. After the drain the receive state has moved on, and a skipped frame can be `NoTag` by then. G1 shows it: 5 of 7 skipped acceptable frames were excused. A cut at mutation 2 of a DATA_RK receipt is exactly this case: if the client never re-offers it, the audit excuses it when the frame has gone stale by the end, and catches it only when it has not.

### Is the summary line honest now?

Mostly. It names the loss and says what it is. Two gaps: it counts frames, not messages (the 600-seed run's 229 includes one RESYNC; the line says "each a message or a RESYNC" but gives no split), and the "lost at commit" count can include frames that were not lost at a commit at all (S1B-5).

### S1B-5 (Medium). "Lost at commit" is decided by a threshold that is wrong for longer commits and by an end re-offer that comes too late.
- Where: `crates/cairn-accept/src/mailbox.rs` `COMMIT_MIN_MUTATIONS` and `classify` (the `FinalOffer::NoTag` arm); `crates/cairn-accept/src/driver.rs` `audit_held_cells` (the re-offer after the drain).
- Evidence: G1 (5 of 7 skipped, still-acceptable frames excused); F1's seed 900115; 767 four-mutation commits and the s1a per-cut record.
- What to do: decide the class from the frame's **first offer after the reboot**, not from the end. The harness already offers each cut frame again at the next cycle (or can do it itself right after the reboot): excuse the cell only if that first re-offer returned `NoTag`. Then no mutation-count constant is needed, and a client that skips the frame is caught whatever the commit's length.

### S1B-6 (Medium). The re-put excuse hides a client that never deletes re-put copies.
- Where: `crates/cairn-accept/src/mailbox.rs` `classify` (`held.reput && held.forgotten`) and `held_frames` (`forgotten` is "the reader's current RAM set does not hold the digest").
- Evidence: G2, 44059 excused cells, exit 0. "Forgotten" is true for a client whose set is broken as well as for one that rebooted. Honest runs never re-put, so the excuse is never exercised by the cell as it stands.
- What to do: excuse a re-put copy only if the reader rebooted between the DELETE of the earlier copy and the arrival of this one (record the reader's boot count at each delete), and add a re-releasing sender to the cell so the excuse is exercised.

## Task 3: the cell codec against R7-C10

Item by item, `crates/cairn-mailbox/src/cell.rs`:

| R7-C10 item | Code | Result |
|---|---|---|
| 1, labels | lines 12-22: the six byte strings | equal to the ruling's table; each used for its own purpose only |
| 3, derivations | `CellKeys::derive`, `expand32`: `hkdf_expand_sha256(queue_secret, label, 32)` for `send_cap`, `k_env`, `k_nonce`; `send_verifier`/`recv_verifier` as `SHA-256(label \|\| cap)` | as ruled |
| 4, layout | `seal_cell`: nonce = first 12 bytes of `HMAC(k_nonce, u32(len) \|\| frame)`; plaintext `u16(len) \|\| frame \|\| zeros` to `cell_len - 28`; cell = nonce `\|\|` AES-256-GCM-SIV output (ciphertext then tag) | as ruled; final length checked equal to `cell_len` |
| 5, AAD | `cell_aad`: label `\|\|` `send_id` `\|\|` `u16(cell_len)` big-endian | as ruled |
| 7, open order | `open_cell`: length (E-01), AEAD (E-02), `frame_len` range (E-03), padding (E-03) | as ruled; every slice is `get`-checked |
| 8 and 4, lengths | seal refuses `cell_len < 212` and frames outside 21 to `cell_len - 30`; open refuses `frame_len` outside the same range | as ruled; open does not refuse `cell_len < 212` (harmless: such a queue is never created) |

Recomputation (reviewer's own script, `python3.11 -I recompute_cells.py cell_vectors.txt gen_cell_vectors.py`, kept outside the tree; exit 0, 0 mismatches). For both `[derive]` sections and all six `[cell]` sections (`cell_len` 212 and 512, minimum, middle and maximum frames) it recomputed `send_cap`, `k_env`, `k_nonce`, both verifiers, the AAD, the nonce, the plaintext and the digest with `hashlib` and `hmac` only (HKDF-Expand written out from RFC 5869), from labels copied from the ruling's table. All match the file. The AES-256-GCM-SIV ciphertext and tag were recomputed with the committed generator's own `Siv` class (the same system OpenSSL 4.1.0 through `ctypes`) and match. **That AEAD check is not independent**: it is the generator's implementation run twice. The only second implementation is the crate's own (RustCrypto, through `cairn-primitives`), which reproduces the file in the oracle units `s1_cell_known_answers_at_212_and_a_larger_length` and `s1_cell_matches_the_independent_construction` (both pass). Vector file and generator hashes match `SOURCE.md` (`7fe55e9f...`, `0160a2c0...`).

Misuse checks. No key serves two purposes: `k_env` only keys the AEAD, `k_nonce` only the HMAC, `send_cap` is only a bearer value and its verifier input (mutant m24, the nonce keyed by `k_env`, is killed). The nonce can repeat under one `k_env` only for the same frame, which gives the same plaintext and the same cell (deterministic by design, R7-C10 item 6); two different frames share a nonce only by a 96-bit HMAC truncation collision. Whether this is acceptable under AES-256-GCM-SIV is open question C2, for a cryptographer; I certify nothing about it. Nothing attacker-chosen reaches a length or an index unchecked: the relay's cell length is fixed by the client's own `cell_len` in `parse_response`, and `frame_len` is range-checked before the slice. Constants: every protocol size in `cell.rs` and `wire.rs` is cited to R7-C10 or a draft table; two duplicates are typed again rather than shared (`MIN_FRAME_LEN` in `client.rs` line 30; the 30-byte overhead in `crates/cairn-accept/src/mailbox.rs`, `max_frame.checked_add(30)`): see S1B-10.

## Task 4: robustness (R9)

Source scan of `crates/cairn-mailbox/src` and `crates/cairn-relay/src`: no `unwrap`, `expect`, `panic!` or unchecked index; every slice is a `get`; arithmetic on parsed values is bounded by a u8 or u16 field or checked (`checked_add` on lengths, `next_seq`); allocations are bounded by the request or response actually received (the client's `Vec::with_capacity(count)` has `count <= 16`; the relay allocates a FETCH answer of at most 16 cells of the queue's own `cell_len`).

Fuzz probes (committed, pass):
- `crates/cairn-mailbox/tests/s1u1_review_probes.rs` `review_parse_response_never_panics_and_ok_has_the_exact_length`: 20000 random and mutated answers over seven `cell_len` values, including 0, 1 and 27. No panic; every `Ok` has exactly the length its status gives.
- same file, `review_fuzz_client_against_an_evil_relay_keeps_the_delete_rule` (task 1).
- `crates/cairn-relay/tests/s1u1_review_probes.rs` `review_fuzz_relay_requests_no_panic_and_refusals_change_nothing`: 6000 random and mutated requests (bit flips, truncation, extension, count and length bytes, op byte) against a relay holding two queues, one at quota. No panic; every answer that is not a new CREATED, a STORED with `dup` 0 or a DONE above 0 leaves the store byte-for-byte unchanged with no commit; every change is exactly one commit; after each request: no queue above quota, sequence numbers strictly increasing and below `next_seq`, no digest stored twice, every cell of the queue's length.

No finding under task 4.

## Task 5: secret handling

- Wiped on drop: `send_cap`, `k_env`, `k_nonce` (`CellKeys`, `SecretBytes`), `recv_cap` (`RecvQueue`, `SecretBytes`). `queue_secret` enters only as `&SecretBytes` and the derive buffer is zeroized. Request buffers carrying a capability are zeroized after each exchange (`client.rs` lines 168, 271, 351).
- Constant time: the relay compares verifiers through `SecretBytes` equality (`subtle`), after computing the presented verifier before the lookup.
- `Debug`: `SecretBytes` prints `SecretBytes(..)`; no error type carries a secret; no `Debug` of a request.
- The relay stores verifiers only (`QueueRecord`), never a capability.

Findings: S1B-7 (the in-process link keeps every request, capabilities in clear), S1B-8 (non-constant-time lookup by `recv_verifier` and early-exit identifier lookups), S1B-9 (`CellKeys` hands out `k_env` and `k_nonce`).

## Task 6: the relay's state machine

Checked against draft 4.3 in `crates/cairn-relay/src/relay.rs`: any request (unknown op, short) SIZE first (lines 139-148); CREATE C1 to C5 in order (217-279), the repeat compared as requested including the token; PUT lookup before length (287-303), duplicate before quota (305-312), sequence number from the stored `next_seq`, STORED only after `commit` returned (322-325); FETCH size checks before lookup (340-353), strictly above `after_seq`, lowest first, at most `max_cells`, nothing changed; DELETE size before lookup, seq and digest both required, a repeated entry erased once, DONE after the commit. Crash injection: `CrashPoint::BeforeCommit` and `AfterCommit` give no answer; a crashed relay answers nothing until `restart`. Deduplication is per queue by SHA-256 of the cell. Quota never evicts. `next_seq` never decreases, and `MemStore` refuses a non-rising sequence number. Capability separation: probe `review_capabilities_are_not_interchangeable` (the receive capability on either identifier cannot PUT; the send capability on either identifier cannot FETCH or DELETE) and `review_quota_never_evicts_and_seq_is_never_reused` both pass. No finding under task 6 beyond the mutation results below.

## Task 7: the oracle's weakest units

- **Cell (18 units): strong.** All 12 cell mutants that change behaviour were killed (AAD without `send_id` or `cell_len`, round-1 label, padding, `frame_len` minimum, nonce without LP or keyed by `k_env`, one verifier domain, no E-01, a 20-byte frame sealed). The one survivor (m22) is equivalent.
- **Relay (41 units): strong on the state machine.** All 11 relay mutants that reach the relay's requests were killed. Weak point: nothing tests that `MemStore::commit` is all or nothing when a later change of one commit fails (r11 survived). The relay never sends such a commit, so this matters only for another caller of the public `Store`.
- **Client (22 units): strong on the delete rule, weak on response checks.** Every delete-rule mutant (m01 to m09, m11, m15, m16) was killed. The client's checks of what the relay answers are barely pinned: no unit sends a CELLS answer with a sequence number equal to `after_seq` or repeated (m12), a page above a `max_cells` below 16 (m13), a DONE above the count named (m14), or a response with trailing bytes (m27, killed only by this review's parser fuzz). The weakest units are therefore `s1_client_a_wrong_length_cell_in_an_answer_is_not_acted_on` (the only Q-06 unit, and it checks length only) and `s1_client_a_lost_delete_never_loses_or_over_deletes` (it never gives a wrong DONE).
- A plausible wrong client that skips every Q-06 check except length passes all 22 client units. It could not break the delete rule (the relay erases only exact (seq, digest) pairs), but it accepts what draft 8.3 says to refuse.

## Task 8: mutation pass

45 hand mutants, each applied alone, the narrowest tests run (`cargo test --manifest-path conformance/Cargo.toml --locked --test s1`, then `cargo test -p cairn-mailbox -p cairn-relay --locked`; for the audit `cargo test -p cairn-accept --release --locked --test internet_audit --test internet_basic --test s1u1_review_probes`), first failure recorded, file restored with `git checkout -- <file>`. Runner kept outside the tree. **39 killed, 2 equivalent, 4 survived at first and are now killed by new review probes** (rerun after the probes were added: all 4 killed).

| # | Mutant | File | Result | First killer |
|---|---|---|---|---|
| m01 | delete on `NoTag` | client.rs | killed | `s1_client_never_deletes_on_notag_and_accepts_at_a_later_cycle` and 3 more |
| m02 | delete on `Kept` | client.rs | killed | `s1_client_never_deletes_on_kept` |
| m03 | keep going after `NotCommitted` | client.rs | killed | `s1_client_not_committed_ends_the_cycle_after_deleting_only_what_was_eligible` |
| m04 | delete the `NotCommitted` frame | client.rs | killed | same |
| m05 | fetch an unserved session | client.rs | killed | `s1_client_does_not_fetch_a_session_the_node_does_not_serve` |
| m06 | skip the deleted-set check | client.rs | killed | `s1_client_deleted_digest_set_deletes_a_reput_cell_without_offering_it` |
| m07 | deleted set never filled | client.rs | killed | same |
| m08 | deleted set of 1 | client.rs | killed | `s1_client_deleted_digest_set_holds_the_last_n_digests` |
| m09 | a single pass | client.rs | killed | `s1_client_passes_reoffer_kept_frames_while_a_pass_makes_progress` |
| m10 | no `max_cells` pass bound | client.rs | **equivalent** | a page holds at most `max_cells` frames and a continuing pass accepts at least one, so the bound is never what stops the loop |
| m11 | `after_seq` never advances | client.rs | killed | `s1_client_pages_with_after_seq_and_keeps_cells_across_cycles` |
| m12 | Q-06 accepts an equal or repeated seq | client.rs | survived, now killed | review `review_q06_a_repeated_or_non_rising_seq_is_not_acted_on` |
| m13 | no "count above `max_cells`" check | client.rs | survived, now killed | review `review_q06_a_page_above_max_cells_is_not_acted_on` |
| m14 | DONE above the count accepted | client.rs | survived, now killed | review `review_a_done_above_the_count_is_a_bad_response` |
| m15 | E-refused cells not deleted | client.rs | killed | `s1_client_deletes_envelope_refused_cells_and_never_offers_them` |
| m16 | set filled before DONE | client.rs | killed | `s1_client_deleted_digest_set_holds_the_last_n_digests` |
| m17 | AAD without `send_id` | cell.rs | killed | `s1_cell_e02_other_send_id_cell_len_or_secret` |
| m18 | AAD without `cell_len` | cell.rs | killed | same |
| m19 | AAD label `cairn/v1/mbx/cell` | cell.rs | killed | known answers |
| m20 | no padding check | cell.rs | killed | `s1_cell_e03_a_nonzero_padding_byte` |
| m21 | no `frame_len` minimum on open | cell.rs | killed | `s1_cell_e03_frame_len_below_the_minimum` |
| m22 | open allows `frame_len` = `cell_len - 29` | cell.rs | **equivalent** | the frame slice then runs past the `cell_len - 28` plaintext and `get` gives E-03 |
| m23 | nonce without LP | cell.rs | killed | `s1_cell_known_answers_at_212_and_a_larger_length` |
| m24 | nonce keyed by `k_env` | cell.rs | killed | same |
| m25 | one verifier domain | cell.rs | killed | `s1_cell_verifiers_are_separate_domains` |
| m26 | no E-01 length check | cell.rs | killed | `s1_cell_e01_wrong_length` |
| m27 | parser ignores trailing bytes | wire.rs | killed (by review probe only) | review `review_parse_response_never_panics_and_ok_has_the_exact_length` |
| m28 | seal accepts a 20-byte frame | cell.rs | killed | `s1_cell_seal_refuses_what_it_must_not_put` |
| r01 | no deduplication | relay.rs | killed | `s1_relay_put_p3_the_same_cell_twice_is_stored_once` |
| r02 | quota one over | relay.rs | killed | `s1_relay_put_p4_quota_and_nothing_is_evicted` |
| r03 | no quota | relay.rs | killed | same |
| r04 | PUT length unchecked | relay.rs | killed | `s1_relay_put_p2_wrong_cell_length_is_size` |
| r05 | PUT answers before commit | relay.rs | killed | `s1_relay_a_crash_never_acknowledges_what_it_did_not_commit` |
| r06 | DELETE ignores the digest | relay.rs | killed | `s1_relay_delete_needs_the_matching_seq_and_digest` |
| r07 | FETCH includes `after_seq` | relay.rs | killed | `s1_relay_fetch_after_seq_skips_lower_cells` |
| r08 | CREATE never CONFLICT | relay.rs | killed | `s1_relay_create_c3_a_different_request_for_the_same_queue_is_conflict` |
| r09 | PUT skips the capability | relay.rs | killed | `s1_relay_put_p1_unknown_or_wrong_capability_is_noqueue` |
| r10 | sequence number from the cell count (reuse) | relay.rs | killed | `s1_relay_put_sequence_numbers_are_never_reused_after_a_delete` |
| r11 | store commit not atomic | store.rs | survived, now killed | review `review_memstore_commit_is_all_or_nothing` |
| r12 | DELETE answers before commit | relay.rs | killed | `s1_relay_crash_between_delete_and_its_answer` |
| a01 | lost-at-commit threshold loosened to any cut | mailbox.rs | killed | `the_audit_rule_sorts_each_held_cell` |
| a02 | re-put excuse without "forgotten" | mailbox.rs | killed | same, and `f2_...` |
| a03 | `CellNotReoffered` excused | mailbox.rs | killed | same, and `f3_...`, `f4_...` |
| a04 | no gone-unaccepted check | mailbox.rs | killed | `f5_a_cut_reported_accepted_fails_the_cell` |
| a05 | `NoTag` at the end not required | mailbox.rs | killed | `the_audit_rule_sorts_each_held_cell` |

Note: a01 and a05 are killed only by the unit test of `classify`, not by any conversation. On the held-out cells the threshold makes no difference to the honest run: every cut that leaves a frame held was at the last mutation.

## Task 9: the READMEs' claims

All three say "Experimental" in their first lines and say there is no link handshake. `cairn-mailbox` says the relay sees "who writes to which queue, and when"; all three now say a message can be lost at a power cut during its receipt. Sentences that say more than the mechanism gives (S1B-12):
- `cairn-mailbox/README.md` and `cairn-relay/README.md`: "the relay's copy can no longer be opened". The cell still opens under `k_env`. What fails is the core, which gives `NoTag`. Say "can no longer be accepted".
- `cairn-relay/README.md`: "The relay sees which queue each request names, when". This omits who (the source of each connection, since there is no link). It also says "Capabilities are compared in constant time", but what is compared is their verifiers.
- Neither crate README says the plain consequence of having no link: every FETCH and DELETE carries `recv_cap` in the clear, so anyone on the path can read every cell's ciphertext and delete every cell.
- `cairn-accept/README.md` "Not shown" does not mention that the cell re-puts nothing, so the re-put excuse is never exercised (S1B-6).

## Task 10: gates

| Command | Exit | Result |
|---|---|---|
| `make accept-smoke` | 0 | five cells; `internet-basic` 50 conversations, 3986 sent, 3966 delivered, 0 violations, 21 frames lost at commit (20 messages and 1 non-message frame) |
| `make conformance-done` | 0 | every milestone's done tests pass, `s1` 81, `s1a` 27 |
| `shasum -a 256 -c stages/02_build/loop/<m>/oracle.sha256` for c7, c8, c9, f0, m3, m4a, m4b, s1, s1a | 0 each | |
| `cargo clippy -p cairn-mailbox -p cairn-relay -p cairn-accept --all-targets --locked -- -D warnings` (the `make verify` workspace line restricted to these crates) | 0 | after one fix of a hex literal in the relay probe |
| `cargo fmt --check -p cairn-mailbox -p cairn-relay -p cairn-accept` | 0 | |
| `accept --conversations 600 --base-seed 900000 --cell internet-basic` (fix) | 0 | 229 lost at commit, 0 re-put, 0 unexplained |
| review probes: `cargo test -p cairn-mailbox -p cairn-relay --locked --test s1u1_review_probes` | 0 | 8 and 4 pass |
| review probes: `cargo test -p cairn-accept --release --locked --test s1u1_review_probes` | 0 | 3 pass, 1 ignored (`review_plan_audit_no_never_accepted_cell_at_the_end`: shows the plan's literal pass rule fails the honest cell, because of lost-at-commit cells) |

`make verify` was not run (instruction).

## Further findings

### S1B-7 (Low). The in-process link keeps every request, with its capabilities, in the clear for its whole life.
- Where: `crates/cairn-relay/src/link.rs` line 65 (`self.requests.push(request.to_vec())`), exposed by `requests()`.
- Evidence: reading. Every PUT holds `send_cap` and every FETCH and DELETE holds `recv_cap`. This undoes the client's `request.zeroize()`.
- What to do: test-only transport; either drop the log or keep it only behind an explicit test switch, and say so in the README.

### S1B-8 (Low). Two lookups are not constant time.
- Where: `crates/cairn-relay/src/store.rs` line 217 (`find_by_recv_verifier`, `==` on the verifier, used by CREATE step 3); the identifier lookups before the constant-time verifier comparison (`relay.rs` lines 291-296, `find_recv`).
- Evidence: reading. The answers are the same (NOQUEUE either way), but the time differs between an unknown identifier and a known one with a wrong capability, and CREATE timing depends on a stored verifier's prefix. A verifier alone grants no FETCH, so the impact is small.
- What to do: note it for the networked relay (S1-U4); compare verifiers with `SecretBytes` there too.

### S1B-9 (Low). `CellKeys` hands out `k_env` and `k_nonce`.
- Where: `crates/cairn-mailbox/src/cell.rs` lines 106-114.
- What to do: no caller outside tests needs them; make them `pub(crate)` or test-only.

### S1B-10 (Low). Two constants are typed again instead of shared.
- Where: `crates/cairn-mailbox/src/client.rs` line 30 (`MIN_FRAME_LEN`, duplicate of `cell.rs`); `crates/cairn-accept/src/mailbox.rs` `max_frame.checked_add(30)`.
- What to do: export the codec's constants and use them.

### S1B-11 (Low). The client's response checks are not pinned by the oracle.
- Where: `conformance/tests/s1/client_units.rs` (see task 7).
- Evidence: mutants m12, m13, m14 survived the 81 units, and m27 was killed only by a review probe; r11 survived in the store.
- What to do: the five review probes now pin them (`crates/cairn-mailbox/tests/s1u1_review_probes.rs`, `crates/cairn-relay/tests/s1u1_review_probes.rs`); the controller may want equivalent oracle units at the next oracle revision.

### S1B-12 (Low). README wording (task 9).

### S1B-13 (Low). The cell has no reordering, no duplication and no re-put.
- Where: `crates/cairn-accept/src/driver.rs` (mailbox carrier); stated in `cairn-accept/README.md` "Not shown" for reordering only.
- Evidence: honest held-out runs re-put 0 cells, and the pass logic is reached only by the client units.
- What to do: add a re-releasing, reordering mailbox to the cell (it would also exercise S1B-6's excuse).

## Can the fixed audit still hide a lost message?

Yes, in a narrow way. The fixed audit catches every lost message that the core would still accept at the end (`CellNotReoffered`) and every one with no cut on record (`CellNeverAccepted`). What remains excused is a frame that met a cut at mutation index 2 or later and is `NoTag` when offered again after the drain. For 3-mutation commits that is exactly the honest loss. For longer commits (4-mutation receipts here; 6 and 7 for halting frames, promotions and DATA_RK proposals in the s1a record), index 2 is not the last step: the frame can still be acceptable after the reboot. If a client then skips it and the drain moves the receive state past it, the audit calls it "lost at commit". G1 showed 5 such frames on 600 seeds, and F1 one more (seed 900115). On those seeds no application message was lost (the frames were not messages), so I found no hidden lost message, but nothing in the rule rules one out. Deciding the class from the frame's first re-offer after the reboot (S1B-5) would close it. Separately, the re-put excuse cannot hide a lost message (the frame was accepted), but it hides a client that never deletes re-put copies (S1B-6).

## What this review did not cover

- The construction's security (open questions C2 and C3): not a cryptographer.
- `make verify` (instruction), a second machine, a second AES-256-GCM-SIV implementation for the vectors.
- The core's receipt commit itself (why a durable commit returns failure): S1-U1a's and the core's.
- The link, control messages, descriptors, rotation, retention, CLOSE and DESTROY: later units.
- The relay under concurrency (one `Mutex`, in-process only).

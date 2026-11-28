PASS WITH FIXES (6 findings: 0 high, 1 medium, 3 low, 2 informational)

# C9 build (plan unit U6, crate `cairn-delivery`, ruling R7-C9): Stage E build review

Reviewed: branch `pqp/c9-build`, tip `a910723` (`a9107238b0f788a21365c112bd52a44b30188fc0`), against `origin/P=QP` (`git diff origin/P=QP...origin/pqp/c9-build`: the new crate, the six holder methods in `crates/cairn-core/src/node.rs`, `crates/cairn-core/tests/holder_rng.rs`, the outbox tests appended to `conformance/tests/m2_heap_scan.rs`, docs, `protected.sha256`, both lock files). Read: `CLAUDE.md`; R7-C9 (`stages/00_design/output/revision7_rulings.md`); `stages/00_design/output/u6_outbox_design.md`; `stages/03_verify/output/c9_oracle_review.md` (both sections); `stages/02_build/loop/c9/progress.md`; for question 4 the core's seal path (`crates/cairn-core/src/frame.rs` `seal_with`, `crates/cairn-primitives/src/aead.rs` `try_seal`, `aead` 0.6.1 `Aead::encrypt`, `aes-gcm-siv` 0.12.1 `encrypt_inout_detached`). Date 2026-11-26.

Who: one Claude session (Opus), an AI session that wrote none of the design, the oracle or the build. No human has checked this review. Nothing here is a security claim.

**Summary.** The code follows R7-C9 items 1 to 10 and the state machine T1 to T13; I found nothing beyond the design except the declared geometry of C9O-11 (asked for by the delta review). Send-once held in every probe: 1,200 random scripts with power loss (plain and torn) on both media at random mutations, two peers, a lossy channel, re-pairing between seal and resend, an unavailable session at some boots, a clock going back, and `cancel` and `carried` between pumps found no body delivered twice and no message entry used twice (P1, P2). The 48-byte block the core frees inside the seal holds the frame's ciphertext and AEAD tag only, the same bytes that go on air (question 4). The medium finding is about liveness and retention: a region that meets the declared sizing rule can be wedged by one torn power loss. After that it never opens again, and its bodies stay on flash past their retention (C9B-1). The refusals are loud, and nothing is lost silently or sent twice. All gates exit 0 at the tip.

## Findings

| ID | Severity | Finding | Evidence | Change wanted |
|---|---|---|---|---|
| C9B-1 | Medium | **The sizing rule (`RegionGeometry::holds`, the C9O-11 fix) admits regions that one power loss wedges for good.** One example: 6 entries on 3 sectors of 4 slots, exactly at the rule (`holds` is true, `open` accepts it). A torn power loss inside a seal (`pump` returns `Unknown`) is followed by a reboot. The next `open` lists every entry `NotSent(Unreadable)`, because the boot commits could not complete. `cancel` then returns `Store(Medium(NoErasedLocation))`, and every later `open` returns `Store(BootCommit)` with the region untouched (311 mutations at each of three tries). The queued bodies cannot be sent, cancelled or expired, so item 7's retention promise does not hold on a region the outbox itself declared sound. Nothing is delivered twice and nothing is lost silently: each step is a returned error. The rule's one-sector reserve covers running commits, not the boot after a power loss (`crates/cairn-store/README.md`: a small ring "after a power loss ... can refuse every key write"). `tests/sizing.rs` runs at the rule without power loss, so it does not see this. The docs of `OutboxConfig::region` and the crate README ("a region exactly at the rule runs a full outbox ... without one refusal") overstate what the rule gives. | Probe P3: 54,000 random scripts over 9 geometries at the rule. 3 wedged (6 on 3x4 twice, 10 on 4x4 once, the latter a geometry `tests/sizing.rs` uses). Seed 2149 on 6 on 3x4 wedged in an earlier sweep and is kept as the ignored test `p3b_a_power_loss_wedges_a_region_at_the_sizing_rule`, which reproduces deterministically in debug and release (`cargo test -p cairn-delivery --test review_probes -- --ignored p3b`, exit 101). | Derive the rule from the store's worst case after a power loss inside a commit or a reclaim, and test it with a power loss at every mutation on a region at the rule. Or narrow the claim: the rule holds without power loss, and the README, the `region` doc, P10 and residual risk 11 say a region at the rule can still be wedged by a power loss (bodies then on flash with no bound). The controller decides which. |
| C9B-2 | Low | **The default `region: None` leaves the rule unchecked, and an undersized region does not refuse cleanly.** On a 3x2 region with `capacity` 8 and no declared geometry, the fifth `accept` returns `Unknown { id }` and poisons the outbox. That is the M1-F13 contract, not the "refuses with nothing lost" of item 2 and the crate README. Every later call returns `Poisoned`. After a reboot `open` returns `Store(BootCommit)`, so the region is wedged as in C9B-1. All of this is loud; nothing is silent. But C9O-11 asked for the bound to be "enforced or reported", and with the default it is neither until the platform declares the geometry. | Probe P4 (prints each step). | State in item 2's text and the README that an undersized region can poison on `accept` and become unopenable. Consider making `region` required, or reporting `None` on `open`, so a platform cannot skip the rule by omission. |
| C9B-3 | Low | **Order of one peer's entries breaks around an unreadable row.** `seq` is one more than the largest *readable* `seq`. Accept A, B, X for R, cancel A, and reopen with X's record unreadable. `accept` of C then takes `seq` 2, which is X's, in the freed row 0. At the next open C (row 0) sorts before X (row 2), and R delivers B, C, X: the later message C arrives before X. R7-37 (iii) asks for "in order". No duplicate, no loss. Mutant `seq-not-incremented` (every `seq` 0) also survives every unit, so no test pins the order across freed rows. | Probe P6. | Keep a `seq` high-water mark that unreadable rows cannot hide, for example in the region's global settings beside the marker (a format change, so the controller decides). Or refuse `accept` for a peer while the region holds an unreadable row. Add a unit for the order across a freed row. |
| C9B-4 | Low | **Three test gaps left by hand mutation** (question 7). (a) `t2f-drops-statuses`: T2f drops the send's `Status` outputs (for example R-04 `RngError`) and no test notices. (b) `erase-ram-before-commit`: the row leaves RAM before `holder_delete`, so after a non-poisoning refusal (`NoErasedLocation`) the entry vanishes from `entries()` while it is still on flash. The application is told the error, but its list is wrong until the next open. (c) `seq-not-incremented` (C9B-3). | Mutation table below. | Tests for (a) and (b): a refused seal carries the statuses as `Event::Node`; a refused erase leaves the entry listed. |
| C9B-5 | Info | **A node region that was never paired is taken as an interrupted first open.** A node booted on a blank medium with no session writes no settings, no secret settings and no row. `Outbox::open` on it commits the marker and later rows; `Node::boot` on it afterwards lists the row `Lost` and destroys nothing. This is the design's rule (section 6), and only a platform that wires the wrong region reaches it. The unit `c9-a-region-that-is-not-an-outbox-is-refused` tests a node region that holds a session only. | Probe P5. | One sentence in design section 6 or the README; no code change needed. |
| C9B-6 | Info | **The frame heap test starts after the seal, and that is acceptable** (question 4). Inside the seal the core frees one 48-byte block without wiping it. That block holds the ciphertext and AEAD tag of the DATA frame, `frame[5..53]` (32-byte body plus 16-byte tag), and nothing else. `aead::Aead::encrypt` allocates `msg.len() + 16`, copies the plaintext in, and encrypts in place (`apply_keystream_partial` over the whole buffer) before it appends the tag, so the plaintext is overwritten without a reallocation. The entry key and nonce never enter that buffer; the per-message AES keys live on the stack. The only reachable path where plaintext is left there is the library's length error (2^36 bytes), which cannot occur. The build's frame test excludes only the seal step for this one block; its body test scans the seal step and finds nothing. | Scratch test on a copy of `m2_heap_scan.rs`, not committed: at the seal, the needles `frame[5..21]`, `frame[21..37]` and `frame[37..53]` (the tag) are each found in exactly one freed block of 48 bytes. `frame[0..16]` (header and ciphertext) and the plaintext marker are found in none. | None. |

## Answers to the questions

**1. R7-C9 items 1 to 10 and T1 to T13.**

| Item or row | Where | Verdict |
|---|---|---|
| 1 Holder, 2 Region (marker `cairn-outbox` 0x01, store unchanged) | `outbox.rs` `open`, `region_of`; `record.rs` | As ruled. Item 2's "undersized refuses with nothing lost" needs C9B-2's wording |
| 3 O1 | `accept`: `holder_create` before the id is returned or the row is listed | As ruled |
| 4 O2, T2f | `seal`: events only after `commit_session` returns `Ok`; on failure only RESYNC carriers and non-carrier outputs, and an unknown frame type counts as a message frame | As ruled |
| 5 Once to the core | `heads_step` offers only `Queued`; `Sealed` is re-released from the cold record (`open` T6, `sealed_step` T6p) | As ruled. T6p is defensive (C9O-10), as commented |
| 6 Bounds, backoff | `accept` (`Full`, `PeerFull`), `back_off`, `retry_due`; waits count no attempt | As ruled |
| 7 Erasure, retention | `expiry_step` T13 (erasure wins on a clock that went back; `fresh` skip); `erase` through `holder_delete` | As ruled, except on a wedged region (C9B-1) |
| 8 Entropy, heap | Six holder methods; `CheckedEntropy` not named in the crate; heap tests in `m2_heap_scan.rs` with no new `unsafe` | As ruled |
| 9 Order after boot | `open` returns the recovered frames; the platform orders them | As ruled (owner item, unchanged) |
| 10 Not sent | `class` (Gone, Replaced, Unavailable, Available) from `sessions()` and `session_th`; T5 and T7 commit `NotSent` and keep the cold record | As ruled |
| T1 to T13 | Each row maps to one branch; refusal orders match 9.1 | No gap found. Beyond the design: `OutboxConfig::region` and `RegionGeometry` (C9O-11), `Event::Node` carrying statuses on T2f |

**2. Holder methods.** Each of the six makes one store call on the caller's own `Store<HM>` or medium with `&mut self.rng`, and returns only the store's result. No reference to the source leaves `node.rs`, so it cannot be chosen, swapped or replaced. Observation is what the delta review accepted: 16 bytes per `holder_id`, and wrapping keys written to a medium the caller supplies. I found nothing more. The node's own region cannot be reached while the node runs: its `Store` is private, and the methods take a medium by value. A platform that hands two handles to one flash is outside the API, as before. Each method checks `rng_ok` first, and those that take a medium return it in `KeptMedium`. The only `StoreError::Entropy` the store returns comes from a refused draw (`keyring.rs:107`), so a crafted medium cannot clear `rng_ok`. All six gates and both "refused draw clears `rng_ok`" paths are killed by `holder_rng.rs` (mutants `h-*` below). `scripts/check_entropy_sites.py` passes: one `Entropy` implementation and one construction site, in `node.rs`.

**3. Send-once probes** (`crates/cairn-delivery/tests/review_probes.rs`). The receivers R and R2 never lose power and hear every frame. Every body is unique. A second message frame with the same type and 4-byte tag as an earlier, different one would mean an entry used again. On a power loss, the events of the failing call are still handed to the carrier (adversarial).

| Probe | Scenario | Runs | Result |
|---|---|---|---|
| P1 | Power loss at a random mutation (0 to 9 ahead), plain or torn, on the region or the node medium, inside `accept`, `pump` (seal, T5, T7, T13) or `cancel`; two peers; lossless; random cancels and reboots; settle | 600 x 40 ops | 0 violations: no body twice, no entry reused, every `Ok` accept never cancelled delivered exactly once |
| P2 | P1 plus 25 % frame loss, `carried` skipped at random, R re-paired (new `th`) between seal and resend, R's session unavailable at 40 % of the plain boots (`ReadFault::Record(1)`), the clock going back | 600 x 50 ops | 0 violations: no body twice, no entry reused, nothing delivered after an `Ok` cancel of a kept body or a refused accept |
| P3 | P1 on regions exactly at the declared sizing rule | 4 x 100 in the committed test; a sweep of 9 x 6,000 run by hand | No duplicate or reuse; 3 wedged regions in the sweep (C9B-1) |
| P3b | Seed 2149, 6 on 3x4 | 1, `#[ignore]` | Wedge reproduced (C9B-1) |
| P4 | Undersized region, `region: None` | 1 | Loud: `Unknown`, then `Poisoned`, then `BootCommit` at reopen (C9B-2) |
| P5 | A never-paired node region given to `open` | 1 | Opened as an outbox (C9B-5) |
| P6 | Unreadable row and `seq` | 1 | Later message delivered first (C9B-3) |

Two early P2 runs reported duplicates. Both causes were mine, and I fixed them before the runs above. My re-pair seed for R collided with R2's keys. My harness also counted a cancelled `NotSent` entry whose frames had already been sent as "never delivered". Neither came from the crate. "Cancel racing a pump": the API takes `&mut self`, so a race is an interleaving, and P1 and P2 interleave `cancel` and `carried` with pumps at random, `WrongState` on sealed entries included.

**4. Erasure.** Flash: after the seal, no key on the region opens the body (the build's unit and heap tests, which I re-ran in the gate). After `cancel`, expiry and `carried`, the entry's keys are destroyed (`delete_session`). After a power loss inside an erase, the key stays until the next boot's step 3, as the design states. On a wedged region (C9B-1) that next boot never completes, so the key and the body stay. After a session ends, a `Queued` body is kept as `NotSent` until retention or `cancel`, as ruled. Heap: the build's five outbox scans pass, in the test and release profiles. The 48-byte block holds ciphertext and tag only (C9B-6). That is acceptable: those bytes are on air, and no nonce material, plaintext or key is in it.

**5. Sizing and the `None` default.** With `None`, a misconfigured platform gets loud refusals (`Unknown`, `Poisoned`, `BootCommit`), not silent loss. It does get a permanently stuck region with its bodies on flash (C9B-2). With the rule declared, the region can still wedge after a power loss (C9B-1).

**6. Tests changed.** None. `git diff --numstat` shows deletions only in `README.md`, `node.rs` (one `use` line), `protected.sha256` and `threat_model.md`. `m2_heap_scan.rs` is append-only. No vector or frozen file is touched. `oracle.sha256` passes. `protected.sha256` passes. The re-recorded value `9465e5fe…feef` is the SHA-256 of `threat_model.md` at the tip. The reason "R7-C9 limitation" is in commit `6824349`, and the text is design section 12 with the C9O-11 additions. Docs (P10, residual risk 11, `docs/status.md`) match the code, except the sizing claims of C9B-1 and C9B-2.

**7. Hand mutation.** 28 mutants of my own on a scratch copy (`.../scratchpad/c9review/repo`). Each was run in order against the crate's tests, `holder_rng`, `--test c9`, the `m2_heap_scan` outbox tests and my probes, stopping at the first failure; the baseline passed every suite. 22 were killed and 6 survived: 2 equivalent with today's `Node`, 1 reachable only by a writer of the region, and 3 test gaps (C9B-4).

| Mutant | Result |
|---|---|
| `retry-clock-back` (a clock that went back no longer counts as passed) | killed, c9 |
| `expiry-clock-back` (a clock that went back keeps the body) | killed, c9 |
| `expiry-off-by-one` (`>` for `>=`) | killed, crate (`expiry.rs`) |
| `seal-other-peers-frames` (store every carrier output, any peer) | survived; equivalent: `Node::send` releases only that session's frames (`release`, `carrier.rs`) |
| `t2f-drops-statuses` | survived; test gap (C9B-4 a) |
| `t2f-leaks-message-frames` (O2 broken) | killed, c9 |
| `seal-not-marked-released` (T6p re-emits) | killed, c9 |
| `not-sent-time-zero` | killed, crate |
| `no-capped-precheck` | killed, c9 |
| `capped-counts-attempt` (send's `Capped` backs off) | survived; equivalent while `SessionRow::capped` is authoritative (the pre-check catches it first) |
| `every-queued-is-a-head` | killed, crate |
| `per-peer-off-by-one` | killed, c9 |
| `capacity-off-by-one` | killed, crate |
| `seq-not-incremented` | survived; test gap (C9B-3, C9B-4 c) |
| `open-releases-unless-gone` (T6 for replaced or unavailable) | killed, c9 |
| `blank-ignores-rows` (a region with rows taken as blank) | killed, c9 |
| `malformed-row-id-read` | survived; reachable only by a writer of the region |
| `body-of-sealed` | killed, c9 |
| `erase-ram-before-commit` | survived; test gap (C9B-4 b) |
| `backoff-one-doubling-early` | killed, crate |
| `sizing-rule-no-reserve` | killed, crate |
| `frames-trailing-bytes` | killed, crate |
| `h-boot-no-gate`, `h-commit-table-no-gate`, `h-create-no-gate`, `h-delete-no-gate` | killed, holder_rng (each) |
| `h-id-keeps-rng-ok` | killed, holder_rng |
| `h-store-error-not-noted` | killed, holder_rng |

**8. Gates at `a910723`** (exit codes read from the files the commands wrote, one run each):

| Command | Exit |
|---|---|
| `make verify` | 0 |
| `make conformance-done` (c9: 21 done tests pass) | 0 |
| `make accept-smoke` (4 cells, 0 conversations with violations) | 0 |
| `shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` | 0 |
| `shasum -a 256 -c protected.sha256` | 0 |
| `cargo build -p cairn-delivery --target riscv32imac-unknown-none-elf --locked` | 0 |
| `python3.11 scripts/check_entropy_sites.py` | 0 |

After the probe file was added: `cargo fmt --check` 0; `cargo clippy -p cairn-delivery --all-targets --locked -- -D warnings` 0; `cargo test -p cairn-delivery --test review_probes` 0 (6 pass, 1 ignored). `make verify` was not run a second time.

## What this review did not cover

- Whether the store's boot and reclaim behave as the README says on a real flash part. All runs used `MemMedium` and the scan medium, and the wedge of C9B-1 is shown on `MemMedium`'s reclaim.
- The exact minimum sizing rule; C9B-1 shows only that the current one is too small under power loss.
- An exhaustive power loss at every mutation index of my random scripts. P1 to P3 pick mutations at random, up to 9 ahead.
- Physical rollback of the region (P7, P10), side channels, and any radio or microcontroller run.
- The node's own store and the core's receive path beyond what send-once needs. The core's seal path was read only for question 4.
- DATA_RK seals in the heap check. The scratch test sealed one DATA frame. The code path is the same (`seal_with`, in-place AEAD), but I did not run it.
- A human review. This is one AI session's reading.

## Delta review of the fixes (2026-11-26)

PASS (all six findings answered: C9B-1 fixed for the in-memory medium, C9B-2 ruled, C9B-3 documented, C9B-4 tested; 0 new findings)

Reviewed: `git diff bf3dbc2 origin/pqp/c9-build`, tip `885d8f5` (fixes `635dfff`, `dfc1f9f`, `4951492`; decisions `885d8f5`), merged into this branch as a fast-forward. Same reviewer, an AI session (Opus); no human has checked it. Delta only.

**(1) C9B-1, `sectors >= capacity + 5`.** The argument holds for `MemMedium`'s reclaim as written (`crates/cairn-store/src/mem.rs`). Before every key write `keep_reserve` runs while `erased_total() <= reserve`, where `reserve` is the largest sector's slot count. Its first choice is `spent_sector`: a sector with a destroyed (all-zero) slot and no live one, which it erases without a copy. A torn slot, a torn destroy or the residue of a torn erase counts as live (`is_live` is neither erased nor blank). So live slots lie in at most `capacity + 1` record sectors, plus one transient sector, plus one sector of power-loss residue: `capacity + 3` sectors. That leaves at least two sectors with nothing live. Both cannot be wholly erased while `erased_total <= reserve`, given sectors of equal size (two whole sectors exceed one sector's worth), so one of them holds a blank slot and is spent. The copying path (`move_live_slots_out`) is then never needed, and C9B-1's wedge was a copy torn with no room left to finish it. The argument rests on three things: sectors of equal size, `MemMedium`'s policy (reserve one sector, erase a spent sector before copying), and one power loss at a time. The build says all three in `RegionGeometry::holds`, the README and the decision. **My sweep:** the same P3 scripts and seeds as the sweep that found the wedges (9 geometries x 6,000, torn and plain power loss), at regions exactly at the new rule: **54,000 runs, 0 wedges, 0 refusals, 0 violations** (403 s, release). **A real flash part:** plausible only if its driver keeps the same policy: equal sectors, reserve one sector, erase a sector with nothing live before copying any slot. A part with unequal sectors, bad blocks or another reclaim order needs the argument and the sweep again. The rule is a `MemMedium` result and a Phase 3 item, as the decision states. One cost to note: 37 sectors at the default capacity of 32.

**(2) C9B-2, geometry optional.** Agree. An undeclared undersized region fails loudly at every step (`Unknown`, `Poisoned`, then `Store(BootCommit)` at every `open`), never silently and never twice. A mandatory field would change the oracle's API use and need a re-freeze. The `region` doc and the README now state the failure and why `None` is the default, and the platform checklist item for Phase 3 is recorded in the decision.

**(3) C9B-3 and C9B-4.** The README and the comment in `accept` state the order change across an unreadable row and that it causes no loss or second delivery. My three survivors, re-run on a copy of the fixed tip against the crate's tests (`--lib`, `expiry`, `sizing`, `order_and_refusals`, `sizing_power`), are all **killed**:

| Mutant | Killed by |
|---|---|
| `t2f-drops-statuses` (now in `passes_a_failed_seal`) | crate `--lib`, `a_failed_seal_keeps_statuses_and_resyncs_and_drops_message_frames` |
| `erase-ram-before-commit` | `tests/order_and_refusals.rs` (`a_refused_erase_keeps_the_entry_listed`) |
| `seq-not-incremented` | `tests/order_and_refusals.rs` (`seq_order_holds_across_freed_rows`) |

**(4) Changed tests.** Nothing is weakened:
- `lib.rs` `the_sizing_rule_counts_sectors`: asserts the new rule and its edges, including that spare slots do not replace sectors and that the old rule's 4 on 4x2 now fails.
- `sizing.rs`: the "below the rule" list grows (6 on 3x4, 10 on 4x4 and 4 on 8x64 added). The "at the rule" geometries move to the new rule. The dropped premise (`slots_per_sector - 1` fails) has no meaning under a rule that counts sectors; it is replaced by "`capacity + 1` fails". The full-outbox cycle `run_full_region` is unchanged.
- `review_probes.rs` P3: the geometries are at the new rule, and a run with a refusal at the rule now fails the probe where before it only printed, so the probe is stronger.
- P3b: retired as a reproduction, because its region is now refused `Config`, and the test asserts that refusal. It also runs seed 2149 at the new rule (11x4), which must neither wedge nor refuse. The wedge stays reproducible from `bf3dbc2`.
- The new `sizing_power.rs` adds a power loss at every mutation, and a control that wedges the old rule.

Each change carries its reason in a comment.

**Not run in this delta:** `make verify`, `make conformance-done` and `make accept-smoke` (run once at `a910723`; the delta touches only `cairn-delivery` tests, docs and the sizing rule), and `sizing_power.rs`'s own sweep, which I read but did not re-run.

# C9 (the persistent outbox of plan unit U6, crate `cairn-delivery`): oracle progress

Design: `stages/00_design/output/u6_outbox_design.md`. Proposed ruling R7-C9 is at its end; the controller records it (it is not in `revision7_rulings.md` or `decisions.md` yet). The outbox is the holder of R7-37: it commits a message to its own flash region before it asks the core for a frame (O1), commits the frames before it hands them to the carrier (O2), and after a power loss re-releases those frames byte-identically instead of asking the core again, so the receiver delivers each message once (§7.4 line 581, M2 line 613).
Branch `pqp/u6-design`, cut from `origin/P=QP` and fast-forwarded to `73ee1552aa3e828a2a59d3f85995d725d0bfe99c` before the first commit; that commit is the checklist baseline.
Written by a design and oracle session that does not implement. No `crates/` file, `conformance/src/` file, manifest, lock, frozen specification, `tests/vectors/` file or existing test is changed. This oracle adds files only.

**Round 2 (2026-11-26) supersedes round 1** where they differ: see "Round 2" below. The round 1 sections are kept as the record.

## What was written (round 1)

- 10 units, `conformance/tests/c9.rs` (one-line wrappers) and `conformance/tests/c9/units.rs` (bodies). Two real nodes from `Node::boot` and `install_session`: I sends through its outbox, R receives through `Node::on_carrier`, and every body R delivers is counted across every reboot of I. A power loss is `MemMedium::fail_at` (plain and torn) on either of I's media, followed by `reboot` of both.
- The M3 fixtures `m3/support.rs` are reused read-only through `#[path]`, as C7 and M4b do. Every constant comes from the specification: frame overhead and the DATA_RK plaintext size (`spec::frame_total`), the frame type codes, the cap, and the contact limit (`number_after`). The capped state is reached by M3's `boot_at` method (I's stored sending chain moved to block 240 through the codec). Bodies, seeds and fingerprints are arbitrary test values; there are no known-answer values, so no script is needed.
- Two compile-time checks (`assert_not_impl!`, the method of `crates/cairn-store/tests/secret_hygiene.rs`): `Body` is neither `Clone` nor `Debug`.
- `rules.tsv` (10 rule units) and `checklist.json` (10 units, all `pending`), generated with
  `python3.11 scripts/gen_checklist.py m7 --baseline 73ee1552aa3e828a2a59d3f85995d725d0bfe99c --rules stages/02_build/loop/c9/rules.tsv`, with `milestone` then set to `c9` (as for C7). No script was changed.
- `oracle_files.txt` (3 paths; `checklist.json` left out, as for M3 and C7) and `oracle.sha256`.

**The units do not compile until the crate exists.** The builder creates `crates/cairn-delivery` with the API of section 9.1 of the design note, adds `Node::with_holder_entropy` (section 9.2), and adds `cairn-delivery = { path = "../crates/cairn-delivery" }` to `conformance/Cargo.toml` `[dependencies]` with the lock regenerated (section 9.3; protected manifests, the controller authorises). Until then `make verify` stays green (it formats the package and builds named targets only; the new files are rustfmt-clean), `make conformance-done` stays green (every unit is `pending`), and `make conformance` with no milestone fails to compile at `c9`.

Run, once the crate exists: `make conformance MILESTONE=c9` (or `cargo test --manifest-path conformance/Cargo.toml --locked --test c9`).

## Units (round 1)

| Unit | Claim |
|---|---|
| `c9-accept-commits-before-the-core-is-asked` | `max_body` is `max_frame - 21 - 33` from the specification; refusals write nothing; `accept` changes nothing on the node's medium (O1) and its entry survives a reboot; a body of exactly `max_body` is delivered; a power loss at every mutation of `accept` returns `Unknown { id }`, poisons the outbox, and leaves no entry or the whole entry, delivered iff found |
| `c9-power-loss-at-every-write-boundary` | A script of three overlapping messages; a power loss, plain and torn, at every mutation it makes on the outbox region and on the node's medium. The call during which power failed emits no frame. After reboot and recovery (O-3 order): accepted bodies delivered exactly once, an interrupted accept's body once iff the open found it, an unstarted one never; the outbox ends empty |
| `c9-no-body-sent-twice-as-two-messages` | Section 5 row by row: power lost at the first and the last mutation of the seal commit after the core committed; seal durable and frames lost; frames reached R; at every mutation of `carried`. Recovered frames are byte-identical; a `Sealed` entry is never offered to the core again; delivered once in all |
| `c9-capped-session-keeps-the-body-and-sends-it-after-recovery` | I capped from load: `Waiting` shown once, no attempt counted, no write on either medium, body kept, kept across a reboot while capped; after I's flagged RESYNC and R's reply, exactly one message frame, delivered once |
| `c9-full-outbox-refuses-and-loses-nothing` | `PeerFull` at `per_peer`, `Full` at `capacity`, each with no write and no entry changed; after a reboot every accepted message is delivered once, in order; room again after `carried` |
| `c9-retry-timing-obeys-its-bound` | Base 1 s, ceiling 8 s, every node commit refused: offered exactly at `t + min(base * 2^(a-1), max)` and never before; the ceiling holds; a timer that went back counts as passed; no write on the region; RAM state only, delivered once after a reboot |
| `c9-cancelled-and-delivered-entries-are-erased` | R10: no body on the dump at any time; once sealed, no older hot-record wrapping key on the dump and no record the store opens holds the body (a queued entry's does, the control); after `carried` and `cancel` no wrapping key the entry ever had is on the dump, before and after a reboot; `NotFound` |
| `c9-reboot-resumes-every-pending-entry-exactly-once` | a sealed and delivered, b sealed and held, c and d queued: `open` returns the frames of a and b byte-identical, in `seq` order, and nothing else; c and d are offered once each, one per pump, in order; a, b, c, d delivered once each, in order |
| `c9-ended-session-shows-not-sent-and-keeps-the-body` | a deleted session: `NotSent(NoSession)` shown once, body kept across a reboot, `cancel` erases it; a re-paired peer (another `th`): `NotSent(Replaced)`, never offered to the new session, which carries a new message once |
| `c9-a-region-that-is-not-an-outbox-is-refused` | `open` on a node's medium is `NotAnOutbox`, and the node then boots from it and sends; `Node::boot` on an outbox region lists every row Lost and destroys nothing, and the outbox reopens with its entry and body |

The heap half of R10 (a body freed from the heap is zeroed) is not a C9 unit. Round 1 proposed a new `conformance/tests/c9_heap_scan.rs` with a copy of the M2 allocator; round 2 withdrew it (C9O-8, R7-C9 item 8): the outbox's heap tests are new tests in `conformance/tests/m2_heap_scan.rs`, which already holds the allocator, with no new `unsafe`, written by the builder (corrected by the build, C9O-13; see "Build" below).

## Check of the oracle against a prototype (round 1, not committed)

To check that the units ask for the design and nothing else, the oracle session copied the repository to its scratch directory (outside the worktree), wrote a prototype `crates/cairn-delivery` of the design (about 850 lines, `no_std`, `forbid(unsafe_code)`), added `Node::with_holder_entropy` and the conformance dependency there, and ran the target. Nothing of it is in this branch.

- First run: 9 of 10 failed. The prototype's hot record length was the design note's "80 bytes", but the fields add up to 76, so every entry read back as unreadable. The note now says 76. With that fixed: **10 of 10 pass** (0.2 s); rustfmt clean; no clippy warning in the C9 files.
- 16 hand mutants of the prototype, each run against the whole target; every one is killed:

| Mutant | Killed by |
|---|---|
| frames emitted before the seal commit (O2 broken) | no-body-sent-twice, power-loss |
| `Body` derives `Clone` | compile-time check |
| `carried` forgets the entry in RAM only | erased, no-body-sent-twice |
| backoff without the ceiling; backoff not doubling | retry |
| `Waiting` shown on every pump; a wait counts an attempt | capped |
| a `Sealed` entry offered to the core again | no-body-sent-twice |
| `open` re-releases no frames | reboot, no-body-sent-twice, power-loss |
| no `capacity` check; no `per_peer` check | full |
| `Replaced` not detected | ended-session |
| two offers per peer per pump | 9 of 10 |
| `accept` does not commit | 10 of 10 |
| the seal keeps the body as the cold record | erased, reboot, no-body-sent-twice, power-loss |
| no region marker check | region |

## Open for the builder and the controller

- The manifests (section 9.3, the `conformance/Cargo.toml` line authorised by the controller in round 2), the six holder methods on `Node` (section 9.2; round 1's `with_holder_entropy` is withdrawn), the outbox heap tests in `conformance/tests/m2_heap_scan.rs` (section 7) and the threat text of section 12 (the controller re-hashes `threat_model.md`) are the only changes outside the new crate.
- R7-C9 is proposed, not recorded; the units follow the proposal. If the controller changes an item, the units it names change with it, under the owner's grant of 2026-11-22.

## Round 2 (2026-11-26): the oracle review applied

The review (`stages/03_verify/output/c9_oracle_review.md`, ACCEPT WITH CHANGES: 1 High, 4 Medium, 3 Low, 1 Info) was merged from `origin/pqp/review-c9-oracle` (tip `cfca74f`), and the controller's rulings on C9O-1 to C9O-9 are applied in the design note (its section 13 lists each) and in the oracle:

- **11 new units** (21 in all), each kept as a one-line wrapper in `c9.rs`: `c9-sealed-entry-of-an-ended-session-is-not-sent`, `c9-unavailable-session-keeps-a-sealed-entry`, `c9-unreadable-entry-is-kept-and-loads-later`, `c9-wrong-state-calls-change-nothing`, `c9-each-peer-gets-one-offer-per-pump`, `c9-a-failed-rng-refuses-and-writes-nothing`, `c9-the-node-lends-no-entropy-source` (static source check), `c9-power-loss-inside-cancel-not-sent-and-first-open`, `c9-a-refused-seal-backs-off-and-keeps-the-resync`, `c9-a-not-sent-body-expires`, `c9-boot-resync-first-order-delivers-at-most-once`. The test world gained a second peer R2 (`fp(3)`), broadcast delivery to every receiver, and reboots with a node or outbox read fault or a failing RNG test.
- **No round 1 unit's assertion was weakened.** The round 1 units changed only in shared helpers (the world now carries R2 and passes `Event::Node` RESYNC frames to the carrier) and in two clippy renames; their claims are unchanged.
- `rules.tsv` 21 rows; `checklist.json` regenerated with the same command and baseline (`73ee155`: no code changed on this branch), `milestone` set to `c9`, 21 units all `pending`.

### Prototype check (scratch copy, not committed)

The prototype was revised to the round 2 design (84-byte hot record, states 0 to 3, the session classes, T6u, T6p, T7 to `NotSent`, T13 expiry, T2f backoff with RESYNC release, the six holder methods on a scratch `Node`). **21 of 21 units pass** (0.17 s); rustfmt clean; no clippy warning in the C9 files. 36 mutants, each run against the whole target with `--no-fail-fast`; **every one is killed**, including the review's six survivors:

| Mutant | Killed by |
|---|---|
| `anyth`: open and pump ignore `th` (review survivor) | sealed-entry-of-an-ended-session, unavailable-session, ended-session, power-loss-inside, not-sent-body-expires |
| `not7`: a sealed entry of a deleted session left `Sealed` (survivor) | sealed-entry-of-an-ended-session, power-loss-inside, not-sent-body-expires |
| `carriedqueued`: `carried` erases a queued entry (survivor) | wrong-state-calls |
| `cancelsealed`: `cancel` erases a sealed entry (survivor) | wrong-state-calls |
| `unreadabledestroy`: an unreadable row is deleted at open (survivor) | unreadable-entry |
| `onepeer`: one offer per pump in total (survivor) | each-peer-gets-one-offer |
| `unavailablegone`: an unavailable session treated as gone (C9O-2, probe P1) | unavailable-session |
| `rngignored`: holder methods and the outbox ignore `rng_ok` (probe P2) | failed-rng |
| `closure`: a public `Node` method lends `&mut CheckedEntropy` (probe P4) | the-node-lends-no-entropy-source |
| `outboxnamesrng`: the crate names `CheckedEntropy` | the-node-lends-no-entropy-source |
| `sealnobackoff`, `sealdropresync` (C9O-5) | refused-seal |
| `noexpiry`, `clockback` (a clock that went back keeps the body), `stampram` (retention time not stored) (C9O-4) | not-sent-body-expires |
| `notsentram`: not sent in RAM only | ended-session, sealed-entry-of-an-ended-session, power-loss-inside, not-sent-body-expires |
| `hidecancel`: `cancel` in RAM only | cancelled-and-delivered, no-body-sent-twice, power-loss-inside, failed-rng, sealed-entry, boot-resync-first-order |
| `emitfirst` (O2 broken) | no-body-sent-twice, power-loss, refused-seal |
| `reseal`: a sealed entry offered again | 8 units |
| `lazy`: accept does not commit | 20 units |
| `twice`: two `Node::send` per offer | 12 units |
| `norecover`: open releases nothing | no-body-sent-twice, power-loss, reboot, unavailable-session, boot-resync-first-order |
| `sealkeepsbody` | erased, no-body-sent-twice, power-loss, reboot, unavailable-session, boot-resync-first-order |
| `order`: peers or entries out of `seq` order | power-loss, reboot, full, each-peer, refused-seal |
| `twoperpeer` | each-peer, power-loss, reboot |
| `nofull`, `noperpeer` | full |
| `retryuncapped`, `timerback` | retry |
| `retrynobackoff` | retry, refused-seal |
| `waitattempt`, `dropcapped` | capped |
| `waitevery` | capped, unavailable-session |
| `replacedignored` | ended-session |
| `nomarker` | region |
| `bodyclone`: `Body` derives `Clone` | compile-time check |

The literal order of line 602 (boot outputs before the recovered frames) delivered exactly once in every row of the order unit on the prototype; the unit asserts at most once, and once where R had the frames.

The refused-seal unit showed that a full region refuses the seal, then `cancel`, then the next boot commit: it cannot make room by itself. The design note adds a sizing rule (section 4, O-13), and the unit asserts only what such a region must keep (every body, nothing sent, the backoff, the RESYNC).

## Oracle freeze

Oracle freeze: **`ORACLE_c9` = `e8335d1`** (`e8335d10a7f092d8da76945a6c5d29085aa913b1`, "oracle(c9): U6 outbox design, proposed ruling R7-C9, and the C9 oracle", 2026-11-26, on `pqp/u6-design`). Checklist 10 units, all `pending`, baseline `73ee155`. `oracle.sha256` holds the 3 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` must pass at every later tip. The oracle review (a separate session) may change it before the build starts; a new freeze then supersedes this one.

**Round 2 freeze (supersedes `e8335d1`): `ORACLE_c9` = `de0e8cd`** (`de0e8cd7984ee2c7ba40f889939042c89b7bea5b`, "oracle(c9): round 2, apply the oracle review C9O-1 to C9O-9", 2026-11-26, on `pqp/u6-design`). Checklist 21 units, all `pending`, baseline `73ee155`. `oracle.sha256` holds the 3 paths of `oracle_files.txt` at that commit; `shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` must pass at every later tip.

## Build (2026-11-26, branch `pqp/c9-build` from `pqp/u6-ruling` at `5e3cea2`)

Written by a build session that wrote neither the design nor the oracle. Ruling R7-C9 is recorded. `crates/cairn-delivery` and the six holder methods on `Node` (R7-C9 item 8) are built; all 21 units pass on the first run and are marked `done` in `checklist.json`, so `make conformance-done` runs them. No file of `oracle_files.txt` was changed.

**Gate items of the build slice that are not C9 units** (C9O-13). A checklist unit runs in the milestone's target (`--test c9`), and the oracle files are frozen, so these are listed here and run in `make verify`:

| Item | Test | Where it runs |
|---|---|---|
| Heap: no body of an outbox entry in a freed heap block (design note section 7) | `outbox_body_not_left_in_freed_heap`, with `outbox_erased_entry_keys_not_left_in_freed_heap`, `outbox_frames_of_ended_entries_not_left_in_freed_heap`, `outbox_frame_records_not_left_in_freed_heap` and the control `outbox_scan_finds_a_dropped_body_copy`, in `conformance/tests/m2_heap_scan.rs` | `make verify` (test and release profile lines of `m2_heap_scan`) |
| Sizing rule enforced when declared (C9O-11) | `crates/cairn-delivery/tests/sizing.rs` | `make verify` (`cargo test --workspace`) |
| The holder methods' RNG gates (C9O-12) | `crates/cairn-core/tests/holder_rng.rs` | `make verify` (`cargo test --workspace`) |
| T13 skips entries made not sent in the same pump (a survivor of the build's hand mutation: no unit has retention 0) | `crates/cairn-delivery/tests/expiry.rs` | `make verify` (`cargo test --workspace`) |
| C9B-1: one power loss at every region mutation never wedges a region at the sizing rule; the control wedges one at the earlier rule | `crates/cairn-delivery/tests/sizing_power.rs` | `make verify` (`cargo test --workspace`) |
| C9B-4: a failed seal's statuses; a refused erase keeps its entry; `seq` order across freed rows | `src/outbox.rs` unit test, `crates/cairn-delivery/tests/order_and_refusals.rs` | `make verify` (`cargo test --workspace`) |

Hand mutation of the build (scratch copy, 31 mutants of `cairn-delivery` and the six holder methods, against `holder_rng`, the crate's tests, `--test c9` and the outbox heap scans): 29 killed after two tests were added for the two first-round survivors that were not equivalent (T13 `fresh` skip, killed by `expiry.rs`; the seal's encoded frame list freed unwiped, killed by `outbox_frame_records_not_left_in_freed_heap`). Two survive and are equivalent: `holder_id` without its own `zeroize` (the node's checked source already zeroes the buffer on every refusal) and `open` without its own `rng_ok()` check (`holder_boot` refuses `Entropy` first, mapped to `Rng`, the medium untouched).

## Build review fixes (2026-11-26, `stages/03_verify/output/c9_build_review.md`, PASS WITH FIXES)

The review branch `pqp/review-c9-build` (`bf3dbc2`) is merged first (fast-forward). No file of `oracle_files.txt` changed.

**C9B-1, the sizing rule (replaces C9O-11's).** `RegionGeometry::holds(capacity)` is now `sectors >= capacity + 5` and `slots_per_sector >= 1`. Analysis, on `MemMedium`'s reclaim (`keep_reserve`, `crowded_sector`): a reclaim that must copy a sector's live slots out may start with exactly as many erased locations as it needs, and one torn copy then leaves no room to finish it; every sector keeps a live slot and none is erased, so the region never opens again (the review's wedges and this build's dumps of them show it: 0 erased locations, a live slot whose only copy is in every sector). Spare slots do not prevent it, because the reserve that triggers a reclaim is one sector however large the ring: at two sectors' worth of spare slots (`capacity + 2 + 2 * slots_per_sector`) the exhaustive sweep still wedged (34,064 runs, 1 wedge, 10 entries on 4 x 6). A sector with nothing live is erased without a copy, and one always exists while two sectors hold nothing live: live slots occupy at most `capacity + 3` sectors (the records, a commit's transient slot, and one power loss's leftover in one sector). Evidence at regions exactly at the new rule:

| Sweep | Runs | Wedged | Refusals at the rule |
|---|---|---|---|
| The review's P3 harness (`review_probes.rs`, random scripts, power loss plain or torn at random mutations, two peers), 9 geometries x 6,000 seeds (`PROBE_GEOMETRIES=1 PROBE_RUNS=6000`, release): 4 on 9x2, 6 on 11x4, 8 on 13x3, 3 on 8x3, 10 on 15x4, 1 on 6x1, 6 on 11x3, 12 on 17x7, 16 on 21x6 | 54,000 | 0 | 0 |
| `sizing_power.rs`, a power loss at every region mutation, plain and torn, then a full recovery (cancel or carried every entry, refill, seal, carried, not sent, expiry, reboots), 8 geometries x 10 scripts (1 on 6x1, 1 on 6x4, 3 on 8x2, 5 on 10x3, 7 on 12x4, 11 on 16x2, 2 on 7x6, 10 on 15x6) | 22,830 | 0 | 0 |
| The same at the earlier rule, for calibration (6 on 3x4 and five others, 2 scripts each) | 8,258 | 75 | |
| The review's P3 harness at the earlier rule (its own sweep, reproduced here) | 54,000 | 3 | |

`p3b` is no longer ignored: 6 on 3x4 declared is refused `Config`, and seed 2149's script at 6 on 11x4 neither wedges nor refuses. The rule is derived for and shown on `MemMedium`; a real flash medium must be checked again in Phase 3, and a second power loss inside the recovery boot is not covered. It costs sectors: 37 for the default capacity of 32.

**C9B-2, a mandatory geometry: not done; blocked by the frozen oracle.** Making `region` required (no `None`, or `open` refusing `Config` without it) fails every C9 unit: all 21 open regions with `OutboxConfig::new(MESHTASTIC)`, which declares nothing, and `c9-a-refused-seal-backs-off-and-keeps-the-resync` needs an undeclared, undersized region (3 x 2) to make a seal be refused. A compile-time form (the medium reports its geometry) has the same effect on that unit and needs a geometry accessor on `MemMedium`, a store change. The `None` default stays; its docs (the `region` field, the crate README) say what an undeclared undersized region does (poisons on `accept`, refuses `cancel` and T13, and after a power loss every `open`). The controller decides whether the oracle is re-frozen.

**C9B-3.** Documented (crate README, `accept`); no code change.

**C9B-4.** (a) T2f's filter is `passes_a_failed_seal`, unit-tested; (b) no defect: `erase` drops the row only after `holder_delete` returns; the test pins it; (c) `seq` order across freed rows is tested. Mutants on a scratch copy: `t2f-drops-statuses`, `erase-ram-before-commit`, `seq-not-incremented`, and the rule set back to C9O-11's, one sector short and two sectors short: all 6 killed.

Existing tests changed, each for C9B-1 (the rule changed): `crates/cairn-delivery/src/lib.rs` unit test `the_sizing_rule_counts_live_transient_and_reserve_slots`, renamed `the_sizing_rule_counts_sectors`, with values for the new rule; `tests/sizing.rs`, its at-the-rule geometries replaced by geometries at the new rule, exactness checked on sectors, and three geometries that met the old rule added to the refused list; `tests/review_probes.rs` (the reviewer's probes, not oracle files): P3's geometries at the new rule and a refusal at the rule now fails it, P3b rewritten and un-ignored as above.

## R7-C8 adjustment (2026-11-27, branch `pqp/c9-refreeze` from `origin/pqp/c8-build` at `393d90a`)

Written by an oracle session that does not implement; nothing under `crates/*/src` changed. Ruling R7-C8 (U5) stands; the controller ruled (2026-11-27, owner-delegated, reversible) that the C9 oracle is adjusted for it, under the owner's standing grant of 2026-11-22, as F0 and M4b were in U5 round 2 and M3 for R7-C7. The outbox rules for the gate and the limit are in the design note, section "R7-C8 adjustment" (rules 1 to 4).

**Before** (C9 against the C8 build, `cargo test --manifest-path conformance/Cargo.toml --locked --test c9 --no-fail-fast`): 1 pass, 20 fail. Causes: 19 units because the world ticked only I, so R never answered I's statement and every send was refused K-09, which the outbox treated as a retryable refusal (T4: attempts counted, no seal; panics at `settle`, "pump seals its head", `Capability(K09)` from a direct `Node::send`, and the premises of the refused-seal and order units); `c9-accept-commits-before-the-core-is-asked` for the same reason (and, once the world exchanges, for the old limit, 179 against 178). `c9-the-node-lends-no-entropy-source` (static) passed.

**After** (same command, against the same build): 23 units; **20 pass, 3 fail**, each for a source change the builder makes (below). Every unit unrelated to the limit and the gate passes as before. A scratch copy of the build with those three source changes (about ten lines, outside the worktree, not committed) passes 23 of 23.

| Unit | Changed or added | One-line reason |
|---|---|---|
| shared `World::build` (every unit through `World::new`, `new2`, `build`) | changed | Completes the capability exchange (`exchange_caps`: I ticks, each receiver ticks, I ticks, every frame carried both ways), design note U5 section 13 category 1; it asserts the gate open at I and I's statement accepted at R and R2 |
| shared `World::paired` | added | `build` without the exchange, R on a given profile: the fixture of the two new units |
| `c9-ended-session-shows-not-sent-and-keeps-the-body` | changed | `exchange_caps` after the re-pairing's hello: the new session has its own gate |
| `c9-sealed-entry-of-an-ended-session-is-not-sent` | changed | The same, for its re-pairing |
| `c9-accept-commits-before-the-core-is-asked` | changed | The body limit is the R7-C8 limit, `user_limit(MESHTASTIC, MESHTASTIC)` = `max_frame - 21 - 33 - 1` (178), read from the frozen §7.1 totals and the draft's "Frame: application message" total as the C8 units read them, and checked equal to `Node::max_user_body`; every other assertion unchanged (a body of exactly the limit is delivered, one byte more is `BodyTooLong`) |
| `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once` | added | Rule 1: K-09 is a wait: held, `Waiting` once, no attempt, no write on either medium, kept across a power loss, sent as one frame at the first pump after the exchange, delivered once, never offered again |
| `c9-a-body-over-the-peer-limit-is-refused-and-blocks-nothing` | added | Rules 2 and 3: I on Meshtastic, R on MeshCore; after the exchange `accept` above the peer's limit (127) is `BodyTooLong` with nothing written, at it is taken; a body taken before the exchange and now too long is `NotSent(TooLong)` once, kept, never sent, and the entries behind it are delivered once each, in order |

No expected frame list moved: no C9 assertion counts I's entries from the pairing on, and a statement takes its entry before the first user message. Not weakened, each checked in the diff: send-once (every "delivered once" and "never offered again" stands, and the new units add two), commit before release (O2 asserts unchanged), every power-loss unit (their loops and fault positions are computed from runs, unchanged), the sizing rule and the refused-seal unit (unchanged; its 3 x 2 region is not touched by the exchange), the holder RNG gates (unchanged), and the heap scans (`m2_heap_scan.rs`, not a C9 file, not touched).

**What the builder implements in `cairn-delivery`** (each turns one failing unit green; checked on the scratch copy):

1. `OutboxConfig::new`: `max_body = profile.max_frame - 21 - 33 - 1` (the application type byte of R7-C8). Turns `c9-accept-commits-before-the-core-is-asked` green. The `src/lib.rs` unit test that asserts `233 - 21 - 33` changes with it.
2. `Outbox::pump`, the result of `Node::send`: `Err(CoreError::Capability(CapsFailure::K09))` is T3 (wait: `Waiting` once per episode, keeping the row's `waiting` mark, no attempt, no `next_retry`), not T4. Turns `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once` green.
3. `Outbox::accept`: also `BodyTooLong` when `node.max_user_body(peer)` is `Some(limit)` and the body is longer, in the same place of the refusal order. Turns `c9-a-body-over-the-peer-limit-is-refused-and-blocks-nothing` green (its `NotSent(TooLong)` half already holds through T5).

**`crates/cairn-delivery/tests`: the 8 failing tests** (`cargo test -p cairn-delivery`, against the build; none is in `oracle_files.txt`, so the builder adjusts them with the source):

| Test | Cause | Adjustment |
|---|---|---|
| `expiry.rs::an_entry_made_not_sent_is_shown_before_it_expires_at_retention_zero` | `support::node()` pairs I with no peer, so the gate never opens and nothing seals | `support::node()` completes the exchange: a real R and the three ticks, or a forged R statement with `ack_generation` 1 and `wants_ack` clear (U5 section 13 category 1), or the finished exchange state written into I's store as M4b's `limit::exchange` does |
| `order_and_refusals.rs::a_refused_erase_keeps_the_entry_listed` | the same fixture | the same |
| `order_and_refusals.rs::seq_order_holds_across_freed_rows` | the same fixture | the same |
| `sizing.rs::a_region_at_the_sizing_rule_never_refuses_a_full_outbox` | the same fixture | the same |
| `review_probes.rs::p1_power_loss_two_peers_lossless_exactly_once` | its own world pairs with R and R2 (lines 159 to 168) and never exchanges statements | exchange after the hellos (I, R and R2, I ticks, frames carried both ways) |
| `review_probes.rs::p3_region_at_the_sizing_rule_never_refuses` | the same world | the same |
| `review_probes.rs::p3b_a_power_loss_wedges_a_region_at_the_sizing_rule` | the same world, and its re-pairing (lines 483 to 490) | the same, and after each re-pairing |
| `review_probes.rs::p6_unreadable_row_and_seq_order` | its pairing at lines 903 to 907 | the same |

Also for the builder: `sizing_power.rs` passes against the build, but its pairing (lines 58 to 66, and the re-pairing at 278 to 282) never exchanges statements, so its sweep probably never seals or carries anything and passes on the queued path alone. It needs the same exchange, and a premise that the sweep seals and delivers, or its C9B-1 evidence no longer covers the seal and `carried` mutations. The `src/lib.rs` test `233 - 21 - 33` (item 1 above) is the ninth change.

**Checklist.** Regenerated with `python3.11 scripts/gen_checklist.py m7 --baseline 73ee1552aa3e828a2a59d3f85995d725d0bfe99c --rules stages/02_build/loop/c9/rules.tsv` (the round 2 command and baseline), then `milestone` set to `c9`: 23 units, all `pending`. `rules.tsv` has 23 rows. `oracle_files.txt` is unchanged (3 paths); `oracle.sha256` regenerated, and `shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` passes.

**Re-freeze: `ORACLE_c9` = `ebcbf8f`** (`ebcbf8ffe5c2faa3ae4bb4d2653f42f16e682ec0`, "oracle(c9): re-freeze for ruling R7-C8 (exchange gate, per-peer body limit)", 2026-11-27, on `pqp/c9-refreeze`). It supersedes `de0e8cd`. The re-frozen oracle is not yet reviewed.

## Build after the R7-C8 re-freeze (2026-11-27, branch `pqp/c8-build`, by the U5 build session)

`origin/pqp/c9-refreeze` (`509128b`) merged. Before the source changes, `--test c9` passed 20 of 23: the three units named in "What the builder implements" failed. Three changes in `crates/cairn-delivery/src`: (1) `OutboxConfig::new`: `max_body = max_frame - 21 - 33 - 1`, the 1 read from the draft's "Frame: application message" total (source and SHA-256 recorded beside the constant); (2) `Outbox::pump`: `Capability(K09)` from `Node::send` is the T3 wait, taken before the row's `waiting` mark is reset, so `Waiting` is shown once per episode, no attempt is counted and nothing is written; (3) `Outbox::accept`: `BodyTooLong` when `Node::max_user_body(peer)` is `Some(l)` and the body is longer than `l`, after the configured-limit check. After: `python3.11 scripts/conformance_done.py --list c9`: pass 23, not-implemented 0, fail 0, missing 0; all 23 marked `done`. The adjusted `cairn-delivery` tests are listed in `stages/02_build/loop/c8/build_adjustments.md`. No C9 oracle file was edited.

ACCEPT WITH CHANGES (9 findings: 1 high, 4 medium, 3 low, 1 informational)

# C9 oracle (plan unit U6, the persistent outbox `cairn-delivery`; proposed ruling R7-C9): review before the build

Reviewed: `ORACLE_c9` = `e8335d1` as frozen (`shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` passes at the reviewed tip `1de3e17`, branch `pqp/u6-design`). Date 2026-11-26. Files: `stages/00_design/output/u6_outbox_design.md` (with proposed ruling R7-C9 and open points O-1 to O-12), `conformance/tests/c9.rs`, `conformance/tests/c9/units.rs`, `stages/02_build/loop/c9/`. Read for comparison: U6 and F6 in `docs/superpowers/plans/2026-11-25-p-eq-qp.md` and `research_notes/Internet privacy reimagining/kimi-assessment-2026-11-25.md`; specification v0.3 §7.3 to §7.7 (lines 562 to 613); R7-37 in `revision7_rulings.md`; the U7 rulings of 2026-11-26 in `decisions.md`; `crates/cairn-store` (README, `commit.rs`); `crates/cairn-core/src/node.rs`, `node/carrier.rs`, `node/rows.rs`, `session/receive.rs`; `crates/cairn-primitives/src/entropy.rs`; `scripts/check_entropy_sites.py`; `conformance/tests/m2_heap_scan.rs`; the precedent `stages/03_verify/output/c7_oracle_review.md`.

Who: one Claude session (Opus) that wrote neither the design, the oracle nor any of the crate. This is a review by an AI session. No human has checked it.

**Summary.** The design meets the four items of U6's test column for power loss, and its central argument holds against the core: an entry is offered to the core only while `Queued`; a `Sealed` record never goes back to `Queued` except through a seal commit that was not durable, and then no frame was emitted (O2); a re-released message frame finds no tag at the receiver in every receiver state I checked, because the core erases the entry and commits before it delivers (§7.4 step 7, line 579). I wrote my own prototype of the design (no access to the designer's): it passed all 10 units on its first run, so I found no unit that fails a correct implementation. But six wrong implementations of mine also pass all 10 (C9O-1); two of them lose a message without a word. The design itself has one message-loss path (C9O-2, shown by a probe), a lent entropy reference that the borrower can overwrite (C9O-3, shown by a probe), an at-rest exposure of queued bodies that the ruling does not state (C9O-4), and a refusal path that burns counters with no backoff (C9O-5). Item 8 needs no new `unsafe` file (C9O-8).

## Findings

| ID | Severity | Finding | Change wanted |
|---|---|---|---|
| C9O-1 | High | **Six wrong implementations pass all ten units.** Mutants of my prototype that survive: `anyth` (T6 releases a `Sealed` entry's frames although the session's `th` changed), `not7` (T7 never erases a `Sealed` entry of a deleted or replaced session: flash held for ever), `carriedqueued` (T12 not enforced: `carried` on a `Queued` entry erases it, the message is lost and never sent), `cancelsealed` (T11 not enforced), `unreadabledestroy` (T10 broken: `open` deletes a row whose records do not load, against O-7 and R7-20, so a message is destroyed on a read error), `onepeer` (a pump offers one entry in all instead of one per peer). Cause: every unit uses one peer (`fp(2)`), no unit holds a `Sealed` entry across a session deletion or a re-pairing, no unit makes an entry record unreadable, no unit calls `carried` on a `Queued` entry or `cancel` on a `Sealed` one, no unit runs with the RNG test failed, and no unit loses power during `cancel`, the `NotSent` commit (T5), the T7 erase or the first open's marker commit. | Add units, then re-freeze `ORACLE_c9`: (a) T6/T7: a `Sealed` entry, then the session deleted, and separately re-paired: `open` returns none of its frames and the pump erases it (kills `anyth`, `not7`); (b) T10: `fail_reads` on one entry's record at an open: the row is listed `NotSent(Unreadable)`, nothing is written, and the next open loads it whole (kills `unreadabledestroy`); (c) T11 and T12 return `WrongState` and change nothing (kills `cancelsealed`, `carriedqueued`); (d) two peers in one pump, my probe P3 (kills `onepeer`); (e) `open` and `accept` refuse `Rng` and write nothing while `rng_ok()` is false, my probe P2; (f) power loss, plain and torn, at every mutation of `cancel`, of the T5 commit and of the first open's marker commit, with the R10 dump checks of the erasure unit after the reboot. |
| C9O-2 | Medium | **T7 erases a sealed message whose session is only out of service for one boot.** T6 releases frames only when `th == node.session_th(peer)` and T7 erases when they differ "or no session". `session_th` is `None` for a row the table lists but the node does not serve at this boot (a read error, R7-22; `Node::sessions` shows it `Paired` with `view: None`). Probe P1: accept, pump (sealed; the frames never reach R), power loss, I's node boots with `ReadFault::Record(1)`, `open` returns no frame, the pump emits `Erased`, the next boot serves the session again and the message was never sent. The application was shown `Erased`, not "not sent". This contradicts T3 of the same design, which treats "out of service" as a wait, and R7-20's purpose (nothing destroyed on a failed read). | T6 and T7 decide on the table, not on `session_th` alone: erase only when the table no longer lists the peer or a served session of the peer has another `th`. A listed row that is not served (out of service, or lost at this boot) keeps the entry `Sealed`, releases nothing and erases nothing. When T7 erases a `Sealed` entry that was not reported carried, show `NotSent(reason)` (R7-37 (v)), not `Erased`. Add P1 as a unit. |
| C9O-3 | Medium | **`Node::with_holder_entropy` lets the borrower replace the node's entropy source.** The closure gets `&mut CheckedEntropy<E>`. Nothing stops `*rng = CheckedEntropy::new(chosen)`. Probe P4 does exactly that: the call returns `Some(Ok(()))`, `rng_ok()` stays true, and the node's next draw is the caller's chosen bytes. The repeat history of the continuous test is reset with it. It does not weaken the continuous test on a draw, and the startup-test gate holds (`None` while `rng_ok()` is false). But it is a second place where randomness can enter the node after boot (threat T7). `check_entropy_sites.py` would catch `CheckedEntropy::new(` inside `crates/`. It does not scan application code or test code, and `core::mem::swap` with another node's lent source needs no `new` at all. In production it matters only if the code holding `&mut Node` is less trusted than the code that called `Node::boot`; today they are the same firmware. | Preferred: lend no reference. Give `Node` narrow holder methods that make the store calls the outbox needs on the holder's own `Store<OM>` (`boot_keeping`, `format_keeping`, `commit_table`, `create_session`, `delete_session`) and one that fills a holder id, each `None` while `rng_ok()` is false, so no `&mut CheckedEntropy` leaves `node.rs`. If the closure stays, R7-C9 item 8 says the borrower can replace the source and that `cairn-delivery` must neither assign through nor swap the reference, and a test checks the crate's source for it. Also: with the closure, `open` must check `rng_ok()` before it moves the medium into the closure, or a `None` drops the medium. Section 9.2 should say so. |
| C9O-4 | Medium | **Queued and not-sent bodies can be read from a seized device, possibly for a long time.** The store encrypts each record under wrapping keys that live in key slots on the same flash. That gives erasure, not confidentiality against someone who holds the device (P7 and P8, physical attacker). A `Queued` entry, which may wait for days while its session is capped, and a `NotSent` entry, which keeps its body "until the application cancels it" (O-6, item 10), are therefore plaintext-recoverable from a flash dump for that whole time. Before U6 such a body lived only in the application's RAM (R7-37 (vi)). R7-37 named this exact cost against its option 3 ("user plaintext is written to flash"). Item 7 says only when a body becomes unrecoverable. It also omits the store's power-loss backstop: after a power loss inside `cancel` or `carried`, once the global commit is durable, the entry's key slot stays on flash until the next boot finishes step 3 (line 680). | State the exposure in R7-C9 item 7 and in the threat model beside P7 and P8. It is the owner's to accept: bodies of waiting and not-sent messages are on flash, readable by a holder of the device until they are sealed or cancelled, and for one boot after a power loss inside an erase. Consider a bound on `NotSent` retention (an age or a count after which the body is erased and the entry shown as erased). |
| C9O-5 | Medium | **A seal refused with nothing written spends a counter at every pump.** T2f and O-11: a seal commit refused without poisoning leaves the entry `Queued` and drops the frames. The next pump asks the core again, with no attempt counted and no backoff. This is reachable: `commit_session` does not poison on a step-1 key write refused with `NoErasedLocation` (`poison_from` in `cairn-store/src/commit.rs`; "the caller may make room and call again"). An outbox ring with no erased location therefore makes every pump spend one entry of the session, and every 32 spend a block, with nothing on air, until the session reaches its cap. The first such `Node::send` after a boot also releases first a boot RESYNC still held for the session (`release` in `node/carrier.rs`), and T2f drops that RESYNC for good. This causes no duplicate and no reuse, but it burns the sending chain and drops the rule (a) RESYNC for no reason: a RESYNC carries no body, and the core committed it. | T2f counts an attempt under T4's backoff. On T2f, hand the outputs' RESYNC frames to the platform and drop only the message frames (DATA, DATA_RK): O2 exists for bodies. Add a unit on a ring that refuses the seal's key write: the pumps keep the backoff bound, the node's position advances at most once per allowed offer, and a held boot RESYNC still reaches R. |
| C9O-6 | Low | **"Every re-released frame is rejected as a replay" is true of message frames only.** An entry's stored frames can include RESYNC frames: a held boot RESYNC that `Node::send` releases first, or a rule (b), (c) or (g) RESYNC sealed by the send. On a second receipt such a RESYNC can open again as the kept entry (§7.6, "a retransmission of the kept entry opens again and changes nothing except through rule (f)"). Or, under R7-C7, it can be accepted fresh once if the receiver took the DATA of its block but not the RESYNC (only r and k change). Neither delivers a body (M2, line 613), and stored RESYNCs are never flagged: an entry is offered only when the session is not capped, and a capped boot RESYNC goes out through `tick`. So the guarantee holds as stated in M2's terms. | Section 5 and item 5 say "no body is delivered twice and no entry is used twice". They do not say "every copy is rejected". Name the RESYNC case and why it is harmless. |
| C9O-7 | Low | **Item 9 (O-3) reads line 602 against its words, and only that order is tested.** Rule (a) says the boot RESYNC goes "before any other frame". The design hands recovered pre-boot frames to the carrier first. Its reason is right: if the boot RESYNC moves the receiver to the lease block first, a recovered message whose block needed its own RESYNC lies below the new window floor. Old blocks b and b + 1 become skipped keys, but a block reached only through a RESYNC was never derived. Safety holds in both orders. `Outbox::open` cannot enforce the order; the platform does. Every unit uses the chosen order (`World::resume`, and the power-loss unit). | List item 9 for the owner as a reading that departs from a frozen line (not a gap the text leaves open). Add a unit that runs the literal order (boot outputs first, then the recovered frames) over the section 5 rows and asserts "at most once" (no unit runs that order). |
| C9O-8 | Low | **Item 8 asks for an `unsafe` exception that is not needed.** `conformance/tests/m2_heap_scan.rs` already carries the allocator and already takes tests beyond M2: M4bR-1 added two and M7R-4 added more, each recorded as "no `unsafe` is added" and "the ruling of 2026-11-21 is not widened" (`decisions.md`, lines 772 and 802). After section 9.3 the conformance package depends on `cairn-delivery`, so a test in that file can drive an `Outbox` on a `MemMedium`. `conformance-pairing/` is the wrong home: its exception is scoped to scanning the pairing machines (ruling of 2026-11-26), and it would need its own manifest change. | Replace R7-C9 item 8's heap half and O-12. The outbox heap scan becomes new tests in `conformance/tests/m2_heap_scan.rs` (for example a 16-byte marker body through accept, seal, cancel, `body()` and a reboot, asserting that no freed block holds the marker), with no new `unsafe`, no new file with an allocator, and no change to the `CLAUDE.md` exception. If the file's length is a concern, a `#[path]` module of that same test target holds the bodies and the allocator stays in the one file. |
| C9O-9 | Info | **A writer of the outbox medium can make a message be delivered twice.** U7-S2 records that one earlier key slot and one record frame roll a session back unnoticed. The same holds for an outbox entry. Rolled back from `Sealed` or erased to `Queued`, it is offered to the core again, which seals a new frame at a new counter that the receiver delivers as a second message. No counter or key is reused. This is the physical attacker of P7 and P8, not a power loss, so it is outside section 5's claim. | One sentence in section 5 "What this does not give" and beside U7-S2 in the threat model. |

## Answers to the seven questions

**1. U6's test column.** Power loss at every write boundary: met for `accept`, the core's commit, the seal and `carried` (section 5 table; my prototype passes the power-loss and no-body-twice units, plain and torn, on both media). Not covered by a unit: `cancel`, the T5 commit, the T7 erase, the first open's marker commit (C9O-1 f). A capped session keeps the body and sends it after recovery: met (T3 writes nothing and counts no attempt; the capped unit checks it across a reboot). No body sent twice as two messages: met against power loss. It does not hold against a writer of the medium (C9O-9). Full outbox refuses: met (`Full`, `PeerFull`, nothing written, nothing evicted).

**2. The central claim against the core.** Message frames: `Session` erases the opening entry and commits before it delivers (`session/receive.rs`, `erase` then `commit_receipt`, then `body`; line 579), and a replay "finds no tag because its entry has been erased" (line 581). By receiver state:

| Receiver state at the second copy | Outcome for a re-released message frame |
|---|---|
| Window moved (b advanced) | Entry erased at first acceptance; if the first copy never arrived, the entry is a skipped key (accepted once) or gone (a lost message, never a duplicate) |
| RESYNC accepted since | No RESYNC moves a position back (§7.6 "Otherwise change no position"; R7-C7 item 1: a late RESYNC sets r and k only); used entries stay erased |
| Receiver rebooted | The erasure was committed before delivery; the reloaded state has no entry |
| Receiver re-paired | New `s0`, new keys: no tag, or a colliding tag that fails AEAD (M-04, entries kept) |
| Epoch changed | The retained epoch's used entries are erased like any other; after the retention ends the chain is gone |
| RESYNC frames in the entry | Not always rejected; harmless (C9O-6) |

A sealed entry cannot be re-sealed with a new counter after a power loss. A `Sealed` hot record is never offered (T6, T7, T8, T11), and its cold record holds frames, not the body. The entry is found `Queued` again only if the seal's hot record was not durable, and then O2 kept every frame of that hand-over off the air (the oracle's (a) rows check both ends of the seal). The one exception is a writer of the medium (C9O-9). Session ended or re-paired between seal and resend: T6 releases nothing and T7 erases, which is right for a deleted or replaced session. But the same rule also erases on a session only out of service (C9O-2), and it shows `Erased` where R7-37 (v) asks for "not sent".

**3. Erasure and secrets.** After send: the body's cold record stays on flash under a cold key that only the superseded hot record named, and that hot record's wrapping key is destroyed by the seal's step 4 (line 672). The live records hold ciphertext frames. After cancel or carried: the global commit drops the row, the hot key slots are destroyed (line 688), and boot step 3 removes the records. After deletion of the node's session: a `Queued` entry becomes `NotSent(NoSession)` and keeps its body readable on flash until `cancel` (C9O-4). A `Sealed` one is erased at the next pump. After a power loss mid-erase: either the row is still listed (`cancel` returned an error; O-10), or the row is gone but its key slot stays until the next boot's step 3 (C9O-4). Storing sealed frames keeps nothing that R10 would have erased. The frames are the same bytes that went on air, under entries the core erased; the hot record adds `peer` and `th`, which the node's store holds anyway. Item 8: **no new test-only `unsafe` exception is needed. Put the outbox heap scan into `conformance/tests/m2_heap_scan.rs`** (C9O-8).

**4. `Node::with_holder_entropy`.** It does not weaken the startup gate or the continuous test of each draw. It does let the borrower overwrite the node's checked source with one of its choice (C9O-3, probe P4). The design's rule that a `StoreError::Entropy` from the closure sets `rng_ok` false covers refused draws that come back as that error. The store itself swallows a refused reseed draw (README, "If that draw fails, the step falls back"), as it does for the node's own commits, so this adds no new gap.

**5.** Table below. **6.** Prototype and mutants below. **7.** Dependencies below.

## 5. The open points and the ruling's items

| Item | Verdict | One line |
|---|---|---|
| O-1 Separate region, store unchanged | Agree | Keeps §8 frozen and reuses reviewed erasure; the platform cost (two regions, two rings) is the owner's to see |
| O-2 Node lends its entropy | Agree with change | Lend operations, not `&mut CheckedEntropy` (C9O-3); `open` checks `rng_ok()` before moving the medium |
| O-3 Recovered frames before the boot RESYNC | Agree with change | The liveness reason is right; it departs from line 602's words, so list it for the owner and test the other order too (C9O-7) |
| O-4 No timed retransmission | Agree | No duplicate either way; without a receipt a timer only spends duty cycle |
| O-5 Receipts out of scope | Agree | Nothing claims delivered |
| O-6 Ended session: `NotSent`, body kept | Agree with change | Right for `Queued`; bound the at-rest time (C9O-4); `Sealed` entries need the same rule instead of `Erased` (C9O-2) |
| O-7 Unreadable rows kept | Agree | Correct, but untested: `unreadabledestroy` passes all ten (C9O-1 b) |
| O-8 `Unknown { id }` and poison | Agree | Matches the store's M1-F13 contract; unit 1 checks every mutation of `accept` |
| O-9 Only `MESH` | Agree | Unknown bits are refused and tested |
| O-10 Interrupted cancel | Agree | Same contract as the store; untested (C9O-1 f) |
| O-11 Seal refused, nothing written | Disagree | No backoff, and the held boot RESYNC is dropped with the frames (C9O-5) |
| O-12 No heap scan without a ruling | Disagree | No ruling is needed: add tests to `m2_heap_scan.rs` (C9O-8) |
| R7-C9 1 Holder | Agree | `Outbox` is R7-37's holder with storage that survives power loss |
| R7-C9 2 Region | Agree | §8 governs the node's state store only; marker and version `0x01` are the outbox's |
| R7-C9 3 O1 | Agree | Tested at every mutation of `accept` and by "accept changes nothing on the node's medium" |
| R7-C9 4 O2 | Agree | Tested at both ends of the seal commit; extend to release committed RESYNC frames on T2f (C9O-5) |
| R7-C9 5 Once to the core, then byte-identical | Agree with change | Say "no body delivered twice, no entry used twice", not "every copy rejected" (C9O-6) |
| R7-C9 6 Bounds and backoff | Agree with change | T2f must take the backoff too (C9O-5) |
| R7-C9 7 Erasure | Agree with change | Add the at-rest exposure of waiting bodies and the one-boot backstop after a power loss (C9O-4) |
| R7-C9 8 Entropy and heap | Disagree in part | Entropy: lend operations (C9O-3). Heap: no new `unsafe` file (C9O-8) |
| R7-C9 9 Order after a boot | Agree with change | As O-3 (C9O-7) |
| R7-C9 10 Not sent | Agree with change | Cover `Sealed` entries, and do not erase on a session only out of service (C9O-2) |

## 6. Oracle quality: my prototype and its mutants

**Prototype.** Written on a scratch copy of `1de3e17` in the session's scratch directory (`c9proto/`, not in this branch and not committed): `crates/cairn-delivery/src/lib.rs`, about 980 lines with the mutant switches (`no_std`, `forbid(unsafe_code)`, the API of section 9.1, one `cairn_store::Store` on the region), a short `Node::with_holder_entropy` of section 9.2 in `node.rs`, and the path dependency in `conformance/Cargo.toml`. Mutants are selected at compile time by `option_env!("C9_MUTANT")`. Result: `cargo test --manifest-path conformance/Cargo.toml --offline --test c9`: **10 of 10 pass on the first run** (0.16 s). No unit failed for a reason of the oracle's. `cargo build -p cairn-delivery --target riscv32imac-unknown-none-elf`: exit 0. `scripts/check_entropy_sites.py`: clean.

Each mutant was run against the whole target with `--no-fail-fast`. "Killed by" lists the units that failed by assertion; I read every failure message to confirm it was the intended one.

| Mutant | Change | Killed by |
|---|---|---|
| `reseal` | re-seal instead of resend: the seal keeps the body, and `open` turns `Sealed` back into `Queued` | reboot-resumes, erased, no-body-twice, power-loss (R delivers a body twice) |
| `emitfirst` | frames emitted before the seal commit (O2 broken) | no-body-twice, power-loss |
| `lazy` | `accept` returns `Ok` before its create commit, which runs at the first pump (O1 broken) | all 10 |
| `hidecancel` | no erase on cancel: the hot record is marked cancelled, the body stays under a live key | erased |
| `perpeer` | per-peer cap ignored | full |
| `noceiling` | backoff without `retry_max_ms` | retry |
| `twice` | each `Queued` entry is loaded twice at `open` and both copies are offered | 9 of 10 (R delivers twice; only ended-session passes) |
| `foreign` | no region-marker check | region |
| `dropcapped` | the body is erased when the session is capped | capped |
| `waitattempt` | a wait counts an attempt | capped |
| `waitevery` | `Waiting` shown at every pump | capped |
| `order` | the head of a peer is its highest `seq` | reboot-resumes, power-loss, full |
| `timerback` | a timer that went back blocks the retry | retry |
| `ramnotsent` | `NotSent` kept in RAM only | ended-session |
| `keepbody` | the seal keeps the body as the cold record | erased, reboot-resumes, no-body-twice, power-loss |
| `anyth` | T6 ignores `th` | **none** (C9O-1 a) |
| `not7` | T7 never erases | **none** (C9O-1 a) |
| `carriedqueued` | T12 not enforced: `carried` erases a `Queued` entry | **none** (C9O-1 c) |
| `cancelsealed` | T11 not enforced | **none** (C9O-1 c) |
| `unreadabledestroy` | `open` deletes a row that does not load | **none** (C9O-1 b) |
| `onepeer` | one offer per pump in all | **none** (C9O-1 d; killed by probe P3) |

**Totals: 21 mutants, 15 killed, 6 survive.** The eight the brief asked for (`reseal`, `emitfirst` and `lazy` for the two halves of "seal before commit", `hidecancel`, `perpeer`, `noceiling`, `twice`, `foreign`, `dropcapped`) are all killed. Each survivor is a design row with no unit, not a weak assertion in a unit that exists. The designer's prototype and its 16 mutants were not available to me; my mutants overlap theirs in 9 cases and add 12.

**Probes** (scratch target `c9probe`, which reuses the units' fixtures; not committed):

| Probe | Asserts | On the design-faithful prototype |
|---|---|---|
| P1 | a sealed, uncarried message survives one boot with its session out of service | fails: `Erased`, then the message is never sent (C9O-2) |
| P2 | `open` refuses `Rng` and writes nothing while the RNG test failed | passes |
| P3 | one pump offers the head of each of two peers | passes; fails on `onepeer` |
| P4 | the lent source cannot be replaced | fails: the node then draws the caller's bytes and `rng_ok()` stays true (C9O-3) |

## 7. Dependencies

`cairn-delivery` needs only workspace crates and one crate already in the tree: `cairn-core` (`Node`, `Output`, `SessionRow`, `CoreError`, `Profile`, `Fingerprint`), `cairn-store` (`Store`, `Medium`, `StoreError`, `SessionStatus`, `MAX_SESSIONS`), `cairn-primitives` (`CheckedEntropy`, `Entropy`, only because of the closure of section 9.2; with the change of C9O-3 it may need none), and `zeroize =1.9.2` with `alloc`. **No new third-party crate.** In the prototype the regenerated `conformance/Cargo.lock` differs only by the `cairn-delivery` package and its four dependency names. The crate must not depend on `cairn-store/test-util` outside `[dev-dependencies]` (M1-F12). In the conformance package, feature unification turns on `cairn-core/test-hooks` under `cairn-delivery` as well, which is harmless there and never reaches firmware. `conformance/Cargo.toml` and the lock are protected manifests, so the controller authorises the one line of section 9.3.

## Commands and exit statuses

- `shasum -a 256 -c stages/02_build/loop/c9/oracle.sha256` at `1de3e17`: exit 0 (three paths OK).
- Scratch copy (`git archive` of `1de3e17` plus the prototype): `cargo test --manifest-path conformance/Cargo.toml --offline --test c9 --no-fail-fast`: exit 0, 10 passed. With each `C9_MUTANT`: exit 101 for the 15 killed and 0 for the 6 survivors, as tabled. `--test c9probe`: P2 and P3 pass, P1 and P4 fail (as tabled). `cargo build --offline -p cairn-delivery --target riscv32imac-unknown-none-elf`: exit 0. `python3.11 -I scripts/check_entropy_sites.py .`: exit 0.
- Nothing in `crates/`, `conformance/` or any manifest of this worktree was edited.

## What this review did not cover

- The designer's prototype and its 16 mutants, which I could not see; I judged the oracle against my own prototype only.
- `make verify`, rustfmt and clippy on the prototype. Not run: this branch adds one document, and the prototype is not for merging.
- The heap half of R10 for the outbox: no heap scan was written (C9O-8 proposes where).
- The receiver with several sessions, the `pairing` feature, replacing pairings in progress (a peer listed twice) and the Braid (CHUNK and ACK are dropped by the node today).
- A proof of section 5. The receiver-state table above is an argument from the specification and the code I read, not a model check. Tag collisions were taken at the specification's rates.
- Flash sizing of the outbox region and record sizes on a real medium (Phase 3); C9O-5 assumes only that a ring can run out of erased locations.
- Stage 1 carriers, mailbox delivery and receipts (out of the design's scope).

## Delta review of round 2 (2026-11-26)

ACCEPT WITH CHANGES (all nine round-1 findings closed; 4 new findings: 0 high, 0 medium, 3 low, 1 informational)

Reviewed: `git diff cfca74f origin/pqp/u6-design`, tip `49edf8a`, `ORACLE_c9` = `de0e8cd` (21 units; `oracle.sha256` passes at the tip). Same reviewer, an AI session (Opus); no human has checked it. Delta only: the design note, `c9.rs`, `c9/units.rs`, `stages/02_build/loop/c9/`, the session log.

### (1) Round-1 findings

| Finding | Closed? | Evidence |
|---|---|---|
| C9O-1 | Yes | 11 new units. All six of my round-1 survivors are now killed (table below) |
| C9O-2 | Yes | Session classes (Gone, Replaced, Unavailable, Available); T6u keeps a sealed entry; T7 commits `NotSent`, `Erased` is gone; probe P1 is now a unit (`unavailgone` killed) |
| C9O-3 | Yes, with one gap (C9O-12) | `with_holder_entropy` is replaced by six holder methods; a static unit checks that no `pub fn` of `node.rs`/`node/` has `CheckedEntropy` in its signature and that `cairn-delivery` never names it |
| C9O-4 | Yes, with one gap (C9O-11) | T13, `not_sent_retention_ms` = 72 h, stored `not_sent_at`, erasure wins on a clock that went back; P10 and threat text proposed |
| C9O-5 | Yes | T2f backs off under T4 and releases RESYNC frames as `Event::Node`; unit on a 3-by-2 region (`nosealbackoff`, `dropresync`, `leakdata` killed) |
| C9O-6 | Yes | Section 5 and item 5 now say "no body delivered twice, no entry used twice", with the RESYNC case |
| C9O-7 | Yes | Kept as an owner item; `c9-boot-resync-first-order-delivers-at-most-once` runs the literal order |
| C9O-8 | Yes, as a plan | Heap tests go into `m2_heap_scan.rs`, written by the builder. No checklist unit tracks them (C9O-13) |
| C9O-9 | Yes | Section 5, P10 and the threat text |

### (2) My prototype against the 21 units

My round-1 prototype, adapted only to the new API: the six holder methods in a scratch `node.rs`, the 84-byte hot record, states 0 to 3, the session classes, T6p, T6u, T7 to `NotSent`, T13, the T2f backoff with RESYNC release, `Expired`, `body_kept` and `not_sent_at_ms`, and the refusal order. It passes **21 of 21 on the first run** (0.17 s), so no unit fails a correct implementation. 31 variants were run against the whole target with `--no-fail-fast`. **28 of the 30 mutants are killed; 2 survive.**

| Mutant | Killed by |
|---|---|
| round-1 survivors: `anyth`, `not7` | sealed-entry-of-an-ended-session, power-loss-inside; plus unavailable-session (`anyth`) and not-sent-body-expires (`not7`) |
| `carriedqueued`, `cancelsealed` | wrong-state-calls |
| `unreadabledestroy` | unreadable-entry |
| `onepeer` | each-peer-gets-one-offer |
| `unavailgone` (unavailable treated as gone) | unavailable-session |
| `replacedwait` (replaced treated as unavailable) | ended-session, sealed-entry-of-an-ended-session |
| `release2` (T6p releases again what `open` released) | reboot-resumes, no-body-twice |
| `clockback`, `noexpiry`, `offbyone` (`>` for `>=`), `expirerestart` (`not_sent_at` read as 0) | not-sent-body-expires |
| `unreadableexpire` (an unreadable row expires) | unreadable-entry |
| `nosealbackoff`, `dropresync`, `leakdata` (T2f emits the message frame as `Event::Node`) | refused-seal |
| round-1 killed ones rerun: `emitfirst`, `perpeer`, `noceiling`, `twice`, `foreign`, `dropcapped`, `waitattempt`, `waitevery`, `order`, `timerback`, `keepbody` | killed again, by the round-1 units and more |
| **`no6p`** (T6p never releases) | **none** (C9O-10) |
| **`holderrng`** (the six `Node` holder methods ignore `rng_ok`; the outbox still checks it) | **none** (C9O-12) |

### (3) The six holder methods

- **Choose entropy:** no. No reference to the source leaves `node.rs`, so it cannot be assigned or swapped. `E` is reachable only through `Node::boot`'s argument, as before.
- **Observe entropy:** yes, by design, and no worse than before. `holder_id` returns 16 fresh bytes per call with no limit. A `holder_create` or `holder_format` on a caller's own medium writes the wrapping key the store derived from fresh draws in clear into the caller's key slots. Both observe the node's stream; they do not predict it unless `E` is weak. They also let a caller drain the source and flush the 8-draw repeat history (it cannot make the check accept a repeat).
- **Records of the node's own region:** not while the node lives. Its `Store` is private, the holder methods take the medium by value, and `&mut M` is not a `Medium` (no blanket impl), so `holder_boot(node.medium_mut())` does not compile. A caller who consumes the node (`into_medium`) can boot that medium through another node's `holder_boot` and create or delete valid records in it. That is no more than `cairn_store::Store::boot` with a `CheckedEntropy` built outside `crates/` already allows, and `Node::medium_mut` already gives raw writes. The design's sentence "the node's own store is never reachable through them" should add "while the node runs".
- **Bypass `rng_ok()`:** not in the design: each method refuses first. But nothing tests the gates in `Node`. The outbox checks `rng_ok()` itself before every call, so `holderrng` passes all 21 (C9O-12). A refused reseed draw inside a global commit is still swallowed by the store and does not clear `rng_ok`, as for the node's own commits (no change).

### (4) Ruling item 9

Agree that it is safe. The section 5 argument rests on message-frame replay rejection and on O2, and neither depends on order; the new unit shows at most once under the literal order, and my prototype passes it. Agree that the literal order cannot be followed per chain *reliably* with today's core. The node holds the boot RESYNC of every session after the first (`held`), releases one per `boot_resync_gap_ms` through `tick` or before that session's next frame, silently drops one whose session halted (`release_next_held`), and offers no query. A platform therefore cannot know when a given peer's boot RESYNC has gone. Counting Paired rows does not work because of the halted case, and some sessions seal none. A read-only `Node` query (whether a boot RESYNC is still held for `peer`) would make the literal order followable; that is the owner's alternative to the reading, and it should be named in item 9.

### (5) O-13

The sizing rule is enough for liveness *if it holds*. A region sized for `capacity + 1` live key slots, one transient slot and the reclaim reserve always has room for the one key write a `cancel`, `carried` or T13 erase needs, so a separate reserve for cancel would be the same rule written twice. But the rule is unchecked. The outbox cannot read the geometry, and a region that shrinks in the field (worn or failed sectors) or is misconfigured is exactly the 3-by-2 case of the refused-seal unit. There, **T13 and `cancel` cannot erase either**, so item 7's retention promise silently fails and not-sent bodies stay on flash past 72 hours (C9O-11). So: a reserve is not needed, but the bound must be enforced or reported. Either the platform declares the region's geometry in `OutboxConfig` and `open` refuses `Config` when `capacity` does not fit, or `cairn-store` gains a read-only count of erased locations and `accept` refuses `Full` while fewer than one erase's worth would remain. The second is a store change and the controller's call; the first needs no change outside the crate.

### New findings

| ID | Severity | Finding | Change wanted |
|---|---|---|---|
| C9O-10 | Low | **T6p is unreachable with today's `Node`, so `no6p` survives.** A session's class can become Available after `open` only if a row starts being served without a boot, and `Node` loads rows only in `Node::boot` (`node/rows.rs` `load_rows`, its one caller at `node.rs` line 265). An entry sealed in this open is marked released by its seal. Not an oracle defect. | Say in T6p that it is defensive (for a future core that loads rows later), or drop it. No unit is needed. |
| C9O-11 | Low | **The retention bound (T13) and the exposure statement have two holes.** (a) On a full region the T13 erase and `cancel` are refused like the seal (O-13), so a not-sent body outlives its retention with nothing shown. (b) A queued entry of a session that stays Unavailable (a row lost at every boot that the user never deletes) waits for ever. Section 7 and the proposed P10 text name only "while its session is capped" for the unbounded case. | (a) As (5): enforce or report the sizing rule, and have T13 show the failure (an event, or `Pumped.error`, already the case in the prototype) so the application can tell the user. (b) Add "or its session is unavailable" to section 7, item 7 and the P10 and threat text. |
| C9O-12 | Low | **The `rng_ok` gates of the six holder methods are untested.** `holderrng` (the gates removed from `Node`) passes all 21 because the outbox checks first; the designer's `rngignored` removed both. The gates in `Node` are the ones threat T7 relies on for any other holder. | A `cairn-core` test, in the builder's slice: with the startup test failed, each holder method returns `StoreError::Entropy` and writes nothing, the two that take a medium return it inside `KeptMedium`, and a refused `holder_id` draw clears `rng_ok`. |
| C9O-13 | Info | **Bookkeeping.** `stages/02_build/loop/c9/progress.md` line 37 still proposes round 1's `conformance/tests/c9_heap_scan.rs` with a copied allocator, against section 7 and item 8 as revised. No checklist unit or `rules.tsv` row tracks the heap test the builder must add to `m2_heap_scan.rs`, so the loop cannot see it missing. | Correct line 37. Name `outbox_body_not_left_in_freed_heap` as a gate item of the build slice (it runs in `make verify` once written). |

### Not covered by this delta

The undiffed parts of the design (read in round 1); `make verify`, rustfmt and clippy on the prototype; the heap test (not written yet); a riscv build of the round-2 prototype (round 1's built); the proposed P10 and threat text beyond their content (protected files, not edited here).

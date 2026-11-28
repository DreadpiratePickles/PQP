# S1-U1a review: the receive disposition

Verdict: **PASS WITH FIXES.** The build never returns `Accepted` for a frame whose receipt commit did not return. No path I traced or tested breaks that. The fixes are test-only: the oracle does not pin the most dangerous wrong value on one path (S1A-2). There is also one pre-existing loss case for the owner and controller (S1A-1).

This is an AI review by a deep-tier session that wrote none of the unit. It is not a human cryptographer's review.

Branch `pqp/review-s1-u1a`, cut from `origin/pqp/s1-u1a-build` at `ecc2742`. Nothing under `crates/*/src`, no oracle file and no existing test was changed. One probe file was added: `crates/cairn-core/tests/s1a_review_probes.rs`.

## What was read and run

Read: the S1-U1a entry and S1-U1's delete and pass rule in `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`; draft `docs/spec-drafts/v0.4/internet-slice.md` §1.3; `stages/02_build/loop/s1a/progress.md`; `conformance/tests/s1a.rs`, `s1a/api.rs`, `s1a/support.rs`, `s1a/units.rs`; the diff `origin/P=QP...origin/pqp/s1-u1a-build -- crates/cairn-core/src`. Also the code under it: `session/receive.rs` (`receive_mode`, `receive_inner`, `halt_receipt`, `commit_receipt`), `session/window.rs` (`recv_window`, `drop_resync`), `session.rs` (`on_frame`, `on_frame_traced`, `receive_traced`), `node/carrier.rs` (`accepted`), and the destroy step of `cairn-store/src/commit.rs`.

Run (all with `CARGO_INCREMENTAL=0`, in the review worktree):

| Command | Exit | Result |
|---|---:|---|
| `cargo test --manifest-path conformance/Cargo.toml --locked --test s1a` | 0 | 27 passed |
| `shasum -a 256 -c stages/02_build/loop/s1a/oracle.sha256` | 0 | 9 paths OK |
| `python3.11 <scratch>/mutants.py <logdir>` (25 mutants, each run against the `s1a` target, each file restored with `git checkout -- <file>`) | 0 | 22 killed, 3 survived; see the mutant table |
| a temporary `conformance/tests/zz_review_tmp.rs` (deleted, not committed): 40 DATA_RK frames with odd `ratchet_pk` and `absorb` values, to I and to a Pending R | 0 | every one `Accepted` (halt, promotion or erasing M-06); none reached a rolled-back refusal |
| `cargo test -p cairn-core --features pairing,test-hooks --locked --test s1a_review_probes -- --include-ignored` | 101 | P1 and P2 pass; P3 fails as expected (S1A-1) |
| `cargo test -p cairn-core --features pairing,test-hooks --locked --test s1a_review_probes` | 0 | 2 passed, 1 ignored |
| `cargo clippy -p cairn-core --features pairing,test-hooks --locked --test s1a_review_probes -- -D warnings` | 0 | no warning in the probe file (only the vendored FrodoKEM crate's existing warnings) |
| `make accept-smoke` | 0 | four cells, 200 conversations each, 0 conversations with violations |
| `make conformance-done` | 0 | m1 23, m3 76, m4a 37, m4b 54, s1a 27 done tests pass |

## Task 1: every return path

`on_carrier_with_disposition` (`crates/cairn-core/src/node/carrier.rs` lines 56 to 138) and the session call under it. "Commit returned" means `commit_receipt` reached `Reached::Done` (`session/receive.rs` line 392), which happens only after `commit_and_release` returned `Ok`.

| Path | Where | Disposition | Commit returned? |
|---|---|---|---|
| Longer than own `max_frame`, a session holds the tag (K-04) | carrier.rs 57 to 65, `oversize` | Kept | not tried |
| Longer than own `max_frame`, no held tag | same | NoTag | not tried |
| Shorter than the overhead (M-01) | 68 to 69 | NoTag | not tried |
| Unknown type (M-02) | 71 to 72 | NoTag | not tried |
| CHUNK or ACK | 75 to 77 | NoTag | not tried |
| Tag bytes missing | 79 to 80 | NoTag | not reachable (length already checked) |
| No session holds the tag (M-03) | loop never runs, initial value line 89 | NoTag | not tried |
| A session ran trials, none opened (M-04), no later session accepts | 108 to 115 | Kept | not tried |
| `Ok` with a release: the receipt commit returned (`receive.rs` 313 then 350; `window.rs` 156 then 168) | 113 to 117 | Accepted | yes |
| `Ok` with a release: a reopened kept RESYNC (`window.rs` 126 to 138) | 113 to 117 | Accepted | no commit in this call (it commits nothing by §7.4 step 7's exception); see S1A-4 |
| `Err` after an erasing row committed: M-05 (`receive.rs` 245), M-06 (254, 279), K-rows (272), window drops (`window.rs` 238) | 126 to 131 | Accepted | yes |
| `Err(HaltedBy)` after the halting commit (`halt_receipt`) | 131 | Accepted | yes |
| `Err(M09)` or `Err(Store)`: the receipt commit was tried and failed, including a stopped store | 120 to 122 | NotCommitted | no |
| `Err` before any commit (rolled back by `receive_mode`): `undo_point`, `erase`, `ratchet_frame`, `advance_recv_epoch`, `apply_ratchet`, a `Plain::parse` row other than M-06, the `M03` returns inside `recv_window` | 120 to 131, `after_error(Untried)` | Kept | not tried. Not reachable on valid state as far as read and probed (decision 6); see S1A-2 |
| `Err(Halted)` | 131 | (Kept) | not reachable: `holds_tag` excludes a halted session, so it is never in `matched` |

Answers to the specific questions:

- **`Accepted` without a returned commit.** Only the reopened kept RESYNC. It commits nothing because it changes nothing; the state it reopens was committed by an earlier call. No user body is at stake. Every other `Accepted` follows `Reached::Done` or a `Some(released)` that `receive_traced` builds only after `receive_mode` returned `Ok` with `opened`, which in turn requires the commit at `receive.rs` 313 or `window.rs` 156 (the legacy `Ok` returns at `receive.rs` 256 and `window.rs` 240 are unreachable here, because `on_frame_traced` always uses `Receipt::staged`).
- **Two dispositions for one durable outcome.** Yes, by design, in one direction only: a cut at the old key slot's destruction is durable and reports `NotCommitted` (task 3). I found no case of the reverse.
- **`Reached::Done` when the store call failed.** No. `Done` is set on the line after `commit_and_release(...)?` (`receive.rs` 390 to 392). Each call of `on_frame_traced` makes a fresh `Receipt` (`session.rs` 458), so `Reached` cannot carry over from an earlier frame, an earlier session in the same node call, or an earlier call. Every caller calls `commit_receipt` at most once per frame and returns right after it, so `Done` cannot be followed by a second commit's `Tried`.
- **`on_carrier`'s outputs.** Unchanged on every path: `on_carrier` is `on_carrier_with_disposition(frame).0` (line 43); `on_frame_shared` is `on_frame_traced(...).0`; `receive_traced` is the old body; `oversize` gained only a `bool` return. The oracle's twin compares outputs, stored bytes, mutation counts, rows and diagnostics after every frame, and mutant X23 (outputs dropped unless `Accepted`) is killed by eleven units.
- **Panics (R9).** None added: no indexing, `unwrap` or arithmetic in the new code. The fuzz unit passed.
- **Freed heap.** Nothing new: `Reached` and `Disposition` are `Copy` enums with no secret, held on the stack.

## Findings

### S1A-1 Medium: a failure at the old key slot's destruction, power on, loses the message (pre-existing)

- **What.** The receipt commit is key slot, record, then destroying the old key slot (`cairn-store/src/commit.rs` line 1077, `destroy_slots`). If that destroy returns an error while the device stays powered, the commit returns `Err`. The core then rolls back RAM, releases nothing and shows StoreError, and the disposition is `NotCommitted`. But the new generation is already complete on the medium. At the next boot it loads, the entry is consumed, and the frame finds no tag. The body is never delivered.
- **Evidence.** Probe P3 (`#[ignore]`d) fails with `left: 0, right: 1`: no delivery across the reboot. Probe P2 passes and shows what happens: `NotCommitted`, StoreError shown, nothing delivered; after the reboot `NoTag`. In P1, 64 of 194 power cuts (every frame, plain and torn at the destroy step) end with the body never delivered. Under true power loss that is the same at-most-once loss as a cut just after the call returned, so it is not new. The powered case is different.
- **Not caused by S1-U1a.** The disposition is the safe value here: the cell is kept. Deleting it would lose nothing more, because the relay's copy can no longer be opened. The oracle's sweeps assert "delivered at most once" and never "at least once", so this case is invisible in them.
- **What to do.** Controller and owner decision, outside S1-U1a. Options: the store reports "committed, cleanup failed" separately from a failed commit, so the core can release; or the risk is accepted and written down beside decision 2. Forward secrecy may be why the destroy is part of the commit, so this needs a ruling, not a quick fix.

### S1A-2 Medium: the error-before-commit mapping is not pinned, and its dangerous mutants survive

- **What.** `after_error(Reached::Untried)` (carrier.rs line 149) is reached only by an error before any commit. Decision 6 records that path as unreachable on valid state, and no unit reaches it. So three mutants survive: X02 (`Untried` gives `Accepted`), X19 (`Receipt::staged` starts at `Done`, the "stale Done" case) and X05 (`Untried` gives `NotCommitted`). X02 and X19 are the most dangerous wrong values there are: they would make the mailbox client delete a cell whose frame was rolled back.
- **Evidence.** Mutant table below. I could not reach the path: 40 DATA_RK frames with low-order or out-of-range `ratchet_pk` and every `absorb` class all halted, promoted or were erased as M-06, and the fuzz unit never reports it. So X02, X05 and X19 behave the same as the build on every state I could build, but nothing proves that, and nothing will catch it if a later row makes the path reachable. S1-U2 adds rows (K-10, K-11, type 0x02) between AEAD-Open and the receipt commit.
- **What to do.** Test-only. Add a crate-internal unit test of `after_error` for all three values, and a test hook that forces one rolled-back refusal after AEAD-Open (for example an `erase` that fails), asserted `Kept` with nothing written. Alternatively, require S1-U2's oracle to pin the disposition of every new pre-commit refusal.

### S1A-3 Low: the sweeps do not pin `Accepted` for cuts after the receipt commit returned

- **What.** In `sweep` (`conformance/tests/s1a/units.rs` lines 518 to 588), a cut at mutation `0 < n < total` may report `NotCommitted` without failing. For the promotion, DATA_RK and halting sweeps, cuts 3 to 5 come after the receipt commit, in the table commit or mirror. The build reports `Accepted` there, but a build that reported `NotCommitted` would pass. That is the safe direction (kept, then `NoTag`), and the check (a) units pin `Accepted` for the same commits refused with power on.
- **What to do.** At a later re-freeze, assert `Accepted` for every cut after the receipt commit's last mutation. Optional.

### S1A-4 Low: a reopened kept RESYNC is `Accepted` with no commit in the call

- **What.** `window.rs` lines 126 to 138 return `Ok` with `opened`, so the node reports `Accepted`. That is right by the draft, and no body is at stake. Two notes. First, it is reported even at a stopped store, and even after a destroy-step failure has left RAM older than flash. The frame is a RESYNC, so deleting its cell can cost at most a rule (f) reply, which the peer's next RESYNC asks for again. Second, the draft's "Delete" column says a copy "finds no tag for ever". For a reopened RESYNC the copy reopens again and is `Accepted` again. The unit `s1a-accepted-resync-and-reopen` asserts exactly that.
- **What to do.** Reword the draft's §1.3 `Accepted` row for the reopen case at the next draft revision. No code change.

## Task 2: the oracle

All 27 units assert what their names say. Each compares outputs and stored state against `on_carrier` on a twin, and each non-`Accepted` frame must leave every stored byte as it was.

| Unit | Verdict |
|---|---|
| s1a-four-dispositions | Good. Exhaustive `match` in `api.rs` also stops a fifth variant |
| s1a-accepted-data | Good. Kills "NotCommitted for every not-delivered frame" (a statement delivers nothing) |
| s1a-accepted-data-rk | Good |
| s1a-accepted-resync-and-reopen | Good. Pins `Accepted` with no write for the reopen |
| s1a-pending-promoted | Good |
| s1a-no-tag-rows | Good. Kills `Kept` for M-01, M-02, M-03 and the oversize-unheld case (X10, X11, X12, X14) |
| s1a-m04-kept | Good. Kills `Accepted` for M-04 (X08) and `NoTag` for M-04 (X07) |
| s1a-k04-kept | Good (X09) |
| s1a-chunk-and-ack | Good (X13) |
| s1a-erasing-m-rows-accepted | Good. Kills `NoTag` for M-06 (X22) and "Accepted when outputs are non-empty" in its pure form, since M-05 to M-07 are silent |
| s1a-k-rows-on-receive | Good (X21) |
| s1a-halting-frame-accepted | Good |
| s1a-emission-failure-is-accepted | Good. The premise check (`refused > 0`) proves the refusal hit |
| s1a-promotion-commit-failure-is-accepted | Good |
| s1a-halt-mirror-failure-is-accepted | Good |
| s1a-refused-receipt-commit | Good. Kills `Accepted` before the commit (X15, X18) |
| s1a-failed-receipt-commit | Good |
| s1a-stopped-store | Good. Pins decision 5 |
| s1a-power-loss-data | Good, but asserts only "at most once" (S1A-1) |
| s1a-power-loss-promotion | Good; S1A-3 |
| s1a-power-loss-data-rk | Good; S1A-3 |
| s1a-power-loss-resync | Good |
| s1a-power-loss-halt | Good; S1A-3 |
| s1a-power-loss-erasing | Good |
| s1a-no-tag-and-kept-change-nothing | Good |
| s1a-one-disposition-per-frame | Good. "One per frame" is guaranteed by the return type; the unit's value is the script |
| s1a-fuzz-no-panic | Good for R9. Cannot reach the rolled-back path (S1A-2) |

The four wrong implementations named in the brief:

- `Accepted` whenever outputs are non-empty: killed (X24, nine units).
- `Accepted` before the commit: killed (X15, X18, nine units each).
- `NotCommitted` for everything not delivered: killed (X25, 26 units).
- `Kept` for M-03: killed (X14, six units).

**The sweeps.** They are exhaustive over mutations: every `n` from 0 to `total`, plain and torn, except a torn cut at `total`, which is no mutation. The count is asserted (`cases == 2 * total + 1`). Each case uses a fresh twin and reboots. "At most once delivered" is checked across the reboot (`first.delivered + again.delivered <= 1`). "At least once" is not checked (S1A-1).

**The seven decisions for the controller.**

1. CHUNK and ACK are `NoTag`: fail-closed (kept). They take up relay quota until M5, but none is lost.
2. "Consumed exactly when `Accepted`" only for a call that returned: fail-closed for deletion. It hides S1A-1.
3. The slice draft is read but not hashed: fail-closed for the tests (a rename fails the unit).
4. Oversize with no held tag is `NoTag`: fail-closed (kept).
5. At a stopped store, M-03 stays `NoTag` and M-04 stays `Kept`: fail-closed. All three keep the cell. The client then goes on with its cycle instead of stopping, and the next acceptable frame stops it with `NotCommitted`. Harmless.
6. The rolled-back refusal is unreachable: not a fail-closed choice but a test gap (S1A-2). The build's value there (`Kept`) is the fail-closed one.
7. The emission-failure unit sends first, to get a fresh reply: a correct test design, neutral.

## Task 3: the accepted asymmetry

Following the cell under S1-U1's delete rule (plan, "Delete and pass rule"):

1. The core reports `NotCommitted` (and StoreError) for the frame whose commit failed at the destroy step.
2. The client sends DELETE only for cells already `Accepted` or E-refused, ends the cycle, and keeps this cell.
3. At the next poll, after the reboot that the stopped store needs, the frame finds no tag (`NoTag`), so the cell stays kept, offered at every fetch, until retention (or `quota_cells` in S1-U1, which has no retention) removes it.

Nothing is delivered twice: the entry is consumed, so no later offer opens it. But the message is lost to the user. It was never delivered: nothing is released after a failed commit, and the relay's copy can no longer be opened. That loss is not caused by the disposition or the delete rule; it comes from the store reporting failure after its commit point (S1A-1). What the user sees: StoreError at the time if the device stayed up, then nothing for that message after the reboot. Under true power loss, nothing at all.

The dangerous direction (durably not committed but `Accepted`) is excluded. The oracle's sweeps assert "Accepted implies consumed after the reboot" at every cut of nine frame kinds. My own probe P1 adds a whole 32-send conversation, including the ratchet proposal at the 33rd frame of the epoch: 194 cuts, plain and torn. It asserts that no cut returns `Accepted` without consumption. It also asserts that the next frame offered to the stopped store before the reboot is never `Accepted` and delivers nothing, and is still taken and delivered once after the reboot. No case failed. Probe P2 covers a non-power medium error at the destroy step: `NotCommitted`, never `Accepted`.

## Mutant table

Each mutant was applied alone, run against `cargo test --manifest-path conformance/Cargo.toml --locked --test s1a`, and the file was restored with `git checkout -- <file>`. Files: carrier.rs is `crates/cairn-core/src/node/carrier.rs`; receive.rs is `crates/cairn-core/src/session/receive.rs`.

| Id | Where | Mutation | Result | Killed by (count) |
|---|---|---|---|---|
| X01 | carrier.rs 148 | `Tried` gives `Accepted` | killed | 9 |
| X02 | carrier.rs 149 | `Untried` gives `Accepted` | **survived** (S1A-2) | 0 |
| X03 | carrier.rs 147 | `Done` gives `NotCommitted` | killed | 7 |
| X04 | carrier.rs 148 | `Tried` gives `Kept` | killed | 9 |
| X05 | carrier.rs 149 | `Untried` gives `NotCommitted` | survived (safe direction; S1A-2) | 0 |
| X06 | carrier.rs 116 | `Accepted` never set on release | killed | 22 |
| X07 | carrier.rs 111 | M-04 gives `NoTag` | killed | 4 |
| X08 | carrier.rs 111 | M-04 gives `Accepted` (plan mutant) | killed | 5 |
| X09 | carrier.rs 61 | oversize held gives `NoTag` | killed | 2 |
| X10 | carrier.rs 60 | oversize: tag-held check dropped | killed | 1 |
| X11 | carrier.rs 69 | M-01 gives `Kept` | killed | 3 |
| X12 | carrier.rs 72 | M-02 gives `Kept` | killed | 2 |
| X13 | carrier.rs 77 | CHUNK and ACK give `Kept` | killed | 2 |
| X14 | carrier.rs 89 | initial value `Kept` (M-03) | killed | 6 |
| X15 | receive.rs 383 | `Done` set at the commit's start (plan mutant: `Accepted` before the commit) | killed | 9 |
| X16 | receive.rs 392 | `Done` never set | killed | 7 |
| X17 | receive.rs 383 | `Tried` never set | killed | 9 |
| X18 | receive.rs 389 | `Done` set before `commit_and_release` | killed | 9 |
| X19 | receive.rs 96 | `Receipt::staged` starts at `Done` | **survived** (S1A-2) | 0 |
| X20 | carrier.rs 121 | M-09 and Store arm give `Accepted` | killed | 9 |
| X21 | carrier.rs 127 | Capability arm gives `NotCommitted` | killed | 2 |
| X22 | carrier.rs 131 | erasing and halt arm give `NoTag` (plan mutant: `NoTag` for M-06) | killed | 6 |
| X23 | carrier.rs 43 | `on_carrier` drops outputs unless `Accepted` | killed | 11 |
| X24 | carrier.rs 137 | `Accepted` whenever outputs are non-empty | killed | 9 |
| X25 | carrier.rs 137 | `NotCommitted` for every `Accepted` that delivered nothing | killed | 26 |

22 killed, 3 survived, 0 shown equivalent. The three survivors behave the same as the build on every state I could build (S1A-2), but that is not proof. The plan's three required mutants (X08, X15, X22) are all killed.

## Probes committed

`crates/cairn-core/tests/s1a_review_probes.rs`:

- `p1_accepted_is_durable_at_every_cut_of_a_conversation`: passes; regression test.
- `p2_destroy_failure_is_not_accepted`: passes; regression test.
- `p3_destroy_failure_delivers_once_across_reboot`: `#[ignore]`d, shows S1A-1.

## What this review did not cover

- Two or more sessions holding the same tag. The node loop's handling (an M-04 in one session, then another session accepts or fails) was traced by reading only. No unit or probe has two sessions.
- A rolled-back refusal after AEAD-Open. It could not be reached (S1A-2).
- The legacy receipt path (`Receipt::legacy`, test-hooks only). The node never uses it.
- `make verify`, as instructed (the build session and CI ran it).
- Cryptographic soundness, the store's commit design and forward-secrecy reasons for the destroy order. Not reviewed beyond S1A-1.
- A real device or radio. Everything ran on the in-memory medium.

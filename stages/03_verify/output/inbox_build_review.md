# Slice review: R7-C11 inbox build (I-U1), branch `pqp/inbox-build` at `bb14936`

Reviewer: deep-tier slice review, read-only, did not write the code. Nothing was compiled or run (the gate was running in the checkout), so every statement is from reading the code at the tip. This is not a security claim.

Diff read: `git diff origin/P=QP...pqp/inbox-build -- crates/` (688 lines added, 4 removed). I read whole files where context mattered: `session/commit.rs`, `session/receive.rs`, `session/load.rs`, `session/inbox.rs`, `node/carrier.rs`, `node/rows.rs`, `node/inbox.rs`, `node.rs` (boot, Output), the store's `commit_session` and boot commit (`cairn-store/src/commit.rs:310-439`, `boot.rs:575-700`), and the oracle's `inb/api.rs` and `inb/config.rs` fuzz unit.

## Verdict

**PASS WITH FINDINGS.** 0 blocker, 1 major, 2 minor, 3 nit.

I found no violation of the CLAUDE.md safety assertions:
- R9 holds: no parse can panic.
- Commit before release holds.
- A refused receipt delivers nothing.
- No reuse, and nothing is delivered twice outside the designed same-id re-release.

The major finding is B2: secret hygiene in memory, made worse on every node, the default inbox-off configuration included.

---

## Findings

### INB-R-1 (major): B2 is real. The larger `Output` widens the HSR-1 stale-stack window at every push that is not scrubbed, on every node, inbox on or off

- **Where.** `crates/cairn-core/src/node.rs:186-190` adds `Received { peer: Fingerprint, id: InboxId, body: Vec<u8> }`.
- **Size.** The payload is 32 + 41 + 24 = 97 bytes on a 64-bit host, so `size_of::<Output>()` goes from 64 (measured in HSR-1, `stages/03_verify/output/heap_scan_rows_finding.md` §3) to about 104. On riscv32 (4-byte pointers) it goes from about 48 to 88. Both figures are read from the types, not measured.
- **Unused tail per variant.** Safe code writes only the variant's own bytes, and moving the value into the vector copies all of them:
  - `Carrier` and `Deliver` use 56 bytes (64-bit). Their unused tail grows from about 7 bytes to about 47. A whole 32-byte key copy now fits in it; before, it could not.
  - `Status` uses about 36 bytes. Its unused tail grows from 28 bytes to about 68.
- **Why it applies to every node.** The change does not depend on `NodeConfig::inbox`. The README claim (`crates/cairn-core/README.md`, new section) that with the inbox off "every output and every stored byte is as before" holds for values, not for what reaches the heap.
- **Push sites that are not scrubbed:**
  - **Receive path, same frame as the AEAD-Open and the ratchet step** (`on_frame_traced` is generic and same-crate, so it may be inlined):
    - `node/carrier.rs:143` and `:149` (`StoreError` and `Capability` after `on_frame_traced`)
    - `:209` (`show_caps`)
    - `:228` (`Output::Deliver` in `accepted`)
    - `:243` and `:284` (promotion statuses)
    - `:313` and `:320` (`Carrier` frames in `release`)
    - `:512` and `:514` (`report_halt`)
    - `:196` (K-04)
  - **Send path:** `node/carrier.rs:313` and `:320`, through `release`, after `send_message` sealed with the message key.
  - **Tick path:**
    - `node/carrier.rs:341` (`release_next_held`)
    - `node/carrier.rs:490` and `:497` (`polled`)
  - **Rows:** `node/rows.rs:273`.
  - **Wiring:** `node/wiring.rs:418`, `:665`, `:668`, `:684`, `:700`, `:702`, `:706`, `:764`, `:777`.
  - The inbox's own outputs are correctly built over wiped stack: `push_status` goes through `rows::push_shown`, and `push_held` goes through `insert_built` (`node/inbox.rs:19-39`).
- **Input or state that breaks it.** Any `on_carrier` that accepts a frame and outputs `Deliver` or `Carrier`, or any `send` or `tick` that outputs `Carrier`. Whatever an earlier frame or call left in the slot the temporary is built in (HSR-1 showed real `x_0` bytes there at boot) is copied into the outputs buffer, which the platform frees without wiping it.
- **Coverage today.** The default-build heap scan passes, but HSR-1 §6 shows such passes depend on layout. The planted-stack unit covers boot statuses only.
- **Fix.** Either:
  - (a) Build every `Output` the node pushes on the carrier, send, tick and wiring paths through the HSR-1 pattern: `scrub_stack()`, then an `#[inline(never)]` builder that constructs the value from its parts inside its own frame, one per variant, generalising `push_built`. Or:
  - (b) Get the owner and the oracle's writer to amend the API target so that `Received`'s fixed part is boxed, and pin `const _: () = assert!(size_of::<Output>() <= 64);`. This keeps the old window but does not close the open HSR-1 class (HSR-1 §9).

  (a) is the one that closes it.
- **Test that would prove it.** `on_carrier_outputs_keep_no_stale_stack_at_any_offset`, plus one for `send` and one for `tick`, in `conformance/tests/m2_heap_scan.rs`, built like `boot_status_outputs_keep_no_stale_stack_at_any_offset`:
  - Plant a 32-byte secret in dead stack at each of the 32 offsets.
  - Then run an accepted `on_carrier` that outputs `Deliver` and `Carrier`, a `send`, and a `tick` releasing a held boot RESYNC.
  - Scan the freed outputs buffers.
  - Run it in the default, `CARGO_INCREMENTAL=0` and `--release` builds. Also run it once with the inbox on, so the `Received` and `Unkept` paths are covered.

### INB-R-2 (minor): Decision 11 cites a "controller's ruling on F1" that is not recorded anywhere, and the build drops a "shown" the draft requires

- **Where:**
  - `stages/02_build/loop/inb/progress.md:212` (decision 11)
  - `crates/cairn-core/src/node.rs:255` (`Status::InboxDiscarded`, never output)
  - `crates/cairn-core/src/node/rows.rs:297` (`delete_session`, no outputs)
  - `crates/cairn-core/src/node/wiring.rs:750-755` (`CreateAs::Replacing`, the replacing pairing)
- **Text against code.** Draft §8.6.6 (`docs/spec-drafts/v0.4/inbox.md:115`) says: "Session deleted or replaced | its held body, marked or not; an unmarked body is shown before the deletion's commit". The ruling text in `revision7_rulings.md` (R7-C11) does not override it, and its owner item O-6 ("what deleting a session with an unsignalled body does") is listed as the owner's. Searching `decisions.md`, `revision7_rulings.md` and the session logs, I found no recorded ruling on F1.
- **Input that shows it.** Hold an unmarked body X, then `delete_session(peer)` or a replacing pairing. X is discarded (the safe direction), and nothing is shown.
- **Fix.** Record the ruling, or the owner's O-6 answer, in `stages/00_design/output/decisions.md`. The ruling either drops "shown" for this build, or gives `delete_session` and the replacement an output channel. Until then, mark `Status::InboxDiscarded` in its doc as reserved and unpinned.
- **Test.** `inb_session_deleted` already pins the effects. Once ruled, a unit pins `InboxDiscarded` (or its absence) for both the deletion and the replacement.

### INB-R-3 (minor): H-05 is enforced only by the node. The session layer would replace an unmarked body without its mark.

- **Where.** `crates/cairn-core/src/session/inbox.rs:192-202` (`hot_with_body`). `(Some(incoming), _) => incoming` takes precedence over an unmarked `held`. In `crates/cairn-core/src/session/receive.rs:333-341`, `receive_inner` stages a new body without checking `holds_unmarked()`. The only guard is `node/carrier.rs:102-112`.
- **State that breaks it.** Today none: only the node sets the budget (`set_inbox_budget` is `pub(crate)`, called at `rows.rs:102` and `:242`), and every frame path routes through `on_carrier_with_disposition` (the wiring's fast-link records too, `wiring.rs:453`). A future entry point that calls `on_frame_traced` or `on_frame_shared` directly, for example a mailbox fetch path, would break it like this:
  1. A session with budget set holds an unmarked body X.
  2. An authentic user frame Y arrives through that path.
  3. The receipt commit writes Y without the wrapper for X.
  4. `body_committed` replaces X.
  5. X is lost if the platform has not stored it.

  This violates IB7 and IB8, and is the checker's `RemovedBeforeKept`. It would fail open and without a sound.
- **Fix (fail closed).** Either:
  - In `receive_inner`, before any AEAD trial, return `Ok(Received::default())` (or a `Kept`-type result) when `self.holds_unmarked()`. Or:
  - Make `hot_with_body` return `Err` when `incoming.is_some()` and `held` is unmarked, so the receipt rolls back.
- **Test.** A crate-internal unit: a session with budget and an unmarked X calls `on_frame_shared` directly with an authentic user frame. Expected: refused with no AEAD trial, X still on the medium under its id, and the entry still held.

### INB-R-4 (nit): `legacy_commit` leaves a staged body behind on failure

- **Where.** `crates/cairn-core/src/session/commit.rs:344-354` (`test-hooks` only). When `commit_session` fails, the `?` at `:352` returns without `drop_incoming()`. It is the only commit path that does not drop it. The legacy receipt has no undo (`receive.rs`, the `Receipt::legacy()` path), so `roll_back` does not run either. The next successful commit of any kind would write and hold that body.
- **Reachability.** None: legacy sessions never get a budget.
- **Fix.** Call `self.drop_incoming()` on the error path, for symmetry with `commit_and_release:172`, `:181` and `:201`.
- **Test.** Not needed beyond a `test-hooks` unit if wanted.

### INB-R-5 (nit): The H-01 count is not observable

- **Where.** `crates/cairn-core/src/session/inbox.rs:233-242` (`note_not_held`, `pub fn inbox_not_held`).
- **Problem.** No `Node` accessor exposes it: rows are `pub(super)`, and decision 5 keeps it out of `Diagnostics`. Draft §8.6.4 and H-01 say "count", so the count exists but no platform can read it.
- **Fix.** Expose it through a `Node` accessor, or record in decision 5 that the count is internal only.
- **Test.** An `inb` extra once exposed.

### INB-R-6 (nit, oracle): `inb_fuzz_no_panic` mostly exercises truncation

- **Where.** `conformance/tests/inb/config.rs:347-370`.
- **First half.** It writes 0 to 39 random bytes after 0x83, so the 2-byte `len` is random. Almost every round is a truncated wrapper. A valid wrapper with corrupt inner bytes is reached rarely, if ever.
- **Second half.** It sends random frames to a node holding a body. They almost never carry a held tag, so they stop at `NoTag` before H-05 or any session code runs.
- **Why it is only a nit.** R9 for `split` is still covered by its inline unit (`session/inbox.rs:304-328`) and by `inb_wrapper_strict`, and the code is simple. Neither half gives evidence beyond those.
- **For a later oracle round.** Set `len` so the content fits, then fuzz the inner bytes. Use the held tag for frames.

---

## The 12 build decisions

| # | Within the design and fail-closed? | Note |
|---|---|---|
| 1 | Yes | `incoming` is written only by the receipt and dropped on every Err path (`commit.rs:127`, `:172`, `:181`, `:201`). This meets draft §8.6.3 item 1 and IB9 without a second plaintext copy. |
| 2 | Yes | Every core session commit goes through `commit_and_release`: receipts, emission, halt, removal, `push_queued_key`, boot RESYNC. Session creation has no body. The store's per-session boot commit re-seals the opened envelope plaintext (`cairn-store/src/boot.rs` `load_session_record` → `boot_commit(&mut plaintext)`), so it carries the wrapper. |
| 3 | Yes | Releases are inserted at each row's first output position after every load commit; `release_next_held` commits nothing. Table order is used for "session order". Halted and Pending rows release; rows that fail to load release nothing. |
| 4 | Yes | |
| 5 | Yes | See INB-R-5. |
| 6 | Yes | |
| 7 | Yes | `stage_hot` is pure (`session.rs:367-386`), so a failed removal changes nothing. No audit event; the I-U3 checker will need commit visibility another way. |
| 8 | Within draft item 4 | `Marked` on a session halted in RAM; the platform dedupes on reboot. |
| 9 | Yes | `node.rs:340-343`. |
| 10 | Yes | `MAX_CONTENT` agrees with the receiver's K-05 bound (`statement.rs:177`), so no accepted content exceeds it. The draft hash in the module comment matches the file (`a3b998b8…`). |
| 11 | **Needs a recorded ruling** | INB-R-2. |
| 12 | Partly | The `Zeroizing` exact-capacity claims hold (see below). The "every new status over wiped stack" claim holds for the inbox's outputs, but not for the outputs whose window B2 widens (INB-R-1). |

## Point 6: the `cairn-accept` arm and the store's boot commit

- **The driver arm.** The arm at `crates/cairn-accept/src/driver.rs:516-520` pushes `Event::MailboxFailed`, which the checker turns into `Violation::MailboxFailed` (`checker.rs:373`). An unexpected `Received` therefore fails the run, which is the right fail-closed placeholder until I-U3. The harness uses `NodeConfig::new` (inbox off).
- **The store's boot commit.** It carries the wrapper. The store re-seals the decrypted hot envelope byte for byte before the core sees it, and the core splits the wrapper only afterwards (`session/load.rs:71-75`).

## Point 7: inline `#[cfg(test)]` modules

- **Edits to existing modules: none.** `node/carrier.rs:519` and `session/receive.rs:533` are untouched by the diff.
- **New module: one.** `session/inbox.rs:292-328` holds `figures_match_the_draft` and `a_wrapper_round_trips_and_strictness_holds`.

---

## Checked and fine

- **R9, the wrapper split** (`session/inbox.rs:105-130`):
  - `checked_add`, `get(..)`, and `try_into` only on slices of exact width.
  - `len` is checked for 0 and for values above 65,480 before the content is taken.
  - No `unwrap`, `expect` or direct indexing.
  - Inner bytes go to the unchanged strict codec, so a nested 0x83 is refused as an unknown version.
  - Every error is `Reject(S02)`, which `rows.rs:136-138` maps to `SessionLost` with the records kept.
- **R9, the wrapper encoding** (`:134-147`): `u16::try_from` is mapped to an error, the size uses `saturating_add`, and the buffer has exact capacity.
- **R9, the id** (`:259-271`): fixed arrays, and `split_at_mut` bounds that are constants within 41.
- **R9, the budget and placement:**
  - `InboxConfig::budget` (`node.rs:107-115`) uses `try_from` and `checked_sub`.
  - `insert_built`'s position is clamped with `at.min(len)`.
  - `user_content` uses `get(APP_TYPE_LEN..)`.
- **Commit before release, in the call:**
  - `Received` is pushed only in the `Ok(shared)` arm (`carrier.rs:120-133`).
  - `receive_traced` returns `Ok` with `held` only after `commit_receipt` returned `Ok` (`receive.rs:342` to `:372`).
  - Nothing after the receipt commit returns `Err`.
  - A later emission failure does not withdraw the release, as draft item 2 says.
- **Commit before release, at boot:** releases are inserted after all of `load_rows`' commits (`rows.rs:145-150`). After that, `boot_with_audit` only releases held frames.
- **A refused or failed receipt:**
  - `held` and its mark are never touched on a failure.
  - `body_committed` runs only after `commit_session` returned `Ok` (`commit.rs:193`).
  - `roll_back` drops the staged body, and a refused commit (store not stopped) leaves the entry acceptable.
- **Nothing delivered twice, no reuse:**
  - The id is `th || dir || epoch || counter`, taken by `position_of` before `erase` (`receive.rs:313`, `:336-337`), so it is unique per consumed entry.
  - A body is removed (`body_committed`, marked branch) only after the `Ok` of the commit that wrote the record without it.
  - After that, `held` is `None`, so no release in RAM can follow.
  - The mark is in RAM only, so every boot commit carries the body.
  - H-05 makes a second body impossible while the first is unmarked.
  - A marked X followed by Y's receipt replaces X in one commit; if that commit fails, X stays marked and the tick removes it.
- **The tick's removal** (`node/inbox.rs:55-81`):
  - Runs first in `tick`.
  - Skips sessions halted in RAM.
  - H-02: shown once, own flag, retried at every tick.
  - H-03: shown once, after which the store is stopped and later ticks show nothing.
- **H-05 placement** (`carrier.rs:102-112`):
  - After K-04 (`oversize`, `:57-64`) and the tag lookup, before `session.tick` and any AEAD trial.
  - Other sessions holding the tag are still tried.
  - The disposition is `Kept` unless another session accepts.
  - Shown once until a mark (the mark clears the flag at `session/inbox.rs:287`).
- **Secret hygiene, the inbox's own copies:**
  - Copies with exact capacity: `HeldBody::new` (`Zeroizing`), `wrap` (`Zeroizing`), and the `Received` body (a plain `Vec`, the platform's copy).
  - Copies that are wiped: the codec bytes `hot` passed into `hot_with_body` are dropped as a `Zeroizing` buffer.
  - `Plain` wipes its body on drop (`frame.rs:199-211`), so the early return for a held body (`receive.rs:372`) leaves no plaintext.
  - The store's envelope is built with exact capacity (`cairn-store/src/record.rs:302`).
  - No `Vec` holding plaintext grows.
- **Legacy and inbox-off behaviour:**
  - Legacy sessions are never held (`App::Legacy`).
  - With the inbox off, a held record is still released and H-05 still applies (D-13), because `holds_unmarked` does not depend on the budget.
- **Recorded hashes:**
  - `shasum -a 256 -c stages/02_build/loop/inb/oracle.sha256` is clean at the tip.
  - The F0 re-hash of `error.rs` is recorded in `f0/progress.md`.
  - No file under `docs/spec/` or `tests/vectors/` is in the diff.

## Not checked

- `make verify`, every `cargo` command, and a measured `size_of::<Output>()` (none could be run here).
- The riscv32 layout.
- The product adapters' handling of `Received` (`cairn-wallet-link`, `cairn-delivery`; oracle finding F6, outside I-U1).
- Store internals beyond `commit_session` and the per-session boot commit.
- The boot release order across several sessions, a body under an epoch above 0, and the replacing pairing. The oracle pins none of these, and I checked them by reading only.

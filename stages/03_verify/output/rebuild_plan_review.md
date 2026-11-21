# Review of the Phase 1 rebuild plan (M3, M4, M5 and the foundation F0)

**Plan reviewed:** `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1,324 lines, commit b6a87a6 on `work/phase1-rebuild`).
**Reviewer:** an independent deep-tier session that did not write the plan. Date 2026-11-21.
**Authorities read directly:** `docs/spec/cairn-wire-v0.3.md` §2, §3, §7 to §13; `stages/00_design/output/revision7_rulings.md` (all parts); `stages/00_design/output/decisions.md` (to R7-38, R7-39 at 594a0cb); `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (Global Constraints, Review Focus, milestone procedure, Tasks 11 to 17); `stages/03_verify/output/{m2_fix_review,m3_resync_review,m4_ratchet_review,m5_braid_review}.md`; `model/README.md`; `crates/cairn-core/src/**`; `crates/cairn-core/tests/*.rs`; `crates/cairn-store/src/commit.rs` at `fix/m1-store` (855a2e9) and `fix/m1-store-rulings` (1babaad); `scripts/gen_checklist.py`, `scripts/conformance_done.py`, `scripts/check_entropy_sites.py`; `conformance/Cargo.toml`, `conformance/README.md`, `conformance/tests/*.rs`; `Makefile`; `stages/02_build/loop/protected_paths.txt`; `.gitignore`.
**Method:** reading and arithmetic only. Nothing was built, run, committed or pushed; this file is the only file written.

## Overall verdict: APPROVE WITH CHANGES

The architecture is right and should be kept: pure machines, one commit-then-release function, every persisted field of all three milestones in one version-2 record from the start, an oracle per milestone, and a foundation (F0) before M3. The size arithmetic holds, the unit lists cover every ruling unit, and the order of composition follows G13, R7-07, R7-16 and R7-35.

Nine findings must be fixed **before F0 Stage A** (B1 to B9 below). Each is a contradiction between the plan and the specification, a ruling, the store, or a verified test, and each would reach an F0 unit, the F0 skeleton (which is frozen at F0 Stage C) or task C0. None needs a redesign: each has exact replacement text below. Twenty-eight non-blocking findings follow (N1 to N28), each with the stage it must be fixed by.

## Verdict per section

| Section | Verdict | Findings |
|---|---|---|
| 1.1 Stored state | APPROVE WITH CHANGES | N1 |
| 1.2 Size check | APPROVE (arithmetic checked below) | N1 (Q-8 text only) |
| 1.3 Codec version 2 | APPROVE WITH CHANGES | N2, N3 |
| 1.4 Where the store is touched, D-1 | APPROVE WITH CHANGES | B7 |
| 1.5 Commit then release | APPROVE WITH CHANGES (blocking) | B1, B2, B6, N5 |
| 1.6 Modules and signatures | APPROVE WITH CHANGES (blocking) | B9, N4, N5 |
| 1.7 Composition | APPROVE WITH CHANGES | N7, N8, N9, N10, N11 |
| 1.8 Kept code | APPROVE WITH CHANGES (blocking) | B9 |
| 1.9 Legacy adapters and retirements | APPROVE WITH CHANGES (blocking) | B4, B8 |
| 1.10 Deviations | APPROVE WITH CHANGES | B2 (adds D-15), B8 (adds D-16) |
| 2 Procedure, Stages A to F | APPROVE WITH CHANGES | N14, N15, N16, N17, N18 |
| 3 F0 | APPROVE WITH CHANGES (blocking) | B4, N18 |
| 4.0 P0, C0, M5-PIN | APPROVE WITH CHANGES (blocking) | B3, B8 |
| 4.1 F0 units | APPROVE WITH CHANGES (blocking) | B1, B5, B6, B7, N6, N12, N22 |
| 4.2 M3 units | APPROVE WITH CHANGES | B9, N19, N21 |
| 4.3 M4 units | APPROVE WITH CHANGES | N20 |
| 4.4 M5 units | APPROVE WITH CHANGES | N8, N9, N28 |
| 5.1 Order, 5.2 Ownership | APPROVE WITH CHANGES | N16, N17, N18 |
| 6 Q-1 to Q-17, risks | positions below; Q-13 changed (B3), Q-1 timing changed (N26) | |
| 7 Not in this rebuild | APPROVE WITH CHANGES | N6, N22, N24 |

## What was checked and holds

**Sizes (1.2), recomputed from the 1.1 field rows.** Sending chain 47 + 32 × 48 + 89 = 1,672, where the resync part is 32 + 4 + 1 + 38 + 4 + 4 + 1 + 1 + 4 = 89 (F is 38 bytes, `frame_total` of RESYNC in §7.1). Proposed chain 1 + 4 + 32 + 32 = 69. Current receive chain 41 + 32 × 49 + 40 = 1,649. Two other chains 1 + 2 × (1 + 41 + 1,568 + 40) = 3,301. Counters 1 + 2 + 2 + 2 + 2 + 2 + 1 = 12. Skipped 1 + 64 × 56 = 3,585. Total 1 + 1,672 + 69 + 1,649 + 3,301 + 12 + 3,585 = 10,289, which is at most 11,932 (§8 line 687). Three receive chains (current plus two others) are reachable: R accepts I's proposal c+1 and, on its own turn, proposes c+2 before it hears c+1, so 3 × 32 stored rows is a real worst case, not padding. Cold: 98 + 137 + 83 + 80 + 4,512 = 4,910, below "about 7.3 KB"; the ek sender's slot set in Ct1Received (dk 2,400 + EK 1,152 + CT1 960) is the largest, and the ek receiver's EkReceivedCt1Sampled set is 64 + 2,080 + 960 + 1,152 = 4,256.

**Unit counts.** M3 1 + 12 + 8 + 5 + 33 + 7 = 66; M4 25 + 8 + 15 + 19 + 13 + 4 = 84 (25 = the 21 rows of the §9.2 table at lines 735 to 755 plus R-01 to R-04, which is what `scripts/gen_checklist.py m4` emits); M5a 45 + 34 = 79, where 45 = 20 sender rows (lines 843 to 862) plus 25 receiver rows (lines 868 to 892); M5b 13 + 17 = 30. Every unit named in rulings Part 3 (lines 585 to 638), Part 4 (728 to 754) and Part 5 (850 to 864), and every unit of Phase 1 plan Tasks 11, 12 and 13, appears under some id, or is named as left to Task 15 (Q-14), with three exceptions: N19, N20 and the retirement gaps of B8.

**Composition order (1.7).** The receive order (ratchet at step 5, receive chains at 6, resync receiver at 7, resync sender at 8 with the A test after the switch, Braid at 9) is the order of G13 ("the §9.2 effect ... which may replace the sending chain; ... the A test ... against the sending epoch as it now is"). Because the ratchet pops the absorb queue before the Braid pushes or confirms, a key absorbed and confirmed by one frame behaves as R7-16 requires, and the guards read the length after the pop. R7-35's order (B-05 before R-05 before the row guard) is stated for step 9. An epoch reaches resync state only through `Stepped` and `Switched` (R7-05, R7-06, G14).

**Two commits on receive (Q-16).** G13 says "in one commit, before any reply is sealed", and line 579 delivers the body after the receipt commit, so the receipt commit cannot also seal the reply. Each lost obligation is recovered on air: a lost ACK through the Late re-ACK rows (lines 855, 871, 875); in EkSentCt1Received there is no Late(CT1) row, but there the peer already holds the ACK. A lost rule (f) reply is recovered by the peer's next flagged RESYNC, which reopens the kept entry, and the limiter restarts at boot. A lost rule (c) RESYNC is recovered at the next block start. R5 is not at risk, because no entry is sealed twice: the emission commit seals new entries only. This holds once B1 is fixed.

**Feature isolation (Q-7).** `conformance/Cargo.toml` declares its own `[workspace]`, so enabling `test-hooks` there does not reach `cargo test --workspace` or the `riscv32imac-unknown-none-elf` build in `make verify`.

## Blocking findings (fix before F0 Stage A)

### B1. A failed emission commit discards a body that the receipt commit has already consumed

**Where:** 1.5, the "accepted frame" row ("body after (1); frames after (2)"); 1.7 steps 11 and 12; unit `f0-no-release-before-commit-receive`.

**Evidence.** `on_frame` returns one `Result<Released, CoreError>`. When the receipt commit succeeds, the entry is erased from the store. If the emission commit then fails, `commit_and_release` returns `Err(Reject(M09))`. The body can no longer be released, and after a reboot the frame finds no tag, so it can never be delivered: a message is lost with no notice. R7-23 (b) forbids acting on the *failed* commit ("nothing is transmitted or delivered on the strength of it"). The body stands on the receipt commit, which succeeded. The plan's own unit `m5-ack-released-only-after-commit` says the body stands. As written, `f0-no-release-before-commit-receive` requires "Err(Reject(M09)) and no body" at every mutation of the call, and then "after a reboot the same frame is delivered exactly once". Both cannot hold for a mutation of the emission commit.

**Replace** in 1.5 the row

> | accepted frame (any type) | `on_frame` | (1) the **receipt commit**: ... (2) if the receipt left obligations ..., the **emission commit** sealing them | body after (1); frames after (2) |

**with**

> | accepted frame (any type) | `on_frame` | (1) the **receipt commit**: ... (2) if the receipt left obligations ..., the **emission commit** sealing them | If (1) fails: `Err(Reject(M09))`, nothing released. If (1) succeeds and (2) fails: `Ok(Released { deliver: <the body>, frames: [], notices: [ShowError(CommitFailed)] })`; the store is stopped (R7-23 (b)), the obligation is dropped with the RAM state at the next boot, and the protocol recovers it (Q-16). If both succeed: `Ok(Released { deliver, frames, .. })`. |

**And replace** the unit `f0-no-release-before-commit-receive` with:

> `f0-no-release-before-commit-receive`: with `fail_at` on each mutation of the receipt commit of one `on_frame` of a DATA frame, the call returns `Err(Reject(M09))` and no body; with `fail_at` on each mutation of an emission commit (a DATA frame that leaves a RESYNC owed under rule (c)), the call returns `Ok` with the body and `ShowError(CommitFailed)` and no frame. In both cases, after a reboot the body has been delivered at most once in total and never released before the receipt commit (B6 gives the failure points after which the reboot loads the new generation).

### B2. The return contract for halts and refusals cannot be expressed in the frozen types

**Where:** 1.5, rows "halt caused by a frame" (`notices = [RePairInPerson]`, no body) and "halt without a frame" (`notices = [RePairInPerson]`, then `Err(CoreError::Halted)`); `Notice` comments `WaitingForPeer // M-10 at the cap (R7-37), Wait/LIMIT, Proposing/LIMIT` and `RePairInPerson // halt (line 755), R7-12 at LIMIT`; D-14 ("A halting event returns `Err(CoreError::HaltedBy(cause))`"); 1.7 send step 3 (`Capped` returns `Err(CoreError::Capped)`) and receive step 5 (`Err(HaltedBy)`); unit `f0-halt-by-frame-stored-in-consuming-commit` (`Err(HaltedBy(Table(R03)))`).

**Evidence.** A `Result` carries either `Released` (and its notices) or an error, never both. The 1.5 table gives a halting frame a `Released` with a notice. D-14, 1.7 and the F0 unit give it an `Err`. The halt-without-frame row asks for both. The same clash exists for the cap: `WaitingForPeer` is a notice, yet the capped send is `Err(Capped)`. R7-12 at the epoch limit ("refuses to send and shows 're-pair in person'") has no stated return at all. `session/notice.rs` and `error.rs` are protected from F0 Stage C, and the F0 halt units assert one of the two forms, so this must be settled before the F0 oracle author writes them.

**Replace** in 1.5 the two halt rows' last column with `Err(CoreError::HaltedBy(cause))`; nothing released; every later call returns `Err(CoreError::Halted)`.

**Replace** the `Notice` enum and its comments with:

```rust
pub enum Notice {
    CapReleased,           // R7-37: the caller re-offers held messages
    CappedAtLoad,          // R7-37: reported by Session::load from stored state (G2)
    HaltedAtLoad,          // R7-26: Session::load of a record with halted = 1
    ShowError(ShowError),  // R7-14, and CommitFailed of B1
    PromoteToPaired,       // §7.4 step 7 (Q-5)
}
```

**Add** to 1.5, after the enum:

> **Return rule (D-15).** A notice is returned only inside `Ok(Released)`. Every refusal and every halt is an `Err`, and the caller maps it to what §9.2 and §13 say to show: `Err(Capped)` (M-10 at the cap, R7-37), and a send refused at Wait/LIMIT or Proposing/LIMIT (R7-33), show "waiting for peer". `Err(HaltedBy(_))` and `Err(Halted)`, R7-12 at c = 2^32 - 1 included, show "re-pair in person" (line 755). R7-12's refusal at the epoch limit on the turn holder's SEND is `Err(Limit)` (a new `CoreError` variant) with no state change. A notice and an error are never both produced by one call.

**Add** D-15 to the 1.10 table ("Notices for halts and the cap (Phase 1 plan Task 15 `Output::Status`) | errors mapped by the caller | 1.5 return rule").

### B3. P0 merges a store whose interface and semantics are still changing, and its branch facts are stale

**Where:** 4.0 P0; Q-13; the plan header (line 10: "`fix/m2-message-chain` (tip `df6a246` ...)"); the "Store unchanged" convention in Section 4; `f0-ram-equals-store-after-failed-commit`.

**Evidence.**
- `fix/m1-store-rulings` already contains `fix/m1-store`. Its commit 1babaad ("fix(store): follow rulings R7-19 (iii), R7-20, R7-21, R7-22 (iii)") changes the store F0 is built on:
  - `StoreError::Unavailable` is new;
  - `Store::table` overlays Lost and no longer writes it;
  - boot no longer purges or destroys the slots of a session that failed to load;
  - `load_session` now calls `out_of_service(index)` and returns `BootCommit` or `Unavailable`.
- Its checklist still has 3 m1 units ignored as "needs API". The oracle in `conformance/tests/m1_rulings/needs_api.rs` expects `Medium::read_record -> Result<Option<Vec<u8>>, MediumError>`, `Medium::key_slots -> Result<..>` and `MemMedium::fail_reads`. The `Medium` trait, and the `MemMedium` F0's tests drive, will change again.
- Decision R7-38 (commit 594a0cb, not reviewed) makes a failed boot commit stop that session only, reported as unavailable. `Session::load` must handle this, and the plan never mentions S-04 or `Unavailable`.
- `fix/m2-message-chain`'s tip is 70389a1, not df6a246. Its content is already in `origin/claude/phase1-takeover-review` (merge a90621b) and in `main`, so P0's second merge is a no-op.

**Replace** the P0 paragraph's first two sentences with:

> **P0: integration base (Sonnet).** Create `rebuild/base` from `origin/claude/phase1-takeover-review` at the commit the controller records (it already contains `fix/m2-message-chain` at 70389a1 through merge a90621b), and merge with `git merge --no-ff` the store branch that passed its review of the rulings round (`fix/m1-store-rulings` or its successor, after `m1_rulings_oracle_review.md`'s fixes and the store implementation review are PASS, with no m1 unit left ignored). Record both merged SHAs in `docs/sessions/`. Resolve only conflicts in files both branches changed (expected: none outside `Cargo.lock` and `docs/`; any conflict in `crates/` stops the task).

**Replace** Q-13's recommendation with:

> *Recommended:* run P0 only after the store's rulings round (R7-19 to R7-23, R7-38, R7-39) has passed its implementation review and its "needs API" units are green; F0's oracle author reads that version of `Medium`, `MemMedium` (`fail_at`, `fail_reads`), `Store::commit_session`, `load_session`, `poisoned` and `StoreError`. `Session::load` maps `StoreError::BootCommit` (S-04) and `StoreError::Unavailable` to `Err(CoreError::Store(_))` for that session only (R7-38) and creates no session; F0 adds `f0-load-unavailable-session-is-refused-alone`.

**Replace** in Section 4's conventions "`Store::load_session(index)` are byte-equal before and after" with "the records `Store::load_session(index)` returns are byte-equal before and after, compared on a running store; after a failed commit, records are compared only after a reboot and boot (B6)".

### B4. F0's resync behaviour is undefined, and the legacy resync it keeps fails F0's own power-loss unit

**Where:** Section 3 ("After F0 the session behaves exactly as M2 does ... the M2 resync logic ... moved unchanged into `resync/legacy.rs`"); 1.9 (legacy `reload` keeps the boot RESYNC due in RAM, while `load` seals it, G8); 4.1 `f0-power-loss-at-every-mutation` ("never seals two plaintexts under one entry"); `f0-load-round-trip`; 5.2 (F0 D owns `resync/legacy.rs`, while `resync.rs` and `ratchet.rs` become protected type files at F0 Stage C).

**Evidence.**
- **The plan never says what F0's `load` does about the boot RESYNC.** It does not say whether `load` seals it (G8) or leaves it due in RAM like M2. `f0-load-round-trip` and the `Released` value of `load` depend on that answer.
- **The legacy resync code fails the power-loss unit.** It carries M3-F4 (`m3_resync_review.md` lines 55 to 61, reproduction `c1`/`f19`: reboot, boot RESYNC, reboot, boot RESYNC under the same entry with different plaintexts) and M3-F5 (two RESYNCs at one block start). `f0-power-loss-at-every-mutation` reboots after every mutation and asserts R5 over every entry. It therefore fails whenever its conversation contains a RESYNC, and passes only by accident when none is sealed.
- **The legacy move has no stage.** At F0 Stage A, `resync.rs` and `ratchet.rs` become protected type files. They still hold `ResyncSend`, `ResyncWindow`, `Ratchet` and `AbsorbQueue`, which the M2 session uses. If those types are still there at the Stage C freeze, no later worker may remove them. If they are not, the move to `legacy.rs` has to happen in Stage A, which the plan gives to F0 D.

**Replace** the second paragraph of Section 3 with:

> After F0 the session behaves as M2 does for message frames, through the new commit path, and seals no RESYNC of its own: `load` seals nothing and returns `Released::default()` (plus `CappedAtLoad` or `HaltedAtLoad` where they apply), and RESYNCs are sealed only by the legacy `take_resync`, which keeps M2's behaviour, M3-F4 and M3-F5 included, until M3 replaces it. F0 Stage A moves the M2 resync types (`ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule`) and the M2 ratchet types (`Ratchet`, `RatchetEvent`, `RatchetEffect`, the old `AbsorbQueue` methods) verbatim into `resync/legacy.rs` and `ratchet/legacy.rs` with `git mv`-style moves (visibility `pub(crate)`, `lib.rs` re-exports removed, B8), so that the protected `resync.rs` and `ratchet.rs` hold only the kept functions and the new types. F0 D then wires the legacy modules into the new internals. M3 deletes `resync/legacy.rs` and adds G8 sealing at `load` (`m3-boot-resync-sealed-at-load`); M4 deletes `ratchet/legacy.rs`.

**Replace** `f0-power-loss-at-every-mutation` with:

> `f0-power-loss-at-every-mutation`: for an epoch-0 conversation of 70 DATA frames each way across two block boundaries, with no RESYNC sealed (no `take_resync` call), a power loss at every medium mutation followed by a reboot of that node and the rest of the conversation never seals two plaintexts under one message entry, never delivers a body twice, and ends with every body sent after the reboot delivered. (The same property including resync entries is `m3-power-loss-at-every-mutation`.)

**Add** to 5.2 row "F0 A": `resync/legacy.rs`, `ratchet/legacy.rs` (moves only).

### B5. "Consumed" is defined in a way that contradicts block b+1 receipt, which verified M2 code and tests pin

**Where:** Section 4 conventions: "'Consumed' means the only stored change is the erased entry (or, for a resync entry, the raised floor of R7-08)". Section 2 Stage A, last paragraph ("changed only by the consumed entry (drop)").

**Evidence.**
- **Look-ahead entries are not stored one by one.** The entries of block b+1 live in RAM only (§7.5 line 587; plan 1.1 "RAM only"). Consuming one advances b, stores block b+1, moves the leftover block-b entries into the skipped window, and stores the new `BK_(b+1)`.
- **The code does exactly that.** `session/receive.rs` `erase(Held::Live)` calls `RecvChain::take`, which does all of the above.
- **A verified test pins it.** `crates/cairn-core/tests/m2_receive.rs::stored_record_holds_block_b_and_the_next_block_key_only` asserts it after a b+1 hit ("the new block b is stored", "old block b entries are skipped keys").
- **The rule reaches every drop and halt test.** Every one whose frame opens under a b+1 entry or an entry of the other chain would assert a false property, and the oracle author writes these assertions in F0 Stage A.

**Replace** the sentence with:

> "Consumed" means the stored state equals the state that results from taking that entry and nothing else: for a block-b entry or a skipped key, that entry erased; for a block-b+1 entry, the advance of §7.5 (b := b+1, the remaining block-b entries moved to the skipped window with its eviction, block b+1 stored without the entry, the new `BK_(b+1)` stored); for an entry of another receive chain, the same within that chain and no role change (R7-07 role changes are effects of an accepted frame, not of a drop); for a resync entry, the raised floor of R7-08. The test computes the expected state from a second session that takes the same entry through `on_frame` of an authentic frame of the right type at the same position, compared with `encode_state` minus the message and resync effects listed in 1.7 steps 5 to 10.

### B6. After a failure at commit step 4 the new generation is durable, so two F0 units assert something false

**Where:** 1.5 ("On Err: `self.state` unchanged (it still equals the stored state)"); `f0-ram-equals-store-after-failed-commit`; `f0-no-release-before-commit-receive` ("after a reboot the same frame is delivered exactly once"); `f0-halting-commit-failure-is-ram-halt` ("after a reboot the session is not halted").

**Evidence.**
- **What the commit procedure leaves durable.** §8's commit procedure (spec lines 667 to 674) writes, in order: the new key slot, the cold record, the hot record, then destroys the old slot. From step 3 on, the new generation is loadable: boot step 1 loads "the highest generation G ≤ H whose record opens under its own valid slot".
- **The failure the units do not allow for.** A `fail_at` on the step-4 destroy, or on any mutation after the step-3 record write has completed, makes `commit_session` return `Err`, yet the next boot loads the new state.
- **The receive unit.** The DATA frame's entry is then consumed but the body was never released, so "delivered exactly once after reboot" fails. At most once is what §7.4 and R5 require, and it still holds.
- **The halt unit.** "after a reboot the session is not halted" is false for those failure points: the halted byte is durable.
- **RAM against the store.** After any failure the store is stopped (R7-23 (b)), and on the rulings branch `load_session` refuses a stopped session. Comparing `encode_state()` with the stored records is therefore defined only after a reboot.

**Replace** in 1.5 "On Err: `self.state` unchanged (it still equals the stored state)" with "On Err: `self.state` unchanged; the store is stopped; after the next boot the store holds either the state before the commit or the state after it, depending on whether the failure came before or after the hot record of step 3 was complete".

**Replace** `f0-ram-equals-store-after-failed-commit` with:

> `f0-ram-equals-store-after-failed-commit`: after each failure of the two units above, `encode_state()` is unchanged by the call; after a reboot and `load`, the loaded `encode_state()` equals either the state before the call or the state the successful call would have committed, and it is the latter exactly when the failure point was after the hot record write of §8 commit step 3 completed. Nothing was released in either case.

**Replace** in `f0-halting-commit-failure-is-ram-halt` "after a reboot the session is not halted, the frame's entry is held, and the same frame halts it again" with "after a reboot, for a failure before the hot record of step 3 was complete, the session is not halted, the frame's entry is held, and the same frame halts it again; for a later failure point, the session loads halted".

**Replace** in `f0-no-release-before-commit-receive` the clause "after a reboot the same frame is delivered exactly once" with the B1 wording ("at most once in total"), and add: "for a failure point before the hot record of step 3 was complete, the same frame is delivered exactly once after the reboot".

### B7. Both boundary-scan units fail on any correct implementation of this plan's own signatures

**Where:** D-1 (1.4) and units `f0-store-touched-only-in-commit-and-node`, `f0-machines-are-pure`.

**Evidence.**
- **`Store` appears in every entry point.** `f0-store-touched-only-in-commit-and-node` forbids the text `Store` in any file except `session/commit.rs` and `node.rs`. Yet 1.6.4 puts `store: &mut Store<M>` in `establish_full`, `load`, `send_message`, `on_frame`, `on_slot` and `poll` in `session.rs`, and the legacy adapters and the `test-hooks` impl also take `&mut Store<M>`.
- **`load` must read the store.** It calls `load_session`, which the same scan forbids outside `commit.rs`.
- **`&mut self` is everywhere in the machine directories.** `f0-machines-are-pure` forbids "`&mut self` on a public machine function" under `resync`, `ratchet` and `braid`. The plan's own public methods there take `&mut self`: `Transport::push`, `discard_all` and `chunk_at` (1.6.3); `AbsorbQueue::push` and `pop` (`ratchet/machine.rs`); `ReplyLimiter::allow` and `reset` (kept, `resync.rs`); `Authenticator::update` (kept, `braid/auth.rs`). A text scan cannot tell which of them is "a machine function".

**Replace** the D-1 sentence "no file under `crates/cairn-core/src/` other than `session/commit.rs` and `node.rs` names `Store`, `commit_session`, `create_session` or `load_session`" with "no file under `crates/cairn-core/src/` other than `session/commit.rs` and `node.rs` contains a call of `commit_session`, `create_session`, `load_session`, `medium`, `medium_mut`, `format`, `format_keeping` or `boot` on a store (the type name `Store<M>` may appear in signatures); `Session::load` reads its records through a function of `session/commit.rs`".

**Replace** the two units with:

> `f0-store-touched-only-in-commit-and-node`: outside comments and string literals, no file other than `session/commit.rs` and `node.rs` contains `.commit_session(`, `.create_session(`, `.load_session(`, `.medium(`, `.medium_mut(`, `Store::format`, `Store::boot`; no file other than `node.rs` contains `CheckedEntropy::new(`; no file under `resync/`, `ratchet/` or `braid/` contains `Store` or `Medium`.
>
> `f0-machines-are-pure`: no file under `resync/`, `ratchet/` or `braid/` contains `cairn_store`, `Medium`, `Store`, `CheckedEntropy::new`, a clock, or a `&mut self` method on the state types `SendResync`, `RecvResync`, `RatchetCold`, `BraidCold`, `BraidHot`; the functions `resync::{gate, decide, on_resync}`, `ratchet::on_event` and `braid::on_event` take their state by shared reference or by value and return the next state (checked against their signature text).

### B8. The retirement list misses three tests that cannot pass, and retires one that can

**Where:** 1.9 retirement table and its static scan; C0 step 1 and its write list (5.2: "Never writes ... `conformance/`"); 1.7 send step 2 (R7-11's uniform limit).

**Evidence.**
- **`e15` and `v01` contradict R7-11.** R7-11 sets the sender's body limit at frame limit minus 54 in every state. 1.7 step 2 applies it in `send_message`, and the legacy `send` is `send_message` without step 5. Two non-retired, verified M2 tests send a body of `MESHTASTIC.max_frame - 21` through `send` and require success: `crates/cairn-core/tests/review_m2.rs::e15_body_length_boundary` (line 469) and `crates/cairn-core/tests/review_m2_fix.rs::v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted` (line 43). Both fail as soon as R7-11 is in place, and `f0-legacy-adapters-equivalent` forbids giving the legacy `send` a different limit.
- **`m2_constants.rs` uses the old resync API.** `conformance/tests/m2_constants.rs::m2_window_and_cap_constants_equal_the_specification` (lines 362 to 365) calls `cairn_core::ResyncSend::new()` and `may_enter`. Once `ResyncSend` becomes `pub(crate)` in `resync/legacy.rs` (Section 3), that conformance target no longer compiles, and it is in P0's gate (`--test m2_constants`). The plan's static scan read only `crates/cairn-core/tests`, and C0 may not write `conformance/`.
- **One retirement is unnecessary.** `crates/cairn-core/tests/ratchet.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it` (line 219) uses only `establish_ratcheted`, `send` and `recv`, which the plan keeps. "Every test except `m4_step_matches_combine_and_five_derivations`" retires it without need.
- **An import line has to go too.** `review_m2_fix.rs` line 21 imports `ResyncSend` for `v04`. Retiring `v04` also requires removing that import, or `clippy --all-targets -D warnings` fails.

**Replace** in the 1.9 table the row for `ratchet.rs` with:

> | `crates/cairn-core/tests/ratchet.rs` | every test except `m4_step_matches_combine_and_five_derivations` and `session_proposes_on_the_33rd_frame_and_the_peer_reads_it` | old `Ratchet`, `RatchetEvent`, `AbsorbQueue` API | M4 table and rule units |

**Add** rows:

> | `crates/cairn-core/tests/review_m2.rs` | `e15_body_length_boundary` | sender limit frame − 21 overruled by R7-11 (frame − 54) | `m4-body-limit-is-uniform`, `m4-long-body-refused-without-state-change`, `m2-receiver-accepts-data-body-to-frame-limit` (N20) |
> | `crates/cairn-core/tests/review_m2_fix.rs` | `v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted` | as `e15` | as `e15`; its "one byte over, no lookup" half is kept by `m2-s13-m-01` |
> | `conformance/tests/m2_constants.rs` | the five lines of `m2_window_and_cap_constants_equal_the_specification` that use `ResyncSend` (the cap check); the rest of the function stays | old `ResyncSend` API | `m3-send-cap` with the cap read through `spec` |

**Add** to 1.9's kept list: `ratchet.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it` (moved to `kept_derivations.rs`).

**Replace** in 1.9's last paragraph "The static scan behind this table (`git show fix/m2-message-chain:<file>` ..." with "The static scan behind this table, run on P0's merged tree over `crates/cairn-core/tests/*.rs` and `conformance/tests/**/*.rs`, searches every `#[test]` function for version-1 offsets, `with_skipped`, `put_hot`, `hot_with_spent_block`, the old resync, ratchet and Braid types, `max_frame - 21` sent through `send`, and every `use` of a type this plan makes `pub(crate)`."

**Add** to C0's write list in 5.2: `conformance/tests/m2_constants.rs` (the five lines only; controller ruling under Q-2) and the `use` lines of the files whose tests are retired. Gate addition: `cargo test --manifest-path conformance/Cargo.toml --locked --test m1 --test m2 --test m2_constants` exits 0 after C0.

**State in 1.7 step 2** at which milestone R7-11 applies: "from F0 (`send_message` and the legacy `send` both); `e15` and `v01` are retired in C0". Record it as **D-16** in 1.10 ("M2 sender limit frame − 21 | frame − 54 in every state | R7-11").

### B9. `ReplyLimiter` is kept "unchanged" and protected, but R7-24 requires its behaviour to change

**Where:** 1.6 ("Kept M2 functions (`resync_entry`, `block_to_announce`, `ReplyLimiter`, ...) stay where they are and are protected with their file"); 1.6.1 (`ReplyLimiter` "kept from M2, unchanged signatures"); 1.8 row 5 ("keep, unchanged"); 4.2 units `m3-timer-anomalies` and `m3-timer-two-backward-steps`.

**Evidence.**
- **The kept code is the M3-F11 bug.** `crates/cairn-core/src/resync.rs:333-353` refuses every reading `<= last_now`. A clock that restarts below the last grant therefore blocks replies until it passes the old value, which is M3-F11 (`m3_resync_review.md` lines 112 to 121: zero grants in three hours after a restart; two grants 1 ms apart at the top of the range).
- **R7-24 requires a different behaviour.** It requires a reference reading that a backward step resets, so a reply comes "at most one current interval" after any anomaly.
- **M3 cannot fix it.** M3's units assert R7-24. The code they need lives in `resync.rs`, which is protected from F0 Stage C, so M3 Stage D stops on its first limiter unit.
- **The kept test does not stand in the way.** `m3_limiter_schedule_anomalies_and_reset` still passes under R7-24, as the ruling records.

**Replace** in 1.6 "Kept M2 functions (`resync_entry`, `block_to_announce`, `ReplyLimiter`, `epoch_keys`, `step`)" with "Kept M2 functions (`resync_entry`, `block_to_announce`, `epoch_keys`, `step`)". **Replace** in 1.6.1 the `ReplyLimiter` lines with:

```rust
/// RAM only. R7-24: reference reading (the timer at the last reply or the last backward step),
/// current interval, next grant; behaviour in resync/sender.rs (filled by M3).
pub struct ReplyLimiter { reference_ms: Option<u64>, interval_ms: u64, next_ok_ms: Option<u64> }
// impl ReplyLimiter { pub fn new() -> Self; pub fn allow(&mut self, monotonic_ms: u64) -> bool; pub fn reset(&mut self); }  -- in resync/sender.rs
```

**Replace** the 1.8 row "`resync::resync_entry`, `block_to_announce`, `ReplyLimiter` | keep, unchanged" with two rows: "`resync::resync_entry`, `block_to_announce` | keep, unchanged | `f0-pin-resync-entry`, `kept_derivations.rs::m3_entry_derivation`, `m3_never_announces_block_zero_and_mid_block_skips`" and "`ReplyLimiter` | type moved to the new layout in F0 Stage A; M2 behaviour kept in `resync/legacy.rs` for F0; R7-24 behaviour in `resync/sender.rs` (M3) | `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` (must pass after M3), `m3-limiter-schedule`, `m3-timer-anomalies`, `m3-timer-two-backward-steps`". Add to M3's Stage E mutations: "(n) a backward step that does not reset the reference".

## Non-blocking findings

Each line is a finding, followed by the stage that it must be fixed by and the fix.

- **N1. The Q-8 numbers disagree with 1.2.** Q-8 says "1,685 for each other chain", but 1.1 and 1.2 compute 1 + 41 + 1,568 + 40 = 1,650. Q-8 also says "33 bytes" while 1.2 shows 69 over for the two other chains. *By F0 Stage C (Q-8 is ruled then):* replace "1,649 for the current chain and 1,685 for each other chain" with "1,649 for the current chain and 1,650 for each other chain (33 + 69 = 102 bytes over the three 1,616 terms in all)". `f0-hot-bound-fullest` should assert "plus 102".
- **N2. A wrong line number.** The 1.3 strictness list cites "§10.5 line 909", which is blank; the last-index text is at line 908, which 2 Stage A rule 3 cites correctly. *By F0 Stage A* (editorial): replace "(§10.5 line 909)" with "(§10.5 line 908)".
- **N3. S-02 and R7-20's "unavailable".** R7-20 says "a record whose version byte is not one this build knows is 'unavailable, nothing destroyed', not S-02". That ruling is about the store record's version byte (§8 line 633), which the store now handles (1babaad). The core's version-1 hot record becomes S-02, which means "lost". *By F0 Stage C:* add to 1.3: "A core S-02 makes the session inert as R7-20 requires (no send, no accept, no tags, nothing destroyed, determined again at every boot); `Session::load` returns `Err(Reject(S02))`, writes nothing, and the store keeps the records."
- **N4. Two signatures have a type parameter they never use.** `load` and `poll` are generic over `E: Entropy` but take no RNG, so every caller must name `E` with a turbofish for nothing. *By F0 Stage C (the skeleton is frozen then):* remove `E` from both, or give `load` the `rng: Option<&mut CheckedEntropy<E>>` that a reseeding boot RESYNC commit would need. The specification's boot commit is ordinary, so removal is the simpler fix.
- **N5. Building `Staged::next` copies every secret with no stated mechanism.** `SecretBytes` has no `Clone` and only `new`/`expose` (`crates/cairn-primitives/src/secret.rs`), so a "next state built without touching `self`" copies each secret through `SecretBytes::new(*x.expose())`. That leaves an unwiped temporary on every frame (the M4-F12 pattern), and it would include cold secrets (dk 2,400 bytes, the Encaps1 state, the authenticator) even when the cold record does not change. *By F0 Stage D, with a heap-scan unit by F0 Stage C:* state in 1.5 that `Staged` carries the encoded records (`Zeroizing<Vec<u8>>`) and a typed delta (entries erased, chains moved), not a full copy; that `self.state` is changed after the commit by moves, never by copying secret arrays; and that the cold part is encoded only when `cold_changed`. Add `f0-heap-scan-staged-path`, which extends `conformance/tests/m2_heap_scan.rs`'s method to a commit, a failed commit and a block advance. That test needs the owner's `unsafe` exception (CLAUDE.md names only `m2_heap_scan.rs`), so rule on it with Q-7.
- **N6. The plan does not cover audit events.** Phase 1 plan Task 17's harness checks "an entry used once" over `AuditEvent::Sealed` and `Opened`. M2 emits `Sealed` before its commit (`crates/cairn-core/src/session.rs:350-361`), so a seal whose commit failed and the re-seal after the reboot appear as two seals of one entry. M3-F20 says RESYNC seals and opens emit no events. *By F0 Stage C (F0) and M3 Stage A (M3):* add `f0-audit-events-only-after-commit` (`Sealed`, `Opened`, `BlockEntered` and `RecordSealed` are emitted by `commit_and_release` after `commit_session` returned `Ok`, never for a failed commit), and `m3-resync-seal-and-open-audited` (`resync: true`, `reopen_of_kept` set for a kept entry).
- **N7. 1.7 step 4 jumps to the wrong step.** "skip to step 9 with rule (f) only" skips the resync sender step, where rule (f) lives. *By M3 Stage A:* replace with "skip to step 8 with rule (f) only (no heard, no limiter reset, no A test), then steps 11 and 12".
- **N8. A halt at step 9 does not say what happens to steps 5 to 8.** At that point steps 5 to 8 (ratchet switch, R7-07 role change, A, heard, limiter) have already been applied to the planned state. R7-26 (i) and the 1.5 row say "nothing else of the frame's effects is applied", but 1.7 step 9 does not repeat it. *By M5 Stage A:* add to step 9: "A `Halt` (B-0x, R-05) discards every effect of steps 5 to 8; the receipt commit holds the pre-state, the consumed entry and halted = 1 (R7-26 (i)), and R7-35's order decides which halt is reported." Add the halt-order control as a unit: a frame that both switches the ratchet and completes an object that halts leaves the stored ratchet unswitched.
- **N9. The plan never says where DUE is evaluated.** `Due` is "evaluated, not pulsed", and transition 1 needs the RNG and a cold commit. `request_healing` only sets a RAM flag and `poll` has no RNG, and the plan names no entry point that evaluates DUE. *By M5 Stage A:* add to 1.7: "DUE is evaluated at the start of every `on_slot` (which has the RNG) while the condition holds; `send_message` and `poll` do not evaluate it." Add `m5-due-evaluated-at-slot`.
- **N10. Rule (c) can be lost between commits.** It is triggered by an accepted frame advancing b of the acknowledged chain (1.7 receive step 8), and it is held as owed in RAM. Its inputs (b, and the a and A of the last report) are stored, so a reboot loses the obligation, whereas G1 calls the report "derived". *By M3 Stage A:* state that "rule (c) owed" is recomputed from stored b and the stored report position at `load` and at each `poll`, and add `m3-rule-c-survives-reboot`.
- **N11. The gate is not re-checked after a ratchet switch.** `send_message` runs `resync::gate` (step 3) before the ratchet (step 4), and on receive a `Switched` at step 5 replaces the sending chain before an emission seals at step 12. *By M3 Stage A:* state that step 12 evaluates the gate against the post-switch chain (1.7 step 12 implies this), and that a switch at step 4 of `send_message` cannot occur (only `Stepped`, never `Switched`, on SEND); assert the latter as `m4-send-never-switches`.
- **N12. The lost-session unit tests nothing.** `f0-lost-session-contributes-no-tags` can only build a Lost session through the legacy `set_status`, because no new API produces a `Session` for a lost record (`load` refuses it, N3), so the unit says nothing about the new internals. *By F0 Stage C:* reword it as "a session whose records fail to load is not created; `Session::load` returns an error and the caller holds no tags for it", and keep the `set_status` form under the legacy adapters only.
- **N13. The halted-never-cleared scan cannot see the default value.** `f0-halted-never-cleared` scans for `halted: false` and `halted = false`, but `SessionCounters` derives `Default`, so `..Default::default()` writes false without matching either. *By F0 Stage C:* add "or `Default::default()` / `..Default::default()` of `SessionCounters` outside the constructors", or remove `Default` from the derive list.
- **N14. Two gaming checks fail for reasons unrelated to gaming.** Check 7's restriction lints (`indexing_slicing`, `arithmetic_side_effects`) fire on kept code that no F0 worker may edit: `frame.rs` lines 150 and 286 to 293 index slices, and `fastlink.rs` and `skipped.rs` do too. Check 4 forbids added `std::` anywhere under `crates/`, including new test files under `crates/cairn-core/tests/`, which may use `std`. *By F0 Stage D:* scope check 7 to the files the milestone writes (`cargo clippy ... -- -W <the lints> --message-format=short`, then require no line under the milestone's mutable paths), and scope check 4 to `crates/*/src`.
- **N15. Stage B cannot classify every unit "not-implemented" once F0 has landed.** `scripts/conformance_done.py` (`_classify`) prints `not-implemented` only when the failure output contains `NotImplemented`. Once F0 has landed, M3 and M4 session-level units call implemented paths (`send_message`, `on_frame`), so they fail by assertion and are classified `fail`. "Every new unit not-implemented or pass" (5.1) is then unreachable. *By M3 Stage B:* allow `fail`, recording each unit's first failure line in `progress.md`, with the oracle reviewer confirming that each line names missing behaviour.
- **N16. Nothing re-checks an earlier milestone's oracle.** Gaming check 1 hashes only the current milestone's oracle, and the loop runner, which reads `protected_paths.txt`, is not used. So after F0 nothing mechanical shows that the M3, M4 and M5 workers left F0's oracle files unchanged. Check 2 covers it only through the mutable-path list. *By M3 Stage D:* add to check 1 "`shasum -a 256 -c` of every earlier milestone's `oracle.sha256`", with `checklist.json` excluded from the hashed list (Stage F edits its status).
- **N17. A worker cannot split an oversized file.** The 400-line rule forces splits (`session/receive.rs` will hold the twelve receive steps across three machines), but check 2 rejects new source files that are not on the mutable list. *By M3 Stage D:* add to 5.2 "new files under `crates/cairn-core/src/session/` declared from a mutable parent module" for M3 D, M4 D and M5b D.
- **N18. Some Stage D tasks are too large for one worker session.** F0, a skeleton plus 34 units plus codec v2 plus the commit path plus legacy wiring, and M4 (84 units) and M5a (79 units) will each likely exceed the eight-hour stop. *By M4 Stage A and F0 Stage D:* split M4 like M5, into M4a (the pure `ratchet/machine.rs`, its 25 table units and rule units, runnable beside M3 D) and M4b (session integration). Give F0 D a mandatory checkpoint after the codec and pin units, with the controller deciding whether a second worker continues.
- **N19. The M3-F10 ignored test is missing from M3's list.** `crates/cairn-core/tests/m2_receive.rs::an_unauthenticated_resync_type_frame_costs_no_hashing` (ignored "M3-F10: resync rebuild") is not among "the four ignored tests" of 4.2. *By M3 Stage A:* add it to the list and to the gate (`--test m2_receive -- --ignored --exact an_unauthenticated_resync_type_frame_costs_no_hashing`).
- **N20. One R7-11 unit is missing.** `m2-receiver-accepts-data-body-to-frame-limit` (R7-11's third unit) appears nowhere, and B8 retires the two tests that covered the receiver side. *By M4 Stage A:* add it to M4, or to F0 if R7-11 lands in F0 per B8.
- **N21. Re-running two tests in M3 Stage B proves nothing.** Q-17 says `v08` and `m10_a_spent_chain` "are re-run in M3 Stage B", but Stage B is the oracle branch before any M3 code, so they would pass there trivially. *By M3 Stage A:* replace "re-run in M3 Stage B" with "named in M3's Stage D check 9 and Stage E acceptance".
- **N22. Fuzzing is not extended.** `crates/cairn-core/tests/decode_fuzz.rs` covers the version-1 decoders only, and nothing fuzzes `on_frame` across ratchet and Braid states, or the transport (C-01 to C-08). *By F0 Stage C (decoder) and M5 Stage A (transport):* add `f0-decode-state-never-panics` (random and mutated version-2 records) and `m5-transport-never-panics` (random chunk headers and payloads in every Braid state).
- **N23. No constant-time comparison is required.** The Phase 1 plan requires secret comparisons in constant time (Global Constraints). The rebuild names only `verify_hdr`. *By F0 Stage E:* add to Stage E's reading list "every comparison of secret or MAC bytes uses `SecretBytes` equality or `verify_*`; no `==` on `expose()` output", and list the authenticator's `verify_ct` and the codec's cross-record checks.
- **N24. Two READMEs are never updated.** Stage F updates only `docs/status.md`. *By F0 Stage F:* also update `crates/cairn-core/README.md` (M2R-1 required it to carry the known gap, and the `test-hooks` feature needs its one line) and `conformance/README.md` (milestone `f0`, the rebuild's `make conformance MILESTONE=` values).
- **N25. The time cost of the conformance runs is not measured or bounded.** Conformance runs in debug mode: `conformance/Cargo.toml` has no `[profile]`, `make conformance` passes no `--release`, and `scripts/conformance_done.py` allows `TIMEOUT_S = 3600` per target. The plan's risk row measures the liveness search "in release mode", which is not how the gate runs it. Power-loss units that reboot at every mutation, with ML-KEM in debug mode (M5), and `make conformance-done` re-running every landed milestone at every later gate, will add up. *By F0 Stage C:* set a time budget per milestone target, measure it at each Stage E, and either add `[profile.test.package."*"] opt-level = 2` to `conformance/Cargo.toml` (F0 Stage A edits that file anyway) or make the risk row's measurement the debug run that the gate uses.
- **N26. R7-37 must be reviewed before F0 Stage C, not M3 Stage C.** `CoreError::Capped` and `Notice::{CapReleased, CappedAtLoad}` are frozen at F0 Stage C, and R7-37's reversal (option 3) changes the hot layout F0 freezes. *By F0 Stage C:* replace in Q-1 "before M3 Stage C" with "before F0 Stage C".
- **N27. A public test hook is reachable by any dependent crate.** `test_push_queued_key` is public behind a feature that any crate could enable. *By F0 Stage C:* name the feature `test-hooks` with a doc comment "conformance only; never enabled by a product crate", and have gaming check 10 also run `cargo tree -e features -i cairn-core` on every workspace member, requiring that only `cairn-conformance` enables it.
- **N28. A machine-level M5 unit hides the queue it depends on.** `m5-two-epochs-alternate-roles`, when run at machine level, needs the queue's length for the DUE guard and the HeaderReceived/SLOT guard. The Braid never receives the queue (1.7), so the test must model `queue_len` itself or the unit belongs in M5b. *By M5 Stage A:* state which, and if it stays in M5a, assert the `queue_len` the test passes against the rules of R7-16.

## Positions on Q-1 to Q-17

| Q | Position |
|---|---|
| Q-1 | **Agree on the decision, change the timing.** The core holds no queue (R7-37 option 1). `max_queued` and `QueueFull` belong to Task 15's `Node` (RAM, bounded), and `Session` never returns `QueueFull`. Option 2 loses messages silently at a reboot, and option 3 writes plaintext to flash outside line 687's bound. Have R7-37 reviewed before **F0 Stage C**, not M3 Stage C (N26), because F0 freezes the types and the hot layout that a reversal would change. Add `m7-waiting-message-shown-unsent-after-reboot` to Task 15 as planned. |
| Q-2 | **Agree, with B8's corrections.** Retire by controller ruling in C0 with bodies kept in the experiments file. The list must add `e15`, `v01` and the five `ResyncSend` lines of `conformance/tests/m2_constants.rs`, must keep `session_proposes_on_the_33rd_frame_and_the_peer_reads_it`, and must be re-derived on P0's merged tree including `conformance/tests`. C0's write list gains those paths. |
| Q-3 | Agree: seal at `load` from M3 on (G8), pacing in `Node::boot`. |
| Q-4 | Agree. |
| Q-5 | Agree. Promotion is idempotent and the core never writes the global table. |
| Q-6 | **Agree.** `HaltCause::Ruled(RuledFailure::{R05, R06})` keeps `m2-failure-ids-equal-table` true to §13. Moving the two into `FailureId` is a rename when revision 7 adds the rows. Drop the alias `FailureIdOrRuling`, which adds a second name for one type. With B2, `HaltedBy` is the only halt signal of the halting call. |
| Q-7 | **Agree, with conditions.** It adds no crate, `conformance/` is its own workspace so the feature does not unify into `make verify`'s builds, and without hooks R7-26 (ii) and R7-16's third key are untestable. Conditions: N27 (doc comment and `cargo tree` check over every member). The ruling also covers `conformance/Cargo.toml`'s dependency line and F0 Stage A's edits to `conformance/src/spec.rs` and `conformance/tests/spec_reader.rs`, which are protected paths (`stages/02_build/loop/protected_paths.txt`: `conformance/**`, `**/Cargo.toml`). If N5's heap scan is adopted, it also needs an `unsafe` exception for the new heap-scan file. |
| Q-8 | Accept, with N1's corrected numbers (102 bytes over in all; total within by 1,643). List it as §8 errata. |
| Q-9 | Accept the reading (line 590: the retained chain's stored entries count toward the 64; line 588's eviction runs across both). Note that it changes eviction in `skipped.rs` next to the owner's open R7-09 question (`e16` stays ignored), so the M4 oracle reviewer must check that no unit decides R7-09 by accident. |
| Q-10 | Agree. The hot byte is authoritative, the table is a mirror, and a disagreement resolves to halted. |
| Q-11 | Accept 4 blocks provisionally, as the M4 oracle reviewer's check. |
| Q-12 | Agree. |
| Q-13 | **Change (B3).** Wait for the store's rulings round (`fix/m1-store-rulings`: 1babaad, R7-38, R7-39, the three "needs API" units) to pass its implementation review, and merge that branch, not `fix/m1-store`. `Session::load` handles S-04 and `Unavailable` per session (R7-38). Correct the stale SHA: `fix/m2-message-chain`'s tip is 70389a1, and it is already merged into the takeover branch. |
| Q-14 | **Accept.** Each moved unit keeps its ruling-given id, and its `rules.tsv` reference column names the ruling and the Part it came from, so the Stage C reviewers can check every Part 3, 4 and 5 unit across the four checklists. `scripts/gen_checklist.py --rules` takes any id, and the test name is the id with non-alphanumerics mapped to `_`, which works for `m3-*` ids inside `conformance/tests/m4.rs`. |
| Q-15 | Agree. `.gitignore` already contains `stages/*/output/*/private/`, which covers the saved page (checked with `git check-ignore`). |
| Q-16 | Agree with two commits (checked above), once B1 makes the body survive a failed emission commit. |
| Q-17 | Agree, with N21 (the confirmation belongs in M3 Stage D and E, not Stage B). |

## Other checks the brief asked for, with no finding

- **Parallel ownership (5.2).** M5a's paths (`braid/{sender,receiver,transport}.rs`) are disjoint from M4 D's. F0 D, M3 D, M4 D and M5b D share `session/*`, `chain.rs`, `chain/recv.rs` and `skipped.rs`, but they run strictly one after another (5.1 rows 10, 11, 13, 16). M5a runs beside M4 D only. The three oracle authors write only their own `conformance/tests/<m>` paths, and `conformance/src/spec.rs` changes only through F0 or the controller.
- **The full-skeleton freeze.** It holds for M3 to M5 provided B2, B9 and N4 are applied before the freeze. The interfaces Task 15 needs (`tags`, `view`, `Released`, `Notice`, `load` per session) are present.
- **The freeze command.** `shasum -a 256 $(cat oracle_files.txt)`, a commit with explicit paths, and the SHA recorded as `ORACLE_<m>` are concrete. Freezing "on top of the landed predecessor" keeps `ORACLE_<m>..<tip>` exact.
- **The C0 gate.** `scripts/gen_checklist.py` reads `FAILURE_SELECT` for the milestone check and uses `STATE_TABLES.get(milestone, [])`, so adding `"f0": []` alone makes `f0` valid with an empty table section, as the C0 gate expects. `m4` still emits 25.
- **Order-of-operations assumptions in `model/README.md`.** The model abstracts power-loss commit ordering and resync (lines 416 to 419, 460 to 462), and `healing_queue.pv` models the oldest-first, confirmed-only pop that 1.7's "ratchet first, Braid after" preserves. Nothing in the plan's order contradicts a modelled step.

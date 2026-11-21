# Re-review of the rebuild plan, Revision 2

Reviewer: the independent reviewer who wrote `stages/03_verify/output/rebuild_plan_review.md`. Deep tier, 2026-11-21. This is a scoped re-check of `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` Revision 2 (commit b46839d, branch `work/phase1-rebuild`). It does not repeat the full review. It was a read-only review; this file is its only output. "Line N" means line N of `docs/spec/cairn-wire-v0.3.md`.

## Verdict

**ADOPT WITH CHANGES.** Work may start from Revision 2 once the store's rulings round is merged (row 1, P0). One change must land before F0 Stage C freezes the types: C1, the LIMIT level. It does not block F0 Stage A. Three further text fixes do not block anything.

## 1. B1 to B9

| Id | Resolved? | Where |
|---|---|---|
| B1 | Yes. The body is released after a failed emission commit (1.5, 1.7 receive step 12). The receipt half is in F0. The emission half is `m3-failed-emission-commit-still-delivers-body`, with M3 mutation (23). | 1.5, 4.1, 4.2 |
| B2 | Yes. Return rule D-15: notices only inside `Ok`; `HaltedBy(HaltCause)` and `EpochLimit` added to `CoreError`; `HaltedAtLoad` returned with the session. | 1.5, 1.6.5, 1.10 |
| B3 | Yes. P0 waits for the reviewed and merged rulings round. 1.4a lists the assumed store facts and says how a difference is absorbed. `f0-load-out-of-service-session-is-refused-alone` added. | 1.4a, 5.1 row 1 |
| B4 | Yes. F0 seals no RESYNC (Section 3). The legacy files move in F0 Stage A. | Section 3, 1.6 |
| B5 | Yes. "Consumed" is redefined for block-b, block-b+1, skipped and other-chain entries. | Section 4 conventions, Section 2 Stage A |
| B6 | Yes. After a failed commit, state is compared only after a reboot (one of the two generations). | 1.4a item 3, 1.6.4, F0 units |
| B7 | Yes. The scan text is rewritten against the plan's own signatures. | Section 2, 4.1 |
| B8 | Yes. The C0 list is corrected; D-16 added; `f0-epoch0-send-body-limit` replaces the sender half of `e15` and `v01`. | 1.9, 4.0, 4.1 |
| B9 | Yes. The `ReplyLimiter` is re-laid out in `resync/sender.rs` from F0. M3 owns the R7-24 behaviour and mutation (19). | 1.6, 4.2, Section 8 item 5 |

## 2. Section 8 disagreements

1. **B1, emission half in M3: the architect is right.** F0 has no emission commit: no RESYNC (Section 3), no Braid, and rule (c) belongs to M3. The F0 unit could not reach the case.
2. **`rng` parameter on `load` and `poll`: the architect is right.** `scripts/check_entropy_sites.py` allows exactly one `impl Entropy`, at `crates/cairn-primitives/src/entropy.rs:49` (`impl<E: Entropy> Entropy for CheckedEntropy<E>`). So there is no RNG-free type to name. `Option<&mut CheckedEntropy<E>>` is the least-cost fix.
3. **`load_session` and the poison flag: the architect is right, and my B6 evidence was wrong.** At `origin/fix/m1-store-rulings` (e961113), `crates/cairn-store/src/commit.rs`:
   - `load_session` calls `out_of_service(index)`, which checks only `lost[index]` and `down[index]`;
   - only commits pass through `guard()` (`self.poison`).

   B6's conclusion stands. A residue remains in 1.4a item 3, fixed by C2.
4. **`EpochLimit` rather than `Limit`: the architect is right.** R7-33's LIMIT is refused as `Reject(M10)` and shown "waiting for peer". R7-12's epoch limit is shown "re-pair in person". One name for both would be a trap.
5. **One limiter from F0 on: acceptable.**
   - `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` then passes from Stage B.
   - `resync/sender.rs` is outside F0 D's mutable paths, so gaming check 2 keeps F0 D out of it.
   - M3's units and mutation (19) are unchanged.
6. **`legacy.rs` excluded from the oracle hash: acceptable, with one gap.**
   - F0 D does have to wire these files. The legacy `send` body limit (D-16) lives in `Session::send`, not in `legacy.rs`, so the wiring needs no behaviour change in them.
   - The gap: after F0 lands, nothing mechanical stops an M3 or M4 worker from changing legacy behaviour (making it laxer, for instance) to get a kept M2 test to pass. The only guard is a reader's `git diff -M`, and Section 8 says "Stage E" while 1.6 says "Stage C and E".
   - This is not a route to gaming F0's own units: those use `establish_full` and `send_message`, not legacy code. Fix it with C3.
7. **Heap scan inside `m2_heap_scan.rs`: the architect is right.** A global allocator applies per test binary, so a new target would need a second `unsafe` exception. Q-18 authorises the added test, and it sits in the F0 and M3 gates.
8. **R-0x rows in M4b: the placement is right, but the stated reason is wrong for R-04.** R-04 is not a halt (line 1039: "Do not propose; send DATA instead; show error | None"). `m4-s13-r-04` belongs in M4b because it asserts a released DATA frame and a notice, which go through the session. Fix the wording with C4.

## 3. R7-37 semantics

Items 1 to 4 and 6 of 1.5 "The cap and LIMIT as levels", the type comments of 1.6.4, and the M3 and M4 unit texts agree with the R7-37 review's interface freeze points 1 to 4. They also agree with its six unit texts (`m3-capped-send-refused-without-state-change`, `m3-core-holds-no-message-queue` with `m3_refused_body_leaves_no_marker`, `m3-release-is-reported-to-caller` (i) to (vii), `m3-capped-state-reported-at-boot`, `m4-release-by-chain-replacement-is-reported`) and with the retirement of `max_queued`, `QueueFull` and `m7-capped-queue-is-bounded`. The review's freeze point 5 (the LIMIT gap) is where the trouble is.

**The LIMIT gap is closed unsoundly as written (C1).**

1. `SessionView.limit` is defined as "authoritative LIMIT level (R7-33), from the stored position" (1.6.4). That is: the next message entry is in block 2^19 − 1, whatever the ratchet state.
2. 1.5 item 5 says the caller "may offer a message again exactly when `view().capped` and `view().limit` are both false".
3. But R7-33 requires sends at LIMIT in two states (rulings R7-33 "Ruling": "in Turn the SEND that finds LIMIT holding is the proposal ..., in Proposing each SEND repeats it"). The plan's own `m4-s9.2-ratchet-13`, `m4-limit-forces-proposal`, `m4-s9.2-ratchet-20` and `m4-limit-proposer-still-repeats` pin that.

Execution:
1. X is capped, and its next entry is the first entry of block 2^19 − 1 in Turn. Both levels are true.
2. The user's message is refused with `Err(Capped)` and held.
3. Y's RESYNC raises A. The call carries `CapReleased`, and `capped` becomes false.
4. `limit` stays true, so a caller that obeys item 5 never offers the message again.
5. So X never sends the proposal and never leaves LIMIT. Nothing else seals the proposal: `poll` seals only RESYNCs, and `on_slot` seals only Braid chunks, which are refused at LIMIT.
6. Y is in Wait, so Y never proposes either. Nothing comes back to X, so X's sending direction is dead for good.

The same happens:
- at Proposing/LIMIT when the first DATA_RK was lost: the repeats never go out;
- for any caller that reads "may offer exactly when ... both false" as covering new messages too (the holder's in-order duty then blocks every later message).

LIMIT is unreachable in practice, so this is not a field risk. It is a frozen contract, though, and it contradicts R7-33 at the moment it applies.

## 4. M4 and M5 splits, ownership and order (5.1, 5.2)

The rows allowed to run at once write disjoint paths:
- 11 (M3: `resync/*`, `session/*`) with 13a (M4a: `ratchet/machine.rs`);
- 13a with 15 (M5a: `braid/{sender,receiver,transport}.rs`);
- 13b (M4b: `session/*`, `session.rs`) with 15.

`session/{send,receive,compose}.rs` is shared by M3, M4b and M5b, which run strictly in sequence (11, then 13b, then 16). Each later oracle is frozen on a landed base, and the `ORACLE_m4b` and `ORACLE_m5b` merges re-check the existing `oracle.sha256` unchanged. The dependencies are in a correct order. Part a's gaming check 8 reports the other part's units as `not-implemented` rather than failing them. That holds only while those units print `NotImplemented`, which `scripts/conformance_done.py` `_classify` requires. M4b and M5b units go through `Session` paths that return `NotImplemented` until their part lands, so it holds. **No conflict found.**

## 5. Spot-checks of non-blocking findings

| Id | Applied correctly? |
|---|---|
| N5 | Yes. `Staged` carries encoded zeroizing records and a typed `StateDelta`; the outcomes carry only new secrets; `f0_staged_path_leaves_no_secret` added (1.5, 1.6.2). |
| N14 | Yes. Check 7 uses `-W` for the two restriction lints and fails only on lines under the milestone's mutable paths; check 4 is scoped to `crates/*/src`, and new `tests/` files may use `std` (Section 2, checks 4 and 7). |
| N16 | Yes. Check 1 also runs `shasum -c` on every landed earlier milestone's `oracle.sha256`; `checklist.json` is not in `oracle_files.txt`, and check 1b covers its frozen keys. |
| N18 | Yes. M4 is split into 4a (37) and 4b (51); F0 has a mandatory checkpoint after the codec and pin units, with the controller deciding the continuation (Section 2 Stage D). |
| N25 | Yes. 20 minutes per target and 60 for `conformance-done`, measured at B, D and E; an overrun stops the stage for the controller; the manifest profile change is the controller's. |

## 6. Unit counts

Recounted bullet by bullet. Multi-id bullets and ids followed by a parenthesis were counted by hand.

| Milestone | Plan | Recount | Duplicates |
|---|---|---|---|
| F0 | 40 | 40 | none |
| M3 | 69 | 69 | none |
| M4 | 88 (37 + 51) | 88 (M4a list of 37 at line 1099; 51 in M4b) | none |
| M5 | 112 (80 + 32) | 112 (sender rows 20, receiver rows 25, machine and transport 35: M5a 80; §13 rows 13, session rules 19: M5b 32) | none |
| All | 309 | 309 | no id appears twice across 4.1 to 4.4 |

If C1 adds the unit it proposes, M4b becomes 52 and the total 310.

## Changes

**C1 (blocking before F0 Stage C freezes the types; not blocking for F0 Stage A). Make `limit` mean "a send would now be refused for LIMIT".**

In 1.6.4, replace the `limit` comment with:

> `pub limit: bool,    // authoritative LIMIT refusal level (R7-33), from stored state: true iff a SEND now would be refused for LIMIT, that is, the next message entry is at or past block 2^19 - 1 and either the ratchet is Wait, or no entry of block 2^19 - 1 remains; false in Turn and in Proposing while entries of that block remain, where a SEND is the proposal or repeats it`

In 1.5 item 5, after "it may offer a message again exactly when `view().capped` and `view().limit` are both false", add:

> "(`limit` is false in Turn and in Proposing at LIMIT while entries remain, because there the offered SEND is the proposal or its repeat, R7-33; a refusal on such an offer, `Err(Reject(M10))` once the last entry is used or `Err(EpochLimit)`, keeps the message held)"

Add to M4b:

> `m4-limit-level-allows-proposal-sends`: X capped at the first entry of block 2^19 - 1 in Turn, a body refused with `Err(Capped)`; Y's RESYNC releases the cap (`CapReleased`); `view().capped` and `view().limit` are both false; the held body offered again is sent as the DATA_RK proposal; in Proposing at LIMIT `view().limit` stays false while entries remain, each send repeats the DATA_RK, and after the last entry is used `view().limit` is true and the next send is `Err(Reject(M10))`.

"At or past" covers a reboot in Proposing/LIMIT. The lease skip of line 589 makes the next entry (2^19, 0), so no entry remains and every send is refused. The M4 oracle author should cover that reboot in `m4-limit-holds-from-stored-position`.

Alternative, if the field must keep its position meaning: leave 1.6.4 as it is and change the rule in item 5 to "may offer again when `view().capped` is false and either `view().limit` is false or `view().ratchet` is Turn or Proposing". This is worse, because every caller has to know R7-33.

**C2 (not blocking).** In 1.4a item 3, replace "Once stopped, every later store operation returns the stopping error until the next boot (R7-23 (b))" with:

> "Once stopped, every later `commit_session` returns the stopping error until the next boot (R7-23 (b)); `load_session` does not check the stop (it refuses only a lost or out-of-service index, Section 8 item 3), and no `Session` function calls it after `load`"

**C3 (not blocking; apply by F0 Stage C).**
- In 1.6 "The legacy move" and Section 8 item 6, make it "checked by `git diff -M` at Stage C and Stage E" in both places.
- Add to Section 2 Stage C: "From the landing of F0, `resync/legacy.rs` and `ratchet/legacy.rs` are listed in `stages/02_build/loop/protected_paths.txt` for M3 and M4. Gaming check 2 for M3 and M4b allows only their deletion (a `D` status in `git diff --name-status`), never a modification."

**C4 (not blocking).** In Section 8 item 8, replace "because each R-0x unit asserts a committed halt (stored halted byte, entry consumed, survives a reboot), which needs the session paths M4b owns" with:

> "because each R-0x unit asserts a committed session effect, which needs the session paths M4b owns: R-01 to R-03 a committed halt (stored halted byte, entry consumed, survives a reboot), and R-04 a released DATA frame carrying `Notice::ShowError(RatchetRngFailed)` (line 1039: not a halt)"

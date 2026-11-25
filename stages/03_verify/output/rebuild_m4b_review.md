# Milestone M4b (the ratchet wired to the session): Stage E independent review

**Verdict: not final (draft checkpoint). Mutation runs, clippy, the full cairn-core run and `make verify` are still open; see "Open".**

Reviewed: branch `m4b/build-kimi` at `fbc9db8`, diff `db3b708..fbc9db8`, against `ORACLE_m4b` = `eea9a14` (10 frozen paths). Date 2026-11-25. No line of `crates/*/src`, of a frozen oracle file or of an existing test was changed by this review. The only file added is `crates/cairn-core/tests/m4b_review.rs`.

Who: one AI session (Claude Opus 5.5) that wrote none of the M4b code or oracle. **No human cryptographer has seen this.** M3 and M4a were reviewed elsewhere and are not redone.

## Source review (by reading, `session.rs`, `session/*`, `chain/recv.rs`, `skipped.rs`, `codec.rs`, `codec/hot.rs`, `ratchet.rs`, `ratchet/machine.rs`)

No defect was found by reading. Points checked:

1. Order of a receipt: table row, erase the entry, advance the epoch, apply, G12, count, one commit, release. A halting receipt erases the entry and stores Halted only.
2. Staged path: the undo holds the hot snapshot, the cold copy, the RAM sync state and `cold_dirty`, and `roll_back` restores all four. Legacy path: RAM may stay ahead of a failed store (its ruling; the store is stopped on medium errors).
3. Retention (R7-07): reset on advance, at most one retained and the chains within cs-1..cs+1; skipped rows go with their chain.
4. R9: no panic, unwrap, indexing or unchecked arithmetic added (grep of the diff; clippy is pending). No `==` on `expose()` output added.
5. Not cross-checked by the codec, and so a note only: skipped rows' epochs, `proposed.epoch == cs + 1`. F0's scope.
6. Pre-existing and out of scope: `ratchet/machine.rs` stack copies of keys are not wiped (class of M2-F5 rest); a store already stopped makes `commit_and_release` return `Store(e)` without `ram_halt` for a halting receipt, which is safe because the store refuses.

## Experiments (own, `crates/cairn-core/tests/m4b_review.rs`, all pass at `fbc9db8`)

- Refusals that wrote nothing (a medium that refuses one key-slot program): proposal, acceptance, switch and halting commit leave RAM, store, tags and view unchanged; the retry works; no cold write is left owed; the boot RESYNC stays owed.
- A halt in the look-ahead block (1, i) of the ahead chain, at every power-loss point, plain and torn: Halted or held, never delivered, no tag after reload.
- A drop (M-06) in that block: the chain stays usable, its block moves, the epoch does not; a source mismatch (M-05) does not switch.
- Ten steps, three absorbing: 30 cold programs at the proposal, acceptance and switch only, none elsewhere; superseded secrets absent from both plaintexts after each.
- 24 seeded two-party conversations of 700 moves with loss, reordering, duplication, reboots, power loss, refused commits and an absent random source (450 steps, 326 faults, 487 refusals, 22 RNG-less sends, 22,990 bodies): no entry seals two frames, nothing delivered twice or from nowhere, nothing honest halts, an error changes nothing, RAM equals store after a commit, erased secrets stay erased, both directions live after the loss ends.

## Open (draft)

- Mutations O34 to O56 (13) not yet reported; `m4b_review` runs of them in progress.
- Clippy (gaming check 7), full cairn-core run, `make verify`: not run.

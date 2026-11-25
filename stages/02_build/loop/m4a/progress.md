# M4a (classical ratchet, the pure machine, §9): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.6.2, 1.7, Section 2 A and B, 4.3 "Split" and "M4a units").
Branch `oracle/m3-m4a`, cut from `origin/f0/build` at `edc4d7d22b36ce319799c3dd980e7945d4ad2e93` (F0 Stage D on `ORACLE_f0` = `e58c717`); that commit is the checklist baseline.
Specification read: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` (lines 701, 706 to 727, 735 to 757, 560, 1031 to 1039).
No existing test, `tests/vectors/` file, frozen spec, `conformance/src/` file or `crates/` file is edited. This oracle adds files only.

## Stage A: what was written

- 37 units, exactly the "M4a units" of 4.3: the 21 `m4-s9.2-ratchet-NN` rows (ids from the generator, lines 735 to 755) and 16 rule units. `conformance/tests/m4a.rs` holds one-line wrappers; the bodies are in `conformance/tests/m4a/{rows,rules,limit}.rs`, fixtures in `m4a/support.rs`.
- Every unit is machine level: it calls `cairn_core::ratchet::on_event` (and `turn_holder` in `m4-turn-by-parity`) and never `Session`. Where a 4.3 line names a session result, the test asserts the `RatchetEffect` or `RatchetOutcome` field (`Refuse(WaitingForPeer)` for `Err(Reject(M10))`, `Refuse(RePairInPerson)` for `Err(EpochLimit)`, `Halt(cause)` for `HaltedBy(cause)`, `ShowError(RatchetRngFailed)` for the R-04 notice).
- Expected values are the test's own: `S_(c+1)` from `cairn_core::combine` with the label, suite byte and component names parsed from the §9.1 block (lines 706 to 711) and checked against the §3 registry (`spec::labels`); the five epoch values from HKDF-Expand with the labels of lines 714 to 718; dh from `cairn_primitives::x25519` on the peer's side (the test holds the peer's secret), so a proposal is checked without knowing the drawn `x_(c+1)`. The cadence count 32 is parsed from line 725; the turn parity from line 701 (`holder(c)` checks the sentence, then computes `c % 2`). `u32::MAX` is 2^32 - 1 (R7-12, line 696: c is a u32). The all-zero-output X25519 points are not a list from memory: `support::zero_dh_points` asserts its premise (`x25519::dh` refuses them as all zero) before use.
- Inputs are arbitrary (`marker32`, seeded `Counted` entropy, `keypair`), not vectors. Entropy draws are counted, so "nothing drawn" is checked in every row except Turn/SEND with the cadence met.
- `rules.tsv` (16 rule units), `checklist.json` (37 units), `oracle_files.txt`.

Checklist commands (run from the repository root; the post-processing script lives in the session scratchpad and is not committed):

```sh
python3.11 scripts/gen_checklist.py m4 --baseline edc4d7d22b36ce319799c3dd980e7945d4ad2e93 \
  --rules stages/02_build/loop/m4a/rules.tsv > "$SCRATCH/m4.json"
python3.11 -I "$SCRATCH/to_m4a.py" "$SCRATCH/m4.json" > stages/02_build/loop/m4a/checklist.json
```

`to_m4a.py` loads the JSON, drops the four units whose id starts `m4-s13-r-` (M4b, session level), sets `"milestone": "m4a"`, asserts every dependency id is present and that 37 units remain, and prints with `indent=2, sort_keys=True`, the generator's own format. `scripts/loop_state.py`'s `load_checklist` accepts the result (milestone `m4a`, 37 units).

## Deviations from the plan, and why

1. Target `conformance/tests/m4a.rs` and bodies in `conformance/tests/m4a/` (plan 4.3: `m4.rs` and `m4/{rows,rules,limit}.rs`), and state in `stages/02_build/loop/m4a/` (plan: one M4 checklist). `scripts/conformance_done.py` requires a checklist's `milestone` to equal its folder and runs `--test <milestone>`, so the M4a folder needs the `m4a` target. M4b's oracle writes `m4.rs` and `m4/` with the other 52 units; the two checklists together are the 89 of 4.3.
2. `scripts/gen_checklist.py` accepts `m4`, not `m4a`; the checklist is the generator's `m4` output post-processed (above). No script was changed.
3. The four §13 R- units of the generator (`m4-s13-r-01` to `-04`) are not in this checklist: they are session-level (Halted survives a reboot, `Notice::ShowError`) and are M4b's. Their machine half is covered here by rows 04, 05, 11, 12, 19 (R-01 to R-03) and `m4-r04-emits-show-error`.
4. Extra checks beyond the 4.3 lines, each fail-closed and each a ruling below: an event under an epoch without a row is `Reject(M03)` (rows 02, 09, 15); guard order R-02 before R-03 (row 04); R-06 before R-02 and R-03 (`m4-epoch-limit-proposal-halts`); a stored state on the wrong turn parity is `Reject(S02)` (`m4-turn-by-parity`); Halted is `Err(Halted)` for every event (row 21); at c = 2^32 - 1 LIMIT refuses with "re-pair in person" without the R-04 error (`m4-limit-turn-rng-failed-sends-nothing`).

## Oracle assumptions (for the reviewer)

- `RatchetCold` as the tests build it: Wait at cs = c holds `own = x_c` (its last proposal, or `x_0` for R at c = 0) and no `peer_x`; Turn at c holds `peer_x = X_c` with its absorb (I at c = 0 holds `X_0`) and no `own`; Proposing at c holds `own = x_(c+1)`, `rk = RK_(c+1)` and `peer_x = X_c`. `rk` is the RK of the newest computed epoch (1.6.2).
- The proposer's `x_(c+1)` and `X_(c+1)` are read from the outcome (`own: Some(Some(_))`, `SendProposal { x }`); the test checks `public_key(x) == X` and recomputes `S_(c+1)` from the peer's `x_c`.
- `Proposing/RX_P(c+1)` (row 16) may emit an intermediate `Switched { cs: c + 1 }`; the last `Switched` must be c + 2, and `outcome.cs == Some(c + 2)`.
- LIMIT is `ctx.limit` with entries remaining. "No entry remains" is not visible to the machine; it is the session's `resync::gate` (`Spent`), tested in M4b (`m4-limit-holds-from-stored-position`, `m4-limit-level-allows-proposal-sends`).
- Effects are compared as a multiset (`assert_kinds_set`) except where a row allows exactly one effect.
- `m4-turn-by-parity` drives two machines through four steps with the test's own `apply` (test code that moves each outcome field into the next `RatchetCold`, and pops the queue when `pop` is set).
- For Stage D: `f0-machines-are-pure` (`conformance/tests/f0/scan.rs`) scans `ratchet/machine.rs`; the machine draws only from the `rng` argument and never calls `CheckedEntropy::new`.

## Rulings (owner-delegated, reversible; to be copied into `decisions.md`)

1. **A halt is an `Ok` outcome.** A halting row returns `Ok(RatchetOutcome)` whose only effect is `Halt(cause)`. Every change field is `None` and `pop` is false: no `Deliver`, `Stepped`, `Switched` or `Popped`, and no state change (`state` stays `None`; Halted is the session's hot flag, R7-26). Why: plan 1.7 step 5 reads `Halt` as an effect, and an outcome that carries nothing else cannot leak a half-applied step. Reversal: return `Err(HaltedBy(cause))` from the machine.
2. **Fields left unchanged are `None`.** This follows the frozen doc of `RatchetOutcome`. A row that "stays" in its state returns `state: None`, not `Some(current)`. Why: one encoding of "no change" keeps the session's apply step auditable. Reversal: accept `Some(current)`.
3. **An accepted frame carries exactly one `Deliver`.** This holds for RX_D, accepted RX_P and the echo rows; the session decides per frame type what it delivers. Why: one signal per accepted frame; a halting or refused event never carries it. Reversal: `Deliver` only for frames with a body.
4. **`Popped { braid_epoch }` is present if and only if `pop` is true, on both sides.** It names the oldest queued key's epoch. Why: one source of truth for the pop and its epoch. Reversal: emit `Popped` on the acceptor only.
5. **Acceptance switches.** Wait/RX_P with guards passing emits `Switched { cs: c + 1 }` and `cs: Some(c + 1)`, because the acceptor's sending chain is replaced (line 737; R7-37 release R2 (i)). A SEND never switches (N11).
6. **The RNG test has failed** when `ctx.rng_ok` is false, or `rng` is `None`, or the checked source refuses the draw. Each case gives R-04: `SendData` plus `ShowError(RatchetRngFailed)` and no change. With `rng_ok` false nothing is drawn. Why: fail closed when the two signals disagree. Reversal: trust `rng_ok` alone.
7. **LIMIT in Turn.** When the RNG test has failed, Turn at LIMIT returns only `ShowError(RatchetRngFailed)` (R7-33 re-review). At c = 2^32 - 1, Turn at LIMIT returns `Refuse(RePairInPerson)` and no RNG error, because no proposal is due there (R7-12). Proposing at LIMIT repeats `SendProposal`; Wait at LIMIT returns `Refuse(WaitingForPeer)`.
8. **An event under an epoch that has no row of the state returns `Err(Reject(M03))`.** These epochs are: Wait and Turn at c + 1 or below c - 1, Proposing at c + 2 or below c - 1, any c - 1 at c = 0, and any c + 1 at c = 2^32 - 1. Why: line 757 says such frames have no tags. The machine refuses rather than guesses, and the arithmetic cannot wrap. Reversal: a halt (R-01).
9. **Guard order.** R-06 (c = 2^32 - 1) is checked first (R7-12: "before any other effect of the row"), then R-02 (a = 1 with an empty queue), then R-03 (all-zero dh), in the order of line 737. Why: a deterministic cause, and no dh is computed at the epoch limit. Reversal: report any failing guard.
10. **A Halted `RatchetCold.state` returns `Err(CoreError::Halted)` for every event, before any other check.** Why: row 21, and nothing is drawn or computed for a halted session. Reversal: none advised.
11. **A stored state on the wrong turn parity is impossible and returns `Err(Reject(S02))`.** That is Turn or Proposing with `role != turn_holder(cs)`, or Wait with `role == turn_holder(cs)`. It is checked after the Halted check and before any row. Why: line 701 fixes the turn, so such a state can only come from a damaged or forged record. Fail closed (S-02, R9). Reversal: trust the stored state.

**Stage C note on ruling 11 (2026-11-23, confirmed by the review).** The codec must also refuse a record on the wrong turn parity, at decode, with `Reject(S02)` (S-02: "a record opens but its contents fail to parse"). Today's `cross_check` in `crates/cairn-core/src/codec.rs` checks the sending epoch, the proposed chain and the receive-chain epochs, but not the turn parity. This is for M4b, which owns the codec's ratchet checks: one more cross-record check, and a session-level unit that shows such a record is refused at `decode_state` and at `load` (the session is lost, S-02, nothing delivered). The M4a machine check stays as a second line of defence for a `RatchetCold` built in RAM.

## M4b tracking list (Stage C review of 2026-11-23)

M4b's oracle writes `conformance/tests/m4.rs` and `m4/`, with its own checklist in `stages/02_build/loop/m4/`. These units are owed there; none of them is in the M3 or M4a checklists.

(2026-11-23: the M4b oracle uses `conformance/tests/m4b.rs`, `m4b/` and `stages/02_build/loop/m4b/` instead, for the same reason as deviation 1 here. Every item of this list is covered there; see its `progress.md`, "Stage A".)

**A. The 12 rulings Part 3 units moved to M4** (plan 4.2 "Moved to M4", Q-14). They need a classical step. Each keeps its id, and its `rules.tsv` spec column names its ruling and "rulings Part 3, moved to M4":
1. `m3-cap-liveness-across-step`
2. `m3-reply-fresh-when-last-report-is-another-epoch`
3. `m3-resync-sealed-under-named-epoch`
4. `m3-window-per-live-chain`
5. `m3-retained-chain-has-no-resync-window`
6. `m3-no-boot-resync-after-chain-replaced`
7. `m3-a-resets-with-sending-epoch`
8. `m3-epoch-change-before-ack-fields`
9. `m3-rule-c-watches-acknowledged-chain`
10. `m3-rule-c-with-ahead-chain-held`
11. `m3-rule-g-fires-on-older-ack-epoch`
12. `m3-new-epoch-loss-is-bounded`

Also from Part 3 (Q-14): `m4-rsk-erased-with-chain`.

**B. Case (vii) of `m3-release-is-reported-to-caller`.** "A frame that halts: no `CapReleased`". It is not reachable with `establish` sessions in M3 (`stages/02_build/loop/m3/progress.md`, "Parked for the owner"). M4b writes it as a frame that halts through R-0x, on a capped session that the frame would otherwise release, with the same assertion: no `CapReleased`, nothing delivered, and the halt committed first. If M4b cannot reach it, the unit goes to M5 (B-0x).

**C. The rulings Part 4 units for M4b** (session level; not in M4a's checklist):
- Receive chains: `m4-at-most-three-receive-chains`, `m4-receive-chains-within-cs-minus-1-to-plus-1`.
- Cadence: `m4-cadence-a`, `m4-cadence-a-ignores-resync`, `m4-cadence-count-in-hot-record-zero-at-epoch-change`.
- Halt: `m4-halt-survives-reboot`, `m4-halting-frame-not-delivered-after-reboot`.
- LIMIT at session level: `m4-limit-holds-from-stored-position`, `m4-limit-refuses-data-chunk-ack`.
- Retention: `m4-retained-entries-count-toward-skipped-cap`, `m4-retention-across-epochs`, `m4-retention-count-starts-with-first-frame-and-is-stored`, `m4-retention-ends-at-64-or-next-step`.

The other Part 4 ids are not M4b's. The machine units are in M4a (`m4-epoch-limit-*`, `m4-limit-forces-proposal`, `m4-limit-proposer-still-repeats`, `m4-limit-turn-rng-failed-sends-nothing`, `m4-limit-wait-refuses`, `m4-no-overflow-on-epoch-u32-max`, `m4-r04-emits-show-error`). `m5-due-rng-failed-shows-error` and `m5-slot-rng-failed-shows-error` are in M5. The `m7-*` halt units are tested at session level by F0's halt units, and their ids stay with Task 15 (Q-14).

**D. Also owed in M4b** (plan 4.3, not Part 4): the four §13 R- table units `m4-s13-r-01` to `-04` (Deviations, item 3); the session-level S-02 unit for a wrong-turn-parity record (above); and the rest of 4.3's session units, which the M4b oracle takes from 4.3 directly.

## Existing tests retired or adjusted

None. M4a fills only `ratchet/machine.rs` (`on_event`, `turn_holder`). No existing test calls `ratchet::on_event` or `turn_holder`, or relies on their placeholders: a search of `crates/cairn-core/tests/*.rs` and `conformance/tests/**` finds only `pairing_e2e.rs`'s unrelated `PairMachine::on_event`, and `f0/scan.rs`, which names `ratchet.rs`'s `on_event` only to check that it takes state by shared reference. That property is unchanged. `kept_derivations.rs` uses only the legacy `Ratchet` through `Session`, which M4b deletes.

## Stage B results (2026-11-23)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m4a --no-fail-fast`: 0 passed, 37 failed. `-- --list` prints 37 tests, equal to the checklist. `make conformance-list MILESTONE=m4a`: pass 0, not-implemented 37, fail 0, missing 0. Wall time: `make conformance MILESTONE=m4a` 0.97 s with the target built (the test binary itself 0.01 s). The build compiles with no warnings, and clippy reports nothing in `tests/m4a`.

The test premises were checked once before this table, with a temporary test that is no longer in the file. They hold: the cadence parse gives 32; the five Expand lines and three components parse; both zero-output points are refused by `x25519::dh` for every fixture secret; `own_step` equals the kept `step` and `five` equals `epoch_keys`; `CheckedEntropy<Stuck>` refuses `x25519::keygen`.

Every unit stops at its first `on_event` call with `NotImplemented`; the first failure line of each is in the table.

| Unit | Result | First failure line |
|---|---|---|
| m4-s9.2-ratchet-01 | not-implemented | `Wait c=0 frames=0 oldest confirmed=false: NotImplemented` |
| m4-s9.2-ratchet-02 | not-implemented | `Wait c=6 RX_D(6): NotImplemented` |
| m4-s9.2-ratchet-03 | not-implemented | `Wait c=0 RX_P(c, X, false): NotImplemented` |
| m4-s9.2-ratchet-04 | not-implemented | `Wait c=0 RX_P(c, X, 1), empty queue: NotImplemented` |
| m4-s9.2-ratchet-05 | not-implemented | `Wait c=6 RX_P(c-1, X, false): NotImplemented` |
| m4-s9.2-ratchet-06 | not-implemented | `Wait c=0 LIMIT frames=0: NotImplemented` |
| m4-s9.2-ratchet-07 | not-implemented | `Turn c=0 frames=0 queued=false: NotImplemented` |
| m4-s9.2-ratchet-08 | not-implemented | `Turn c=0 cadence (a): NotImplemented` |
| m4-s9.2-ratchet-09 | not-implemented | `Turn c=6 RX_D(6): NotImplemented` |
| m4-s9.2-ratchet-10 | not-implemented | `Turn c=6 echo RX_P(c-1, X_c, false): NotImplemented` |
| m4-s9.2-ratchet-11 | not-implemented | `Turn c=6 RX_P(c-1) other X, stored absorb false: NotImplemented` |
| m4-s9.2-ratchet-12 | not-implemented | `Turn c=0 RX_P(c, X, false): NotImplemented` |
| m4-s9.2-ratchet-13 | not-implemented | `Turn c=0 LIMIT, cadence not met: NotImplemented` |
| m4-s9.2-ratchet-14 | not-implemented | `Proposing c=0 absorb=false frames=0: NotImplemented` |
| m4-s9.2-ratchet-15 | not-implemented | `Proposing c=0 RX_D(c+1): NotImplemented` |
| m4-s9.2-ratchet-16 | not-implemented | `Proposing c=0 RX_P(c+1, X, false): NotImplemented` |
| m4-s9.2-ratchet-17 | not-implemented | `Proposing c=6 RX_D(6): NotImplemented` |
| m4-s9.2-ratchet-18 | not-implemented | `Proposing c=6 echo RX_P(c-1, X_c, false): NotImplemented` |
| m4-s9.2-ratchet-19 | not-implemented | `Proposing c=6 RX_P(c) with the stored X, stored absorb false: NotImplemented` |
| m4-s9.2-ratchet-20 | not-implemented | `Proposing c=0 LIMIT absorb=false: NotImplemented` |
| m4-s9.2-ratchet-21 | not-implemented | `Halted Send RatchetCtx { .. }: NotImplemented` (the `err` helper refuses `NotImplemented` as the expected error) |
| m4-step-context-and-components | not-implemented | `receiver c=0xa0b0c0d absorb=false: NotImplemented` |
| m4-turn-by-parity | not-implemented | `step 1: waiting party SEND: NotImplemented` (the `turn_holder` placeholder, always `Role::I`, would fail the parity grid next) |
| m4-zero-dh-rejects | not-implemented | `Wait c=0 zero X absorb=false: NotImplemented` |
| m4-absorb-oldest-only-when-confirmed | not-implemented | `second confirmed only: NotImplemented` |
| m4-pops-at-same-step-both-sides | not-implemented | `proposal: NotImplemented` |
| m4-cadence-b | not-implemented | `c=0 frames=0 oldest confirmed: NotImplemented` |
| m4-proposal-repeats-until-answered | not-implemented | `first proposal: NotImplemented` |
| m4-limit-forces-proposal | not-implemented | `Turn c=0 LIMIT frames=0 queue=0: NotImplemented` |
| m4-epoch-limit-no-proposal | not-implemented | `Turn c=2^32-1 frames=32 oldest confirmed=false: NotImplemented` |
| m4-epoch-limit-proposal-halts | not-implemented | `Wait c=2^32-1 RX_P absorb=false queued=false: NotImplemented` |
| m4-no-overflow-on-epoch-u32-max | not-implemented | `Turn c=2^32-1 SEND: NotImplemented` |
| m4-r04-emits-show-error | not-implemented | `c=0 cadence (a), rng_ok false, no source: NotImplemented` |
| m4-limit-proposer-still-repeats | not-implemented | `Proposing c=0 LIMIT absorb=false send 0: NotImplemented` |
| m4-limit-wait-refuses | not-implemented | `Wait c=0 LIMIT frames=0 queued=false rng_ok=true: NotImplemented` |
| m4-limit-turn-rng-failed-sends-nothing | not-implemented | `Turn c=0 LIMIT frames=0 rng_ok false: NotImplemented` |
| m4-send-never-switches | not-implemented | `Wait c=0 queue=0 limit=false frames=0 rng_ok=false: NotImplemented` |

## Freeze

**`ORACLE_m4a` = `730e306`** (`730e3062d148718c396363d2c428289d324ca8a8`, "oracle(f0, m3, m4a): frozen after review", 2026-11-23, on `oracle/m3-m4a`), after the Stage C review (FREEZE AFTER FIXES) and its fixes in `4d69432`. `oracle.sha256` holds the 6 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/m4a/oracle.sha256` must pass at every later tip. The same commit re-froze F0 (`ORACLE_f0` = `730e306`, `stages/02_build/loop/f0/progress.md`); M4a Stage D starts from it.

**Re-freeze after merging `main`** (PR #28, `72d08c2`, which carries F0's `ORACLE_f0` = `7bd81dc`). **`ORACLE_m4a` = `9f05b87`** ("oracle(f0, m3, m4a): re-frozen after merging main"), superseding `730e306`. No M4a file changed; the hashes are the same. `oracle.sha256` holds the 6 paths of `oracle_files.txt` and checks clean. `ORACLE_f0` moves to the same commit; the reconciliation is in `stages/02_build/loop/f0/progress.md`.

## Stage D (2026-11-23)

Branch `m4a/build`, cut from `origin/oracle/m3-m4a` at `3ce8599` (`ORACLE_m4a` = `9f05b87`). Only `crates/cairn-core/src/ratchet/machine.rs` changed: `on_event` and `turn_holder` are filled, and the `AbsorbQueue` methods are unchanged. The file is 399 lines. Shared state is read only by shared reference. Entropy is drawn only from the `rng` argument, and only in Turn/SEND with the cadence met, `ctx.rng_ok` set, and c < 2^32 - 1. Secrets come only from the kept `step` and `epoch_keys`. The cadence count 32 is cited to line 725 with the spec's SHA-256.

Results: `make conformance MILESTONE=m4a` passes 37 of 37, and `make conformance-list MILESTONE=m4a` reports pass 37, not-implemented 0, fail 0, missing 0. `make conformance MILESTONE=f0` passes 47 of 47, and `cargo test -p cairn-core` is green. Clippy with `-D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -W clippy::indexing_slicing -W clippy::arithmetic_side_effects` reports nothing in `machine.rs`, and `cargo clippy -p cairn-core --all-targets -- -D warnings` is clean. The riscv32imac build passes. `oracle.sha256` of f0, m3 and m4a checks clean.

Three open points were ruled and appended to `stages/00_design/output/decisions.md` ("M4a Stage D open points"):
- a stored state missing a field its rows read is `Reject(S02)`;
- Proposing/RX_P(c+1) emits `Switched { c+1 }` first, in table order;
- at c = 2^32 - 1, Turn/SEND without LIMIT shows no RNG error.

Nothing is blocked.

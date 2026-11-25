# Oracle review: M5a (the pure Braid machine, §10 with its §11 transport binding)

Reviewer: Stage C oracle reviewer (separate session, not the author).
Reviewed at branch `oracle/m5a-draft`, tip `bc18473` (oracle commits `e53d597` + `bc18473`), worktree `/Users/bobbymeher/Documents/PQP/.claude/worktrees/kimi-m5a-oracle`.
Files under review (the 7 of `stages/02_build/loop/m5a/oracle_files.txt`): `conformance/tests/m5a.rs`, `conformance/tests/m5a/{machine,receiver_rows,sender_rows,support,transport}.rs`, `stages/02_build/loop/m5a/rules.tsv`; plus `stages/02_build/loop/m5a/checklist.json`, `oracle_files.txt`, `progress.md` and the adjudication record `stages/00_design/output/decisions.md` (2026-11-24).
Authority read in full first: `docs/spec/cairn-wire-v0.3.md` (SHA-256 `24c5da1c…`, verified against the frozen hash; lines 61, 775–936, 950–984, §10.3 tables at 841–892); `stages/00_design/output/revision7_rulings.md` Part 5 (R7-13, R7-15, R7-16, R7-17, R7-18, R7-28, R7-35) and its unit list; `stages/00_design/output/decisions.md` 2026-11-24 (the 14 adjudicated M5a rulings, treated as settled); rebuild plan §1.6.3, §1.6.4, §4.4 (the 80 M5a units) and §2 Stage C.

## Verdict: 1 required fix

The oracle is careful and faithful. Expected values are the test's own throughout: object lengths through `spec::frame_total`, the object-id formula and the ek-sender parity parsed from the frozen lines 829/839 (the line text asserted before the numbers are used), the §10.5 allowance table and §12 payloads through `table_after`, the cadence through `suite_constant("Healing cadence")` (line 61), the last chunk index through `record_bounds::braid_last_index` (line 908), the info strings from PROTOCOL_INFO (line 778, parsed) plus the §3 registry suffixes through the F0 reader `braid_info_suffixes` (line 97). No test asks the machine what it did and compares the machine with itself; the authenticator is probe-compared by MACs because it has no equality, as the F0 pins do. The two baseline-green pins genuinely pin. All 78 non-pin units are red for the right reason. I found no wrong test and none that forces behaviour the spec or rulings forbid.

One adjudicated ruling is pinned by no unit, and the gap is material:

1. **Ruling 10 (counter resets at transitions 5 and 13) is asserted nowhere.** `decisions.md` ruling 10 and `progress.md` ruling 10: "`user_frames`, `allowance_used` and `refill_user_frames` reset to 0 in the outcomes of transitions 5 and 13 (per-epoch counts …). `emit_index` is not reset by the epoch." No unit checks any counter in a transition-5 or transition-13 outcome. The exchange driver reaches both transitions with a live premise it never asserts on: the receiver enters `Epoch::ack_ct2` (transition 13) at `hot.allowance_used == 2` (spent at transition 7 and at the CT2 SLOT of `deliver_ek_and_ack_ct1`), and `deliver_ct2` (transition 5) asserts effects, state, epoch, slots and the committed authenticator but not `o.hot` (`conformance/tests/m5a/support.rs:1384-1465`). A Stage D implementation that carries the per-episode counts across an epoch advance — the plain reading of the frozen spec, which never states the reset — passes all 80 units, and the ruling's named reversal (reset at transition 1 instead) is then indistinguishable either, because `Epoch::transition_1`'s existing "`allowance_used` unchanged by DUE" assertion only sees the stale value. Concretely, unreset counters let a completed epoch's spent allowance or user-frame count pollute the next epoch (healing stalls or over-refuses: R4), exactly the per-epoch semantics the ruling fixes. Required fix: assert the reset where the driver already has the discriminating premise — e.g. in `support.rs` `Epoch::deliver_ct2` and `Epoch::ack_ct2`, `assert!(o.hot.user_frames == 0 && o.hot.allowance_used == 0 && o.hot.refill_user_frames == 0)` (for transition 13 the incoming `allowance_used` is 2, so the assertion bites; driving one user frame into the epoch, or setting `user_frames` on the fixture before the call, pins the `user_frames` half with a nonzero premise too). The author chooses the exact shape; what the freeze needs is that a no-reset and a reset-at-1 implementation both fail some unit. (`emit_index` non-reset needs no pin: the next object always arms at index 0, asserted per arming, so a reset there is unobservable.)

Non-blocking observations (no fix required; recorded for Stage E and the freeze):

- O1. The plan's unit line for `m5-braid-info-strings-match-pinned-text` cites "line 775" for PROTOCOL_INFO; the frozen spec carries it at line 778. The test reads the line by content and cites 778 — correct behaviour; this is citation drift in the plan, not an oracle defect.
- O2. `206` is typed uncommented in `support.rs::default_params` and `transport.rs:458` as a convenient valid chunk payload. It is an arbitrary test parameter (any value in 32..=249 works there), not a spec-derived constant; noting it only because Stage C scans for uncommented numbers.
- O3. The `hot` field of no-change and halt outcomes is not compared to the input hot (`assert_no_change`/`assert_halt` cover state/epoch/auth/slots/effects only), while `progress.md` says "hot is always compared field by field". No unit's plan line requires it and no realistic wrong implementation I can construct survives the other 80 units on this alone; flagging for the Stage E mutation pass (a halt or buffer row that also bumps `allowance_used` would pass today).
- O4. M5-PIN (`make braid-pin`) is still owed by the controller (decisions.md ruling 14); the pinned-text unit passes self-contained on the baseline by recomputing everything from §10.1 and the registry, which is the accepted posture until the saved page lands.

## Run

`cargo test --locked --test m5a --no-fail-fast` (from `conformance/`): **2 passed; 78 failed; 0 ignored**, finished in 0.10 s. Confirmed independently; matches the Stage B record.

`make conformance-list MILESTONE=m5a`: **pass 2, not-implemented 73, fail 5, missing 0**. Confirmed independently; matches the Stage B record.

The 78 red units fail for the right reason (behaviour missing, not the test): 71 stop at their first `braid::on_event` through `support.rs:739` (`Err(NotImplemented)` from the F0 skeleton); the 5 `fail`-classified stop at assertion lines naming the placeholder they exercise:

- `m5-object-id` — `machine.rs:34` `object_id(1, Hdr) (line 829)`
- `m5-due-after-cadence-of-user-frames` — `machine.rs:444` `user frame 1 increments the count`
- `m5-chunk-payload-length-rule` — `transport.rs:250` `payload_len(206, 1) = min(P, max(32, object_len)) (line 975)`
- `m5-reassembler-per-session-max-two` — `transport.rs:358` `the first object opens`
- `m5-transport-never-panics` — `transport.rs:470` `a well-formed chunk of Ct1 is accepted: got C05`

`cargo fmt --check` (root and conformance): clean. `cargo clippy --workspace --all-targets --locked -- -D warnings` (the `make verify` gate line): exits 0; nothing in `tests/m5a*` (the only warnings are pre-existing unused-import notes in the vendored `frodo-kem-rs`, which the gate does not fail). `cargo test --locked --test spec_reader`: 17 passed. `python3.11 scripts/conformance_done.py`: exits 0 (m5a's units are all `pending`; earlier milestones unaffected). The M5a branch diff touches no file under `crates/`, `conformance/src/`, `conformance/Cargo.toml`, or the shared `m2_heap_scan.rs`; the skeleton is untouched.

## The two baseline-green pins

- `m5-b-init-erased-at-init` passes on the baseline and pins kept F0 code. It would fail against a plausible wrong kept `braid::init`, named one: an `init` that stores `B_init` in a cold slot (every slot asserted absent), or starts at epoch 0 (`epoch == 1` asserted for both roles), or builds the authenticator from raw `B_init` as its MAC key (the `same_auth` probe against an independently computed `Authenticator::init(1, B_init)` fails). The memory wipe itself is unobservable here by design (ruling 13; Stage E's `contains` check covers it).
- `m5-braid-info-strings-match-pinned-text` passes on the baseline and pins the kept derivations. It would fail against a plausible wrong kept implementation, named one: an info string or epoch encoding that differs from the pinned Braid text's §2.2/§2.4 constructions — e.g. `hek`/KDF domain built with a different suffix or little-endian epoch — because the test recomputes HKDF-Extract/Expand and HMAC from PROTOCOL_INFO and the registry-parsed suffixes and compares `Authenticator::init`/`kdf_ok`/`updated`/`mac_hdr`/`mac_ct` outputs against them. The four literal suffixes it pins are exactly the four quoted strings of the §3 registry row (line 97), so the typed names and the reader parse cross-check each other.

## Four skeleton rules (Phase 1 plan, Step A rules 1–4)

1. Crate roots hold only attributes/mod lines/re-exports: untouched by this branch (no `crates/` change). Holds.
2. Type-definition files define the compared types with derives and no behaviour: untouched; the tests pattern-match the frozen `BraidState`/`ObjectKind`/`SlotName`/`BraidEffect` and the `BraidCold`/`BraidOutcome` shapes. Holds.
3. Conformance tests call no macro exported by a crate under test and compare through core types or derived implementations: no `#[macro_export]` exists in the workspace crates; the m5a tests use std macros only. Holds.
4. The checklist's `test` field is the bare test name of the layout rule: all 80 match a one-line wrapper in `conformance/tests/m5a.rs` (verified programmatically; 80 wrappers, 80 units). Holds.

## M5a controls

The halt-order controls of M5 fail as required at Stage B: `m5-halt-order-at-transition-5` and `m5-transition-7-with-full-queue-is-none-not-halt` are both classified `not-implemented` (they stop at `NotImplemented`). Their substance matches the rulings — R7-35's B-05 → R-05 → B-04 order is asserted with all three combinations plus the "R-05 before the row guard" case, and the transition-7 "None, never R-05" partition is asserted exactly.

## Rulings Part 5 coverage

Part 5 lists 15 conformance units plus one named-not-to-be-written. Checked against all existing checklists (f0, m3, m4a, m4b, m5a):

- 13 Part 5 units are in the M5a checklist, each exactly once, with its ruling id in the `spec` field: `m5-epoch-wrap-halts`, `m5-epoch-wrap-changes-nothing-else`, `m5-transition-7-only-at-slot`, `m5-header-received-retries-after-rng-failure`, `m5-no-new-epoch-at-queue-length-two`, `m5-due-stays-pending-at-queue-length-two`, `m5-transition-7-waits-at-queue-length-two`, `m5-queue-two-and-rng-failed-shows-no-error`, `m5-halt-order-at-transition-5`, `m5-transition-7-with-full-queue-is-none-not-halt`, `m5-chunk-payload-length-rule`, `m5-late-without-row-is-b01`, `m5-braid-info-strings-match-pinned-text`.
- The two remaining Part 5 units are session-level by plan 4.4 and belong to M5b, whose oracle does not exist yet: `m5-lost-absorbing-proposal-does-not-halt` and `m5-third-key-halts-before-any-change`. They appear in no checklist now; the M5b Stage C review must find each in exactly one checklist (recorded here so it is not lost).
- `m5-halt-order-at-transition-7` is named in the rulings as not to be written and is in no checklist. Correct.
- The two R7-14 units that Q-14 places "in M5" (`m5-due-rng-failed-shows-error`, `m5-slot-rng-failed-shows-error`) are in the M5a checklist. The 13 §13 B-/C- units the generator emits are M5b's per plan 4.4 and are correctly absent here; their machine halves are covered (B-02 by `receiver-03`, B-03 by `receiver-13/18`, B-04 by `sender-15/19`, B-05 by the wrap units; C-0x behaviour by `m5-transport-never-panics`, `m5-chunk-payload-length-rule`, `m5-reassembler-per-session-max-two`).
- No `m5-*` id appears in the f0, m3, m4a or m4b checklists: no duplication.

## Unit table

Conventions: every unit below is machine level (`braid::on_event` / `init` / `due` / `note_user_frame_sent` / `braid::transport` directly, never `Session`). "Wrong impl named" is one plausible wrong implementation the test rejects; where a Stage E mutation (plan 4.4 list) is exactly that impl, its number is given. Rows cite their spec line (841–862 sender, 866–892 receiver) and the test asserts the row's guard, action, effects and next state with unchanged fields as `None`, unchanged slots absent, and `hot` field-by-field where the row spends or arms anything.

### Ek-sending rows (`sender_rows.rs`)

| Unit | Plan line asserted | Spec text cited | Wrong impl named (rejected) |
|---|---|---|---|
| `m5-s10.3-sender-01` | transition 1 at DUE, queue < 2, RNG passing: KeyGen, HDR = header+MacHdr, emission arms at index 0, KeysSampled with dk/hdr/ek (R7-16) | line 843 (+ R7-16 rows) | transition 1 that seals the first HDR chunk in-call (ruling 4) — the DUE outcome must carry no SendChunk |
| `m5-s10.3-sender-02` | DUE, RNG failed: `ShowError(BraidDueRngFailed)`, DUE stays pending | line 844 | an impl that changes state or draws anyway on RNG failure |
| `m5-s10.3-sender-03` | Other (repeated ACK(CT2, e-1) included): `DropB01`; SLOT/DUE do nothing | line 845, line 837 | an impl that buffers C(HDR, e) here (opens a slot) |
| `m5-s10.3-sender-04` | SLOT: next HDR(e) chunk, `allowance_used` + 1 | line 846 | an impl that emits without counting the chunk against the allowance |
| `m5-s10.3-sender-05` | C(CT1, e): transition 2, HDR stops (hdr cleared, `StopEmitting`), EK arms at index 0, HeaderSent | line 847 | an impl that keeps emitting HDR after CT1 arrives (no clear/no StopEmitting) |
| `m5-s10.3-sender-06` | C*(CT1, e): transitions 2+3, ct1 stored, `OweAck` CT1(e), EK arms, Ct1Received | line 848 | an impl that stores ct1 but owes no ACK |
| `m5-s10.3-sender-07` | Other: `DropB01` | line 849 | an impl that runs transition 6 on C*(HDR, e) here |
| `m5-s10.3-sender-08` | SLOT: next EK(e) chunk of the armed index | line 850 | an impl still emitting HDR at HeaderSent (wrong object id) |
| `m5-s10.3-sender-09` | C(CT1, e): buffer only, HeaderSent | line 851 | an impl that owes an ACK for a C chunk |
| `m5-s10.3-sender-10` | C*(CT1, e): transition 3, ct1 stored, `OweAck` CT1(e), Ct1Received, EK continues (nothing cleared) | line 852 | an impl that clears the ek slot at transition 3 |
| `m5-s10.3-sender-11` | Other: `DropB01` | line 853 | an impl that halts on A(CT2, e) here |
| `m5-s10.3-sender-12` | SLOT: next EK(e) chunk | line 854 | an impl emitting CT1 (wrong object id) |
| `m5-s10.3-sender-13` | Late(CT1, e): `OweAck` CT1(e) again, state unchanged, not pushed | line 855, §11 item 2 | an impl that pushes the Late chunk to the reassembler (mutation 8) |
| `m5-s10.3-sender-14` | C(CT2, e): transition 4, buffer, EK stops (ek cleared, `StopEmitting`), EkSentCt1Received; its SLOT sends nothing | line 856, line 862 | an impl that keeps the ek slot after transition 4 |
| `m5-s10.3-sender-15` | C*(CT2, e): transitions 4 then the EkSentCt1Received C* row — NoHeaderReceived on passing VfyCt, halt otherwise | line 857 | an impl that on failing VfyCt keeps the updated authenticator or appends the key (mutation 1) |
| `m5-s10.3-sender-16` | Other: `DropB01` (repeated ACK(CT1, e) included) | line 858 | an impl that re-runs transition 3 on a repeated ACK(CT1, e) |
| `m5-s10.3-sender-17` | C(CT2, e): buffer only | line 859 | an impl that runs transition 5 on a C chunk |
| `m5-s10.3-sender-18` | C*(CT2, e) passing: transition 5 in full — Decaps, K = `KDF_OK(ss, e)`, updated auth kept, `OutputKey{confirmed: true}`, dk cleared, `OweAck` CT2(e), e := e+1, NoHeaderReceived, `EpochAdvanced{reseed: true}` | line 860 | an impl that outputs the key unconfirmed, or keeps dk (mutation 10), or omits `EpochAdvanced` |
| `m5-s10.3-sender-19` | C*(CT2, e) failing: updated authenticator discarded, `Halt(Table(B04))`, no key output | line 861 | an impl that commits the update or outputs the key on VfyCt failure |
| `m5-s10.3-sender-20` | Other and SLOT: `DropB01` for a frame, nothing for SLOT | line 862 | an impl that seals a chunk on SLOT at EkSentCt1Received |

### Ek-receiving rows (`receiver_rows.rs`)

| Unit | Plan line asserted | Spec text cited | Wrong impl named (rejected) |
|---|---|---|---|
| `m5-s10.3-receiver-01` | C(HDR, e): buffer only | line 868 | an impl that stores the partial header |
| `m5-s10.3-receiver-02` | C*(HDR, e) VfyHdr passing: transition 6, header stored, HeaderReceived, no Encaps1, no key (R7-15) | line 869 | an impl running Encaps1 at header completion (mutation 16) |
| `m5-s10.3-receiver-03` | C*(HDR, e) VfyHdr failing: `Halt(Table(B02))`, nothing stored | line 870 | an impl storing the header on MAC failure |
| `m5-s10.3-receiver-04` | Late(CT2, e-1): `OweAck` CT2(e-1) again, unchanged | line 871 | an impl that re-pushes the Late chunk |
| `m5-s10.3-receiver-05` | Other: `DropB01` | line 872 | an impl accepting C(HDR, e-1) as the header |
| `m5-s10.3-receiver-06` | SLOT, queue < 2, RNG passing: transition 7 in full — Encaps1, K = `KDF_OK(ss, e)`, update committed, `OutputKey{confirmed: false}`, first CT1 chunk in-call, allowance + 1, Ct1Sampled (R7-15, R7-16) | line 873 | an impl confirming the key at transition 7 (mutation 11), or not counting the first chunk |
| `m5-s10.3-receiver-07` | SLOT, RNG failed: `ShowError(BraidSlotRngFailed)`, nothing sent, no allowance, HeaderReceived | line 874 | an impl that spends allowance or advances state on RNG failure |
| `m5-s10.3-receiver-08` | Late(CT2, e-1): `OweAck` again, unchanged | line 875 | an impl that changes state on a Late chunk |
| `m5-s10.3-receiver-09` | Other: `DropB01` | line 876 | an impl re-running transition 6 on a repeated C*(HDR, e) |
| `m5-s10.3-receiver-10` | SLOT: next CT1(e) chunk of the armed index (4), allowance + 1 | line 877 | an impl emitting at a wrong index |
| `m5-s10.3-receiver-11` | C(EK, e): buffer only | line 878 | an impl owing an ACK for a C chunk |
| `m5-s10.3-receiver-12` | C*(EK, e) hash equal: transition 10, ek vector stored, EkReceivedCt1Sampled | line 879 | an impl halting on a matching hash |
| `m5-s10.3-receiver-13` | C*(EK, e) hash differing: `Halt(Table(B03))`, nothing stored | line 880 | an impl storing the vector on hash mismatch |
| `m5-s10.3-receiver-14` | A(CT1, e): transition 8, CT1 stops (`StopEmitting`), Ct1Acknowledged, no slot changes | line 881 | an impl that clears the ct1 slot at transition 8 |
| `m5-s10.3-receiver-15` | Other, an HDR chunk included: `DropB01`, never a halt (e16) | line 882 | an impl that verifies, or halts on, an authentic HDR object here |
| `m5-s10.3-receiver-16` | C(EK, e): buffer only | line 883 | an impl owing an ACK for a C chunk here |
| `m5-s10.3-receiver-17` | C*(EK, e) hash equal: transition 11 — Encaps2, `MacCt`, Encaps1 cleared, CT2 arms (first chunk at the next SLOT), Ct2Sampled | line 884 | an impl keeping the Encaps1 state (mutation: encaps kept), or sealing the first CT2 chunk in-call (ruling 4) |
| `m5-s10.3-receiver-18` | C*(EK, e) hash differing: `Halt(Table(B03))`, Encaps1 kept | line 885 | an impl running Encaps2 on hash mismatch |
| `m5-s10.3-receiver-19` | Other, repeated A(CT1, e) included: `DropB01` | line 886 | an impl re-running transition 8 on a repeated ACK |
| `m5-s10.3-receiver-20` | SLOT: next CT1(e) chunk | line 887 | an impl emitting CT2 here (wrong object id) |
| `m5-s10.3-receiver-21` | A(CT1, e): transition 12 — Encaps2, `MacCt`, Encaps1 cleared, CT2 arms, Ct2Sampled | line 888 | an impl keeping the Encaps1 state |
| `m5-s10.3-receiver-22` | Other: `DropB01` | line 889 | an impl treating A(CT2, e) as transition 13 |
| `m5-s10.3-receiver-23` | SLOT: next CT2(e) chunk | line 890 | an impl emitting at a nonzero armed index |
| `m5-s10.3-receiver-24` | A(CT2, e) or ABS(e): transition 13 — `Confirm{e}`, e := e+1, KeysUnsampled, `EpochAdvanced{reseed: true}`, ct2 cleared | line 891 | an impl advancing the epoch without `Confirm`, or omitting `EpochAdvanced` |
| `m5-s10.3-receiver-25` | Other: `DropB01` (ABS(e-1) included) | line 892 | an impl treating ABS(e-1) as transition 13 |

### Machine rules (`machine.rs`)

| Unit | Plan line asserted | Spec text cited | Wrong impl named (rejected) |
|---|---|---|---|
| `m5-object-id` | `object_id(e, kind)` = `(e mod 2^14) * 4 + kind` for e in {1, 2, 2^14-1, 2^14, 2^64-1}, all kinds; `object_kind_of` inverts | line 829 | kind codes swapped between EK and CT1 (mutation 2) |
| `m5-object-sizes-equal-frames` | the four built objects have the §10.2 lengths | lines 793–825 via `frame_total` | an impl padding HDR to P instead of its 96 bytes |
| `m5-header-is-library-pk1` | the header is the library pk1: ek_seed then hek = SHA3-256(ek_vector ‖ ek_seed) | line 797, revision 6 (line 782 gate) | hek over ek_seed ‖ ek_vector — the Braid text's original order (mutation 13) |
| `m5-update-into-temporary-commits-only-on-pass` | failing VfyCt: outcome authenticator `None` (temporary discarded), B-04; passing: equals `updated(e, K)` | line 896 (deviation 5) | an impl committing the update on failure (mutation 1) |
| `m5-output-key-kdf` | both parties' `OutputKey` equal `KDF_OK(ss, e)` from the decapsulated secret | line 900 | an impl deriving K with a different info string or epoch |
| `m5-confirmed-rules` | sender's key confirmed at transition 5; receiver's unconfirmed at 7, confirmed only by A(CT2, e)/ABS(e) | lines 901–902 | an impl confirming the receiver's key at transition 7 (mutation 11) |
| `m5-dk-erased-at-transition-5` | transition-5 outcome carries no dk, clears Dk, applied state holds none | line 860 "erase dk" | an impl keeping dk after transition 5 (mutation 10) |
| `m5-encaps-secret-erased-at-encaps2` | transitions 11/12 outcomes carry no Encaps, clear Encaps, applied states hold none | lines 884, 888 "erase encaps secret" | an impl keeping the Encaps1 state past Encaps2 |
| `m5-b-init-erased-at-init` (pin) | `init` takes B_init by value; returned cold holds none of it; authenticator is exactly `Authenticator::init(1, B_init)` | line 780 (review2 N6) | a kept `init` storing B_init in a slot, or at epoch 0, or using raw B_init as the MAC key |
| `m5-due-after-cadence-of-user-frames` | `due` true at the cadence of user-body frames, not one earlier; CHUNK/ACK/RESYNC/empty DATA_RK do not count; healing request makes it due at once | line 907 (line 61) | an impl counting every frame, or due one frame early |
| `m5-emission-restarts-after-last-index` | after index `braid_last_index()` the next SLOT emits index 0 | line 908 | an impl restarting after 255 (mutation 15) |
| `m5-epoch-wrap-halts` | at e = 2^64-1 transitions 5 and 13 (on A(CT2, e) and on ABS(e)) return `Halt(Table(B05))` | line 787, R7-13, e10 | the original saturating-add code (R7-13's motivation) |
| `m5-epoch-wrap-changes-nothing-else` | the B-05 outcome has no `OutputKey`, `OweAck`, `SendChunk` or any other change | R7-13 | an impl that still outputs the key or owes the ACK at the wrap |
| `m5-transition-7-only-at-slot` | completing the header runs no Encaps1 (no key, no Encaps1 state, no chunk); the next SLOT runs transition 7 | R7-15 | an impl running Encaps1 at header completion (mutation 16) |
| `m5-header-received-retries-after-rng-failure` | SLOT with RNG failed shows the error and stays; the next SLOT with RNG passing takes transition 7 | e11, R7-15 | an impl latching the failure (never retrying) |
| `m5-no-new-epoch-at-queue-length-two` | KeysUnsampled/DUE with two queued keys does nothing — no draw, no error, no change | R7-16, e12 | an impl halting R-05 at the guard |
| `m5-due-stays-pending-at-queue-length-two` | DUE is a condition, not a pulse: at one key it takes transition 1; at two it waits; back at one the same DUE takes transition 1 | R7-16 | an impl pulsing DUE (evaluated once and cleared) |
| `m5-transition-7-waits-at-queue-length-two` | HeaderReceived/SLOT with two keys sends nothing, uses no allowance, draws nothing, shows no error | R7-16 | an impl drawing entropy or spending allowance at the guard |
| `m5-queue-two-and-rng-failed-shows-no-error` | with two keys and the RNG failed, DUE and HeaderReceived/SLOT show no error; with fewer than two, both show their error (the full partition) | R7-16 (guard precedes RNG test), R7-14 | an impl showing `ShowError` at queue length two (draft-1's matched-row defect) |
| `m5-halt-order-at-transition-5` | B-05, R-05, B-04 together give B-05; R-05 + failing VfyCt gives R-05; failing VfyCt alone gives B-04; R-05 + passing VfyCt still gives R-05 | R7-35, R7-16 | an impl checking R-05 before B-05 (mutation 7) |
| `m5-transition-7-with-full-queue-is-none-not-halt` | transition 7 with two keys yields no effect, never R-05 | R7-35 | an impl halting R-05 at transition 7 |
| `m5-late-without-row-is-b01` | a Late chunk in a state with no Late row is `DropB01`, never pushed | R7-18, §11 item 2 | an impl pushing the Late chunk (mutation 8) |
| `m5-braid-info-strings-match-pinned-text` (pin) | KDF_AUTH, KDF_OK, MacHdr, MacCt equal the pinned Braid text's constructions from PROTOCOL_INFO + registry suffixes, epoch u64 big-endian | R7-28; line 778; line 97; Braid text §2.2/§2.4 | a kept derivation with any other info string, suffix, or epoch endianness |
| `m5-due-rng-failed-shows-error` | DUE with fewer than two keys and RNG failed (no source, or a refusing source) returns `ShowError(BraidDueRngFailed)`, nothing drawn beyond the one refused draw, DUE pending | R7-14, line 844 | an impl treating a refused draw as passing the RNG test |
| `m5-slot-rng-failed-shows-error` | HeaderReceived/SLOT with fewer than two keys and RNG failed returns `ShowError(BraidSlotRngFailed)`; nothing sent, no allowance | R7-14, line 874 | an impl sending or spending on a refused draw |
| `m5-one-epoch-lossless` | one lossless epoch gives equal keys, both confirmed at the end | plan 4.4 | an impl giving the parties different keys |
| `m5-two-epochs-alternate-roles` | two machines back to back complete epoch 1 with I sending and epoch 2 with R; both test-held queues hold the same two confirmed keys; authenticator chain committed per epoch (N28: the queue is modelled by the test, its length passed in, ≤ 2 asserted before every call) | e01, line 780 (roles alternate), line 839 | an impl not alternating roles (epoch 2's sender the same as epoch 1's) |

### Transport rules (`transport.rs`)

| Unit | Plan line asserted | Spec text cited | Wrong impl named (rejected) |
|---|---|---|---|
| `m5-allowance-per-party` | emission stops after n_A (sender) and n_B (receiver) chunk frames for every §10.5 profile row and both loss classes; the count holds at the refusal | lines 924–931 | an impl with n_A/n_B swapped, or refusing one chunk early |
| `m5-refill` | with the allowance used up: no chunk until the cadence count of further user-body frames, then a new allowance of the same size (spent by the granted chunk; refill count reset; one short sends nothing) | line 936 | an impl refilling one frame early (mutation 4) |
| `m5-acks-do-not-count` | owed ACKs (transition-3 row, Late row) change `allowance_used` not at all; only SLOTs spend it | line 936 | an impl counting owed ACKs against the allowance (mutation 3) |
| `m5-chunk-payload-length-rule` | payload = `min(P, max(32, object_len))` for every profile and a length sweep; HDR one short chunk everywhere; CT2 one chunk where P reaches it, two equal chunks on MeshCore; the §10.5 k column agrees with `ceil(object_len / payload)` | line 975, R7-17, e03/e17b | an impl ignoring the 32-byte floor (mutation 14), or padding HDR to P |
| `m5-reassembler-per-session-max-two` | a `Transport` holds at most two objects in progress; a third chunk is C-07 and the two in progress complete normally | line 979 item 1 | an impl evicting an in-progress object for the third (line 979: never evicted) |
| `m5-transport-never-panics` | 10,000 seeded random chunks across the eleven states: `check_header`/`classify`/`push` never panic, and a rejection is always a §13 C-0x id; a well-formed chunk of the expected kind is accepted | N22, §13 C-01–C-08 | a transport that panics or answers a non-C-0x error on hostile input |
| `m5-lost-chunk-recovered-by-parity` | with one EK data chunk lost, parity completes the object; k-1 data chunks never complete | line 908, R6, e02 | an impl completing the object from k-1 data chunks (violates R6) |
| `m5-hostile-chunks-and-acks-never-panic` | 10,000 seeded random chunks and ACKs in every state never panic and change state only through a §10.3 row (row text re-parsed from the frozen table); a duplicate (C-08) changes nothing | e13 | an impl moving state on an event no row allows |

## Constants

No spec-derived constant is typed without a reader: object lengths (`frame_total`), allowances/k/P (`table_after` on §10.5/§12 with the printed sums cross-checked), cadence (`suite_constant`, line 61), last index (`braid_last_index`, line 908), object-id formula and ek-sender parity (parsed from the asserted text of lines 829/839), C-0x ids (`failure_ids`), PROTOCOL_INFO and the registry suffixes (parsed from lines 778/97), the hek order (asserted as the revision-6 premise wherever used). Typed numbers are the plan's own values (the wrap epoch 2^64-1, the object-id test set of plan line 1271, the 10,000-round counts of N22/e13, the 64/32-byte KDF shapes of ruling 14 with comments) or arbitrary test inputs (seeds, markers, fixture epochs, the small allowance of `m5-refill`). See O2 for the one uncommented convenience value.

## Checklist and files

80 units, matching plan 4.4's M5a list exactly (20 sender rows + 25 receiver rows + 35 rule units); all deps resolve within the checklist; all 80 wrappers exist and are one-line; `oracle_files.txt` lists exactly the 7 paths written; `checklist.json` is correctly not in it; all units `status: pending`; no `oracle.sha256` and no `ORACLE_m5a` claim on the branch (freeze correctly left for after this review). The generator post-processing (`to_m5a.py`) is documented in `progress.md` and changed no script. Deviations 1–4 of `progress.md` match the controller's acceptance record in `decisions.md`.

Next step after the fix: the author applies fix 1, the same reviewer re-reviews, then the controller freezes (`oracle.sha256` over the 7 paths, `ORACLE_m5a`).

## Re-review of the Stage C fix (2026-11-24), same reviewer

Fix commit `fad92ae` ("oracle(m5a): pin ruling 10"), branched under the verdict commit `f14c30a`; branch tip now `f14c30a`. Diff `bc18473..fad92ae` touches exactly two files: `conformance/tests/m5a/support.rs` (+59, purely additive) and `stages/02_build/loop/m5a/progress.md` (ruling 10 updated, fix section and post-fix Stage B record appended).

**Verdict: PASS.** The one required fix is correctly and completely applied.

1. **The new assertions pin ruling 10 and can fail against both wrong shapes.** `Epoch::deliver_ct2` (transition 5) injects `user_frames = 5` and `refill_user_frames = 7` on the input hot and asserts, on the outcome before `apply`, `user_frames == 0`, `allowance_used == 0`, `refill_user_frames == 0` and `emit_index == emit_index_in`. `Epoch::ack_ct2` (transition 13) first asserts the premise `allowance_used == 2` going in (spent at transition 7's first chunk and the CT2 SLOT of `deliver_ek_and_ack_ct1` — I re-verified that spend in the driver), injects the same two counters, and asserts the same four things. The premises are live: a Stage D implementation that carries the counts across the epoch advance returns 5/7 (and 2 for the receiver's allowance) and fails three assertions at transition 13 and two at transition 5; one that resets to anything but 0 fails on any non-zero choice; and the receiver enters transition 13 at `emit_index == 1` (the CT2 SLOT advanced it 0 → 1), so the `emit_index` assertion discriminates against an epoch-reset there. The sender-side `emit_index` premise is 0 (it never emits in the exchange) and therefore vacuous — harmless, and no unit could make it bite without driving sender SLOTs. The injections cannot perturb the rows under test: neither the C*(CT2, e) row nor the A(CT2, e) row reads `user_frames`, `refill_user_frames` or `emit_index`; the values ride in `hot` and must come back 0. The placement is on the outcome `o` before `apply`, so the applied model still carries only machine-produced values into the next step.

2. **No existing assertion was weakened or removed.** The support.rs hunk inserts only: the two premise injections, the premise assertion at transition 13, and the eight new outcome assertions. Every pre-existing assertion in `deliver_ct2`/`ack_ct2` (effects, state, epoch, slots, committed authenticator) is intact, and no other test file was touched.

3. **Red set unchanged — verified independently, not from the record.** `cargo test --locked --test m5a --no-fail-fast`: **2 passed; 78 failed; 0 ignored**. `make conformance-list MILESTONE=m5a`: **pass 2, not-implemented 73, fail 5, missing 0**. `cargo fmt --check` clean. The new assertions sit after each unit's first `on_event`, which still stops at `NotImplemented` on the skeleton, so the fix cannot change the red set — as the commit states.

4. **`progress.md` ruling 10 matches the code.** The updated text names the injection (5 and 7), the transition-5 and transition-13 assertions (all three counters 0, `emit_index` unchanged), the `allowance_used == 2` premise at transition 13 with where it was spent, and the consequence (a carry-across or reset-to-anything-but-0 implementation fails). The appended "Stage B results after the fix" record gives the same counts I measured.

The four non-blocking observations (O1–O4) stand as recorded; none required a fix. The oracle is ready for the controller's freeze (`oracle.sha256` over the 7 paths of `oracle_files.txt`, `ORACLE_m5a`), and M5-PIN (`make braid-pin`) remains owed by the controller before or at that freeze as noted in O4 and `decisions.md` ruling 14.

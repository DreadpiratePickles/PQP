# M5a (the pure Braid machine, §10 with its §11 transport binding): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.6.3, 1.6.4, 4.4 "M5a units": the 80 M5a units, and the §13 rows marked M5b).
Branch `oracle/m5a-draft`, cut from `origin/oracle/m4b` at `73046bbf82d2163a47c88115883b26a6a113e0fa` (`ORACLE_m4b` = `ORACLE_f0` = `8617111`, freeze commit `861711125aff54bb1c20c8909801a34820ca3b81`; `ORACLE_m3` = `873bc15`, `ORACLE_m4a` = `9f05b87`); that commit is the checklist baseline.
Specification read: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` (lines 61, 775 to 936, 950 to 984; the §10.3 tables at 841 to 892).
No existing test, `tests/vectors/` file, frozen spec, `conformance/src/` file or `crates/` file is edited. This oracle adds files only. **Not frozen: Stage C (review and freeze) comes next, in a separate session.**

## Stage A: what was written

- 80 units, exactly the "M5a units" of 4.4: the 20 `m5-s10.3-sender-NN` rows (lines 841 to 862) and the 25 `m5-s10.3-receiver-NN` rows (lines 866 to 892) from the generator, and 35 rule units of `rules.tsv`. `conformance/tests/m5a.rs` holds one-line wrappers; the bodies are in `conformance/tests/m5a/`:

| File | Units | Content |
|---|---|---|
| `sender_rows.rs` | 20 | the ek-sending table, each row a pure transition of `braid::on_event` |
| `receiver_rows.rs` | 25 | the ek-receiving table, same convention |
| `machine.rs` | 27 | the machine rules: object id/sizes/header, the authenticator update (deviation 5), output-key KDF, confirmation, erasures (dk, Encaps1, B_init), cadence and `due`, emission restart, epoch wrap and R7-35 order, R7-15/16 partition, Late-without-row, the pinned info strings, the two R7-14 errors, one lossless epoch, two epochs alternating roles |
| `transport.rs` | 8 | the §10.5 allowance and refill, ACKs and the allowance, the payload-length rule (R7-17), the per-session reassembly cap (line 979), the two never-panic properties (N22, e13), parity recovery of a lost EK chunk (e02) |
| `support.rs` | — | fixtures: spec readers (§2 cadence, §10.5 table, §12 payloads, §13 ids, line 829 formula, line 839 parity, the §10.3 tables), the ML-KEM pair/encapsulation fixtures with the revision-6 premise asserted, the 1.6.4 slot-set state builders, the outcome/apply model, the `AuthChain`, and the two-machine exchange driver (`Epoch`, N28: the test models each party's absorb queue, passes its length, and asserts the R7-16 invariant before every call) |

- Every unit is machine level: it calls `cairn_core::braid::{on_event, init, due, note_user_frame_sent}`, `braid::object_id`, `braid::object_kind_of` and `braid::transport::{check_header, classify, push, chunk_at, payload_len, Transport}` and never `Session` (that is M5b, including all 13 `m5-s13-*` units the generator emits; they are dropped here, like M4a dropped the §13 R- units).
- Expected values are the test's own: the §10.2 object lengths through `spec::frame_total`; the object identifier and the ek-sender parity parsed from lines 829 and 839; the §10.5 allowance table, k column and §12 payloads through the readers; the §13 C-0x ids through `spec::failure_ids`; the healing cadence through `spec::suite_constant`; the last chunk index through `record_bounds::braid_last_index`; the Braid info strings from §10.1 (parsed) plus the §3 registry suffixes; K_pq(e) and the authenticator chain computed with test-held ML-KEM secrets (`keygen_derand`, `encaps1_derand`, `encaps2`, `kdf_ok`); frames' MACs recomputed with the test's own HMAC/HKDF. Inputs (seeds, keys, bodies) are arbitrary test values, not vectors; the one library premise (hek = SHA3-256 of ek_vector then ek_seed, revision 6) is asserted where it is used, as M4a's `zero_dh_points` does.
- `rules.tsv` (35 rule units), `checklist.json` (80 units), `oracle_files.txt` (7 paths). No `oracle.sha256` yet: it is written at the freeze.

Checklist commands (run from the repository root; the post-processing script lives in the session scratchpad and is not committed):

```sh
python3.11 scripts/gen_checklist.py m5 --baseline 73046bbf82d2163a47c88115883b26a6a113e0fa \
  --rules stages/02_build/loop/m5a/rules.tsv > "$SCRATCH/m5a_gen.json"
python3.11 -I "$SCRATCH/to_m5a.py" "$SCRATCH/m5a_gen.json" > stages/02_build/loop/m5a/checklist.json
```

`to_m5a.py` loads the JSON, drops the 13 units whose id starts `m5-s13-` (M5b), sets `"milestone": "m5a"`, asserts every dependency id is present, that 80 units remain and that each unit's test has a wrapper in `conformance/tests/m5a.rs`, and prints with `indent=2, sort_keys=True`, the generator's own format. `scripts/loop_state.py`'s `load_checklist` accepts the result (milestone `m5a`, 80 units).

## Deviations from the plan, and why

1. Target `conformance/tests/m5a.rs` and bodies in `conformance/tests/m5a/` (plan 4.4: `m5.rs`, `m5/`). Same reason as M4a's deviation 1: `scripts/conformance_done.py` requires a checklist's `milestone` to equal its folder and runs `--test <milestone>`; M5b's oracle will take `m5.rs`/`m5/` (its own 32 units) or `m5b.rs`/`m5b/`, so the two halves stay selectable. M5a's 80 units here plus M5b's 32 are 4.4's 112.
2. `scripts/gen_checklist.py` accepts `m5`, not `m5a`; the checklist is the generator's `m5` output post-processed (above). No script was changed.
3. The 13 §13 B-/C- units of the generator (`m5-s13-b-01` to `-05`, `m5-s13-c-01` to `-08`) are not in this checklist: 4.4 places them at session level (`m5/failures.rs`, M5b). Their machine halves are covered here by the rows (B-02 in receiver-03, B-03 in receiver-13/18, B-04 in sender-15/19, B-05 in the wrap units) and the C-0x behaviour by `m5-transport-never-panics`, `m5-chunk-payload-length-rule` and `m5-reassembler-per-session-max-two`.
4. Two units pass on the baseline, like F0's pins: `m5-b-init-erased-at-init` and `m5-braid-info-strings-match-pinned-text` pin kept F0 code (`braid::init`, `braid/auth.rs`); everything they assert is already true at `ORACLE_m4b`. The other 78 are red (below).

## Oracle assumptions (for the reviewer)

- `Authenticator` has no `Clone`/`PartialEq`: the exchange driver owns the real chain (`init(1, B_init)` then `updated(e, K)` after the key output of each epoch) and compares committed authenticators by MAC probes (`same_auth`, as the F0 pins compare sealed frames).
- The row fixtures' authenticator is `Authenticator::init(e, marker)`; "before" objects (HDR, EK) are built and verified under it, "after" objects (CT2) under `updated(e, KDF_OK(ss, e))`. Row fixtures need internal consistency only; the real chain is driven by the exchange units (output-key KDF, confirmed rules, one/two epochs, object sizes, header-is-pk1).
- The absorb queue is modelled by the test at `(epoch, key, confirmed)`; a key is pushed at each `OutputKey` with the effect's `confirmed` flag, marked confirmed at each `Confirm`, never popped by these tests (N28).
- A scripted entropy source (`Scripted`) replays test-chosen KeyGen and Encaps1 randomness, so the test knows the sender's keys after transition 1 (epoch 2's pair is the test's own keygen against the peer's header).
- Effects are compared as a multiset except where a row allows exactly one effect; `hot` is always compared field by field (the frozen struct carries the full new counters).
- None of the 78 red units has run past its first `on_event` on the baseline; the multi-step flows (exchange driver, hostile loops) are reasoned from the plan, spec and rulings, not executed. The fixtures' premises (`pair`'s hek check, `ten_three_tables`' partition, the §10.5 parses) did run: they hold.

## Rulings (owner-delegated, reversible; to be copied into `decisions.md`)

Machine shape (following M4a's rulings 1 and 2, which the frozen `BraidOutcome` doc repeats):

1. **A halt is an `Ok` outcome whose only effect is `Halt(cause)`** and that changes nothing else: every change field is `None`, `set`/`clear` are empty, `hot` is the input `hot`. Reversal: `Err(HaltedBy(cause))` (Halted is the session's hot flag, R7-26, and the Braid has no Halted state).
2. **Fields left unchanged carry `None`** (the frozen doc of `BraidOutcome`); a row that "stays" returns `state: None`. Reversal: accept `Some(current)`.
3. **SLOT and DUE with no row for the state return an empty outcome** (line 837, "do nothing"); a CHUNK or ACK with no row returns exactly `DropB01`. Reversal: one representation for both.
4. **Only a SLOT seals a chunk.** A transition that arms emission on any other event (1, 2, 3, 11, 12) defers the first chunk to the next SLOT; transition 7 is a SLOT and sends the first CT1 chunk in-call (its row says "send first chunk"). Reversal: emit the first chunk in-call at every arming transition.
5. **`StopEmitting` is carried when a call stops the current object's emission and the epoch does not advance in the same outcome** (transitions 2, 4, 8). Transitions 5 and 13 advance the epoch; `EpochAdvanced` orders the session to drop the emission state with the reassembler. The plan does not pin `StopEmitting`'s use; this ruling is the oracle's reading, fail-closed (a session that never disarms emits one chunk too many at most). Reversal: carry it nowhere, or at every emission stop including 5 and 13.
6. **A newly-armed object starts emitting at index 0**; each SLOT emits `hot.emit_index` and advances it, wrapping after `braid_last_index()` (254) to 0 (line 908). Reversal: continue the index across objects.
7. **The RNG test has failed when `rng` is `None` or the checked source refuses the draw** (R7-14); each failure draws exactly once. Reversal: trust a flag the machine does not have.
8. **R7-16's partition**: the queue guard silences DUE at KeysUnsampled and SLOT at HeaderReceived at queue length two (no draw, no chunk, no allowance, no error, no state change) — never R-05 there (R7-35: "a full queue gives 'None'" at transition 7). R-05 is reachable at the machine only at transition 5 (the append that has no silent row). Reversal: halt R-05 at the guard.
9. **`due()` is the §10.5 condition** — `user_frames >= cadence || healing_requested` — evaluated (not pulsed) by the session; state and queue routing are the table's, not `due()`'s. `note_user_frame_sent(hot, false)` changes nothing; `true` increments `user_frames` (and, once the allowance is used up, `refill_user_frames`).
10. **Counter resets**: `user_frames`, `allowance_used` and `refill_user_frames` reset to 0 in the outcomes of transitions 5 and 13 (the party's own epoch completions; the allowance and both counts are per-epoch, line 936). `emit_index` is not reset by the epoch (ruling 6 governs it per object). **Pinned by the exchange driver** (the Stage C review's required fix, 2026-11-24): `Epoch::deliver_ct2` injects `user_frames = 5` and `refill_user_frames = 7` on the input hot and asserts all three counters are 0 and `emit_index` unchanged in the transition-5 outcome; `Epoch::ack_ct2` asserts the premise `allowance_used == 2` going in (spent at transition 7 and the CT2 SLOT), injects the same two counters, and asserts all three are 0 and `emit_index` unchanged in the transition-13 outcome. A Stage D implementation that carries the counts across the epoch advance, or resets to anything but 0, fails these. Reversal: reset elsewhere (for example at transition 1) — then the transition-5/13 assertions stand down with the ruling.
11. **The refill is granted at the SLOT that finds `refill_user_frames == cadence`**: that outcome resets `allowance_used` and `refill_user_frames` to 0 and then spends one on the emitted chunk. Before it, an allowance-exhausted SLOT returns an empty outcome. Reversal: grant the refill inside `note_user_frame_sent`.
12. **An allowance-exhausted SLOT is not offered by the scheduler (line 835), and if one arrives the machine refuses it**: an empty outcome, `allowance_used` unchanged. Reversal: an error.

`m5-b-init-erased-at-init`'s ruling:

13. **Erasure of `B_init` is observable only through the API**: `init` takes it by value, returns all slots absent, and its authenticator is exactly `Authenticator::init(1, B_init)` (probe-compared) — so no field of the returned cold equals `B_init`. The memory wipe itself is Stage E's `contains` check of the cold table. Reversal: none advised.

`m5-braid-info-strings-match-pinned-text`'s rulings:

14. **The pinned text's constructions** (recorded in `stages/03_verify/output/m5_braid_review.md`, page SHA-256 `3e3b449b1a7c463663ccaaa70cde62db5423b19a8adc6506f0441b9137235938` as fetched 2026-11-21 14:50 UTC): KDF_AUTH is HKDF-Extract(salt = root key, ikm = update key) then Expand(info = `PROTOCOL_INFO || ":Authenticator Update" || u64be(epoch)`, 64 bytes, root key then MAC key) — Braid text §2.2; KDF_OK is Extract(salt = 0^32, ikm = ss) then Expand(info = `PROTOCOL_INFO || ":SCKA Key" || u64be(epoch)`, 32 bytes) — Braid text §2.2; MacHdr/MacCt are HMAC(mac key, `PROTOCOL_INFO || ":ekheader" / ":ciphertext" || u64be(epoch) || body`) — Braid text §2.4. `make braid-pin` (M5-PIN, the controller's task) checks the saved page is the pinned one; that task has not landed on this branch, so the make target is still owed — the unit itself recomputes everything from §10.1 and the registry and passes on the baseline.

## Notes for the implementer (Stage D)

- The machine files are `crates/cairn-core/src/braid/{sender,receiver,transport}.rs`; `mod.rs` and `auth.rs` are protected (1.6). The slot sets the decoder checks are plan 1.6.4; `cold_in` in `support.rs` builds exactly those sets and is the ready-made fixture to compare against.
- `BraidState::name` and `is_ek_sender` are placeholders (the F0 skeleton): `m5-transport-never-panics` and `m5-hostile-chunks-and-acks-never-panic` classify states by their own table parse, not by those methods, so they do not wait on them; the Stage E spelling check ("identifiers follow the R7-18 order") may want them.
- `f0-machines-are-pure` (`conformance/tests/f0/scan.rs`) already scans `braid/` for the purity rules (B7); keep `on_event` pure (no `CheckedEntropy::new`, no store, no clock).
- The two never-panic units expect `on_event` to return `Ok` for every row outcome and never `Err` (there is no Halted `BraidState`; halts are `Ok` outcomes, ruling 1). Any `Err` other than the baseline's `NotImplemented` fails them.

## Existing tests retired or adjusted

None. A search finds no existing test that calls `braid::on_event`, `due`, `note_user_frame_sent` or the transport functions, and none relies on the placeholders' values (`BraidState::name` returning `""`, `object_id` returning 0, `push` returning C-05, `due` returning false): the F0 units use only `Authenticator`, `kdf_ok` and `braid::init`, which are unchanged. No `tests/vectors/` file, frozen spec or `crates/` file is touched.

## Stage B results (2026-11-23)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m5a --no-fail-fast` on the baseline plus this oracle: 2 passed, 78 failed, 0 ignored. Wall time 0.41 s with the target built (0.03 s of test time). `-- --list` prints the 80 checklist tests, equal to the checklist. `make conformance-list MILESTONE=m5a`: pass 2, not-implemented 73, fail 5, missing 0. The build has no warnings in `tests/m5a*`, `cargo fmt --check` is clean, and clippy reports nothing in `tests/m5a*` (it still reports one `manual_is_multiple_of` in the frozen `src/record_bounds.rs`, untouched here).

Every unit is red (or green) for the right reason: the behaviour is missing, not the test.

- 73 stop at their first `braid::on_event` call, which returns `NotImplemented` (F0's skeleton, `braid/sender.rs`).
- `m5-object-id` gets 0 from the `object_id` placeholder for every input.
- `m5-due-after-cadence-of-user-frames` gets an unchanged `hot` from the `note_user_frame_sent` placeholder.
- `m5-chunk-payload-length-rule` gets 0 from the `payload_len` placeholder.
- `m5-reassembler-per-session-max-two` gets C-05 from the `push` placeholder (a well-formed first chunk must open an object).
- `m5-transport-never-panics` gets C-01/C-05 from the `check_header`/`push` placeholders for well-formed chunks (its random rounds themselves never panic).
- The 2 pins pass, as F0's pins do (deviation 4).

The first failure line of each unit is below. A message ending in `...` is cut.

| Unit | Stage B | First failure (file:line, message) |
|---|---|---|
| `m5-acks-do-not-count` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=3: the owed ACK costs no allowance: NotImplemented |
| `m5-allowance-per-party` | not-implemented | `tests/m5a/support.rs:739:26` Meshtastic 20%: the ek sender's allowance 12: chunk 1: NotImplemented |
| `m5-b-init-erased-at-init` | pass | `—` passes on the baseline (a pin of kept F0 code) |
| `m5-braid-info-strings-match-pinned-text` | pass | `—` passes on the baseline (a pin of kept F0 code) |
| `m5-chunk-payload-length-rule` | fail | `tests/m5a/transport.rs:250:13` assertion `left == right` failed: payload_len(206, 1) = min(P, max(32, object_len)) (lin |
| `m5-confirmed-rules` | not-implemented | `tests/m5a/support.rs:739:26` epoch 1: transition 1 (DUE): NotImplemented |
| `m5-dk-erased-at-transition-5` | not-implemented | `tests/m5a/support.rs:739:26` transition 5: dk is erased: NotImplemented |
| `m5-due-after-cadence-of-user-frames` | fail | `tests/m5a/machine.rs:444:9` assertion `left == right` failed: user frame 1 increments the count |
| `m5-due-rng-failed-shows-error` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled/DUE queue=0 rng failed (no source): NotImplemented |
| `m5-due-stays-pending-at-queue-length-two` | not-implemented | `tests/m5a/support.rs:739:26` queue at one: DUE takes transition 1: NotImplemented |
| `m5-emission-restarts-after-last-index` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=3: SLOT emits the last index: NotImplemented |
| `m5-encaps-secret-erased-at-encaps2` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Acknowledged e=3: Encaps2 erases the Encaps1 state: NotImplemented |
| `m5-epoch-wrap-changes-nothing-else` | not-implemented | `tests/m5a/support.rs:739:26` transition 5 at the wrap: the halt changes nothing else: NotImplemented |
| `m5-epoch-wrap-halts` | not-implemented | `tests/m5a/support.rs:739:26` e = 2^64 - 1: transition 5 halts with B-05: NotImplemented |
| `m5-halt-order-at-transition-5` | not-implemented | `tests/m5a/support.rs:739:26` e = 2^64 - 1, queue at two, VfyCt failing: B-05 wins: NotImplemented |
| `m5-header-is-library-pk1` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled e=1 DUE (header is pk1): NotImplemented |
| `m5-header-received-retries-after-rng-failure` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived/SLOT with the RNG failed: show the error, stay: NotImplemented |
| `m5-hostile-chunks-and-acks-never-panic` | not-implemented | `tests/m5a/transport.rs:586:44` round 0: KeysUnsampled e=3: an error, NotImplemented |
| `m5-late-without-row-is-b01` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=3 Late(Ct1, e): no Late row: DropB01: NotImplemented |
| `m5-lost-chunk-recovered-by-parity` | not-implemented | `tests/m5a/transport.rs:501:33` data chunk 0: NotImplemented |
| `m5-no-new-epoch-at-queue-length-two` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled/DUE with two queued keys: nothing: NotImplemented |
| `m5-object-id` | fail | `tests/m5a/machine.rs:34:13` assertion `left == right` failed: object_id(1, Hdr) (line 829) |
| `m5-object-sizes-equal-frames` | not-implemented | `tests/m5a/support.rs:739:26` epoch 1: transition 1 (DUE): NotImplemented |
| `m5-one-epoch-lossless` | not-implemented | `tests/m5a/support.rs:739:26` epoch 1: transition 1 (DUE): NotImplemented |
| `m5-output-key-kdf` | not-implemented | `tests/m5a/support.rs:739:26` epoch 1: transition 1 (DUE): NotImplemented |
| `m5-queue-two-and-rng-failed-shows-no-error` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled/DUE, two keys, RNG failed: no error (and no ShowError): NotImplemented |
| `m5-reassembler-per-session-max-two` | fail | `tests/m5a/transport.rs:358:5` the first object opens |
| `m5-refill` | not-implemented | `tests/m5a/support.rs:739:26` refill: the allowance's chunk 1: NotImplemented |
| `m5-s10.3-receiver-01` | not-implemented | `tests/m5a/support.rs:739:26` NoHeaderReceived e=3 C(HDR, e): NotImplemented |
| `m5-s10.3-receiver-02` | not-implemented | `tests/m5a/support.rs:739:26` NoHeaderReceived e=3 C*(HDR, e) VfyHdr passing: NotImplemented |
| `m5-s10.3-receiver-03` | not-implemented | `tests/m5a/support.rs:739:26` NoHeaderReceived e=3 C*(HDR, e) VfyHdr failing: NotImplemented |
| `m5-s10.3-receiver-04` | not-implemented | `tests/m5a/support.rs:739:26` NoHeaderReceived e=3 Late(CT2, e-1): NotImplemented |
| `m5-s10.3-receiver-05` | not-implemented | `tests/m5a/support.rs:739:26` NoHeaderReceived e=3 C(EK, e): NotImplemented |
| `m5-s10.3-receiver-06` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived e=3 SLOT queue=0 rng ok: NotImplemented |
| `m5-s10.3-receiver-07` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived e=3 SLOT rng failed (no source): NotImplemented |
| `m5-s10.3-receiver-08` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived e=3 Late(CT2, e-1): NotImplemented |
| `m5-s10.3-receiver-09` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived e=3 C(HDR, e) again: NotImplemented |
| `m5-s10.3-receiver-10` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 SLOT: NotImplemented |
| `m5-s10.3-receiver-11` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 C(EK, e): NotImplemented |
| `m5-s10.3-receiver-12` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 C*(EK, e) hash equal: NotImplemented |
| `m5-s10.3-receiver-13` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 C*(EK, e) hash differing: NotImplemented |
| `m5-s10.3-receiver-14` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 A(CT1, e): NotImplemented |
| `m5-s10.3-receiver-15` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Sampled e=3 C(HDR, e): NotImplemented |
| `m5-s10.3-receiver-16` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Acknowledged e=3 C(EK, e): NotImplemented |
| `m5-s10.3-receiver-17` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Acknowledged e=3 C*(EK, e) hash equal: NotImplemented |
| `m5-s10.3-receiver-18` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Acknowledged e=3 C*(EK, e) hash differing: NotImplemented |
| `m5-s10.3-receiver-19` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Acknowledged e=3 A(CT1, e) again (line 886): NotImplemented |
| `m5-s10.3-receiver-20` | not-implemented | `tests/m5a/support.rs:739:26` EkReceivedCt1Sampled e=3 SLOT: NotImplemented |
| `m5-s10.3-receiver-21` | not-implemented | `tests/m5a/support.rs:739:26` EkReceivedCt1Sampled e=3 A(CT1, e): NotImplemented |
| `m5-s10.3-receiver-22` | not-implemented | `tests/m5a/support.rs:739:26` EkReceivedCt1Sampled e=3 C(HDR, e): NotImplemented |
| `m5-s10.3-receiver-23` | not-implemented | `tests/m5a/support.rs:739:26` Ct2Sampled e=3 SLOT: NotImplemented |
| `m5-s10.3-receiver-24` | not-implemented | `tests/m5a/support.rs:739:26` Ct2Sampled e=3 A(CT2, e): NotImplemented |
| `m5-s10.3-receiver-25` | not-implemented | `tests/m5a/support.rs:739:26` Ct2Sampled e=3 C(HDR, e): NotImplemented |
| `m5-s10.3-sender-01` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled e=1 DUE queue=0 rng ok: NotImplemented |
| `m5-s10.3-sender-02` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled e=1 DUE rng failed (no source): NotImplemented |
| `m5-s10.3-sender-03` | not-implemented | `tests/m5a/support.rs:739:26` KeysUnsampled e=1 C(HDR, e): NotImplemented |
| `m5-s10.3-sender-04` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=1 SLOT 1: NotImplemented |
| `m5-s10.3-sender-05` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=1 C(CT1, e) index 9: NotImplemented |
| `m5-s10.3-sender-06` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=1 C*(CT1, e): NotImplemented |
| `m5-s10.3-sender-07` | not-implemented | `tests/m5a/support.rs:739:26` KeysSampled e=1 C(HDR, e): NotImplemented |
| `m5-s10.3-sender-08` | not-implemented | `tests/m5a/support.rs:739:26` HeaderSent e=1 SLOT: NotImplemented |
| `m5-s10.3-sender-09` | not-implemented | `tests/m5a/support.rs:739:26` HeaderSent e=1 C(CT1, e): NotImplemented |
| `m5-s10.3-sender-10` | not-implemented | `tests/m5a/support.rs:739:26` HeaderSent e=1 C*(CT1, e): NotImplemented |
| `m5-s10.3-sender-11` | not-implemented | `tests/m5a/support.rs:739:26` HeaderSent e=1 C(HDR, e): NotImplemented |
| `m5-s10.3-sender-12` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Received e=1 SLOT: NotImplemented |
| `m5-s10.3-sender-13` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Received e=1 Late(CT1, e): NotImplemented |
| `m5-s10.3-sender-14` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Received e=1 C(CT2, e): NotImplemented |
| `m5-s10.3-sender-15` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Received e=1 C*(CT2, e) VfyCt passing: NotImplemented |
| `m5-s10.3-sender-16` | not-implemented | `tests/m5a/support.rs:739:26` Ct1Received e=1 C(HDR, e): NotImplemented |
| `m5-s10.3-sender-17` | not-implemented | `tests/m5a/support.rs:739:26` EkSentCt1Received e=1 C(CT2, e): NotImplemented |
| `m5-s10.3-sender-18` | not-implemented | `tests/m5a/support.rs:739:26` EkSentCt1Received e=1 C*(CT2, e) VfyCt passing: NotImplemented |
| `m5-s10.3-sender-19` | not-implemented | `tests/m5a/support.rs:739:26` EkSentCt1Received e=1 C*(CT2, e) VfyCt failing: NotImplemented |
| `m5-s10.3-sender-20` | not-implemented | `tests/m5a/support.rs:739:26` EkSentCt1Received e=1 C(HDR, e): NotImplemented |
| `m5-slot-rng-failed-shows-error` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived/SLOT queue=0 rng failed (no source): NotImplemented |
| `m5-transition-7-only-at-slot` | not-implemented | `tests/m5a/support.rs:739:26` C*(HDR, e) at NoHeaderReceived: no Encaps1 (R7-15): NotImplemented |
| `m5-transition-7-waits-at-queue-length-two` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived/SLOT with two queued keys: nothing: NotImplemented |
| `m5-transition-7-with-full-queue-is-none-not-halt` | not-implemented | `tests/m5a/support.rs:739:26` HeaderReceived/SLOT with two keys: None, never R-05: NotImplemented |
| `m5-transport-never-panics` | fail | `tests/m5a/transport.rs:470:24` KeysSampled: a well-formed chunk of Ct1 is accepted: got C05 |
| `m5-two-epochs-alternate-roles` | not-implemented | `tests/m5a/support.rs:739:26` epoch 1: transition 1 (DUE): NotImplemented |
| `m5-update-into-temporary-commits-only-on-pass` | not-implemented | `tests/m5a/support.rs:739:26` transition 5 passing: updated(e, K) is committed: NotImplemented |

## Stage C fix (2026-11-24)

The Stage C review (`stages/03_verify/output/rebuild_m5a_oracle_review.md`, verdict **1 required fix**, reviewed at `bc18473`) found ruling 10 pinned by no unit: no test checked any counter in a transition-5 or transition-13 outcome, so a Stage D implementation carrying the per-epoch counts across an epoch advance — the plain reading of the frozen spec, which never states the reset — would pass all 80 units. Fix applied, exactly as the review directs:

- `Epoch::deliver_ct2` (transition 5) injects `user_frames = 5` and `refill_user_frames = 7` on the input hot and asserts, in the outcome, `user_frames == 0`, `allowance_used == 0`, `refill_user_frames == 0` and `emit_index` equal to its input value.
- `Epoch::ack_ct2` (transition 13) asserts the premise `allowance_used == 2` going in (spent at transition 7 and the CT2 SLOT of `deliver_ek_and_ack_ct1`), injects the same two counters, and asserts the same four things.

No existing assertion was weakened or removed. Ruling 10 above now names these assertions. The fix changes nothing the skeleton can reach: the rerun below gives the same counts as the Stage B run.

The review's four non-blocking observations (O1 plan citation drift to line 778 — the test already cites 778; O2 the convenience payload 206 in `default_params`; O3 `hot` of no-change/halt outcomes not compared to the input; O4 M5-PIN still owed) are recorded for Stage E and the freeze; none required a fix.

## Stage B results after the fix (2026-11-24)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m5a --no-fail-fast`: 2 passed, 78 failed, 0 ignored (the two pins pass; the 78 stop at their first `on_event` with `NotImplemented`, before any hot assertion). `make conformance-list MILESTONE=m5a`: pass 2, not-implemented 73, fail 5, missing 0. `cargo fmt --check` clean; clippy reports nothing in `tests/m5a*`.

## Stage C verdict and freeze (2026-11-24)

Stage C review (`stages/03_verify/output/rebuild_m5a_oracle_review.md`): one required fix (ruling 10 unpinned); the author's fix `fad92ae` was re-reviewed by the same reviewer: **PASS** (verdict appended to the review file). `origin/main` merged for `make braid-pin` (M5-PIN, PR 35). This commit freezes the oracle.

**`ORACLE_m5a`** = the freeze commit on `oracle/m5a-draft`, superseding nothing (first freeze). `oracle.sha256` covers the 7 paths of `oracle_files.txt`; checklist baseline remains `73046bbf82d2163a47c88115883b26a6a113e0fa`.

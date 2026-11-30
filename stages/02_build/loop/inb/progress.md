# I-U1 oracle: the inbox core (ruling R7-C11)

Ruling R7-C11 (`stages/00_design/output/revision7_rulings.md`), draft `docs/spec-drafts/v0.4/inbox.md` §8.6, design note `stages/00_design/output/inbox_design.md` round 3 (sections 3.H, 5, 11.1; build plan 11.2 step 4). Written by the oracle session, which does not implement. Branch `pqp/inbox-oracle`, cut from `origin/pqp/s1-u1-build` with `origin/P=QP` and `origin/pqp/inbox-docs` merged (both clean). The tip after the merges, `10dc804` (`10dc804c9c0c83798eae22b172216221f35068fa`), is the checklist baseline. Nothing under `crates/*/src`, `docs/spec/`, any `tests/vectors/`, any existing test or oracle file, the inbox draft, the note, or `docs/spec-drafts/v0.4/capabilities.md` was changed.

Scope: the core unit I-U1 only (`cairn-core` with `NodeConfig::inbox` on, and a configuration or build without the feature meeting a wrapped record). The checker (`cairn-accept`) and the mailbox client step are not written here; what their oracles must contain is listed at the end.

## API target

The target `inb` names the new API only in `conformance/tests/inb/api.rs`. It does not compile until the build exists, as `s1a/api.rs` and `c8_api.rs` did. The target, verbatim from that file:

```text
// cairn_core::node
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InboxConfig { pub record_plaintext_bytes: u32 }
impl Default for InboxConfig  // v0.3 line 687's hot-record bound
pub struct NodeConfig { /* every field of today */ pub inbox: Option<InboxConfig> }
// NodeConfig::new(profile).inbox == None

pub const INBOX_ID_LEN: usize;           // the draft's §8.6.2 Total
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct InboxId(pub [u8; INBOX_ID_LEN]); // th || dir || epoch BE || counter BE

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeptReport { Marked, NotHeld }

pub enum Output { /* today's five */, Received { peer: Fingerprint, id: InboxId, body: Vec<u8> } }
pub enum Status  { /* today's */, Unkept /* H-05 */, NotHeld /* H-01 */, InboxDiscarded /* §8.6.6 */ }

impl<M: Medium, E: Entropy> Node<M, E> {
    pub fn kept(&mut self, id: InboxId) -> KeptReport;   // commits nothing
}
// cairn_core::error
pub enum CoreError { /* today's */, InboxConfig }        // H-04, from Node::boot
```

`Output` must stay exhaustive (no `#[non_exhaustive]`): `inbox::name` matches its six variants.

**First compiler error** at the baseline (`CARGO_INCREMENTAL=0 cargo test --manifest-path conformance/Cargo.toml --locked --test inb --no-run`, 13 errors, every one in `tests/inb/api.rs`, none in the units or fixtures):

```text
error[E0432]: unresolved imports `cairn_core::node::InboxConfig`, `cairn_core::node::InboxId`, `cairn_core::node::KeptReport`
  --> tests/inb/api.rs:40:24
   |
40 | use cairn_core::node::{InboxConfig, InboxId, KeptReport, NodeConfig, Output, Status};
```

**Exhaustive `match` on `Output`** in the repository at the baseline: one, `crates/cairn-accept/src/driver.rs:472` to `:500` (`Driver::handle`, arms `Carrier`, `PairingLink`, `Deliver`, `Status`, `PairingLink | Controller`, no wildcard). It fails to compile when `Received` is added; the build adds one arm (note 11.2 step 5). Every other match on `Output` has a wildcard or is a `matches!`/`filter_map` with `_`: in tests `crates/cairn-core/tests/m7_review_wiring.rs:186`, `m7_fix_review.rs:136` and `:277`, `wiring_support/mod.rs:73` and `:220`, `conformance-pairing/tests/pairing_heap_scan.rs:217` and `:320`; in products `crates/cairn-wallet-link/src/adapters/node.rs:281` and `crates/cairn-delivery/src/outbox.rs:165` (see finding F6).

## Units

41 units in `conformance/tests/inb.rs` (one-line wrappers; bodies in `inb/receipt.rs`, `inb/signal.rs`, `inb/config.rs`; fixtures in `inb/support.rs`). Every one of the 33 units of note §11.1 is covered under its own name (`i-x` becomes `inb_x`), five of them in their core part only because the rest belongs to I-U2 or I-U3; eight are extras. The twin method of s1a is used where a comparison with today's node is the claim (inbox-off twin in `inb_only_user_bodies_enter` and `inb_wrapper_strict`; burst-free twin in `inb_unkept_moves_nothing`).

| Test | Note §11.1 unit | What it pins |
|---|---|---|
| `inb_off_by_default_is_unchanged` | `i-off-by-default-is-unchanged` | `NodeConfig::new` has the inbox off for all four profiles; a fixed I and R transcript (outputs, dispositions, the whole medium after each step) hashes to the digest recorded at the baseline |
| `inb_received_after_commit` | `i-received-after-commit` | one `Received` after the receipt commit sealed the hot record, id = draft §8.6.2 from the session's `th`, the content as body, no `Deliver`; the record holds a 0x83 wrapper whose inner bytes are version 3; the boot releases the same id before any other output of that session |
| `inb_cut_every_receipt_step` | `i-cut-every-receipt-step` | DATA, DATA_RK with a user body to an open R, and a promoting receipt of a reloaded Pending R, each cut at every mutation of the call, plain and torn: `Received` only with `Accepted`; consumed implies exactly one boot release under the id; not consumed implies none and the frame is accepted again |
| `inb_destroy_io_releases_after_reboot` | `i-destroy-io-releases-after-reboot` | `Io` with power on at the receipt's key-slot destroy, before and after doing it: `NotCommitted`, nothing released in the call, released at boot under the id |
| `inb_refused_receipt_leaves_no_body` | `i-refused-receipt-leaves-no-body` (INB-19) | (A) refused m0, then a send commit and a boot: nothing held or released, the frame accepted later; (B) X marked, Y refused: X still on the medium and still marked (the tick removes it) |
| `inb_unkept_refuses_before_trial` | `i-unkept-refuses-before-trial` | `Kept`, zero `AeadTrial`, nothing mutated, `Unkept` shown once until a mark; a K-04 frame under the held tag is K-04's (no `Unkept`); after the mark the frame is accepted |
| `inb_unkept_moves_nothing` | `i-unkept-moves-nothing` | a burst (user, statement, DATA_RK, RESYNC, tampered) mutates nothing and leaves the dump; after mark and tick the stored hot bytes equal a burst-free twin's |
| `inb_unkept_collision_tries_others` | `i-unkept-collision-tries-others` | a tag held by two sessions, s0 unmarked: the frame is tried for s1 and released as s1's |
| `inb_unkept_not_removed_by_commits` | `i-unkept-not-removed-by-commits` | a send commit, a tick and two boots keep the unmarked body; each boot releases it again |
| `inb_kept_then_next_commit_removes` | `i-kept-then-next-commit-removes` | after the mark (a) a send removes X; (b) Y's receipt replaces X in one commit; the reboot releases only what is held |
| `inb_kept_then_tick_removes` | `i-kept-then-tick-removes` | the tick seals the hot record without the body; a second tick commits nothing; the reboot releases nothing |
| `inb_kept_wrong_or_stale_id` | `i-kept-wrong-or-stale-id` | `NotHeld` before any release, for a wrong counter, another session's id, a short id, a removed id; nothing changes; the unmarked session stays stalled |
| `inb_cut_between_kept_and_removal` | `i-cut-between-kept-and-removal` | the boot releases the same id unmarked; frames refused until `kept` again |
| `inb_cut_every_removal_step` | `i-cut-every-removal-step` | the tick's and a send's removing commit cut at every mutation, plain and torn: released again iff the record the boot loads still holds X; a cut before the old slot's destroy must leave X |
| `inb_send_removal_poisons` | `i-send-removal-poisons` | `Io` at the send's first key write: released again; `Io` at its destroy: the removal is durable (finding F3) |
| `inb_never_kept_two_boots` | `i-never-kept-two-boots` | released at each of two boots under one id; frames refused; the platform holds one id |
| `inb_boot_then_carrier_without_tick` | `i-boot-then-carrier-without-tick` | (a) unmarked after the boot: H-05 and `Unkept`; (b) marked after the boot: Y's receipt with no tick holds Y, removes X |
| `inb_boot_second_power_loss` | `i-boot-second-power-loss` | a power loss at every mutation of the releasing boot, plain and torn: the next boot releases the same id once, no second content under it |
| `inb_two_receipts_in_a_row` | `i-two-receipts-in-a-row` | X marked, Y cut at every step: the boot releases exactly what the medium holds, X or Y |
| `inb_tick_removal_every_state` | `i-tick-removal-every-state` (INB-22) | removal by the tick for (a) Pending, (b) three sessions holding boot RESYNCs, (c) capped (store edited as c9's `cap_i`); (d) protocol-halted reachable part only (finding F2) |
| `inb_ram_halt_keeps_body` | `i-ram-halt-keeps-body` (INB-22) | Y's receipt answered `Io` at m0: the tick commits nothing; X released again after the reboot; Y accepted after the mark |
| `inb_ids_unique` | `i-ids-unique` | entries (0,1), (0,3), a skipped key (0,2), after a RESYNC jump (3,0), a DATA_RK at epoch 0, and the two directions (dir byte) give distinct ids computed from the entry |
| `inb_only_user_bodies_enter` | `i-only-user-bodies-enter` | 0x01, K-05, K-07, K-09, M-05, M-06 (two), a halting DATA_RK with a user body, a RESYNC, a body-less DATA_RK: no `Received`, outputs and stored hot bytes equal the inbox-off twin's |
| `inb_config_change_keeps_the_body` | `i-config-change-keeps-the-body` | across a reboot with the inbox off, the minimum figure, MeshCore: released under the id, still refusing until marked (D-13), removed after |
| `inb_budget_refuses_before_commit` | `i-budget-refuses-before-commit` | at a declared figure 20 above the minimum and on the fast link at the default: budget+1 is `Deliver`, not held, "not held" shown; exactly the budget is held; the hot bytes never exceed the figure |
| `inb_wrapper_strict` | `i-wrapper-strict` | no body: the record is the off twin's, byte for byte; 0x83 with `len` 0, `len` above the maximum, truncated, bad inner, inner cut short: `SessionLost`, nothing released, inbox on and off; a valid wrapper is released under the id it names |
| `inb_old_build_reads_0x83` | `i-old-build-reads-0x83` | `decode_hot` and `decode_state` refuse 0x83; on a build without the feature the boot shows `SessionLost` and the record stays on the medium (shown by the harness check); with the build the same medium releases the body |
| `inb_erase_refused_retried` | `i-erase-refused-retried` | a removal refused by `NoErasedLocation`: kept, retried at the next tick, `StoreError` shown once, removed when the refusal lifts |
| `inb_platform_store_cut` | `i-platform-store-cut` (INB-20) | the platform cut before its store and between store and `kept`: the boot releases the body again; the platform ends holding it |
| `inb_mailbox_keep_between_offers` | `i-mailbox-keep-between-offers` (core part) | a keeping client gets both cells accepted; a slow one gets `Kept` for the second and it is accepted after the signal; a cut between offers loses nothing |
| `inb_residue_cell_core` | `i-residue-cell-reported` (core part) | an H-05 cell is `Kept` (never `NoTag` or `NotCommitted`), so a client keeps it at the relay |
| `inb_removed_body_is_gone` | `i-removed-body-is-gone` (core part) | while held the body opens from the medium (P11); never in the raw dump; after the removal and after the next boot no record that opens holds it |
| `inb_accept_no_loss` | `i-accept-no-loss` (core part) | seeds 1 to 200 of offers, slow or skipped keeps, ticks and reboots, then a drain: every accepted body reached the platform; no id with two contents; no `Received` without `Accepted` |
| `inb_api_shape` | extra | `INBOX_ID_LEN` is the draft's Total; the default figure is the v0.3 line 687 bound; the H-05 and H-01 statuses exist |
| `inb_record_bound_per_profile` | extra | the draft §8.6.4 table against the code: largest content per profile, "every body" or the named budget, fullest hot bytes, slot above fullest |
| `inb_h04_config_refused_before_store_access` | extra (H-04) | a figure one under `hot_bound() + 12` is `CoreError::InboxConfig` with zero medium calls (reads counted); the minimum boots |
| `inb_kept_commits_nothing` | extra | `kept` leaves the dump and mutation count (checked on every `kept` call by the fixture) |
| `inb_second_body_never_overwrites` | extra | while X waits, Y is refused and X stays on the medium |
| `inb_inbox_off_releases_held_record` | extra | with the inbox off a held record is released as `Received`, not `Deliver`, removed after the mark; a new body is delivered as today |
| `inb_session_deleted` | extra (§8.6.6, effects only) | the body is erased with the session and never released; the status is not pinned (finding F1) |
| `inb_fuzz_no_panic` | extra (R9) | random bytes behind the 0x83 tag boot without panic; random frames to a node holding a body each get a disposition and release nothing |

Every unit that asserts a release also asserts, through `quiet_unless_accepted` or a direct check, that no `Received` appears in a call whose receipt commit did not return.

## Harness check (today's code)

A stand-in copy of `api.rs` (never committed) mapped the API onto the baseline node: inbox off, `Output::Deliver` read as `Received` with an empty id, `kept` and the three statuses `None`, `is_config_refusal` false, `BUILT = false`. In that mode an inbox assertion (`need!`) is recorded instead of failing, so every fixture step runs; a failing `premise!` or any other panic is a fixture fault. Result with `--test-threads 1`: **41 passed, 0 fixture faults**; unmet inbox assertions per unit:

| Unit | Unmet | Unit | Unmet |
|---|---:|---|---:|
| accept_no_loss | 1015 | mailbox_keep_between_offers | 16 |
| api_shape | 3 | never_kept_two_boots | 6 |
| boot_second_power_loss | 56 | off_by_default_is_unchanged | 0 (passes) |
| boot_then_carrier_without_tick | 12 | old_build_reads_0x83 | 0 (records today's side) |
| budget_refuses_before_commit | 10 | only_user_bodies_enter | 0 (passes) |
| config_change_keeps_the_body | 15 | platform_store_cut | 8 |
| cut_between_kept_and_removal | 8 | ram_halt_keeps_body | 7 |
| cut_every_receipt_step | 26, of which 12 "consumed but no boot released the body (lost)" | received_after_commit | 7 |
| cut_every_removal_step | 29 | record_bound_per_profile | 1 |
| destroy_io_releases_after_reboot | 2 (the S1A-1 loss: `NotCommitted`, entry consumed, nothing released) | refused_receipt_leaves_no_body | 9 |
| erase_refused_retried | 7 | removed_body_is_gone | 4 |
| fuzz_no_panic | 2 | residue_cell_core | 3 |
| h04_config_refused_before_store_access | 2 | second_body_never_overwrites | 4 |
| ids_unique | 20 | send_removal_poisons | 10 |
| inbox_off_releases_held_record | 5 | session_deleted | 2 |
| kept_commits_nothing | 4 | tick_removal_every_state | 17 |
| kept_then_next_commit_removes | 10 | two_receipts_in_a_row | 27 |
| kept_then_tick_removes | 5 | unkept_collision_tries_others | 6 |
| kept_wrong_or_stale_id | 9 | unkept_moves_nothing | 13 |
| | | unkept_not_removed_by_commits | 7 |
| | | unkept_refuses_before_trial | 11 |
| | | wrapper_strict | 4 |

What it showed of today's code: the receipt sweeps lose the body at the destroy step and beyond (S1A-1, 12 lost cases over the three receipts); every 0x83 variant, valid or not, is S-02 `SessionLost` with the record left on the medium, inbox "on" or off (today's build is the old build); control frames hold nothing and match the off twin; the draft §8.6.4 table agrees with the code's profiles and `hot_bound()`; the audit counts AEAD trials (`AeadTrial`) on an accepted frame, so H-05's zero is meaningful. The inbox-off digest (`OFF_GOLDEN` in `inb/config.rs`) was recorded in this run and reproduced in three later runs.

Every other conformance target compiles at the tip with `--no-run`: c7, c7_review_probes, c8, c8_api, c9, f0, m1, m1_rulings, m1_rulings_reads, m2, m2_constants, m2_heap_scan, m3, m4a, m4b, record_bounds_reader, s1, s1a, spec_reader, and the library. `rustfmt --edition 2021 --check conformance/tests/inb.rs` is clean. `make verify` was not run (brief).

**Frozen units with the inbox off.** The claim "no frozen unit changes with the inbox off" holds as far as can be checked before the build: every `NodeConfig` struct literal in the repository uses `..NodeConfig::new(..)` (`conformance/tests/c9/units.rs:144`, `crates/cairn-core/tests/holder_rng.rs:74`), so the new field compiles; no conformance test matches `Output`, `Status` or `CoreError` exhaustively; `conformance/tests/f0/codec.rs` calls `decode_state` and `decode_hot` directly, which still refuse 0x83 (note 11.2: the wrapper is split in `session/load.rs` before `decode_state`), and its strictness list (versions 0, 1, 2, 4, 0xFF) does not include 0x83; the s1a sweeps run with `NodeConfig::new`. No frozen unit of s1a, s1, c7, c8, c9, f0 or m1 to m4b is contradicted.

## Decisions for the controller

1. **Names the draft and note leave open**, pinned in the API target: `Status::NotHeld` for H-01 ("message not held", draft line 99), `CoreError::InboxConfig` for H-04 (no FailureId; draft line 102), `Status::InboxDiscarded` without a count for §8.6.6 (the note's round-1 text had `InboxDiscarded(n)`, line 727; no unit pins it). `Unkept`, `KeptReport { Marked, NotHeld }`, `InboxId`, `InboxConfig { record_plaintext_bytes }` follow the note (lines 279, 331, 392, 417).
2. **H-02 is shown as `Status::StoreError`**, once over two refused ticks, as today's poll refusal is shown (`node/carrier.rs` `polled`). The draft says "show once" without naming the status.
3. **H-01's count is pinned at the first body only.** "Once per session" (draft lines 93 and 99) does not say until when (a boot, a held body, forever). A second over-budget body's status is not checked.
4. **H-05 against K-04.** An over-long frame under a held tag while unmarked is K-04's (`Kept`, no `Unkept`), because the draft places H-05 "after the tag lookup and K-04".
5. **`Received.body` is the content without the application type byte**, as `Deliver` is today.
6. **The inbox-off regression is a golden digest** of a fixed transcript recorded at the baseline. It pins all of today's behaviour on that path, so a later milestone that legitimately changes inbox-off bytes (for example an S1 build) breaks `inb_off_by_default_is_unchanged` and needs this oracle re-frozen by its writer. The alternative, an on/off twin, cannot show "equal to today" once both run the new code. Accept the coupling, or rule that a re-recorded digest by a reviewer is enough.
7. **Hashed in this oracle**: the inbox draft (units read its wrapper, id and budget tables) and `crates/cairn-store/README.md` (the hot envelope layout is parsed from its line 188 block), besides the capabilities draft and the reused fixtures. s1a chose not to hash its slice draft; here the draft is §8.6 alone and every change to it should re-freeze the oracle.
8. **The halted-by-protocol case of INB-22 is pinned only in its reachable part** (finding F2); the replacing pairing, a later epoch and a retained epoch are not pinned (see "Not checked").
9. **`inb_send_removal_poisons` pins the store's order**, not the note's wording (finding F3).

## Findings against round 3 of the design

Most serious first. Each gives the text on both sides and the reading pinned (fail closed).

**F1 (medium). §8.6.6's status has no output channel.** Draft line 115: "Session deleted or replaced | its held body, marked or not; an unmarked body is shown before the deletion's commit". Note O-6 (line 570): "Deleting a session with an unmarked body discards it, shown." Code: `crates/cairn-core/src/node/rows.rs:264` `pub fn delete_session(&mut self, peer: &Fingerprint) -> Result<(), CoreError>` returns no outputs, and note 11.2 step 5 does not list a change to it. Pinned: the effects only (the body is erased with the session, never released after); the status is not pinned. **Blocked: needs a human** on whether `delete_session` gains outputs or the "shown" is dropped. A replacement (the `pairing` feature) has the same gap. **Answered 2026-11-29 (O-6, Bobby via CTO): shown, never refused** (`stages/00_design/output/decisions.md`); `delete_session` returns `Result<Vec<Output>, CoreError>`, pinned by `conformance/tests/inb_discard.rs`, `crates/cairn-core/tests/inb_discard_wiring.rs` and `crates/cairn-core/tests/inb_discard_replacing.rs` (unit INB-O6).

**F2 (low). The tick removal of a protocol-halted session is unreachable.** Draft line 63: the tick commits for every session holding a marked body "whatever the session's state (Pending, Paired, holding a boot RESYNC, halted by a protocol row, capped)"; note line 635 (`i-tick-removal-every-state`) names "protocol-halted". But the halting frame needs a receipt: with the body unmarked, H-05 refuses it (draft line 103); with the body marked, the halting receipt is "the first commit of that session that begins after the mark" (draft §8.6.3 item 6) and removes the body itself. Pinned: an unmarked body refuses the halting frame; after the mark, the halting receipt removes the body. The text is harmless but claims a state no unit can build.

**F3 (low). `i-send-removal-poisons` is wider than the store.** Note line 630: "a removing commit made by a `send` that poisons the store: after the reboot the body is released again, same id". Draft §8.6.3 item 8 (line 74): released again "after a cut in the removing commit before its record program". Store: the commit writes the key slot, the record, then destroys the old slot (`crates/cairn-store/src/commit.rs`, v0.3 §8 steps 1 to 4); an `Io` at the destroy leaves the new generation loadable, so the removal is durable. Pinned: released again for a fault at the first key write; not released for a fault at the destroy. The draft is right; the note's unit text should say "before its record program".

**F4 (low). Stale citation.** Note line 400: "`cairn-accept/src/driver.rs:439` to `:467` gains one `match` arm (INB-13)". At the baseline the match is at `driver.rs:472` to `:500`.

**F5 (info). Pending in RAM.** A promoting receipt whose table commit was refused leaves `Node::sessions()` showing `Paired` while the stored table still says Pending; the session loads Pending only after a boot. The Pending case of INB-22 is therefore built through a boot (`Dev::pending_open_r`, then the body's receipt, then a boot). Not a contradiction; recorded so the builder does not look for a Pending session in RAM after a refused promotion.

**F6 (product, outside I-U1).** With the inbox on, `crates/cairn-wallet-link/src/adapters/node.rs:281` reads only `Output::Deliver` and would never see or signal a `Received`, so the session would stall under H-05. `crates/cairn-delivery/src/outbox.rs:165` passes every non-frame output on a failed seal, which is right for `Received` but a send never emits one. Neither is in note 11.2's file list.

## Not checked without a build, or not pinned

- Every `need!` of the 41 units (the counts above) can only pass with the build.
- **Not reachable with these fixtures, not pinned:** a body under epoch 1 or a retained epoch (the fixtures seal under epoch 0 only; a two-node link would be needed), a replacing pairing (the `pairing` feature is not built for conformance), a statement emission commit while a body waits (ticks at 1, 60,001 and 200,001 ms commit nothing in the one-session fixture), the protocol-halted tick removal (F2), the §8.6.6 status (F1), H-01's count after the first, the order of releases across several sessions at one boot (one session holds a body in each fixture), an over-declared slot figure (draft §8.6.4: an `Io` at the record program; the in-memory medium has no slot limit).
- **Which session was tried** under H-05 with a shared tag: the audit's `AeadTrial` carries no session, so `inb_unkept_collision_tries_others` shows only that the frame was tried and released as s1's.
- **The removal sweep's split at e2** is judged against the medium (whether the record the boot loads still holds the body) plus the rule that a cut before the old slot's destroy must leave it; the exact e0/e1/e2 indices are those of the store's op log in the uncut run.

## What the checker's and the mailbox client's oracles must contain

**`cairn-accept` (I-U3, 6.2 of the note):** deliveries keyed by `(th, dir, epoch, counter)`; `AcceptedLost` (a body accepted and never stored by the platform after a drain); `IdConflict` (two contents under one id); `DeliveredTwice` and `DeliverBeforeCommit` as in round 2; `ReleasedAfterRemoval` (a release of an id after its removing commit returned, outside a rollback); `RemovedBeforeKept` (a record without the body committed while the body was unmarked); `UnkeptTried` (an AEAD trial or a commit for a session holding an unmarked body, which needs a per-session trial count as a test hook, since `AuditEvent::AeadTrial` names no session); the held-cell rule with `would_open`; `NotHeldLost` for over-budget bodies only; a harness platform with a durable store and cut points between `Received` and its store and between its store and `kept`; the driver's new `Received` arm; seeds 1 to 200 with the inbox on and platform store cuts; a held-out seed run.

**The mailbox client (S1-U1 fetch cycle, I-U3, INB-8, INB-20):** store and signal each released body before the next cell is offered; never delete a cell whose disposition is `Kept`; a cycle with two cells for one session (keeping client accepts both, slow client gets `Kept` for the second and accepts it in a later cycle); a cut between the two offers loses nothing; the m2 residue cell's `expired_total` at retention as an acceptance cell; the client recognises an id it already stored and signals again.

## Oracle freeze

`oracle_files.txt` lists the 14 hashed paths; `shasum -a 256 -c stages/02_build/loop/inb/oracle.sha256` must pass at every later tip. This file is not in the list, so the freeze line is added after the commit. `checklist.json` was generated with `python3.11 scripts/gen_checklist.py m7 --baseline 10dc804c9c0c83798eae22b172216221f35068fa --rules stages/02_build/loop/inb/rules.tsv`, `milestone` then set to `inb`: 41 units, all `pending`, every `test` naming a wrapper in `inb.rs`; it validates with `scripts/loop_state.py`'s `load_checklist`.

**`ORACLE_inb` = `5fb11d8`** (`5fb11d87881b3dd9b801c83d8dd0027f7684e967`, "oracle(inb): units for the inbox core (R7-C11, draft §8.6, note 11.1)", 2026-11-28, on `pqp/inbox-oracle`). Checklist 41 units, all `pending`. Not yet reviewed: the oracle review comes before the build.

## Build (I-U1, branch `pqp/inbox-build`, 2026-11-28, by the inbox build session)

Cut from `origin/pqp/inbox-oracle` with `origin/P=QP` merged (clean). The oracle, the draft, the store and every frozen file are untouched; the only frozen entry re-hashed is F0's `crates/cairn-core/src/error.rs` (`CoreError::InboxConfig`), recorded in `f0/progress.md`.

**State.** `cargo test --manifest-path conformance/Cargo.toml --locked --test inb`: 39 passed, 2 failed. The two failures are the same assertion, which the build cannot meet honestly (finding B1 below): `inb_received_after_commit` ("the receipt commit seals the hot record: []") and `inb_kept_then_tick_removes` ("the removal seals the hot record"). Every other assertion of both units is reached only after that one, so they are marked `blocked` in `checklist.json`; the other 39 are `done`. `--test f0` 47 of 47; s1, s1a, c7, c8, c9, m3, m4a, m4b pass; `cargo test -p cairn-core --features pairing,test-hooks --locked` passes with no existing test edited; the default-build m2 heap scan passes.

**After the second `origin/P=QP` merge (pull requests 67 and 68, clean, no conflict).** The inbox's status outputs now go through PR 68's `rows::push_shown`, so there is one helper for every status output; `Received` keeps its own builder over wiped stack. Re-run on the merged tree: `--test inb` 39 passed and the same 2 failed (B1); `--test m2_heap_scan` 22 of 22 in the default build, with `CARGO_INCREMENTAL=0` and with `--release`; `--test f0` 47 of 47; `cargo test -p cairn-core --features pairing,test-hooks --locked` exit 0; `shasum -a 256 -c` clean for inb, s1, s1a, c7, c8, c9, f0, m3, m4a, m4b; `make conformance-done` exit 0 (inb: 39 done tests pass); `make accept-smoke` exit 0, 0 conversations with violations in all five cells.

**Not done: `make verify`.** Pull request 69 (docs only) reached `P=QP` during the first verify run; that run was stopped, 69 was merged (clean), and `make verify` was run once on the merged tree. It exited 1 because the disk filled during compilation (`No space left on device` while compiling the cairn-store and cairn-core integration tests); no test ran or failed. After deleting the two incremental directories the volume had 1.4 GB free, below the brief's 1.5 GB floor, so the run was not repeated. Re-run `make verify` once with more free disk.

### Where the code is

- `crates/cairn-core/src/session/inbox.rs` (new): the held body (`HeldBody`, content in a `Zeroizing` buffer of exact size), the 0x83 wrapper's strict split and its encoding, the id, the mark, the H-05 and H-01 flags.
- `session/commit.rs`: `commit_and_release` and the legacy commit write the wrapper while the body is unmarked (or staged) and write the bare record after the mark; the body becomes held, or is removed and wiped, only when the store returned `Ok`. `roll_back` drops a staged body. `commit_removal` is the tick's hot commit.
- `session/receive.rs`: the content is staged after every decision row, immediately before the receipt commit, when the session is full, the type is 0x00 and the content fits the budget; H-01 otherwise (inbox on).
- `session/load.rs`: the wrapper is split before the unchanged `decode_state`; the body is put in the session before the boot RESYNC's commit.
- `node.rs`, `node/inbox.rs` (new), `node/rows.rs`, `node/carrier.rs`: the API target, H-04 at the top of `boot_with_audit`, the boot release, H-05 in the carrier loop, the release in the call, `kept`, and the removals at the start of `tick`.
- `crates/cairn-accept/src/driver.rs`: the one `match` arm (a harness error, `Event::MailboxFailed`, since the harness keeps the inbox off).

### Decisions the draft did not settle

1. **The undo point (INB-19) without a copy of the old body.** The new body is staged in a separate RAM slot (`incoming`) that only the receipt commit writes; it replaces the held body when that commit returns and is dropped (wiped) on any failure or roll-back. The held body and its mark therefore never change on a refused or failed receipt, and no second copy of a held plaintext is made for the undo.
2. **One place writes the wrapper.** Every session commit goes through `commit_and_release` (or, `test-hooks` only, the legacy commit), so sends, RESYNC emissions, statements, halting commits, the boot RESYNC and the tick's removal all carry or remove the body by the same rule; the store's own boot commit carries it because it re-commits the loaded bytes.
3. **Boot release position.** After all rows are loaded (every commit of this boot returned), each loaded session's `Received` is inserted where that session's own outputs begin, so it precedes its `Pending`, capability and halt statuses; sessions are released in table order. Pending and protocol-halted sessions that load release too; a row that does not load releases nothing.
4. **H-05 "once until a mark"**: a RAM flag per session, cleared by a mark; a reboot clears it with the rest of RAM, so the first H-05 after a boot is shown again.
5. **H-01 "once per session"**: shown the first time per loaded session (a RAM flag, so again after a reboot); the count is kept in RAM and read with `Session::inbox_not_held()`; it is not part of `Diagnostics` (that struct's shape is used by existing tests).
6. **H-02** has its own per-row flag, cleared by a successful removal, separate from the poll's refusal flag (otherwise a poll that succeeds in the same tick would show it again). A removal that stops the store is shown once as `StoreError` by that tick (H-03); later ticks find the store stopped and show nothing, as the poll does.
7. **The removal commit** is hot only (with the cold record only if a failed legacy commit left it dirty) and emits no audit event; it is made for every loaded session holding a marked body before the held boot RESYNCs are released and before any `poll_row`, and never for a session halted in RAM.
8. **`kept` on a session halted in RAM** marks it ("a loaded session holds a body under exactly that id"); no commit follows, so the body is released again after the reboot.
9. **H-04** is checked before the RNG startup test and before any medium call.
10. **Figures**: `MAX_CONTENT` (65,480) is computed from `FAST_LINK.max_frame`, `FRAME_OVERHEAD`, `DATA_RK_FIXED` and `APP_TYPE_LEN`, as the draft derives it, and a unit test checks it against the draft's figure; the wrapper's 11 bytes and the id's 41 are the field widths of the draft's tables; the default 11,932 is v0.3 line 687's own sum. The budget is computed at boot from `record_plaintext_bytes` and `hot_bound()`, never typed.
11. **Superseded 2026-11-29 by the O-6 ruling (unit INB-O6): the status is now output.** Original text: **Status::InboxDiscarded** exists for the API target and is never output (controller's ruling on F1: `delete_session` keeps its signature; the body is discarded in the deletion's commit and its RAM copy wiped with the row).
12. **Secret hygiene.** Every RAM copy of a held body is a `Zeroizing` buffer of exact capacity (the held slot, the staged slot, the wrapped hot bytes of each commit); the platform's copy in `Output::Received` is a vector of exact size; every `Received`, and every new status output (`Unkept`, `NotHeld`, the H-02 and H-03 `StoreError`), is built over wiped stack in a non-inlined frame (`node/inbox.rs`, as `push_shown` does after HSR-1).

### Findings against the oracle

**B1 (blocks two units). `AuditEvent::RecordSealed` is never emitted, and the core cannot emit it honestly.** `inb_received_after_commit` and `inb_kept_then_tick_removes` assert `got.sealed.contains(&dev.k.hot_id)`, where `sealed` collects `AuditEvent::RecordSealed { record_id, .. }` events (`inb/support.rs` lines 1091 to 1097). No build of `cairn-core` has ever emitted that event (`git log -S "AuditEvent::RecordSealed {" -- crates` finds nothing): `crates/cairn-core/src/audit.rs` line 13 says "`RecordSealed` belongs to the store, which has no hook", and `crates/cairn-core/README.md` lists it as known gap M2-F9. Its fields (`generation`, `key_digest`, `ciphertext_digest`) are known only inside `cairn-store`, which this unit may not change; emitting the event from the core would mean inventing those fields or reading wrapping keys back from the medium after every commit. Neither was done. Both units pass every assertion before that line in the order they run, and the medium shows the facts the line stands for (the receipt commit wrote a wrapped hot record: `dev.held(0)` holds the content under the id; the tick's commit removed it: `dev.held(0)` is `None` and `tick.mutated`). **Blocked: needs a human**: either the oracle's writer replaces the two `sealed` checks with a check on the medium (for example that the generation `stored_hot` loads advanced), or a store audit hook is ruled and built first (a store change, outside I-U1).

**B2 (note, not blocking). `Output` grows.** `Output::Received` carries a 41-byte id and a 32-byte peer by value, as the API target fixes, so every `Output` value is larger than before. The variants that do not fill it (`Carrier`, `Deliver`, statuses pushed directly rather than through `push_shown`) leave more unused bytes, which a move into the outputs vector copies from the stack (the mechanism of HSR-1). The default-build m2 heap scan passes; the HSR-1 planted-stack unit covers boot statuses only. A reviewer should decide whether the carrier and send paths need the same treatment.

## Round 2 (correction B1)

By the oracle's writer, who did not implement. Branch `pqp/inbox-oracle-r2`, cut from `origin/pqp/inbox-build` at `5bc0b37`. Nothing under `crates/*/src` changed (two scratch mutations were made and reverted, below).

**B1 confirmed.** `AuditEvent::RecordSealed` is defined at `crates/cairn-core/src/audit.rs:39`; line 13 says it "belongs to the store, which has no hook"; `crates/cairn-core/README.md` line 41 lists it as M2-F9 ("`RecordSealed` is never emitted: `cairn-store` has no audit hook"); `grep -rn RecordSealed crates/` finds only the definition and that comment, so neither the core nor the store emits it. The two assertions were the oracle's error: they could never pass on any honest build.

**What changed.** Only the two lines below, plus one additive fixture function: `inb/support.rs` gains `stored_hot_at` (the generation the next boot loads, with its hot bytes; `stored_hot` now calls it and is unchanged in behaviour).

| Unit | Old assertion | What it was meant to pin | New assertions (same place in the unit) |
|---|---|---|---|
| `inb_received_after_commit` | `need!(got.sealed.contains(&dev.k.hot_id), "the receipt commit seals the hot record")` | the receipt's commit of the hot record happened in the call that returned `Received` | (1) the medium's op log for the call contains a hot-record write (`Op::WriteRecord(hot_id)`) and a key-slot write; (2) the generation the next boot loads, read from the medium as the call returns and before anything else runs, advanced past the one before the call; (3) that generation's hot bytes begin with the draft's wrapper tag. The existing checks after it (content, epoch, counter, version-3 inner bytes, and the reboot releasing the same id) are unchanged |
| `inb_kept_then_tick_removes` | `need!(tick.sealed.contains(&dev.k.hot_id), "the removal seals the hot record")` | the tick's removal is a hot commit that returned | (1) the tick's ops contain a hot-record write and a key-slot write; (2) the loadable generation advanced; (3) its hot bytes begin with `codec::HOT_VERSION` (plain version 3, no wrapper). `held(0).is_none()`, the second tick and the reboot checks are unchanged |

Why this is at least as strong. The event, had it existed, would have said that a record was sealed for the hot id during the call. The op log shows the same write by record id. The generation check shows more: the commit *returned* (its key slot verifies and its record opens under it, which is what a boot loads), and it did so before `Received` left the call, because nothing runs between the call's return and the read. The form check pins *what* was committed (wrapped holding the body; or bare version 3 after the removal), which the event's record id could not. A commit that started but did not return is already pinned by `inb_cut_every_receipt_step` and `inb_cut_every_removal_step`.

**Against the build** (`CARGO_INCREMENTAL=0 cargo test --manifest-path conformance/Cargo.toml --locked --test inb`, tip `5bc0b37` plus this correction): **41 passed, 0 failed**. With `--nocapture` nothing is printed (no unit took a fallback branch; `inb_boot_second_power_loss` found mutations in the boot). Every other unit passed unchanged; none was adjusted. `rustfmt --edition 2021 --check conformance/tests/inb.rs` is clean.

**Sanity mutations** (scratch edits of `crates/cairn-core/src/session/inbox.rs` `hot_with_body`, each reverted with `git checkout --` before the next step; the tree holds neither):

1. The receipt does not write the staged body (`(Some(incoming), _) => incoming` made `return Ok(hot)`): `inb_received_after_commit` FAILS at the new line, "[inbox] the generation committed before `Received` returned is the wrapped form".
2. A marked body still rides in the next commit (the `if !held.marked` guard removed): `inb_kept_then_tick_removes` FAILS at the new line, "[inbox] the removal leaves plain version-3 bytes".

**Checklist.** The two units were `blocked`; they pass, so both are `done` (41 of 41 `done`; `load_checklist` validates). `oracle.sha256` re-hashed over the same 14 paths of `oracle_files.txt`; three changed (`inb/support.rs`, `inb/receipt.rs`, `inb/signal.rs`).

**Anything else the build showed about the oracle.** Nothing that fails or passes for the wrong reason. The build's decisions 3 to 6 match what the units pin (boot release first for its session, H-05 and H-01 shown once per boot, H-02 with its own flag and `StoreError`). B2 (the size of `Output`) is a review question for the build, not an oracle change. `make verify` was not run here.

**`ORACLE_inb` (round 2) = `febae31`** (`febae31afaa739b3d9eedd382252121b67388cb3`, "oracle(inb): correction B1, check the commit on the medium, not RecordSealed", 2026-11-28, on `pqp/inbox-oracle-r2`). Supersedes `5fb11d8`. `shasum -a 256 -c stages/02_build/loop/inb/oracle.sha256` passes at it.

**Erratum of 2026-11-29 (CTO night review N3; for the next oracle re-freeze).** Two comments in the frozen oracle describe the old `Node::delete_session` API and are now stale: `conformance/tests/inb/config.rs` lines 185 to 187 ("`Node::delete_session` returns no outputs (progress.md finding F2)") and `conformance/tests/inb/api.rs` lines 126 to 127 ("no unit pins it"). What is true now: `Node::delete_session` returns `Result<Vec<Output>, CoreError>`, and on Ok its outputs hold `Status::InboxDiscarded` for the peer when the deleted row held an unmarked body (and any discard still owed the peer; R7-C11 O-6, ruling of 2026-11-29 in `stages/00_design/output/decisions.md`). The behaviour is pinned by `conformance/tests/inb_discard.rs`, which is not frozen. The oracle still compiles and passes (`premise!(deleted.is_ok())`); the two comments are to be folded in at the next oracle re-freeze. The frozen files are not edited here.

**Erratum of 2026-11-29 (CTO night review M1; for the next oracle re-freeze).** `docs/spec-drafts/v0.4/inbox.md` is listed in `oracle.sha256`, so no agent amends it outside an oracle round. Its §8.6.6 (line 115) still says an unmarked body's discard is "shown before the deletion's commit". What is true now, by the O-6 ruling of 2026-11-29 and the build: `Status::InboxDiscarded` is shown once the removing commit has returned, and for R's promotion by the next call that shows the promotion (at the latest the next `tick`); nothing is shown when the commit outcome is unknown because the store stopped (a deletion, a replacing pairing or a promotion), or for a row that did not load. The design note's line (`stages/00_design/output/inbox_design.md` §7.5) is amended; the draft's line is to be amended at the next oracle re-freeze, before the text is frozen as v0.4 and before the inbox is switched on.

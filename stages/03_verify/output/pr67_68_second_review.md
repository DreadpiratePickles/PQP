# Second-session review of #67 (`b69d1d9`) and #68 (`036b6ed`)

Read-only. Diffs `b69d1d9^1..b69d1d9` and `036b6ed^1..036b6ed`. No cargo. Line numbers are at those commits.

Checked and not listed below: R9 panics on the new paths (slices are `get`-checked; `change_page` removes an entry only after `count >= 2` and an exact length check, `mailbox.rs` `ChaosState::change_page`). Commit-before-answer on PUT is unchanged (`relay.rs` `put` commits, then returns STORED). A duplicate PUT from `ChaosLink` runs the second `handle` to completion before the first answer is returned; the relay stores one cell (`relay.rs` digest match returns `dup` 1 with no second commit). `DeliveredTwice` is still a checker violation (`checker.rs:281`). S1B-6 is pinned by `g2_a_client_that_never_keeps_its_deleted_set_fails_the_cell`: `forget_deleted_set` (`mailbox.rs:637`) rebuilds the client without incrementing `client_epoch`, so `rebooted_before_reput` stays false and `classify` (`mailbox.rs:126-131`) returns `NeverDeleted`. S1B-10 is pinned by `the_shared_frame_bounds_are_the_codecs_bounds` (`CELL_OVERHEAD` / `MIN_FRAME_LEN` used by `seal_cell` and by `client.rs:342`). S1B-12's README sentences match the code (cell still opens; `recv_cap` in the clear; verifier compare vs identifier lookup). Boot status outputs all go through `push_shown` (`node.rs:265`, `rows.rs:96`, `99`, `108`, `110`, `126`, `133`, `142`, and `show` at `rows.rs:435`).

#67

## major — a `Kept` answer is not the first re-offer, so the audit both excuses a frame the cut did not consume and accuses a client that did re-offer

`crates/cairn-accept/src/driver.rs:1121-1126`. `CutRecord.first_reoffer` is written only for `Accepted` and `NoTag`. `Kept` and `NotCommitted` store `None`, and a later `NoTag` or `Accepted` then fills it. The client offers a `Kept` frame again in the same cycle (`crates/cairn-mailbox/src/client.rs:236`, passes at `222-246`). The core returns `Kept` when a tag is held and no entry opens (`crates/cairn-core/src/node/carrier.rs:108-114`). `classify` (`crates/cairn-accept/src/mailbox.rs:136-148`) then sees only the collapsed record.

Concrete state that is excused: a receipt cut whose entry is still held; the first `offer` after the reboot returns `Disposition::Kept`; a later `offer` of the same frame returns `Disposition::NoTag` (a sibling accept on a later pass dropped the tag); the end audit also returns `NoTag`. `first_reoffer` becomes `Some(NoTag)`. `classify` returns `LostAtCommit`. The cut did not consume the entry: `Kept` means nothing was committed. README line 56 says that first `NoTag` means the cut left the entry consumed.

Concrete state that is flagged: the same cut, and every post-reboot `offer` returns `Kept` only (the predecessor never arrives during the run, so the tag stays and the frame does not open). `first_reoffer` stays `None`. The end audit accepts another held cell first and then this frame is `NoTag`. `classify` at `mailbox.rs:143-148` returns `NotReoffered`. The client did offer the frame.

Test that would prove it: drive `Sink::offer` twice for one cut digest, first returning `Kept` and second returning `NoTag`, with the end offer `NoTag`, and assert the class is not `LostAtCommit`. The same driver with only `Kept` answers and an end offer of `NoTag` must not be `NotReoffered`. `the_audit_rule_sorts_each_held_cell` (`internet_audit.rs:187`) builds the `CutRecord` already collapsed, so it cannot see this. `the_honest_run_reaches_the_reput_excuse_and_the_first_reoffer_rule` (`internet_audit.rs:243-260`) only checks `LostAtCommit` count `> 0`. G1/F1 return `NoTag` before line 1120 (`driver.rs:1063-1074`), so they never record a `Kept`.

## minor — S1B-7: the last 64 requests still hold capabilities until the link is dropped

`crates/cairn-relay/src/link.rs:76-81` and `94`. `keep` stores `request.to_vec()`. Every PUT holds `send_cap` and every FETCH and DELETE holds `recv_cap` (`link.rs:15-16`). Eviction zeroizes the oldest entry; `Drop` (`link.rs:84-89`) zeroizes what remains. Until drop, `requests()` (`link.rs:63`) returns those bytes. The finding asked to drop the log or keep it behind a test switch.

Test that would prove the residual is gone: a link that has exchanged a PUT, dropped, and whose retained buffer is zeros before free, or a log that stays empty unless a test switch is on. `the_in_process_link_keeps_only_the_last_exchanges` pins the bound of 64 and would fail without `keep`. It does not read a capability and it does not fail if `zeroize` is removed.

## minor — S1B-8: the constant-time verifier scan has no test that fails if the early-exit compare comes back

`crates/cairn-relay/src/store.rs:218-229` compares every `recv_verifier` with `SecretBytes` equality (`secret.rs:38-41` is `ct_eq`) and does not stop at the first match. `find_by_recv_id` (`store.rs:211`) and `find_by_send_id` (`store.rs:215`) still stop at the first match; the relay README says so.

Test that would prove the new loop: a CREATE whose matching verifier shares a long prefix with an earlier queue must take the same number of full-word compares as a match in the last queue. `create_still_finds_each_queue_by_its_receive_verifier` checks answers only. Replacing the loop with `queues.iter().find(|q| &q.recv_verifier == verifier)` keeps those answers.

## minor — S1B-13: the chaos test does not show that a reversed page was refused

`crates/cairn-accept/tests/internet_audit.rs:268-280` sums `pages_reversed`, `pages_held_back` and `puts_duplicated` and asserts no violations. `ChaosLink` (`mailbox.rs` `exchange`) counts `permuted` before the client parses the page. A client that accepted a descending page and still delivered nothing twice would pass. The refusal is in `client.rs:164-168` (Q-06, sequence not strictly increasing). The driver treats `BadResponse` as progress only when `permuted` increased (`driver.rs` poll match on `ClientError::BadResponse`).

Test that would prove refusal: for a seed whose `pages_reversed > 0`, the poll returns `ClientError::BadResponse` and `deleted` for that cycle is 0. The current test fails if the counters stay 0, so removing the chaos fails it. Removing the Q-06 check need not fail it.

## minor — the lost-data-frame tally and the undelivered-message tally disagree on seed 900007, and nothing traces it

`crates/cairn-accept/README.md:59`. The new summary says 229 data frames were lost at a commit and 228 of 43,204 messages were not delivered, and that on seed 900007 a lost data frame's message was delivered anyway. `is_message` (`driver.rs` audit, frame byte 0 is DATA, DATA_RK or CHUNK) is what the summary splits on. No test asserts that a `LostAtCommit` cell's body is absent from `Delivered` events for that seed.

Test that would prove the summary: run seed 900007, and for each held cell with `class == LostAtCommit` and `is_message`, assert that cell's plaintext body is not in the delivered set. Today the sentence records the gap and stops.

## nit — S1B-9: `k_env` and `k_nonce` stay public

`crates/cairn-mailbox/src/cell.rs:109-117`. The diff adds comments. The functions stay `pub`. The frozen oracle units read them, which is why a `pub(crate)` change was not made. Nothing fails if a new caller outside the oracles reads them.

## nit — S1B-11: this diff adds no oracle unit for the client response checks

The review's probes already existed before `b69d1d9`. The finding left equivalent oracle units to the controller. No file under `conformance/tests/s1/` is in the diff.

#68

Boot status construction is covered by `push_shown` (`rows.rs:60-68`): `scrub_stack` (`session/place.rs`, `#[inline(never)]`, 16 KiB of zeros) then `push_built` (`rows.rs:65-68`, `#[inline(never)]`) which builds `Output::Status` and moves it into the vector. That is the same stack-reuse argument as `Node::install` (`rows.rs` `install` calls `scrub_stack` then `#[inline(never)] install_scrubbed`). It holds while `push_built`'s frame sits in the 16 KiB just wiped. The new unit is the check for the boot vector.

## minor — `boot_status_outputs_keep_no_stale_stack_at_any_offset` does not see the leak the finding measured in the default build

`conformance/tests/m2_heap_scan.rs:1680-1715`, needle at `m2_heap_scan.rs:33` (`NEEDLE_LEN` is 16). `stages/03_verify/output/heap_scan_rows_finding.md` section 6 says this unit passes in the default incremental profile even before the fix, because the plant does not survive into the slot, and section 4 says the same block then holds 8 bytes of the previous row's `x_0`, under the 16-byte needle. Section 7 says the pre-fix failure is `CARGO_INCREMENTAL=0` (offsets 0-8 and 28-31) and `--release` (offsets 12-24). `Makefile:36` runs the non-incremental profile once; `Makefile:35` runs `--release`. A default `cargo test --test m2_heap_scan boot_status_outputs_keep_no_stale_stack_at_any_offset` passes on the unfixed layout. The unit also only boots three Pending rows (`m2_heap_scan.rs:1705`). It does not emit Capability, StoreError, SessionLost, RePairInPerson or RngError, so an edit that built one of those with `shown` again would still pass this unit.

Test that would prove a short tail: plant `x_0` and scan for an 8-byte window, in the default incremental profile with the plant disabled, and fail when element tails match bytes 2-9 of the previous row's `x_0` (the hook dump in finding section 4).

## Other Output pushes (HSR-1 pattern)

## major — every `Output` built with `shown` or a struct literal still copies unused tail bytes from the stack slot into the vector, and the caller frees that buffer unwiped

Same input as the boot unit: a 32-byte secret in the dead stack (`leave_on_stack_at`), then the call below, then drop the returned `Vec<Output>`. `Output::Status` leaves 28 unused bytes on a 64-bit host (`rows.rs:54-56`); the finding's section 9 says `Carrier` and `Deliver` leave about 7. The boot unit never calls these functions. `push_shown` is not on any of these lines.

`install_scrubbed` (`rows.rs`, `#[inline(never)]`) is entered after `scrub_stack`, then runs `establish_full` and only then builds the outputs, so the slot is whatever that work left:

- `crates/cairn-core/src/node/rows.rs:245` — `alloc::vec![shown(peer, show)]` on the success path of every install.
- `crates/cairn-core/src/node/rows.rs:253` — `Output::Carrier` for I's hello after `poll_resync`.
- `crates/cairn-core/src/node/rows.rs:257` — `shown(peer, Status::StoreError)` when that `poll_resync` fails. Finding section 9 names this one.

`on_carrier` / `accepted` / `show_promotion` / `report_halt` (`carrier.rs`), no scrub on the way in:

- `crates/cairn-core/src/node/carrier.rs:122` — `StoreError` after a receipt error.
- `crates/cairn-core/src/node/carrier.rs:128` — `Capability` after a capability refusal.
- `crates/cairn-core/src/node/carrier.rs:175` — K-04 in `oversize`.
- `crates/cairn-core/src/node/carrier.rs:188` — `Capability` in `show_caps`.
- `crates/cairn-core/src/node/carrier.rs:207` — `Output::Deliver` of the body.
- `crates/cairn-core/src/node/carrier.rs:222` — `StoreError` when the promotion commit fails.
- `crates/cairn-core/src/node/carrier.rs:263` — `Status::Paired`.
- `crates/cairn-core/src/node/carrier.rs:268` — `Output::Controller` of RESULT paired.
- `crates/cairn-core/src/node/carrier.rs:292` and `:301` and `:320` — `Output::Carrier` in `release` and `release_next_held`.
- `crates/cairn-core/src/node/carrier.rs:466` and `:473` — `StoreError` from `tick`'s `polled`.
- `crates/cairn-core/src/node/carrier.rs:488` and `:490` — `RePairInPerson` and `StoreError` from `report_halt`.

`send` (`carrier.rs:345`) and `tick` (`carrier.rs:387`) return those vectors. Notices that go through `Node::show` are wiped; `show_promotion`, `release`, `polled`'s `StoreError` and `report_halt` are not.

Pairing wiring, after the ceremony's secrets:

- `crates/cairn-core/src/node/wiring.rs:311` — `status()` builds `Output::Status { peer: None, status }`.
- `crates/cairn-core/src/node/wiring.rs:665` — `Output::PairingLink` of a flight.
- `crates/cairn-core/src/node/wiring.rs:668` — `Output::Controller`.
- `crates/cairn-core/src/node/wiring.rs:684` — RESULT failed.
- `crates/cairn-core/src/node/wiring.rs:700` and `:702` — hello as `PairingLink` and `Carrier`.
- `crates/cairn-core/src/node/wiring.rs:706` — `status(...)` for Fail.
- `crates/cairn-core/src/node/wiring.rs:777` — `Output::Status` when `install` returns an error, built in `save` after `install`'s scrub has returned.

Test that would prove each line: the boot unit's offset loop (`m2_heap_scan.rs:1687-1714`) around `on_carrier`, `tick`, `send`, and `install`, asserting no freed block holds the 16-byte needle. Finding section 9 says these sites were not measured.

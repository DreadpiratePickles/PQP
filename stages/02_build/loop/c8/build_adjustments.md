# C8 build: existing tests adjusted (R7-C8)

Every test file outside the oracle that the U5 build changed, with the design note section 13 category it falls under (`stages/00_design/output/u5_capabilities_design.md`) and the c8 unit that now carries the old expectation. No test was deleted. Categories: (1) a body sealed by hand gains the type byte; (2) no user body before the exchange; (3) frame counts and positions move by the statements; (4) the hot layout; (5) an application that sizes bodies from the profile. Most changes go through the shared helpers: `complete_exchange` (real node ticks: I's statement, R's answer, I's answer), `forged_statement` (a peer played by hand states generation 1, acknowledging generation 1) and `caps_support::exchanged` (the state an exchange leaves, written into a session-level test's store, as the oracle's `m4b/limit.rs::exchange` does).

## Shared helpers

- `crates/cairn-core/tests/node_support/mod.rs`: `pair()` completes the exchange; adds `complete_exchange`, `complete_exchanges` and `forged_statement` (R7-C8, categories 2 and 1; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/wiring_support/mod.rs`: `exchange()` completes the exchange first; adds `complete_exchange`, `complete_exchange_at` and their node forms (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/caps_support/mod.rs` (new): `exchanged`, the stored state of a completed exchange for session-level tests (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-wallet-link/tests/support/mod.rs`: `pair()` completes the exchange; adds `complete_exchange` (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).

## Test files

- `crates/cairn-core/tests/m4b_review.rs`: sessions start exchanged; hand-sealed bodies gain the 0x00 type byte (R7-C8, categories 1 and 2; `c8-no-user-body-before-the-exchange`, `c8-old-build-peer-is-never-delivered`).
- `crates/cairn-core/tests/m4b_session.rs`: same as `m4b_review.rs` (R7-C8, categories 1 and 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/c7_followups.rs`: sessions start exchanged (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/m7_review.rs`: the exchange after each hello; a Pending R is promoted by I's statement, not a user message; four-trials and body-limit counts move by the statements; a tick after a refused hello releases the hello and the statement (R7-C8, categories 1 to 3; `c8-no-user-body-before-the-exchange`, `c8-statements-leave-only-at-tick`, `c8-no-body-above-peer-stated-maximum`).
- `crates/cairn-core/tests/m7_slice_review.rs`: promotion by a forged I statement; the exchange before user messages; a tick releases the hello and the statement (R7-C8, categories 2 and 3; `c8-no-user-body-before-the-exchange`, `c8-statements-leave-only-at-tick`).
- `crates/cairn-core/tests/m7_fix_review.rs`: `usable()` completes the exchange when the gate is shut (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/node.rs`: boot-RESYNC pacing counts only RESYNCs (statements also leave at tick); promotion is by I's statement, read from the statement R holds; the exchange before user messages; the capped-send test rewrites the send chain through the codec (R7-C8, categories 2 to 4; `c8-statements-leave-only-at-tick`, `c8-no-user-body-before-the-exchange`, `c8-statement-survives-reboot`).
- `crates/cairn-core/tests/node_promotion.rs`: promotion by I's statement (read from the statement R holds), then the rest of the exchange and a user message (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/node_refusals.rs`: hand-sealed bodies gain the 0x00 type byte; the exchange with a third node (R7-C8, categories 1 and 2; `c8-old-build-peer-is-never-delivered`, `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/node_fuzz.rs`: the exchange before the busy node's traffic (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/node_power.rs`: the proposal comes two user sends earlier (I's two statements are frames of the epoch) (R7-C8, category 3; `c8-statement-in-data-rk-through-the-exchange`).
- `crates/cairn-core/tests/node_ratchet.rs`: same as `node_power.rs` (R7-C8, category 3; `c8-statement-in-data-rk-through-the-exchange`).
- `crates/cairn-core/tests/node_rng.rs`: the exchange, then the proposal two user sends earlier (R7-C8, categories 2 and 3; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/rule_b.rs`: R's statement takes the first entry of its block 0, so one round fewer fills it (R7-C8, category 3; `c8-statements-leave-only-at-tick`).
- `crates/cairn-core/tests/boot_lease_power.rs`: the three exchange frames are released and delivered under the same watch as every other frame (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `crates/cairn-core/tests/wiring_replace.rs`: the delayed and promoting first frames are I's statements; the first user message follows the exchange, run after I's resend interval where a lost write lost R's RAM-held answer (R7-C8, categories 2 and 3; `c8-no-user-body-before-the-exchange`, `c8-lost-statement-is-resent`).
- `crates/cairn-wallet-link/tests/node_repair.rs`: the re-pair completes the new session's exchange (R7-C8, category 2; `c8-no-user-body-before-the-exchange`).
- `conformance/tests/m2_heap_scan.rs` (in `make verify`, not an oracle file): sessions start exchanged; the node scans complete the exchange; the outbox scan gets a peer node for the exchange (R7-C8, category 2; `c8-no-user-body-before-the-exchange`). Every scanned step and needle is unchanged.
- `crates/cairn-accept/tests/checker_sensitivity.rs`: the two planted faults are re-planted on other seeds (4009 for the dead direction, 4025 for the dropped RESYNCs), because the statements changed the traffic; the expected violations are unchanged (R7-C8, category 3; design note section 13, planted-fault tests).

## Must-not-weaken list

The halt, heap-scan, planted-fault, power-loss and commit-before-release tests keep every assertion; only the exchange is added before them, a body gains its type byte, or (planted faults) the seed moves. `wiring_replace::the_hello_goes_on_the_link_and_by_carrier_as_one_sealed_frame` and `wiring_pair::r_is_pending_until_the_hello_promotes_it` are not changed.

## Semantic change to note

Where a Pending R used to be promoted by I's first user message, it is now promoted by I's statement, because the K-09 receive gate refuses a user message from a peer whose statement R never accepted. Those tests (`node.rs::promotion_is_idempotent_when_the_table_commit_is_lost`, `node_promotion.rs`, `wiring_replace.rs::a_first_message_promotes_the_replacing_session_across_power_loss`, the promotion tests of `m7_review.rs` and `m7_slice_review.rs`) read the receipt's commit from the statement R holds, where they read a delivered body before, and then deliver a user message after the exchange.

## `cairn-delivery` tests (after the C9 re-freeze, `ORACLE_c9` = `ebcbf8f`)

None is an oracle file. Category 2 throughout (no user body before the exchange); the outbox rules are design note `u6_outbox_design.md`, "R7-C8 adjustment". C9 units carrying the expectations: `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once`, `c9-accept-commits-before-the-core-is-asked`.

- `crates/cairn-delivery/tests/support/mod.rs`: `node()` pairs I with a real R (hello delivered) and completes the exchange by three ticks (new `exchange`, `carry`, `seed_of`), asserting both gates open and nothing owed at I. Fixes `expiry.rs::an_entry_made_not_sent_is_shown_before_it_expires_at_retention_zero`, `order_and_refusals.rs::a_refused_erase_keeps_the_entry_listed`, `order_and_refusals.rs::seq_order_holds_across_freed_rows` and `sizing.rs::a_region_at_the_sizing_rule_never_refuses_a_full_outbox`; those four files are unchanged (R7-C8; `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once`).
- `crates/cairn-delivery/tests/review_probes.rs`: the simulated world exchanges after its hellos (asserting I's gates open to R and R2) and after each re-pairing, and R and R2 tick at every pump and settle round, their frames carried to I. p6 exchanges after its hello. Fixes p1, p3, p3b and p6; every violation and "each once" check is unchanged (R7-C8; `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once`).
- `crates/cairn-delivery/tests/sizing_power.rs`: the pairing and each re-pairing complete the exchange, and R ticks at every pump. New premise: the run with no power loss must hand over at least one sealed message frame and R must deliver at least one body, or the run is a wedge. Without it the sweep would pass on the queued path alone and stop covering the seal and `carried` mutations (C9B-1) (R7-C8; `c9-power-loss-at-every-write-boundary`).
- `crates/cairn-delivery/src/lib.rs` unit test `the_default_config_follows_the_design_note`: `max_body` is `233 - 21 - 33 - 1` (R7-C8; `c9-accept-commits-before-the-core-is-asked`).

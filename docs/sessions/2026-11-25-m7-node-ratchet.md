# 2026-11-25: the node on the ratcheting session (M7 slice)

Branch `m7/node-ratchet`, from `2d44889` (pull request 40's tip). Builder:
Claude Opus 5.5, as a subagent of the maintainer session.

## Log

- Read the specification sections, the plan (Section 7, Task 15), the rulings,
  `node.rs`, the session and pairing sources, the node tests, `cairn-accept`.
- Wrote `stages/02_build/loop/m7/legacy_removal.md` before changing code.
- Session and pairing refactor, node rewrite (`9e9947f`): `node.rs`,
  `node/rows.rs`, `node/carrier.rs`, `session/{create,load,legacy,hooks}.rs`.
- Ported the unfrozen tests; list and reasons below.
- New tests: `node_ratchet.rs`, `node_refusals.rs`, `node_rng.rs`,
  `node_promotion.rs`, `wiring_replace.rs`
  `a_first_message_promotes_the_replacing_session_across_power_loss`.
- Fourteen hand mutations of the node (CHUNK/ACK branch, `load_served` check,
  promotion retry in `poll_row` and `send`, reply withheld, halt mirror, halt
  report, `HaltedAtLoad`, `CapReleased`, `CappedAtLoad`, RNG block, held
  RESYNC first, held RESYNC cleared, capped pacing): 11 were caught by the
  first version of the tests, the other three by tests added for them
  (reply withheld, retry in `send`, held RESYNC cleared). All 14 are caught.

## Existing tests changed, each with its reason

| Test | Change | Reason |
|---|---|---|
| `epoch0`, `kept_derivations`, `m2_receive`, `m2_send_and_state`, `review_m2`, `review_m2_fix` | run with `test-hooks` | they call the legacy session calls; no assertion changed |
| `rule_b`, five session-level tests | run with `test-hooks` | same |
| `rule_b` `a_lost_boot_resync_heals_through_rules_b_and_g` | I runs with a failed RNG test; a twin runs with the ratchet | the ratchet step heals first; every assertion kept, "some mutation was cut" where epoch 0 lasts |
| `m4b_session` `reload_resumes_...` | `test-hooks`; twin `load_resumes_...` added | `reload` is legacy |
| `m4b_review`, three tests of legacy calls | run with `test-hooks` | they call legacy `send`, `recv`, or need `reload` to owe a RESYNC |
| `m4b_review` `reload`, `queue_key` | without the feature they use `load`, and the seeded conversation puts its RESYNC on the air | same assertions in both builds |
| `boot_lease_power` | the peer's 34 frames become a reboot and 20 (all assertions kept), and 34 as a second way | 34 frames of I now include a proposal, after which G8 owes R no boot RESYNC |
| `node` `a_capped_send_...` | later ticks may release byte-identical copies of the announced RESYNC, paced, nothing written | §7.6 "Send cap", plan line 994 |
| `node_power` `send_outputs_only_after_commit` | at least 4 mutations in place of 6 | one commit per call (plan 1.5); the legacy send made two |
| `node`, `node_support`, `wiring_*`, wallet link tests | `FullSeed`, `SessionRow` | types changed |
| `pairing_e2e` `new_session_maps_to_an_epoch_0_seed` | now `new_session_maps_to_a_full_seed` | `into_parts` removed; assertions kept, more added |
| `wiring_pair` `sixty_four_sessions_...` | the R seed carries `x_0` | a FullSeed for R needs it |
| `m2_support` | stored-record helpers moved to `hot_bytes` | the node tests use them in both builds |
| cairn-accept `demo` | 75 messages each way in place of 10 | long enough for two steps |

## Acceptance and M7-F1

- `cairn-accept` now counts ratchet steps per conversation and fails a cell
  whose long conversations never step. `make demo` exit 0, 2 steps.
- `make accept-smoke` exit 2: one `ProbeNotDelivered` (40% bursty, seed 4008).
  Not caused by the slice: the same script fails at `2d44889`, and over 1,000
  conversations of that cell the base has 8 such and this branch 3 (a subset).
  Details and options in `stages/02_build/loop/m7/progress.md`, M7-F1.
- M7-F1 is open and needs a ruling; no check was weakened for it.
- Base check: `2d44889` fails the same smoke cell at the same seed 4008.
- Gates at `c9b2016`: all exit 0 except `accept-smoke` (2, M7-F1); table in
  `stages/02_build/loop/m7/progress.md`. `make verify` run last (below).
- `make verify` at `72c5d5b`: exit 0 (run once). Pushed after `make push-check`.

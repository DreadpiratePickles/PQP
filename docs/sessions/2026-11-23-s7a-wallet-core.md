# 2026-11-23: S7a, the wallet-link core

Branch `s7/wallet-core`, cut from `main` at `1232ff8`. Builds the new crate
`crates/cairn-wallet-link` (Phase B of
`docs/superpowers/plans/2026-11-23-wallet-link-and-registry.md`) under the
owner's decision of 2026-11-23 (wallet-link code may start before G3; real
funds, release and safety claims still wait for G3 and G5). Unreviewed, test
keys only.

Loop check (rulebook principle 17): single pass. The checks are the crate's
tests and `make verify`; the work is one crate built test by test, not four
or more rounds of an executable oracle.

## Sources fetched

bitcoin/bips at commit `fdcd8024595bc1e97db73883e716dbb91627c371`: BIP-174,
BIP-143, BIP-173; the Bitcoin wiki "Protocol documentation" page (compact
size and transaction layout). URLs and SHA-256 are in the crate README, the
module headers and each `tests/vectors/` file. The vector files were extracted
by script from the BIP texts (no hex typed by hand).

## Done

- `protocol`, `ferry`, `psbt`, `address`, `signer`, `adapters::node`.
- Tests: B1 end state (100 pairs, 20% loss, four seeds, zero dead sessions,
  zero key reuse), BIP-174/143/173 vectors, property and fuzz tests of the
  codec, ferry and signer, the capped-send adapter test.
- Rulings 1 to 10 recorded in `stages/00_design/output/decisions.md`
  ("S7a wallet-link core, design rulings"). The owner's 2026-11-23 entry was
  only in the main checkout's working tree, so it is copied verbatim into this
  branch above the rulings.
- Dependencies: `k256` =0.14.0, `ecdsa` =0.17.0 (`der`), `ripemd` =0.2.0 and
  their RustCrypto tree; `cargo deny` passes.

## Findings for the core (not changed here)

- `cairn-core` never calls `ResyncControl::mark_capped`, so a capped session
  does not send the §7.6 capped RESYNC. A wallet that reaches the cap while
  the signer has nothing to send waits until the signer sends something. B1
  never reaches the cap (the signer's acks keep reports flowing).

## Not done

S7b: QR/UR, USB and BLE adapters, desktop demo apps, multi-carrier
simulation. Human crypto review (G3) of this crate.

## Review fixes (PR #26, PASS WITH FIXES)

- B1 (R9): response slot reserved; no slot means no signing (`LinkBusy`);
  signatures counted only after release. Tests
  `side_replies_leave_the_response_slot_free`, `a_full_link_signs_nothing`,
  `an_unsendable_signature_is_not_counted`.
- B2: `policy_refusals` gains the other-transaction non-witness UTXO case,
  plus duplicate prevout, zero amount, too many outputs, output and input
  sum above MAX_MONEY; `shown_with_another_digest_changes_nothing`.
- Ferry ids derived from the session (`ferry_for`, `Node::send_position`),
  enforced in `send_due`; `tests/node_ids.rs`.
- Each new test was checked to fail with its fix undone (a mutation script
  in the session scratchpad: every mutation killed).
- Rulings 11 to 13 in `decisions.md`.

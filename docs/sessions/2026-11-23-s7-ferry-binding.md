# 2026-11-23: S7a follow-ups, ferry binding and reboot redelivery

Branch `s7/ferry-binding`, cut from `main` after PR #26 (S7a). Two gaps the S7a
slice review left open (non-blocking), each fixed test-first.

## Gap 1: a re-pair made a stale ferry ack a request that never arrived

- Failing test first: `tests/node_repair.rs`,
  `after_a_re_pair_a_stale_ferry_never_acks_a_request_that_did_not_arrive`.
  Before the fix it failed with "the wallet recorded Delivered for a request
  that never arrived" (the new ferry's first id equalled the old one's).
- Fix: `Node::session_th` / `Session::transcript_hash` (read-only, the public
  pairing transcript hash `th`, kept from the cold record). `ferry_for` binds
  the ferry to `(peer, th)`. `send_due` returns `SendStop::Stale` and sends
  nothing for a ferry whose `th` is gone; the new `adapters::node::receive`
  feeds it nothing, and feeds no ferry the bodies of a frame that changed the
  session. Both replace the ferry (`Ferry::renew`, queued messages reported
  Failed; `Signer::renew_ferry` drops the request on screen).
- `after_a_re_pair_a_message_reaches_the_application_once` (via `receive`):
  checked by hand that the direct `on_body` path delivers the message twice in
  this case, which is why `receive` checks the session too. Ruling 14.

## Gap 2: a signer reboot shows a retransmitted request again

- Chosen: document as safe (ruling 15), no persistence.
- Failing test first: `tests/node_reboot.rs`. It failed with "the rebooted
  signer never showed the retransmitted request": the wallet already held
  partial acks for pieces the rebooted signer never saw, counted every piece
  acked and waited for a Done forever. `tests/ferry.rs`,
  `a_receiver_that_lost_its_pieces_gets_them_again`, failed the same way.
- Fix: when the held acks and a new partial ack together cover every piece,
  the sender takes that bitmap as the receiver's state and resends the rest.
- The test then pins the ruling: the request is shown again with the same id
  and digest, a Confirm without the fresh `Shown` signs nothing, the fresh
  Confirm signs once, the wallet gets one response.

## PR #27 review fix (blocking)

- Reviewer's reproduction kept as `node_repair::the_direct_path_delivers_once_after_a_re_pair`
  (three frames before the ferries, direct `delivered` + `on_body`); it failed
  with `["two", "two"]` before the fix.
- `Ferry::on_body` / `Signer::on_body` / `FerryHost::on_body` take the
  expected session (`Option<[u8; 32]>`); a mismatch is `FerryError::Stale`
  and changes nothing. All callers updated (unbound ferries pass `None`, node
  tests pass `session_th` read after `on_carrier`); `b1_node_link.rs`,
  `node_ids.rs`, `node_reboot.rs` adjusted.
- `receive`: the `before != after` check removed; a ferry is only built for
  the session `send` uses, so a frame that changed it always finds the host
  bound to the old one and the session check covers it.

## Gate

`cargo test -p cairn-wallet-link` green; clippy clean on the two crates.
`make verify` and `make push-check` results are in the PR.

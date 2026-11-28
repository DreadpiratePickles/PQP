# cairn-mailbox

> **Experimental: do not rely on this for safety.** AI-built and AI-checked
> only; no human cryptographer has reviewed it. The deterministic nonce under
> AES-256-GCM-SIV (open question C2) and three values from one `queue_secret`
> (C3) are open. Nothing here is deployed.

Status (2026-11-28): merged into `P=QP` by pull request 64 (plan unit S1-U1);
not on `main`. Reviewed once by a separate AI session
(`stages/03_verify/output/s1_build_review.md`): PASS WITH FIXES, no critical or
high finding open. Fixes for its findings S1B-5 to S1B-13 are on branch
`pqp/s1-u1-fixes`, merged with pull request 67 on 2026-11-28 and not itself reviewed. The path
exists only in one process over an in-process transport: there is no network
code and nothing is deployed.

The client side of the experimental internet slice, plan unit S1-U1
(`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`), under ruling
R7-C10. `no_std` with `alloc`, `forbid(unsafe_code)`, builds for
`riscv32imac-unknown-none-elf`. It owns no socket: it takes a `Transport` and a
`CoreSink`.

## What is built

- `cell`: the cell envelope of draft `docs/spec-drafts/v0.4/internet-slice.md`
  section 3. `CellKeys::derive` (`send_cap`, `k_env`, `k_nonce` from
  `queue_secret`, each `Expand(queue_secret, label, 32)`), `send_verifier`,
  `recv_verifier`, `cell_digest`, `seal_cell` (deterministic: nonce is the first
  12 bytes of `HMAC(k_nonce, LP(frame))`, AAD binds `send_id` and `cell_len`) and
  `open_cell` (E-01, E-02, E-03 in that order). Every label, size and rule cites
  R7-C10 in place; none is typed from memory. `SecretBytes` wipes `send_cap`,
  `k_env` and `k_nonce` on drop and compares in constant time.
- `wire`: operation and status codes, field sizes, request builders (CREATE, PUT,
  FETCH, DELETE) and a strict response parser, each constant cited to the draft
  table it comes from. The relay shares it. A response whose length is not
  exactly what its status and count give is malformed.
- `client`: `QueueClient::poll`, one fetch cycle of draft section 4.6 (served
  sessions only; pages with `after_seq`; open every cell; offer in sequence
  order; passes over kept frames while a pass makes progress, at most
  `max_cells`; one DELETE per page after every listed frame's disposition; the
  RAM deleted-digest set of the last 256 digests), and `put_frame`. A cell is
  deleted only if its frame returned `Accepted`, its digest is in the set, or
  the envelope refused it; never on `NoTag`, `Kept` or `NotCommitted`.

## What it does not give

- **A message can be lost at a power cut during its receipt.** With today's
  core, if the power is cut in the last step of the commit of a received frame,
  the new state is saved but the body was never released. The relay's copy can
  still be opened by the cell layer, but the core answers `NoTag` (its tag is no
  longer held), so the message cannot be recovered from it. The specification allows this (v0.3 §7.4). A
  persistent inbox is being designed to close it; it is not built.
- **No link handshake** (draft section 5), so no confidentiality or
  authentication of requests on the way to the relay: the transport is whatever
  the caller gives. Every FETCH and DELETE carries `recv_cap` in the clear, so
  anyone on the path between client and relay can read every cell's ciphertext
  and delete every cell, and every PUT carries `send_cap`.
- **No control messages, descriptors or generations**: the caller installs the
  queue identifiers and `queue_secret`.
- **No rotation, no CLOSE or DESTROY, no retention or lifetime handling, no
  mailbox region and no point M8**: the delete list is RAM only, so a cell
  accepted just before a power loss stays at the relay (draft 4.6 "Residue").
- **The relay sees who writes to which queue, and when**, and that a put repeats
  an earlier one (deterministic cells). It compares verifiers, not capabilities:
  it never holds a capability, only the hash of one.
- `CellKeys` hands out `k_env` and `k_nonce` through public accessors. The frozen
  oracle units read them (`conformance/tests/s1/cell_units.rs`, and the API
  target in `stages/02_build/loop/s1/progress.md` lists them), so they stay
  public; no other caller uses them (review S1B-9).
- A malicious relay can still withhold, reorder or erase cells.
- No Q-02 to Q-05 handling: a NOQUEUE, BUSY or RATE answer to a FETCH or DELETE
  is a `BadResponse`; a PUT reports them as `PutOutcome`.

## Dependencies (one line each)

- `cairn-core`: the `Disposition` the node returns for each frame (plan unit S1-U1a).
- `cairn-primitives`: HKDF, HMAC, SHA-256, AES-256-GCM-SIV and `SecretBytes`.
- `zeroize` (already in the tree, as in `cairn-core`): wipes the local buffers key derivation and request building leave behind.

The units, the vectors and the API target are in
`stages/02_build/loop/s1/progress.md`, `conformance/tests/s1.rs` and
`tests/vectors/` (protected; `tests/vectors/SOURCE.md`).

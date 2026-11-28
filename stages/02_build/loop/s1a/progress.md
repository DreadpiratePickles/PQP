# S1-U1a oracle: the receive disposition

Plan unit S1-U1a of `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`; draft `docs/spec-drafts/v0.4/internet-slice.md` §1.3; review finding S1D-4 and check (a) of `stages/03_verify/output/s1_draft_review.md`. Written by the oracle session, which does not implement. Branch `pqp/s1-u1a-oracle`, cut from `origin/P=QP` at `affb47c` (`affb47c8a43be56a007df9b77985a5608583ebe6`), which is the checklist baseline. Nothing under `crates/*/src` was changed.

## API target

The plan leaves the name to the implementer; this oracle fixes it so that it can compile. It is named only in `conformance/tests/s1a/api.rs`.

```rust
// cairn_core::node, beside Output and Status
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disposition {
    Accepted,
    NoTag,
    Kept,
    NotCommitted,
}

impl<M: Medium, E: Entropy> Node<M, E> {
    pub fn on_carrier_with_disposition(&mut self, frame: &[u8]) -> (Vec<Output>, Disposition);
}
```

Exactly these four variants, in this order, not `#[non_exhaustive]` (`api.rs` matches them exhaustively; `s1a-four-dispositions` checks the names and order against the draft's §1.3 table and the `Debug` form). `Node::on_carrier(&mut self, frame: &[u8]) -> Vec<Output>` keeps its signature and behaviour; every unit compares the two calls' outputs.

**The target does not compile until the build exists.** `cargo test --manifest-path conformance/Cargo.toml --locked --test s1a --no-run` today: first error line `error[E0432]: unresolved import \`cairn_core::node::Disposition\``, then `error[E0599]: no method named \`on_carrier_with_disposition\` found for mutable reference \`&mut Node<Gate, m3s::Seq>\` in the current scope`; the other five errors (three E0408 in one `match`, two E0277 on the call's tuple) follow from those two. With `api.rs` swapped for a stand-in (below) the same units and support compile with no error and no warning, so nothing else is missing.

## Files

- `conformance/tests/s1a.rs`: 27 one-line wrappers (`--exact <name>`), reusing `f0/support.rs`, `m3/support.rs` and `m4a/support.rs` read-only through `#[path]`, as `c8.rs` does.
- `conformance/tests/s1a/api.rs`: the only file naming the new API.
- `conformance/tests/s1a/support.rs`: the `Gate` medium (the in-memory medium behind a switch that refuses the key writes of one record id with `NoErasedLocation`, after letting a given number through: a refused commit that writes nothing and does not stop the store), the `Twin` (two identical nodes; `a` takes each frame through the new call, `b` through `on_carrier`; after every frame the outputs, the stored bytes, the mutation count, the session rows and the diagnostics must be equal), and the frame builders. Every size, code and label comes from the frozen v0.3 text, the capabilities draft or the slice draft through `cairn_conformance::spec`.
- `conformance/tests/s1a/units.rs`: the bodies.
- `stages/02_build/loop/s1a/`: `rules.tsv` (27 rule units), `checklist.json`, `oracle_files.txt` (9 paths), `oracle.sha256`, this file.

`checklist.json` was generated with `python3.11 scripts/gen_checklist.py m7 --baseline affb47c8a43be56a007df9b77985a5608583ebe6 --rules stages/02_build/loop/s1a/rules.tsv`, with `milestone` then set to `s1a`, as for C7 and C8: 27 units, all `pending`. It validates with `scripts/loop_state.py`'s `load_checklist`. No script and no Makefile line was changed: `scripts/conformance_done.py` finds milestones by globbing `stages/02_build/loop/*/checklist.json`.

Run, once the build exists: `make conformance MILESTONE=s1a`, or `cargo test --manifest-path conformance/Cargo.toml --locked --test s1a`. Not in `make verify`; `make conformance-done` runs only `done` units, so this pending target does not break it.

## Units

Every unit asserts its frames' outputs equal `on_carrier`'s on the twin, and that a frame that is not `Accepted` leaves every stored byte as it was (`Offer::expect`).

| Unit | Disposition asserted | What |
|---|---|---|
| `s1a-four-dispositions` | all four | the API's values are the draft §1.3 table's names, in order |
| `s1a-accepted-data` | Accepted, then NoTag | a statement and a user message in DATA; delivered once; each again finds no tag |
| `s1a-accepted-data-rk` | Accepted | a DATA_RK proposal (absorb 0) to a Pending R in Wait; no halt; consumed |
| `s1a-accepted-resync-and-reopen` | Accepted, Accepted | a fresh RESYNC commits; the byte-identical copy reopens the kept entry and writes nothing |
| `s1a-pending-promoted` | Accepted | a Pending R's first frame: shown Paired, row Paired; consumed |
| `s1a-no-tag-rows` | NoTag | M-01 (empty; one byte short), M-02, M-03, and an oversize frame whose tag no session holds; silent, nothing written |
| `s1a-m04-kept` | Kept | AEAD fails under a held tag; the frame as sealed is then Accepted |
| `s1a-k04-kept` | Kept | oversize under a held tag: shown once, nothing written; the entry still takes a frame |
| `s1a-chunk-and-ack` | NoTag | CHUNK and ACK under held tags; their entries are kept (decision 1) |
| `s1a-erasing-m-rows-accepted` | Accepted | M-05, M-06 (empty DATA; empty user content), M-07: erased, committed, consumed |
| `s1a-k-rows-on-receive` | Accepted | K-01, K-02, K-03, K-05, K-06, K-07, K-08, K-09: each shown as its row, nothing delivered, consumed |
| `s1a-halting-frame-accepted` | Accepted, then NoTag | R-01 at I: RePairInPerson; a later frame of the halted session finds no tag |
| `s1a-emission-failure-is-accepted` | Accepted | check (a) case 1: the fresh RESYNC reply's commit refused after the receipt commit; StoreError, no reply |
| `s1a-promotion-commit-failure-is-accepted` | Accepted | check (a) case 2: the promotion's table commit refused; StoreError; consumed |
| `s1a-halt-mirror-failure-is-accepted` | Accepted | check (a) case 3: the halt's table mirror refused; RePairInPerson and StoreError |
| `s1a-refused-receipt-commit` | NotCommitted, then Accepted | the receipt commit refused with nothing written; bytes identical; after the refusal is lifted, delivered once |
| `s1a-failed-receipt-commit` | NotCommitted, then Accepted | M-09: power fails at the receipt commit's first mutation; bytes identical; after a reboot, delivered once |
| `s1a-stopped-store` | NotCommitted, NoTag, Kept | after M-09 without a reboot: an acceptable frame is NotCommitted, an M-03 frame NoTag, an M-04 frame Kept; after a reboot, Accepted |
| `s1a-power-loss-data` | per cut | the sweep (below) for a delivered user message |
| `s1a-power-loss-promotion` | per cut | the sweep for a Pending R's promoting frame (receipt, then table) |
| `s1a-power-loss-data-rk` | per cut | the sweep for a DATA_RK proposal to a Pending R |
| `s1a-power-loss-resync` | per cut | the sweep for a fresh RESYNC, not capped |
| `s1a-power-loss-halt` | per cut | the sweep for a halting DATA_RK (receipt, then mirror) |
| `s1a-power-loss-erasing` | per cut | the sweep for M-05, M-06 and K-07 |
| `s1a-no-tag-and-kept-change-nothing` | NoTag, Kept | seven such frames after some history leave every stored byte as it was; the entries they named still accept |
| `s1a-one-disposition-per-frame` | the script's | a ten-frame script of every kind: one disposition per call, the one the script names |
| `s1a-fuzz-no-panic` | any | 1,500 seeded malformed frames (random bytes up to max_frame + 4; sealed frames flipped, cut, lengthened or retyped) and up to 23 unmodified ones: no panic, outputs equal, only an unmodified frame Accepted, every other frame changes nothing |

**The sweep.** For one committing frame, the uncut call makes `total` mutations. For every cut `n` from 0 to `total`, plain and torn (`n = total` means power is lost just after the call returned), on a fresh twin: arm the in-memory medium's `fail_at`, offer the frame, reboot, offer it again. "Consumed" means the second offer writes nothing and delivers nothing (a consumed RESYNC reopens its kept entry, which writes nothing). Asserted: a call that returned `Accepted` is consumed; `NoTag` and `Kept` never occur for these frames; a call that ran to its end (`n = total`) is `Accepted` and consumed, so there consumption is exactly `Accepted`; a plain cut at the first mutation writes nothing, is `NotCommitted` and leaves the frame acceptable; a frame not consumed is `Accepted` when offered again; the body is delivered at most once in total. Each sweep prints one line per frame kind: cut, disposition, consumed.

## Decisions for the controller

1. **CHUNK and ACK frames are `NoTag`.** Not settled by the plan or the draft. Today `on_carrier` returns for them right after the tag-lookup event, before any held entry is looked at or tried, and consumes nothing (`node/carrier.rs`, the `Chunk | Ack` early return). That is the position of M-03, so `NoTag`; `Kept` would say an entry was tried. Both keep the cell at a relay, so neither deletes more. Pinned by `s1a-chunk-and-ack`, `s1a-no-tag-and-kept-change-nothing`.
2. **"Consumed exactly when `Accepted`" holds only for a call that returned; a power cut inside the receipt commit may report `NotCommitted` and still consume.** The harness check showed it for every frame kind: the receipt commit is key slot, record, then destruction of the old key slot (three mutations; four when the cold record is written too). A cut at the destruction (plain or torn) fails the commit, so the call reports M-09 and returns `NotCommitted`, but the new generation is complete on the medium and the reboot loads it, so the entry is consumed. A device would not return from that call at all (power is gone), and if it did, keeping the cell is the safe direction: the next fetch finds no tag (`NoTag`) and the cell stays until its retention ends. So the oracle asserts `Accepted` implies consumed at every cut, and consumed exactly when `Accepted` only for the cut after the call; it allows `NotCommitted` with a consumed entry for a cut inside the receipt commit, and then checks the body is delivered at most once. Asking `NotCommitted` to mean "not consumed" at every cut would need a change to the store's commit order or a boot rule, which is outside S1-U1a. The brief's wording ("EXACTLY when ... `Accepted`") is therefore taken in this narrower sense; the controller should confirm it, or rule otherwise and the oracle is re-frozen.
3. **The slice draft is read but not hashed.** `s1a-four-dispositions` reads the four names from the §1.3 table of `internet-slice.md`. Hashing that draft would freeze every section that S1-U1 to S1-U7 still revise. If a later revision renames a disposition, that unit fails, which is the intended signal. The capabilities draft is hashed, as by C8 (the K-row units read it).
4. **An oversize frame whose tag no session holds is `NoTag`.** The capabilities draft's K-04 row requires the tag held; without it `on_carrier` is silent, as for M-03. Pinned in `s1a-no-tag-rows`.
5. **At a stopped store, frames refused before any commit keep their disposition**: M-03 stays `NoTag` and M-04 stays `Kept`; only a frame whose receipt commit would be tried is `NotCommitted` (`s1a-stopped-store`). The draft's `NotCommitted` row is "this frame's receipt commit failed or was not tried"; these frames have no receipt commit to try. Fail closed either way (all three keep).
6. **A rolled-back refusal after AEAD-Open (`Kept`) has no unit: unreachable on valid state.** `Plain::parse` returns no row other than M-06, and the other early returns between AEAD-Open and the receipt commit (`undo_point`, `erase`, `ratchet_frame`, `advance_recv_epoch`, `apply_ratchet`, `stage_hot`) fail only on internal errors no frame can cause on valid state; no test hook reaches one from a node. The fuzz unit would see one as a `Kept` that changes nothing, which it allows. As the plan says, recorded as unreachable.
7. **The emission-failure unit needs a fresh reply.** On a session that has sealed nothing since its last RESYNC, the reply to a capped RESYNC is the byte-identical retransmission (`release_decision`, `Applied::Again`), which commits nothing, so there is no emission commit to fail. The unit first sends one message (after the peer's statement acknowledges I's generation, so the exchange gate is open), then the capped RESYNC; the harness check confirmed two hot-record commits in that call.

## What was and was not checked without a build

**Harness check (temporary, removed before the commit).** A copy of `s1a.rs` whose `api` module was a stand-in: the same four-variant enum defined locally, and `receive` returning `(node.on_carrier(frame), None)`. With `None`, `Offer::expect` checks only the outputs and the stored-byte rule, not the disposition. All 27 units passed against today's code (0.26 s). It showed: every K-row is shown as its row; R-01 halts and is shown; the promotion is shown and the row is Paired; the three check (a) cases each show StoreError with the refusal hitting the intended record (global record for the table, hot record's second key write for the emission); a refused receipt commit and an M-09 leave every stored byte as it was and the frame is taken afterwards; every NoTag and Kept frame writes nothing; CHUNK and ACK keep their entries; the fuzz loop never changed a stored byte for a malformed frame. The sweep lines, `n` the cut, `t` torn, `+consumed` after the reboot:

```
a user message: 3 mutations; 0 0t 1 1t 2+consumed 2t+consumed 3+consumed
a promoting statement: 6 mutations; 0 0t 1 1t 2..5 (plain and torn)+consumed 6+consumed
a DATA_RK proposal: 7 mutations; 0 0t 1 1t 2 2t 3..6 (plain and torn)+consumed 7+consumed
a fresh RESYNC: 3 mutations; 0 0t 1 1t 2+consumed 2t+consumed 3+consumed
a halting DATA_RK: 6 mutations; 0 0t 1 1t 2..5 (plain and torn)+consumed 6+consumed
M-05, M-06, K-07: 3 mutations each; 0 0t 1 1t 2+consumed 2t+consumed 3+consumed
```

Existing suites: `cargo test --manifest-path conformance/Cargo.toml --locked --no-run` with every existing target (`c7`, `c7_review_probes`, `c8`, `c8_api`, `c9`, `f0`, `m1`, `m1_rulings`, `m1_rulings_reads`, `m2`, `m2_constants`, `m2_heap_scan`, `m3`, `m4a`, `m4b`, `record_bounds_reader`, `spec_reader`) compiles; no existing file changed. `cargo fmt --manifest-path conformance/Cargo.toml --check` passes.

**Not checked.** That the disposition assertions themselves hold once the build exists: the stand-in reports none. In particular the pinned values of decisions 1, 4 and 5, `Accepted` for the K-06 and K-08 statements and for the reopened RESYNC, and every per-cut disposition in the sweeps, are read from the code paths (`node/carrier.rs`, `session/receive.rs`, `session/window.rs`, `session/commit.rs`) and the draft, not run. The review's mutation pass (report `Accepted` before the commit; `Accepted` for M-04; `NoTag` for M-06) should be killed by, respectively, the sweeps' first-mutation cut and `s1a-refused-receipt-commit`, `s1a-m04-kept`, and `s1a-erasing-m-rows-accepted`; that too needs the build. The units assume the one installed session is row 0 (record ids 0 and 1, read from §8); the harness check's refusals hit, which confirms it.

## Oracle freeze

**`ORACLE_s1a` = `4e9335a`** (`4e9335a09168bb76a15d1b53cb98613f23ebc0fd`, "oracle(s1a): units for the receive disposition (plan S1-U1a, draft §1.3)", 2026-11-28, on `pqp/s1-u1a-oracle`). Checklist 27 units, all `pending`. `oracle.sha256` holds the 9 paths of `oracle_files.txt`; `shasum -a 256 -c stages/02_build/loop/s1a/oracle.sha256` must pass at every later tip. This file is not in the list, so the freeze line could be added after it. Not yet reviewed: the oracle review comes before the build.

## Build

2026-11-28, branch `pqp/s1-u1a-build`, cut from `pqp/s1-u1a-oracle`. All 27 units pass on the first run (`cargo test --manifest-path conformance/Cargo.toml --locked --test s1a`); checklist set to `done` for all 27. The oracle was not touched, and no oracle hash entry changed (no `lib.rs`, `error.rs` or `session/state.rs` edit).

How the value is computed. `commit_receipt` records on the frame's `Receipt` how far it got (`Reached`: `Untried`, `Tried`, `Done`), set as the commit runs. `Session::on_frame_traced` returns that with the result (`on_frame_shared` is now a wrapper over it, same behaviour). The node maps: `Ok` with a released frame (a commit that returned, or a reopened kept RESYNC) is `Accepted`; `Ok` with no release is `Kept` when an entry was tried (M-04) and `NoTag` otherwise; an error is `Accepted` if the receipt commit returned (the erasing rows and the commit that stores a halt), `NotCommitted` if it was tried and did not return, `Kept` if it was never tried (a refusal rolled back). CHUNK, ACK, M-01 to M-03 and an oversize frame with no held tag are `NoTag`; an oversize frame under a held tag is `Kept`.

Per-cut dispositions the sweeps produced (n is the cut, t torn; consumed means a second offer after reboot writes nothing):

```
a user message: 3 mutations; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3 Accepted+consumed
a DATA_RK proposal: 7 mutations; 0..2t NotCommitted; 3 and 3t NotCommitted+consumed; 4..7 Accepted+consumed
M-05, M-06, K-07: 3 mutations each; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3 Accepted+consumed
a halting DATA_RK: 6 mutations; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3..6 Accepted+consumed
a promoting statement: 6 mutations; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3..6 Accepted+consumed
a fresh RESYNC: 3 mutations; 0..1t NotCommitted; 2 and 2t NotCommitted+consumed; 3 Accepted+consumed
```

This is decision 2 as the controller confirmed it: a cut at the destruction of the old key slot reports `NotCommitted` with the entry consumed; the store was not changed. Nothing in the oracle looked wrong to the implementer.

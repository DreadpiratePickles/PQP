# S1-U1 oracle: the thinnest end-to-end internet path

Plan unit S1-U1 of `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`; ruling R7-C10 (`stages/00_design/output/revision7_rulings.md`); draft `docs/spec-drafts/v0.4/internet-slice.md` sections 3, 4.2 to 4.4 and 4.6. Written by the oracle session, which does not implement. Branch `pqp/s1-u1-oracle`, cut from `origin/pqp/s1-u1a-build` at `ecc2742` (`ecc2742d4d64c4f70db90c1c9c40db3e632c2df9`), which is the checklist baseline (it has the `Disposition` API this unit consumes). Nothing under an existing crate's `src`, no existing test, no `docs/spec/`, no `capabilities.md`, no existing `tests/vectors/` file and no existing `protected.sha256` entry was changed.

**Left out of S1-U1, and not tested:** the link of draft section 5, control messages and descriptor generations (the harness installs queue identifiers and `queue_secret` directly), CLOSE and DESTROY (ops 0x05 and 0x06), retention, lifetime, `remaining_s` and `expired_total` (the relay may fill them with anything), rotation. `Carriers::MESH` is the stand-in carrier bit; no outbox record changes.

## What was added

- `crates/cairn-mailbox/` and `crates/cairn-relay/`: compile skeletons (see "Skeletons" below), a README each (experimental, not built yet, no security claim, one line per dependency). `Cargo.lock`, `conformance/Cargo.toml` and `conformance/Cargo.lock` gain the two crates (path dependencies only; no registry crate is new). The Makefile's bare-metal line gains `--exclude cairn-relay`.
- `crates/cairn-mailbox/tests/vectors/`: `cell_vectors.txt`, `gen_cell_vectors.py`, `SOURCE.md`.
- `conformance/tests/s1.rs` (81 one-line wrappers) and `conformance/tests/s1/`: `api.rs` (the API target as signatures the compiler checks), `support.rs` (fixtures), `cell_units.rs`, `relay_units.rs`, `client_units.rs` (the transport units are in this file).
- `stages/02_build/loop/s1/`: `rules.tsv`, `checklist.json`, `oracle_files.txt`, `oracle.sha256`, this file.

Run, once the build exists: `make conformance MILESTONE=s1`, or `cargo test --manifest-path conformance/Cargo.toml --locked --test s1`. Not in `make verify`; `make conformance-done` runs only `done` units, so this pending target does not break it. `checklist.json` was generated with `python3.11 scripts/gen_checklist.py m7 --baseline ecc2742d4d64c4f70db90c1c9c40db3e632c2df9 --rules stages/02_build/loop/s1/rules.tsv`, with `milestone` then set to `s1` (as for `s1a`, C7 and C8): 81 units, all `pending`; `load_checklist` accepts it.

## API target

Exact enough to compile against; the skeletons meet it and `conformance/tests/s1/api.rs` pins each signature. Plain data, typed errors, no `unsafe`, no new dependency (`cairn-mailbox` uses `cairn-core` for `Disposition` and `cairn-primitives`; `cairn-relay` uses `cairn-mailbox` and `cairn-primitives`; both already in the tree). Error enums may gain variants and lose `NotImplemented` once unused: no unit matches them exhaustively. Placeholders marked below return a fixed value until built.

### cairn-mailbox (`#![no_std]`, `alloc`, `#![forbid(unsafe_code)]`, builds for `riscv32imac-unknown-none-elf`)

```rust
// cairn_mailbox::cell  (re-exported at the crate root)
pub struct CellKeys { /* send_cap, k_env, k_nonce: SecretBytes<32> */ }       // derive Debug
impl CellKeys {
    pub fn derive(queue_secret: &SecretBytes<32>) -> Result<CellKeys, DeriveError>;
    pub fn send_cap(&self) -> &SecretBytes<32>;
    pub fn k_env(&self) -> &SecretBytes<32>;
    pub fn k_nonce(&self) -> &SecretBytes<32>;
}
pub struct QueueShape { pub send_id: [u8; 16], pub cell_len: u16 }            // Clone, Copy, PartialEq, Eq, Debug
pub enum DeriveError { NotImplemented, Primitive }
pub enum SealError   { NotImplemented, CellLen, FrameLen, Primitive }
pub enum OpenError   { NotImplemented, E01, E02, E03 }                         // draft section 8.2 rows; all derive Clone, Copy, PartialEq, Eq, Debug
pub fn send_verifier(send_cap: &SecretBytes<32>) -> [u8; 32];                  // placeholder: zeros
pub fn recv_verifier(recv_cap: &SecretBytes<32>) -> [u8; 32];                  // placeholder: zeros
pub fn cell_digest(cell: &[u8]) -> [u8; 32];                                   // SHA-256 of the whole cell; placeholder: zeros
pub fn seal_cell(keys: &CellKeys, shape: &QueueShape, frame: &[u8]) -> Result<Vec<u8>, SealError>;
pub fn open_cell(keys: &CellKeys, shape: &QueueShape, cell: &[u8]) -> Result<Vec<u8>, OpenError>;

// cairn_mailbox::transport
pub enum TransportError { NotImplemented, Lost }                               // Clone, Copy, PartialEq, Eq, Debug
pub trait Transport { fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError>; }

// cairn_mailbox::client
pub trait CoreSink {
    fn serves(&self, session: u32) -> bool;                                    // Paired or Pending, not halted, not unavailable
    fn offer(&mut self, session: u32, frame: &[u8]) -> Disposition;            // cairn_core::node::Disposition
}
pub struct RecvQueue { pub session: u32, pub recv_id: [u8; 16], pub recv_cap: SecretBytes<32>, pub keys: CellKeys, pub shape: QueueShape }
pub enum CycleEnd { Drained, NotCommitted, NotServed }
pub struct CycleReport { pub end: CycleEnd, pub deleted: usize, pub envelope_refused: usize }
pub enum ClientError { NotImplemented, Link, BadResponse }
pub struct QueueClient { /* queue, max_cells, RAM deleted-digest set */ }
impl QueueClient {
    pub fn new(queue: RecvQueue, max_cells: u8) -> Self;                       // max_cells 1 to 16
    pub fn poll(&mut self, link: &mut dyn Transport, core: &mut dyn CoreSink) -> Result<CycleReport, ClientError>;
    pub fn deleted_set_contains(&self, digest: &[u8; 32]) -> bool;             // placeholder: false
    pub fn deleted_set_len(&self) -> usize;                                    // placeholder: 0
}
pub enum PutOutcome { Stored { dup: bool }, NoQueue, Quota, Backoff }
pub enum PutError { NotImplemented, FrameTooLong, FrameTooShort, Link, BadResponse }
pub fn put_frame(link: &mut dyn Transport, shape: &QueueShape, keys: &CellKeys, frame: &[u8]) -> Result<PutOutcome, PutError>;
```

`poll` is one fetch cycle (draft 4.6 steps 1 to 7). `put_frame` seals and PUTs one frame; it sends nothing for a frame outside 21 to `cell_len - 30` bytes.

### cairn-relay (host only, `std`, excluded from the bare-metal build)

```rust
// cairn_relay::store
pub struct CreateRequest { pub send_verifier: [u8; 32], pub cell_len: u16, pub quota_cells: u16, pub retention_s: u32, pub lifetime_s: u32, pub token: Vec<u8> }
pub struct StoredCell    { pub seq: u64, pub digest: [u8; 32], pub cell: Vec<u8> }
pub struct QueueRecord {                                                       // Clone, PartialEq, Eq, Debug
    pub recv_id: [u8; 16], pub send_id: [u8; 16], pub recv_verifier: [u8; 32], pub send_verifier: [u8; 32],
    pub cell_len: u16, pub quota_cells: u16, pub retention_s: u32, pub lifetime_s: u32,   // granted values
    pub requested: CreateRequest,   // the request as sent (draft 4.3 CREATE step 3)
    pub next_seq: u64,              // the number the next stored cell takes; starts at the draft's first number; never decreases
    pub cells: Vec<StoredCell>,     // increasing seq
}
pub enum Change { CreateQueue(QueueRecord), AppendCell { recv_id: [u8; 16], cell: StoredCell } /* sets next_seq = seq + 1 */, EraseCell { recv_id: [u8; 16], seq: u64 } }
pub enum StoreError { NotImplemented, Failed /* clean refusal: nothing changed; the relay answers BUSY */, Crashed { committed: bool } }
pub enum CrashPoint { BeforeCommit, AfterCommit }
pub trait Store {
    fn find_by_recv_id(&self, id: &[u8; 16]) -> Option<&QueueRecord>;
    fn find_by_send_id(&self, id: &[u8; 16]) -> Option<&QueueRecord>;
    fn find_by_recv_verifier(&self, verifier: &[u8; 32]) -> Option<&QueueRecord>;
    fn commit(&mut self, changes: Vec<Change>) -> Result<(), StoreError>;     // all changes atomically and durably, or none
}
pub struct MemStore { /* in memory */ }                                       // Debug, Default
impl MemStore {
    pub fn new() -> Self;
    pub fn fail_next_commit(&mut self);              // the next commit returns Failed, changing nothing        (placeholder: nothing)
    pub fn arm_crash(&mut self, point: CrashPoint);  // the next commit crashes the relay at `point`            (placeholder: nothing)
    pub fn commit_count(&self) -> u64;               // commits that reached the store                          (placeholder: 0)
    pub fn snapshot(&self) -> Vec<QueueRecord>;      // every queue, in creation order
}
impl Store for MemStore { /* as above */ }

// cairn_relay::relay
pub struct Policy { pub max_quota_cells: u16, pub refuse_create: bool }        // Clone, Copy, PartialEq, Eq, Debug; Default = { u16::MAX, false }
pub trait IdSource { fn draw_id(&mut self) -> [u8; 16]; }                      // recv_id and send_id come from here (the test gives a counter)
pub enum RelayError { NotImplemented, Crashed }
pub struct Relay<S: Store> { /* store, ids, policy, dead flag */ }
impl<S: Store> Relay<S> {
    pub fn new(store: S, ids: Box<dyn IdSource + Send>) -> Self;
    pub fn set_policy(&mut self, policy: Policy);
    pub fn restart(&mut self);                       // a crashed relay answers again, from what the store holds
    pub fn store(&self) -> &S;
    pub fn store_mut(&mut self) -> &mut S;
    pub fn handle(&mut self, request: &[u8]) -> Result<Vec<u8>, RelayError>;   // Crashed: no answer, and none until restart()
}

// cairn_relay::link  (the in-process transport; tests and the host harness only, never in a node image)
pub type SharedRelay = std::sync::Arc<std::sync::Mutex<Relay<MemStore>>>;
pub struct InProcessLink { /* shared relay, a request log and a response log */ }
impl InProcessLink {
    pub fn new(relay: SharedRelay) -> Self;
    pub fn lose_next_request(&mut self);             // never reaches the relay; exchange returns Lost                     (placeholder: nothing)
    pub fn lose_next_response(&mut self);            // the relay handles it; exchange returns Lost                         (placeholder: nothing)
    pub fn requests(&self) -> &[Vec<u8>];            // every request given to this link, lost ones included
    pub fn responses(&self) -> &[Vec<u8>];           // every response the relay produced for this link, lost ones included
}
impl Transport for InProcessLink { /* one request, one response; a crashed relay gives Lost */ }
```

`Relay::handle` takes and returns the wire bytes of draft sections 4.2 and 4.4, so the units build requests and parse responses themselves from the draft's tables. Queue identifiers come from the injected `IdSource`; no entropy source is needed in S1-U1 and no dependency is added. Wire facts the relay must follow, all read by the units from the draft: op codes and field sizes of the four request tables, the status codes of the responses table, the limits in the Description cells (token up to 64, `cell_len` at least 212, `max_cells` and `count` 1 to 16), the order of checks in section 4.3.

## Skeletons

Added, for `crates/cairn-mailbox` and `crates/cairn-relay`, with every function that needs behaviour returning its "not implemented" error (`DeriveError`, `SealError`, `OpenError`, `ClientError`, `PutError` and `RelayError::NotImplemented`, `StoreError::NotImplemented`, `TransportError::NotImplemented`). Placeholders that return no `Result` are listed in the API target above (verifiers and digest: zeros; `deleted_set_*`: false and 0; `MemStore` injectors do nothing, `commit_count` 0, `snapshot` empty; the in-process link's loss injectors do nothing). Both crates build; `cargo clippy -p cairn-mailbox -p cairn-relay --all-targets --locked -- -D warnings` is clean; `cairn-mailbox` builds for `riscv32imac-unknown-none-elf`. Why a skeleton at all: `conformance/Cargo.toml` needs a path dependency on each crate, and without the crates cargo cannot resolve the package, so every existing conformance target would stop building. `conformance/README.md` has no skeleton rule; the precedent is the F0 skeleton (`stages/02_build/loop/f0/progress.md`: bodies return `CoreError::NotImplemented`, placeholders documented in place). See decision 1.

## Units (81, all `pending`)

Constants: every size, op code, status code, limit and label is read from the draft's tables or ruling R7-C10's label table through `cairn_conformance::spec`; the known answers are in the vector file. Requests are built and responses parsed by `support.rs` from those tables, and the cell is forged there from the ruling's labels and `cairn-primitives` (`Indep`), so the relay and the client are checked against an independent reading of the wire.

**Cell envelope (18, `cell_units.rs`)**

| Unit | What |
|---|---|
| `s1-cell-derivations-known-answers` | `send_cap`, `k_env`, `k_nonce`, `send_verifier`, `recv_verifier` equal the vectors (also checks the vector header against the ruling and the draft) |
| `s1-cell-derivations-use-the-ruling-labels` | the six labels are the ruling's and prefix free; the crate equals an independent Expand and SHA-256 |
| `s1-cell-known-answers-at-212-and-a-larger-length` | seal equals the vector cell; open returns the frame; nonce, ciphertext, tag, digest; min, middle and max frame at 212 and 512 |
| `s1-cell-matches-the-independent-construction` | seal equals the forged cell for every frame length at four cell lengths |
| `s1-cell-round-trip-at-every-frame-length` | every length 21 to `cell_len - 30` at 212 and 512 round trips |
| `s1-cell-e01-wrong-length` | lengths 0, 1, 29, `cell_len` -1 and +1, 2x, a valid cell cut, extended or doubled, and another queue's longer cell: E-01 |
| `s1-cell-e02-every-byte-position-flipped` | every byte position, two flips, at 212 and 512: E-02 |
| `s1-cell-e02-other-send-id-cell-len-or-secret` | sealed under another `send_id` (each byte), another `cell_len` in the AAD, another `queue_secret`: E-02; the forge helper's honest cell opens |
| `s1-cell-e03-frame-len-below-the-minimum` | `frame_len` 0, 1, 2, 20 under a valid AEAD: E-03 |
| `s1-cell-e03-frame-len-above-the-maximum` | `frame_len` `cell_len - 29`, the body length -1, +0, +1, 0xFFFF: E-03; the maximum opens |
| `s1-cell-e03-a-nonzero-padding-byte` | every padding position of three frames dirty in turn, and a one-byte pad: E-03 |
| `s1-cell-open-checks-in-order` | E-01 before E-02 before E-03 |
| `s1-cell-open-does-not-recheck-the-nonce` | decision 4b: a valid cell with a nonce that is not the HMAC still opens |
| `s1-cell-is-deterministic` | same frame and queue, same cell (also with keys derived anew); one bit, a longer frame, another secret, another `send_id`: a different cell |
| `s1-cell-of-one-queue-opens-whatever-announced-it` | keys derived anew per announcement open every cell; the API has no generation (S1D-1) |
| `s1-cell-verifiers-are-separate-domains` | `send_verifier(x)` differs from `recv_verifier(x)` and from plain SHA-256 |
| `s1-cell-seal-refuses-what-it-must-not-put` | frame under 21 or over `cell_len - 30`: `FrameLen`; `cell_len` below 212: `CellLen`; the boundaries seal |
| `s1-cell-digest-is-sha256-of-the-cell` | `cell_digest` is SHA-256 |

**Relay (41, `relay_units.rs`)**: one unit per ordered check of draft 4.3, then store, quota, sequence and crash behaviour.

| Unit | What |
|---|---|
| `s1-relay-any-request-unknown-operation-is-size` | a first byte that is no operation, with any tail, and an empty request: SIZE, no state change |
| `s1-relay-any-request-shorter-than-its-fixed-part-is-size` | each op shorter than its fixed part: SIZE, also with a real identifier |
| `s1-relay-create-makes-a-queue-and-answers-created` | CREATED carries what was stored; one commit; first sequence number from the draft |
| `s1-relay-create-ids-are-independent-draws` | four distinct identifiers for two queues |
| `s1-relay-create-c1-token-and-length` | `token_len` over 64, a length byte that lies in both directions, a trailing byte: SIZE; a 64-byte token is accepted |
| `s1-relay-create-c2-field-ranges` | `cell_len` below 212, 0, `quota_cells`, `retention_s`, `lifetime_s` 0: SIZE; the smallest values are accepted |
| `s1-relay-create-c2-comes-before-c3` | an invalid request naming an existing queue is SIZE |
| `s1-relay-create-c3-equal-repeat-is-created-again` | an equal request: CREATED with the same identifiers, nothing created |
| `s1-relay-create-c3-repeat-after-a-policy-change-is-created` | after any policy change (S1D-10), the granted values as stored |
| `s1-relay-create-c3-a-different-request-for-the-same-queue-is-conflict` | each field differing in turn (and the token): CONFLICT, no change |
| `s1-relay-create-c3-comes-before-c4` | a conflicting request under a refusing policy is CONFLICT; an equal repeat is CREATED |
| `s1-relay-create-c4-policy-refusal` | a refusing policy: REFUSED, nothing stored; allowed later |
| `s1-relay-create-c5-policy-may-lower-the-quota-never-raise-it` | granted quota lowered, never raised, `cell_len` unchanged, the lowered quota enforced |
| `s1-relay-create-store-failure-is-busy-and-creates-nothing` | a failed commit: BUSY, nothing stored; a retry creates it |
| `s1-relay-create-c3-compares-as-requested-not-as-granted` | a request equal to the granted values is CONFLICT |
| `s1-relay-verifier-domains-are-separate` | a verifier hashed in the wrong domain at CREATE: the value does not work in the other role |
| `s1-relay-put-then-fetch-returns-it` | PUT, then FETCH returns it; one commit before the answer |
| `s1-relay-put-p1-unknown-or-wrong-capability-is-noqueue` | unknown id, one bit off id or capability, another queue's, the receive capability, `recv_id`, all zero: NOQUEUE |
| `s1-relay-put-noqueue-comes-before-size` | wrong capability with any cell length: NOQUEUE; right capability, short cell: SIZE |
| `s1-relay-put-p2-wrong-cell-length-is-size` | lengths 0, 1, -1, +1, 2x, and a longer queue's own length: SIZE |
| `s1-relay-put-p3-the-same-cell-twice-is-stored-once` | `dup` 1, state unchanged, no number used |
| `s1-relay-put-p3-comes-before-p4` | a held cell again at the quota is a duplicate, not QUOTA |
| `s1-relay-put-p4-quota-and-nothing-is-evicted` | QUOTA, nothing stored, nothing evicted; room only by DELETE |
| `s1-relay-put-p5-sequence-numbers-strictly-increase-from-the-first` | consecutive numbers from the draft's first |
| `s1-relay-put-sequence-numbers-are-never-reused-after-a-delete` | after deleting the highest, and after deleting all, and a deleted cell put again |
| `s1-relay-put-store-failure-is-busy-and-stores-nothing` | BUSY, nothing stored, no number consumed |
| `s1-relay-fetch-f1-size-checks` | length off by one, `max_cells` 0, 17, 255: SIZE, before the lookup; 1 and 16 accepted |
| `s1-relay-fetch-f2-unknown-or-wrong-capability-is-noqueue` | six wrong-capability forms: NOQUEUE |
| `s1-relay-fetch-does-not-delete` | the same cells again, byte for byte, no commit |
| `s1-relay-fetch-after-seq-skips-lower-cells` | `after_seq` at every held number, 0, `u64::MAX`, and a gap |
| `s1-relay-fetch-pages-and-terminates` | pages of 4, 4, 2, 0; lowest first; all cells |
| `s1-relay-fetch-returns-the-lowest-first` | `max_cells` 1 returns the lowest number; numbers follow arrival |
| `s1-relay-delete-d1-size-checks` | count 0, 17, count and entries disagreeing both ways, a trailing byte: SIZE, before the lookup; 16 accepted |
| `s1-relay-delete-d2-unknown-or-wrong-capability-is-noqueue` | five wrong-capability forms: NOQUEUE, nothing erased |
| `s1-relay-delete-needs-the-matching-seq-and-digest` | wrong digest, wrong seq, another cell's seq, seq 0: DONE 0, nothing erased (S1D-30) |
| `s1-relay-delete-ignores-unknown-entries-and-counts-the-erased` | unknown entries ignored, `n` the number erased, a repeat erases nothing, one entry twice erases once |
| `s1-relay-delete-commits-before-it-answers-and-failure-is-busy` | BUSY and nothing erased on a failed commit; one commit otherwise |
| `s1-relay-crash-between-create-and-its-answer` | a crash before and after the commit, then restart and retry: one request's state (identifiers aside); the committed ids are returned |
| `s1-relay-crash-between-put-and-its-answer` | the same for PUT: `dup` 0 or 1 on the retry, one request's state |
| `s1-relay-crash-between-delete-and-its-answer` | the same for DELETE: DONE 1 or 0 on the retry, one request's state |
| `s1-relay-a-crash-never-acknowledges-what-it-did-not-commit` | no commit reaches the store before a before-commit crash; both cells survive a restart |

**Client and transport (22, `client_units.rs`)**: the real in-memory relay over the in-process transport, a scripted fake for "offer to the core".

| Unit | What |
|---|---|
| `s1-client-deletes-a-cell-only-after-its-frame-was-accepted` | three Accepted frames: all deleted; every DELETE after the offer of every frame it names (event log) |
| `s1-client-never-deletes-on-notag-and-accepts-at-a-later-cycle` | NoTag keeps the cell and sends no DELETE; accepted at a later cycle, then deleted |
| `s1-client-never-deletes-on-kept` | Kept, three cycles: no DELETE |
| `s1-client-not-committed-ends-the-cycle-after-deleting-only-what-was-eligible` | refused envelope and an accepted frame deleted; the NotCommitted frame and what follows kept and not offered; requests are FETCH, DELETE only; a later cycle finishes |
| `s1-client-not-committed-first-deletes-nothing-and-sends-no-empty-delete` | nothing eligible: no DELETE |
| `s1-client-deletes-envelope-refused-cells-and-never-offers-them` | E-02 (flip, other `send_id`) and E-03 (padding, `frame_len` 20) cells deleted without being offered, even beside a NoTag cell |
| `s1-client-a-wrong-length-cell-in-an-answer-is-not-acted-on` | decision 4c: a CELLS answer with a short cell: `BadResponse`, nothing offered, nothing deleted |
| `s1-client-deleted-digest-set-deletes-a-reput-cell-without-offering-it` | a re-put cell whose digest is in the set is deleted, not offered |
| `s1-client-deleted-digest-set-holds-the-last-n-digests` | N from the draft (256): the oldest falls out, is offered again and kept; the newest is not offered |
| `s1-client-deleted-digest-set-is-ram-only` | a new client offers a re-put cell again (NoTag, kept) |
| `s1-client-passes-reoffer-kept-frames-while-a-pass-makes-progress` | reverse chain: offers are exactly c3 c2 c1, c3 c2, c3; one DELETE after the passes |
| `s1-client-passes-stop-when-a-pass-makes-no-progress` | offers c2 c1 c3, c2 c3 and no third pass; the unaccepted cells stay |
| `s1-client-passes-never-exceed-max-cells` | pages of `max_cells` 2, 3, 5 in worst order: `k(k+1)/2` offers, all deleted |
| `s1-client-pages-with-after-seq-and-keeps-cells-across-cycles` | `after_seq` 0, 2, 3; cells kept across cycles until their predecessors came |
| `s1-client-does-not-fetch-a-session-the-node-does-not-serve` | unserved: no request at all, `NotServed`, nothing deleted; served later: fetched |
| `s1-client-never-puts-a-frame-longer-than-the-cell-allows` | too long and too short: an error and no request; the boundaries are stored |
| `s1-client-put-reports-duplicate-quota-and-noqueue` | `Stored{dup}`, `Quota`, `NoQueue`; the stored cell is the R7-C10 cell |
| `s1-client-a-link-failure-on-fetch-acts-on-nothing` | a lost request, a lost response: `Link`, nothing offered or deleted; the next poll works |
| `s1-client-a-lost-delete-never-loses-or-over-deletes` | a lost DELETE answer loses nothing and offers nothing twice; a lost DELETE request never deletes a NoTag cell |
| `s1-client-put-retry-after-a-relay-crash-stores-the-cell-once` | crash after the commit: the retry is a duplicate; crash before: it stores |
| `s1-transport-carries-one-request-and-one-response` | the in-process link's logs |
| `s1-transport-loses-requests-and-responses-on-demand` | faults are one-shot; a crashed relay gives `Lost` until restarted |

(That is 18 + 41 + 22 = 81.)

## The vectors

`crates/cairn-mailbox/tests/vectors/cell_vectors.txt` (plain `key = hex`, no new conformance dependency): two derivation sections and six cells (frame of the minimum 21 bytes, a middle and the maximum, at `cell_len` 212 and 512). HKDF, HMAC and SHA-256 by the `python3.11` standard library; AES-256-GCM-SIV by the system OpenSSL through `ctypes` in `gen_cell_vectors.py`. **Self-check: 26 of 26 AES-256-GCM-SIV cases recorded in `crates/cairn-primitives/tests/vectors/aes_256_gcm_siv_rfc8452.json` were reproduced (seal and open) before anything was written; every cell was also opened with OpenSSL.** The header records `OpenSSL 4.1.0 23 Oct 2026`, the SHA-256 of the library file (no path), and the SHA-256 of the draft, the rulings file and v0.3. No size, label or parameter is typed in the script; it reads them from the draft, the ruling and v0.3 and stops if the text is not as expected. Script SHA-256 and the exact command are in `SOURCE.md`. The script never embeds a library path: it takes `CAIRN_LIBCRYPTO`, else the `lib` directory beside the `openssl` on `PATH`, else the usual library names, and never opens the macOS system stub (which aborts the process). `gitleaks` found nothing in the vector directory; no ignore entry was added.

## Checks that were possible, and what they showed

1. **A throwaway reference implementation, not committed.** To check the oracle itself, the oracle session wrote a reference implementation of both crates (about 500 lines, kept outside the repository) and ran all 81 units against it: **81 passed**. Then 24 mutants of it (delete on NoTag; delete the page before offering it; ignore `serves`; evict on quota; reuse sequence numbers after a delete; quota before duplicate; PUT length check before the lookup; AAD without `cell_len`; DELETE ignoring the digest; no deduplication; a single pass; keep going after NotCommitted; set bound 255; open without the padding check or the `frame_len` minimum; CREATE compared as granted; FETCH inclusive of `after_seq`; FETCH ignoring `max_cells`; the deleted-set check skipped; no deletion of envelope-refused cells; the link ignoring a lost response; a crash that does not apply; BUSY never; the receive or send domain accepted for the other) were each run: **every one was killed**, after two surviving mutants led to two new units (`s1-relay-create-c3-compares-as-requested-not-as-granted`, `s1-relay-verifier-domains-are-separate`). This is the oracle author checking its own units; the review session should repeat a mutation pass against the real implementation. The skeleton files were then restored from git; nothing of the reference is in the tree.
2. Against the skeleton: `cargo test --manifest-path conformance/Cargo.toml --locked --test s1` gives 0 passed, 81 failed. `python3.11 scripts/conformance_done.py --list s1`: `pass 0, not-implemented 79, fail 2, missing 0`. The 2 are `s1-cell-verifiers-are-separate-domains` and `s1-cell-digest-is-sha256-of-the-cell`, which fail on the placeholder zeros; every other unit stops at a "not implemented" error.
3. `cargo test --manifest-path conformance/Cargo.toml --locked --no-run`: every target (the 20 listed by cargo, `s1` and `s1a` included) compiles with no warning. `cargo fmt --check` and `cargo fmt --manifest-path conformance/Cargo.toml --check` pass; clippy `-D warnings` for the two crates (the `make verify` workspace line, restricted to them) is clean; `cargo build -p cairn-mailbox --target riscv32imac-unknown-none-elf --locked` succeeds.

## Acceptance cell `internet-basic`: specified here, not written as tests

Why not tests in `crates/cairn-accept/tests/`: the harness has no carrier option, `Scenario` and `Outcome` are built as struct literals by existing tests and by `driver.rs`, and `src` is the implementer's. A test file naming an API that does not exist would not compile, and every file under `tests/` is compiled by `cargo clippy --workspace --all-targets` and `cargo test --workspace` (lines of `make verify`), so it would break the gate on this branch until the build. So the implementer writes these first, as the first commit of the cell (red for the missing feature), before the carrier option:

1. **API (the implementer's names; existing signatures unchanged).** A carrier choice (`Carrier::Sim` is today's behaviour and what `run` and `run_with` use; `Carrier::Mailbox`) taken by a new entry point such as `run_carrier(&Scenario, verbose, Carrier) -> Outcome`. No existing test file is edited; if one cannot stay unchanged, stop as "Blocked: needs a human".
2. **What the mailbox carrier does.** One relay (`cairn_relay::Relay<MemStore>`, ids from a counter) per conversation, one queue per direction created by the harness through the in-process transport, with `cell_len >= max_frame + 30` of the receiving side's profile (plan S1-U1 "Cell length"); the harness draws `queue_secret` and `recv_cap` from the scenario's own seeded stream (never from a node's entropy) and installs each side's queue through a test hook (no control messages). Frames a node releases go through `put_frame`; QUOTA and Backoff leave them in a harness RAM queue retried at the next poll. Each side polls its receive queue with a `QueueClient` whose `CoreSink` calls `Node::on_carrier_with_disposition` and whose `serves` is the session state (Paired or Pending, not halted). A node's power loss and reboot rebuild its `QueueClient` (the RAM set is lost) and keep the relay as it is. The relay replaces the per-direction `cairn-sim` channel; `Carriers::MESH` is the stand-in bit; the lossy channel and its loss model are not used by this cell.
3. **The cell.** 200 seeded conversations (`generate(seed, Cell{loss_pct: 0, bursty: false})`, seeds 1 to 200), both directions, the existing power losses on either node, the lossless drain and one probe each way, and the ratchet: long conversations step as in the existing cells. Passes when no conversation has a violation of the existing checker's invariants (unchanged: no entry sealed twice, no body delivered twice, every Deliver matched by an `Opened` event of that call, both probes delivered, no session halted, ratchet steps) and the new one in item 4.
4. **The end audit.** At the end every relay queue is empty except kept cells whose frame the checker's audit shows was already accepted: for each held cell, open it with the queue's keys and check that its frame was among those the core accepted (the driver records each offered frame's digest and the `Disposition` returned). Each such cell is listed with its seed. A held cell whose frame was never accepted is a violation (a new `Violation` variant, for example `CellNeverAccepted`).
5. **Planted faults (a fault enum on the driver, as `LinkFault` and `DrainFault` are).** `DeleteBeforeCommit` (the client sends DELETE for a page before offering it): must fail the cell. The implementer finds, as `checker_sensitivity.rs` does, the first seeds where a seeded power loss falls inside a receive so that the fault loses a frame (a probe not delivered, or a held cell never accepted), and pins them. `DeleteOnNoTag` and `FetchUnserved` are killed by units already (`s1-client-never-deletes-on-notag-and-accepts-at-a-later-cycle`, `s1-client-does-not-fetch-a-session-the-node-does-not-serve`, with the order unit `s1-client-deletes-a-cell-only-after-its-frame-was-accepted` for the first); the plan allows "fail the cell or a unit", but a planted fault at cell level for each is better if the implementer finds seeds that bite. The existing checker faults (`LinkFault`, `DrainFault`) must still fail as today.
6. `make accept-smoke` gains the cell at its smaller size (four cells today, five after).

## Decisions for the controller

1. **Skeleton crates added, workspace files edited.** `conformance/README.md` has no skeleton rule; the precedent is the F0 skeleton. The two crates are needed for `conformance/Cargo.toml` to resolve (see "Skeletons"), so `Cargo.lock`, `conformance/Cargo.toml`, `conformance/Cargo.lock` and the Makefile's bare-metal line (`--exclude cairn-relay`) changed. The workspace gate lines still compile them. `scripts/check_baremetal_graph.py` was not touched (protected): its `cargo tree` line does not exclude `cairn-relay`, which is harmless for its frodo scan, but the controller may want `--exclude cairn-relay` there for consistency. If the controller reads the rules as forbidding the skeleton, revert the three files and the two crates; the units then cannot compile (first error would be `error[E0432]: unresolved import` on `cairn_mailbox`).
2. **The acceptance cell is specified, not coded** (see above, and why).
3. **Vector format and protection.** Plain text, not JSON, so the conformance package gains no `serde_json`. `**/tests/vectors/**` in `stages/02_build/loop/protected_paths.txt` already protects the new directory for the loop. `protected.sha256` and `scripts/check_protected.py` cover only `crates/cairn-primitives/tests/vectors` (`VECTOR_DIR`), and adding to it is not a documented procedure, so no entry was added: the controller decides whether to add `cell_vectors.txt` and `gen_cell_vectors.py` to the manifest. `.gitleaks.toml`'s allowlist covers only the primitives' `.json` vectors; the new files needed no entry (scan clean). The vector header's draft and rulings hashes are informational; `s1-cell-derivations-known-answers` and `s1-cell-known-answers-at-212-and-a-larger-length` re-check the header's labels and sizes against the ruling and the draft at test time.
4. **Points the plan, R7-C10 and the draft leave open, pinned by the reading that deletes less and delivers nothing on failure:**
   a. `seal_cell` refuses a frame under 21 bytes (`FrameLen`) and a `cell_len` under 212 (`CellLen`): such a cell would be an E-03 or break draft 2.4. (`s1-cell-seal-refuses-what-it-must-not-put`.)
   b. `open_cell` does not recheck that the nonce is `HMAC(k_nonce, LP(frame))`: draft 3.3 lists three open failures and the nonce is not among them. (`s1-cell-open-does-not-recheck-the-nonce`.) The controller may prefer a fourth row; then this unit changes.
   c. **E-01 cannot be reached through a well-formed CELLS answer** (draft 8.3 Q-06: a cell of the wrong length closes the link and acts on nothing). The codec returns E-01 for any wrong-length cell; the client treats a CELLS answer whose length does not fit `count x (8 + cell_len)` as `BadResponse`: nothing offered, nothing deleted. (`s1-client-a-wrong-length-cell-in-an-answer-is-not-acted-on`.) This deletes less than treating it as E-01.
   d. **Passes (draft 4.6 step 5, "at most `max_cells` passes").** The first offer counts as pass 1, so at most `max_cells` offers of any one frame in total; a pass re-offers only frames that are still kept; passes continue only while the last pass made a frame `Accepted`. (A page of `max_cells` cells in the worst order needs exactly that many passes, so the bound is exactly sufficient.) Pinned by exact offer sequences.
   e. An empty delete list sends no DELETE (the draft's `count` is 1 to 16). A page holds at most `max_cells` (at most 16) cells, so one DELETE per page.
   f. A queue whose session is not served: `poll` returns `Ok` with `CycleEnd::NotServed` and sends nothing.
   g. After a lost DELETE the client may keep its list and retry or let the cell stay (the draft's residue); the units pin only that nothing is over-deleted and that a NoTag cell is never deleted.
   h. The relay commits once per state-changing request (`commit_count` rises by 1 for CREATE, PUT and a DELETE that erases); refused, duplicate, QUOTA and repeat requests change no state. `fail_next_commit` gives BUSY with nothing changed; an armed crash strikes the next commit, the relay answers nothing and stays silent until `restart()`; the in-process link maps that to `Lost`.
   i. A DELETE naming one entry twice erases it once and counts it once.
   j. `Transport` is a synchronous request and response trait (a caller-driven reading of "sans-I/O": the client owns no socket). The streaming link of S1-U4 will wrap or replace it.
   k. `cairn-mailbox` depends on `cairn-core` only for `Disposition` (no extra feature; builds bare metal). `CoreSink::serves` and `offer` take an opaque `session: u32`.
   l. `Policy { max_quota_cells, refuse_create }` and `IdSource` are the smallest forms that let the units reach the draft's CREATE steps 4 and 5 and make the relay's identifiers reproducible; the production id source (an operating-system entropy source behind `cairn-primitives`' `Entropy`, plan section 5) is not part of this unit and no dependency is added by it.
   m. The draft's text is read at test time and not hashed (as `s1a` decision 3): the deleted-digest-set size is found by searching the sentence "the digests of the last 256 cells" and the first sequence number "from 1"; a rewording fails loudly. The rulings file is read the same way.
5. **Plan wording.** The plan says the script records "its own SHA-256" beside the vectors; it is in `SOURCE.md` (a file cannot contain its own hash and still be the file that was hashed).

## What could not be checked without the build

That the real implementations meet the units: only a throwaway reference written by the oracle author was run (above). The real `cairn-relay` is std and the real `cairn-mailbox` is no_std: `cargo build -p cairn-mailbox --target riscv32imac-unknown-none-elf` and the clippy line need a rerun on the implementation. `make verify` was not run (the instruction). The acceptance cell and its planted fault have no code yet. The units were not run on a second machine; the vector file was produced with Homebrew OpenSSL 4.1.0 and only that library has verified it against 26 recorded RFC 8452 cases and by round trip (one implementation, see `SOURCE.md` gaps). CLOSE, DESTROY and the full response checks (Q-01 and Q-06 beyond the wrong-length cell) belong to S1-U5 and are not specified here.

## Oracle freeze

**`ORACLE_s1` = `19b8cef`** (`19b8cef6391ebce2f70805ba6f4c85c67f1be36d`, "oracle(s1): units for the thinnest end-to-end path (plan S1-U1, R7-C10)", 2026-11-28, on `pqp/s1-u1-oracle`; the skeletons are `b22e5ba` and the vectors `f241a35`, both before it). Checklist 81 units, all `pending`. `oracle.sha256` holds the 10 paths of `oracle_files.txt`; `shasum -a 256 -c stages/02_build/loop/s1/oracle.sha256` must pass at every later tip. This file and `checklist.json` are not in the list (the freeze line is added after, and the checklist is rewritten by the loop). Not yet reviewed: the oracle review comes before the build.

## Build

2026-11-28, branch `pqp/s1-u1-build`, cut from `pqp/s1-u1-oracle` (`45fdf1f`) with `P=QP` merged. By the implementer session, which did not write or edit the oracle. All 81 units pass on the first run of each crate's step (`cargo test --manifest-path conformance/Cargo.toml --locked --test s1`: 81 passed; `python3.11 scripts/conformance_done.py --list s1`: pass 81); `checklist.json` is set to `done` for all 81 (`kept_commit` stays null, as in s1a). No path in `oracle_files.txt` changed, and nothing under `cairn-core`, `cairn-store`, `cairn-delivery`, `cairn-primitives`, `docs/spec/` or an existing `tests/vectors/` file. No existing test was edited.

Commits (each pushed, gate not green until the last): `793b8f6` cell codec (18 units); `4ee9e8f` relay, queue client and in-process transport (the other 63); `011120c` the acceptance tests, written first and red; `510e133` the mailbox carrier and the cell; then this documents commit.

**What was built.**

- `cairn-mailbox`: `cell.rs` (R7-C10: labels, derivations, deterministic seal, ordered open), `wire.rs` (op and status codes, sizes, request builders and a strict response parser, each cited to its draft table; shared with the relay), `client.rs` (`QueueClient::poll`, `put_frame`). New direct dependency: `zeroize =1.9.2` (already in `Cargo.lock` and used by `cairn-core`; only `cairn-mailbox`'s entry in both lock files gained it). `SecretBytes` gives wipe on drop and constant-time equality, so no `subtle` is added.
- `cairn-relay`: `store.rs` (`MemStore`: atomic apply with rollback, one-shot `fail_next_commit`, `arm_crash`, `commit_count`), `relay.rs` (the four requests in draft 4.3 order, commit before answer, one commit per state-changing request), `link.rs` (`InProcessLink` with one-shot loss).
- `cairn-accept`: `mailbox.rs`, `Carrier`, `run_carrier`, `run_mailbox_faulted`, `MailboxFault`, `HeldCell`; the checker's end audit; `accept --cell internet-basic`; `make accept-smoke` (50 conversations) and `make accept` (200) gain the cell.

**Decisions the plan, the draft and the oracle session did not settle, taken by the implementer (each reversible).**

1. **The end audit has a third class, "in doubt".** The spec says a held cell whose frame was never accepted is a violation. That is too strong for an honest run: when a power loss cuts a frame's receipt commit, the core returns `NotCommitted` although a torn write may have landed (S1-U1a decision 2: "NotCommitted+consumed"); the frame is then `NoTag` for ever and its cell stays until retention. On seeds 1 to 200 this happens for 77 cells in 68 conversations, and no held cell is an accepted frame's residue. The harness marks a frame in doubt only when its offer returned `NotCommitted` in a call that rebooted the node; such a cell is listed, counted and not a violation. Any other held cell whose frame was not accepted is `CellNeverAccepted`.
2. **A second end-audit invariant, `CellDeletedUnaccepted`:** every cell the relay stored that is now gone must have had its frame accepted (the in-doubt class does not excuse a deletion: an honest client never deletes on `NotCommitted`). It is the delete rule seen from the relay, and it is what makes the planted faults bite (the held-cell audit alone cannot see a cell that is gone).
3. **Two planted client faults at cell level** (`MailboxFault`): `DeleteBeforeCommit` (a link wrapper that sends DELETE for a page when the client reads it) fails 147 of seeds 1 to 200; `DeleteOnNoTag` (the client is told `Accepted` for `NoTag` and `Kept`) fails 68. The first seeds are pinned in `crates/cairn-accept/tests/internet_basic.rs`, each with its honest run clean. `FetchUnserved` has no cell-level plant (no honest conversation has an unserved session); its unit covers it. The existing `LinkFault` and `DrainFault` tests are unchanged and pass.
4. **Cell sizes.** `accept-smoke` runs `internet-basic` at 50 conversations (seeds 1 to 50), `make accept` at the plan's 200 (seeds 1 to 200); the spec said only "smaller size" for the smoke. Per-queue `cell_len` is the profile `max_frame` + 30 (263), quota 1024, retention 14 days, lifetime 30 days (draft 4.5).
5. **Power loss in the harness.** A node's reboot rebuilds its queue client (RAM set lost) and keeps the relay and the RAM queue of frames not yet put (that queue stands for the transport's retry; outbox re-release is S1-U6). A power loss inside a fetch cycle ends that client's cycle: every later offer of the cycle answers `NotCommitted` without calling the node.
6. **Client behaviour on answers the draft leaves to later units.** NOQUEUE, SIZE, BUSY, RATE or any status that does not answer a FETCH or DELETE is `BadResponse` (Q-02 to Q-05 are S1-U3 and later); a DONE that erased more cells than were named is `BadResponse`; a CELLS answer with a count above `max_cells`, a sequence number not above `after_seq` or not increasing, or any length that is not exactly `10 + count x (8 + cell_len)` is `BadResponse`. A cycle stops with `BadResponse` after 65536 non-empty pages (a queue holds at most 65535 cells, `quota_cells` being a u16). `max_cells` is clamped to 1 to 16.
7. **A link failure on DELETE** returns `Link`; the accepted digests of that page are not added to the deleted-digest set (the set is filled on DONE, draft 4.6 step 6), so those cells stay as residue.
8. **Relay details.** CLOSE and DESTROY (0x05, 0x06) and every unknown operation answer SIZE. A `Policy` with `max_quota_cells` 0 refuses (a queue of quota 0 could hold nothing). CREATED and CELLS carry `remaining_s` = the whole lifetime and `expired_total` = 0 (no clock, no retention). CREATE redraws an identifier that collides with a held one, at most 8 times, then answers BUSY. A store refusal during a commit changes nothing (rollback of the touched queues).
9. **Error enums.** `NotImplemented` is removed from every error enum of both crates (no unit matched it). `PutError` gains `CellLen` and `Primitive` (nothing sent in either case).
10. **`driver.rs`'s sim path** now calls `Node::on_carrier_with_disposition` (identical outputs, as `on_carrier` is its `.0`); the test `the_sim_carrier_is_todays_behaviour` compares `run` with `run_carrier(Sim)` event for event, and the whole existing `cairn-accept` suite passes unchanged.

**Things in the oracle, vectors, ruling or draft the implementer believes are wrong or in tension, none changed.**

- The end-audit sentence (item 4 of the specification above) as in decision 1.
- **`stages/02_build/loop/f0/oracle.sha256` no longer matches `conformance/Cargo.toml`** at the oracle tip `45fdf1f` and at this branch: the oracle session's skeleton commit `b22e5ba` added the two path dependencies to `conformance/Cargo.toml` (its decision 1), which f0's list protects. The file is unchanged since (`git diff origin/pqp/s1-u1-oracle -- conformance/Cargo.toml` is empty); on `P=QP` the hash matches. The other eight milestones' hashes (s1, s1a, c7, c8, c9, m3, m4a, m4b) are clean. A controller decision: re-record f0's line, or accept the change; the implementer did not touch either file.
- `conformance/Cargo.lock` and `Cargo.lock` change by one line each (`zeroize` in `cairn-mailbox`'s dependency list); neither is in an oracle list.
- Mutation pass: not run by the implementer (it is the reviewer's, and the oracle author's 24 mutants were run against a different implementation). The units passed on the first run of every step, which is itself a reason for the review's pass.

**`make verify`: red, for a reason that predates this branch, and one repair.** Run once at `5a5436a` (log kept outside the tree): every line before `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan` passed (fmt, clippy `-D warnings` and tests of the whole workspace including the three new crates and `internet_basic`, the pairing and core feature tests, `spec_reader`). That line fails on one unit, `m7_loaded_rows_keep_no_secret_of_each_other` ("freed blocks holding a copy: S_0, B_init, x_0"); it fails identically at `origin/P=QP` and at the oracle merge `8a247a5`, before any change of this unit, so it is not caused by it (the release-profile run of the same test passes). Running the remaining lines of the recipe by hand: the `m1` suites, the three bare-metal builds (the workspace line with `cairn-relay` excluded builds `cairn-mailbox`), both `cargo deny` lines, the three clippy lines, `check_baremetal_graph.py`, `check_entropy_sites.py`, `r7_budget.py`, `check_spec.py` and `check_protected.py` all exit 0. `run_py_tests.py` failed one test, `test_list_equals_the_makefile_bare_metal_excludes`: the oracle session's Makefile edit (`--exclude cairn-relay`) was not mirrored in `scripts/check_entropy_sites.py`'s `HOST_ONLY_CRATES`. The implementer added `cairn-relay` there (it is host only, as the test requires; the scan still finds one `Entropy` implementation) and `run_py_tests.py` then passes. `make verify` therefore still exits non-zero until the controller decides about `m7_loaded_rows_keep_no_secret_of_each_other`.

**Not done.** A mutation pass against this implementation; a lossy or reordering mailbox in the acceptance cell (the cell shows the delete rule under power loss, not the pass logic under reordering: that is covered by the client units only); a relay crash during a conversation at cell level (covered by the relay units); the link, control messages, descriptors, CLOSE, DESTROY, retention and rotation (S1-U2 onward); `README.md` and `docs/status.md` (the controller's).

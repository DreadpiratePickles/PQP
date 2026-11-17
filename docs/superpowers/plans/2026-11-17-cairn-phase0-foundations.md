# Cairn Phase 0: Foundations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Freeze a byte-exact, twice-reviewed, machine-checked specification of Cairn and build the four protocol-independent crates the core will stand on.

**Architecture:** A Rust workspace of small `no_std` crates behind one gate command (`make verify`), beside a specification in `docs/spec/`, a ProVerif model in `model/`, and the security-tool method's stage folders for design and verification output. No protocol state machine is written in this phase: that is Phase 1 and argues from the specification this phase freezes.

**Tech Stack:** Rust 1.99.1 (`no_std`, `forbid(unsafe_code)`), crates `ml-kem` 0.3.4, `x-wing` 0.1.1, `x25519-dalek` 3.0.0, `aes-gcm-siv` 0.12.1, `hkdf` 0.13.0, `sha2` 0.11.1, `zeroize`, `subtle`, `reed-solomon-erasure` 6.0.0, `proptest` 1.12.0, `rand_chacha` 0.10.0; ProVerif; `python3.11` for two deterministic lint scripts; `cargo-deny`.

**Spec:** `reports/Quantum safe LoRa messaging.md` (design draft 0.2) and `docs/roadmap.md` (requirements R1 to R12). Evidence: `research_notes/Quantum safe LoRa messaging/`, including `design_review.md`.

## Global Constraints

- Toolchain pinned to Rust 1.99.1; every crate except `cairn-sim` is `#![no_std]` and builds for `riscv32imac-unknown-none-elf` (R11).
- `#![forbid(unsafe_code)]` in every crate.
- Licence of this repository: Apache-2.0 OR MIT. Allowed dependency licences: MIT, Apache-2.0, BSD-3-Clause. Any other licence fails the gate (R12). Do not copy code from Signal's repositories (AGPL-3.0).
- One line of justification per dependency in the owning crate's `README.md`.
- Every failure on a decision path returns an error and delivers nothing: no panic on any input, no partial output (R9).
- Never type a cryptographic size, parameter or test vector from memory. Copy it from the cited primary source and record the source URL and SHA-256 beside it.
- Vector files under any `tests/vectors/` directory, the frozen specification and existing tests are protected: a worker may add tests and may not edit or delete these. A needed change stops the task as "Blocked: needs a human".
- Interpreter is `python3.11`, never `python`.
- No radio transmission, no network access from tests, no push, no install without Bobby's approval.
- Commit explicit files only; never `git add .`.
- Model tier is set explicitly on every agent: standard tier for Tasks 1 and 4 to 7; deep tier for Tasks 2 and 3 and for every review.

## Review Focus

1. **Bursty loss.** Real LoRa loss comes in bursts; a chunk budget sized for independent loss fails. Expected: completion within the stated budget under a burst model (test in Task 6).
2. **Hostile chunk headers.** A chunk claiming `k = 0`, `k > 64`, an index of 255, a zero or oversized object length, or fewer than 6 bytes. Expected: an error, no panic, no allocation beyond the caps (test in Task 6).
3. **Duplicates and reordering.** A flooding mesh delivers the same packet several times and out of order. Expected: duplicates change nothing; a finished object is delivered once (tests in Tasks 5 and 6).
4. **Out-of-range radio settings.** Spreading factor 5 or 13, coding rate 0, an unknown bandwidth, a zero-length payload. Expected: an error for invalid settings and a defined value for a zero-length payload (test in Task 4).
5. **Broken randomness.** A random source that returns constant or repeating output, the root cause of a 2025 Meshtastic CVE. Expected: key generation refuses (test in Task 7).

## Task order

Task 1 first. Then Tasks 2, 4, 5 and 7 are independent of each other. Task 6 needs Tasks 4 and 5. Task 3 needs Task 2's specification text.

---

### Task 1: Repository, workspace and gate command

**Files:**
- Create: `.gitignore`, `README.md`, `LICENSE-APACHE`, `LICENSE-MIT`, `CLAUDE.md`, `CONTEXT.md`
- Create: `stages/00_design/CONTEXT.md`, `stages/01_scope/CONTEXT.md`, `stages/02_build/CONTEXT.md`, `stages/03_verify/CONTEXT.md`, `stages/04_release/CONTEXT.md`, `stages/05_wiki/CONTEXT.md`
- Create: `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `Makefile`
- Create: `crates/cairn-airtime/Cargo.toml`, `crates/cairn-airtime/src/lib.rs`, `crates/cairn-airtime/README.md`

**Interfaces:**
- Consumes: nothing.
- Produces: `make verify` (the gate every later task ends on), exiting 0 only if all of these pass in order: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo build -p cairn-airtime -p cairn-chunk -p cairn-primitives --target riscv32imac-unknown-none-elf` (packages that do not exist yet are added to this line by the task that creates them); `cargo deny check licenses advisories`; `python3.11 -m unittest discover -s scripts/tests -v` and `python3.11 scripts/check_spec.py docs/spec` (both added by Task 2).

- [ ] **Step 1: Ask Bobby to confirm the repository location and licence** (roadmap decisions 1 and 2), and for approval to run `cargo install cargo-deny --locked`. Stop until answered, then run it.

- [ ] **Step 2: Initialise the repository and write the stage contracts**

Run `git init` in the repository root. Copy the stage table from `~/Documents/methods/methods/method-security-tool/template/CONTEXT.md` into `CONTEXT.md`. Each `stages/NN_name/CONTEXT.md` follows the rulebook's stage contract (Objective, Inputs, Process, Outputs, Verify, Approval, Failure Behavior). `stages/01_scope/CONTEXT.md` states: "No radio transmission and no external target in Phases 0 to 2; authorization is required before Phase 3 and this stage ends `blocked` until then." `CLAUDE.md` holds identity, the Global Constraints above verbatim, and the navigation table. `.gitignore` covers `target/`, `stages/*/output/*/private/`, `.env*`.

- [ ] **Step 3: Write the failing gate**

`Makefile` with the `verify` target above and a `model` target that prints "model: not yet defined" and exits 1. `rust-toolchain.toml` pins `channel = "1.99.1"` with `targets = ["riscv32imac-unknown-none-elf"]`. `deny.toml` allows exactly `MIT`, `Apache-2.0`, `BSD-3-Clause`.

Run: `make verify`
Expected: FAIL, because no workspace member exists.

- [ ] **Step 4: Add the workspace and an empty first crate**

`Cargo.toml` is a workspace with `members = ["crates/*"]`, `resolver = "2"`, and `[workspace.package]` licence `Apache-2.0 OR MIT`. `crates/cairn-airtime/src/lib.rs` contains only `#![no_std]`, `#![forbid(unsafe_code)]` and one test asserting `1 + 1 == 2`.

Run: `make verify`
Expected: PASS, exit 0, with the bare-metal build line shown.

- [ ] **Step 5: Commit**

```bash
git add .gitignore README.md LICENSE-APACHE LICENSE-MIT CLAUDE.md CONTEXT.md stages Cargo.toml rust-toolchain.toml deny.toml Makefile crates/cairn-airtime
git commit -m "chore: workspace, stage contracts and gate command"
```

---

### Task 2: Threat model, wire specification v0.3 and second design review

**Files:**
- Create: `stages/00_design/output/threat_model.md`
- Create: `docs/spec/cairn-wire-v0.3.md`
- Create: `scripts/check_spec.py`, `scripts/tests/test_check_spec.py`, `scripts/tests/fixtures/spec_good.md`, `spec_bad_sum.md`, `spec_duplicate_label.md`, `spec_missing_requirement.md`, `spec_stray_tbd.md`
- Create: `stages/03_verify/output/design_review_2.md` (written by the reviewer, not the author)
- Create: `stages/00_design/output/decisions.md`
- Modify: `Makefile` (add the two python lines to `verify`)

**Interfaces:**
- Consumes: the design draft 0.2, `design_review.md`, the research notes.
- Produces: the frozen specification. Section numbers are fixed so later plans can cite them: §1 notation; §2 suite 1 constants with a source per row; §3 label registry; §4 combiner (X-Wing unchanged for ML-KEM-768 with X25519; one generic labelled combiner for everything else); §5 identity, device certificate and radio card byte layouts; §6 pairing transcript, confirmation and state machine; §7 message frame, key schedule, tag derivation, nonce, counter lease, skipped-key window, resync frame; §8 state store and the erasure rule; §9 classical ratchet; §10 ML-KEM Braid objects, epoch numbering, confirmation code, chunk budget; §11 chunk header; §12 carrier profiles; §13 failure table (every reject case and its action); §14 requirement-to-verification matrix for R1 to R12; §15 deferred to Phase 2 (introductions, cold contact, revocation, groups, signed broadcast); §16 test-vector JSON schema.
- Values the specification must carry unchanged from the design: frame overhead 21 bytes as 1 + 4 + 16 (R1); block of 32 message keys; skipped-key window 64; 4-byte per-message tag; AES-256-GCM-SIV with 32-byte key, 12-byte nonce, 16-byte tag; chunk header as defined in Task 6; chunk budgets of 20 at 20% loss and 30 at 40% loss (R7).

- [ ] **Step 1: Write the failing lint tests**

`scripts/tests/test_check_spec.py`, using `unittest`, one test per fixture:

```python
def test_good_spec_passes(self):           # spec_good.md -> exit 0, no findings
def test_frame_table_sum_mismatch(self):   # table "Frame: message" lists 1+4+16 but "Total: 22" -> finding "frame_sum"
def test_duplicate_label(self):            # label "cairn/v1/msg" registered twice -> finding "label_duplicate"
def test_unregistered_label(self):         # a KDF call uses a label absent from §3 -> finding "label_unregistered"
def test_missing_requirement(self):        # R7 has an empty "Verified by" cell -> finding "requirement_unverified"
def test_stray_tbd(self):                  # "TBD" outside §15 -> finding "placeholder"
```

- [ ] **Step 2: Run them to see them fail**

Run: `python3.11 -m unittest discover -s scripts/tests -v`
Expected: FAIL, `check_spec` not importable.

- [ ] **Step 3: Implement `check_spec.py`**

`def check(spec_text: str) -> list[Finding]` and a `main(argv)` that checks every `*.md` in the given directory, prints one line per finding as `file:line code message`, and exits 1 if any exist. Frame tables are Markdown tables under a heading starting `Frame:` with a `Bytes` column and a following line `Total: N`. Labels are strings matching `cairn/v1/[a-z0-9/_-]+`.

Run: `python3.11 -m unittest discover -s scripts/tests -v`
Expected: PASS, 6 tests.

- [ ] **Step 4: Write the threat model** (deep tier)

`threat_model.md` names every trust boundary and applies STRIDE to each: the air, the carrier mesh, the fast link used at pairing, node storage, the phone, the human pairing ceremony, the supply chain. It carries the design's adversary table, the "may not be claimed" list, and the lessons of CVE-2025-52464, CVE-2025-55293, CVE-2025-53627 and CVE-2025-55292 as explicit requirements.

- [ ] **Step 5: Write the specification** (deep tier)

Follow the section list above. Every size cites its source. Open findings from `design_review.md` that draft 0.2 did not close (G1 to G12, N1 to N5) are each resolved in the text or listed in §15 with a reason.

Run: `python3.11 scripts/check_spec.py docs/spec`
Expected: exit 0.

- [ ] **Step 6: Second independent review** (deep tier, a different session from the author)

The reviewer receives the design draft 0.2, the specification, the threat model and the first review, is told to assume the work is broken, and writes `stages/03_verify/output/design_review_2.md` with a verdict of PASS, FAIL or BLOCKED and a findings table using the first review's severities.

Expected: no open BREAK. Each FLAW is fixed in the specification (then re-run Step 5's command) or accepted by Bobby in `decisions.md` with his reason. A FAIL returns to Step 5; three FAILs in a row stop the task for Bobby.

- [ ] **Step 7: Bobby approves the freeze.** Record the approval and the specification's SHA-256 in `decisions.md`. From here the specification is protected.

- [ ] **Step 8: Commit**

```bash
git add scripts docs/spec stages/00_design/output stages/03_verify/output Makefile
git commit -m "docs: threat model, wire specification v0.3, second review"
```

---

### Task 3: Symbolic model

**Files:**
- Create: `model/pairing.pv`, `model/messages.pv`, `model/healing.pv`, `model/expected.json`, `model/README.md`
- Create: `scripts/check_model.py`, `scripts/tests/test_check_model.py`, `scripts/tests/fixtures/proverif_all_true.txt`, `proverif_one_false.txt`, `proverif_cannot_prove.txt`
- Modify: `Makefile` (`model` target)

**Interfaces:**
- Consumes: specification §4, §6, §7, §9, §10.
- Produces: `make model`, exiting 0 only when every query's result equals `model/expected.json`. Queries, by ID:

| ID | Query | Expected | Requirement |
|---|---|---|---|
| P1 | Root key is secret when the attacker holds every key-exchange secret but not the optical secret | true | R2 |
| P2a, P2b, P2c | Root key is secret when the attacker holds the optical secret and all key-exchange secrets except, in turn, X25519, ML-KEM, FrodoKEM | true | R2 |
| P3 | After confirmation, both sides agree on the transcript and both fingerprints (injective agreement) | true | R9 |
| M1 | A message key stays secret after the full state is revealed later | true | R3 |
| M2 | An accepted message was sent by the peer in this session and is accepted at most once | true | R5, R9 |
| H1a, H1b | After a one-time state reveal and a completed healing epoch, later keys are secret from an attacker who also holds all X25519 secrets; one query per direction | true | R4 |
| H2 | Control: with no healing epoch after the reveal, later keys are secret | **false** | R4 |

H2 must come out false. If it comes out true the model cannot express the attack and every other result is void.

- [ ] **Step 1: Ask Bobby for approval to install** `opam` (`brew install opam`) and ProVerif (`opam install proverif`). Record the installed version in `model/README.md`. Stop until answered.

- [ ] **Step 2: Write the failing result checker tests**

```python
def test_all_match(self):        # proverif_all_true.txt + expected -> exit 0
def test_one_false(self):        # a query expected true reports false -> finding names the query ID
def test_cannot_prove(self):     # "cannot be proved" counts as a mismatch
def test_missing_query(self):    # an ID in expected.json absent from output -> finding
```

Run: `python3.11 -m unittest discover -s scripts/tests -v`
Expected: FAIL, `check_model` not importable.

- [ ] **Step 3: Implement `check_model.py`**: `def compare(output_text: str, expected: dict[str, bool]) -> list[str]`. Each ProVerif query is preceded in the `.pv` source by a comment `(* QUERY <ID> *)`, and the checker pairs IDs with results in order.

Expected: PASS.

- [ ] **Step 4: Write the three models** (deep tier)

Start from the structure of Rosenpass's public ProVerif analysis (Apache-2.0 or MIT). Model an algorithm break as the attacker being handed that primitive's secrets. Abstract erasure coding and loss as an attacker-controlled network. `model/README.md` lists what the symbolic model cannot show: side channels, implementation bugs, erasure of storage, timing.

Run: `make model`
Expected: exit 0; nine queries true and H2 false. P2c is dropped from the model and from `expected.json` only if Task 7 Step 5 removes FrodoKEM from the suite.

- [ ] **Step 5: A query that will not come out as expected is a finding against the specification.** Write it to `stages/03_verify/output/model_findings.md` and return to Task 2 Step 5. Do not weaken the query.

- [ ] **Step 6: Commit**

```bash
git add model scripts/check_model.py scripts/tests/test_check_model.py scripts/tests/fixtures Makefile
git commit -m "feat: symbolic model of pairing, messages and healing"
```

---

### Task 4: `cairn-airtime`

**Files:**
- Modify: `crates/cairn-airtime/src/lib.rs`
- Test: `crates/cairn-airtime/tests/reference.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:

```rust
pub struct LoraParams { pub sf: u8, pub bw_hz: u32, pub cr: u8, pub preamble_symbols: u16, pub crc_on: bool, pub explicit_header: bool }
pub enum AirtimeError { UnsupportedSpreadingFactor, UnsupportedBandwidth, UnsupportedCodingRate }
pub fn low_data_rate_optimize(sf: u8, bw_hz: u32) -> bool;
pub fn time_on_air_us(p: &LoraParams, phy_payload_len: u8) -> Result<u64, AirtimeError>;
pub fn packets_per_hour(p: &LoraParams, phy_payload_len: u8, duty_cycle_ppm: u32) -> Result<u32, AirtimeError>;
```

Valid: `sf` 7 to 12; `bw_hz` 125000, 250000 or 500000; `cr` 1 to 4 (meaning 4/5 to 4/8).

- [ ] **Step 1: Write the failing tests** with these exact values (computed from Semtech's `sx126x_get_lora_time_on_air_numerator` in `Lora-net/sx126x_driver`, `src/sx126x.c`; the first two match values published by The Things Network). Test helpers: `toa(len, sf, bw, cr, preamble)` builds a `LoraParams` with CRC on and explicit header and unwraps `time_on_air_us`; `long_fast` is `sf 11, bw_hz 250_000, cr 1, preamble_symbols 16`; `pph` is `packets_per_hour`; `with_sf`, `with_cr` and `with_bw` change one field of `long_fast`.

```rust
// (payload, sf, bw_hz, cr, preamble) -> microseconds; crc on, explicit header
assert_eq!(toa(23, 7, 125_000, 1, 8), 61_696);
assert_eq!(toa(23, 12, 125_000, 1, 8), 1_482_752);
assert_eq!(toa(77, 11, 250_000, 1, 16), 804_864);
assert_eq!(toa(249, 11, 250_000, 1, 16), 2_115_584);
assert_eq!(toa(255, 11, 250_000, 1, 16), 2_156_544);
assert_eq!(toa(255, 9, 250_000, 1, 16), 641_536);
assert_eq!(toa(255, 7, 250_000, 1, 16), 203_904);
assert_eq!(toa(255, 11, 125_000, 4, 16), 7_933_952);
assert_eq!(toa(0, 7, 125_000, 1, 8), 25_856);
assert!(low_data_rate_optimize(12, 125_000) && low_data_rate_optimize(11, 125_000));
assert!(!low_data_rate_optimize(11, 250_000));
assert_eq!(pph(249, long_fast, 100_000), 170);
assert_eq!(pph(249, long_fast, 10_000), 17);
assert_eq!(time_on_air_us(&with_sf(5), 10), Err(AirtimeError::UnsupportedSpreadingFactor));
assert_eq!(time_on_air_us(&with_sf(13), 10), Err(AirtimeError::UnsupportedSpreadingFactor));
assert_eq!(time_on_air_us(&with_cr(0), 10), Err(AirtimeError::UnsupportedCodingRate));
assert_eq!(time_on_air_us(&with_bw(200_000), 10), Err(AirtimeError::UnsupportedBandwidth));
```

- [ ] **Step 2: Run them**

Run: `cargo test -p cairn-airtime`
Expected: FAIL, functions not defined.

- [ ] **Step 3: Implement.** Integer arithmetic only. Low-data-rate optimisation is on when the symbol time `2^sf / bw` is 16 ms or more. The result is `n * 2^(sf-2) * 1_000_000 / bw_hz`, rounded down, where

```text
num = 8*len + (16 if crc) - 4*sf + (20 if explicit header) + 8
den = 4*(sf-2) if low-data-rate optimisation else 4*sf
n   = 4*(ceil(max(num,0)/den)*(cr+4) + preamble_symbols + 12) + 1
```

`packets_per_hour` is `3_600 * duty_cycle_ppm / time_on_air_us`, rounded down.

- [ ] **Step 4: Run the gate**

Run: `make verify`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/cairn-airtime
git commit -m "feat(airtime): LoRa time on air from the Semtech formula"
```

---

### Task 5: `cairn-sim`

**Files:**
- Create: `crates/cairn-sim/Cargo.toml`, `crates/cairn-sim/src/lib.rs`, `crates/cairn-sim/README.md`
- Test: `crates/cairn-sim/tests/channel.rs`

**Interfaces:**
- Consumes: `cairn_airtime::{LoraParams, time_on_air_us}`.
- Produces:

```rust
pub enum LossModel {
    Independent { loss_ppm: u32 },
    GilbertElliott { good_to_bad_ppm: u32, bad_to_good_ppm: u32, loss_good_ppm: u32, loss_bad_ppm: u32 },
}
pub struct ChannelConfig { pub loss: LossModel, pub seed: u64, pub max_reorder: usize, pub duplicate_ppm: u32, pub radio: Option<(LoraParams, u8)> }  // u8 = carrier header bytes
pub struct Channel { /* private */ }
impl Channel {
    pub fn new(config: ChannelConfig) -> Self;
    pub fn send(&mut self, frame: Vec<u8>);
    pub fn deliver(&mut self) -> Option<Vec<u8>>;
    pub fn sent(&self) -> u64;
    pub fn airtime_us(&self) -> u64;   // 0 when radio is None
}
pub const BURSTY_16: LossModel = LossModel::GilbertElliott { good_to_bad_ppm: 50_000, bad_to_good_ppm: 250_000, loss_good_ppm: 0, loss_bad_ppm: 1_000_000 };
```

Randomness is `rand_chacha::ChaCha8Rng` seeded from `seed`. This crate uses the standard library.

- [ ] **Step 1: Write the failing tests**

```rust
fn same_seed_same_delivery()        // two channels, seed 1, 10_000 frames -> identical delivered sequences
fn different_seed_differs()         // seed 1 vs seed 2 -> sequences differ
fn independent_loss_rate()          // loss_ppm 200_000, 100_000 frames -> delivered in 79_500..=80_500
fn bursty_loss_rate_and_burst_len() // BURSTY_16, 200_000 frames -> loss fraction in 0.150..=0.185; mean lost-run length in 3.6..=4.4
fn duplicates_rate()                // duplicate_ppm 100_000, no loss, 100_000 frames -> 109_500..=110_500 deliveries
fn reorder_is_bounded()             // max_reorder 4 -> no frame is overtaken by more than 4 later frames
fn no_reorder_when_zero()           // max_reorder 0 -> delivery order equals send order
fn airtime_accumulates()            // radio = Long Fast with 16-byte header, 10 frames of 233 bytes -> airtime_us == 10 * 2_115_584
```

- [ ] **Step 2: Run them**

Run: `cargo test -p cairn-sim`
Expected: FAIL.

- [ ] **Step 3: Implement.** Loss is decided at `send`; reordering holds up to `max_reorder` frames in a buffer and releases a random one at `deliver`. Airtime is charged for every `send`, delivered or not, and never for a duplicate.

- [ ] **Step 4: Run the gate**

Run: `make verify`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/cairn-sim
git commit -m "feat(sim): seeded lossy channel with burst loss, duplicates and reordering"
```

---

### Task 6: `cairn-chunk`

**Files:**
- Create: `crates/cairn-chunk/Cargo.toml`, `crates/cairn-chunk/src/lib.rs`, `crates/cairn-chunk/README.md`
- Test: `crates/cairn-chunk/tests/roundtrip.rs`, `crates/cairn-chunk/tests/hostile.rs`, `crates/cairn-chunk/tests/completion.rs`
- Modify: `Makefile` (add `-p cairn-chunk` to the bare-metal build line)

**Interfaces:**
- Consumes: `cairn_sim::{Channel, ChannelConfig, LossModel, BURSTY_16}` in tests only.
- Produces:

```rust
pub const CHUNK_HEADER_LEN: usize = 6;   // object_id u16 BE | k u8 | index u8 | object_len u16 BE
pub const MAX_K: u8 = 64;
pub const MAX_CHUNKS: u16 = 255;         // indices 0..k are data, k..255 are parity
pub const MAX_OBJECT_LEN: usize = 16_384;
pub enum ChunkError { ObjectEmpty, ObjectTooLarge, PayloadLenOutOfRange, BadHeader, InconsistentHeader, BufferFull }
pub struct Chunker { /* private */ }
impl Chunker {
    pub fn new(object_id: u16, object: &[u8], chunk_payload_len: usize) -> Result<Self, ChunkError>;  // payload 32..=249
    pub fn k(&self) -> u8;
    pub fn next_chunk(&mut self) -> Option<Vec<u8>>;   // data chunks first, then parity; None after index 254
}
pub struct Reassembler { /* private */ }
impl Reassembler {
    pub fn new(max_objects: usize) -> Self;
    pub fn push(&mut self, chunk: &[u8]) -> Result<Option<(u16, Vec<u8>)>, ChunkError>;
}
```

`no_std` with `alloc`. The chunk payload length is not in the header: the reassembler takes it from the first chunk's length, and a later chunk of a different length for the same object is `InconsistentHeader`. Chunks are not authenticated here; Phase 1 wraps each in an encrypted frame.

- [ ] **Step 1: Decide the erasure code by building it**

Add `reed-solomon-erasure = { version = "6.0.0", default-features = false }` and run `cargo build -p cairn-chunk --target riscv32imac-unknown-none-elf`. If it builds, use it (GF(2^8)). If it does not, implement a systematic Cauchy Reed-Solomon code over GF(2^8) in `src/gf256.rs` and `src/rs.rs` with no dependency. Record which path was taken, and why, in `README.md`.

- [ ] **Step 2: Write the failing tests**

```rust
// roundtrip.rs
fn k_matches_design()               // 2368 B / 206 -> k 12; 1264 / 206 -> 7; 1088 / 206 -> 6; 2368 / 155 -> 16
fn any_k_chunks_rebuild()           // proptest: object 1..=4096 B, payload in {155, 206}, any k-subset of the first min(255, 3k) chunks -> identical object
fn fewer_than_k_never_rebuild()     // proptest: any (k-1)-subset -> Ok(None)
fn data_chunks_alone_rebuild()      // first k chunks, in order
fn parity_alone_rebuilds()          // chunks k..2k only
fn emits_exactly_255_then_none()
fn object_too_large()               // 64*206 + 1 bytes at payload 206 -> Err(ObjectTooLarge); 16_385 bytes -> Err(ObjectTooLarge)
fn empty_object()                   // Err(ObjectEmpty)
fn payload_len_bounds()             // 31 and 250 -> Err(PayloadLenOutOfRange)
// hostile.rs
fn short_chunk()                    // 0..=5 bytes -> Err(BadHeader)
fn k_zero_or_above_max()            // k = 0, k = 65 -> Err(BadHeader)
fn index_255()                      // Err(BadHeader)
fn object_len_zero_or_inconsistent()// object_len 0, or > k * payload -> Err(BadHeader)
fn header_changes_mid_object()      // same object_id, different k or object_len -> Err(InconsistentHeader), earlier state kept and still completes
fn duplicate_chunk_is_ignored()     // Ok(None), then object still completes exactly once
fn late_chunk_after_completion()    // Ok(None), not a second delivery
fn buffer_full()                    // max_objects 2, third object_id -> Err(BufferFull), first two still complete
fn arbitrary_bytes_never_panic()    // proptest: 10_000 random byte strings 0..=300 long into push -> no panic
// completion.rs (R7; seeds 0..2000, object 2368 B, payload 206)
fn completes_at_20_percent_loss()   // Independent 200_000 ppm, budget 20 chunks -> at least 1_940 of 2_000 complete
fn completes_at_40_percent_loss()   // Independent 400_000 ppm, budget 30 chunks -> at least 1_940 of 2_000 complete
fn completes_under_burst_loss()     // BURSTY_16, budget 30 chunks -> at least 1_940 of 2_000 complete
fn burst_loss_needs_more_than_20()  // BURSTY_16, budget 20 chunks -> fewer than 1_900 of 2_000 complete (documents why the budget is 30)
```

- [ ] **Step 3: Run them**

Run: `cargo test -p cairn-chunk`
Expected: FAIL.

- [ ] **Step 4: Implement.** The last data chunk is zero-padded and `object_len` truncates the result. The reassembler keeps the first header it saw for an object, keeps a set of the last 16 completed `object_id`s, and never evicts an object in progress to make room.

- [ ] **Step 5: Run the gate**

Run: `make verify`
Expected: PASS, including the bare-metal build of `cairn-chunk`.

- [ ] **Step 6: Commit**

```bash
git add crates/cairn-chunk Makefile
git commit -m "feat(chunk): erasure-coded chunker with bounded reassembly"
```

---

### Task 7: `cairn-primitives`

**Files:**
- Create: `crates/cairn-primitives/Cargo.toml`, `crates/cairn-primitives/src/lib.rs`, `src/secret.rs`, `src/entropy.rs`, `src/kdf.rs`, `src/aead.rs`, `src/x25519.rs`, `src/mlkem.rs`, `src/xwing.rs`, `crates/cairn-primitives/README.md`
- Create: `crates/cairn-primitives/tests/vectors/SOURCE.md` and one vector file per primitive
- Test: `crates/cairn-primitives/tests/kat.rs`, `crates/cairn-primitives/tests/negative.rs`
- Modify: `Makefile` (add `-p cairn-primitives` to the bare-metal build line)

**Interfaces:**
- Consumes: nothing.
- Produces:

```rust
pub enum PrimError { Entropy, InvalidLength, InvalidPublicKey, AuthenticationFailed, OutputTooLong }
pub struct SecretBytes<const N: usize>(/* private */);       // zeroized on drop; Debug prints "SecretBytes(..)"
pub trait Entropy { fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError>; }
pub struct CheckedEntropy<E: Entropy> { /* private */ }      // refuses constant or repeated output
pub fn hkdf_sha512(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), PrimError>;
pub mod aead {   // AES-256-GCM-SIV
    pub const KEY_LEN: usize = 32; pub const NONCE_LEN: usize = 12; pub const TAG_LEN: usize = 16;
    pub fn seal(key: &SecretBytes<32>, nonce: &[u8; 12], aad: &[u8], plaintext: &[u8]) -> Vec<u8>;   // ciphertext || tag
    pub fn open(key: &SecretBytes<32>, nonce: &[u8; 12], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, PrimError>;
}
pub mod x25519 {
    pub fn keygen(e: &mut impl Entropy) -> Result<(SecretBytes<32>, [u8; 32]), PrimError>;
    pub fn dh(sk: &SecretBytes<32>, pk: &[u8; 32]) -> Result<SecretBytes<32>, PrimError>;   // all-zero result -> InvalidPublicKey
}
pub mod mlkem768 {
    pub const PK_LEN: usize = 1184; pub const CT_LEN: usize = 1088; pub const SS_LEN: usize = 32;
    pub struct DecapsKey(/* private; zeroized on drop */);
    pub fn keygen(e: &mut impl Entropy) -> Result<(DecapsKey, [u8; PK_LEN]), PrimError>;
    pub fn encaps(pk: &[u8; PK_LEN], e: &mut impl Entropy) -> Result<([u8; CT_LEN], SecretBytes<32>), PrimError>;
    pub fn decaps(sk: &DecapsKey, ct: &[u8; CT_LEN]) -> SecretBytes<32>;
}
pub mod mlkem1024 { /* same shape; PK_LEN and CT_LEN copied from FIPS 203, not from memory */ }
pub mod xwing    { /* same shape; lengths copied from the X-Wing draft */ }
```

The generic combiner is not in this task: its construction is fixed by specification §4 and it is built in Phase 1.

- [ ] **Step 1: Collect the vectors from primary sources**

Into `tests/vectors/`: AES-256-GCM-SIV vectors from RFC 8452; X25519 vectors from RFC 7748 and from Project Wycheproof; HKDF-SHA-512 vectors from Project Wycheproof; ML-KEM-768 and ML-KEM-1024 key generation, encapsulation and decapsulation vectors from NIST's ACVP server repository or Project Wycheproof; X-Wing vectors from the current `draft-connolly-cfrg-xwing-kem`. `SOURCE.md` records, per file, the URL, the retrieval date and the SHA-256. If any primitive has no vector at a primary source, stop: "Blocked: needs a human". These files are protected from here on.

- [ ] **Step 2: Write the failing tests**

```rust
// kat.rs: one test per vector file; every vector in the file must pass; the test also asserts the file's SHA-256 equals SOURCE.md
fn aes_256_gcm_siv_rfc8452()
fn x25519_rfc7748()
fn hkdf_sha512_wycheproof()          // including the vectors marked invalid, which must return an error
fn mlkem768_keygen_encaps_decaps()
fn mlkem1024_keygen_encaps_decaps()
fn xwing_draft_vectors()
fn mlkem768_sizes_match_datasheet()  // PK_LEN 1184, CT_LEN 1088, SS_LEN 32
// negative.rs
fn open_rejects_flipped_tag_bit()         // every one of the 128 tag bits -> Err(AuthenticationFailed)
fn open_rejects_flipped_ciphertext_bit()
fn open_rejects_wrong_aad()
fn open_rejects_short_input()             // 0..=15 bytes -> Err(InvalidLength)
fn open_returns_no_plaintext_on_failure() // the Err variant carries no data
fn x25519_rejects_low_order_points()      // every public key Project Wycheproof's X25519 vectors flag as low order -> Err(InvalidPublicKey)
fn mlkem_decaps_of_modified_ciphertext_differs() // returns a different secret, not an error (implicit rejection)
fn mlkem_encaps_rejects_malformed_public_key()   // a coefficient out of range -> Err(InvalidPublicKey)
fn checked_entropy_rejects_constant_output()     // a source returning 0x00.. or 0xAA.. -> Err(Entropy)
fn checked_entropy_rejects_repeated_draw()       // the same 32 bytes twice -> Err(Entropy) on the second
fn keygen_fails_closed_on_bad_entropy()          // x25519, mlkem768, mlkem1024, xwing keygen all return Err(Entropy)
fn secret_debug_does_not_leak()                  // format!("{:?}", secret) == "SecretBytes(..)"
fn hkdf_output_too_long()                        // 255*64 + 1 bytes -> Err(OutputTooLong)
```

- [ ] **Step 3: Run them**

Run: `cargo test -p cairn-primitives`
Expected: FAIL.

- [ ] **Step 4: Implement** as thin wrappers over `aes-gcm-siv`, `x25519-dalek`, `hkdf` with `sha2`, `ml-kem`, and `x-wing`. Tag and secret comparisons use `subtle`. No primitive is implemented by hand. If `ml-kem` does not perform FIPS 203's check of an encapsulation key, stop and report it; do not write the check yourself. Each dependency gets its one-line justification in `README.md`.

- [ ] **Step 5: Evaluate FrodoKEM, time-boxed**

Add `frodo-kem-rs` 0.9.2 behind a feature `pairing-frodo` that requires the standard library, with a known-answer test from the FrodoKEM specification's vector files. If the vectors pass, keep the feature and record its licence, size and the fact that it is excluded from the bare-metal build. If they fail or no vectors can be found at a primary source, remove the dependency and write the gap into `stages/00_design/output/decisions.md` for Bobby.

- [ ] **Step 6: Run the gate**

Run: `make verify`
Expected: PASS, including the bare-metal build of `cairn-primitives` and `cargo deny`.

- [ ] **Step 7: Commit**

```bash
git add crates/cairn-primitives Makefile stages/00_design/output/decisions.md
git commit -m "feat(primitives): vetted wrappers with known-answer and negative tests"
```

---

## Phase 0 exit

All of the following, checked by a verifier in a different session who writes `stages/03_verify/output/phase0_verdict.md` with PASS, FAIL or BLOCKED and the commands it ran:

- `make verify` exits 0 on a fresh clone.
- `make model` exits 0, with H2 false.
- `design_review_2.md` has no open BREAK, and `decisions.md` records Bobby's approval of the specification freeze with its SHA-256.
- Every R1 to R12 row in specification §14 names a test, a lemma or a later phase.
- The README states what has not run: no protocol code exists, nothing has been on a radio, nothing has been audited.

Nothing is pushed or published by this plan. Phase 1 is planned from the frozen specification.

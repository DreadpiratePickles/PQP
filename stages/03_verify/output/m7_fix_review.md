# M7 fix review (M7R-1 to M7R-4, M7-F1 classification)

**INTERIM: no verdict**

Stopped on the owner's instruction on 2026-11-25 before the work was complete.
One AI session wrote this; no human cryptographer has seen it. Nothing here says
the fixes are correct: it lists what was read, what ran and what did not.

Range: `git diff 2a497b6..3bb389b`, branch `review/m7-fix`. The only commit of this
review adds this file and `crates/cairn-core/tests/m7_fix_review.rs`.

Placeholders below: `W` = this worktree, `S` = the reviewer's scratch directory
(may be cleared), `T` = the Cargo target directory `target/m7-fix-review` of the
main checkout. Nothing here needs `S`: every script is in the appendix, except
the copies of the tree (recreate: copy `W` to `S/after`, `git worktree`/archive of
`2a497b6` to `S/before`, copies of `W` to `S/mutacc`, `S/mutheap`, `S/mutfield`).

## Read

In full: the diff; `session/place.rs`, `create.rs`, `rows.rs`, `node/carrier.rs`,
`node/wiring.rs` and `braid/sender.rs` as changed; `cairn-accept` (`overtaken.rs`,
runner, `checker.rs`, `scenario.rs`, all tests); the Makefile; the changed tests;
specification lines 424 to 428, 602 to 607, 612, 737, 741 to 750, 894; the ruling.
Not read: the braid beyond the changed file, `ratchet/*` beyond the parts named.

## Gates (tip 3bb389b, exit status read directly, no pipe)

The status is of the tree before this commit. The new test file has not been
through clippy; it passed `cargo fmt --check`, and it was compiled and run once in
a scratch copy (test profile, `--features pairing`).

| Gate | Exit |
|---|---|
| fmt; fmt of conformance | 0; 0 |
| clippy workspace; cairn-core none; pairing; pairing+test-hooks | 0; 0; 0; 0 |
| heap scan, test profile; release profile | 0 (12 passed); 0 (12 passed) |
| cairn-core tests none; pairing; pairing+test-hooks | 0 (104 passed, 1 ignored); 0 (197, 1); 0 (281, 2) |
| wallet-link | 0 (49 passed, 0 ignored) |
| cairn-accept tests | 0 (41 passed) |
| riscv32 workspace; primitives frodo; cairn-core pairing | 0; 0; 0 |
| SHA lists f0, m3, m4a, m4b; protected hashes | 0 for each |
| `make accept-smoke` | 0 |
| `make demo` | 0 |
| conformance f0 | stopped while running, no result |
| conformance m4a, m4b, m3 | not run |
| `make verify` | not run |

Count difference (item 5): the first review's "75 wallet-link tests" came from
`cargo test -p cairn-wallet-link -p cairn-accept`: 49 wallet-link plus 26
cairn-accept. The crate has 49 tests before and after. No test was lost; the
first review's label was wrong.

## Probe results (item 1)

Host aarch64, release and test profile, both pairing modes, optical and SAS,
scenarios: plain, replacement, reboot (load from the stored record), dropped
flight 4, power cuts on R (writes 0,1,3,4) and I (0,1,4,5), refused then retried
commits ("flaky"), direct installs (ok, no x_0, P-12, store cut). 29 needles
(23, plus `os` and the five component secrets). A needle is seen in: live heap
(`live`), a block at free (`freed`), dead stack. All runs of the probe passed
(that is, they ran to the end); the probe only prints.

| Point (Optical, release) | before 2a497b6 | after 3bb389b |
|---|---|---|
| paired, live | S0=5 B_init=6 x0=2 CK_r2i=3 RSK_i2r=4 | x0=1 CK_r2i=1 RSK_i2r=2 (two live sessions) |
| 600 messages, live | S0=5 B_init=6 x0=1 | none |
| freed over the run, S0 / B_init / x0 | 5 / 6 / 1 | none |
| SAS 600 messages, live | S0=3 B_init=4 x0=2 | none |
| dead stack of a power-cut install (CutR 1) | S0=18 B_init=19 x0=9 and more | none |
| direct install ok I, dead stack | S0=1 RK_0=3 CK and RSK | none |
| after reboot, dead stack | x0=8 RK_0=6 CK_r2i=3 RSK=4/4 | x0=5 RK_0=4 CK_r2i=1 RSK=2/2 |
| worst dead stack during a pairing's flights | S0=18 B_init=19 | S0=5 B_init=5 (test profile 5/7) |

After the fix the stale S_0, B_init and spent x_0 copies the first review found in
live session blocks, in freed blocks and in dead stack after an install, a failed
install, a replacement and a power cut are gone in the runs above, in both
profiles. Still present after the fix: the dead-stack copies while a pairing runs
(the README says so), and, after a load from the record, copies in dead stack of
values that are still live (x_0, RK_0, CK, RSK). The probe of a loaded session
after x_0 is spent called `wipe_stack` first, so whether those copies outlive the
spend without it is NOT measured. Stored bytes: the medium and all frames hash the
same before and after in all 18 compared points, both modes (pairing, 150
messages, reboot, ratchet steps, replacement).

## Acceptance-run mutations (item 3)

Each mutant ran the four `accept-smoke` cells (200 conversations each, base seeds
1000, 2000, 3000, 4000) with the Makefile's `--expect-overtaken` value. Cell text
is `violations v / overtaken o, exit`. Reading: "v" is a violation not classified;
"o" a conversation classified `overtaken`.

| Mutant | 1000 | 2000 | 3000 | 4000 |
|---|---|---|---|---|
| A00_none | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A01_rule_b_never | 0v/0o exit 0 | 0v/0o exit 0 | 3v/0o exit 1 | 11v/0o exit 1 |
| A02_rule_g_never | 0v/0o exit 0 | 1v/0o exit 1 | 3v/0o exit 1 | 12v/0o exit 1 |
| A03_rule_g_behind_4 | 0v/0o exit 0 | 0v/1o exit 1 2116 | 0v/0o exit 0 | 0v/2o exit 1 4008,4050 |
| A04_floor_plus_1 | 200v/0o exit 1 | 200v/0o exit 1 | 200v/0o exit 1 | 200v/0o exit 1 |
| A05_window_8 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A06_no_lookahead | 0v/0o exit 0 | 1v/0o exit 1 | 0v/0o exit 0 | 0v/0o exit 1 |
| A07_lookahead_first_entry_only_missing | 2v/0o exit 1 | 2v/0o exit 1 | 4v/0o exit 1 | 1v/0o exit 1 |
| A08_skipped_dropped | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A09_kept_not_held | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A10_rule_c_never | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A11_G11_removed | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A12_rule_g_not_latched | 0v/0o exit 0 | 1v/0o exit 1 | 3v/0o exit 1 | 12v/0o exit 1 |
| A13_no_window_ahead | 0v/0o exit 0 | 1v/0o exit 1 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A14_resync_no_jump | 5v/0o exit 1 | 11v/0o exit 1 | 8v/0o exit 1 | 19v/0o exit 1 |
| A15_late_skipped_frame_raises_floor | 0v/0o exit 0 | 0v/0o exit 0 | 0v/0o exit 0 | 0v/1o exit 0 4008 |
| A16_lookahead_lost_if_entry0_overtaken | 0v/1o exit 1 1175 | 0v/1o exit 1 2022 | 0v/4o exit 1 3038,3068,3069,3094 | 0v/3o exit 1 4008,4013,4084 |
| A17_heard_not_cleared_at_entry | 0v/0o exit 0 | 0v/0o exit 0 | 1v/0o exit 1 | 5v/1o exit 1 4008 |
| A18_rule_g_once_ever | 0v/0o exit 0 | 0v/0o exit 0 | 1v/0o exit 1 | 0v/1o exit 0 4008 |
| A19_boot_resync_never | 0v/0o exit 0 | ? STOPPED | 0v/0o STOPPED | 0v/0o STOPPED |
| A20 to A28 | not run | not run | not run | not run |


Not run to the end: A19 (stopped in its cells), A20 to A28 (binaries built, not
run). Not run at all: the 1,000-conversation runs, mutants of
`crates/cairn-accept/src/overtaken.rs` against `tests/overtaken.rs`, the 30
heap-scan mutants and the 78 field-omission mutants. So no survivor list of the
heap units or of the in-place steps exists.

Classification of the results:

- Fails, nothing classified as overtaken: A01 (rule (b) never), A02 (rule (g)
  never), A04, A07, A12, A14.
- **Fails, and the defect is classified `overtaken`**: A16 (look-ahead lost when
  entry 0 was overtaken) in all four cells, with no violation in any: seeds 1175;
  2022; 3038, 3068, 3069, 3094; 4008, 4013, 4084. A03 (rule (g) fires two blocks
  late): 2116, 4050 beside 4008. A17 (heard not cleared) has one of its
  conversations, the known 4008, as overtaken and fails by violations.
  A16 and A03 fail only because the seed sets are pinned. Under the 2000-run
  cells' rule (`--max-overtaken-percent 1`) the same smoke rates would fail A16 only
  where they exceed 1 % (its 40 % cells at 2 % and 1.5 %) and pass at the 20 % cells (0.5 %);
  A03 (0.5 % and 1 %) would pass.
- A06 (no look-ahead) fails by one violation at 20 % bursty, and at 40 % bursty only
  because 4008 was expected and did not happen. A13 and A18 fail in one cell each.
- Not seen at all by these four cells (exit 0, same as the baseline, not hidden by
  the classification): A05 (window 8), A08 (skipped dropped), A09 (kept not held),
  A10 (rule (c) never), A11 (G11 removed), A15 (late skipped frame raises floor).
  Some of these may be visible only to unit tests; not checked.

## Findings so far

- **M7FR-1, minor (could be raised), spec 6.4 lines 424 and 428.** A kept
  "promotion owed" of a row is shown after a replacing pairing has put a new
  Pending session in its place: `tick` outputs status `Paired` and controller
  RESULT paired (`08 02`) for the peer while its only new session is Pending
  (RESULT carries no fingerprint). Reproduced: test
  `a_kept_promotion_is_not_shown_for_the_session_that_replaces_it`
  (`#[ignore]`, fails by assertion: `left: [Paired] right: []`). Suggested
  direction: drop or flush what is owed for a peer's rows at install or pair start.
- **M7FR-2, medium, outside this diff, spec 7.7 line 612 and R10.** Copies of
  key material in freed heap remain at three sites the fix did not touch, found
  by needles the first probe did not have: (a) `combine` grows its IKM `Vec` by
  `push_lp`, so each reallocation frees a block holding what was already pushed
  (only the final buffer is wiped): `RK_c` at every ratchet step (two per step in
  a release run: propose and accept) and `os`, `ss_s_r`, `ss_s_i`, `ss_ee`,
  `ss_1024`, `ss_frodo` during a pairing (5 to 16 frees each); (b)
  `Session::apply_ratchet` (`session/ratchet.rs` near 228) frees a 504-byte box
  after moving out of it, with the new epoch's CK and RSK in both directions; (c)
  dropping the pairing machine box (`node/wiring.rs` near 553) frees 240 bytes
  holding `PRK_rng`. Counted at the dealloc; whether and when the bytes are
  overwritten is not measured. (a) is the same class as M7R-4: `RK_c` after
  `S_(c+1)`, and the inputs of S_0. The `os` counts may include a test's own
  flight copy (blocks of 35, 70 and 32307 bytes). Not run: reading (b) and (c)
  in source; the ratchet counts are from the probe backtraces only.
- **M7FR-3, minor to medium, accept classification (item 6 of the ruling).**
  `overtaken` hides real faults that act only when a frame is overtaken in the
  drain: the in-order rerun that decides the class does not exercise them (A16;
  A03 partly). The pinned seed sets catch them in the smoke run; the 1 % cap of the
  large cells may not. The ruling's condition "one overtaken RESYNC per lost probe is
  enough" is the weak spot named in the source review. Not finished: larger runs and
  mutants of the conditions are needed before a severity is final.
- **M7FR-4, documentation, minor.** `crates/cairn-core/README.md` line 40
  (the `NewSession` / `take_seed` text) was read as garbled by a bad edit; recheck
  the sentence about the node taking the seed into a box against the code.

No safety assertion was found weakened in the test and Makefile changes (item 4):
the heap-scan file is append-only, `m7_review.rs` un-ignores three tests and adds
three, the smoke test's ignored 4008 test is replaced by `overtaken.rs` tests, per
ruling. Not read line by line twice. Not attacked yet to a conclusion: held frame of a deleted
or replaced row, outputs across a reboot (source read only; no finding besides
M7FR-1), device stack use (riscv not measured).

## Left to do, in order

1. `sh S/gates.sh` remainder, one at a time, status read directly: `make conformance
   MILESTONE=f0`, `m4a`, `m4b`, `m3`, then `make verify` once (in background).
   Then clippy with `pairing` and `pairing,test-hooks` on the new test file.
2. Remove `wipe_stack();` before `lossy` in `r10x.rs` and rerun
   `cargo test -p cairn-core --features pairing --locked --test r10x -- --nocapture`
   in `S/after` with `CARGO_TARGET_DIR=T/probe-after`, for the loaded-record case.
3. `python3.11 S/muts_acc.py run` (A19 again: delete its `acclogs` first; A20 to
   A28), then 1,000 conversations, seeds 50000 to 50999, 40 % bursty,
   `--max-overtaken-percent 1` for A00, A03, A05, A08 to A11, A15, A16.
4. `python3.11 S/muts_heap.py run`, then `python3.11 S/run_field.py`.
5. Mutants of `overtaken.rs` (seal order, block comparison, epoch equality, drain
   start, heard, node check, opened_resyncs) against its tests.
6. Classify M7FR-2 (b) and (c) in source; add ignored reproductions; survivor-killing
   tests; verdict.


## Appendix: scripts and probe

### Probe instrumentation (source diff of S/after; the same marks in S/before, seed marks placed at function entry; also set workspace lint unsafe_code = "allow")

```diff
--- W/crates/cairn-core/src/lib.rs	2026-11-25 08:23:38
+++ S/after/crates/cairn-core/src/lib.rs	2026-11-25 08:41:16
@@ -66,3 +66,29 @@
     I2R,
     R2I,
 }
+
+/// Reviewer's scratch probe: never in the repository.
+pub mod probe {
+    use core::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
+    pub const N: usize = 29;
+    pub static RECORD: AtomicBool = AtomicBool::new(false);
+    pub static NEEDLES: [[AtomicU8; 32]; N] = [const { [const { AtomicU8::new(0) }; 32] }; N];
+    #[inline(never)]
+    pub fn rec(which: usize, bytes: &[u8; 32]) {
+        if which < N && RECORD.load(Relaxed) && NEEDLES[which].iter().all(|b| b.load(Relaxed) == 0) {
+            for (a, b) in NEEDLES[which].iter().zip(bytes.iter()) { a.store(*b ^ 0xA5, Relaxed); }
+        }
+    }
+    pub fn rec2(which: usize, bytes: &[u8; 32]) {
+        let w = if NEEDLES[which].iter().all(|b| b.load(Relaxed) == 0) { which } else { which + 1 };
+        rec(w, bytes);
+    }
+    pub fn label(l: &str, bytes: &[u8; 32]) {
+        use crate::labels::*;
+        for (n, x) in [(3, LABEL_RATCHET_ROOT), (4, LABEL_CHAIN_I2R), (5, LABEL_CHAIN_R2I), (6, LABEL_RESYNC_I2R), (7, LABEL_RESYNC_R2I)] { if l == x { rec(n, bytes); } }
+    }
+    pub fn keys(next: u32, k: &crate::ratchet::EpochKeys) {
+        if next == 1 { rec(12, k.rk.expose()); rec(13, k.ck_i2r.expose()); rec(14, k.ck_r2i.expose()); rec(15, k.rsk_i2r.expose()); rec(16, k.rsk_r2i.expose()); }
+        if next == 2 { rec(17, k.rk.expose()); }
+    }
+}
--- W/crates/cairn-core/src/pairing/derive.rs	2026-11-25 08:23:38
+++ S/after/crates/cairn-core/src/pairing/derive.rs	2026-11-25 08:41:16
@@ -148,6 +148,7 @@
     pub fn new(phone_entropy: &SecretBytes<32>, node_entropy: SecretBytes<32>) -> Self {
         let prk = hkdf_extract_sha256(phone_entropy.expose(), node_entropy.expose());
         drop(node_entropy);
+        crate::probe::rec2(20, prk.expose());
         PairingDraws { prk, last: 0 }
     }
 
@@ -333,6 +334,7 @@
     th: &[u8; 32],
     x: &RootInputs<'_>,
 ) -> Result<Derived, CoreError> {
+    if let Some(os) = x.os { crate::probe::rec(23, os.expose()); } crate::probe::rec(24, x.ss_s_r.expose()); crate::probe::rec(25, x.ss_s_i.expose()); crate::probe::rec(26, x.ss_ee.expose()); crate::probe::rec(27, x.ss_1024.expose()); crate::probe::rec(28, x.ss_frodo.expose());
     let mut comps: Vec<Component<'_>> = Vec::with_capacity(6);
     match (mode, x.os) {
         (Mode::Optical, Some(os)) => comps.push(Component {
@@ -386,6 +388,7 @@
     let k_conf = expand32(&rk0, LABEL_SESSION_CONFIRM_KEY)?;
     let s_0 = expand32(&rk0, LABEL_SESSION_CLASSICAL_ROOT)?;
     let b_init = expand32(&rk0, LABEL_SESSION_BRAID_INIT)?;
+    crate::probe::rec(18, k_conf.expose()); crate::probe::rec(19, rk0.expose());
     drop(rk0);
     let conf_i = conf(&k_conf, LABEL_PAIR_CONFIRM_I, th)?;
     let conf_r = conf(&k_conf, LABEL_PAIR_CONFIRM_R, th)?;
--- W/crates/cairn-core/src/ratchet/machine.rs	2026-11-25 08:23:38
+++ S/after/crates/cairn-core/src/ratchet/machine.rs	2026-11-25 08:27:31
@@ -284,6 +284,7 @@
     let Ok((x, public)) = x25519::keygen(source) else {
         return Ok(rng_failed());
     };
+    if next == 1 { crate::probe::rec(8, x.expose()); } if next == 2 { crate::probe::rec(9, x.expose()); }
     let peer_x = st.peer_x.as_ref().ok_or_else(damaged)?;
     // A stored X_c with an all-zero output passed no guard of line 737: damaged.
     let dh = x25519::dh(&x, peer_x).map_err(|_| damaged())?;
@@ -300,8 +301,11 @@
         pairing.th,
         next,
     )?;
+    if next == 1 { crate::probe::rec(22, dh.expose()); }
     drop(dh);
+    if next == 1 { crate::probe::rec(10, s_next.expose()); } if next == 2 { crate::probe::rec(11, s_next.expose()); }
     let keys = epoch_keys(s_next)?;
+    crate::probe::keys(next, &keys);
     let rk = copy(&keys.rk);
     let absorb = absorbed.is_some();
     // Room for every effect: a vector that moved would free the old buffer
@@ -365,8 +369,11 @@
         pairing.th,
         next,
     )?;
+    if next == 1 { crate::probe::rec(22, dh.expose()); }
     drop(dh);
+    if next == 1 { crate::probe::rec(10, s_next.expose()); } if next == 2 { crate::probe::rec(11, s_next.expose()); }
     let keys = epoch_keys(s_next)?;
+    crate::probe::keys(next, &keys);
     let rk = copy(&keys.rk);
     let mut effects = Vec::with_capacity(5);
     if switched {
--- W/crates/cairn-core/src/session/create.rs	2026-11-25 08:23:38
+++ S/after/crates/cairn-core/src/session/create.rs	2026-11-25 08:27:31
@@ -222,6 +222,7 @@
         profile: Profile,
         rng: &mut CheckedEntropy<E>,
     ) -> Result<Session, CoreError> {
+        crate::probe::rec(0, seed.s0.expose()); crate::probe::rec(1, seed.b_init.expose()); if let Some(x) = &seed.x0_secret { crate::probe::rec(2, x.expose()); }
         // R waits holding x_0 (§9.1); without it the session cannot step.
         if seed.role == Role::R && seed.x0_secret.is_none() {
             return Err(CoreError::Store(StoreError::Parse));
@@ -281,5 +282,6 @@
     hkdf_expand_sha256(secret, label.as_bytes(), &mut out).map_err(CoreError::Prim)?;
     let key = SecretBytes::new(out);
     out.zeroize();
+    crate::probe::label(label, key.expose());
     Ok(key)
 }
```

### r10x.rs (S/after/crates/cairn-core/tests/)

```rust
//! Reviewer's extended probe (scratch only).
#![cfg(feature = "pairing")]
#![allow(unused)]
mod wiring_support;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use cairn_core::controller::Mode;
use cairn_core::node::{InstallStatus, Node, Output};
use cairn_core::{FullSeed, Role, Fingerprint};
use cairn_core::probe::{N as K, NEEDLES, RECORD};
use cairn_primitives::SecretBytes;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN};
use cairn_store::mem::MemMedium;
use wiring_support::*;

const NAMES: [&str; K] = ["S0","B_init","x0","RK_0","CK_i2r_0","CK_r2i_0","RSK_i2r_0","RSK_r2i_0","x_1","x_2","S_1","S_2","RK_1","CK_i2r_1","CK_r2i_1","RSK_i2r_1","RSK_r2i_1","RK_2","K_conf","RK0pair","PRK_rngR","PRK_rngI","dh_1","os","ss_s_r","ss_s_i","ss_ee","ss_1024","ss_frodo"];
static ARMED: AtomicBool = AtomicBool::new(false);
static BT_SEEN: AtomicUsize = AtomicUsize::new(0);
static FREED: [AtomicUsize; K] = [const { AtomicUsize::new(0) }; K];
static FREED_SIZE: [AtomicUsize; K] = [const { AtomicUsize::new(0) }; K];
const SLOTS: usize = 1 << 17;
static PTRS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LENS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LOCK: AtomicBool = AtomicBool::new(false);
fn lock() { while LOCK.swap(true, Acquire) { std::hint::spin_loop() } }
fn unlock() { LOCK.store(false, Release) }
fn slot(p: usize) -> usize { (p >> 4).wrapping_mul(0x9E3779B97F4A7C15) >> (64 - 17) }
fn add(p: usize, n: usize) { lock(); let mut s = slot(p); loop { let v = PTRS[s].load(Relaxed); if v == 0 || v == 1 { PTRS[s].store(p, Relaxed); LENS[s].store(n, Relaxed); break; } s = (s + 1) % SLOTS; } unlock(); }
fn del(p: usize) { lock(); let mut s = slot(p); loop { let v = PTRS[s].load(Relaxed); if v == p { PTRS[s].store(1, Relaxed); break; } if v == 0 { break; } s = (s + 1) % SLOTS; } unlock(); }
static SET: [AtomicBool; K] = [const { AtomicBool::new(false) }; K];
// First masked byte of each needle, to make the scan quick.
#[inline(never)]
fn at(p: *const u8, k: usize) -> bool {
    for j in 0..32 { let v = unsafe { core::ptr::read_volatile(p.add(j)) } ^ 0xA5; if v != NEEDLES[k][j].load(Relaxed) { return false; } }
    true
}
#[inline(never)]
fn count(p: *const u8, len: usize, k: usize) -> usize { if len < 32 { return 0; } let f = NEEDLES[k][0].load(Relaxed) ^ 0xA5; let mut c = 0; for i in 0..=len - 32 { if unsafe { core::ptr::read_volatile(p.add(i)) } == f && at(unsafe { p.add(i) }, k) { c += 1; } } c }
fn inspect(p: *const u8, len: usize) { if !ARMED.load(Relaxed) { return; } for k in 0..K { if SET[k].load(Relaxed) { let c = count(p, len, k); if c > 0 { FREED[k].fetch_add(c, Relaxed); FREED_SIZE[k].store(len, Relaxed);
 if std::env::var_os("R10_BT").is_some() && k < 23 && BT_SEEN.fetch_add(1, Relaxed) < 12 { ARMED.store(false, Relaxed); eprintln!("FREED needle {} size {len}\n{}", NAMES[k], std::backtrace::Backtrace::force_capture()); ARMED.store(true, Relaxed); } } } } }
struct Scan;
unsafe impl GlobalAlloc for Scan {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { let p = System.alloc_zeroed(l); if !p.is_null() { add(p as usize, l.size()) } p }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { self.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { inspect(p, l.size()); del(p as usize); System.dealloc(p, l) }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = self.alloc(Layout::from_size_align_unchecked(n, l.align()));
        if !q.is_null() { core::ptr::copy_nonoverlapping(p, q, l.size().min(n)); self.dealloc(p, l); } q }
}
#[global_allocator]
static G: Scan = Scan;

#[inline(never)]
fn live() -> [usize; K] {
    let mut out = [0; K];
    for k in 0..K { if SET[k].load(Relaxed) { for s in 0..SLOTS { let p = PTRS[s].load(Relaxed); if p > 1 { let l = LENS[s].load(Relaxed); let c = count(p as *const u8, l, k); if c > 0 && std::env::var_os("R10_LIVE").is_some() { let offs: Vec<usize> = (0..=l - 32).filter(|i| at(unsafe { (p as *const u8).add(*i) }, k)).collect(); println!("      live {} in block of {l} at {offs:?}", NAMES[k]); } out[k] += c; } } } }
    out
}
#[inline(never)]
fn dead_stack() -> [usize; K] {
    const LEN: usize = 256 * 1024;
    let here = 0u8; let top = (&here as *const u8 as usize) - 1024;
    let mut out = [0; K];
    for k in 0..K { if SET[k].load(Relaxed) { out[k] = count((top - LEN) as *const u8, LEN, k); } }
    out
}
static MAXST: [AtomicUsize; K] = [const { AtomicUsize::new(0) }; K];
#[inline(never)]
fn wipe_small() { let mut a = [0u8; 300 * 1024]; for b in a.iter_mut() { unsafe { core::ptr::write_volatile(b, 0) } } std::hint::black_box(&a); }
#[inline(never)]
fn wipe_stack() { let mut a = [0u8; 512 * 1024]; for b in a.iter_mut() { unsafe { core::ptr::write_volatile(b, 0) } } std::hint::black_box(&a); }
fn thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T { std::thread::Builder::new().stack_size(32 << 20).spawn(f).unwrap().join().unwrap() }
fn clear() { for k in 0..K { SET[k].store(false, Relaxed); for b in &NEEDLES[k] { b.store(0, Relaxed); } FREED[k].store(0, Relaxed); FREED_SIZE[k].store(0, Relaxed); MAXST[k].store(0, Relaxed); } }
fn show(c: [usize; K]) -> String { let v: Vec<String> = (0..K).filter(|k| c[*k] > 0).map(|k| format!("{}={}", NAMES[k], c[k])).collect(); if v.is_empty() { "none".into() } else { v.join(" ") } }
fn cp(label: &str) {
    if !ARMED.load(Relaxed) { return; }
    let d = dead_stack();
    let l = live();
    println!("   {label}: live [{}] deadstack [{}]", show(l), show(d));
}
fn measure(name: String, rec: fn(), f: impl FnOnce() + Send + 'static) {
    clear();
    RECORD.store(true, SeqCst);
    thread(move || rec());
    RECORD.store(false, SeqCst);
    let mut n = 0;
    for k in 0..K { let any = NEEDLES[k].iter().any(|b| b.load(Relaxed) != 0); SET[k].store(any, Relaxed); n += usize::from(any); }
    println!("## {name} ({n} needles)");
    thread(move || { wipe_stack(); ARMED.store(true, SeqCst); f(); ARMED.store(false, SeqCst); });
    let fr = std::array::from_fn(|k| FREED[k].load(Relaxed)); 
    let sz: Vec<String> = (0..K).filter(|k| FREED[*k].load(Relaxed) > 0).map(|k| format!("{}:{}", NAMES[k], FREED_SIZE[k].load(Relaxed))).collect();
    println!("   total: freed [{}] sizes {sz:?} flights' worst dead stack [{}]", show(fr), show(std::array::from_fn(|k| MAXST[k].load(Relaxed))));
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum How { Plain, CutR(u64), CutI(u64), DropF4 }
fn two() -> (Box<Side>, Box<Side>) { (Box::new(provisioned(11, 10_000)), Box::new(provisioned(22, 20_000))) }
fn run_pair(i: &mut Side, r: &mut Side, mode: Mode, how: How) {
    let mut done = false;
    let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
        if ARMED.load(Relaxed) { let d = dead_stack(); for k in 0..K { MAXST[k].fetch_max(d[k], Relaxed); } wipe_small(); }
        match how {
            How::CutR(k) if to == Who::R && is_flight3(bytes) && !done => { done = true; let at = node.medium().mutations() + k; node.medium_mut().fail_at(at, false); }
            How::CutI(k) if to == Who::I && is_flight4(bytes) && !done => { done = true; let at = node.medium().mutations() + k; node.medium_mut().fail_at(at, false); }
            How::DropF4 if is_flight4(bytes) => return false,
            _ => {}
        }
        true
    };
    pair(i, r, mode, &mut hook);
}
fn msgs(i: &mut Side, r: &mut Side, n: usize) { for k in 0..n { let t = format!("m{k}"); exchange(i, r, 1, &t); exchange(r, i, 1, &t); } }
fn lossy1(x: &mut Side, y: &mut Side, to: &cairn_core::Fingerprint, k: u64) { let mut out = x.node.tick(1_000_000 + k * 1000); if let Ok(o) = x.node.send(to, b"hi") { out.extend(o); } for f in carrier_frames(&out) { for g in carrier_frames(&y.node.on_carrier(&f)) { x.node.on_carrier(&g); } } }
fn lossy(i: &mut Side, r: &mut Side, n: usize) { let (a, b) = (i.fp(), r.fp()); for k in 0..n as u64 { lossy1(i, r, &b, k); lossy1(r, i, &a, k); } }
fn cs(s: &Side) -> Option<u32> { s.node.sessions().first().and_then(|s| s.view.as_ref().map(|v| v.cs)) }
fn reboot_side(s: Box<Side>, start: u128) -> Box<Side> { let Side { node, phone, log, sas, replace } = *s; Box::new(Side { node: reboot(node, start), phone, log, sas, replace }) }
fn rec_plain(mode: Mode) { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, How::Plain); msgs(&mut i, &mut r, 120); assert!(cs(&i) >= Some(2)); }
fn rec_o() { rec_plain(Mode::Optical) } fn rec_s() { rec_plain(Mode::Sas) }
fn rec_of(m: Mode) -> fn() { match m { Mode::Optical => rec_o, _ => rec_s } }
fn rec_rep(m: Mode) -> fn() { fn o() { go(Mode::Optical) } fn s() { go(Mode::Sas) }
    // First pairing not recorded, second recorded.
    fn go(m: Mode) { RECORD.store(false, SeqCst); let (mut i, mut r) = two(); run_pair(&mut i, &mut r, m, How::Plain); i.replace = true; r.replace = true; RECORD.store(true, SeqCst); run_pair(&mut i, &mut r, m, How::Plain); msgs(&mut i, &mut r, 120); }
    match m { Mode::Optical => o, _ => s } }
fn sec(n: u8) -> SecretBytes<32> { SecretBytes::new(std::array::from_fn(|k| (k as u8).wrapping_mul(37).wrapping_add(n))) }
fn fseed(role: Role, x: bool) -> FullSeed {
    let x0 = sec(0x51); let public = cairn_primitives::x25519::public_key(&x0);
    FullSeed { role, s0: sec(0x11), th: [7; 32], fp_i: [1; 32], fp_r: [2; 32], x0_public: public, x0_secret: (role == Role::R && x).then_some(x0), b_init: sec(0x31) }
}
struct Flaky {
    inner: MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Flaky {
    fn refused(&self) -> bool {
        match self.skip.get() {
            None => false,
            Some(0) => true,
            Some(n) => {
                self.skip.set(Some(n - 1));
                false
            }
        }
    }
}

impl Medium for Flaky {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
        prefer_not: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in, prefer_not)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(&self, id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(id, slot)
    }
    fn write_record(&mut self, id: u16, slot: RecordSlot, b: &[u8]) -> Result<(), MediumError> {
        self.inner.write_record(id, slot, b)
    }
    fn destroy_record(&mut self, id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(id, slot)
    }
}


type FN = Node<Flaky, SeqEntropy>;
fn flaky(skip: &Rc<Cell<Option<u32>>>, start: u128) -> FN { FN::boot(Flaky { inner: medium(), skip: skip.clone() }, SeqEntropy { next: start }, config()).unwrap().0 }
fn inst(n: &mut FN, role: Role, st: InstallStatus) -> Vec<Vec<u8>> { let seed = Box::new(fseed(role, true)); wipe_stack(); carrier_frames(&n.install_session(*seed, st).unwrap()) }
const FI: Fingerprint = [1; 32]; const FR: Fingerprint = [2; 32];
/// Every send and receipt is first refused (nothing written) and then retried.
fn flaky_run() {
    let (a, b) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(None)));
    let (mut i, mut r) = (Box::new(flaky(&a, 1_000)), Box::new(flaky(&b, 9_000)));
    let hello = inst(&mut i, Role::I, InstallStatus::Paired);
    inst(&mut r, Role::R, InstallStatus::Pending);
    for f in &hello { r.on_carrier(f); }
    cp("flaky installed");
    for n in 0..120u32 {
        for dir in 0..2 {
            let (from, to, sf, st, peer) = if dir == 0 { (&mut i, &mut r, &a, &b, FR) } else { (&mut r, &mut i, &b, &a, FI) };
            sf.set(Some(0)); assert!(from.send(&peer, b"x").is_err()); sf.set(None);
            let out = carrier_frames(&from.send(&peer, b"x").unwrap());
            let mut got = 0;
            for f in &out { st.set(Some(0)); let o = to.on_carrier(f); assert!(delivered(&o).is_empty()); st.set(None); got += delivered(&to.on_carrier(f)).len(); }
            assert_eq!(got, 1);
        }
        if n == 20 { cp("flaky before step"); }
        if n == 60 { cp(&format!("flaky middle cs {:?} {:?}", i.sessions()[0].view.unwrap().cs, r.sessions()[0].view.unwrap().cs)); }
    }
    cp(&format!("flaky end cs {:?}", i.sessions()[0].view.unwrap().cs));
    i.delete_session(&FR).unwrap(); r.delete_session(&FI).unwrap();
    cp("flaky deleted");
}
fn direct(name: &'static str, role: Role, x: bool, prep: fn(&mut N)) {
    fn rec() { let mut n = boot(medium(), 5_000); let _ = n.install_session(fseed(Role::I, true), InstallStatus::Paired); let mut n = boot(medium(), 6_000); let _ = n.install_session(fseed(Role::R, true), InstallStatus::Pending); }
    measure(format!("direct {name} {role:?}"), rec, move || {
        let mut n = Box::new(boot(medium(), 5_000)); prep(&mut n);
        let seed = Box::new(fseed(role, x)); wipe_stack();
        let st = if role == Role::I { InstallStatus::Paired } else { InstallStatus::Pending };
        let out = n.install_session(*seed, st).map(|o| o.len());
        cp(&format!("{out:?}"));
    });
}
#[test]
fn control() {
    clear();
    NEEDLES[0].iter().enumerate().for_each(|(j, b)| b.store(j as u8 + 3, Relaxed)); SET[0].store(true, Relaxed);
    thread(|| { wipe_stack(); ARMED.store(true, SeqCst); let mut v = vec![0u8; 64]; for j in 0..32 { v[j] = NEEDLES[0][j].load(Relaxed) ^ 0xA5; } let lv = live()[0]; drop(v);
      #[inline(never)] fn plant() { let mut a = [0u8; 16384]; for j in 0..32 { let v = NEEDLES[0][j].load(Relaxed) ^ 0xA5; unsafe { core::ptr::write_volatile(&mut a[j], v) } } std::hint::black_box(&a); }
      plant(); let st = dead_stack()[0]; ARMED.store(false, SeqCst); println!("CONTROL live {lv} freed {} dead {st}", FREED[0].load(Relaxed)); assert_eq!((lv, FREED[0].load(Relaxed)), (1, 1)); assert!(st >= 1); });
}
#[test]
fn r10x() {
    for mode in [Mode::Optical, Mode::Sas] {
        measure(format!("{mode:?} plain"), rec_of(mode), move || { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, How::Plain); cp("paired"); wipe_stack(); msgs(&mut i, &mut r, 20); cp(&format!("20 msgs cs {:?} {:?}", cs(&i), cs(&r))); msgs(&mut i, &mut r, 20); cp(&format!("40 msgs cs {:?} {:?}", cs(&i), cs(&r))); msgs(&mut i, &mut r, 30); cp(&format!("70 msgs cs {:?} {:?}", cs(&i), cs(&r))); msgs(&mut i, &mut r, 230); cp(&format!("600 msgs cs {:?} {:?}", cs(&i), cs(&r))); let (a, b) = (i.fp(), r.fp()); i.node.delete_session(&b).unwrap(); r.node.delete_session(&a).unwrap(); cp("deleted"); });
        measure(format!("{mode:?} replace, needles of the second"), rec_rep(mode), move || { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, How::Plain); i.replace = true; r.replace = true; run_pair(&mut i, &mut r, mode, How::Plain); cp("paired"); wipe_stack(); msgs(&mut i, &mut r, 300); cp("600 msgs"); });
        measure(format!("{mode:?} replace, needles of the first"), rec_of(mode), move || { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, How::Plain); msgs(&mut i, &mut r, 10); i.replace = true; r.replace = true; run_pair(&mut i, &mut r, mode, How::Plain); cp("replaced"); });
        measure(format!("{mode:?} reboot"), rec_of(mode), move || { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, How::Plain); let mut i = reboot_side(i, 900_000); let mut r = reboot_side(r, 800_000); cp("rebooted"); wipe_stack(); lossy(&mut i, &mut r, 60); cp(&format!("120 msgs cs {:?} {:?}", cs(&i), cs(&r))); lossy(&mut i, &mut r, 240); cp(&format!("600 msgs cs {:?} {:?}", cs(&i), cs(&r))); });
        for how in [How::DropF4, How::CutR(0), How::CutR(1), How::CutR(3), How::CutR(4), How::CutI(0), How::CutI(1), How::CutI(4), How::CutI(5)] {
            measure(format!("{mode:?} {how:?}"), rec_of(mode), move || { let (mut i, mut r) = two(); run_pair(&mut i, &mut r, mode, how); cp(&format!("end {:?} {:?} rows {:?}/{:?}", i.results(), r.results(), rows(&i.node).len(), rows(&r.node).len())); let i = reboot_side(i, 900_000); let r = reboot_side(r, 800_000); cp(&format!("rebooted rows {}/{}", rows(&i.node).len(), rows(&r.node).len())); });
        }
    }
    measure("flaky steps".into(), flaky_run, flaky_run);
    fn none(_: &mut N) {}
    fn same(n: &mut N) { n.install_session(FullSeed { role: Role::I, s0: SecretBytes::new([9; 32]), th: [1; 32], fp_i: [1; 32], fp_r: [2; 32], x0_public: [9; 32], x0_secret: None, b_init: SecretBytes::new([8; 32]) }, InstallStatus::Paired).unwrap(); }
    fn cut(n: &mut N) { let at = n.medium().mutations() + 1; n.medium_mut().fail_at(at, false); }
    direct("ok", Role::I, false, none); direct("ok", Role::R, true, none); direct("no x0", Role::R, false, none); direct("P-12", Role::I, false, same); direct("store cut", Role::I, false, cut); direct("store cut", Role::R, true, cut);
}
```

### bytes.rs

```
#![cfg(feature = "pairing")]
mod wiring_support;
use cairn_core::controller::Mode;
use cairn_primitives::hash::sha256;
use wiring_support::*;
fn h(l: &str, i: &Side, r: &Side, frames: &[u8]) { println!("BYTES {l} {:02x?} {:02x?} {:02x?}", &sha256(&[&i.node.medium().dump()])[..8], &sha256(&[&r.node.medium().dump()])[..8], &sha256(&[frames])[..8]); }
fn rb(s: Side, start: u128) -> Side { let Side { node, phone, log, sas, replace } = s; Side { node: reboot(node, start), phone, log, sas, replace } }
#[test]
fn bytes() {
    for mode in [Mode::Optical, Mode::Sas] {
        let (mut i, mut r) = (provisioned(11, 10_000), provisioned(22, 20_000));
        pair(&mut i, &mut r, mode, &mut pass); h("paired", &i, &r, &[]);
        let (a, b) = (i.fp(), r.fp());
        let mut all = Vec::new();
        for n in 0..150u32 {
            if n == 33 { i = rb(i, 900_000); r = rb(r, 800_000); h("reboot", &i, &r, &all); }
            for d in 0..2 { let (x, y, to) = if d == 0 { (&mut i, &mut r, b) } else { (&mut r, &mut i, a) };
                for f in carrier_frames(&x.node.send(&to, &n.to_be_bytes()).unwrap()) { all.extend(&f); for g in carrier_frames(&y.node.on_carrier(&f)) { all.extend(&g); x.node.on_carrier(&g); } }
                for f in carrier_frames(&x.node.tick(u64::from(n) * 1000)) { all.extend(&f); y.node.on_carrier(&f); }
            }
            if n % 30 == 0 { h(&format!("msg {n}"), &i, &r, &all); }
        }
        h("end", &i, &r, &all);
        i.replace = true; r.replace = true;
        pair(&mut i, &mut r, mode, &mut pass); h("replaced", &i, &r, &all);
    }
}
```

### gates.sh

```
#!/bin/bash
cd W || exit 9
export CARGO_TARGET_DIR=T
S=S
: > $S/status.txt
g(){ n=$1; shift; s=$(date +%s); "$@" > $S/logs/$n.log 2>&1; c=$?; echo "$n $c $(( $(date +%s)-s ))s" >> $S/status.txt; }
git rev-parse HEAD >> $S/status.txt
g fmt cargo fmt --check
g fmt_conf cargo fmt --manifest-path conformance/Cargo.toml --check
g clippy_ws cargo clippy --workspace --all-targets --locked -- -D warnings
g clippy_none cargo clippy -p cairn-core --all-targets --locked -- -D warnings
g clippy_pair cargo clippy -p cairn-core --all-targets --features pairing --locked -- -D warnings
g clippy_hooks cargo clippy -p cairn-core --all-targets --features pairing,test-hooks --locked -- -D warnings
g heap_test cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan
g heap_rel cargo test --release --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan
g core_none cargo test -p cairn-core --locked --no-fail-fast
g core_pair cargo test -p cairn-core --features pairing --locked --no-fail-fast
g core_hooks cargo test -p cairn-core --features pairing,test-hooks --locked --no-fail-fast
g wallet cargo test -p cairn-wallet-link --locked --no-fail-fast
g wallet_ws cargo test -p cairn-wallet-link --all-features --locked --no-fail-fast
g accept_t cargo test -p cairn-accept --locked --no-fail-fast
g rv_ws cargo build --workspace --exclude cairn-sim --exclude cairn-accept --target riscv32imac-unknown-none-elf --locked
g rv_prim cargo build -p cairn-primitives --features pairing-frodo --target riscv32imac-unknown-none-elf --locked
g rv_pair cargo build -p cairn-core --features pairing --target riscv32imac-unknown-none-elf --locked
for m in f0 m3 m4a m4b; do g sha_$m shasum -a 256 -c stages/02_build/loop/$m/oracle.sha256; done
g protected python3.11 scripts/check_protected.py --require-core protected.sha256
g smoke make accept-smoke
g demo make demo
for m in f0 m4a m4b m3; do g conf_$m make conformance MILESTONE=$m; done
g verify make verify
echo DONE >> $S/status.txt
```

### muts_acc.py

```
import sys,subprocess,os,shutil
S='S'
C=S+'/mutacc/crates/cairn-core/src/'
M={
'A00_none':[],
'A01_rule_b_never':[('session/send.rs','if !self.sync.heard && block >= 1 {','if false && !self.sync.heard && block >= 1 {')],
'A02_rule_g_never':[('session/window.rs','if reported.saturating_add(behind) <= block','if false && reported.saturating_add(behind) <= block')],
'A03_rule_g_behind_4':[('session/window.rs','if reported.saturating_add(behind) <= block','if reported.saturating_add(behind + 2) <= block')],
'A04_floor_plus_1':[('resync/receiver.rs','let from = wide(b.max(st.opened), 1);','let from = wide(b.max(st.opened), 2);')],
'A05_window_8':[('resync/receiver.rs','let to = wide(b, p.window)','let to = wide(b, 8)')],
'A06_no_lookahead':[('chain/recv.rs','let ram = self.ram_index.iter().zip(self.ram.iter());','let ram = self.ram_index.iter().zip(self.ram.iter()).take(0);')],
'A07_lookahead_first_entry_only_missing':[('chain/recv.rs','let ram = self.ram_index.iter().zip(self.ram.iter());','let ram = self.ram_index.iter().zip(self.ram.iter()).skip(1);')],
'A08_skipped_dropped':[('chain/recv.rs','            skipped.push(epoch, counter_at(block, *index), entry.move_out());','            let _ = (epoch, counter_at(block, *index), &skipped); drop(entry.move_out());')],
'A09_kept_not_held':[('resync/receiver.rs','if st.kept != 0 && kept < from && st.kept < p.max_block {','if false && st.kept != 0 && kept < from && st.kept < p.max_block {')],
'A10_rule_c_never':[('session/sync.rs','        u64::from(report.ack_block) >= stale','        false && u64::from(report.ack_block) >= stale')],
'A11_G11_removed':[('session/window.rs','        } else if fields.ack_epoch < sending_epoch {\n            Some(0)','        } else if fields.ack_epoch < sending_epoch {\n            None')],
'A12_rule_g_not_latched':[('session/send.rs','        if self.sync.rule_g_owed > 0 {','        if false && self.sync.rule_g_owed > 0 {')],
'A13_no_window_ahead':[('session/sync.rs','        for (chain, recv, rsk) in self.live_chains() {','        for (chain, recv, rsk) in self.live_chains().take(1) {')],
'A14_resync_no_jump':[('session/window.rs','            hot.recv.jump_to(block, &mut hot.skipped)?;','            let _ = block;')],
'A15_late_skipped_frame_raises_floor':[('session/receive.rs','        self.erase(held)?;\n        self.advance_recv_epoch(epoch)?;','        if let Held::Skipped { .. } = held { let b = self.state.hot.recv.current_block(); let r = &mut self.state.hot.recv_resync; r.opened = r.opened.max(b.saturating_add(6)); }\n        self.erase(held)?;\n        self.advance_recv_epoch(epoch)?;')],
'A16_lookahead_lost_if_entry0_overtaken':[('session/receive.rs','        self.erase(held)?;\n        self.advance_recv_epoch(epoch)?;','        let oo = matches!(held, Held::Live(r) if r.ahead == 1 && r.index != 0);\n        self.erase(held)?;\n        if oo { self.state.hot.recv.test_drop_ram(); }\n        self.advance_recv_epoch(epoch)?;'),('chain/recv.rs','    pub fn current_block(&self) -> u32 {','    pub(crate) fn test_drop_ram(&mut self) { self.ram.clear(); self.ram_index.clear(); }\n    pub fn current_block(&self) -> u32 {')],
'A17_heard_not_cleared_at_entry':[('session/send.rs','        self.sync.heard = false;\n        self.sync.rule_g_owed = 0;','        self.sync.rule_g_owed = 0;')],
'A18_rule_g_once_ever':[('session/window.rs','(self.sync.rule_g_block != Some(sending_block) || self.at_announced())','(self.sync.rule_g_block.is_none() || self.at_announced())')],
'A19_boot_resync_never':[('session/compose.rs','        let decision = self.decide_now(owed, DecisionPoint::Load);','        let decision = self.decide_now(owed, DecisionPoint::Load);') ],
'A20_resync_after_message_same_tick_dropped':[('node/carrier.rs','        if matches!(ty, FrameType::Chunk | FrameType::Ack) {','        if ty == FrameType::Resync && self.last_msg_ms == Some(self.now_ms) { return outputs; }\n        if matches!(ty, FrameType::Data | FrameType::DataRk) { self.last_msg_ms = Some(self.now_ms); }\n        if matches!(ty, FrameType::Chunk | FrameType::Ack) {'),('node.rs','    now_ms: u64,\n    audit','    now_ms: u64,\n    last_msg_ms: Option<u64>,\n    audit'),('node.rs','            now_ms: 0,','            now_ms: 0,\n            last_msg_ms: None,')],
'A21_floor_jumps_2_on_message':[('session/receive.rs','            hot.recv_resync = resync::on_message_frame(&hot.recv_resync, block);','            hot.recv_resync = resync::on_message_frame(&hot.recv_resync, block);\n            hot.recv_resync.opened = hot.recv_resync.opened.max(block + 1);')],
'A22_floor_jumps_on_message_index_gt0':[('session/receive.rs','            hot.recv_resync = resync::on_message_frame(&hot.recv_resync, block);','            hot.recv_resync = resync::on_message_frame(&hot.recv_resync, block);\n            if counter % 32 > 0 { hot.recv_resync.opened = hot.recv_resync.opened.max(block + 1); }')],
'A23_rule_g_answer_lost_if_behind_frame_late':[('session/window.rs','        let mut owed = 0u8;\n        if fields.capped','        let mut owed = 0u8;\n        let late = fields.block <= hot.recv.current_block();\n        if fields.capped'),('session/window.rs','if reported.saturating_add(behind) <= block','if !late && reported.saturating_add(behind) <= block')],
'A24_ack_epoch_bug_in_report':[('session/window.rs','        let reported = if fields.ack_epoch == sending_epoch {\n            Some(u64::from(fields.ack_block))','        let reported = if fields.ack_epoch == sending_epoch {\n            Some(u64::from(fields.ack_block) + 2)')],
'A25_resync_jump_exact_b1_lost':[('resync/receiver.rs','let jump_to = (at > wide(b, 1)).then_some(j);','let jump_to = (at > wide(b, 2)).then_some(j);')],
'A26_drop_proposal_once':[('ratchet/machine.rs','let due = ctx.limit || ctx.frames_in_epoch >= CADENCE_FRAMES','let due = ctx.limit || ctx.frames_in_epoch >= CADENCE_FRAMES * 2')],
'A27_retained_chain_dropped':[('session/epochs.rs','        if old.epoch() == kept {','        if false && old.epoch() == kept {')],
'A28_look_ahead_frame_not_advancing_when_late_frame_pending':[('session/receive.rs','        let (epoch, counter) = self.position_of(held);\n        let row','        let (epoch, counter) = self.position_of(held);\n        if let Held::Skipped { .. } = held { self.state.hot.recv.test_drop_ram(); }\n        let row'),('chain/recv.rs','    pub fn current_block(&self) -> u32 {','    pub(crate) fn test_drop_ram(&mut self) { self.ram.clear(); self.ram_index.clear(); }\n    pub fn current_block(&self) -> u32 {')],
}
del M['A19_boot_resync_never']
M['A19_boot_resync_never']=[('session/compose.rs','        if self.sync.boot_due {\n            owed |= bit(ResyncRule::Boot);\n        }\n        if self.rule_c_due() {\n            owed |= bit(ResyncRule::ReportStale);\n        }\n        let owed = self.with_capped_bit(owed);\n        if owed == 0 {\n            return Ok(Vec::new());','        if self.rule_c_due() {\n            owed |= bit(ResyncRule::ReportStale);\n        }\n        let owed = self.with_capped_bit(owed);\n        if owed == 0 {\n            return Ok(Vec::new());')]
def apply(name, dry=False):
    saved={}
    for f,a,b in M[name]:
        p=C+f; s=open(p).read(); saved.setdefault(p,s)
        if s.count(a)!=1:
            for q,t in saved.items(): open(q,'w').write(t)
            return None,(f,a,s.count(a))
        open(p,'w').write(s.replace(a,b))
    return saved,None
if __name__=='__main__':
    if sys.argv[1]=='check':
        for n in M:
            sv,e=apply(n)
            if e: print(n,e)
            else:
                for q,t in sv.items(): open(q,'w').write(t)
        sys.exit()
    only=sys.argv[2:] 
    if sys.argv[1]=='build':
        env=dict(os.environ,CARGO_TARGET_DIR='T/mutacc')
        for n in (only or sorted(M)):
            if os.path.exists(f'{S}/bins/{n}'): continue
            sv,e=apply(n)
            if e: print(n,e); continue
            r=subprocess.run(['cargo','build','--release','-p','cairn-accept','--bin','accept','--locked'],cwd=S+'/mutacc',env=env,capture_output=True,text=True)
            for q,t in sv.items(): open(q,'w').write(t)
            if r.returncode: print(n,'BUILD',r.stderr[-1500:]); continue
            shutil.copy(env['CARGO_TARGET_DIR']+'/release/accept',f'{S}/bins/{n}'); print(n,'built',flush=True)
    if sys.argv[1]=='run':
        cells=[(1000,20,'independent','none'),(2000,20,'bursty','none'),(3000,40,'independent','none'),(4000,40,'bursty','4008')]
        for n in (only or sorted(M)):
            if not os.path.exists(f'{S}/bins/{n}'): continue
            ps=[]
            for b,l,m,x in cells:
                o=f'{S}/acclogs/{n}_{b}.txt'
                if os.path.exists(o) and 'EXIT' in open(o).read(): continue
                fh=open(o,'w'); ps.append((subprocess.Popen([f'{S}/bins/{n}','--conversations','200','--base-seed',str(b),'--loss',str(l),'--model',m,'--expect-overtaken',x],stdout=fh,stderr=fh),fh))
            for p,fh in ps:
                c=p.wait(); fh.write(f'EXIT {c}\n'); fh.close()
            print(n,'ran',flush=True)
```

### muts_heap.py

```
import sys,subprocess,os,re
S='S'
C=S+'/mutheap/crates/cairn-core/src/'
P='session/place.rs'; CR='session/create.rs'
M={
'H00_none':[],
'H01_scrub_noop':[(P,'    let mut frame = Zeroizing::new([0u8; SCRUB_LEN]);\n    core::hint::black_box(&mut *frame);','    let _ = Zeroizing::new([0u8; 1]);')],
'H02_no_scrub_in_fresh':[(P,'    scrub_stack();\n    blank()','    blank()')],
'H03_no_scrub_in_install':[('node/rows.rs','        scrub_stack();\n        self.install_scrubbed','        self.install_scrubbed')],
'H04_put_plain':[(P,'    *place = None;\n    if let Some(value) = value {\n        *place = Some(value);\n    }','    *place = value;')],
'H05_put_hot_plain':[(P,'    put_hot(&mut place.hot, hot);','    place.hot = hot;')],
'H06_put_cold_plain':[(P,'    put_cold(&mut place.cold, cold);','    place.cold = cold;')],
'H07_boxed_by_value':[(P,'    let mut place = fresh();\n    let SessionState { hot, cold } = state;\n    put_hot(&mut place.hot, hot);\n    put_cold(&mut place.cold, cold);\n    place','    scrub_stack();\n    Box::new(state)')],
'H08_boxed_by_value_no_scrub':[(P,'    let mut place = fresh();\n    let SessionState { hot, cold } = state;\n    put_hot(&mut place.hot, hot);\n    put_cold(&mut place.cold, cold);\n    place','    Box::new(state)')],
'H09_s0_copied_before_use':[(CR,'    let hot = &mut state.hot;\n    hot.send = SendChain','    let s0 = &SecretBytes::new(*s0.expose());\n    let hot = &mut state.hot;\n    hot.send = SendChain')],
'H10_x0_copied_not_swapped':[(CR,'                mem::swap(&mut own.x, x);','                own.x = SecretBytes::new(*x.expose());')],
'H11_into_box_by_value':[(CR,'    pub(crate) fn into_box(mut self) -> Box<Self> {','    pub(crate) fn into_box(self) -> Box<Self> { Box::new(self) }\n    #[allow(dead_code)]\n    pub(crate) fn into_box_(mut self) -> Box<Self> {')],
'H12_blank_absent_x0':[(CR,'            x0_secret: Some(place::zero()),\n            b_init','            x0_secret: None,\n            b_init')],
'H13_swap_s0_copy':[(CR,'        mem::swap(&mut self.s0, s0);','        self.s0 = SecretBytes::new(*s0.expose());')],
'H14_swap_binit_copy':[(CR,'        mem::swap(&mut self.b_init, b_init);','        self.b_init = SecretBytes::new(*b_init.expose());')],
'H15_swap_x0_copy':[(CR,'(Some(place), Some(x0)) => mem::swap(place, x0),','(Some(place), Some(x0)) => *place = SecretBytes::new(*x0.expose()),')],
'H16_seed_leaked':[(CR,'        drop(seed);\n','        core::mem::forget(seed);\n')],
'H17_restore_hot_plain':[('session.rs','Ok(hot) => place::put_hot(&mut self.state.hot, hot),','Ok(hot) => self.state.hot = hot,')],
'H18_restore_cold_plain':[('session/commit.rs','Ok(cold) => place::put_cold(&mut self.state.cold, cold),','Ok(cold) => self.state.cold = cold,')],
'H19_apply_own_plain':[('session/ratchet.rs','place::put(&mut ratchet.own, own);','ratchet.own = own;')],
'H20_switch_resync_plain':[('session/epochs.rs','place::put_send_resync(&mut hot.send_resync, resync::chain_replaced());','hot.send_resync = resync::chain_replaced();')],
'H21_note_sealed_plain':[('session/send.rs','place::put_send_resync(&mut hot.send_resync, sealed);','hot.send_resync = sealed;')],
'H22_sealed_plain':[('session/sync.rs','place::put_send_resync(&mut self.state.hot.send_resync, sealed);','self.state.hot.send_resync = sealed;')],
'H23_ack_plain':[('session/window.rs','place::put_send_resync(&mut hot.send_resync, acked);','hot.send_resync = acked;')],
'H24_put_ratchet_plain':[(P,'    put_ratchet(&mut place.ratchet, ratchet);','    place.ratchet = ratchet;')],
'H25_put_braid_plain':[(P,'    put_braid(&mut place.braid, braid);','    place.braid = braid;')],
'H26_fresh_inline_state':[(P,'    scrub_stack();\n    blank()','    let b = blank();\n    scrub_stack();\n    b')],
'H27_scrub_no_volatile':[(P,'    let mut frame = Zeroizing::new([0u8; SCRUB_LEN]);\n    core::hint::black_box(&mut *frame);','    let frame = [0u8; SCRUB_LEN];\n    let _ = &frame;')],
'H28_both_boxes_by_value':[(P,'    scrub_stack();\n    blank()','    blank()'),('node/rows.rs','        scrub_stack();\n        self.install_scrubbed','        self.install_scrubbed')],
'H29_all_plain':[(P,'    *place = None;\n    if let Some(value) = value {\n        *place = Some(value);\n    }','    *place = value;'),(P,'    put_hot(&mut place.hot, hot);','    place.hot = hot;'),(P,'    put_cold(&mut place.cold, cold);','    place.cold = cold;'),('session.rs','Ok(hot) => place::put_hot(&mut self.state.hot, hot),','Ok(hot) => self.state.hot = hot,'),('session/commit.rs','Ok(cold) => place::put_cold(&mut self.state.cold, cold),','Ok(cold) => self.state.cold = cold,'),('session/ratchet.rs','place::put(&mut ratchet.own, own);','ratchet.own = own;')],
}
sys.argv[1:]==['check']
def apply(n):
    saved={}
    for f,a,b in M[n]:
        p=C+f; s=open(p).read(); saved.setdefault(p,s)
        if s.count(a)!=1:
            for q,t in saved.items(): open(q,'w').write(t)
            return None,(f,a,s.count(a))
        open(p,'w').write(s.replace(a,b))
    return saved,None
def restore(sv):
    for q,t in sv.items(): open(q,'w').write(t)
if sys.argv[1]=='check':
    for n in M:
        sv,e=apply(n)
        if e: print(n,e)
        else: restore(sv)
else:
    env=dict(os.environ,CARGO_TARGET_DIR='T/mutheap',RUSTFLAGS='-Awarnings')
    for n in sorted(M):
        sv,e=apply(n)
        res=[]
        for prof in ([],['--release']):
            r=subprocess.run(['cargo','test',*prof,'--manifest-path','conformance/Cargo.toml','--locked','--test','m2_heap_scan','--no-fail-fast'],cwd=S+'/mutheap',env=env,capture_output=True,text=True)
            failed=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',r.stdout,re.M)))
            if r.returncode and not failed: res.append('BUILD? '+r.stderr[-400:])
            else: res.append(failed or 'SURVIVES')
        restore(sv)
        open(S+'/heaplogs/results.txt','a').write(f'{n}\n   test: {res[0]}\n   release: {res[1]}\n')
```

### mk_field.py

```
import re,json
S='S'
C=S+'/mutfield/crates/cairn-core/src/'
desc={}
n=[0]
def new(d):
    n[0]+=1; desc[n[0]]=d; return n[0]
p=C+'session/place.rs'; s=open(p).read(); head,body=s[:s.index('pub(super) fn boxed')],s[s.index('pub(super) fn boxed'):]
fn=None; out=[]
for line in body.split('\n'):
    m=re.match(r'\s*(?:pub\(super\) )?fn (\w+)',line)
    if m: fn=m.group(1)
    st=line.strip()
    if fn and fn!='put' and re.match(r'^(place\.\w+(\.\w+)? = \w+;|put\(&mut place\.[\w.]+, \w+\);|put\(place, slot\);|put_\w+\(&mut place\.\w+, \w+\);)$',st):
        k=new(f'place.rs {fn}: omit `{st}`'); line=line.replace(st,f'if !crate::mu({k}) {{ {st} }}')
    out.append(line)
open(p,'w').write(head+'\n'.join(out))
def sub(f,a,b,d=None,cnt=1):
    q=C+f; s=open(q).read(); assert s.count(a)==cnt,(f,a,s.count(a)); 
    k=new(f'{f}: {d or a}'); open(q,'w').write(s.replace(a,b.replace('@',str(k))))
cr='session/create.rs'
for a in ['hot.send_rsk = expand_label(s0, send_rsk)?;','hot.recv_rsk = expand_label(s0, recv_rsk)?;','hot.send = SendChain::new(0, expand_label(s0, send)?);','hot.recv = RecvChain::new(0, expand_label(s0, recv)?)?;','cold.role = role;','cold.th = origin.th;','cold.fp_i = origin.fp_i;','cold.fp_r = origin.fp_r;','ratchet.rk = expand_label(s0, LABEL_RATCHET_ROOT)?;','braid.state = BraidCold::first_state(role);','braid.auth = Authenticator::init(BraidCold::FIRST_EPOCH, b_init)?;','ratchet.state = RatchetState::Turn;','ratchet.peer_x = Some(first.public);','ratchet.state = RatchetState::Wait;','mem::swap(&mut own.x, x);','out.x0_public = self.x0_public;','mem::swap(&mut self.s0, s0);','mem::swap(&mut self.b_init, b_init);']:
    sub(cr,a,'if !crate::mu(@) { '+a+' }','omit '+a)
sub(cr,'_ => cold.ratchet = None,','_ => if !crate::mu(@) { cold.ratchet = None },','legacy keeps ratchet')
sub(cr,'_ => cold.braid = None,','_ => if !crate::mu(@) { cold.braid = None },','legacy keeps braid')
sub(cr,'_ => self.x0_secret = None,','_ => if !crate::mu(@) { self.x0_secret = None },','x0 placeholder kept when absent')
sub(cr,'absorb: false,','absorb: crate::mu(@),')
sub('pairing/mod.rs','seed.x0_public = self.rk0_r;','if !crate::mu(@) { seed.x0_public = self.rk0_r; }')
sub('braid/sender.rs','epoch: Self::FIRST_EPOCH,','epoch: if crate::mu(@) {0} else {Self::FIRST_EPOCH},')
c='node/carrier.rs'
sub(c,'            row.promotion_owed = true;','            if !crate::mu(@) { row.promotion_owed = true; }')
sub(c,'if !core::mem::take(&mut row.promotion_owed) {','if !(if crate::mu(@) { row.promotion_owed } else { core::mem::take(&mut row.promotion_owed) }) {','promotion shown again')
sub(c,'        if let Some((peer, _)) = self.entry(index) {\n            self.show_promotion(index, peer, outputs);\n        }\n        // A boot','        if let Some((peer, _)) = self.entry(index) {\n            if !crate::mu(@) { self.show_promotion(index, peer, outputs); }\n        }\n        // A boot','poll_row: first show_promotion omitted')
sub(c,'            return;\n        }\n        self.show_promotion(index, peer, outputs);\n        let Some(session)','            return;\n        }\n        if !crate::mu(@) { self.show_promotion(index, peer, outputs); }\n        let Some(session)','poll_row: second show_promotion omitted')
sub(c,'            self.show_promotion(index, peer, outputs);\n        }\n        if may_send','            if !crate::mu(@) { self.show_promotion(index, peer, outputs); }\n        }\n        if may_send','accepted: show_promotion omitted')
sub(c,'        self.show_promotion(index, peer, outputs);\n        outputs.push(shown(peer, Status::RePairInPerson));','        if !crate::mu(@) { self.show_promotion(index, peer, outputs); }\n        outputs.push(shown(peer, Status::RePairInPerson));','report_halt: show_promotion omitted')
sub(c,'        self.show_promotion(index, *peer, &mut outputs);','        if !crate::mu(@) { self.show_promotion(index, *peer, &mut outputs); }','send: show_promotion omitted')
sub(c,'        self.promote(index)?;\n        if let','        if crate::mu(@) { if let Some(row) = self.rows.get_mut(index) { row.promotion_owed = true; } }\n        self.promote(index)?;\n        if let','owed before commit')
sub(c,'if self.session(held.index).is_none_or(Session::halted) {','if !crate::mu(@) && self.session(held.index).is_none_or(Session::halted) {','held of halted released')
sub(c,'                continue;\n            }\n            self.note_frame(held.index);','                if crate::mu(@) { return; }\n                continue;\n            }\n            self.note_frame(held.index);','release_next_held: stop at a dropped one')
sub(c,'                    row.refusal_shown = false;','                    if !crate::mu(@) { row.refusal_shown = false; }','refusal_shown never reset')
sub(c,'if !core::mem::replace(&mut row.refusal_shown, true) {','if crate::mu(@) || !core::mem::replace(&mut row.refusal_shown, true) {','refusal shown each time')
sub(c,'Err(CoreError::Store(_)) if self.store.poisoned().is_none() => {','Err(CoreError::Store(_)) if crate::mu(@) || self.store.poisoned().is_none() => {','stopped store shown')
sub('node/rows.rs','            *row = Row {\n                session: Some(session),\n                last_frame_ms,\n                ..Row::default()\n            };','            let owed = row.promotion_owed || crate::mu(@);\n            *row = Row {\n                session: Some(session),\n                last_frame_ms,\n                promotion_owed: owed && crate::mu(@),\n                ..Row::default()\n            };','install leaves promotion owed')
sub('node/rows.rs','            *row = Row::default();\n        }\n        self.held','            let k = row.promotion_owed;\n            *row = Row::default();\n            if crate::mu(@) { row.promotion_owed = k; }\n        }\n        self.held','clear_row keeps promotion_owed')
sub('node/rows.rs','self.held.retain(|held| held.index != index);','if !crate::mu(@) { self.held.retain(|held| held.index != index); }','held of a cleared row kept')
l=C+'lib.rs'; s=open(l).read(); s+='\nextern crate std;\n#[doc(hidden)]\npub fn mu(n: usize) -> bool { static M: std::sync::OnceLock<usize> = std::sync::OnceLock::new(); *M.get_or_init(|| std::env::var("MUT").ok().and_then(|v| v.parse().ok()).unwrap_or(0)) == n }\n'
open(l,'w').write(s)
json.dump(desc,open(S+'/field_desc.json','w'),indent=0)
print(n[0])
```

### field_desc.json

```
{
"1": "place.rs boxed: omit `put_hot(&mut place.hot, hot);`",
"2": "place.rs boxed: omit `put_cold(&mut place.cold, cold);`",
"3": "place.rs put_send_resync: omit `place.announced = announced;`",
"4": "place.rs put_send_resync: omit `put(&mut place.last, last);`",
"5": "place.rs put_send_resync: omit `place.sealed_since = sealed_since;`",
"6": "place.rs put_send_resync: omit `place.acked = acked;`",
"7": "place.rs put_hot: omit `place.send = send;`",
"8": "place.rs put_hot: omit `put_send_resync(&mut place.send_resync, send_resync);`",
"9": "place.rs put_hot: omit `place.send_rsk = send_rsk;`",
"10": "place.rs put_hot: omit `put(&mut place.proposed, proposed);`",
"11": "place.rs put_hot: omit `place.recv = recv;`",
"12": "place.rs put_hot: omit `place.recv_resync = recv_resync;`",
"13": "place.rs put_hot: omit `place.recv_rsk = recv_rsk;`",
"14": "place.rs put_hot: omit `place.others = others;`",
"15": "place.rs put_hot: omit `place.counters = counters;`",
"16": "place.rs put_hot: omit `place.skipped = skipped;`",
"17": "place.rs put_cold: omit `place.role = role;`",
"18": "place.rs put_cold: omit `place.th = th;`",
"19": "place.rs put_cold: omit `place.fp_i = fp_i;`",
"20": "place.rs put_cold: omit `place.fp_r = fp_r;`",
"21": "place.rs put_cold: omit `put_ratchet(&mut place.ratchet, ratchet);`",
"22": "place.rs put_cold: omit `put(place, slot);`",
"23": "place.rs put_cold: omit `put_braid(&mut place.braid, braid);`",
"24": "place.rs put_ratchet: omit `place.state = state;`",
"25": "place.rs put_ratchet: omit `place.cs = cs;`",
"26": "place.rs put_ratchet: omit `place.rk = rk;`",
"27": "place.rs put_ratchet: omit `put(&mut place.peer_x, peer_x);`",
"28": "place.rs put_ratchet: omit `place.peer_absorb = peer_absorb;`",
"29": "place.rs put_ratchet: omit `put(&mut place.own, own);`",
"30": "place.rs put_braid: omit `place.state = state;`",
"31": "place.rs put_braid: omit `place.epoch = epoch;`",
"32": "place.rs put_braid: omit `place.auth = auth;`",
"33": "place.rs put_braid: omit `put(&mut place.slots.dk, dk);`",
"34": "place.rs put_braid: omit `put(&mut place.slots.hdr, hdr);`",
"35": "place.rs put_braid: omit `put(&mut place.slots.ek, ek);`",
"36": "place.rs put_braid: omit `put(&mut place.slots.ct1, ct1);`",
"37": "place.rs put_braid: omit `put(&mut place.slots.ct2, ct2);`",
"38": "place.rs put_braid: omit `put(&mut place.slots.encaps, encaps);`",
"39": "session/create.rs: omit hot.send_rsk = expand_label(s0, send_rsk)?;",
"40": "session/create.rs: omit hot.recv_rsk = expand_label(s0, recv_rsk)?;",
"41": "session/create.rs: omit hot.send = SendChain::new(0, expand_label(s0, send)?);",
"42": "session/create.rs: omit hot.recv = RecvChain::new(0, expand_label(s0, recv)?)?;",
"43": "session/create.rs: omit cold.role = role;",
"44": "session/create.rs: omit cold.th = origin.th;",
"45": "session/create.rs: omit cold.fp_i = origin.fp_i;",
"46": "session/create.rs: omit cold.fp_r = origin.fp_r;",
"47": "session/create.rs: omit ratchet.rk = expand_label(s0, LABEL_RATCHET_ROOT)?;",
"48": "session/create.rs: omit braid.state = BraidCold::first_state(role);",
"49": "session/create.rs: omit braid.auth = Authenticator::init(BraidCold::FIRST_EPOCH, b_init)?;",
"50": "session/create.rs: omit ratchet.state = RatchetState::Turn;",
"51": "session/create.rs: omit ratchet.peer_x = Some(first.public);",
"52": "session/create.rs: omit ratchet.state = RatchetState::Wait;",
"53": "session/create.rs: omit mem::swap(&mut own.x, x);",
"54": "session/create.rs: omit out.x0_public = self.x0_public;",
"55": "session/create.rs: omit mem::swap(&mut self.s0, s0);",
"56": "session/create.rs: omit mem::swap(&mut self.b_init, b_init);",
"57": "session/create.rs: legacy keeps ratchet",
"58": "session/create.rs: legacy keeps braid",
"59": "session/create.rs: x0 placeholder kept when absent",
"60": "session/create.rs: absorb: false,",
"61": "pairing/mod.rs: seed.x0_public = self.rk0_r;",
"62": "braid/sender.rs: epoch: Self::FIRST_EPOCH,",
"63": "node/carrier.rs:             row.promotion_owed = true;",
"64": "node/carrier.rs: promotion shown again",
"65": "node/carrier.rs: poll_row: first show_promotion omitted",
"66": "node/carrier.rs: poll_row: second show_promotion omitted",
"67": "node/carrier.rs: accepted: show_promotion omitted",
"68": "node/carrier.rs: report_halt: show_promotion omitted",
"69": "node/carrier.rs: send: show_promotion omitted",
"70": "node/carrier.rs: owed before commit",
"71": "node/carrier.rs: held of halted released",
"72": "node/carrier.rs: release_next_held: stop at a dropped one",
"73": "node/carrier.rs: refusal_shown never reset",
"74": "node/carrier.rs: refusal shown each time",
"75": "node/carrier.rs: stopped store shown",
"76": "node/rows.rs: install leaves promotion owed",
"77": "node/rows.rs: clear_row keeps promotion_owed",
"78": "node/rows.rs: held of a cleared row kept"
}
```

### run_field.py

```
import subprocess,json,os,re,concurrent.futures as cf
S='S'
env=dict(os.environ,CARGO_TARGET_DIR='T/mutfield',RUSTFLAGS='-Awarnings')
bins=[]
def build(args,cwd):
    r=subprocess.run(['cargo','test','--no-run','--message-format=json',*args,'--locked'],cwd=cwd,env=env,capture_output=True,text=True)
    if r.returncode: print(r.stderr[-4000:]); raise SystemExit(1)
    for line in r.stdout.splitlines():
        try: d=json.loads(line)
        except: continue
        if d.get('executable') and d.get('profile',{}).get('test'): bins.append((d['target']['name'],d['executable'],os.path.dirname(d['manifest_path'])))
build(['-p','cairn-core','--features','pairing,test-hooks'],S+'/mutfield')
for t in ['f0','m4a','m4b','m2']: build(['--manifest-path','conformance/Cargo.toml','--test',t],S+'/mutfield')
desc=json.load(open(S+'/field_desc.json'))
slow={'decode_fuzz','node_fuzz','wiring_fuzz','boot_lease_power'}
bins.sort(key=lambda b:(b[0] in slow, b[0] in('m4b',),b[0]))
def run(k):
    for name,exe,cwd in bins:
        try: r=subprocess.run([exe,'--test-threads','2'],cwd=cwd,env=dict(os.environ,MUT=str(k)),capture_output=True,text=True,timeout=3000)
        except subprocess.TimeoutExpired: return k,(name,'TIMEOUT')
        if r.returncode: return k,(name,sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',r.stdout,re.M)))[:4])
    return k,None
ks=[0]+sorted(map(int,desc))
out=open(S+'/field_results.txt','w')
with cf.ThreadPoolExecutor(3) as ex:
    for k,res in ex.map(run,ks):
        out.write(f'{k} {desc.get(str(k),"none")}\n    -> {res or "SURVIVES"}\n'); out.flush()
```

### sumacc.py

```
import os,re,collections
d='acclogs'; r=collections.defaultdict(dict)
for f in sorted(os.listdir(d)):
    m=re.match(r'(A\d\d_.*)_(\d000)\.txt',f); t=open(d+'/'+f).read()
    v=re.search(r'(\d+) conversations with violations, (\d+) overtaken',t); e=re.search(r'EXIT (-?\d+)',t)
    ov=re.findall(r'^OVERTAKEN seed (\d+)',t,re.M)
    r[m[1]][m[2]]=(f'{v[1]}v/{v[2]}o' if v else '?')+(' e'+e[1] if e else ' STOPPED')+(' '+','.join(ov) if ov else '')
for k in sorted(r): print(k,'|',' | '.join(r[k].get(c,'-') for c in('1000','2000','3000','4000')))
```

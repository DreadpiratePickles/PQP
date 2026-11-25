//! Milestone M2, finding M2-F5: no message key lies in a heap block at the
//! moment the block is given back (specification §7.2 "Each entry is erased
//! when used", §7.7 "M1 erasures": full state includes RAM).
//!
//! The allocator below looks into every block it is asked to free, and into
//! the old block of every reallocation, for the first 16 bytes of a chosen
//! key. It looks before it hands the block back to the system, records what
//! it found, and frees only then; the test asserts from that record.
//!
//! `unsafe` (controller's ruling on M2R-6). This file holds the only `unsafe`
//! in the repository's own code, because a `GlobalAlloc` cannot be written
//! without it. It is a host test in the conformance package, which is not a
//! member of the `forbid(unsafe_code)` workspace, and nothing here is built
//! for the node. The allocator never reads a block after freeing it. It also
//! never reads memory nobody wrote: every block is handed out zero-filled, and
//! a reallocation zero-fills the new block before copying the old bytes in, so
//! each byte the scan reads was written by this allocator or by the program.
//! (One caveat for a checker of the abstract machine: where the program
//! stores a value that has padding, the language calls the padding bytes
//! undefined again although the memory still holds the zeros or older bytes.)
//!
//! One test function only: the allocator's needle is process-wide state.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};

use cairn_conformance::spec;
use cairn_core::{NoAudit, Role, Session, SessionSeed, MESHTASTIC};
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

const NEEDLE_LEN: usize = 16;
const SIZES: usize = 8;

static NEEDLE: [AtomicU8; NEEDLE_LEN] = [const { AtomicU8::new(0) }; NEEDLE_LEN];
static ARMED: AtomicBool = AtomicBool::new(false);
static HITS: AtomicUsize = AtomicUsize::new(0);
static HIT_SIZES: [AtomicUsize; SIZES] = [const { AtomicUsize::new(0) }; SIZES];

struct Scan;

fn holds_needle(block: &[u8]) -> bool {
    block.windows(NEEDLE_LEN).any(|window| {
        window
            .iter()
            .zip(NEEDLE.iter())
            .all(|(byte, want)| *byte == want.load(Ordering::Relaxed))
    })
}

/// Record a block that is about to be given back, if it holds the needle.
/// Allocates nothing, so it cannot re-enter the allocator.
fn inspect(block: &[u8]) {
    if ARMED.load(Ordering::Relaxed) && block.len() >= NEEDLE_LEN && holds_needle(block) {
        let n = HITS.fetch_add(1, Ordering::Relaxed);
        if n < SIZES {
            HIT_SIZES[n].store(block.len(), Ordering::Relaxed);
        }
    }
}

// SAFETY: every request is served by the system allocator with the caller's
// own layout, so the `GlobalAlloc` contract holds because `System` upholds it.
// The only additions are that blocks are zero-filled when handed out and read
// (never written) just before they are handed back.
unsafe impl GlobalAlloc for Scan {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller guarantees `layout` has a non-zero size, which is
        // all `alloc_zeroed` requires. Zero-filling makes every byte of the
        // block initialised from the start.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as for `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller guarantees `ptr` is a live block of this
        // allocator with this `layout`, so it is valid for reads of
        // `layout.size()` bytes until it is freed below, and nothing else can
        // write to it meanwhile because the caller is giving it up. Every byte
        // was written by `alloc` (zeros) or later by the program.
        inspect(unsafe { core::slice::from_raw_parts(ptr, layout.size()) });
        // SAFETY: same guarantee; the block is not touched after this call.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller guarantees `new_size` is non-zero and does not
        // overflow when rounded up to `layout.align()`, so this is a valid layout.
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        // SAFETY: `new_layout` has a non-zero size.
        let new = unsafe { System.alloc_zeroed(new_layout) };
        if new.is_null() {
            // The contract: on failure the old block is left as it was.
            return new;
        }
        let kept = layout.size().min(new_size);
        // SAFETY: `ptr` is a live block of `layout.size()` bytes and `new` a
        // fresh one of `new_size` bytes, so both are valid for `kept` bytes,
        // and two live blocks do not overlap.
        unsafe { core::ptr::copy_nonoverlapping(ptr, new, kept) };
        // SAFETY: as in `dealloc`: the old block is still live and is read
        // before it is freed.
        inspect(unsafe { core::slice::from_raw_parts(ptr, layout.size()) });
        // SAFETY: `ptr` came from this allocator with `layout`; it is not
        // touched after this call.
        unsafe { System.dealloc(ptr, layout) };
        new
    }
}

#[global_allocator]
static GLOBAL: Scan = Scan;

/// Run `work` while every block given back is searched for `needle`. Returns
/// the sizes of the blocks that held it (at most eight are remembered).
fn freed_blocks_holding<T>(needle: &[u8; NEEDLE_LEN], work: impl FnOnce() -> T) -> (T, Vec<usize>) {
    for (slot, byte) in NEEDLE.iter().zip(needle.iter()) {
        slot.store(*byte, Ordering::Relaxed);
    }
    HITS.store(0, Ordering::Relaxed);
    ARMED.store(true, Ordering::Relaxed);
    let out = work();
    ARMED.store(false, Ordering::Relaxed);
    let hits = HITS.load(Ordering::Relaxed);
    let sizes = HIT_SIZES
        .iter()
        .take(hits.min(SIZES))
        .map(|size| size.load(Ordering::Relaxed))
        .collect();
    for slot in &NEEDLE {
        slot.store(0, Ordering::Relaxed);
    }
    (out, sizes)
}

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

const SECRET: [u8; 32] = [0x5a; 32];

fn label(suffix: &str) -> String {
    spec::labels()
        .into_iter()
        .find(|label| label.ends_with(suffix))
        .unwrap_or_else(|| panic!("no label ending in {suffix}"))
}

/// The first 16 key bytes of `entry(j, i)` of the i2r chain of epoch 0, from
/// the specification's labels (§7.2, §9.1). Everything stays on the stack.
fn key_prefix(chain_label: &str, next_label: &str, msg_label: &str, j: u32, i: u8) -> [u8; 16] {
    let mut bk = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(SECRET), chain_label.as_bytes(), &mut bk).unwrap();
    for _ in 0..j {
        let mut next = [0u8; 32];
        hkdf_expand_sha256(&SecretBytes::new(bk), next_label.as_bytes(), &mut next).unwrap();
        bk = next;
    }
    let mut info = msg_label.as_bytes().to_vec();
    info.push(i);
    let mut entry = [0u8; 48];
    hkdf_expand_sha256(&SecretBytes::new(bk), &info, &mut entry).unwrap();
    let mut prefix = [0u8; 16];
    prefix.copy_from_slice(&entry[..16]);
    prefix
}

fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(SECRET),
        th: [0x11; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
    }
}

const NONE: Vec<usize> = Vec::new();

#[test]
fn m2_no_message_key_in_a_freed_heap_block() {
    let _serial = SCAN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(spec::frame_total("message entry"), 48);
    assert_eq!(
        spec::frame_fields("message entry")[0],
        ("key".to_string(), 32)
    );
    let chain = label("/chain/i2r");
    let next = label("/chain/next");
    let msg = label("/msg");
    assert_eq!(msg, "cairn/v1/msg", "the message label, not the resync one");
    let key = |j: u32, i: u8| key_prefix(&chain, &next, &msg, j, i);

    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();

    // Establishing: the receiver derives and stores block 0 of the i2r chain.
    let (r, sizes) = freed_blocks_holding(&key(0, 1), || {
        Session::establish(&mut sr, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng).unwrap()
    });
    assert_eq!(sizes, NONE, "receiver establish freed key (0,1)");
    let mut r = r;
    let mut i =
        Session::establish(&mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng).unwrap();

    // The reviewer's measurement: one send of frame 0, searching for the key
    // of entry (0,1), which the next send will use.
    let (frame0, sizes) = freed_blocks_holding(&key(0, 1), || {
        i.send::<_, SeqEntropy>(&mut si, b"zero", &mut NoAudit, None)
            .unwrap()
    });
    assert_eq!(sizes, NONE, "send 0 freed key (0,1)");

    // The key a send has just used.
    let (frame1, sizes) = freed_blocks_holding(&key(0, 1), || {
        i.send::<_, SeqEntropy>(&mut si, b"one", &mut NoAudit, None)
            .unwrap()
    });
    assert_eq!(sizes, NONE, "send 1 freed its own key (0,1)");

    // The last entry of a block, through the end of the block and the entry
    // into the next one (a vector that shifts its tail keeps a copy of it).
    let (later, sizes) = freed_blocks_holding(&key(0, 31), || {
        (2..34u8)
            .map(|n| {
                i.send::<_, SeqEntropy>(&mut si, &[n], &mut NoAudit, None)
                    .unwrap()
            })
            .collect::<Vec<Vec<u8>>>()
    });
    assert_eq!(sizes, NONE, "sends 2..34 freed key (0,31)");
    // `later[k]` is frame k + 2: entry (0, k + 2) up to k = 29, then (1,0), (1,1).

    // Receiving: the key that opens the frame, and a key still held.
    let (_, sizes) = freed_blocks_holding(&key(0, 1), || {
        r.recv::<_, SeqEntropy>(&mut sr, &frame1, &mut NoAudit, None)
            .unwrap()
            .expect("frame 1 is delivered")
    });
    assert_eq!(sizes, NONE, "receive of frame 1 freed key (0,1)");
    let (_, sizes) = freed_blocks_holding(&key(0, 5), || {
        r.recv::<_, SeqEntropy>(&mut sr, &frame0, &mut NoAudit, None)
            .unwrap()
            .expect("frame 0 is delivered")
    });
    assert_eq!(sizes, NONE, "receive of frame 0 freed key (0,5)");

    // M2R-4. A block advance: accepting entry (1,0) moves the 30 unused
    // entries of block 0 into the skipped window, which grows from nothing
    // through several sizes on the way. Entry (0,31) enters the window first
    // and stays held, so it is in every block the window gives up while it
    // grows, and none of those blocks may still hold its key.
    let (_, sizes) = freed_blocks_holding(&key(0, 31), || {
        r.recv::<_, SeqEntropy>(&mut sr, &later[30], &mut NoAudit, None)
            .unwrap()
            .expect("entry (1,0) is delivered")
    });
    assert_eq!(sizes, NONE, "the block advance freed skipped key (0,31)");
    // Using one skipped key and then another: the first is erased where it
    // lies, the second stays held while the window closes the gap.
    let (_, sizes) = freed_blocks_holding(&key(0, 9), || {
        r.recv::<_, SeqEntropy>(&mut sr, &later[7], &mut NoAudit, None)
            .unwrap()
            .expect("the late frame under skipped key (0,9) is delivered")
    });
    assert_eq!(sizes, NONE, "using skipped key (0,9) freed it");
    let (_, sizes) = freed_blocks_holding(&key(0, 5), || {
        r.recv::<_, SeqEntropy>(&mut sr, &later[8], &mut NoAudit, None)
            .unwrap()
            .expect("the late frame under skipped key (0,10) is delivered")
    });
    assert_eq!(sizes, NONE, "using skipped key (0,10) freed key (0,5)");

    // Reloading from the store rebuilds the skipped window entry by entry,
    // growing it again; then the session is dropped.
    drop(r);
    let (r, sizes) =
        freed_blocks_holding(&key(0, 31), || Session::reload(&sr, 0, MESHTASTIC).unwrap());
    assert_eq!(sizes, NONE, "reload freed skipped key (0,31)");
    let (_, sizes) = freed_blocks_holding(&key(0, 5), || drop(r));
    assert_eq!(sizes, NONE, "dropping the session freed key (0,5)");
}

// ---- Appended by F0 (plan 2026-11-21, 4.1, N5; Q-18, owner-approved 2026-11-22).

/// The needle, the armed flag and the hit count are process-wide, and the test
/// harness runs test functions on parallel threads, so every test of this file
/// holds this lock for its whole run.
static SCAN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// N5 (plan 2026-11-21, 4.1): no heap block freed during a successful commit,
/// a failed commit (`fail_at`) or a block advance on receive holds the first
/// 16 bytes of a chain key, block key, entry key or RSK of the session.
#[test]
fn f0_staged_path_leaves_no_secret() {
    let _serial = SCAN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let chain = label("/chain/i2r");
    let next = label("/chain/next");
    let msg = label("/msg");
    let resync = label("/resync/i2r");
    let expand32 = |key: &[u8; 32], info: &[u8]| {
        let mut out = [0u8; 32];
        hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
        out
    };
    let ck = expand32(&SECRET, chain.as_bytes());
    let rsk = expand32(&SECRET, resync.as_bytes());
    let bk1 = expand32(&ck, next.as_bytes());
    let prefix = |bytes: &[u8; 32]| -> [u8; 16] { bytes[..16].try_into().unwrap() };
    let mut needles = vec![
        ("CK_i2r", prefix(&ck)),
        ("RSK_i2r", prefix(&rsk)),
        ("BK_1", prefix(&bk1)),
    ];
    for (j, i) in [(0u32, 1u8), (0, 31), (1, 0), (1, 1)] {
        needles.push(("entry", key_prefix(&chain, &next, &msg, j, i)));
    }
    for (what, needle) in needles {
        let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
        let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
        let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
        let mut i =
            Session::establish(&mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng).unwrap();
        let mut r =
            Session::establish(&mut sr, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng).unwrap();
        // Successful commits: 34 sends (block 0 into block 1) and their receipts
        // (the receiver's block advance).
        let (frames, sizes) = freed_blocks_holding(&needle, || {
            (0..34u8)
                .map(|n| {
                    let released = i
                        .send_message::<_, SeqEntropy>(&mut si, &[n + 1], 0, &mut NoAudit, None)
                        .unwrap();
                    released.frames[0].clone()
                })
                .collect::<Vec<Vec<u8>>>()
        });
        assert_eq!(sizes, NONE, "{what}: successful send commits");
        let (_, sizes) = freed_blocks_holding(&needle, || {
            for f in &frames {
                r.on_frame::<_, SeqEntropy>(&mut sr, f, 0, &mut NoAudit, None)
                    .unwrap();
            }
        });
        assert_eq!(sizes, NONE, "{what}: receipts and the block advance");
        // A failed commit, at each mutation of one send.
        for k in 0..3u64 {
            let at = si.medium().mutations() + k;
            si.medium_mut().fail_at(at, false);
            let (_, sizes) = freed_blocks_holding(&needle, || {
                let _ = i.send_message::<_, SeqEntropy>(&mut si, b"x", 0, &mut NoAudit, None);
            });
            assert_eq!(sizes, NONE, "{what}: failed commit at mutation {k}");
            si = Store::boot(si.into_medium().reboot(), &mut rng).unwrap().0;
            i = Session::load::<_, SeqEntropy>(&mut si, 0, MESHTASTIC, false, &mut NoAudit, None)
                .unwrap()
                .0;
        }
    }
}

// ---- Appended by M3 (plan 2026-11-21, 4.2 `m3-core-holds-no-message-queue`;
// R7-37 as reviewed; Q-18, owner-approved 2026-11-22).

/// The frozen specification, read for the send cap (never typed from memory).
const SPEC: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

/// The number right after the one occurrence of `anchor` in the specification.
fn spec_number_after(anchor: &str) -> u32 {
    let hits: Vec<usize> = SPEC.match_indices(anchor).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1, "one \"{anchor}\" in the specification");
    let digits: String = SPEC[hits[0] + anchor.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap()
}

/// R7-37 (plan 4.2, hygiene clause of `m3-core-holds-no-message-queue`): the
/// core holds no message queue, so a body refused with `Err(Capped)` leaves no
/// copy behind. X (R, sending r2i) stands at block A + 240 with A = 0 (§7.6
/// "MUST NOT enter a block j >= A + 240"); five refused sends, three polls and
/// dropping the session free no heap block holding the body's 16-byte marker.
/// The body itself is on the stack, so only a copy the core made can be found.
#[test]
fn m3_refused_body_leaves_no_marker() {
    use cairn_core::codec::{decode_state, encode_state};
    use cairn_core::{CoreError, SendChain};

    let _serial = SCAN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    const MARKER: [u8; NEEDLE_LEN] = *b"m3-refused-body!";
    let cap = spec_number_after("MUST NOT enter a block j >= A + ");
    let chain = label("/chain/r2i");
    let next = label("/chain/next");
    // BK_cap of the r2i chain of epoch 0 (§7.2: BK_0 = CK, BK_(j+1) =
    // Expand(BK_j, chain/next, 32)).
    let mut bk = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(SECRET), chain.as_bytes(), &mut bk).unwrap();
    for _ in 0..cap {
        let mut out = [0u8; 32];
        hkdf_expand_sha256(&SecretBytes::new(bk), next.as_bytes(), &mut out).unwrap();
        bk = out;
    }
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut sx = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    drop(Session::establish(&mut sx, 0, [1; 32], seed(Role::R), MESHTASTIC, &mut rng).unwrap());
    // The stored sending chain at the start of block A + 240, lease A + 240,
    // A = 0, through the codec; then a power cycle and `load`.
    let (hot, cold) = sx.load_session(0).unwrap();
    let mut state = decode_state(&hot, &cold).unwrap();
    state.hot.send = SendChain::restored(0, cap, 0, vec![], SecretBytes::new(bk), false, cap);
    state.hot.send_resync.acked = 0;
    let (hot, cold) = encode_state(&state).unwrap();
    drop(state);
    sx.commit_session::<SeqEntropy>(0, &hot, Some(&cold), None)
        .unwrap();
    let mut sx = Store::boot(sx.into_medium().reboot(), &mut rng).unwrap().0;
    let mut x = Session::load::<_, SeqEntropy>(&mut sx, 0, MESHTASTIC, false, &mut NoAudit, None)
        .unwrap()
        .0;
    assert!(x.view().capped, "X is capped at block A + 240");
    let mut body = [0x2eu8; 48];
    body[16..32].copy_from_slice(&MARKER);
    let (results, sizes) = freed_blocks_holding(&MARKER, || {
        (0..5u64)
            .map(|n| {
                x.send_message::<_, SeqEntropy>(&mut sx, &body, n, &mut NoAudit, None)
                    .map(drop)
            })
            .collect::<Vec<Result<(), CoreError>>>()
    });
    assert_eq!(results, vec![Err(CoreError::Capped); 5], "five refusals");
    assert_eq!(sizes, NONE, "the refused sends freed the marker");
    let (_, sizes) = freed_blocks_holding(&MARKER, || {
        for n in 5..8u64 {
            let _ = x.poll::<_, SeqEntropy>(&mut sx, n, &mut NoAudit, None);
        }
    });
    assert_eq!(sizes, NONE, "the polls freed the marker");
    let (_, sizes) = freed_blocks_holding(&MARKER, || drop(x));
    assert_eq!(sizes, NONE, "dropping the session freed the marker");
}

// ---- Appended for M4b (finding M4bR-1 of `rebuild_m4b_review.md`, 2026-11-25;
// the tests are the Stage E reviewer's, written into this file by the controller).

type FullStore = Store<MemMedium>;

/// A session with the whole §9 ratchet, with no block of its own traffic yet.
fn ratchet_session(role: Role) -> (FullStore, Session, CheckedEntropy<SeqEntropy>) {
    use cairn_core::FullSeed;
    let mut x0_rng = CheckedEntropy::new(SeqEntropy { next: 50 });
    let (x0, x0_public) = cairn_primitives::x25519::keygen(&mut x0_rng).unwrap();
    let mut rng = CheckedEntropy::new(SeqEntropy {
        next: if role == Role::I { 1 << 20 } else { 1 << 24 },
    });
    let mut store = Store::format_keeping(MemMedium::new(8, 16), &mut rng).unwrap();
    let peer = if role == Role::I { [2; 32] } else { [1; 32] };
    let seed = FullSeed {
        role,
        s0: SecretBytes::new([0x31; 32]),
        th: [3; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
        x0_public,
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x32; 32]),
    };
    let session =
        Session::establish_full(&mut store, 0, peer, seed, MESHTASTIC, false, &mut rng).unwrap();
    (store, session, rng)
}

/// Put `keys`, all confirmed, into the stored absorb queue, then power cycle.
fn load_with_queued_keys(
    mut store: FullStore,
    keys: &[[u8; 32]],
    rng: &mut CheckedEntropy<SeqEntropy>,
) -> (FullStore, Box<Session>) {
    use cairn_core::codec::{decode_state, encode_state};
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state = decode_state(&hot, &cold).unwrap();
    for (epoch, key) in (1u64..).zip(keys) {
        state
            .cold
            .queue
            .push(epoch, SecretBytes::new(*key), true)
            .unwrap();
    }
    let (hot, cold) = encode_state(&state).unwrap();
    drop(state);
    store
        .commit_session::<SeqEntropy>(0, &hot, Some(&cold), None)
        .unwrap();
    let mut store = Store::boot(store.into_medium().reboot(), rng).unwrap().0;
    let session = Session::load(&mut store, 0, MESHTASTIC, false, &mut NoAudit, Some(rng))
        .unwrap()
        .0;
    (store, Box::new(session))
}

fn send_one(
    store: &mut FullStore,
    session: &mut Session,
    rng: &mut CheckedEntropy<SeqEntropy>,
) -> Vec<Vec<u8>> {
    session
        .send_message(store, b"m", 0, &mut NoAudit, Some(rng))
        .unwrap()
        .frames
}

/// The frame type of DATA_RK, a DATA frame that carries a proposal (§4.2).
fn is_proposal(frames: &[Vec<u8>]) -> bool {
    use cairn_core::frame::FrameType;
    frames
        .last()
        .is_some_and(|f| FrameType::from_code(f[0]) == Some(FrameType::DataRk))
}

/// Two 32-byte test keys with no repeated 16-byte half.
fn test_key(base: u8) -> [u8; 32] {
    core::array::from_fn(|n| base.wrapping_add((n as u8).wrapping_mul(7)))
}

/// Lines 723, 737, 742 (the popped key is erased), R10. Two keys are queued and
/// a proposal pops the first, so the second moves one slot down. No freed block
/// holds either key, during the proposal or when the session is dropped. (With
/// one key queued a slot that was never cleared is overwritten by `None`; the
/// second key's old slot is the one that can keep a copy.)
#[test]
fn m4b_popped_absorb_key_leaves_no_copy() {
    let _serial = SCAN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for needle_key in [test_key(0x11), test_key(0x83)] {
        let (store, session, mut rng) = ratchet_session(Role::I);
        drop(session);
        let keys = [test_key(0x11), test_key(0x83)];
        let (mut store, mut session) = load_with_queued_keys(store, &keys, &mut rng);
        let needle: [u8; NEEDLE_LEN] = needle_key[..NEEDLE_LEN].try_into().unwrap();
        let (frames, sizes) =
            freed_blocks_holding(&needle, || send_one(&mut store, &mut session, &mut rng));
        assert!(is_proposal(&frames), "a confirmed key makes I propose");
        assert_eq!(sizes, NONE, "the proposal freed a block holding the key");
        let (hot, cold) = store.load_session(0).unwrap();
        let state = cairn_core::codec::decode_state(&hot, &cold).unwrap();
        assert_eq!(state.cold.queue.len(), 1, "one key was popped");
        drop(state);
        let (_, sizes) = freed_blocks_holding(&needle, || drop(session));
        assert_eq!(
            sizes, NONE,
            "dropping the session freed a block holding the key"
        );
    }
}

/// R10, §7.5. R holds the chain of epoch 1 ahead; its own proposal for epoch 2
/// adds a second ahead chain, so the list of chains grows. The first chain's RSK
/// is in no freed block: the old list is wiped before it is given back.
#[test]
fn m4b_growing_the_chain_list_leaves_no_rsk() {
    use cairn_core::session::ChainRole;
    let _serial = SCAN_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut si, mut i, mut ri) = ratchet_session(Role::I);
    let (mut sr, mut r, mut rr) = ratchet_session(Role::R);
    let mut proposal = None;
    for _ in 0..60 {
        let frames = send_one(&mut si, &mut i, &mut ri);
        if is_proposal(&frames) {
            proposal = Some(frames);
            break;
        }
        for frame in &frames {
            let out = r
                .on_frame(&mut sr, frame, 0, &mut NoAudit, Some(&mut rr))
                .unwrap();
            for reply in &out.frames {
                i.on_frame(&mut si, reply, 0, &mut NoAudit, Some(&mut ri))
                    .unwrap();
            }
        }
    }
    for frame in &proposal.expect("I proposes by the cadence rule") {
        r.on_frame(&mut sr, frame, 0, &mut NoAudit, Some(&mut rr))
            .unwrap();
    }
    drop(r);
    let (mut sr, mut r) = load_with_queued_keys(sr, &[test_key(0x11)], &mut rr);
    let (hot, cold) = sr.load_session(0).unwrap();
    let state = cairn_core::codec::decode_state(&hot, &cold).unwrap();
    let ahead: Vec<_> = state
        .hot
        .others
        .iter()
        .filter(|o| o.role == ChainRole::Ahead)
        .collect();
    assert_eq!(ahead.len(), 1, "one ahead chain before the proposal");
    let rsk: [u8; NEEDLE_LEN] = ahead[0].resync.as_ref().unwrap().1.expose()[..NEEDLE_LEN]
        .try_into()
        .unwrap();
    drop(state);
    let (frames, sizes) = freed_blocks_holding(&rsk, || send_one(&mut sr, &mut r, &mut rr));
    assert!(is_proposal(&frames), "R proposes epoch 2");
    assert_eq!(
        sizes, NONE,
        "growing the list freed a block holding the RSK"
    );
    let (hot, cold) = sr.load_session(0).unwrap();
    let state = cairn_core::codec::decode_state(&hot, &cold).unwrap();
    assert_eq!(state.hot.others.len(), 2, "two chains are held");
}

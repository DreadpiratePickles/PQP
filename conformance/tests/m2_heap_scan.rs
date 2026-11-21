//! Milestone M2, finding M2-F5: no message key lies in a heap block at the
//! moment the block is freed (specification §7.2 "Each entry is erased when
//! used", §7.7 "M1 erasures": full state includes RAM).
//!
//! The allocator below looks into every block as it is freed, and into every
//! block a reallocation leaves behind, for the first 16 bytes of a chosen key.
//!
//! This file holds the only `unsafe` in the repository's own code: a global
//! allocator cannot be written without it. It is a host test in the
//! conformance package, which is not a member of the `forbid(unsafe_code)`
//! workspace, and nothing here is built for the node.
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

// SAFETY: every call is passed straight to the system allocator. `dealloc`
// first reads the block it was given, which the caller still owns and which is
// `layout.size()` bytes long by the contract of `GlobalAlloc::dealloc`. The
// default `realloc` is kept, so a grown buffer's old block passes through
// `dealloc` too.
unsafe impl GlobalAlloc for Scan {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ARMED.load(Ordering::Relaxed) && layout.size() >= NEEDLE_LEN {
            let block = unsafe { core::slice::from_raw_parts(ptr, layout.size()) };
            if holds_needle(block) {
                let n = HITS.fetch_add(1, Ordering::Relaxed);
                if n < SIZES {
                    HIT_SIZES[n].store(layout.size(), Ordering::Relaxed);
                }
            }
        }
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Scan = Scan;

/// Run `work` while every freed block is searched for `needle`. Returns the
/// sizes of the blocks that held it (at most eight are remembered).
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

#[test]
fn m2_no_message_key_in_a_freed_heap_block() {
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
    assert_eq!(
        sizes,
        Vec::<usize>::new(),
        "receiver establish freed key (0,1)"
    );
    let mut r = r;
    let mut i =
        Session::establish(&mut si, 0, [2; 32], seed(Role::I), MESHTASTIC, &mut rng).unwrap();

    // The reviewer's measurement: one send of frame 0, searching for the key
    // of entry (0,1), which the next send will use.
    let (frame0, sizes) = freed_blocks_holding(&key(0, 1), || {
        i.send::<_, SeqEntropy>(&mut si, b"zero", &mut NoAudit, None)
            .unwrap()
    });
    assert_eq!(sizes, Vec::<usize>::new(), "send 0 freed key (0,1)");

    // The key a send has just used.
    let (frame1, sizes) = freed_blocks_holding(&key(0, 1), || {
        i.send::<_, SeqEntropy>(&mut si, b"one", &mut NoAudit, None)
            .unwrap()
    });
    assert_eq!(sizes, Vec::<usize>::new(), "send 1 freed its own key (0,1)");

    // The last entry of a block, through the end of the block and the entry
    // into the next one (a vector that shifts its tail keeps a copy of it).
    let (_, sizes) = freed_blocks_holding(&key(0, 31), || {
        for _ in 2..34 {
            i.send::<_, SeqEntropy>(&mut si, b"more", &mut NoAudit, None)
                .unwrap();
        }
    });
    assert_eq!(sizes, Vec::<usize>::new(), "sends 2..34 freed key (0,31)");

    // Receiving: the key that opens the frame, and a key still held.
    let (_, sizes) = freed_blocks_holding(&key(0, 1), || {
        r.recv::<_, SeqEntropy>(&mut sr, &frame1, &mut NoAudit, None)
            .unwrap()
            .expect("frame 1 is delivered")
    });
    assert_eq!(
        sizes,
        Vec::<usize>::new(),
        "receive of frame 1 freed key (0,1)"
    );
    let (_, sizes) = freed_blocks_holding(&key(0, 5), || {
        r.recv::<_, SeqEntropy>(&mut sr, &frame0, &mut NoAudit, None)
            .unwrap()
            .expect("frame 0 is delivered")
    });
    assert_eq!(
        sizes,
        Vec::<usize>::new(),
        "receive of frame 0 freed key (0,5)"
    );

    // Reloading from the store, then dropping the session.
    drop(r);
    let (r, sizes) =
        freed_blocks_holding(&key(0, 5), || Session::reload(&sr, 0, MESHTASTIC).unwrap());
    assert_eq!(sizes, Vec::<usize>::new(), "reload freed key (0,5)");
    let (_, sizes) = freed_blocks_holding(&key(0, 5), || drop(r));
    assert_eq!(
        sizes,
        Vec::<usize>::new(),
        "dropping the session freed key (0,5)"
    );
}

//! Host tests (std allowed here only). KAT file is read by relative path, never copied.
use cand_crypto_pq::{decaps, encaps, keygen};
use crypto_pq::{KeyFormat, FRODOKEM_1344_SHAKE as ALG};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

struct Counting;
static CUR: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() { let c = CUR.fetch_add(l.size(), SeqCst) + l.size(); PEAK.fetch_max(c, SeqCst); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { CUR.fetch_sub(l.size(), SeqCst); unsafe { System.dealloc(p, l) } }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() { let c = CUR.fetch_add(l.size(), SeqCst) + l.size(); PEAK.fetch_max(c, SeqCst); }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() { CUR.fetch_sub(l.size(), SeqCst); let c = CUR.fetch_add(n, SeqCst) + n; PEAK.fetch_max(c, SeqCst); }
        q
    }
}
#[global_allocator]
static A: Counting = Counting;

fn measure<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let base = CUR.load(SeqCst);
    PEAK.store(base, SeqCst);
    let r = f();
    println!("HEAP {label}: peak_above_baseline_bytes={} (baseline_live={base})", PEAK.load(SeqCst) - base);
    r
}

fn unhex(v: &serde_json::Value) -> Vec<u8> { hex::decode(v.as_str().unwrap()).unwrap() }

#[test]
fn sizes() {
    println!("SIZES pk={} ct={} ss={}", ALG.public_key_size(), ALG.ciphertext_size(), ALG.shared_secret_size());
    assert_eq!(ALG.public_key_size(), 21_520);
    assert_eq!(ALG.ciphertext_size(), 21_696);
    assert_eq!(ALG.shared_secret_size(), 32);
}

#[test]
fn kat_decapsulation_and_pk_of_sk() {
    let raw = std::fs::read("../../../crates/cairn-primitives/tests/vectors/frodokem1344_shake_kat.json").unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let c = &v["cases"][0];
    assert_eq!(c["algorithm"], "FrodoKEM-1344-SHAKE");
    let sk_bytes = unhex(&c["sk"]);
    println!("SIZES sk={}", sk_bytes.len());
    let sk = ALG.import_private_key(&sk_bytes, KeyFormat::Raw).unwrap();
    assert_eq!(sk.public_key().export_key(KeyFormat::Raw).unwrap(), unhex(&c["pk"]), "pk of sk");
    let ss = decaps(&sk, &unhex(&c["ct"])).unwrap();
    assert_eq!(ss, unhex(&c["ss"]), "KAT shared secret");
    // implicit rejection: modified ct gives different secret, no error
    let mut bad = unhex(&c["ct"]); bad[0] ^= 1;
    let ss2 = decaps(&sk, &bad).unwrap();
    assert_ne!(ss2, ss);
    // wrong length is an error
    assert!(decaps(&sk, &bad[1..]).is_err());
}

#[test]
fn no_std_style_roundtrip_and_heap() {
    // seed = s||seedSE||z = 32+64+16 and randomness = u||salt = 32+64, from crypto-pq src/frodokem.rs seed_size()/randomness_size(); wrong length returns InvalidLength
    let seed = vec![7u8; 112];
    let kp = measure("keygen", || keygen(&seed).unwrap());
    let rnd = vec![9u8; 96];
    let (ct, ss) = measure("encaps", || encaps(&kp.public_key, &rnd).unwrap());
    let back = measure("decaps", || decaps(&kp.private_key, &ct).unwrap());
    assert_eq!(back, ss);
}

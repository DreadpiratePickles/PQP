//! Host tests (std allowed here only). KAT file is read by relative path, never copied.
use frodo_kem_rs::Algorithm;
const ALG: Algorithm = Algorithm::FrodoKem1344Shake;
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
    let p = ALG.params();
    println!("SIZES pk={} sk={} ct={} ss={} seed={} msg={} salt={}", p.encryption_key_length, p.decryption_key_length, p.ciphertext_length, p.shared_secret_length, p.key_seed_length, p.message_length, p.salt_length);
    assert_eq!((p.decryption_key_length, p.encryption_key_length, p.ciphertext_length, p.shared_secret_length), (43_088, 21_520, 21_696, 32));
}

#[test]
fn kat_decapsulation_and_pk_of_sk() {
    let raw = std::fs::read("../../../crates/cairn-primitives/tests/vectors/frodokem1344_shake_kat.json").unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let c = &v["cases"][0];
    assert_eq!(c["algorithm"], "FrodoKEM-1344-SHAKE");
    let sk = ALG.decryption_key_from_bytes(unhex(&c["sk"])).unwrap();
    let pk = ALG.encryption_key_from_bytes(unhex(&c["pk"])).unwrap();
    assert_eq!(ALG.encryption_key_from_decryption_key(&sk).value(), pk.value(), "pk of sk");
    let ss = cand_patched::decaps(unhex(&c["sk"]), &unhex(&c["ct"])).unwrap();
    assert_eq!(ss, unhex(&c["ss"]), "KAT shared secret");
    let mut bad = unhex(&c["ct"]); bad[0] ^= 1;
    assert_ne!(cand_patched::decaps(unhex(&c["sk"]), &bad).unwrap(), ss, "implicit rejection");
    assert!(cand_patched::decaps(unhex(&c["sk"]), &bad[1..]).is_err());
}

#[test]
fn heap_per_operation() {
    let p = ALG.params();
    let seed = vec![7u8; p.key_seed_length];
    let (pk, sk) = measure("keygen", || ALG.generate_keypair_from_seed(&seed).unwrap());
    let (ct, ss) = measure("encaps", || pk.encapsulate(vec![1u8; p.message_length], vec![2u8; p.salt_length]).unwrap());
    let (back, _) = measure("decaps", || ALG.decapsulate(&sk, &ct).unwrap());
    assert_eq!(back.value(), ss.value());
}

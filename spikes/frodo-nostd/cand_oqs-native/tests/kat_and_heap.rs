//! Host tests (std allowed here only). KAT file is read by relative path, never copied.
use cand_oqs_native::decaps;
use OQSNativeDomain::{KeyEncapsulating, RandomGenerating};
use OQSNativeFrodoKEM::FrodoKEM;
const ALG: FrodoKEM = FrodoKEM::frodoKEM1344SHAKE;
struct Fixed(u8);
impl RandomGenerating for Fixed { fn fillRandomBytes(&mut self, b: &mut [u8]) { for x in b.iter_mut() { self.0 = self.0.wrapping_mul(31).wrapping_add(7); *x = self.0; } } }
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
    let d = ALG.description();
    println!("SIZES pk={} sk={} ct={} ss={}", d.publicKeyLength, d.secretKeyLength, d.ciphertextLength, d.sharedSecretLength);
    assert_eq!((d.secretKeyLength, d.publicKeyLength, d.ciphertextLength, d.sharedSecretLength), (43_088, 21_520, 21_696, 32));
}

#[test]
fn kat_decapsulation() {
    let raw = std::fs::read("../../../crates/cairn-primitives/tests/vectors/frodokem1344_shake_kat.json").unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let c = &v["cases"][0];
    assert_eq!(c["algorithm"], "FrodoKEM-1344-SHAKE");
    let ss = decaps(&unhex(&c["ct"]), &unhex(&c["sk"])).unwrap();
    assert_eq!(ss, unhex(&c["ss"]), "KAT shared secret");
    let mut bad = unhex(&c["ct"]); bad[0] ^= 1;
    assert_ne!(decaps(&bad, &unhex(&c["sk"])).unwrap(), ss, "implicit rejection");
    assert!(decaps(&bad[1..], &unhex(&c["sk"])).is_err());
}

#[test]
fn heap_per_operation() {
    let kp = measure("keygen", || ALG.generateKeyPair(&mut Fixed(1)).unwrap());
    let e = measure("encaps", || ALG.encapsulate(&kp.publicKey, &mut Fixed(2)).unwrap());
    let back = measure("decaps", || ALG.decapsulate(&e.ciphertext, kp.secretKey.bytes()).unwrap());
    assert_eq!(back.bytes(), e.sharedSecret.bytes());
}

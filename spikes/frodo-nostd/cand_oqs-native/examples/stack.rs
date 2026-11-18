use OQSNativeDomain::{KeyEncapsulating, RandomGenerating};
use OQSNativeFrodoKEM::FrodoKEM;
struct Fixed(u8);
impl RandomGenerating for Fixed { fn fillRandomBytes(&mut self, b: &mut [u8]) { for x in b.iter_mut() { self.0 = self.0.wrapping_mul(31).wrapping_add(7); *x = self.0; } } }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (op, kb) = (a[1].clone(), a[2].parse::<usize>().unwrap());
    let alg = FrodoKEM::frodoKEM1344SHAKE;
    let kp = alg.generateKeyPair(&mut Fixed(1)).unwrap();
    let e = alg.encapsulate(&kp.publicKey, &mut Fixed(2)).unwrap();
    let h = std::thread::Builder::new().stack_size(kb * 1024).spawn(move || match op.as_str() {
        "keygen" => { alg.generateKeyPair(&mut Fixed(1)).unwrap(); }
        "encaps" => { alg.encapsulate(&kp.publicKey, &mut Fixed(2)).unwrap(); }
        _ => { alg.decapsulate(&e.ciphertext, kp.secretKey.bytes()).unwrap(); }
    }).unwrap();
    h.join().unwrap();
    println!("ok");
}

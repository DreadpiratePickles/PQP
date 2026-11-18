use cand_crypto_pq::{decaps, encaps, keygen};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (op, kb) = (a[1].clone(), a[2].parse::<usize>().unwrap());
    let seed = vec![7u8; 112];
    let rnd = vec![9u8; 96];
    let kp = keygen(&seed).unwrap();
    let (ct, _) = encaps(&kp.public_key, &rnd).unwrap();
    let h = std::thread::Builder::new().stack_size(kb * 1024).spawn(move || match op.as_str() {
        "keygen" => { keygen(&seed).unwrap(); }
        "encaps" => { encaps(&kp.public_key, &rnd).unwrap(); }
        _ => { decaps(&kp.private_key, &ct).unwrap(); }
    }).unwrap();
    h.join().unwrap();
    println!("ok");
}

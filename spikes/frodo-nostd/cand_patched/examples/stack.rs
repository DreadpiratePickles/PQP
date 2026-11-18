use frodo_kem_rs::Algorithm;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (op, kb) = (a[1].clone(), a[2].parse::<usize>().unwrap());
    let alg = Algorithm::FrodoKem1344Shake;
    let p = alg.params();
    let seed = vec![7u8; p.key_seed_length];
    let (pk, sk) = alg.generate_keypair_from_seed(&seed).unwrap();
    let (ct, _ss) = pk.encapsulate(vec![1u8; p.message_length], vec![2u8; p.salt_length]).unwrap();
    let h = std::thread::Builder::new().stack_size(kb * 1024).spawn(move || match op.as_str() {
        "keygen" => { alg.generate_keypair_from_seed(&seed).unwrap(); }
        "encaps" => { pk.encapsulate(vec![1u8; p.message_length], vec![2u8; p.salt_length]).unwrap(); }
        _ => { alg.decapsulate(&sk, &ct).unwrap(); }
    }).unwrap();
    h.join().unwrap();
    println!("ok");
}

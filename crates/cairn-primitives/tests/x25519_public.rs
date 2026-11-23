//! `x25519::public_key`: the public key of a given secret, without drawing randomness
//! (used for the pairing draw x_0, specification §6.5). Checked against RFC 7748 §6.1.

mod common;

use cairn_primitives::{x25519, SecretBytes};
use common::{arr, load_vectors};

#[test]
fn public_key_matches_rfc7748_section_6_1() {
    let v = load_vectors("x25519_rfc7748.json");
    let dh = &v["diffie_hellman"];
    for (private, public) in [
        ("alice_private", "alice_public"),
        ("bob_private", "bob_public"),
    ] {
        let sk = SecretBytes::new(arr::<32>(&dh[private]));
        assert_eq!(x25519::public_key(&sk), arr::<32>(&dh[public]), "{private}");
    }
}

#[test]
fn public_key_agrees_with_dh() {
    let a = SecretBytes::new([0x11; 32]);
    let b = SecretBytes::new([0x5a; 32]);
    let ab = x25519::dh(&a, &x25519::public_key(&b)).unwrap();
    let ba = x25519::dh(&b, &x25519::public_key(&a)).unwrap();
    assert_eq!(ab, ba);
}

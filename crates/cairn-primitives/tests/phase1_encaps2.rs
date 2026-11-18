//! `mlkem768_inc::encaps2` must refuse an encapsulation-key vector that does not match
//! the header it was started with (Task 6 fix round 1, finding 1). Without that check a
//! party that swaps the vector but keeps the real header can read the shared secret.

use cairn_primitives::mlkem768_inc as inc;
use cairn_primitives::{hash, PrimError, SecretBytes};

type Pair = ([u8; inc::HEADER_LEN], [u8; inc::EK_VECTOR_LEN]);

fn pair(tag: u8) -> Pair {
    let (_dk, header, vector) =
        inc::keygen_derand(&SecretBytes::new([tag; inc::KEYGEN_SEED_LEN])).expect("keygen");
    (header, vector)
}

fn start(header: &[u8; inc::HEADER_LEN]) -> (inc::EncapsState, SecretBytes<32>) {
    let (_ct1, state, ss) =
        inc::encaps1_derand(header, &SecretBytes::new([7u8; inc::ENCAPS_SEED_LEN]))
            .expect("encaps1");
    (state, ss)
}

fn second_part(
    state: &inc::EncapsState,
    header: &[u8; inc::HEADER_LEN],
    vector: &[u8; inc::EK_VECTOR_LEN],
) -> Result<[u8; inc::CT2_LEN], PrimError> {
    inc::encaps2(state, header, vector)
}

#[test]
fn encaps2_rejects_vector_that_does_not_match_header() {
    let (header, vector) = pair(1);
    let (_other_header, other_vector) = pair(2);
    let (state, _ss) = start(&header);

    // A vector from a different key pair.
    assert_eq!(
        second_part(&state, &header, &other_vector).err(),
        Some(PrimError::InvalidPublicKey),
        "vector of another key pair"
    );

    // One bit flipped, in the first and the last byte.
    for at in [0, inc::EK_VECTOR_LEN - 1] {
        let mut flipped = vector;
        flipped[at] ^= 1;
        assert_eq!(
            second_part(&state, &header, &flipped).err(),
            Some(PrimError::InvalidPublicKey),
            "bit flipped at byte {at}"
        );
    }

    // A coefficient at or above the modulus 3329 (the 12-bit value 0xFFF), with the hash in
    // the header recomputed over that vector so that only the range check can refuse it.
    let mut bad = vector;
    bad[0] = 0xFF;
    bad[1] = (bad[1] & 0xF0) | 0x0F;
    let mut bad_header = header;
    let digest = hash::sha3_256(&[&bad, &header[..32]]);
    bad_header[32..].copy_from_slice(&digest);
    let (bad_state, _ss) = start(&bad_header);
    assert_eq!(
        second_part(&bad_state, &bad_header, &bad).err(),
        Some(PrimError::InvalidPublicKey),
        "coefficient out of range under a matching hash"
    );
}

#[test]
fn encaps2_accepts_the_matching_vector() {
    let (header, vector) = pair(1);
    let (state, ss) = start(&header);
    let ct2 = second_part(&state, &header, &vector).expect("matching vector");
    assert_ne!(ct2, [0u8; inc::CT2_LEN]);
    // The same inputs give the same part 2, and a decapsulation agrees on the secret.
    let (dk, _h, _v) =
        inc::keygen_derand(&SecretBytes::new([1u8; inc::KEYGEN_SEED_LEN])).expect("keygen");
    let (ct1, state2, ss2) =
        inc::encaps1_derand(&header, &SecretBytes::new([7u8; 32])).expect("e1");
    let ct2b = second_part(&state2, &header, &vector).expect("again");
    assert_eq!(ct2, ct2b);
    assert_eq!(ss, ss2);
    assert_eq!(inc::decaps(&dk, &ct1, &ct2b), ss);
}

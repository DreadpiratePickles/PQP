//! USB/BLE envelope tests: round trips under arbitrary chunking, strict
//! refusal of oversize, truncated and trailing bytes, and fuzzing (no panic,
//! buffer bounded by one envelope).

mod support;

use cairn_wallet_link::adapters::envelope::{
    decode, encode, EnvelopeError, StreamDecoder, MAX_ENVELOPE, PREFIX,
};
use proptest::prelude::*;
use support::XorShift;

#[test]
fn layout_and_limits() {
    assert_eq!(encode(&[1, 2, 3]).unwrap(), vec![0, 3, 1, 2, 3]);
    assert_eq!(encode(&[]), Err(EnvelopeError::Empty));
    assert_eq!(
        encode(&vec![0; MAX_ENVELOPE + 1]),
        Err(EnvelopeError::Oversize)
    );
    let max = encode(&vec![9; MAX_ENVELOPE]).unwrap();
    assert_eq!(max.len(), MAX_ENVELOPE + PREFIX);
    assert_eq!(decode(&max).unwrap().len(), MAX_ENVELOPE);
}

#[test]
fn decode_is_strict() {
    assert_eq!(decode(&[]), Err(EnvelopeError::Truncated));
    assert_eq!(decode(&[0]), Err(EnvelopeError::Truncated));
    assert_eq!(decode(&[0, 0]), Err(EnvelopeError::Empty));
    assert_eq!(decode(&[0, 3, 1, 2]), Err(EnvelopeError::Truncated));
    assert_eq!(decode(&[0, 1, 7, 8]), Err(EnvelopeError::Trailing));
    assert_eq!(decode(&[0xFF, 0xFF, 1]), Err(EnvelopeError::Oversize));
    let over = (MAX_ENVELOPE as u16 + 1).to_be_bytes();
    assert_eq!(decode(&[over[0], over[1], 1]), Err(EnvelopeError::Oversize));
    assert_eq!(decode(&[0, 1, 7]).unwrap(), &[7]);
}

#[test]
fn stream_reassembles_across_any_chunking() {
    let mut rng = XorShift(11);
    for _ in 0..200 {
        let frames: Vec<Vec<u8>> = (0..1 + rng.below(6))
            .map(|_| {
                let n = 1 + rng.below(700) as usize;
                rng.bytes(n)
            })
            .collect();
        let wire: Vec<u8> = frames.iter().flat_map(|f| encode(f).unwrap()).collect();
        let mut dec = StreamDecoder::new();
        let mut got = Vec::new();
        let mut at = 0;
        while at < wire.len() {
            let n = (1 + rng.below(60) as usize).min(wire.len() - at);
            got.extend(dec.push(&wire[at..at + n]).unwrap());
            assert!(dec.buffered() <= MAX_ENVELOPE + PREFIX);
            at += n;
        }
        assert_eq!(got, frames);
        assert_eq!(dec.finish(), Ok(()));
    }
}

#[test]
fn stream_one_byte_at_a_time() {
    let wire = encode(&[5; 300]).unwrap();
    let mut dec = StreamDecoder::new();
    let mut got = Vec::new();
    for b in &wire {
        got.extend(dec.push(&[*b]).unwrap());
    }
    assert_eq!(got, vec![vec![5u8; 300]]);
}

#[test]
fn stream_truncation_and_bad_length_fail_closed() {
    let wire = encode(&[1, 2, 3, 4]).unwrap();
    let mut dec = StreamDecoder::new();
    assert!(dec.push(&wire[..4]).unwrap().is_empty());
    assert_eq!(dec.finish(), Err(EnvelopeError::Truncated));
    // The rest arrives: complete.
    assert_eq!(dec.push(&wire[4..]).unwrap(), vec![vec![1, 2, 3, 4]]);

    let mut dec = StreamDecoder::new();
    assert_eq!(dec.push(&[0, 0, 1]), Err(EnvelopeError::Empty));
    assert_eq!(dec.push(&wire), Err(EnvelopeError::Poisoned));
    dec.reset();
    assert_eq!(dec.push(&wire).unwrap().len(), 1);

    // A valid envelope followed by a bad length in one chunk: nothing returned.
    let mut chunk = wire.clone();
    chunk.extend_from_slice(&[0xFF, 0xFF]);
    let mut dec = StreamDecoder::new();
    assert_eq!(dec.push(&chunk), Err(EnvelopeError::Oversize));
    assert_eq!(dec.buffered(), 0);
    assert_eq!(dec.push(&wire), Err(EnvelopeError::Poisoned));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
        if let Ok(p) = decode(&bytes) {
            prop_assert_eq!(p.len() + PREFIX, bytes.len());
            prop_assert!(!p.is_empty() && p.len() <= MAX_ENVELOPE);
            prop_assert_eq!(encode(p).unwrap(), bytes);
        }
    }

    #[test]
    fn stream_never_panics_and_stays_bounded(
        chunks in proptest::collection::vec(proptest::collection::vec(any::<u8>(), 0..200), 0..30),
    ) {
        let mut dec = StreamDecoder::new();
        for c in &chunks {
            match dec.push(c) {
                Ok(frames) => {
                    for f in frames {
                        prop_assert!(!f.is_empty() && f.len() <= MAX_ENVELOPE);
                    }
                }
                Err(_) => prop_assert_eq!(dec.buffered(), 0),
            }
            prop_assert!(dec.buffered() <= MAX_ENVELOPE + PREFIX);
        }
        let _ = dec.finish();
    }
}

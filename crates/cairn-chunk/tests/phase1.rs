use cairn_chunk::{ChunkError, Chunker, Reassembler, CHUNK_HEADER_LEN, MAX_K};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

fn object_of(len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(13).wrapping_add(5))
        .collect()
}

/// (object length, payload length): k = 1, 12 and 64 (the maximum).
const SHAPES: [(usize, usize); 3] = [(40, 100), (2_368, 206), (15_936, 249)];

fn all_by_next_chunk(id: u16, object: &[u8], payload: usize) -> Vec<Vec<u8>> {
    let mut chunker = Chunker::new(id, object, payload).unwrap();
    let mut chunks = Vec::new();
    while let Some(chunk) = chunker.next_chunk() {
        chunks.push(chunk);
    }
    chunks
}

#[test]
fn chunk_at_matches_next_chunk_for_every_index() {
    for (len, payload) in SHAPES {
        let object = object_of(len);
        let expected = all_by_next_chunk(7, &object, payload);
        assert_eq!(expected.len(), 255);
        // Ask in reverse, so parity is requested before any data chunk.
        let mut chunker = Chunker::new(7, &object, payload).unwrap();
        for index in (0..=254u8).rev() {
            assert_eq!(
                chunker.chunk_at(index).as_ref(),
                Ok(&expected[usize::from(index)]),
                "len {len} index {index}"
            );
        }
        // Mixed with next_chunk: next_chunk is unaffected by chunk_at calls.
        let mut chunker = Chunker::new(7, &object, payload).unwrap();
        assert_eq!(chunker.next_chunk().as_ref(), Some(&expected[0]));
        assert_eq!(chunker.chunk_at(200).as_ref(), Ok(&expected[200]));
        assert_eq!(chunker.next_chunk().as_ref(), Some(&expected[1]));
    }
}

#[test]
fn chunk_at_after_last_index_restarts_identically() {
    let object = object_of(2_368);
    let mut chunker = Chunker::new(9, &object, 206).unwrap();
    let mut first_pass = Vec::new();
    while let Some(chunk) = chunker.next_chunk() {
        first_pass.push(chunk);
    }
    assert_eq!(first_pass.len(), 255);
    assert_eq!(chunker.next_chunk(), None);
    for _round in 0..2 {
        for (index, chunk) in first_pass.iter().enumerate() {
            assert_eq!(chunker.chunk_at(index as u8).as_ref(), Ok(chunk));
        }
    }
    // chunk_at does not rewind or advance next_chunk.
    assert_eq!(chunker.next_chunk(), None);
}

#[test]
fn chunk_at_invalid_index_is_error() {
    let object = object_of(500);
    let mut chunker = Chunker::new(1, &object, 100).unwrap();
    assert_eq!(chunker.chunk_at(255), Err(ChunkError::BadHeader));
    // A refusal changes nothing.
    assert!(chunker.chunk_at(254).is_ok());
    assert_eq!(chunker.chunk_at(255), Err(ChunkError::BadHeader));
}

/// The rebuild-failure case cannot be reached through the public API (a valid
/// header and `k` distinct chunks always rebuild), so this test lives in
/// `src/lib.rs` as a unit test of the same name.
#[test]
fn chunk_error_internal_exists_and_is_distinct() {
    assert_ne!(ChunkError::Internal, ChunkError::InconsistentHeader);
    assert_ne!(ChunkError::Internal, ChunkError::BadHeader);
}

/// Headers a hostile sender might produce: k up to 70, any index, payload 1 to
/// 250, object length up to just over k * payload. At least half must get past
/// header validation (not `BadHeader`), so the property test exercises the logic
/// behind it and is not decided by the first check. Fixed RNG: deterministic.
#[test]
fn header_property_test_reaches_validation() {
    const CASES: u32 = 4_000;
    let strategy = (any::<u16>(), 0u8..=70, any::<u8>(), 1usize..=250).prop_flat_map(
        |(id, k, index, payload_len)| {
            let max_len = usize::from(k) * payload_len + 10;
            (
                Just((id, k, index, payload_len)),
                0..=u16::try_from(max_len).unwrap_or(u16::MAX),
            )
        },
    );
    let mut runner = TestRunner::new_with_rng(
        Config::with_cases(CASES),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let reached = std::cell::Cell::new(0u32);
    let result = runner.run(&strategy, |((id, k, index, payload_len), object_len)| {
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&id.to_be_bytes());
        chunk.push(k);
        chunk.push(index);
        chunk.extend_from_slice(&object_len.to_be_bytes());
        chunk.extend(core::iter::repeat_n(0xAB, payload_len));
        assert!(chunk.len() >= CHUNK_HEADER_LEN);
        let mut reassembler = Reassembler::new(2);
        let outcome = reassembler.push(&chunk);
        let valid = k != 0 && k <= MAX_K;
        if outcome != Err(ChunkError::BadHeader) {
            reached.set(reached.get() + 1);
            prop_assert!(valid, "k {k} got past validation");
        }
        Ok(())
    });
    result.unwrap();
    let reached = reached.get();
    assert!(
        reached * 2 >= CASES,
        "only {reached} of {CASES} headers reached validation"
    );
}

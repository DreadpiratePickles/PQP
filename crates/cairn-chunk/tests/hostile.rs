use cairn_chunk::{ChunkError, Chunker, Reassembler, MAX_OBJECT_LEN};
use proptest::prelude::*;

const PAYLOAD: usize = 206;

fn object_of(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(7)).collect()
}

fn chunks_of(id: u16, object: &[u8]) -> Vec<Vec<u8>> {
    let mut chunker = Chunker::new(id, object, PAYLOAD).unwrap();
    let mut chunks = Vec::new();
    while let Some(chunk) = chunker.next_chunk() {
        chunks.push(chunk);
    }
    chunks
}

/// Build a chunk by hand: object_id | k | index | object_len | payload.
fn raw_chunk(id: u16, k: u8, index: u8, object_len: u16, payload_len: usize) -> Vec<u8> {
    let mut chunk = Vec::new();
    chunk.extend_from_slice(&id.to_be_bytes());
    chunk.push(k);
    chunk.push(index);
    chunk.extend_from_slice(&object_len.to_be_bytes());
    chunk.extend(core::iter::repeat_n(0xAB, payload_len));
    chunk
}

#[test]
fn short_chunk() {
    let mut reassembler = Reassembler::new(4);
    for len in 0..=5 {
        assert_eq!(reassembler.push(&vec![1; len]), Err(ChunkError::BadHeader));
    }
}

#[test]
fn k_zero_or_above_max() {
    let mut reassembler = Reassembler::new(4);
    for k in [0, 65, 255] {
        assert_eq!(
            reassembler.push(&raw_chunk(1, k, 0, 10, PAYLOAD)),
            Err(ChunkError::BadHeader),
            "k {k}"
        );
    }
}

#[test]
fn index_255() {
    let mut reassembler = Reassembler::new(4);
    assert_eq!(
        reassembler.push(&raw_chunk(1, 4, 255, 10, PAYLOAD)),
        Err(ChunkError::BadHeader)
    );
}

#[test]
fn object_len_zero_or_inconsistent() {
    let mut reassembler = Reassembler::new(4);
    assert_eq!(
        reassembler.push(&raw_chunk(1, 4, 0, 0, PAYLOAD)),
        Err(ChunkError::BadHeader)
    );
    let too_long = (4 * PAYLOAD + 1) as u16;
    assert_eq!(
        reassembler.push(&raw_chunk(1, 4, 0, too_long, PAYLOAD)),
        Err(ChunkError::BadHeader)
    );
    // Header only, no payload at all.
    assert_eq!(
        reassembler.push(&raw_chunk(1, 4, 0, 10, 0)),
        Err(ChunkError::BadHeader)
    );
    // Payload longer than the largest the chunker produces.
    assert_eq!(
        reassembler.push(&raw_chunk(1, 4, 0, 10, 250)),
        Err(ChunkError::BadHeader)
    );
    assert!(usize::from(u16::MAX) > MAX_OBJECT_LEN);
    assert_eq!(
        reassembler.push(&raw_chunk(1, 64, 0, u16::MAX, 249)),
        Err(ChunkError::BadHeader)
    );
}

#[test]
fn header_changes_mid_object() {
    let object = object_of(1000);
    let chunks = chunks_of(5, &object);
    let k = usize::from(chunks[0][2]);
    let mut reassembler = Reassembler::new(2);
    assert_eq!(reassembler.push(&chunks[0]), Ok(None));
    // Same object_id, different k.
    let mut other_k = chunks[1].clone();
    other_k[2] = (k + 1) as u8;
    assert_eq!(
        reassembler.push(&other_k),
        Err(ChunkError::InconsistentHeader)
    );
    // Same object_id, different object_len (still within bounds).
    let mut other_len = chunks[1].clone();
    other_len[4..6].copy_from_slice(&(object.len() as u16 - 1).to_be_bytes());
    assert_eq!(
        reassembler.push(&other_len),
        Err(ChunkError::InconsistentHeader)
    );
    // Same object_id, different chunk length.
    let mut other_payload = chunks[1].clone();
    other_payload.pop();
    assert_eq!(
        reassembler.push(&other_payload),
        Err(ChunkError::InconsistentHeader)
    );
    // Earlier state kept: the genuine chunks still complete it.
    let mut done = None;
    for chunk in &chunks[1..k] {
        if let Some(result) = reassembler.push(chunk).unwrap() {
            done = Some(result);
        }
    }
    assert_eq!(done, Some((5, object)));
}

#[test]
fn duplicate_chunk_is_ignored() {
    let object = object_of(1000);
    let chunks = chunks_of(6, &object);
    let k = usize::from(chunks[0][2]);
    let mut reassembler = Reassembler::new(1);
    let mut deliveries = Vec::new();
    for chunk in &chunks[..k] {
        for _ in 0..3 {
            if let Some(result) = reassembler.push(chunk).unwrap() {
                deliveries.push(result);
            }
        }
    }
    assert_eq!(deliveries, vec![(6, object)]);
}

#[test]
fn late_chunk_after_completion() {
    let object = object_of(1000);
    let chunks = chunks_of(7, &object);
    let k = usize::from(chunks[0][2]);
    let mut reassembler = Reassembler::new(1);
    let mut deliveries = 0;
    for chunk in &chunks[..k] {
        deliveries += usize::from(reassembler.push(chunk).unwrap().is_some());
    }
    assert_eq!(deliveries, 1);
    assert_eq!(reassembler.push(&chunks[k]), Ok(None));
    assert_eq!(reassembler.push(&chunks[0]), Ok(None));
    // A well-formed chunk with a different header for a finished id is ignored too.
    assert_eq!(reassembler.push(&raw_chunk(7, 3, 1, 50, PAYLOAD)), Ok(None));
}

#[test]
fn buffer_full() {
    let first = object_of(1000);
    let second = object_of(900);
    let third = object_of(800);
    let chunks_first = chunks_of(1, &first);
    let chunks_second = chunks_of(2, &second);
    let chunks_third = chunks_of(3, &third);
    let mut reassembler = Reassembler::new(2);
    assert_eq!(reassembler.push(&chunks_first[0]), Ok(None));
    assert_eq!(reassembler.push(&chunks_second[0]), Ok(None));
    assert_eq!(
        reassembler.push(&chunks_third[0]),
        Err(ChunkError::BufferFull)
    );
    let mut done = Vec::new();
    for chunk in chunks_first
        .iter()
        .skip(1)
        .take(usize::from(chunks_first[0][2]) - 1)
    {
        done.extend(reassembler.push(chunk).unwrap());
    }
    for chunk in chunks_second
        .iter()
        .skip(1)
        .take(usize::from(chunks_second[0][2]) - 1)
    {
        done.extend(reassembler.push(chunk).unwrap());
    }
    assert_eq!(done, vec![(1, first), (2, second)]);
    // Space is free again once both finished.
    assert_eq!(reassembler.push(&chunks_third[0]), Ok(None));
}

#[test]
fn zero_capacity_is_always_full() {
    let chunks = chunks_of(1, &object_of(500));
    let mut reassembler = Reassembler::new(0);
    assert_eq!(reassembler.push(&chunks[0]), Err(ChunkError::BufferFull));
}

#[test]
fn completed_ids_are_remembered_for_sixteen_objects() {
    let object = object_of(300);
    let mut reassembler = Reassembler::new(1);
    let mut first = Vec::new();
    for id in 0..17u16 {
        let chunks = chunks_of(id, &object);
        let k = usize::from(chunks[0][2]);
        let mut count = 0;
        for chunk in &chunks[..k] {
            count += usize::from(reassembler.push(chunk).unwrap().is_some());
        }
        assert_eq!(count, 1);
        if id == 0 {
            first = chunks;
        }
    }
    // Id 0 fell out of the last-16 set, so a fresh run of it is a new object.
    let k = usize::from(first[0][2]);
    let mut count = 0;
    for chunk in &first[..k] {
        count += usize::from(reassembler.push(chunk).unwrap().is_some());
    }
    assert_eq!(count, 1);
}

#[test]
fn held_memory_is_bounded_by_k_chunks_per_object() {
    // The largest object in progress: k = 64 chunks of 249 bytes. Push parity
    // chunks (and repeats) of three such objects, one short of completion.
    let mut reassembler = Reassembler::new(3);
    let mut all = Vec::new();
    for id in 0..3u16 {
        let mut chunker = Chunker::new(id, &object_of(64 * 249), 249).unwrap();
        let mut chunks = Vec::new();
        while let Some(chunk) = chunker.next_chunk() {
            chunks.push(chunk);
        }
        all.push(chunks);
    }
    for chunks in &all {
        for chunk in chunks.iter().skip(64).take(63) {
            assert_eq!(reassembler.push(chunk), Ok(None));
            assert_eq!(reassembler.push(chunk), Ok(None));
        }
    }
    assert_eq!(reassembler.held_payload_bytes(), 3 * 63 * 249);
    assert!(reassembler.held_payload_bytes() <= 3 * 64 * 249);
    // The k-th chunk completes each object and frees its memory.
    for (id, chunks) in all.iter().enumerate() {
        let (done_id, object) = reassembler.push(&chunks[64 + 63]).unwrap().unwrap();
        assert_eq!((usize::from(done_id), object), (id, object_of(64 * 249)));
    }
    assert_eq!(reassembler.held_payload_bytes(), 0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..=300)) {
        let mut reassembler = Reassembler::new(4);
        let _ = reassembler.push(&bytes);
    }
}

proptest! {
    #[test]
    fn arbitrary_headers_with_long_streams_never_panic(
        stream in proptest::collection::vec(
            (any::<u8>(), 0u8..=70, any::<u8>(), 0u16..=300, 1usize..=250),
            1..60,
        )
    ) {
        let mut reassembler = Reassembler::new(3);
        for (id, k, index, object_len, payload_len) in stream {
            let chunk = raw_chunk(u16::from(id % 4), k, index, object_len, payload_len);
            let _ = reassembler.push(&chunk);
        }
    }
}

#[test]
fn malformed_chunk_for_completed_id_is_bad_header() {
    let object = object_of(1000);
    let chunks = chunks_of(8, &object);
    let k = usize::from(chunks[0][2]);
    let mut reassembler = Reassembler::new(1);
    for chunk in &chunks[..k] {
        let _ = reassembler.push(chunk).unwrap();
    }
    // Structurally malformed (k = 0): fail closed whatever the id.
    assert_eq!(
        reassembler.push(&raw_chunk(8, 0, 1, 50, PAYLOAD)),
        Err(ChunkError::BadHeader)
    );
    // Well-formed but a different k: a late chunk of a finished id.
    assert_eq!(reassembler.push(&raw_chunk(8, 3, 1, 50, PAYLOAD)), Ok(None));
}

#[test]
fn receive_payload_floor() {
    for payload_len in [1, 31, 250] {
        let mut reassembler = Reassembler::new(1);
        assert_eq!(
            reassembler.push(&raw_chunk(1, 4, 0, 10, payload_len)),
            Err(ChunkError::BadHeader),
            "payload {payload_len}"
        );
    }
    for payload_len in [32, 249] {
        let mut reassembler = Reassembler::new(1);
        assert_eq!(
            reassembler.push(&raw_chunk(1, 4, 0, 10, payload_len)),
            Ok(None),
            "payload {payload_len}"
        );
    }
}

#[test]
fn discard_frees_slot_and_memory() {
    let first = object_of(1000);
    let second = object_of(900);
    let chunks_first = chunks_of(1, &first);
    let chunks_second = chunks_of(2, &second);
    let mut reassembler = Reassembler::new(1);
    assert_eq!(reassembler.push(&chunks_first[0]), Ok(None));
    assert_eq!(reassembler.push(&chunks_first[1]), Ok(None));
    assert_eq!(
        reassembler.push(&chunks_second[0]),
        Err(ChunkError::BufferFull)
    );
    assert_eq!(reassembler.held_payload_bytes(), 2 * PAYLOAD);
    assert!(reassembler.discard(1));
    assert_eq!(reassembler.held_payload_bytes(), 0);
    assert!(!reassembler.discard(1));
    assert!(!reassembler.discard(999));
    assert_eq!(reassembler.push(&chunks_second[0]), Ok(None));
    assert_eq!(reassembler.held_payload_bytes(), PAYLOAD);
}

#[test]
fn chunks_of_discarded_id_start_a_fresh_object() {
    let object = object_of(1000);
    let chunks = chunks_of(3, &object);
    let k = usize::from(chunks[0][2]);
    let mut reassembler = Reassembler::new(1);
    for chunk in &chunks[..k - 1] {
        assert_eq!(reassembler.push(chunk), Ok(None));
    }
    assert!(reassembler.discard(3));
    // Not in the completed set: the same id starts over and completes.
    let mut done = Vec::new();
    for chunk in &chunks[..k] {
        done.extend(reassembler.push(chunk).unwrap());
    }
    assert_eq!(done, vec![(3, object)]);
}

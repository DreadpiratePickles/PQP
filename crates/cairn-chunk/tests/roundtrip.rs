use cairn_chunk::{ChunkError, Chunker, Reassembler};
use proptest::prelude::*;

fn object_of(len: usize, salt: u8) -> Vec<u8> {
    (0..len)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(salt))
        .collect()
}

fn all_chunks(chunker: &mut Chunker) -> Vec<Vec<u8>> {
    let mut chunks = Vec::new();
    while let Some(chunk) = chunker.next_chunk() {
        chunks.push(chunk);
    }
    chunks
}

/// Deterministic xorshift shuffle so a failing case reproduces from its inputs.
fn shuffle(items: &mut [usize], mut state: u64) {
    state |= 1;
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(i, (state % (i as u64 + 1)) as usize);
    }
}

fn push_all(chunks: &[Vec<u8>], order: &[usize]) -> Vec<(u16, Vec<u8>)> {
    let mut reassembler = Reassembler::new(1);
    let mut done = Vec::new();
    for &i in order {
        if let Some(object) = reassembler.push(&chunks[i]).expect("valid chunk") {
            done.push(object);
        }
    }
    done
}

#[test]
fn k_matches_design() {
    for (len, payload, k) in [
        (2368, 206, 12),
        (1264, 206, 7),
        (1088, 206, 6),
        (2368, 155, 16),
    ] {
        let chunker = Chunker::new(1, &object_of(len, 0), payload).unwrap();
        assert_eq!(chunker.k(), k, "{len} B at payload {payload}");
    }
}

proptest! {
    #[test]
    fn any_k_chunks_rebuild(
        len in 1usize..=4096,
        wide in any::<bool>(),
        id in any::<u16>(),
        seed in any::<u64>(),
    ) {
        let payload = if wide { 206 } else { 155 };
        let object = object_of(len, seed as u8);
        let mut chunker = Chunker::new(id, &object, payload).unwrap();
        let k = usize::from(chunker.k());
        let chunks = all_chunks(&mut chunker);
        let pool = core::cmp::min(255, 3 * k);
        let mut order: Vec<usize> = (0..pool).collect();
        shuffle(&mut order, seed);
        order.truncate(k);
        let done = push_all(&chunks, &order);
        prop_assert_eq!(done, vec![(id, object)]);
    }

    #[test]
    fn fewer_than_k_never_rebuild(
        len in 1usize..=4096,
        wide in any::<bool>(),
        seed in any::<u64>(),
    ) {
        let payload = if wide { 206 } else { 155 };
        let object = object_of(len, seed as u8);
        let mut chunker = Chunker::new(7, &object, payload).unwrap();
        let k = usize::from(chunker.k());
        let chunks = all_chunks(&mut chunker);
        let pool = core::cmp::min(255, 3 * k);
        let mut order: Vec<usize> = (0..pool).collect();
        shuffle(&mut order, seed);
        order.truncate(k - 1);
        let mut reassembler = Reassembler::new(1);
        for &i in &order {
            prop_assert_eq!(reassembler.push(&chunks[i]), Ok(None));
        }
    }
}

#[test]
fn data_chunks_alone_rebuild() {
    let object = object_of(2368, 3);
    let mut chunker = Chunker::new(9, &object, 206).unwrap();
    let k = usize::from(chunker.k());
    let chunks = all_chunks(&mut chunker);
    let order: Vec<usize> = (0..k).collect();
    assert_eq!(push_all(&chunks, &order), vec![(9, object)]);
}

#[test]
fn parity_alone_rebuilds() {
    let object = object_of(2368, 4);
    let mut chunker = Chunker::new(10, &object, 206).unwrap();
    let k = usize::from(chunker.k());
    let chunks = all_chunks(&mut chunker);
    let order: Vec<usize> = (k..2 * k).collect();
    assert_eq!(push_all(&chunks, &order), vec![(10, object)]);
}

#[test]
fn emits_exactly_255_then_none() {
    let mut chunker = Chunker::new(1, &object_of(500, 0), 206).unwrap();
    for _ in 0..255 {
        assert!(chunker.next_chunk().is_some());
    }
    assert_eq!(chunker.next_chunk(), None);
    assert_eq!(chunker.next_chunk(), None);
}

#[test]
fn object_too_large() {
    assert_eq!(
        Chunker::new(1, &vec![1; 64 * 206 + 1], 206).err(),
        Some(ChunkError::ObjectTooLarge)
    );
    assert_eq!(
        Chunker::new(1, &vec![1; 16_385], 249).err(),
        Some(ChunkError::ObjectTooLarge)
    );
    assert!(Chunker::new(1, &vec![1; 64 * 206], 206).is_ok());
}

#[test]
fn empty_object() {
    assert_eq!(
        Chunker::new(1, &[], 206).err(),
        Some(ChunkError::ObjectEmpty)
    );
}

#[test]
fn payload_len_bounds() {
    let object = object_of(100, 0);
    for payload in [0, 31, 250, usize::MAX] {
        assert_eq!(
            Chunker::new(1, &object, payload).err(),
            Some(ChunkError::PayloadLenOutOfRange),
            "payload {payload}"
        );
    }
    assert!(Chunker::new(1, &object, 32).is_ok());
    assert!(Chunker::new(1, &object, 249).is_ok());
}

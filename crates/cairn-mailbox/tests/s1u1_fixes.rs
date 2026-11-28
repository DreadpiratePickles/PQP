//! Tests for the fixes of the S1-U1 build review (S1B-10).
#![forbid(unsafe_code)]

use cairn_mailbox::{seal_cell, CellKeys, QueueShape, SealError, CELL_OVERHEAD, MIN_FRAME_LEN};
use cairn_primitives::SecretBytes;

/// S1B-10: the shared constants are the ruling's numbers (R7-C10 item 4 and 8:
/// a frame is 21 to `cell_len - 30` bytes), and the codec agrees with them at
/// both ends.
#[test]
fn the_shared_frame_bounds_are_the_codecs_bounds() {
    assert_eq!(MIN_FRAME_LEN, 21);
    assert_eq!(CELL_OVERHEAD, 30);
    let keys = CellKeys::derive(&SecretBytes::new([7u8; 32])).unwrap();
    let cell_len = 300u16;
    let shape = QueueShape {
        send_id: [1; 16],
        cell_len,
    };
    let longest = usize::from(cell_len) - CELL_OVERHEAD;
    assert!(seal_cell(&keys, &shape, &[0xAB; MIN_FRAME_LEN]).is_ok());
    assert!(seal_cell(&keys, &shape, &vec![0xAB; longest]).is_ok());
    assert_eq!(
        seal_cell(&keys, &shape, &[0xAB; MIN_FRAME_LEN - 1]),
        Err(SealError::FrameLen)
    );
    assert_eq!(
        seal_cell(&keys, &shape, &vec![0xAB; longest + 1]),
        Err(SealError::FrameLen)
    );
}

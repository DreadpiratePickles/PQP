//! The fast link record of specification §12: `length u16 || frame`.

use alloc::vec::Vec;

use crate::error::{CoreError, FailureId};

/// Frames one call of [`split_fast_link`] returns. Not a wire constant: it
/// bounds what one call allocates, whatever the stream holds.
pub const FAST_LINK_BATCH: usize = 16;

/// `length u16 || frame` (§12). An empty frame is refused, as the reader refuses it.
pub fn fast_link_record(frame: &[u8]) -> Result<Vec<u8>, CoreError> {
    if frame.is_empty() {
        return Err(CoreError::Reject(FailureId::M01));
    }
    let len = u16::try_from(frame.len()).map_err(|_| CoreError::BodyTooLong)?;
    let mut out = Vec::with_capacity(2 + frame.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(frame);
    Ok(out)
}

/// The first whole record of `stream`: its frame and the bytes the record
/// occupies. `None` when `stream` holds no whole record yet. Allocates nothing.
pub fn next_fast_link(stream: &[u8]) -> Result<Option<(&[u8], usize)>, CoreError> {
    let Some(header) = stream.get(..2) else {
        return Ok(None);
    };
    let len = usize::from(u16::from_be_bytes([header[0], header[1]]));
    if len == 0 {
        return Err(CoreError::Reject(FailureId::M01));
    }
    Ok(stream.get(2..2 + len).map(|frame| (frame, 2 + len)))
}

/// Whole frames at the start of `stream`, at most [`FAST_LINK_BATCH`] of them,
/// and how many leading bytes they occupy. A trailing partial record, and
/// every record past the batch, is left unconsumed: call again from that offset.
pub fn split_fast_link(stream: &[u8]) -> Result<(Vec<&[u8]>, usize), CoreError> {
    let mut frames = Vec::new();
    let mut at = 0usize;
    while frames.len() < FAST_LINK_BATCH {
        let Some((frame, used)) = next_fast_link(&stream[at..])? else {
            break;
        };
        if frames.is_empty() {
            frames.reserve_exact(FAST_LINK_BATCH);
        }
        frames.push(frame);
        at += used;
    }
    Ok((frames, at))
}

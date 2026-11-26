//! The outbox's plaintext encodings, version `0x01` of the outbox format
//! (U6 design note section 6). The store fixes the record frame (§8); these
//! are the bytes inside it, on a region §8 does not govern (ruling R7-C9
//! item 2). Big-endian, strict: any other length, version, state, reason or
//! carrier bit makes the row unreadable (T10), never a guess.

use alloc::vec::Vec;
use cairn_core::Fingerprint;

use crate::{Carriers, MessageId, NotSentReason};

/// The region marker in the global record's plain settings, followed by
/// [`FORMAT_VERSION`] (design note section 6, "Opening a region").
pub(crate) const MARKER: &[u8] = b"cairn-outbox";
/// Version of the outbox format.
pub(crate) const FORMAT_VERSION: u8 = 0x01;
/// `version 1 | seq 8 | peer 32 | th 32 | carriers 1 | state 1 | reason 1 |
/// not_sent_at 8` (design note section 6).
pub(crate) const HOT_LEN: usize = 84;

/// What an entry's hot record says about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Stored {
    /// State 0: the cold record is the body.
    Queued,
    /// State 1: the cold record is the frames the core released.
    Sealed,
    /// State 2: not sent, the cold record is still the body.
    NotSentBody(NotSentReason),
    /// State 3: not sent after a seal, the cold record is the frames.
    NotSentSealed(NotSentReason),
}

impl Stored {
    /// The cold record holds the body (states 0 and 2).
    pub(crate) fn body_kept(self) -> bool {
        matches!(self, Stored::Queued | Stored::NotSentBody(_))
    }
}

/// The fields of one readable entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Meta {
    pub(crate) seq: u64,
    pub(crate) peer: Fingerprint,
    pub(crate) th: [u8; 32],
    pub(crate) carriers: Carriers,
    pub(crate) stored: Stored,
    /// The `now_ms` of the pump that made the entry not sent; 0 otherwise.
    pub(crate) not_sent_at: u64,
}

/// The global record's plain settings of an outbox region.
pub(crate) fn settings() -> Vec<u8> {
    let mut out = Vec::with_capacity(MARKER.len() + 1);
    out.extend_from_slice(MARKER);
    out.push(FORMAT_VERSION);
    out
}

/// The store row's fingerprint field: the id, then 16 zero bytes.
pub(crate) fn row_fingerprint(id: &MessageId) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[..16].copy_from_slice(&id.0);
    out
}

/// The id a row's fingerprint field carries, and whether the field has the
/// outbox's form (16 zero bytes after the id).
pub(crate) fn row_id(fingerprint: &[u8; 32]) -> (MessageId, bool) {
    let mut id = [0u8; 16];
    id.copy_from_slice(&fingerprint[..16]);
    let well_formed = fingerprint[16..].iter().all(|byte| *byte == 0);
    (MessageId(id), well_formed)
}

fn reason_code(reason: NotSentReason) -> u8 {
    match reason {
        NotSentReason::NoSession => 1,
        NotSentReason::Replaced => 2,
        NotSentReason::Halted => 3,
        NotSentReason::EpochLimit => 4,
        NotSentReason::TooLong => 5,
        // Never stored: an unreadable row is one whose record did not read.
        NotSentReason::Unreadable => 0,
    }
}

fn reason_of(code: u8) -> Option<NotSentReason> {
    match code {
        1 => Some(NotSentReason::NoSession),
        2 => Some(NotSentReason::Replaced),
        3 => Some(NotSentReason::Halted),
        4 => Some(NotSentReason::EpochLimit),
        5 => Some(NotSentReason::TooLong),
        _ => None,
    }
}

/// The hot record of `meta`.
pub(crate) fn encode_hot(meta: &Meta) -> [u8; HOT_LEN] {
    let (state, reason) = match meta.stored {
        Stored::Queued => (0u8, 0u8),
        Stored::Sealed => (1, 0),
        Stored::NotSentBody(reason) => (2, reason_code(reason)),
        Stored::NotSentSealed(reason) => (3, reason_code(reason)),
    };
    let mut out = [0u8; HOT_LEN];
    out[0] = FORMAT_VERSION;
    out[1..9].copy_from_slice(&meta.seq.to_be_bytes());
    out[9..41].copy_from_slice(&meta.peer);
    out[41..73].copy_from_slice(&meta.th);
    out[73] = meta.carriers.bits();
    out[74] = state;
    out[75] = reason;
    out[76..84].copy_from_slice(&meta.not_sent_at.to_be_bytes());
    out
}

/// A hot record of version `0x01` with a state and reason that belong
/// together and the one defined carrier bit; `None` for anything else.
pub(crate) fn decode_hot(bytes: &[u8]) -> Option<Meta> {
    if bytes.len() != HOT_LEN || bytes[0] != FORMAT_VERSION {
        return None;
    }
    let seq = u64::from_be_bytes(bytes[1..9].try_into().ok()?);
    let peer: [u8; 32] = bytes[9..41].try_into().ok()?;
    let th: [u8; 32] = bytes[41..73].try_into().ok()?;
    let carriers = Carriers::from_bits(bytes[73]);
    if carriers != Carriers::MESH {
        return None;
    }
    let not_sent_at = u64::from_be_bytes(bytes[76..84].try_into().ok()?);
    let stored = match (bytes[74], bytes[75]) {
        (0, 0) => Stored::Queued,
        (1, 0) => Stored::Sealed,
        (2, code) => Stored::NotSentBody(reason_of(code)?),
        (3, code) => Stored::NotSentSealed(reason_of(code)?),
        _ => return None,
    };
    if matches!(stored, Stored::Queued | Stored::Sealed) && not_sent_at != 0 {
        return None;
    }
    Some(Meta {
        seq,
        peer,
        th,
        carriers,
        stored,
        not_sent_at,
    })
}

/// The cold record of a sealed entry: `count u8 (1 or more)`, then per frame
/// `len u16 | frame`. `None` when there is no frame, more than 255, or a
/// frame that is empty or longer than a `u16`.
pub(crate) fn encode_frames(frames: &[&[u8]]) -> Option<Vec<u8>> {
    let count = u8::try_from(frames.len())
        .ok()
        .filter(|count| *count >= 1)?;
    let mut total: usize = 1;
    for frame in frames {
        if frame.is_empty() {
            return None;
        }
        u16::try_from(frame.len()).ok()?;
        total = total.checked_add(2)?.checked_add(frame.len())?;
    }
    // One allocation at the final size.
    let mut out = Vec::with_capacity(total);
    out.push(count);
    for frame in frames {
        let len = u16::try_from(frame.len()).ok()?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(frame);
    }
    Some(out)
}

/// The frames of a sealed entry's cold record, in order; `None` unless the
/// bytes are exactly `count` well-formed frames.
pub(crate) fn decode_frames(bytes: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (&count, mut rest) = bytes.split_first()?;
    if count == 0 {
        return None;
    }
    let mut frames = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let len_bytes: [u8; 2] = rest.get(..2)?.try_into().ok()?;
        let len = usize::from(u16::from_be_bytes(len_bytes));
        if len == 0 {
            return None;
        }
        let frame = rest.get(2..2 + len)?;
        frames.push(frame.to_vec());
        rest = &rest[2 + len..];
    }
    rest.is_empty().then_some(frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn meta(stored: Stored, not_sent_at: u64) -> Meta {
        Meta {
            seq: 0x0102_0304_0506_0708,
            peer: [0x11; 32],
            th: [0x22; 32],
            carriers: Carriers::MESH,
            stored,
            not_sent_at,
        }
    }

    #[test]
    fn hot_records_round_trip_and_refuse_every_other_form() {
        for stored in [
            Stored::Queued,
            Stored::Sealed,
            Stored::NotSentBody(NotSentReason::Replaced),
            Stored::NotSentSealed(NotSentReason::TooLong),
        ] {
            let at = match stored {
                Stored::Queued | Stored::Sealed => 0,
                _ => 7,
            };
            let m = meta(stored, at);
            let bytes = encode_hot(&m);
            assert_eq!(decode_hot(&bytes), Some(m));
            assert_eq!(decode_hot(&bytes[..HOT_LEN - 1]), None, "short");
            let mut longer = bytes.to_vec();
            longer.push(0);
            assert_eq!(decode_hot(&longer), None, "long");
            let mut other = bytes;
            other[0] = 0x02;
            assert_eq!(decode_hot(&other), None, "version");
            let mut other = bytes;
            other[73] = 0x03;
            assert_eq!(decode_hot(&other), None, "carrier bits");
            let mut other = bytes;
            other[74] = 4;
            assert_eq!(decode_hot(&other), None, "state");
        }
        let mut bytes = encode_hot(&meta(Stored::Queued, 0));
        bytes[75] = 1;
        assert_eq!(decode_hot(&bytes), None, "a reason on a queued entry");
        let mut bytes = encode_hot(&meta(Stored::NotSentBody(NotSentReason::Halted), 5));
        bytes[75] = 0;
        assert_eq!(decode_hot(&bytes), None, "a not-sent entry with no reason");
        bytes[75] = 6;
        assert_eq!(decode_hot(&bytes), None, "an unknown reason");
        let mut bytes = encode_hot(&meta(Stored::Sealed, 0));
        bytes[83] = 1;
        assert_eq!(decode_hot(&bytes), None, "a time on a sealed entry");
    }

    #[test]
    fn frame_records_round_trip_and_refuse_every_other_form() {
        let frames = vec![vec![5u8; 30], vec![1u8; 200]];
        let slices: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
        let bytes = encode_frames(&slices).unwrap();
        assert_eq!(bytes.len(), 1 + 2 + 30 + 2 + 200);
        assert_eq!(decode_frames(&bytes), Some(frames));
        assert_eq!(encode_frames(&[]), None);
        assert_eq!(encode_frames(&[&[]]), None);
        assert_eq!(decode_frames(&[]), None);
        assert_eq!(decode_frames(&[0]), None);
        assert_eq!(decode_frames(&bytes[..bytes.len() - 1]), None, "short");
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(decode_frames(&longer), None, "trailing bytes");
        assert_eq!(decode_frames(&[1, 0, 0]), None, "an empty frame");
    }

    #[test]
    fn the_row_fingerprint_carries_the_id_and_zeros() {
        let id = MessageId([0xab; 16]);
        let fp = row_fingerprint(&id);
        assert_eq!(row_id(&fp), (id, true));
        let mut other = fp;
        other[31] = 1;
        assert_eq!(row_id(&other), (id, false));
        assert_eq!(settings(), b"cairn-outbox\x01".to_vec());
    }
}

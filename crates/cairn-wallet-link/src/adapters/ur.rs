//! QR/UR adapter (slice S7b): a Cairn frame or ferry body as a sequence of
//! Uniform Resource strings for animated QR codes, and back.
//!
//! Follows BCR-2020-005 (UR), BCR-2020-012 (bytewords) and BCR-2024-001
//! (multipart, fountain code). No crate is used: the only Rust UR crate (`ur`)
//! needs `bitcoin_hashes` (CC0-1.0), which the licence gate refuses. The word
//! list, CRC table and test vectors are extracted from the sources by
//! `scripts/extract_ur_vectors.py`.
//!
//! A payload is wrapped as a CBOR byte string and carried as
//! `ur:<type>/<bytewords>` (one part) or `ur:<type>/<n>-<m>/<bytewords>`
//! (several). Types: [`TYPE_FRAME`] for a whole Cairn frame, [`TYPE_PIECE`]
//! for a ferry body. The `bytes` type is for UR tests only (BCR-2020-005), so
//! these two are this crate's own, unregistered, names.
//!
//! Every malformed input is a [`UrError`], never a panic. Bounds: a payload is
//! at most [`MAX_PAYLOAD`] bytes, a part string at most [`MAX_PART_CHARS`]
//! characters (checked first), and a decoder holds at most
//! [`MAX_DECODER_BYTES`] (the unit test `memory_bound_holds` and the fuzz
//! tests check it).

use alloc::string::String;
use alloc::vec::Vec;

pub mod bytewords;
mod cbor;
pub mod fountain;
mod tables;

use fountain::{FountainDecoder, FountainEncoder, Part, DEFAULT_MIN_FRAGMENT_LEN};

/// UR type for a whole Cairn frame.
pub const TYPE_FRAME: &str = "cairn-frame";
/// UR type for a ferry body (one `Node::send` body).
pub const TYPE_PIECE: &str = "cairn-piece";

/// Largest payload (frame or piece) the adapter carries. Cairn frames are at
/// most 465 bytes on the profiles that carry them over a radio; this leaves
/// room for the 65535-byte test profile's smaller uses and stays far under a
/// QR code's capacity per part.
pub const MAX_PAYLOAD: usize = 8192;
/// The CBOR-wrapped payload: the fountain code's message.
pub const MAX_MESSAGE: usize = MAX_PAYLOAD + 9;
/// Longest UR type accepted.
pub const MAX_TYPE_LEN: usize = 32;
/// Longest part string accepted by the decoder, in characters: `ur:`, the
/// type, `/`, a sequence `nnnnnnnnnn-nnnnnnnnnn/` and the bytewords of the
/// largest part (message, array header and four integers, two letters a byte
/// and the checksum).
pub const MAX_PART_CHARS: usize = 3 + MAX_TYPE_LEN + 1 + 22 + 2 * (MAX_MESSAGE + 32 + 4);
/// What a decoder may hold, by construction (see [`fountain`]).
pub const MAX_DECODER_BYTES: usize = 256 * 1024;

/// Why a UR operation failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UrError {
    /// Not `ur:<type>/...`, or a malformed sequence component.
    Syntax,
    /// The UR type differs from the one expected, or is not `[A-Za-z0-9-]+`.
    Type,
    /// Not valid minimal bytewords (letters, word, length or CRC).
    Bytewords,
    /// Not the CBOR this adapter reads.
    Cbor,
    /// Over a size limit.
    TooLong,
    /// A part's fields cannot belong to any message within the limits.
    BadPart,
    /// A part from a different sequence than the one in progress.
    Mismatch,
    /// The reassembled message failed its CRC-32.
    Checksum,
    /// The sequence's `n-m` disagrees with the part inside.
    Seq,
    /// Fountain-code parameters out of range.
    Fountain,
    /// Empty payload.
    Empty,
}

fn check_type(t: &str) -> Result<(), UrError> {
    if t.is_empty() || t.len() > MAX_TYPE_LEN {
        return Err(UrError::Type);
    }
    if t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        Ok(())
    } else {
        Err(UrError::Type)
    }
}

/// Encodes one payload as UR parts: fixed-rate parts first, then rateless
/// parts for as long as the caller asks.
pub struct UrEncoder {
    ur_type: String,
    fountain: FountainEncoder,
}

impl UrEncoder {
    /// `max_fragment_len` is the most message bytes in one part; a part's
    /// string is about `2 * max_fragment_len + 40` characters.
    ///
    /// # Errors
    /// [`UrError::Type`], [`UrError::Empty`], [`UrError::TooLong`] over
    /// [`MAX_PAYLOAD`], [`UrError::Fountain`] for a fragment length that
    /// cannot partition the message.
    pub fn new(ur_type: &str, payload: &[u8], max_fragment_len: usize) -> Result<Self, UrError> {
        check_type(ur_type)?;
        if payload.is_empty() {
            return Err(UrError::Empty);
        }
        if payload.len() > MAX_PAYLOAD {
            return Err(UrError::TooLong);
        }
        let message = cbor::wrap_payload(payload);
        Ok(UrEncoder {
            ur_type: ur_type.into(),
            fountain: FountainEncoder::new(
                &message,
                max_fragment_len,
                0,
                DEFAULT_MIN_FRAGMENT_LEN,
                MAX_MESSAGE,
            )?,
        })
    }

    /// Number of parts that carry the message once (`seqLen`).
    #[must_use]
    pub fn seq_len(&self) -> usize {
        self.fountain.seq_len()
    }

    /// True if one part carries the whole payload.
    #[must_use]
    pub fn is_single_part(&self) -> bool {
        self.fountain.is_single_part()
    }

    /// The next part string (lowercase, canonical). A single-part payload
    /// always yields the same single-part string.
    ///
    /// # Errors
    /// [`UrError::Fountain`] after 2^32 parts.
    pub fn next_part(&mut self) -> Result<String, UrError> {
        let part = if self.is_single_part() {
            // A single-part UR is the whole message; never advance.
            self.fountain.clone().next_part()?
        } else {
            self.fountain.next_part()?
        };
        let mut s = String::from("ur:");
        s.push_str(&self.ur_type);
        s.push('/');
        if self.is_single_part() {
            let end = part.message_len as usize;
            s.push_str(&bytewords::encode(
                &part.data[..end],
                bytewords::Style::Minimal,
            ));
        } else {
            s.push_str(&alloc::format!("{}-{}/", part.seq_num, part.seq_len));
            s.push_str(&bytewords::encode(
                &part.to_cbor(),
                bytewords::Style::Minimal,
            ));
        }
        Ok(s)
    }

    /// The `seq_len` fixed-rate parts, in order.
    ///
    /// # Errors
    /// As [`UrEncoder::next_part`].
    pub fn fixed_parts(&mut self) -> Result<Vec<String>, UrError> {
        let n = if self.is_single_part() {
            1
        } else {
            self.seq_len()
        };
        (0..n).map(|_| self.next_part()).collect()
    }
}

/// QR alphanumeric mode wants capitals; UR is case-agnostic (BCR-2020-005).
#[must_use]
pub fn to_qr_text(part: &str) -> String {
    part.to_ascii_uppercase()
}

/// Progress of a [`UrDecoder`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Progress {
    /// More parts are needed: fragments received of expected.
    Pending { received: usize, expected: usize },
    /// The payload is complete. The decoder is empty again.
    Done(Vec<u8>),
}

/// Decodes parts of one UR type into payloads, one at a time.
pub struct UrDecoder {
    ur_type: String,
    fountain: FountainDecoder,
}

impl UrDecoder {
    /// Accepts only `expected_type` (compared case-insensitively).
    ///
    /// # Errors
    /// [`UrError::Type`] if `expected_type` is not a valid UR type.
    pub fn new(expected_type: &str) -> Result<Self, UrError> {
        check_type(expected_type)?;
        Ok(UrDecoder {
            ur_type: expected_type.to_ascii_lowercase(),
            fountain: FountainDecoder::new(MAX_MESSAGE),
        })
    }

    /// Forget a half-received payload.
    pub fn reset(&mut self) {
        self.fountain.reset();
    }

    /// Bytes currently held.
    #[must_use]
    pub fn memory_used(&self) -> usize {
        self.fountain.memory_used()
    }

    /// Offer one scanned part string. A part that is refused changes nothing.
    ///
    /// # Errors
    /// A [`UrError`] naming what is wrong with the string.
    pub fn receive(&mut self, part: &str) -> Result<Progress, UrError> {
        if part.len() > MAX_PART_CHARS {
            return Err(UrError::TooLong);
        }
        let part = part.trim();
        let rest = strip_prefix_ci(part, "ur:").ok_or(UrError::Syntax)?;
        let mut comps = rest.split('/');
        let ty = comps.next().ok_or(UrError::Syntax)?;
        check_type(ty)?;
        if !ty.eq_ignore_ascii_case(&self.ur_type) {
            return Err(UrError::Type);
        }
        let first = comps.next().ok_or(UrError::Syntax)?;
        let second = comps.next();
        if comps.next().is_some() {
            return Err(UrError::Syntax);
        }
        match second {
            None => {
                let message = bytewords::decode_minimal(first, MAX_MESSAGE)?;
                let payload = cbor::unwrap_payload(&message)?;
                if payload.is_empty() {
                    return Err(UrError::Empty);
                }
                if payload.len() > MAX_PAYLOAD {
                    return Err(UrError::TooLong);
                }
                self.fountain.reset();
                Ok(Progress::Done(payload.to_vec()))
            }
            Some(body) => {
                let (n, m) = parse_seq(first)?;
                let bytes = bytewords::decode_minimal(body, MAX_MESSAGE + 32)?;
                let part = Part::from_cbor(&bytes)?;
                if part.seq_num != n || part.seq_len != m {
                    return Err(UrError::Seq);
                }
                match self.fountain.receive(&part)? {
                    None => {
                        let (received, expected) = self.fountain.progress().unwrap_or((0, 0));
                        Ok(Progress::Pending { received, expected })
                    }
                    Some(message) => {
                        let payload = cbor::unwrap_payload(&message)?;
                        if payload.is_empty() {
                            return Err(UrError::Empty);
                        }
                        if payload.len() > MAX_PAYLOAD {
                            return Err(UrError::TooLong);
                        }
                        Ok(Progress::Done(payload.to_vec()))
                    }
                }
            }
        }
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        s.get(prefix.len()..)
    } else {
        None
    }
}

/// `<seqNum>-<seqLen>`: two decimal numbers of at most ten digits, no sign.
fn parse_seq(s: &str) -> Result<(u32, u32), UrError> {
    let (a, b) = s.split_once('-').ok_or(UrError::Syntax)?;
    let num = |t: &str| -> Result<u32, UrError> {
        if t.is_empty() || t.len() > 10 || !t.bytes().all(|c| c.is_ascii_digit()) {
            return Err(UrError::Syntax);
        }
        t.parse::<u32>().map_err(|_| UrError::Syntax)
    };
    Ok((num(a)?, num(b)?))
}

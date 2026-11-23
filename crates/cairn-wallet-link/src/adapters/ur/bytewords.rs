//! Bytewords (BCR-2020-012) and the CRC-32 it and the fountain code use.
//!
//! Encoding is `body | crc32(body)` (four bytes, big-endian), one word per
//! byte. The word list and the CRC table are generated from the primary
//! sources (`tables.rs`). UR uses the minimal style (first and last letter of
//! each word); the standard and URI styles are encoded here for the BCR's
//! vectors and for display. Decoding is minimal-style only, and is strict:
//! odd length, a pair that names no word, a short body or a bad checksum is an
//! error.

use alloc::string::String;
use alloc::vec::Vec;

use super::tables::{CRC32_TABLE, WORDS};
use super::UrError;

/// CRC-32 as the [MS-ABS] 5.1 pseudo-code computes it (initial and final XOR
/// value 0xFFFFFFFF, from that text).
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc = CRC32_TABLE[usize::from((crc & 0xFF) as u8 ^ b)] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// The three styles of BCR-2020-012.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// Full words separated by spaces.
    Standard,
    /// Full words separated by hyphens.
    Uri,
    /// First and last letter of each word, no separator.
    Minimal,
}

/// `data` with its CRC-32 appended, as Bytewords in `style`.
#[must_use]
pub fn encode(data: &[u8], style: Style) -> String {
    let crc = crc32(data).to_be_bytes();
    let mut out = String::with_capacity((data.len() + 4) * 5);
    for (n, &b) in data.iter().chain(crc.iter()).enumerate() {
        let w = WORDS[usize::from(b)];
        match style {
            Style::Standard => {
                if n > 0 {
                    out.push(' ');
                }
                out.push_str(w);
            }
            Style::Uri => {
                if n > 0 {
                    out.push('-');
                }
                out.push_str(w);
            }
            Style::Minimal => {
                let bytes = w.as_bytes();
                out.push(char::from(bytes[0]));
                out.push(char::from(bytes[3]));
            }
        }
    }
    out
}

/// Index of the word with first letter `a` and last letter `z`, for all
/// lowercase letter pairs. Built from the word list on each call (676 slots).
fn pair_table() -> [Option<u8>; 26 * 26] {
    let mut t = [None; 26 * 26];
    for (value, w) in WORDS.iter().enumerate() {
        let b = w.as_bytes();
        let slot = usize::from(b[0] - b'a') * 26 + usize::from(b[3] - b'a');
        // The word list's first and last letters are unique (BCR-2020-012);
        // the unit test `pairs_are_unique` keeps that true.
        t[slot] = Some(value as u8);
    }
    t
}

/// Decode minimal-style Bytewords (case-insensitive) into the body, checking
/// the CRC-32. At most `max_body` bytes of body; longer input is refused
/// before anything is allocated.
///
/// # Errors
/// [`UrError::Bytewords`] for any malformed input, [`UrError::TooLong`] over
/// the limit.
pub fn decode_minimal(s: &str, max_body: usize) -> Result<Vec<u8>, UrError> {
    let bytes = s.as_bytes();
    if !bytes.len().is_multiple_of(2) || bytes.len() < 10 {
        return Err(UrError::Bytewords);
    }
    if bytes.len() / 2 > max_body.saturating_add(4) {
        return Err(UrError::TooLong);
    }
    let table = pair_table();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for c in bytes.as_chunks::<2>().0 {
        let (a, z) = (c[0].to_ascii_lowercase(), c[1].to_ascii_lowercase());
        if !a.is_ascii_lowercase() || !z.is_ascii_lowercase() {
            return Err(UrError::Bytewords);
        }
        let slot = usize::from(a - b'a') * 26 + usize::from(z - b'a');
        out.push(table[slot].ok_or(UrError::Bytewords)?);
    }
    let split = out.len() - 4;
    let (body, check) = out.split_at(split);
    if crc32(body).to_be_bytes() != check {
        return Err(UrError::Bytewords);
    }
    out.truncate(split);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_are_unique() {
        let mut seen = [false; 26 * 26];
        for w in WORDS {
            let b = w.as_bytes();
            let slot = usize::from(b[0] - b'a') * 26 + usize::from(b[3] - b'a');
            assert!(!seen[slot], "{w}");
            seen[slot] = true;
        }
    }

    #[test]
    fn roundtrip_every_byte() {
        let data: Vec<u8> = (0..=255).collect();
        let s = encode(&data, Style::Minimal);
        assert_eq!(decode_minimal(&s, 1000).unwrap(), data);
        assert_eq!(decode_minimal(&s.to_uppercase(), 1000).unwrap(), data);
    }
}

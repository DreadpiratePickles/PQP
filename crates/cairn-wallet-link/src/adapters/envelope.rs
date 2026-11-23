//! USB-serial and BLE-GATT byte-pipe framing (slice S7b). Framing only: no
//! device I/O. Both carriers are byte pipes with no message boundaries the
//! link layer can be trusted to keep (a BLE write is split by the MTU, a
//! serial read returns whatever arrived), so one frame or ferry body is sent
//! as an envelope:
//!
//! ```text
//! length u16 big-endian | payload (length bytes)
//! ```
//!
//! `length` is 1 to [`MAX_ENVELOPE`]. There is no checksum: the Cairn frame
//! inside is authenticated, and USB and BLE checksum their own links. Strict,
//! fail closed: a zero or oversize length, a short envelope or bytes after it
//! are errors; the stream decoder, once it has seen a bad length, refuses
//! everything until [`StreamDecoder::reset`], because a byte stream cannot be
//! re-synchronised safely. Memory is bounded by [`MAX_ENVELOPE`] + 2 per
//! decoder.

use alloc::vec::Vec;

/// Largest payload one envelope carries.
pub const MAX_ENVELOPE: usize = 8192;
/// Bytes of length prefix.
pub const PREFIX: usize = 2;

/// Why an envelope was refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvelopeError {
    /// Payload (on encode) or length field (on decode) is zero.
    Empty,
    /// Over [`MAX_ENVELOPE`].
    Oversize,
    /// Fewer bytes than the length field promises (or than a prefix).
    Truncated,
    /// Bytes after the envelope.
    Trailing,
    /// The stream decoder saw a bad length earlier and is closed.
    Poisoned,
}

/// `payload` as one envelope.
///
/// # Errors
/// [`EnvelopeError::Empty`], [`EnvelopeError::Oversize`].
pub fn encode(payload: &[u8]) -> Result<Vec<u8>, EnvelopeError> {
    if payload.is_empty() {
        return Err(EnvelopeError::Empty);
    }
    if payload.len() > MAX_ENVELOPE {
        return Err(EnvelopeError::Oversize);
    }
    let mut out = Vec::with_capacity(PREFIX + payload.len());
    out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

fn length(prefix: [u8; 2]) -> Result<usize, EnvelopeError> {
    let n = usize::from(u16::from_be_bytes(prefix));
    if n == 0 {
        Err(EnvelopeError::Empty)
    } else if n > MAX_ENVELOPE {
        Err(EnvelopeError::Oversize)
    } else {
        Ok(n)
    }
}

/// The payload of `bytes`, which must be exactly one envelope.
///
/// # Errors
/// Any [`EnvelopeError`] but `Poisoned`.
pub fn decode(bytes: &[u8]) -> Result<&[u8], EnvelopeError> {
    let [a, b, rest @ ..] = bytes else {
        return Err(EnvelopeError::Truncated);
    };
    let n = length([*a, *b])?;
    if rest.len() < n {
        return Err(EnvelopeError::Truncated);
    }
    if rest.len() > n {
        return Err(EnvelopeError::Trailing);
    }
    Ok(rest)
}

/// Reassembles envelopes from a byte stream delivered in arbitrary chunks.
#[derive(Default)]
pub struct StreamDecoder {
    buf: Vec<u8>,
    poisoned: bool,
}

impl StreamDecoder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Bytes buffered (a partial envelope).
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Forget a partial envelope and reopen a closed decoder (after the link
    /// was reset).
    pub fn reset(&mut self) {
        self.buf.clear();
        self.poisoned = false;
    }

    /// Feed a chunk; returns the payloads completed by it, in order. On an
    /// error nothing from this chunk is returned and the decoder is closed.
    ///
    /// # Errors
    /// [`EnvelopeError::Empty`] or [`EnvelopeError::Oversize`] for a bad
    /// length field, [`EnvelopeError::Poisoned`] after one.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<Vec<u8>>, EnvelopeError> {
        if self.poisoned {
            return Err(EnvelopeError::Poisoned);
        }
        let mut done = Vec::new();
        let mut input = chunk;
        loop {
            // Complete the prefix, then the payload, taking only what is needed
            // so the buffer never exceeds one envelope.
            let want = if self.buf.len() < PREFIX {
                PREFIX - self.buf.len()
            } else {
                match length([self.buf[0], self.buf[1]]) {
                    Ok(n) => PREFIX + n - self.buf.len(),
                    Err(e) => {
                        self.buf.clear();
                        self.poisoned = true;
                        return Err(e);
                    }
                }
            };
            if input.is_empty() {
                break;
            }
            let take = want.min(input.len());
            self.buf.extend_from_slice(&input[..take]);
            input = &input[take..];
            if self.buf.len() >= PREFIX {
                match length([self.buf[0], self.buf[1]]) {
                    Ok(n) if self.buf.len() == PREFIX + n => {
                        done.push(self.buf[PREFIX..].to_vec());
                        self.buf.clear();
                    }
                    Ok(_) => {}
                    Err(e) => {
                        self.buf.clear();
                        self.poisoned = true;
                        return Err(e);
                    }
                }
            }
        }
        Ok(done)
    }

    /// The stream ended: an error if an envelope is half received.
    ///
    /// # Errors
    /// [`EnvelopeError::Truncated`].
    pub fn finish(&self) -> Result<(), EnvelopeError> {
        if self.buf.is_empty() {
            Ok(())
        } else {
            Err(EnvelopeError::Truncated)
        }
    }
}

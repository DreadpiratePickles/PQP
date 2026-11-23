//! The two CBOR shapes UR needs, nothing more: an unsigned integer, a byte
//! string, and the five-element array of a multipart part. Encoding is the
//! shortest form (dCBOR). Decoding is strict: a longer-than-necessary integer
//! or length, an indefinite length, another type, a wrong array size or a
//! trailing byte is an error.

use alloc::vec::Vec;

use super::UrError;

const MAJOR_UINT: u8 = 0;
const MAJOR_BYTES: u8 = 2;
const MAJOR_ARRAY: u8 = 4;

fn head(out: &mut Vec<u8>, major: u8, arg: u64) {
    let m = major << 5;
    if arg < 24 {
        out.push(m | arg as u8);
    } else if let Ok(v) = u8::try_from(arg) {
        out.extend_from_slice(&[m | 24, v]);
    } else if let Ok(v) = u16::try_from(arg) {
        out.push(m | 25);
        out.extend_from_slice(&v.to_be_bytes());
    } else if let Ok(v) = u32::try_from(arg) {
        out.push(m | 26);
        out.extend_from_slice(&v.to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

pub fn put_uint(out: &mut Vec<u8>, v: u64) {
    head(out, MAJOR_UINT, v);
}

pub fn put_bytes(out: &mut Vec<u8>, data: &[u8]) {
    head(out, MAJOR_BYTES, data.len() as u64);
    out.extend_from_slice(data);
}

pub fn put_array_len(out: &mut Vec<u8>, n: u64) {
    head(out, MAJOR_ARRAY, n);
}

/// A cursor over the input.
pub struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    #[must_use]
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], UrError> {
        if self.buf.len() < n {
            return Err(UrError::Cbor);
        }
        let (a, b) = self.buf.split_at(n);
        self.buf = b;
        Ok(a)
    }

    fn head(&mut self) -> Result<(u8, u64), UrError> {
        let first = self.take(1)?[0];
        let (major, info) = (first >> 5, first & 0x1F);
        let (arg, min) = match info {
            0..=23 => (u64::from(info), 0),
            24 => (u64::from(self.take(1)?[0]), 24),
            25 => {
                let b = self.take(2)?;
                (u64::from(u16::from_be_bytes([b[0], b[1]])), 0x100)
            }
            26 => {
                let b = self.take(4)?;
                (
                    u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])),
                    0x1_0000,
                )
            }
            27 => {
                let b = self.take(8)?;
                let mut a = [0u8; 8];
                a.copy_from_slice(b);
                (u64::from_be_bytes(a), 0x1_0000_0000)
            }
            _ => return Err(UrError::Cbor),
        };
        if arg < min {
            return Err(UrError::Cbor);
        }
        Ok((major, arg))
    }

    pub fn uint(&mut self) -> Result<u64, UrError> {
        match self.head()? {
            (MAJOR_UINT, v) => Ok(v),
            _ => Err(UrError::Cbor),
        }
    }

    pub fn bytes(&mut self) -> Result<&'a [u8], UrError> {
        match self.head()? {
            (MAJOR_BYTES, n) => self.take(usize::try_from(n).map_err(|_| UrError::Cbor)?),
            _ => Err(UrError::Cbor),
        }
    }

    pub fn array_len(&mut self) -> Result<u64, UrError> {
        match self.head()? {
            (MAJOR_ARRAY, n) => Ok(n),
            _ => Err(UrError::Cbor),
        }
    }

    pub fn finish(&self) -> Result<(), UrError> {
        if self.buf.is_empty() {
            Ok(())
        } else {
            Err(UrError::Cbor)
        }
    }
}

/// The CBOR byte string that wraps a UR payload.
#[must_use]
pub fn wrap_payload(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 9);
    put_bytes(&mut out, payload);
    out
}

/// The payload of a CBOR byte string that is the whole input.
pub fn unwrap_payload(message: &[u8]) -> Result<&[u8], UrError> {
    let mut r = Reader::new(message);
    let b = r.bytes()?;
    r.finish()?;
    Ok(b)
}

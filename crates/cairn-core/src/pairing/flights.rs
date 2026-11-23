//! The four pairing flights and the pairing-link record (specification §6.2).
//!
//! A flight is recognised only by its type byte together with its exact length. The
//! [`FlightReader`] reads the 4-byte length of a record first and rejects any length
//! other than the size of the flight the machine expects next, before it reads or
//! buffers a byte of the flight; it never holds more than that size, however the stream
//! is split.

use alloc::vec::Vec;
use cairn_primitives::{frodo1344, mlkem1024, xwing};
use zeroize::Zeroize;

use crate::cert::CERT_LEN;

/// Flight types, spec line 247 ("flight types 0x11 to 0x14") and lines 264, 278, 293, 304.
pub const FLIGHT1_TYPE: u8 = 0x11;
pub const FLIGHT2_TYPE: u8 = 0x12;
pub const FLIGHT3_TYPE: u8 = 0x13;
pub const FLIGHT4_TYPE: u8 = 0x14;

/// Flight totals, spec lines 272, 287, 298 and 307 (and line 247).
pub const FLIGHT1_LEN: usize = 30993;
pub const FLIGHT2_LEN: usize = 32224;
pub const FLIGHT3_LEN: usize = 1185;
pub const FLIGHT4_LEN: usize = 33;

/// Length field of the pairing link record, spec line 254 ("u32 length").
pub const LINK_HEADER_LEN: usize = 4;

const F32: usize = 32;
/// `flight3_head`: flight 3 without `conf_I` (spec line 314).
pub const FLIGHT3_HEAD_LEN: usize = FLIGHT3_LEN - F32;

// Field sizes come from the pinned wrappers; the totals are the specification's.
const _: () = assert!(
    FLIGHT1_LEN == 1 + 1 + CERT_LEN + xwing::PK_LEN + mlkem1024::PK_LEN + frodo1344::PK_LEN + F32
);
const _: () = assert!(
    FLIGHT2_LEN
        == 1 + CERT_LEN
            + xwing::CT_LEN
            + xwing::CT_LEN
            + mlkem1024::CT_LEN
            + frodo1344::CT_LEN
            + F32
            + F32
);
const _: () = assert!(FLIGHT3_LEN == 1 + xwing::CT_LEN + F32 + F32);
const _: () = assert!(FLIGHT4_LEN == 1 + F32);

/// Which flight a byte string is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlightKind {
    F1,
    F2,
    F3,
    F4,
}

/// The flight `bytes` is, by type byte and exact length; `None` (the event BAD) for
/// anything else.
#[must_use]
pub fn classify(bytes: &[u8]) -> Option<FlightKind> {
    match (bytes.first().copied(), bytes.len()) {
        (Some(FLIGHT1_TYPE), FLIGHT1_LEN) => Some(FlightKind::F1),
        (Some(FLIGHT2_TYPE), FLIGHT2_LEN) => Some(FlightKind::F2),
        (Some(FLIGHT3_TYPE), FLIGHT3_LEN) => Some(FlightKind::F3),
        (Some(FLIGHT4_TYPE), FLIGHT4_LEN) => Some(FlightKind::F4),
        _ => None,
    }
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> Option<&'a [u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(head)
    }
    fn slice(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }
}

/// Flight 1, I to R (spec lines 260 to 272).
#[derive(Clone, Copy, Debug)]
pub struct Flight1<'a> {
    /// The mode byte as sent; the receiver compares it with its own mode.
    pub mode: u8,
    pub cert: &'a [u8],
    pub epk_xw: &'a [u8; xwing::PK_LEN],
    pub epk_1024: &'a [u8; mlkem1024::PK_LEN],
    pub epk_frodo: &'a [u8],
    pub sas_commit: &'a [u8; F32],
}

/// Flight 2, R to I (spec lines 274 to 287).
#[derive(Clone, Copy, Debug)]
pub struct Flight2<'a> {
    pub cert: &'a [u8],
    pub ct_s_i: &'a [u8; xwing::CT_LEN],
    pub ct_ee: &'a [u8; xwing::CT_LEN],
    pub ct_1024: &'a [u8; mlkem1024::CT_LEN],
    pub ct_frodo: &'a [u8],
    pub rk0_r: &'a [u8; F32],
    pub n_r: &'a [u8; F32],
}

/// Flight 3, I to R (spec lines 289 to 298).
#[derive(Clone, Copy, Debug)]
pub struct Flight3<'a> {
    /// `flight_type || ct_s_R || n_I`, the transcript's `flight3_head`.
    pub head: &'a [u8],
    pub ct_s_r: &'a [u8; xwing::CT_LEN],
    pub n_i: &'a [u8; F32],
    pub conf_i: &'a [u8; F32],
}

/// Flight 4, R to I (spec lines 300 to 307).
#[derive(Clone, Copy, Debug)]
pub struct Flight4<'a> {
    pub conf_r: &'a [u8; F32],
}

/// Splits flight 1, or `None` if `bytes` is not flight 1.
#[must_use]
pub fn parse_flight1(bytes: &[u8]) -> Option<Flight1<'_>> {
    if classify(bytes)? != FlightKind::F1 {
        return None;
    }
    let mut f = Fields(bytes.get(1..)?);
    Some(Flight1 {
        mode: f.take::<1>()?[0],
        cert: f.slice(CERT_LEN)?,
        epk_xw: f.take()?,
        epk_1024: f.take()?,
        epk_frodo: f.slice(frodo1344::PK_LEN)?,
        sas_commit: f.take()?,
    })
}

/// Splits flight 2, or `None` if `bytes` is not flight 2.
#[must_use]
pub fn parse_flight2(bytes: &[u8]) -> Option<Flight2<'_>> {
    if classify(bytes)? != FlightKind::F2 {
        return None;
    }
    let mut f = Fields(bytes.get(1..)?);
    Some(Flight2 {
        cert: f.slice(CERT_LEN)?,
        ct_s_i: f.take()?,
        ct_ee: f.take()?,
        ct_1024: f.take()?,
        ct_frodo: f.slice(frodo1344::CT_LEN)?,
        rk0_r: f.take()?,
        n_r: f.take()?,
    })
}

/// Splits flight 3, or `None` if `bytes` is not flight 3.
#[must_use]
pub fn parse_flight3(bytes: &[u8]) -> Option<Flight3<'_>> {
    if classify(bytes)? != FlightKind::F3 {
        return None;
    }
    let head = bytes.get(..FLIGHT3_HEAD_LEN)?;
    let mut f = Fields(bytes.get(1..)?);
    Some(Flight3 {
        head,
        ct_s_r: f.take()?,
        n_i: f.take()?,
        conf_i: f.take()?,
    })
}

/// Splits flight 4, or `None` if `bytes` is not flight 4.
#[must_use]
pub fn parse_flight4(bytes: &[u8]) -> Option<Flight4<'_>> {
    if classify(bytes)? != FlightKind::F4 {
        return None;
    }
    let mut f = Fields(bytes.get(1..)?);
    Some(Flight4 { conf_r: f.take()? })
}

/// Builds flight 1. The caller passes fields of the right sizes (they come from the
/// wrappers' fixed-size outputs and the installed certificate).
#[must_use]
pub fn encode_flight1(
    mode: u8,
    cert: &[u8],
    epk_xw: &[u8; xwing::PK_LEN],
    epk_1024: &[u8; mlkem1024::PK_LEN],
    epk_frodo: &[u8],
    sas_commit: &[u8; F32],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(FLIGHT1_LEN);
    out.push(FLIGHT1_TYPE);
    out.push(mode);
    out.extend_from_slice(cert);
    out.extend_from_slice(epk_xw);
    out.extend_from_slice(epk_1024);
    out.extend_from_slice(epk_frodo);
    out.extend_from_slice(sas_commit);
    out
}

/// Builds flight 2.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn encode_flight2(
    cert: &[u8],
    ct_s_i: &[u8; xwing::CT_LEN],
    ct_ee: &[u8; xwing::CT_LEN],
    ct_1024: &[u8; mlkem1024::CT_LEN],
    ct_frodo: &[u8],
    rk0_r: &[u8; F32],
    n_r: &[u8; F32],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(FLIGHT2_LEN);
    out.push(FLIGHT2_TYPE);
    out.extend_from_slice(cert);
    out.extend_from_slice(ct_s_i);
    out.extend_from_slice(ct_ee);
    out.extend_from_slice(ct_1024);
    out.extend_from_slice(ct_frodo);
    out.extend_from_slice(rk0_r);
    out.extend_from_slice(n_r);
    out
}

/// Builds `flight3_head = flight_type || ct_s_R || n_I`.
#[must_use]
pub fn encode_flight3_head(ct_s_r: &[u8; xwing::CT_LEN], n_i: &[u8; F32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FLIGHT3_LEN);
    out.push(FLIGHT3_TYPE);
    out.extend_from_slice(ct_s_r);
    out.extend_from_slice(n_i);
    out
}

/// Builds flight 4.
#[must_use]
pub fn encode_flight4(conf_r: &[u8; F32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FLIGHT4_LEN);
    out.push(FLIGHT4_TYPE);
    out.extend_from_slice(conf_r);
    out
}

/// The pairing link record: `u32(len(flight)) || flight` (spec lines 250 to 256).
#[must_use]
pub fn link_record(flight: &[u8]) -> Vec<u8> {
    let len = u32::try_from(flight.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(LINK_HEADER_LEN + flight.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(flight);
    out
}

/// What one call of [`FlightReader::feed`] produced.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReadOutcome {
    /// The input is used up and no record is complete.
    NeedMore,
    /// One complete flight of the expected length (not yet classified).
    Flight(Vec<u8>),
    /// The length prefix is not the expected flight size, or no flight is expected: the
    /// event BAD. The rest of the input is discarded and the reader stays poisoned until
    /// [`FlightReader::reset`].
    Bad,
}

/// A split-tolerant reader of pairing link records.
#[derive(Default)]
pub struct FlightReader {
    header: [u8; LINK_HEADER_LEN],
    header_have: usize,
    /// The length being read, once the header passed the check.
    want: Option<usize>,
    buf: Vec<u8>,
    poisoned: bool,
}

impl FlightReader {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Back to the start of a record, nothing held (a new pairing instance or link).
    pub fn reset(&mut self) {
        self.buf.zeroize();
        self.buf = Vec::new();
        self.header = [0; LINK_HEADER_LEN];
        self.header_have = 0;
        self.want = None;
        self.poisoned = false;
    }

    /// Flight bytes held. Never more than the length accepted from the header.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Whether a BAD record has stopped this reader.
    #[must_use]
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    fn poison(&mut self, input: &mut &[u8]) -> ReadOutcome {
        self.buf.zeroize();
        self.buf = Vec::new();
        self.want = None;
        self.header_have = 0;
        self.poisoned = true;
        *input = &[];
        ReadOutcome::Bad
    }

    /// Consumes bytes from the front of `input` up to the end of one record. `expected`
    /// is the length of the flight the machine expects next (`None`: none is expected).
    pub fn feed(&mut self, input: &mut &[u8], expected: Option<usize>) -> ReadOutcome {
        if self.poisoned {
            *input = &[];
            return ReadOutcome::NeedMore;
        }
        if input.is_empty() {
            return ReadOutcome::NeedMore;
        }
        let want = match self.want {
            Some(w) => w,
            None => {
                let Some(expected) = expected else {
                    return self.poison(input);
                };
                let need = LINK_HEADER_LEN - self.header_have;
                let n = need.min(input.len());
                let (head, rest) = input.split_at(n);
                if let Some(dst) = self.header.get_mut(self.header_have..self.header_have + n) {
                    dst.copy_from_slice(head);
                }
                self.header_have += n;
                *input = rest;
                if self.header_have < LINK_HEADER_LEN {
                    return ReadOutcome::NeedMore;
                }
                let len = u32::from_be_bytes(self.header);
                self.header_have = 0;
                if usize::try_from(len).ok() != Some(expected) {
                    return self.poison(input);
                }
                self.want = Some(expected);
                self.buf = Vec::with_capacity(expected);
                expected
            }
        };
        let n = want.saturating_sub(self.buf.len()).min(input.len());
        let (head, rest) = input.split_at(n);
        self.buf.extend_from_slice(head);
        *input = rest;
        if self.buf.len() < want {
            return ReadOutcome::NeedMore;
        }
        self.want = None;
        ReadOutcome::Flight(core::mem::take(&mut self.buf))
    }
}

impl Drop for FlightReader {
    fn drop(&mut self) {
        self.buf.zeroize();
    }
}

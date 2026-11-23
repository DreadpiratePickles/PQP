//! Application messages between a wallet and a signer, and their codec.
//!
//! Hand-rolled, versioned and strict. Every message is
//! `version u8 | type u8 | fields`, integers big-endian, and decoding consumes
//! the whole input: an unknown version or type, a field out of range, a length
//! that disagrees with the bytes, or a trailing byte is an error. Decoding
//! never panics and never returns a partly decoded message.
//!
//! | type | message            | fields                                                    |
//! |------|--------------------|-----------------------------------------------------------|
//! | 0x01 | `SpendRequest`     | `request_id u32 | psbt_len u32 | psbt`                    |
//! | 0x02 | `SpendResponse`    | `request_id u32 | 0x01 | len u32 | signed_psbt` (Approve) |
//! |      |                    | `request_id u32 | 0x02 | reason u8` (Reject)              |
//! | 0x03 | `Ping`             | `token u32`                                               |
//! | 0x04 | `Pong`             | `token u32`                                               |
//! | 0x05 | `IdentityChallenge`| `challenge [32]`                                          |
//! | 0x06 | `IdentityResponse` | `challenge [32] | pubkey [33]`                            |
//!
//! These numbers are this crate's own (wallet-link v1), not a specification's.
//! Replay protection is the Cairn session's (old frames find no live key); this
//! layer adds no nonce.

use alloc::vec::Vec;

/// The only codec version this build reads and writes.
pub const VERSION: u8 = 0x01;

/// Largest PSBT (request) or signed PSBT (response) a message may carry, in
/// bytes. Bounded so the ferry's reassembly memory is bounded
/// ([`crate::ferry::MAX_MESSAGE`]).
pub const MAX_PSBT: usize = crate::ferry::MAX_MESSAGE - 10;

const T_SPEND_REQUEST: u8 = 0x01;
const T_SPEND_RESPONSE: u8 = 0x02;
const T_PING: u8 = 0x03;
const T_PONG: u8 = 0x04;
const T_IDENTITY_CHALLENGE: u8 = 0x05;
const T_IDENTITY_RESPONSE: u8 = 0x06;

const D_APPROVE: u8 = 0x01;
const D_REJECT: u8 = 0x02;

/// Why a signer refused a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RejectReason {
    /// The user pressed reject on the signer.
    User,
    /// The PSBT failed to parse or uses something v1 does not support.
    Unsupported,
    /// The signer was busy with another request.
    Busy,
    /// Signing failed inside the signer; nothing was signed.
    Internal,
}

impl RejectReason {
    fn code(self) -> u8 {
        match self {
            RejectReason::User => 0x01,
            RejectReason::Unsupported => 0x02,
            RejectReason::Busy => 0x03,
            RejectReason::Internal => 0x04,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            0x01 => Some(RejectReason::User),
            0x02 => Some(RejectReason::Unsupported),
            0x03 => Some(RejectReason::Busy),
            0x04 => Some(RejectReason::Internal),
            _ => None,
        }
    }
}

/// The signer's answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Decision {
    /// The user confirmed on the signer; the PSBT with the signer's partial
    /// signatures added.
    Approve(Vec<u8>),
    Reject(RejectReason),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Message {
    SpendRequest {
        request_id: u32,
        psbt: Vec<u8>,
    },
    SpendResponse {
        request_id: u32,
        decision: Decision,
    },
    Ping {
        token: u32,
    },
    Pong {
        token: u32,
    },
    /// Asks the signer which public key it signs with. The session already
    /// authenticates the peer; the answer carries no signature (decision of
    /// 2026-11-23: a signature over a wallet-chosen 32-byte value would be a
    /// signing oracle).
    IdentityChallenge {
        challenge: [u8; 32],
    },
    IdentityResponse {
        challenge: [u8; 32],
        pubkey: [u8; 33],
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CodecError {
    Empty,
    BadVersion,
    UnknownType,
    UnknownDecision,
    UnknownReason,
    /// Input ended inside a field.
    Truncated,
    /// Bytes left after the last field.
    Trailing,
    /// A length field disagrees with the bytes, is zero or is above the limit.
    BadLength,
    /// The value cannot be encoded (a PSBT empty or above [`MAX_PSBT`]).
    TooLarge,
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        if self.bytes.len() < n {
            return Err(CodecError::Truncated);
        }
        let (head, tail) = self.bytes.split_at(n);
        self.bytes = tail;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, CodecError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    /// `len u32 | bytes`, with `1 <= len <= MAX_PSBT` and exactly the rest.
    fn psbt(&mut self) -> Result<Vec<u8>, CodecError> {
        let len = usize::try_from(self.u32()?).map_err(|_| CodecError::BadLength)?;
        if len == 0 || len > MAX_PSBT || len != self.bytes.len() {
            return Err(CodecError::BadLength);
        }
        Ok(self.take(len)?.to_vec())
    }

    fn end(&self) -> Result<(), CodecError> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(CodecError::Trailing)
        }
    }
}

fn put_psbt(out: &mut Vec<u8>, psbt: &[u8]) -> Result<(), CodecError> {
    if psbt.is_empty() || psbt.len() > MAX_PSBT {
        return Err(CodecError::TooLarge);
    }
    let len = u32::try_from(psbt.len()).map_err(|_| CodecError::TooLarge)?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(psbt);
    Ok(())
}

impl Message {
    /// # Errors
    /// [`CodecError::TooLarge`] for a PSBT that is empty or above [`MAX_PSBT`].
    pub fn encode(&self) -> Result<Vec<u8>, CodecError> {
        let mut out = Vec::new();
        out.push(VERSION);
        match self {
            Message::SpendRequest { request_id, psbt } => {
                out.push(T_SPEND_REQUEST);
                out.extend_from_slice(&request_id.to_be_bytes());
                put_psbt(&mut out, psbt)?;
            }
            Message::SpendResponse {
                request_id,
                decision,
            } => {
                out.push(T_SPEND_RESPONSE);
                out.extend_from_slice(&request_id.to_be_bytes());
                match decision {
                    Decision::Approve(signed) => {
                        out.push(D_APPROVE);
                        put_psbt(&mut out, signed)?;
                    }
                    Decision::Reject(reason) => {
                        out.push(D_REJECT);
                        out.push(reason.code());
                    }
                }
            }
            Message::Ping { token } => {
                out.push(T_PING);
                out.extend_from_slice(&token.to_be_bytes());
            }
            Message::Pong { token } => {
                out.push(T_PONG);
                out.extend_from_slice(&token.to_be_bytes());
            }
            Message::IdentityChallenge { challenge } => {
                out.push(T_IDENTITY_CHALLENGE);
                out.extend_from_slice(challenge);
            }
            Message::IdentityResponse { challenge, pubkey } => {
                out.push(T_IDENTITY_RESPONSE);
                out.extend_from_slice(challenge);
                out.extend_from_slice(pubkey);
            }
        }
        Ok(out)
    }

    /// Decode exactly one message from all of `bytes`.
    ///
    /// # Errors
    /// Any [`CodecError`]; nothing is returned on error.
    pub fn decode(bytes: &[u8]) -> Result<Message, CodecError> {
        let mut r = Reader { bytes };
        let version = r.u8().map_err(|_| CodecError::Empty)?;
        if version != VERSION {
            return Err(CodecError::BadVersion);
        }
        let message = match r.u8()? {
            T_SPEND_REQUEST => {
                let request_id = r.u32()?;
                let psbt = r.psbt()?;
                Message::SpendRequest { request_id, psbt }
            }
            T_SPEND_RESPONSE => {
                let request_id = r.u32()?;
                let decision = match r.u8()? {
                    D_APPROVE => Decision::Approve(r.psbt()?),
                    D_REJECT => Decision::Reject(
                        RejectReason::from_code(r.u8()?).ok_or(CodecError::UnknownReason)?,
                    ),
                    _ => return Err(CodecError::UnknownDecision),
                };
                Message::SpendResponse {
                    request_id,
                    decision,
                }
            }
            T_PING => Message::Ping { token: r.u32()? },
            T_PONG => Message::Pong { token: r.u32()? },
            T_IDENTITY_CHALLENGE => Message::IdentityChallenge {
                challenge: r.array()?,
            },
            T_IDENTITY_RESPONSE => Message::IdentityResponse {
                challenge: r.array()?,
                pubkey: r.array()?,
            },
            _ => return Err(CodecError::UnknownType),
        };
        r.end()?;
        Ok(message)
    }
}

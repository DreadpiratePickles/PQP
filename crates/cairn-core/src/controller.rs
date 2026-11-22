//! The nine controller-link messages of specification §6.1 (lines 219 to 242).
//!
//! A message is `msg_type || body`, delimited by the controller link's own framing. A
//! message whose type is not in the table, whose body is not exactly the listed length,
//! that travels in the wrong direction, or whose body holds a value the table does not
//! define, is rejected as P-11.

use alloc::boxed::Box;
use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use crate::cert::{boxed, CERT_LEN, XWING_EK_LEN};
use crate::error::FailureId;
use crate::Fingerprint;

/// Message types, spec lines 234 to 242.
pub const MSG_KEY_REPORT: u8 = 0x01;
pub const MSG_CERT_INSTALL: u8 = 0x02;
pub const MSG_PAIR_START: u8 = 0x03;
pub const MSG_PEER_CERT: u8 = 0x04;
pub const MSG_PEER_VERDICT: u8 = 0x05;
pub const MSG_SAS_SHOW: u8 = 0x06;
pub const MSG_USER_VERDICT: u8 = 0x07;
pub const MSG_RESULT: u8 = 0x08;
pub const MSG_DELETE_SESSION: u8 = 0x09;

/// Controller pairing start body, total (spec line 215).
pub const PAIR_START_LEN: usize = 66;
/// Version byte of the controller pairing start (spec line 210).
pub const PAIR_START_VERSION: u8 = 0x01;
/// Largest SAS value (spec line 239: "0 to 999999").
pub const SAS_MAX: u32 = 999_999;

const _: () = assert!(PAIR_START_LEN == 1 + 1 + 32 + 32);

/// Which way a message travels on the controller link.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    PhoneToNode,
    NodeToPhone,
}

/// Body length and direction of a message type (the table at spec lines 234 to 242), or
/// `None` for a type not in it.
#[must_use]
pub fn body_len(msg_type: u8) -> Option<(usize, Direction)> {
    use Direction::{NodeToPhone, PhoneToNode};
    Some(match msg_type {
        MSG_KEY_REPORT => (1216, NodeToPhone),
        MSG_CERT_INSTALL => (6655, PhoneToNode),
        MSG_PAIR_START => (66, PhoneToNode),
        MSG_PEER_CERT => (6655, NodeToPhone),
        MSG_PEER_VERDICT => (1, PhoneToNode),
        MSG_SAS_SHOW => (4, NodeToPhone),
        MSG_USER_VERDICT => (1, PhoneToNode),
        MSG_RESULT => (1, NodeToPhone),
        MSG_DELETE_SESSION => (32, PhoneToNode),
        _ => return None,
    })
}

const _: () = assert!(XWING_EK_LEN == 1216 && CERT_LEN == 6655);

/// Pairing mode (spec §6.1): 0x01 optical, 0x02 sas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Optical,
    Sas,
}

impl Mode {
    /// The mode byte.
    #[must_use]
    pub fn byte(self) -> u8 {
        match self {
            Mode::Optical => 0x01,
            Mode::Sas => 0x02,
        }
    }

    /// The mode of a byte, or `None` for any value but 0x01 and 0x02.
    #[must_use]
    pub fn from_byte(b: u8) -> Option<Mode> {
        match b {
            0x01 => Some(Mode::Optical),
            0x02 => Some(Mode::Sas),
            _ => None,
        }
    }
}

/// PEER_VERDICT body: 0x00 reject, 0x01 accept, 0x02 accept and replace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Reject,
    Accept,
    AcceptReplace,
}

/// USER_VERDICT body: 0x00 SAS rejected, 0x01 SAS confirmed, 0x02 cancel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UserVerdict {
    SasRejected,
    SasConfirmed,
    Cancel,
}

/// RESULT body: 0x00 failed, 0x01 pending (R only), 0x02 paired.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PairResult {
    Failed,
    Pending,
    Paired,
}

/// The controller pairing start (spec lines 206 to 215). In sas mode `os` is 32 zero
/// bytes; a PAIR_START that says otherwise is rejected.
#[derive(Debug, PartialEq, Eq)]
pub struct PairStart {
    pub mode: Mode,
    pub os: SecretBytes<32>,
    pub phone_entropy: SecretBytes<32>,
}

/// One controller message.
#[derive(Debug, PartialEq, Eq)]
pub enum ControllerMsg {
    KeyReport(Box<[u8; XWING_EK_LEN]>),
    CertInstall(Box<[u8; CERT_LEN]>),
    PairStart(PairStart),
    PeerCert(Box<[u8; CERT_LEN]>),
    PeerVerdict(Verdict),
    SasShow(u32),
    UserVerdict(UserVerdict),
    Result(PairResult),
    DeleteSession(Fingerprint),
}

impl ControllerMsg {
    /// A KEY_REPORT carrying `xwing_ek`.
    #[must_use]
    pub fn key_report(xwing_ek: &[u8; XWING_EK_LEN]) -> ControllerMsg {
        ControllerMsg::KeyReport(Box::new(*xwing_ek))
    }

    /// Parses a message that travelled in direction `from`.
    ///
    /// # Errors
    /// `P11` for an unknown type, a wrong body length, the wrong direction or a body
    /// value the table does not define.
    pub fn parse(bytes: &[u8], from: Direction) -> Result<ControllerMsg, FailureId> {
        let (&kind, body) = bytes.split_first().ok_or(FailureId::P11)?;
        let (len, dir) = body_len(kind).ok_or(FailureId::P11)?;
        if body.len() != len || dir != from {
            return Err(FailureId::P11);
        }
        let bad = FailureId::P11;
        Ok(match kind {
            MSG_KEY_REPORT => ControllerMsg::KeyReport(boxed(body).ok_or(bad)?),
            MSG_CERT_INSTALL => ControllerMsg::CertInstall(boxed(body).ok_or(bad)?),
            MSG_PEER_CERT => ControllerMsg::PeerCert(boxed(body).ok_or(bad)?),
            MSG_PAIR_START => ControllerMsg::PairStart(parse_pair_start(body)?),
            MSG_PEER_VERDICT => ControllerMsg::PeerVerdict(match body {
                [0x00] => Verdict::Reject,
                [0x01] => Verdict::Accept,
                [0x02] => Verdict::AcceptReplace,
                _ => return Err(bad),
            }),
            MSG_SAS_SHOW => {
                let v = u32::from_be_bytes(body.try_into().map_err(|_| bad)?);
                if v > SAS_MAX {
                    return Err(bad);
                }
                ControllerMsg::SasShow(v)
            }
            MSG_USER_VERDICT => ControllerMsg::UserVerdict(match body {
                [0x00] => UserVerdict::SasRejected,
                [0x01] => UserVerdict::SasConfirmed,
                [0x02] => UserVerdict::Cancel,
                _ => return Err(bad),
            }),
            MSG_RESULT => ControllerMsg::Result(match body {
                [0x00] => PairResult::Failed,
                [0x01] => PairResult::Pending,
                [0x02] => PairResult::Paired,
                _ => return Err(bad),
            }),
            MSG_DELETE_SESSION => ControllerMsg::DeleteSession(body.try_into().map_err(|_| bad)?),
            _ => return Err(bad),
        })
    }

    /// Parses a message the node received from its phone.
    ///
    /// # Errors
    /// As [`ControllerMsg::parse`].
    pub fn parse_from_phone(bytes: &[u8]) -> Result<ControllerMsg, FailureId> {
        Self::parse(bytes, Direction::PhoneToNode)
    }

    /// Parses a message the phone received from its node (used by tests and phones).
    ///
    /// # Errors
    /// As [`ControllerMsg::parse`].
    pub fn parse_from_node(bytes: &[u8]) -> Result<ControllerMsg, FailureId> {
        Self::parse(bytes, Direction::NodeToPhone)
    }

    /// The message type byte.
    #[must_use]
    pub fn msg_type(&self) -> u8 {
        match self {
            ControllerMsg::KeyReport(_) => MSG_KEY_REPORT,
            ControllerMsg::CertInstall(_) => MSG_CERT_INSTALL,
            ControllerMsg::PairStart(_) => MSG_PAIR_START,
            ControllerMsg::PeerCert(_) => MSG_PEER_CERT,
            ControllerMsg::PeerVerdict(_) => MSG_PEER_VERDICT,
            ControllerMsg::SasShow(_) => MSG_SAS_SHOW,
            ControllerMsg::UserVerdict(_) => MSG_USER_VERDICT,
            ControllerMsg::Result(_) => MSG_RESULT,
            ControllerMsg::DeleteSession(_) => MSG_DELETE_SESSION,
        }
    }

    /// The direction the table gives this message.
    #[must_use]
    pub fn direction(&self) -> Direction {
        match body_len(self.msg_type()) {
            Some((_, d)) => d,
            None => Direction::PhoneToNode,
        }
    }

    /// `msg_type || body`. A PAIR_START's encoding holds `os` and the phone entropy in
    /// clear; the caller wipes it after sending.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(self.msg_type());
        match self {
            ControllerMsg::KeyReport(ek) => out.extend_from_slice(&ek[..]),
            ControllerMsg::CertInstall(c) | ControllerMsg::PeerCert(c) => {
                out.extend_from_slice(&c[..]);
            }
            ControllerMsg::PairStart(s) => {
                out.push(PAIR_START_VERSION);
                out.push(s.mode.byte());
                out.extend_from_slice(s.os.expose());
                out.extend_from_slice(s.phone_entropy.expose());
            }
            ControllerMsg::PeerVerdict(v) => out.push(match v {
                Verdict::Reject => 0x00,
                Verdict::Accept => 0x01,
                Verdict::AcceptReplace => 0x02,
            }),
            ControllerMsg::SasShow(v) => out.extend_from_slice(&v.to_be_bytes()),
            ControllerMsg::UserVerdict(v) => out.push(match v {
                UserVerdict::SasRejected => 0x00,
                UserVerdict::SasConfirmed => 0x01,
                UserVerdict::Cancel => 0x02,
            }),
            ControllerMsg::Result(r) => out.push(match r {
                PairResult::Failed => 0x00,
                PairResult::Pending => 0x01,
                PairResult::Paired => 0x02,
            }),
            ControllerMsg::DeleteSession(fp) => out.extend_from_slice(fp),
        }
        out
    }
}

fn parse_pair_start(body: &[u8]) -> Result<PairStart, FailureId> {
    let bad = FailureId::P11;
    let (&version, rest) = body.split_first().ok_or(bad)?;
    let (&mode, rest) = rest.split_first().ok_or(bad)?;
    let (os, rest) = rest.split_first_chunk::<32>().ok_or(bad)?;
    let entropy: &[u8; 32] = rest.try_into().map_err(|_| bad)?;
    if version != PAIR_START_VERSION {
        return Err(bad);
    }
    let mode = Mode::from_byte(mode).ok_or(bad)?;
    if mode == Mode::Sas && os.iter().any(|&b| b != 0) {
        return Err(bad);
    }
    Ok(PairStart {
        mode,
        os: SecretBytes::new(*os),
        phone_entropy: SecretBytes::new(*entropy),
    })
}

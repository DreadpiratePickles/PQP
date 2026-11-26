//! Pairing (specification §6): the flights, the derivations and the two §6.4 state
//! machines as pure sans-I/O machines.
//!
//! A machine takes one [`PairEvent`] and returns the [`PairEffect`]s the caller must carry
//! out, in order. It touches no store, no clock and no entropy source: the 32 node RNG
//! bytes of §6.5 arrive with START, drawn by the caller through its `CheckedEntropy`.
//!
//! **Commit before flight 4 (P-15).** On the row that saves R's session, the responder
//! emits [`PairEffect::SavePending`] and enters the state `Committing`, holding flight 4.
//! The caller commits the Pending session and then passes [`PairEvent::CommitOk`], which
//! releases [`PairEffect::SendFlight`] with flight 4 and RESULT pending, or
//! [`PairEvent::CommitFailed`], which fails the pairing with P-15 and sends nothing.
//! Every other event in `Committing` is rejected and changes nothing.

pub mod derive;
pub mod flights;
mod initiator;
mod responder;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use cairn_primitives::{xwing, SecretBytes};

use crate::controller::{ControllerMsg, Mode, PairResult, PairStart, UserVerdict, Verdict};
use crate::error::FailureId;
use crate::session::FullSeed;
use crate::{Fingerprint, Role};

pub use initiator::Initiator;
pub use responder::Responder;

use flights::{FlightReader, ReadOutcome};

/// Sessions a node may hold, Pending sessions included (spec §2 line 62).
pub const CONTACT_LIMIT: usize = 64;

/// What a machine needs from the node it runs on. The node supplies it with every event.
pub struct PairContext<'a> {
    /// This device's installed certificate (§5).
    pub own_cert: &'a [u8],
    /// This device's static X-Wing decapsulation key.
    pub own_static: &'a xwing::DecapsKey,
    /// Sessions this node holds, Pending sessions included.
    pub sessions_held: usize,
    /// Whether this node holds a session with the device of that fingerprint.
    pub holds_session_with: &'a dyn Fn(&Fingerprint) -> bool,
    /// Peer static keys refused on sight (§6.5, threat model TM-1).
    pub known_bad: &'a [[u8; xwing::PK_LEN]],
}

/// One §6.4 event.
pub enum PairEvent<'a> {
    /// PAIR_START from the phone, with the 32 node RNG bytes of §6.5. `None` when the
    /// RNG startup test failed or the draw was refused: the START guard fails (P-10).
    Start {
        start: PairStart,
        node_entropy: Option<SecretBytes<32>>,
    },
    /// A complete record from the pairing link; it is F1 to F4 if its type and exact
    /// length say so, and BAD otherwise.
    Flight(&'a [u8]),
    /// BAD from the link reader: a length prefix that is not the expected flight size.
    Bad,
    Cancel,
    /// PEER_VERDICT accept (`replace: false`) or accept and replace (`replace: true`).
    PeerOk {
        replace: bool,
    },
    PeerNo,
    SasOk,
    SasNo,
    RngFail,
    /// A controller message rejected as P-11 while the pairing runs.
    BadController,
    /// The caller committed R's Pending session (P-15).
    CommitOk,
    /// The caller's commit of R's Pending session failed (P-15).
    CommitFailed,
}

impl PairEvent<'_> {
    /// The event a PEER_VERDICT carries.
    #[must_use]
    pub fn from_peer_verdict(v: Verdict) -> PairEvent<'static> {
        match v {
            Verdict::Reject => PairEvent::PeerNo,
            Verdict::Accept => PairEvent::PeerOk { replace: false },
            Verdict::AcceptReplace => PairEvent::PeerOk { replace: true },
        }
    }

    /// The event a USER_VERDICT carries.
    #[must_use]
    pub fn from_user_verdict(v: UserVerdict) -> PairEvent<'static> {
        match v {
            UserVerdict::SasRejected => PairEvent::SasNo,
            UserVerdict::SasConfirmed => PairEvent::SasOk,
            UserVerdict::Cancel => PairEvent::Cancel,
        }
    }
}

/// Why a pairing failed: a §13 row, or one of the §6.4 Fail rows §13 has no row for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PairFailure {
    Row(FailureId),
    /// CANCEL: the user cancelled, or the phone's timer expired.
    Cancelled,
    /// START while this instance was running.
    Restarted,
    /// A wrapper refused an operation that its fixed-size inputs make unreachable.
    Internal,
}

/// What the caller must do, in order.
#[derive(Debug, PartialEq, Eq)]
pub enum PairEffect {
    /// Send this flight on the pairing link, inside a [`flights::link_record`].
    SendFlight(Vec<u8>),
    ToPhone(ControllerMsg),
    /// R: save and commit this Pending session, then answer with CommitOk or CommitFailed.
    SavePending(NewSession),
    /// I: save this session as Paired.
    SavePaired(NewSession),
    /// I, replacing: erase the old session with this peer (§8), after `SavePaired`.
    EraseOldSession(Fingerprint),
    /// I: send the hello RESYNC (§7.6) under the new session.
    SendHello,
    /// The event was rejected; nothing changed.
    Reject,
    /// The pairing failed; every pairing secret is erased. Preceded by RESULT failed.
    Fail(PairFailure),
}

/// What a new session needs: what `Session::establish_full` takes, the trust level and
/// whether a session with the peer is replaced.
#[derive(Debug, PartialEq, Eq)]
pub struct NewSession {
    pub role: Role,
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
    pub th: [u8; 32],
    /// Trust level shown: "optical" or "sas".
    pub trust: Mode,
    pub s_0: SecretBytes<32>,
    pub b_init: SecretBytes<32>,
    /// R's initial classical ratchet secret (draw 5); `None` on I.
    pub x_0: Option<SecretBytes<32>>,
    /// R's initial classical ratchet public key X_0, sent in flight 2.
    pub rk0_r: [u8; 32],
    /// The user chose "accept and replace" and a session with this peer exists. I has
    /// emitted [`PairEffect::EraseOldSession`]; R erases the old one at promotion.
    pub replaces_existing: bool,
}

impl NewSession {
    /// The peer's fingerprint.
    #[must_use]
    pub fn peer(&self) -> Fingerprint {
        match self.role {
            Role::I => self.fp_r,
            Role::R => self.fp_i,
        }
    }

    /// The seed of `Session::establish_full`, field by field (§9.1, §10.1):
    /// `s_0`, `th`, the fingerprints, `X_0` as `rk0_r`, R's `x_0`, `B_init`.
    /// Each secret is moved out and its place left zero, so that a holder in a
    /// heap buffer that is not wiped (the effects queue) keeps no copy (R10).
    #[must_use]
    pub fn take_seed(&mut self) -> FullSeed {
        FullSeed {
            role: self.role,
            s0: take_secret(&mut self.s_0),
            th: self.th,
            fp_i: self.fp_i,
            fp_r: self.fp_r,
            x0_public: self.rk0_r,
            x0_secret: self.x_0.as_mut().map(take_secret),
            b_init: take_secret(&mut self.b_init),
        }
    }
}

impl NewSession {
    /// [`NewSession::take_seed`] into a box of its own: each secret goes from
    /// its place here to its place there, and only the box moves afterwards
    /// (M7R-4).
    #[must_use]
    pub(crate) fn take_boxed_seed(&mut self) -> Box<FullSeed> {
        let mut seed = FullSeed::blank_box(self.role, self.th, self.fp_i, self.fp_r);
        seed.x0_public = self.rk0_r;
        seed.take_secrets(&mut self.s_0, self.x_0.as_mut(), &mut self.b_init);
        seed
    }

    /// This session out of its place, the secrets in it left zero ([`take_secret`]).
    pub(crate) fn take(&mut self) -> NewSession {
        NewSession {
            role: self.role,
            fp_i: self.fp_i,
            fp_r: self.fp_r,
            th: self.th,
            trust: self.trust,
            s_0: take_secret(&mut self.s_0),
            b_init: take_secret(&mut self.b_init),
            x_0: self.x_0.as_mut().map(take_secret),
            rk0_r: self.rk0_r,
            replaces_existing: self.replaces_existing,
        }
    }
}

/// The secret out of `place`, which is left zero where it lies.
pub(crate) fn take_secret(place: &mut SecretBytes<32>) -> SecretBytes<32> {
    core::mem::replace(place, SecretBytes::new([0u8; 32]))
}

/// The two machines' common interface, for [`feed_link`].
pub trait PairMachine {
    fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect>;
    /// The length of the flight this machine accepts next, or `None` if none.
    fn expected_flight_len(&self) -> Option<usize>;
}

impl PairMachine for Initiator {
    fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect> {
        Initiator::on_event(self, ev, ctx)
    }
    fn expected_flight_len(&self) -> Option<usize> {
        Initiator::expected_flight_len(self)
    }
}

impl PairMachine for Responder {
    fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect> {
        Responder::on_event(self, ev, ctx)
    }
    fn expected_flight_len(&self) -> Option<usize> {
        Responder::expected_flight_len(self)
    }
}

/// Feeds pairing-link bytes through `reader` into `machine`: each complete flight becomes
/// a [`PairEvent::Flight`], each refused length prefix a [`PairEvent::Bad`]. The expected
/// length is read from the machine before each record header is checked.
pub fn feed_link<M: PairMachine>(
    reader: &mut FlightReader,
    machine: &mut M,
    ctx: &PairContext<'_>,
    bytes: &[u8],
) -> Vec<PairEffect> {
    let mut input = bytes;
    let mut out = Vec::new();
    while !input.is_empty() {
        match reader.feed(&mut input, machine.expected_flight_len()) {
            ReadOutcome::NeedMore => {}
            ReadOutcome::Flight(mut flight) => {
                out.extend(machine.on_event(PairEvent::Flight(&flight), ctx));
                zeroize::Zeroize::zeroize(&mut flight);
            }
            ReadOutcome::Bad => out.extend(machine.on_event(PairEvent::Bad, ctx)),
        }
    }
    out
}

/// The effects of a Fail row: RESULT failed to the phone, then the failure.
pub(crate) fn fail(f: PairFailure) -> Vec<PairEffect> {
    vec![
        PairEffect::ToPhone(ControllerMsg::Result(PairResult::Failed)),
        PairEffect::Fail(f),
    ]
}

pub(crate) fn reject() -> Vec<PairEffect> {
    vec![PairEffect::Reject]
}

/// The failure of a "none"-guard Fail row for an event that is not the row's own.
pub(crate) fn unexpected(ev: &PairEvent<'_>) -> PairFailure {
    match ev {
        PairEvent::Start { .. } => PairFailure::Restarted,
        PairEvent::Cancel => PairFailure::Cancelled,
        PairEvent::PeerNo => PairFailure::Row(FailureId::P04),
        PairEvent::SasNo => PairFailure::Row(FailureId::P08),
        PairEvent::RngFail => PairFailure::Row(FailureId::P10),
        PairEvent::BadController => PairFailure::Row(FailureId::P11),
        PairEvent::Flight(_)
        | PairEvent::Bad
        | PairEvent::PeerOk { .. }
        | PairEvent::SasOk
        | PairEvent::CommitOk
        | PairEvent::CommitFailed => PairFailure::Row(FailureId::P05),
    }
}

/// The replace guard of §6.4 (spec line 366) with the R7-34 default: a session with the
/// peer needs verdict "accept and replace"; and with [`CONTACT_LIMIT`] sessions held no
/// new session is created, replacement included (no free record index).
pub(crate) fn replace_guard(
    ctx: &PairContext<'_>,
    peer: &Fingerprint,
    replace: bool,
) -> Option<bool> {
    let holds = (ctx.holds_session_with)(peer);
    if holds && !replace {
        return None;
    }
    if ctx.sessions_held >= CONTACT_LIMIT {
        return None;
    }
    Some(holds)
}

/// The peer key check of §6.5 (P-06): not this device's own key, not on the known-bad
/// list.
pub(crate) fn peer_key_ok(
    peer: &[u8; xwing::PK_LEN],
    own: &[u8; xwing::PK_LEN],
    known_bad: &[[u8; xwing::PK_LEN]],
) -> bool {
    peer != own && !known_bad.iter().any(|k| k == peer)
}

/// All 32 bytes zero (the optical-mode fields of P-09).
pub(crate) fn all_zero(b: &[u8; 32]) -> bool {
    b.iter().fold(0u8, |acc, &x| acc | x) == 0
}

/// This device's static key and fingerprint, read from its installed certificate.
pub(crate) struct OwnCard {
    pub ek: alloc::boxed::Box<[u8; xwing::PK_LEN]>,
    pub fp: Fingerprint,
}

pub(crate) fn own_card(ctx: &PairContext<'_>) -> Option<OwnCard> {
    let cert = crate::cert::parse_certificate(ctx.own_cert).ok()?;
    Some(OwnCard {
        ek: crate::cert::boxed(cert.card.xwing_ek)?,
        fp: cert.fingerprint(),
    })
}

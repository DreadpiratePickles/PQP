//! The responder R of §6.4 (spec lines 397 to 419).
//!
//! The rows that save R's session ("save the session as Pending and commit it; then
//! send flight 4") are split in two: the row emits [`PairEffect::SavePending`] and moves
//! to `Committing`; [`PairEvent::CommitOk`] then releases flight 4 and RESULT pending
//! (Done), and [`PairEvent::CommitFailed`] fails with P-15 and sends nothing.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use cairn_primitives::{frodo1344, mlkem1024, x25519, xwing, SecretBytes};
use zeroize::Zeroize;

use super::derive::{
    self, commitment_opens, conf_matches, sas, transcript_hash, PairingDraws, RootInputs,
    R_DRAW_FRODO_ENCAPS, R_DRAW_MLKEM1024_ENCAPS, R_DRAW_N_R, R_DRAW_X0, R_DRAW_XWING_ENCAPS_EE,
    R_DRAW_XWING_ENCAPS_S_I,
};
use super::flights::{
    classify, encode_flight2, encode_flight4, parse_flight1, parse_flight2, parse_flight3,
    FlightKind, FLIGHT1_LEN, FLIGHT2_LEN, FLIGHT3_LEN,
};
use super::{
    all_zero, fail, own_card, peer_key_ok, reject, replace_guard, take_secret, unexpected,
    NewSession, PairContext, PairEffect, PairEvent, PairFailure,
};
use crate::cert::{boxed, parse_and_verify_certificate};
use crate::controller::{ControllerMsg, Mode, PairResult, PairStart};
use crate::error::FailureId;
use crate::{Fingerprint, Role};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    WaitF1,
    WaitPeer,
    WaitF3,
    WaitSas,
    /// The second half of the saving row: waiting for the caller's commit (P-15).
    Committing,
    Done,
    Failed,
}

/// What R knows about I after flight 1.
struct Peer {
    ek_i: Box<[u8; xwing::PK_LEN]>,
    fp_i: Fingerprint,
    sas_commit: [u8; 32],
}

/// R's secrets from its encapsulations and draws 5 and 6, held until flight 3.
struct Encapsulated {
    ss_s_i: SecretBytes<32>,
    ss_ee: SecretBytes<32>,
    ss_1024: SecretBytes<32>,
    ss_frodo: SecretBytes<32>,
    x_0: SecretBytes<32>,
    /// sas mode only; zero in optical mode. Not an `Option`: the 32 bytes of a
    /// `None` are never written, and the box took whatever the stack held
    /// there (a copy of `ss_frodo`, M7FR-2).
    n_r: SecretBytes<32>,
    fp_r: Fingerprint,
    replaces: bool,
}

/// The session values and flight 4, held from a verified flight 3 to the commit.
struct Confirmed {
    session: NewSession,
    conf_r: SecretBytes<32>,
}

/// One pairing instance on the responding device.
pub struct Responder {
    state: State,
    mode: Mode,
    os: Option<SecretBytes<32>>,
    /// Boxed, as `enc`: taking `PRK_rng` out moves no secret (M7FR-2).
    draws: Option<Box<PairingDraws>>,
    flight1: Vec<u8>,
    flight2: Vec<u8>,
    peer: Option<Peer>,
    /// Boxed, as `confirmed`, so that taking it out moves no secret.
    enc: Option<Box<Encapsulated>>,
    /// sas mode: between flight 3 and SAS_OK.
    confirmed: Option<Box<Confirmed>>,
    /// Committing: flight 4, released by CommitOk.
    flight4: Option<Vec<u8>>,
}

impl Default for Responder {
    fn default() -> Self {
        Self::new()
    }
}

impl Responder {
    /// A fresh instance in Idle.
    #[must_use]
    pub fn new() -> Self {
        Responder {
            state: State::Idle,
            mode: Mode::Optical,
            os: None,
            draws: None,
            flight1: Vec::new(),
            flight2: Vec::new(),
            peer: None,
            enc: None,
            confirmed: None,
            flight4: None,
        }
    }

    /// The §6.4 state name, or `Committing` between `SavePending` and the commit result.
    #[must_use]
    pub fn state_name(&self) -> &'static str {
        match self.state {
            State::Idle => "Idle",
            State::WaitF1 => "WaitF1",
            State::WaitPeer => "WaitPeer",
            State::WaitF3 => "WaitF3",
            State::WaitSas => "WaitSas",
            State::Committing => "Committing",
            State::Done => "Done",
            State::Failed => "Failed",
        }
    }

    /// The length of the flight this instance accepts next.
    #[must_use]
    pub fn expected_flight_len(&self) -> Option<usize> {
        match self.state {
            State::WaitF1 => Some(FLIGHT1_LEN),
            State::WaitF3 => Some(FLIGHT3_LEN),
            _ => None,
        }
    }

    /// Test hook for the §6.3 erasure list (see [`super::Initiator::holds_secret_material`]).
    #[doc(hidden)]
    #[must_use]
    pub fn holds_secret_material(&self) -> bool {
        self.os.is_some()
            || self.draws.is_some()
            || self.peer.is_some()
            || self.enc.is_some()
            || self.confirmed.is_some()
            || self.flight4.is_some()
            || !self.flight1.is_empty()
            || !self.flight2.is_empty()
    }

    fn erase(&mut self) {
        self.os = None;
        self.draws = None;
        self.flight1.zeroize();
        self.flight1 = Vec::new();
        self.flight2.zeroize();
        self.flight2 = Vec::new();
        self.peer = None;
        self.enc = None;
        self.confirmed = None;
        if let Some(mut f) = self.flight4.take() {
            f.zeroize();
        }
    }

    fn fail(&mut self, f: PairFailure) -> Vec<PairEffect> {
        self.erase();
        self.state = State::Failed;
        fail(f)
    }

    fn fail_row(&mut self, id: FailureId) -> Vec<PairEffect> {
        self.fail(PairFailure::Row(id))
    }

    /// Handles one event and returns the effects to carry out, in order.
    pub fn on_event(&mut self, ev: PairEvent<'_>, ctx: &PairContext<'_>) -> Vec<PairEffect> {
        use PairEvent as E;
        match self.state {
            State::Idle => match ev {
                E::Start {
                    start,
                    node_entropy,
                } => self.start(start, node_entropy),
                _ => reject(),
            },
            State::WaitF1 => match ev {
                E::Flight(b) if classify(b) == Some(FlightKind::F1) => self.on_f1(b, ctx),
                E::PeerOk { .. }
                | E::PeerNo
                | E::SasOk
                | E::SasNo
                | E::CommitOk
                | E::CommitFailed => reject(),
                other => self.fail(unexpected(&other)),
            },
            State::WaitPeer => match ev {
                E::PeerOk { replace } => self.on_peer_ok(replace, ctx),
                E::SasOk | E::SasNo | E::CommitOk | E::CommitFailed => reject(),
                other => self.fail(unexpected(&other)),
            },
            State::WaitF3 => match ev {
                E::Flight(b) if classify(b) == Some(FlightKind::F3) => self.on_f3(b, ctx),
                E::PeerOk { .. }
                | E::PeerNo
                | E::SasOk
                | E::SasNo
                | E::RngFail
                | E::CommitOk
                | E::CommitFailed => reject(),
                other => self.fail(unexpected(&other)),
            },
            State::WaitSas => match ev {
                E::SasOk => match self.confirmed.take() {
                    Some(c) => self.save_pending(c),
                    None => self.fail(PairFailure::Internal),
                },
                E::PeerOk { .. } | E::PeerNo | E::RngFail | E::CommitOk | E::CommitFailed => {
                    reject()
                }
                other => self.fail(unexpected(&other)),
            },
            State::Committing => match ev {
                E::CommitOk => self.commit_ok(),
                E::CommitFailed => self.fail_row(FailureId::P15),
                _ => reject(),
            },
            State::Done | State::Failed => reject(),
        }
    }

    /// Idle, START: store mode, os and the pairing randomness.
    fn start(
        &mut self,
        start: PairStart,
        node_entropy: Option<SecretBytes<32>>,
    ) -> Vec<PairEffect> {
        let Some(node_entropy) = node_entropy else {
            return self.fail_row(FailureId::P10);
        };
        let PairStart {
            mode,
            os,
            phone_entropy,
        } = start;
        self.mode = mode;
        self.draws = Some(Box::new(PairingDraws::new(&phone_entropy, node_entropy)));
        drop(phone_entropy);
        self.os = match mode {
            Mode::Optical => Some(os),
            Mode::Sas => None,
        };
        self.state = State::WaitF1;
        Vec::new()
    }

    /// WaitF1, F1: mode equals the controller mode; cert_I valid; its key not R's own and
    /// not known-bad; in optical mode sas_commit zero. Then PEER_CERT to the phone.
    fn on_f1(&mut self, b: &[u8], ctx: &PairContext<'_>) -> Vec<PairEffect> {
        let Some(f1) = parse_flight1(b) else {
            return self.fail_row(FailureId::P05);
        };
        if f1.mode != self.mode.byte() {
            return self.fail_row(FailureId::P05);
        }
        let cert = match parse_and_verify_certificate(f1.cert) {
            Ok(c) => c,
            Err(id) => return self.fail_row(id),
        };
        let Some(own) = own_card(ctx) else {
            return self.fail_row(FailureId::P01);
        };
        if !peer_key_ok(cert.card.xwing_ek, &own.ek, ctx.known_bad) {
            return self.fail_row(FailureId::P06);
        }
        if self.mode == Mode::Optical && !all_zero(f1.sas_commit) {
            return self.fail_row(FailureId::P09);
        }
        let (Some(ek_i), Some(peer_cert)) = (boxed(cert.card.xwing_ek), boxed(f1.cert)) else {
            return self.fail(PairFailure::Internal);
        };
        self.peer = Some(Peer {
            ek_i,
            fp_i: cert.fingerprint(),
            sas_commit: *f1.sas_commit,
        });
        self.flight1 = b.to_vec();
        self.state = State::WaitPeer;
        vec![PairEffect::ToPhone(ControllerMsg::PeerCert(peer_cert))]
    }

    /// WaitPeer, PEER_OK: replace guard; encapsulate (draws 1 to 4); draw x_0 (5) and in
    /// sas mode n_R (6); send flight 2.
    fn on_peer_ok(&mut self, replace: bool, ctx: &PairContext<'_>) -> Vec<PairEffect> {
        let Some(mut draws) = self.draws.take() else {
            return self.fail(PairFailure::Internal);
        };
        let Some(peer) = self.peer.as_ref() else {
            return self.fail(PairFailure::Internal);
        };
        let Some(replaces) = replace_guard(ctx, &peer.fp_i, replace) else {
            return self.fail_row(FailureId::P12);
        };
        let Some(own) = own_card(ctx) else {
            return self.fail_row(FailureId::P01);
        };
        // A draw failure is internal; a refused public key is the peer's (flight 1 for the
        // ephemerals, the certificate for the static key).
        enum Step {
            Internal,
            Static,
            Ephemeral,
        }
        let built = (|| -> Result<_, Step> {
            let f1 = parse_flight1(&self.flight1).ok_or(Step::Internal)?;
            let seed = draws
                .draw(R_DRAW_XWING_ENCAPS_S_I.index)
                .map_err(|_| Step::Internal)?;
            let (ct_s_i, ss_s_i) =
                xwing::encaps_derand(&peer.ek_i, &seed).map_err(|_| Step::Static)?;
            let seed = draws
                .draw(R_DRAW_XWING_ENCAPS_EE.index)
                .map_err(|_| Step::Internal)?;
            let (ct_ee, ss_ee) =
                xwing::encaps_derand(f1.epk_xw, &seed).map_err(|_| Step::Ephemeral)?;
            let seed = draws
                .draw(R_DRAW_MLKEM1024_ENCAPS.index)
                .map_err(|_| Step::Internal)?;
            let (ct_1024, ss_1024) =
                mlkem1024::encaps_derand(f1.epk_1024, &seed).map_err(|_| Step::Ephemeral)?;
            let seed = draws
                .draw(R_DRAW_FRODO_ENCAPS.index)
                .map_err(|_| Step::Internal)?;
            let (ct_frodo, ss_frodo) =
                frodo1344::encaps_derand(f1.epk_frodo, &seed).map_err(|_| Step::Ephemeral)?;
            let x_0: SecretBytes<32> = draws.draw(R_DRAW_X0.index).map_err(|_| Step::Internal)?;
            let rk0_r = x25519::public_key(&x_0);
            let n_r: SecretBytes<32> = match self.mode {
                Mode::Sas => draws.draw(R_DRAW_N_R.index).map_err(|_| Step::Internal)?,
                Mode::Optical => {
                    draws.skip(R_DRAW_N_R.index).map_err(|_| Step::Internal)?;
                    SecretBytes::new([0u8; 32])
                }
            };
            let mut n_r_bytes = *n_r.expose();
            let f2 = encode_flight2(
                ctx.own_cert,
                &ct_s_i,
                &ct_ee,
                &ct_1024,
                &ct_frodo,
                &rk0_r,
                &n_r_bytes,
            );
            n_r_bytes.zeroize();
            if f2.len() != FLIGHT2_LEN {
                return Err(Step::Internal);
            }
            Ok((
                f2,
                Encapsulated {
                    ss_s_i,
                    ss_ee,
                    ss_1024,
                    ss_frodo,
                    x_0,
                    n_r,
                    fp_r: own.fp,
                    replaces,
                },
            ))
        })();
        // No randomness is drawn after flight 2: PRK_rng goes now.
        drop(draws);
        let (flight2, enc) = match built {
            Ok(x) => x,
            Err(Step::Internal) => return self.fail(PairFailure::Internal),
            Err(Step::Static) => return self.fail_row(FailureId::P06),
            Err(Step::Ephemeral) => return self.fail_row(FailureId::P05),
        };
        self.enc = Some(Box::new(enc));
        self.flight2 = flight2.clone();
        self.state = State::WaitF3;
        vec![PairEffect::SendFlight(flight2)]
    }

    /// WaitF3, F3: in optical mode n_I zero; in sas mode the commitment opens; decapsulate;
    /// conf_I equals the expected value (constant time). Optical: save Pending; sas: the
    /// SAS to the phone.
    fn on_f3(&mut self, b: &[u8], ctx: &PairContext<'_>) -> Vec<PairEffect> {
        let Some(f3) = parse_flight3(b) else {
            return self.fail_row(FailureId::P05);
        };
        let Some(peer) = self.peer.take() else {
            return self.fail(PairFailure::Internal);
        };
        let Some(mut enc) = self.enc.take() else {
            return self.fail(PairFailure::Internal);
        };
        match self.mode {
            Mode::Optical if !all_zero(f3.n_i) => return self.fail_row(FailureId::P09),
            Mode::Sas if !commitment_opens(&peer.sas_commit, f3.n_i) => {
                return self.fail_row(FailureId::P08)
            }
            _ => {}
        }
        let ss_s_r = xwing::decaps(ctx.own_static, f3.ct_s_r);
        let Some(own) = own_card(ctx) else {
            return self.fail_row(FailureId::P01);
        };
        let result = (|| {
            let f1 = parse_flight1(&self.flight1)?;
            let f2 = parse_flight2(&self.flight2)?;
            let th = transcript_hash(&self.flight1, &self.flight2, f3.head);
            let inputs = RootInputs {
                os: self.os.as_ref(),
                ss_s_r: &ss_s_r,
                ct_s_r: f3.ct_s_r,
                xwing_ek_r: &own.ek[..],
                ss_s_i: &enc.ss_s_i,
                ct_s_i: f2.ct_s_i,
                xwing_ek_i: &peer.ek_i[..],
                ss_ee: &enc.ss_ee,
                ct_ee: f2.ct_ee,
                epk_xw_i: f1.epk_xw,
                ss_1024: &enc.ss_1024,
                ct_1024: f2.ct_1024,
                epk_1024_i: f1.epk_1024,
                ss_frodo: &enc.ss_frodo,
                ct_frodo: f2.ct_frodo,
                epk_frodo_i: f1.epk_frodo,
            };
            let d = derive::derive(self.mode, &peer.fp_i, &own.fp, &th, &inputs).ok()?;
            let shown = match self.mode {
                Mode::Sas => {
                    Some(sas(&self.flight1, &self.flight2, f3.n_i, enc.n_r.expose()).ok()?)
                }
                Mode::Optical => None,
            };
            Some((d, shown, *f2.rk0_r))
        })();
        drop(ss_s_r);
        let Some((d, shown, rk0_r)) = result else {
            return self.fail(PairFailure::Internal);
        };
        if !conf_matches(&d.conf_i, f3.conf_i) {
            return self.fail_row(FailureId::P07);
        }
        let x_0 = take_secret(&mut enc.x_0);
        let (fp_r, replaces) = (enc.fp_r, enc.replaces);
        // The shared secrets and n_R, wiped where they lie.
        drop(enc);
        let confirmed = Box::new(Confirmed {
            session: NewSession {
                role: Role::R,
                fp_i: peer.fp_i,
                fp_r,
                th: d.th,
                trust: self.mode,
                s_0: d.s_0,
                b_init: d.b_init,
                x_0: Some(x_0),
                rk0_r,
                replaces_existing: replaces,
            },
            conf_r: d.conf_r,
        });
        // Every pairing shared secret, os, n_R and the flights are no longer needed.
        self.os = None;
        self.flight1.zeroize();
        self.flight1 = Vec::new();
        self.flight2.zeroize();
        self.flight2 = Vec::new();
        match (self.mode, shown) {
            (Mode::Sas, Some(v)) => {
                self.confirmed = Some(confirmed);
                self.state = State::WaitSas;
                vec![PairEffect::ToPhone(ControllerMsg::SasShow(v))]
            }
            (Mode::Optical, None) => self.save_pending(confirmed),
            _ => self.fail(PairFailure::Internal),
        }
    }

    /// The first half of the saving row: hand the Pending session to the caller and hold
    /// flight 4 until the commit is confirmed.
    fn save_pending(&mut self, mut c: Box<Confirmed>) -> Vec<PairEffect> {
        let session = c.session.take();
        self.flight4 = Some(encode_flight4(c.conf_r.expose()));
        drop(c);
        self.state = State::Committing;
        vec![PairEffect::SavePending(session)]
    }

    /// The second half: the commit succeeded, so flight 4 and RESULT pending go out.
    fn commit_ok(&mut self) -> Vec<PairEffect> {
        let Some(flight4) = self.flight4.take() else {
            return self.fail(PairFailure::Internal);
        };
        self.erase();
        self.state = State::Done;
        vec![
            PairEffect::SendFlight(flight4),
            PairEffect::ToPhone(ControllerMsg::Result(PairResult::Pending)),
        ]
    }
}

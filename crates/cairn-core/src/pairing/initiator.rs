//! The initiator I of §6.4 (spec lines 370 to 393).

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use cairn_primitives::{frodo1344, mlkem1024, xwing, SecretBytes};
use zeroize::Zeroize;

use super::derive::{
    self, conf_matches, sas, sas_commitment, transcript_hash, PairingDraws, RootInputs,
    I_DRAW_FRODO_KEYGEN, I_DRAW_MLKEM1024_KEYGEN, I_DRAW_N_I, I_DRAW_XWING_ENCAPS_S_R,
    I_DRAW_XWING_KEYGEN,
};
use super::flights::{
    classify, encode_flight1, encode_flight3_head, parse_flight1, parse_flight2, parse_flight4,
    FlightKind, FLIGHT1_LEN, FLIGHT2_LEN, FLIGHT3_LEN, FLIGHT4_LEN,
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
    WaitF2,
    WaitPeer,
    WaitSas,
    WaitF4,
    Done,
    Failed,
}

/// The ephemeral secret keys of flight 1, erased once flight 2 is decapsulated.
struct Ephemerals {
    xw: xwing::DecapsKey,
    mlkem: mlkem1024::DecapsKey,
    frodo: frodo1344::DecapsKey,
}

/// What I holds between flight 2 and PEER_OK.
struct Received {
    ss_s_i: SecretBytes<32>,
    ss_ee: SecretBytes<32>,
    ss_1024: SecretBytes<32>,
    ss_frodo: SecretBytes<32>,
    ek_r: Box<[u8; xwing::PK_LEN]>,
    fp_r: Fingerprint,
}

/// What I holds after flight 3 until flight 4.
struct Confirm {
    th: [u8; 32],
    conf_r: SecretBytes<32>,
    s_0: SecretBytes<32>,
    b_init: SecretBytes<32>,
    rk0_r: [u8; 32],
    fp_i: Fingerprint,
    fp_r: Fingerprint,
    replaces: bool,
}

/// One pairing instance on the initiating device. A new START needs a new instance
/// (§6.4: every START creates a fresh instance; one in Done or Failed is discarded).
pub struct Initiator {
    state: State,
    mode: Mode,
    os: Option<SecretBytes<32>>,
    /// `draws`, `eph` and `received` are boxed, as `confirm`, so that taking
    /// them out moves no secret: a move would leave the bytes in this
    /// instance's own block (M7FR-2).
    draws: Option<Box<PairingDraws>>,
    eph: Option<Box<Ephemerals>>,
    n_i: Option<SecretBytes<32>>,
    flight1: Vec<u8>,
    flight2: Vec<u8>,
    received: Option<Box<Received>>,
    /// Boxed, so that taking it out moves no secret.
    confirm: Option<Box<Confirm>>,
    held_f4: Option<Vec<u8>>,
}

impl Default for Initiator {
    fn default() -> Self {
        Self::new()
    }
}

impl Initiator {
    /// A fresh instance in Idle.
    #[must_use]
    pub fn new() -> Self {
        Initiator {
            state: State::Idle,
            mode: Mode::Optical,
            os: None,
            draws: None,
            eph: None,
            n_i: None,
            flight1: Vec::new(),
            flight2: Vec::new(),
            received: None,
            confirm: None,
            held_f4: None,
        }
    }

    /// The §6.4 state name.
    #[must_use]
    pub fn state_name(&self) -> &'static str {
        match self.state {
            State::Idle => "Idle",
            State::WaitF2 => "WaitF2",
            State::WaitPeer => "WaitPeer",
            State::WaitSas => "WaitSas",
            State::WaitF4 => "WaitF4",
            State::Done => "Done",
            State::Failed => "Failed",
        }
    }

    /// The length of the flight this instance accepts next.
    #[must_use]
    pub fn expected_flight_len(&self) -> Option<usize> {
        match self.state {
            State::WaitF2 => Some(FLIGHT2_LEN),
            State::WaitSas | State::WaitF4 => Some(FLIGHT4_LEN),
            _ => None,
        }
    }

    /// Test hook for the §6.3 erasure list: whether any pairing value other than the
    /// returned session is still held (ephemeral keys, shared secrets, `os`, `PRK_rng`,
    /// `n_I`, the confirmation codes, flight buffers).
    #[doc(hidden)]
    #[must_use]
    pub fn holds_secret_material(&self) -> bool {
        self.os.is_some()
            || self.draws.is_some()
            || self.eph.is_some()
            || self.n_i.is_some()
            || self.received.is_some()
            || self.confirm.is_some()
            || self.held_f4.is_some()
            || !self.flight1.is_empty()
            || !self.flight2.is_empty()
    }

    fn erase(&mut self) {
        self.os = None;
        self.draws = None;
        self.eph = None;
        self.n_i = None;
        self.flight1.zeroize();
        self.flight1 = Vec::new();
        self.flight2.zeroize();
        self.flight2 = Vec::new();
        self.received = None;
        self.confirm = None;
        if let Some(mut f) = self.held_f4.take() {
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
                } => self.start(start, node_entropy, ctx),
                _ => reject(),
            },
            State::WaitF2 => match ev {
                E::Flight(b) if classify(b) == Some(FlightKind::F2) => self.on_f2(b, ctx),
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
            State::WaitSas => match ev {
                E::SasOk => match self.held_f4.take() {
                    Some(mut held) => {
                        let out = self.on_f4(&held);
                        held.zeroize();
                        out
                    }
                    None => {
                        self.state = State::WaitF4;
                        Vec::new()
                    }
                },
                E::Flight(b) if classify(b) == Some(FlightKind::F4) => {
                    if self.held_f4.is_some() {
                        self.fail_row(FailureId::P05)
                    } else {
                        self.held_f4 = Some(b.to_vec());
                        Vec::new()
                    }
                }
                E::PeerOk { .. } | E::PeerNo | E::RngFail | E::CommitOk | E::CommitFailed => {
                    reject()
                }
                other => self.fail(unexpected(&other)),
            },
            State::WaitF4 => match ev {
                E::Flight(b) if classify(b) == Some(FlightKind::F4) => self.on_f4(b),
                E::PeerOk { .. }
                | E::PeerNo
                | E::SasOk
                | E::SasNo
                | E::RngFail
                | E::CommitOk
                | E::CommitFailed => reject(),
                other => self.fail(unexpected(&other)),
            },
            State::Done | State::Failed => reject(),
        }
    }

    /// Idle, START: generate the ephemerals (draws 1 to 3), in sas mode draw n_I (4) and
    /// commit to it, send flight 1.
    fn start(
        &mut self,
        start: PairStart,
        node_entropy: Option<SecretBytes<32>>,
        ctx: &PairContext<'_>,
    ) -> Vec<PairEffect> {
        let Some(node_entropy) = node_entropy else {
            return self.fail_row(FailureId::P10);
        };
        if own_card(ctx).is_none() {
            return self.fail_row(FailureId::P01);
        }
        let PairStart {
            mode,
            os,
            phone_entropy,
        } = start;
        self.mode = mode;
        let mut draws = Box::new(PairingDraws::new(&phone_entropy, node_entropy));
        drop(phone_entropy);
        self.os = match mode {
            Mode::Optical => Some(os),
            Mode::Sas => None,
        };
        let built = (|| {
            let (xw, epk_xw) =
                xwing::keygen_derand(&draws.draw(I_DRAW_XWING_KEYGEN.index).ok()?).ok()?;
            let (mlkem, epk_1024) =
                mlkem1024::keygen_derand(&draws.draw(I_DRAW_MLKEM1024_KEYGEN.index).ok()?).ok()?;
            let (frodo, epk_frodo) =
                frodo1344::keygen_derand(&draws.draw(I_DRAW_FRODO_KEYGEN.index).ok()?).ok()?;
            let (n_i, commit) = match mode {
                Mode::Sas => {
                    let n_i: SecretBytes<32> = draws.draw(I_DRAW_N_I.index).ok()?;
                    let c = sas_commitment(n_i.expose());
                    (Some(n_i), c)
                }
                Mode::Optical => {
                    draws.skip(I_DRAW_N_I.index).ok()?;
                    (None, [0u8; 32])
                }
            };
            let f1 = encode_flight1(
                mode.byte(),
                ctx.own_cert,
                &epk_xw,
                &epk_1024,
                &epk_frodo,
                &commit,
            );
            let eph = Box::new(Ephemerals { xw, mlkem, frodo });
            (f1.len() == FLIGHT1_LEN).then_some((eph, n_i, f1))
        })();
        let Some((eph, n_i, flight1)) = built else {
            return self.fail(PairFailure::Internal);
        };
        self.draws = Some(draws);
        self.eph = Some(eph);
        self.n_i = n_i;
        self.flight1 = flight1.clone();
        self.state = State::WaitF2;
        vec![PairEffect::SendFlight(flight1)]
    }

    /// WaitF2, F2: cert_R valid; its key not I's own and not known-bad; in optical mode
    /// n_R zero; decapsulate. Then PEER_CERT to the phone.
    fn on_f2(&mut self, b: &[u8], ctx: &PairContext<'_>) -> Vec<PairEffect> {
        let Some(f2) = parse_flight2(b) else {
            return self.fail_row(FailureId::P05);
        };
        let cert = match parse_and_verify_certificate(f2.cert) {
            Ok(c) => c,
            Err(id) => return self.fail_row(id),
        };
        let Some(own) = own_card(ctx) else {
            return self.fail_row(FailureId::P01);
        };
        if !peer_key_ok(cert.card.xwing_ek, &own.ek, ctx.known_bad) {
            return self.fail_row(FailureId::P06);
        }
        if self.mode == Mode::Optical && !all_zero(f2.n_r) {
            return self.fail_row(FailureId::P09);
        }
        let Some(eph) = self.eph.take() else {
            return self.fail(PairFailure::Internal);
        };
        let ss_s_i = xwing::decaps(ctx.own_static, f2.ct_s_i);
        let ss_ee = xwing::decaps(&eph.xw, f2.ct_ee);
        let ss_1024 = mlkem1024::decaps(&eph.mlkem, f2.ct_1024);
        let ss_frodo = frodo1344::decaps(&eph.frodo, f2.ct_frodo);
        drop(eph);
        let Ok(ss_frodo) = ss_frodo else {
            return self.fail_row(FailureId::P07);
        };
        let (Some(ek_r), Some(peer_cert)) = (boxed(cert.card.xwing_ek), boxed(f2.cert)) else {
            return self.fail(PairFailure::Internal);
        };
        self.received = Some(Box::new(Received {
            ss_s_i,
            ss_ee,
            ss_1024,
            ss_frodo,
            ek_r,
            fp_r: cert.fingerprint(),
        }));
        self.flight2 = b.to_vec();
        self.state = State::WaitPeer;
        vec![PairEffect::ToPhone(ControllerMsg::PeerCert(peer_cert))]
    }

    /// WaitPeer, PEER_OK: replace guard; encapsulate ct_s_R (draw 5); th, RK0, conf_I;
    /// flight 3; in sas mode th12, the SAS and SAS_SHOW.
    fn on_peer_ok(&mut self, replace: bool, ctx: &PairContext<'_>) -> Vec<PairEffect> {
        let Some(rec) = self.received.take() else {
            return self.fail(PairFailure::Internal);
        };
        let Some(replaces) = replace_guard(ctx, &rec.fp_r, replace) else {
            return self.fail_row(FailureId::P12);
        };
        let Some(own) = own_card(ctx) else {
            return self.fail_row(FailureId::P01);
        };
        let seed = match self
            .draws
            .as_mut()
            .map(|d| d.draw(I_DRAW_XWING_ENCAPS_S_R.index))
        {
            Some(Ok(s)) => s,
            _ => return self.fail(PairFailure::Internal),
        };
        // No randomness is drawn after flight 3: PRK_rng goes now.
        self.draws = None;
        let Ok((ct_s_r, ss_s_r)) = xwing::encaps_derand(&rec.ek_r, &seed) else {
            return self.fail_row(FailureId::P06);
        };
        drop(seed);
        let mut n_i = match (&self.n_i, self.mode) {
            (Some(n), Mode::Sas) => *n.expose(),
            _ => [0u8; 32],
        };
        let head = encode_flight3_head(&ct_s_r, &n_i);
        let result = (|| {
            let f1 = parse_flight1(&self.flight1)?;
            let f2 = parse_flight2(&self.flight2)?;
            let th = transcript_hash(&self.flight1, &self.flight2, &head);
            let inputs = RootInputs {
                os: self.os.as_ref(),
                ss_s_r: &ss_s_r,
                ct_s_r: &ct_s_r,
                xwing_ek_r: &rec.ek_r[..],
                ss_s_i: &rec.ss_s_i,
                ct_s_i: f2.ct_s_i,
                xwing_ek_i: &own.ek[..],
                ss_ee: &rec.ss_ee,
                ct_ee: f2.ct_ee,
                epk_xw_i: f1.epk_xw,
                ss_1024: &rec.ss_1024,
                ct_1024: f2.ct_1024,
                epk_1024_i: f1.epk_1024,
                ss_frodo: &rec.ss_frodo,
                ct_frodo: f2.ct_frodo,
                epk_frodo_i: f1.epk_frodo,
            };
            let d = derive::derive(self.mode, &own.fp, &rec.fp_r, &th, &inputs).ok()?;
            let shown = match self.mode {
                Mode::Sas => Some(sas(&self.flight1, &self.flight2, &n_i, f2.n_r).ok()?),
                Mode::Optical => None,
            };
            Some((d, shown, *f2.rk0_r))
        })();
        n_i.zeroize();
        drop(ss_s_r);
        let Some((d, shown, rk0_r)) = result else {
            return self.fail(PairFailure::Internal);
        };
        let mut flight3 = head;
        flight3.extend_from_slice(d.conf_i.expose());
        if flight3.len() != FLIGHT3_LEN {
            return self.fail(PairFailure::Internal);
        }
        let fp_r = rec.fp_r;
        self.confirm = Some(Box::new(Confirm {
            th: d.th,
            conf_r: d.conf_r,
            s_0: d.s_0,
            b_init: d.b_init,
            rk0_r,
            fp_i: own.fp,
            fp_r,
            replaces,
        }));
        // Every pairing shared secret, os, n_I and the flights are no longer needed.
        self.os = None;
        drop(rec);
        self.n_i = None;
        self.flight1.zeroize();
        self.flight1 = Vec::new();
        self.flight2.zeroize();
        self.flight2 = Vec::new();
        let mut out = vec![PairEffect::SendFlight(flight3)];
        match shown {
            Some(v) => {
                out.push(PairEffect::ToPhone(ControllerMsg::SasShow(v)));
                self.state = State::WaitSas;
            }
            None => self.state = State::WaitF4,
        }
        out
    }

    /// WaitF4, F4: conf_R equals the expected value (constant time) → Done.
    fn on_f4(&mut self, b: &[u8]) -> Vec<PairEffect> {
        let Some(f4) = parse_flight4(b) else {
            return self.fail_row(FailureId::P05);
        };
        let Some(mut c) = self.confirm.take() else {
            return self.fail(PairFailure::Internal);
        };
        if !conf_matches(&c.conf_r, f4.conf_r) {
            drop(c);
            return self.fail_row(FailureId::P07);
        }
        let (fp_r, replaces) = (c.fp_r, c.replaces);
        let session = NewSession {
            role: Role::I,
            fp_i: c.fp_i,
            fp_r,
            th: c.th,
            trust: self.mode,
            s_0: take_secret(&mut c.s_0),
            b_init: take_secret(&mut c.b_init),
            x_0: None,
            rk0_r: c.rk0_r,
            replaces_existing: replaces,
        };
        // conf_R and what is left of the rest, wiped where it lies.
        drop(c);
        self.erase();
        self.state = State::Done;
        // Room for every effect: a vector that moved would free the old buffer
        // with the session's secrets still in it (R10).
        let mut out = Vec::with_capacity(4);
        out.push(PairEffect::SavePaired(session));
        if replaces {
            out.push(PairEffect::EraseOldSession(fp_r));
        }
        out.push(PairEffect::ToPhone(ControllerMsg::Result(
            PairResult::Paired,
        )));
        out.push(PairEffect::SendHello);
        out
    }
}

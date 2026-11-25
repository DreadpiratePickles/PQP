//! Both pairing modes end to end in memory: equal th, S_0 and B_init; I Paired, R
//! Pending; the §6.5 draws by index; the SAS; any split of the pairing-link stream; and
//! no flight 4 when R's commit fails (P-15).
#![cfg(feature = "pairing")]

mod pairing_support;

use cairn_core::controller::Mode;
use cairn_core::pairing::derive::{sas, sas_commitment, PairingDraws};
use cairn_core::pairing::flights::{
    link_record, parse_flight1, parse_flight2, parse_flight3, FlightReader, FLIGHT1_LEN,
    FLIGHT2_LEN, FLIGHT3_LEN, FLIGHT4_LEN,
};
use cairn_core::pairing::{feed_link, Initiator, PairEffect, PairEvent, PairMachine, Responder};
use cairn_core::{FailureId, FullSeed, Role};
use cairn_primitives::{frodo1344, mlkem1024, x25519, xwing, SecretBytes};
use pairing_support::run::{
    describe, failed, honest, i_start, nodes, r_start, run_honest, sent_flight, take_session, Node,
    I_NODE_ENTROPY, I_PHONE_ENTROPY, R_NODE_ENTROPY, R_PHONE_ENTROPY,
};

#[test]
fn both_modes_end_to_end() {
    for mode in [Mode::Optical, Mode::Sas] {
        let (i, r) = nodes();
        let h = run_honest(mode, &i, &r);
        let (a, b) = (&h.i_session, &h.r_session);
        assert_eq!(a.role, Role::I);
        assert_eq!(b.role, Role::R);
        assert_eq!(a.th, b.th);
        assert_eq!(a.s_0, b.s_0);
        assert_eq!(a.b_init, b.b_init);
        assert_eq!(a.fp_i, i.fp());
        assert_eq!(a.fp_r, r.fp());
        assert_eq!((b.fp_i, b.fp_r), (a.fp_i, a.fp_r));
        assert_eq!(a.trust, mode);
        assert_eq!(b.trust, mode);
        assert_eq!(a.rk0_r, b.rk0_r);
        assert!(a.x_0.is_none());
        let x_0 = b.x_0.as_ref().expect("R holds x_0");
        assert_eq!(x25519::public_key(x_0), b.rk0_r);
        assert!(!a.replaces_existing && !b.replaces_existing);
        assert_eq!(a.peer(), r.fp());
        assert_eq!(b.peer(), i.fp());
        match mode {
            Mode::Optical => assert_eq!((h.i_sas, h.r_sas), (None, None)),
            Mode::Sas => {
                assert!(h.i_sas.is_some());
                assert_eq!(h.i_sas, h.r_sas);
            }
        }
        // The recorded run is the same run: pairing is reproducible from its entropy.
        let again = honest(mode);
        assert_eq!(
            (&h.f1, &h.f2, &h.f3, &h.f4),
            (&again.f1, &again.f2, &again.f3, &again.f4)
        );
        // Flight sizes.
        assert_eq!(
            [h.f1.len(), h.f2.len(), h.f3.len(), h.f4.len()],
            [FLIGHT1_LEN, FLIGHT2_LEN, FLIGHT3_LEN, FLIGHT4_LEN]
        );
    }
    // The two modes give different roots.
    assert_ne!(
        honest(Mode::Optical).i_session.s_0,
        honest(Mode::Sas).i_session.s_0
    );
}

/// Adjusted for M7 (`into_parts` and `LaterSecrets` are removed): the mapping
/// is now into the `FullSeed` of `establish_full`, field by field. Every
/// assertion on the epoch-0 fields is kept; `b_init`, `x_0` and `X_0` are added.
#[test]
fn new_session_maps_to_a_full_seed() {
    let (i, r) = nodes();
    let mut h = run_honest(Mode::Optical, &i, &r);
    let th = h.i_session.th;
    let (fp_i, fp_r) = (h.i_session.fp_i, h.i_session.fp_r);
    let s0 = SecretBytes::new(*h.i_session.s_0.expose());
    let b_init = SecretBytes::new(*h.i_session.b_init.expose());
    let FullSeed {
        role,
        s0: got,
        th: got_th,
        fp_i: a,
        fp_r: b,
        x0_public,
        x0_secret,
        b_init: got_b,
    } = h.i_session.take_seed();
    assert_eq!((role, got_th, a, b), (Role::I, th, fp_i, fp_r));
    assert_eq!(got, s0);
    assert_eq!(got_b, b_init);
    assert!(x0_secret.is_none());
    assert_eq!(x0_public, h.i_session.rk0_r);
    // What was taken is gone from where it lay (R10).
    let zero = SecretBytes::new([0; 32]);
    assert_eq!(h.i_session.s_0, zero);
    assert_eq!(h.i_session.b_init, zero);

    let seed = h.r_session.take_seed();
    assert_eq!((seed.role, seed.fp_i, seed.fp_r), (Role::R, fp_i, fp_r));
    assert_eq!(seed.th, th);
    assert_eq!(seed.s0, s0);
    assert_eq!(seed.b_init, b_init);
    assert_eq!(seed.x0_public, x0_public);
    let x0 = seed.x0_secret.expect("R holds x_0");
    assert_eq!(x25519::public_key(&x0), x0_public);
    assert_eq!(h.r_session.s_0, zero);
    assert_eq!(h.r_session.b_init, zero);
    assert_eq!(h.r_session.x_0, Some(zero));
}

fn draws(phone: [u8; 32], node: [u8; 32]) -> PairingDraws {
    PairingDraws::new(&SecretBytes::new(phone), SecretBytes::new(node))
}

#[test]
fn flights_are_built_from_the_draw_table() {
    let (i, r) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        let f1 = parse_flight1(&h.f1).unwrap();
        let f2 = parse_flight2(&h.f2).unwrap();
        let f3 = parse_flight3(&h.f3).unwrap();
        // I: 1 X-Wing keygen, 2 ML-KEM-1024 keygen, 3 FrodoKEM keygen, 4 n_I (sas only),
        // 5 X-Wing encapsulation to R's static key (index 5 in both modes).
        let mut d = draws(I_PHONE_ENTROPY, I_NODE_ENTROPY);
        let (_, pk) = xwing::keygen_derand(&d.draw(1).unwrap()).unwrap();
        assert_eq!(f1.epk_xw, &pk);
        let (_, pk) = mlkem1024::keygen_derand(&d.draw(2).unwrap()).unwrap();
        assert_eq!(f1.epk_1024, &pk);
        let (_, pk) = frodo1344::keygen_derand(&d.draw(3).unwrap()).unwrap();
        assert_eq!(f1.epk_frodo, &pk[..]);
        if mode == Mode::Sas {
            let n_i: SecretBytes<32> = d.draw(4).unwrap();
            assert_eq!(f1.sas_commit, &sas_commitment(n_i.expose()));
            assert_eq!(f3.n_i, n_i.expose());
        }
        let (ct, _) = xwing::encaps_derand(&r.dev.ek, &d.draw(5).unwrap()).unwrap();
        assert_eq!(f3.ct_s_r, &ct);
        // R: 1 to I's static key, 2 to epk_xw_I, 3 ML-KEM-1024, 4 FrodoKEM, 5 x_0, 6 n_R.
        let mut d = draws(R_PHONE_ENTROPY, R_NODE_ENTROPY);
        let (ct, _) = xwing::encaps_derand(&i.dev.ek, &d.draw(1).unwrap()).unwrap();
        assert_eq!(f2.ct_s_i, &ct);
        let (ct, _) = xwing::encaps_derand(f1.epk_xw, &d.draw(2).unwrap()).unwrap();
        assert_eq!(f2.ct_ee, &ct);
        let (ct, _) = mlkem1024::encaps_derand(f1.epk_1024, &d.draw(3).unwrap()).unwrap();
        assert_eq!(f2.ct_1024, &ct);
        let (ct, _) = frodo1344::encaps_derand(f1.epk_frodo, &d.draw(4).unwrap()).unwrap();
        assert_eq!(f2.ct_frodo, &ct[..]);
        let x_0: SecretBytes<32> = d.draw(5).unwrap();
        assert_eq!(f2.rk0_r, &x25519::public_key(&x_0));
        match mode {
            Mode::Sas => {
                let n_r: SecretBytes<32> = d.draw(6).unwrap();
                assert_eq!(f2.n_r, n_r.expose());
            }
            Mode::Optical => assert_eq!(f2.n_r, &[0u8; 32]),
        }
    }
}

#[test]
fn sas_shown_is_over_flights_1_and_2() {
    let h = honest(Mode::Sas);
    let f2 = parse_flight2(&h.f2).unwrap();
    let f3 = parse_flight3(&h.f3).unwrap();
    assert_eq!(h.i_sas, Some(sas(&h.f1, &h.f2, f3.n_i, f2.n_r).unwrap()));
    assert!(h.i_sas.unwrap() < 1_000_000);
}

#[test]
fn a_tampered_flight_1_changes_both_sides_views() {
    // An attacker who changes sas_commit in flight 1 changes R's th12 and th: R's SAS is
    // then over a flight 1 I never sent, and the commitment does not open (P-08).
    let (_, r) = nodes();
    let h = honest(Mode::Sas);
    let mut f1 = h.f1.clone();
    let last = f1.len() - 1;
    f1[last] ^= 1;
    let mut m = Responder::new();
    let _ = r.with(|c| m.on_event(r_start(Mode::Sas), c));
    let _ = r.with(|c| m.on_event(PairEvent::Flight(&f1), c));
    let _ = r.with(|c| m.on_event(PairEvent::PeerOk { replace: false }, c));
    let e = r.with(|c| m.on_event(PairEvent::Flight(&h.f3), c));
    assert_eq!(describe(&e), failed(FailureId::P08));
}

/// Moves flights between I and R through the pairing link, split into pieces by `seed`,
/// and checks the reader never buffers more than the flight it expects.
struct Link {
    seed: u64,
}

impl Link {
    fn next(&mut self) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed
    }

    fn deliver<M: PairMachine>(
        &mut self,
        flight: &[u8],
        reader: &mut FlightReader,
        m: &mut M,
        node: &Node,
    ) -> Vec<PairEffect> {
        let record = link_record(flight);
        let mut out = Vec::new();
        let mut at = 0;
        while at < record.len() {
            let step = match self.next() % 3 {
                0 => 1 + (self.next() % 6) as usize,
                1 => 1 + (self.next() % 700) as usize,
                _ => 1 + (self.next() % 20000) as usize,
            };
            let end = (at + step).min(record.len());
            let limit = m.expected_flight_len().unwrap_or(0);
            out.extend(node.with(|c| feed_link(reader, m, c, &record[at..end])));
            assert!(reader.buffered() <= limit.max(flight.len()));
            assert!(reader.buffered() <= flight.len());
            at = end;
        }
        out
    }
}

#[test]
fn any_split_of_the_pairing_link_gives_the_same_pairing() {
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        for seed in 1..=4u64 {
            let (i, r) = nodes();
            let mut link = Link {
                seed: seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1,
            };
            let (mut ri, mut rr) = (FlightReader::new(), FlightReader::new());
            let mut im = Initiator::new();
            let mut rm = Responder::new();
            let f1 = sent_flight(&i.with(|c| im.on_event(i_start(mode), c))).unwrap();
            let _ = r.with(|c| rm.on_event(r_start(mode), c));
            let e = link.deliver(&f1, &mut rr, &mut rm, &r);
            assert_eq!(describe(&e), ["ToPhone(PeerCert)"]);
            let f2 = sent_flight(&r.with(|c| rm.on_event(PairEvent::PeerOk { replace: false }, c)))
                .unwrap();
            let e = link.deliver(&f2, &mut ri, &mut im, &i);
            assert_eq!(describe(&e), ["ToPhone(PeerCert)"]);
            let f3 = sent_flight(&i.with(|c| im.on_event(PairEvent::PeerOk { replace: false }, c)))
                .unwrap();
            let mut e = link.deliver(&f3, &mut rr, &mut rm, &r);
            if mode == Mode::Sas {
                e = r.with(|c| rm.on_event(PairEvent::SasOk, c));
                let _ = i.with(|c| im.on_event(PairEvent::SasOk, c));
            }
            let r_session = take_session(e).unwrap();
            let f4 = sent_flight(&r.with(|c| rm.on_event(PairEvent::CommitOk, c))).unwrap();
            let e = link.deliver(&f4, &mut ri, &mut im, &i);
            assert_eq!(describe(&e), ["SavePaired", "ToPhone(Paired)", "SendHello"]);
            assert_eq!((&f1, &f2, &f3, &f4), (&h.f1, &h.f2, &h.f3, &h.f4));
            assert_eq!(r_session.th, h.r_session.th);
            assert_eq!(take_session(e).unwrap().s_0, h.i_session.s_0);
        }
    }
}

#[test]
fn many_splits_of_flight_1_into_a_responder() {
    let h = honest(Mode::Optical);
    for seed in 1..=40u64 {
        let (_, r) = nodes();
        let mut link = Link {
            seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
        };
        let mut reader = FlightReader::new();
        let mut m = Responder::new();
        let _ = r.with(|c| m.on_event(r_start(Mode::Optical), c));
        let e = link.deliver(&h.f1, &mut reader, &mut m, &r);
        assert_eq!(describe(&e), ["ToPhone(PeerCert)"], "seed {seed}");
    }
}

#[test]
fn a_wrong_length_record_fails_before_buffering() {
    let (i, _) = nodes();
    let mut m = Initiator::new();
    let _ = i.with(|c| m.on_event(i_start(Mode::Optical), c));
    let mut reader = FlightReader::new();
    // A flight-1-sized record where flight 2 is expected.
    let mut record = (FLIGHT1_LEN as u32).to_be_bytes().to_vec();
    record.extend_from_slice(&[0x11; 64]);
    let e = i.with(|c| feed_link(&mut reader, &mut m, c, &record));
    assert_eq!(describe(&e), failed(FailureId::P05));
    assert_eq!(reader.buffered(), 0);
    assert_eq!(m.state_name(), "Failed");
    // A record of the right length but the wrong type is BAD after it is read.
    let mut m = Initiator::new();
    let _ = i.with(|c| m.on_event(i_start(Mode::Optical), c));
    let mut reader = FlightReader::new();
    let mut fake = honest(Mode::Optical).f2.clone();
    fake[0] = 0x11;
    let e = i.with(|c| feed_link(&mut reader, &mut m, c, &link_record(&fake)));
    assert_eq!(describe(&e), failed(FailureId::P05));
}

#[test]
fn p15_r_emits_nothing_for_flight_4_when_the_commit_fails() {
    for mode in [Mode::Optical, Mode::Sas] {
        let (i, r) = nodes();
        let h = honest(mode);
        let mut im = pairing_support::run::initiator_at(mode, "WaitF4", &i);
        let mut rm = pairing_support::run::responder_at(mode, "Committing", &r);
        let e = r.with(|c| rm.on_event(PairEvent::CommitFailed, c));
        assert_eq!(describe(&e), failed(FailureId::P15));
        assert!(sent_flight(&e).is_none());
        // I never gets flight 4; whatever else it is fed, it does not reach Done.
        let e = i.with(|c| im.on_event(PairEvent::Bad, c));
        assert_eq!(describe(&e), failed(FailureId::P05));
        assert_eq!(im.state_name(), "Failed");
        let _ = h;
    }
}

#[test]
fn flight_4_is_released_only_after_the_commit() {
    for mode in [Mode::Optical, Mode::Sas] {
        let (_, r) = nodes();
        let mut m = pairing_support::run::responder_at(mode, "Committing", &r);
        // Any event other than the commit result releases nothing.
        for ev in [PairEvent::SasOk, PairEvent::Bad, PairEvent::Cancel] {
            let e = r.with(|c| m.on_event(ev, c));
            assert!(sent_flight(&e).is_none());
        }
        let e = r.with(|c| m.on_event(PairEvent::CommitOk, c));
        assert_eq!(describe(&e), ["SendFlight(0x14)", "ToPhone(Pending)"]);
    }
}

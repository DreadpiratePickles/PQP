//! The two §6.4 state machines: every row of both tables (spec lines 370 to 419), the
//! P-rows they reach, the replace guard, own and known-bad keys, and erasure.
#![cfg(feature = "pairing")]

mod pairing_support;

use cairn_core::controller::Mode;
use cairn_core::pairing::{Initiator, PairEvent, PairFailure, Responder};
use cairn_core::FailureId;
use pairing_support::off;
use pairing_support::run::{
    describe, failed, failed_with, honest, i_start, initiator_at, nodes, r_start, reject,
    responder_at, start, take_session, Honest, Node, I_PHONE_ENTROPY, R_PHONE_ENTROPY,
};

const ALL: [&str; 12] = [
    "START", "F1", "F2", "F3", "F4", "BAD", "CANCEL", "PEER_OK", "PEER_NO", "SAS_OK", "SAS_NO",
    "RNG_FAIL",
];

fn event<'a>(name: &str, mode: Mode, h: &'a Honest) -> PairEvent<'a> {
    match name {
        "START" => i_start(mode),
        "F1" => PairEvent::Flight(&h.f1),
        "F2" => PairEvent::Flight(&h.f2),
        "F3" => PairEvent::Flight(&h.f3),
        "F4" => PairEvent::Flight(&h.f4),
        "BAD" => PairEvent::Bad,
        "CANCEL" => PairEvent::Cancel,
        "PEER_OK" => PairEvent::PeerOk { replace: false },
        "PEER_NO" => PairEvent::PeerNo,
        "SAS_OK" => PairEvent::SasOk,
        "SAS_NO" => PairEvent::SasNo,
        "RNG_FAIL" => PairEvent::RngFail,
        "BAD_CONTROLLER" => PairEvent::BadController,
        "COMMIT_OK" => PairEvent::CommitOk,
        "COMMIT_FAILED" => PairEvent::CommitFailed,
        _ => panic!("{name}"),
    }
}

/// The failure a "none"-guard Fail row reports for each event.
fn fail_for(name: &str) -> Vec<String> {
    match name {
        "START" => failed_with(PairFailure::Restarted),
        "CANCEL" => failed_with(PairFailure::Cancelled),
        "PEER_NO" => failed(FailureId::P04),
        "SAS_NO" => failed(FailureId::P08),
        "RNG_FAIL" => failed(FailureId::P10),
        "BAD_CONTROLLER" => failed(FailureId::P11),
        "COMMIT_FAILED" => failed(FailureId::P15),
        _ => failed(FailureId::P05),
    }
}

enum Role {
    I,
    R,
}

/// Checks the rows of one state: `rejects` leave the state unchanged with a Reject;
/// `fails` move to Failed with the row's failure and leave no secret behind.
fn check_rows(role: Role, mode: Mode, state: &str, rejects: &[&str], fails: &[&str]) {
    let (i, r) = nodes();
    let h = honest(mode);
    // All rejects on one machine, in a row: each must change nothing.
    match role {
        Role::I => {
            let mut m = initiator_at(mode, state, &i);
            for name in rejects {
                let e = i.with(|c| m.on_event(event(name, mode, h), c));
                assert_eq!(describe(&e), reject(), "I {state} {name}");
                assert_eq!(m.state_name(), state, "I {state} {name}");
            }
        }
        Role::R => {
            let mut m = responder_at(mode, state, &r);
            for name in rejects {
                let e = r.with(|c| m.on_event(event(name, mode, h), c));
                assert_eq!(describe(&e), reject(), "R {state} {name}");
                assert_eq!(m.state_name(), state, "R {state} {name}");
            }
        }
    }
    for name in fails {
        match role {
            Role::I => {
                let mut m = initiator_at(mode, state, &i);
                let e = i.with(|c| m.on_event(event(name, mode, h), c));
                assert_eq!(describe(&e), fail_for(name), "I {state} {name}");
                assert_eq!(m.state_name(), "Failed", "I {state} {name}");
                assert!(!m.holds_secret_material(), "I {state} {name}");
            }
            Role::R => {
                let mut m = responder_at(mode, state, &r);
                let e = r.with(|c| m.on_event(event(name, mode, h), c));
                assert_eq!(describe(&e), fail_for(name), "R {state} {name}");
                assert_eq!(m.state_name(), "Failed", "R {state} {name}");
                assert!(!m.holds_secret_material(), "R {state} {name}");
            }
        }
    }
}

fn without<'a>(names: &[&'a str]) -> Vec<&'a str> {
    ALL.iter().copied().filter(|n| !names.contains(n)).collect()
}

// ---- Initiator table (spec lines 370 to 393) ----

#[test]
fn i_idle_rows() {
    let mut rejects = without(&["START"]);
    rejects.extend(["BAD_CONTROLLER", "COMMIT_OK", "COMMIT_FAILED"]);
    check_rows(Role::I, Mode::Optical, "Idle", &rejects, &[]);
    // START with the RNG test failed: Fail, P-10.
    let (i, _) = nodes();
    let mut m = Initiator::new();
    let e = i.with(|c| m.on_event(start(Mode::Optical, I_PHONE_ENTROPY, None), c));
    assert_eq!(describe(&e), failed(FailureId::P10));
    assert_eq!(m.state_name(), "Failed");
    assert!(!m.holds_secret_material());
}

#[test]
fn i_wait_f2_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::I,
            mode,
            "WaitF2",
            &[
                "PEER_OK",
                "PEER_NO",
                "SAS_OK",
                "SAS_NO",
                "COMMIT_OK",
                "COMMIT_FAILED",
            ],
            &[
                "F1",
                "F3",
                "F4",
                "BAD",
                "START",
                "CANCEL",
                "RNG_FAIL",
                "BAD_CONTROLLER",
            ],
        );
    }
}

#[test]
fn i_wait_peer_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::I,
            mode,
            "WaitPeer",
            &["SAS_OK", "SAS_NO", "COMMIT_OK", "COMMIT_FAILED"],
            &[
                "PEER_NO",
                "F1",
                "F2",
                "F3",
                "F4",
                "BAD",
                "START",
                "CANCEL",
                "RNG_FAIL",
                "BAD_CONTROLLER",
            ],
        );
    }
}

#[test]
fn i_wait_sas_rows() {
    check_rows(
        Role::I,
        Mode::Sas,
        "WaitSas",
        &[
            "PEER_OK",
            "PEER_NO",
            "RNG_FAIL",
            "COMMIT_OK",
            "COMMIT_FAILED",
        ],
        &[
            "SAS_NO",
            "CANCEL",
            "F1",
            "F2",
            "F3",
            "BAD",
            "START",
            "BAD_CONTROLLER",
        ],
    );
}

#[test]
fn i_wait_sas_holds_flight_4() {
    let (i, _) = nodes();
    let h = honest(Mode::Sas);
    // F4 before SAS_OK: held, nothing else.
    let mut m = initiator_at(Mode::Sas, "WaitSas", &i);
    let e = i.with(|c| m.on_event(PairEvent::Flight(&h.f4), c));
    assert!(e.is_empty(), "{:?}", describe(&e));
    assert_eq!(m.state_name(), "WaitSas");
    // SAS_OK with flight 4 held: processed by the WaitF4 rows.
    let e = i.with(|c| m.on_event(PairEvent::SasOk, c));
    assert_eq!(describe(&e), ["SavePaired", "ToPhone(Paired)", "SendHello"]);
    assert_eq!(m.state_name(), "Done");
    assert!(!m.holds_secret_material());
    // A second flight 4 while one is held: Fail.
    let mut m = initiator_at(Mode::Sas, "WaitSas", &i);
    let _ = i.with(|c| m.on_event(PairEvent::Flight(&h.f4), c));
    let e = i.with(|c| m.on_event(PairEvent::Flight(&h.f4), c));
    assert_eq!(describe(&e), failed(FailureId::P05));
    assert!(!m.holds_secret_material());
    // A held flight 4 with a wrong conf_R fails when SAS_OK processes it.
    let mut m = initiator_at(Mode::Sas, "WaitSas", &i);
    let mut bad = h.f4.clone();
    bad[32] ^= 1;
    let _ = i.with(|c| m.on_event(PairEvent::Flight(&bad), c));
    let e = i.with(|c| m.on_event(PairEvent::SasOk, c));
    assert_eq!(describe(&e), failed(FailureId::P07));
    assert_eq!(m.state_name(), "Failed");
    // SAS_OK with nothing held: no action, WaitF4.
    let mut m = initiator_at(Mode::Sas, "WaitSas", &i);
    let e = i.with(|c| m.on_event(PairEvent::SasOk, c));
    assert!(e.is_empty());
    assert_eq!(m.state_name(), "WaitF4");
}

#[test]
fn i_wait_f4_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::I,
            mode,
            "WaitF4",
            &[
                "PEER_OK",
                "PEER_NO",
                "SAS_OK",
                "SAS_NO",
                "RNG_FAIL",
                "COMMIT_OK",
                "COMMIT_FAILED",
            ],
            &["F1", "F2", "F3", "BAD", "START", "CANCEL", "BAD_CONTROLLER"],
        );
    }
}

#[test]
fn i_wait_f4_conf_r() {
    let (i, _) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        let mut m = initiator_at(mode, "WaitF4", &i);
        let mut bad = h.f4.clone();
        bad[1] ^= 0x80;
        let e = i.with(|c| m.on_event(PairEvent::Flight(&bad), c));
        assert_eq!(describe(&e), failed(FailureId::P07), "differs");
        assert!(!m.holds_secret_material());
        // A reflected code: I's own conf_I (public in flight 3) as flight 4 fails.
        let mut m = initiator_at(mode, "WaitF4", &i);
        let mut reflected = vec![0x14];
        reflected.extend_from_slice(&h.f3[h.f3.len() - 32..]);
        let e = i.with(|c| m.on_event(PairEvent::Flight(&reflected), c));
        assert_eq!(describe(&e), failed(FailureId::P07), "reflected");
        // The right one: Done.
        let mut m = initiator_at(mode, "WaitF4", &i);
        let e = i.with(|c| m.on_event(PairEvent::Flight(&h.f4), c));
        assert_eq!(describe(&e), ["SavePaired", "ToPhone(Paired)", "SendHello"]);
        assert_eq!(m.state_name(), "Done");
    }
}

#[test]
fn i_done_and_failed_reject_everything() {
    let mut all: Vec<&str> = ALL.to_vec();
    all.extend(["BAD_CONTROLLER", "COMMIT_OK", "COMMIT_FAILED"]);
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(Role::I, mode, "Done", &all, &[]);
        check_rows(Role::I, mode, "Failed", &all, &[]);
    }
}

// ---- Responder table (spec lines 397 to 419) ----

#[test]
fn r_idle_rows() {
    let mut rejects = without(&["START"]);
    rejects.extend(["BAD_CONTROLLER", "COMMIT_OK", "COMMIT_FAILED"]);
    check_rows(Role::R, Mode::Optical, "Idle", &rejects, &[]);
    let (_, r) = nodes();
    let mut m = Responder::new();
    let e = r.with(|c| m.on_event(start(Mode::Sas, R_PHONE_ENTROPY, None), c));
    assert_eq!(describe(&e), failed(FailureId::P10));
    assert_eq!(m.state_name(), "Failed");
    // START with the test passed: store mode, os and entropy; no output.
    let mut m = Responder::new();
    let e = r.with(|c| m.on_event(r_start(Mode::Optical), c));
    assert!(e.is_empty());
    assert_eq!(m.state_name(), "WaitF1");
    assert!(m.holds_secret_material());
}

#[test]
fn r_wait_f1_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::R,
            mode,
            "WaitF1",
            &[
                "PEER_OK",
                "PEER_NO",
                "SAS_OK",
                "SAS_NO",
                "COMMIT_OK",
                "COMMIT_FAILED",
            ],
            &[
                "F2",
                "F3",
                "F4",
                "BAD",
                "START",
                "CANCEL",
                "RNG_FAIL",
                "BAD_CONTROLLER",
            ],
        );
    }
}

#[test]
fn r_wait_peer_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::R,
            mode,
            "WaitPeer",
            &["SAS_OK", "SAS_NO", "COMMIT_OK", "COMMIT_FAILED"],
            &[
                "PEER_NO",
                "F1",
                "F2",
                "F3",
                "F4",
                "BAD",
                "START",
                "CANCEL",
                "RNG_FAIL",
                "BAD_CONTROLLER",
            ],
        );
    }
}

#[test]
fn r_wait_f3_rows() {
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(
            Role::R,
            mode,
            "WaitF3",
            &[
                "PEER_OK",
                "PEER_NO",
                "SAS_OK",
                "SAS_NO",
                "RNG_FAIL",
                "COMMIT_OK",
                "COMMIT_FAILED",
            ],
            &["F1", "F2", "F4", "BAD", "START", "CANCEL", "BAD_CONTROLLER"],
        );
    }
}

#[test]
fn r_wait_sas_rows() {
    check_rows(
        Role::R,
        Mode::Sas,
        "WaitSas",
        &[
            "PEER_OK",
            "PEER_NO",
            "RNG_FAIL",
            "COMMIT_OK",
            "COMMIT_FAILED",
        ],
        &[
            "SAS_NO",
            "CANCEL",
            "F1",
            "F2",
            "F3",
            "F4",
            "BAD",
            "START",
            "BAD_CONTROLLER",
        ],
    );
}

#[test]
fn r_committing_waits_for_the_commit_only() {
    for mode in [Mode::Optical, Mode::Sas] {
        let mut all: Vec<&str> = ALL.to_vec();
        all.push("BAD_CONTROLLER");
        check_rows(Role::R, mode, "Committing", &all, &[]);
        check_rows(Role::R, mode, "Committing", &[], &["COMMIT_FAILED"]);
    }
}

#[test]
fn r_done_and_failed_reject_everything() {
    let mut all: Vec<&str> = ALL.to_vec();
    all.extend(["BAD_CONTROLLER", "COMMIT_OK", "COMMIT_FAILED"]);
    for mode in [Mode::Optical, Mode::Sas] {
        check_rows(Role::R, mode, "Done", &all, &[]);
        check_rows(Role::R, mode, "Failed", &all, &[]);
    }
}

// ---- Guards and P-rows ----

fn with_cert_in_f2(h: &Honest, cert: &[u8]) -> Vec<u8> {
    let mut f2 = h.f2.clone();
    f2[1..1 + 6655].copy_from_slice(cert);
    f2
}

fn with_cert_in_f1(h: &Honest, cert: &[u8]) -> Vec<u8> {
    let mut f1 = h.f1.clone();
    f1[2..2 + 6655].copy_from_slice(cert);
    f1
}

fn i_on_f2(mode: Mode, i: &Node, f2: &[u8]) -> (Vec<String>, Initiator) {
    let mut m = initiator_at(mode, "WaitF2", i);
    let e = i.with(|c| m.on_event(PairEvent::Flight(f2), c));
    (describe(&e), m)
}

fn r_on_f1(mode: Mode, r: &Node, f1: &[u8]) -> (Vec<String>, Responder) {
    let mut m = responder_at(mode, "WaitF1", r);
    let e = r.with(|c| m.on_event(PairEvent::Flight(f1), c));
    (describe(&e), m)
}

/// Invalid certificates of `dev`, one per §5 check, re-signed so only that check fails.
fn bad_certs(dev: &pairing_support::Device) -> Vec<(Vec<u8>, FailureId)> {
    use pairing_support::resigned;
    let mut ed = dev.cert.clone();
    ed[off::SIG_ED] ^= 1;
    let mut ml = dev.cert.clone();
    ml[off::SIG_MLDSA] ^= 1;
    vec![
        (
            resigned(&dev.phone, &dev.cert, |b| b[off::VERSION] = 2),
            FailureId::P01,
        ),
        (
            resigned(&dev.phone, &dev.cert, |b| b[off::SUITE] = 0),
            FailureId::P01,
        ),
        (
            resigned(&dev.phone, &dev.cert, |b| b[off::IDENTITY_FP] ^= 1),
            FailureId::P02,
        ),
        (ed, FailureId::P03),
        (ml, FailureId::P03),
        (
            resigned(&dev.phone, &dev.cert, |b| {
                b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&u64::MAX.to_be_bytes())
            }),
            FailureId::P04,
        ),
    ]
}

#[test]
fn p01_to_p04_peer_certificate_at_both_roles() {
    let (i, r) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        for (cert, id) in bad_certs(&r.dev) {
            let (e, m) = i_on_f2(mode, &i, &with_cert_in_f2(h, &cert));
            assert_eq!(e, failed(id), "I {mode:?} {id:?}");
            assert!(!m.holds_secret_material());
        }
        for (cert, id) in bad_certs(&i.dev) {
            let (e, m) = r_on_f1(mode, &r, &with_cert_in_f1(h, &cert));
            assert_eq!(e, failed(id), "R {mode:?} {id:?}");
            assert!(!m.holds_secret_material());
        }
    }
}

#[test]
fn p04_phone_rejects_the_peer() {
    let (i, r) = nodes();
    let mut m = initiator_at(Mode::Optical, "WaitPeer", &i);
    let e = i.with(|c| m.on_event(PairEvent::PeerNo, c));
    assert_eq!(describe(&e), failed(FailureId::P04));
    let mut m = responder_at(Mode::Sas, "WaitPeer", &r);
    let e = r.with(|c| m.on_event(PairEvent::PeerNo, c));
    assert_eq!(describe(&e), failed(FailureId::P04));
}

#[test]
fn p06_own_key_and_known_bad() {
    let (mut i, mut r) = nodes();
    let mode = Mode::Optical;
    let h = honest(mode);
    // R's phone certifies I's own static key: I refuses it.
    let mut rp = cairn_sim::phone::Phone::from_seed(pairing_support::run::R_SEED);
    let own_i = rp.issue_certificate(&i.dev.ek, 1, 2);
    let (e, _) = i_on_f2(mode, &i, &with_cert_in_f2(h, &own_i));
    assert_eq!(e, failed(FailureId::P06));
    let mut ip = cairn_sim::phone::Phone::from_seed(pairing_support::run::I_SEED);
    let own_r = ip.issue_certificate(&r.dev.ek, 1, 2);
    let (e, _) = r_on_f1(mode, &r, &with_cert_in_f1(h, &own_r));
    assert_eq!(e, failed(FailureId::P06));
    // Known-bad lists.
    i.known_bad.push(r.dev.ek);
    let (e, _) = i_on_f2(mode, &i, &h.f2);
    assert_eq!(e, failed(FailureId::P06));
    r.known_bad.push(i.dev.ek);
    let (e, _) = r_on_f1(mode, &r, &h.f1);
    assert_eq!(e, failed(FailureId::P06));
}

#[test]
fn p09_optical_mode_zero_fields() {
    let (i, r) = nodes();
    let h = honest(Mode::Optical);
    // sas_commit in flight 1.
    let mut f1 = h.f1.clone();
    *f1.last_mut().unwrap() = 1;
    let (e, _) = r_on_f1(Mode::Optical, &r, &f1);
    assert_eq!(e, failed(FailureId::P09));
    // n_R in flight 2.
    let mut f2 = h.f2.clone();
    *f2.last_mut().unwrap() = 1;
    let (e, _) = i_on_f2(Mode::Optical, &i, &f2);
    assert_eq!(e, failed(FailureId::P09));
    // n_I in flight 3.
    let mut f3 = h.f3.clone();
    f3[1 + 1120] = 1;
    let mut m = responder_at(Mode::Optical, "WaitF3", &r);
    let e = r.with(|c| m.on_event(PairEvent::Flight(&f3), c));
    assert_eq!(describe(&e), failed(FailureId::P09));
    // The honest flights have them zero.
    assert!(h.f1[h.f1.len() - 32..].iter().all(|&b| b == 0));
    assert!(h.f2[h.f2.len() - 32..].iter().all(|&b| b == 0));
    assert!(h.f3[1 + 1120..1 + 1120 + 32].iter().all(|&b| b == 0));
    // In sas mode they are not zero.
    let s = honest(Mode::Sas);
    assert!(s.f1[s.f1.len() - 32..].iter().any(|&b| b != 0));
    assert!(s.f2[s.f2.len() - 32..].iter().any(|&b| b != 0));
}

#[test]
fn r_flight_1_mode_must_equal_the_controller_mode() {
    let (_, r) = nodes();
    // R started in sas mode, flight 1 says optical.
    let (e, _) = r_on_f1(Mode::Sas, &r, &honest(Mode::Optical).f1);
    assert_eq!(e, failed(FailureId::P05));
    let (e, _) = r_on_f1(Mode::Optical, &r, &honest(Mode::Sas).f1);
    assert_eq!(e, failed(FailureId::P05));
}

#[test]
fn p07_conf_i_mismatch_and_p08_commitment() {
    let (_, r) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        let mut f3 = h.f3.clone();
        *f3.last_mut().unwrap() ^= 1;
        let mut m = responder_at(mode, "WaitF3", &r);
        let e = r.with(|c| m.on_event(PairEvent::Flight(&f3), c));
        assert_eq!(describe(&e), failed(FailureId::P07), "{mode:?}");
        assert!(!m.holds_secret_material());
        // A changed ct_s_R decapsulates to another secret: conf_I fails.
        let mut f3 = h.f3.clone();
        f3[10] ^= 1;
        let mut m = responder_at(mode, "WaitF3", &r);
        let e = r.with(|c| m.on_event(PairEvent::Flight(&f3), c));
        assert_eq!(describe(&e), failed(FailureId::P07), "{mode:?} ct");
    }
    // sas mode: an n_I that does not open the commitment.
    let h = honest(Mode::Sas);
    let mut f3 = h.f3.clone();
    f3[1 + 1120] ^= 1;
    let mut m = responder_at(Mode::Sas, "WaitF3", &r);
    let e = r.with(|c| m.on_event(PairEvent::Flight(&f3), c));
    assert_eq!(describe(&e), failed(FailureId::P08));
    // The user rejects the digits.
    let mut m = responder_at(Mode::Sas, "WaitSas", &r);
    let e = r.with(|c| m.on_event(PairEvent::SasNo, c));
    assert_eq!(describe(&e), failed(FailureId::P08));
}

#[test]
fn p10_rng_failure_during_pairing() {
    let (i, r) = nodes();
    let mut m = initiator_at(Mode::Optical, "WaitF2", &i);
    let e = i.with(|c| m.on_event(PairEvent::RngFail, c));
    assert_eq!(describe(&e), failed(FailureId::P10));
    let mut m = responder_at(Mode::Optical, "WaitPeer", &r);
    let e = r.with(|c| m.on_event(PairEvent::RngFail, c));
    assert_eq!(describe(&e), failed(FailureId::P10));
}

#[test]
fn p12_replace_guard_and_contact_limit() {
    for mode in [Mode::Optical, Mode::Sas] {
        let (base_i, base_r) = nodes();
        let r_fp = base_r.fp();
        let i_fp = base_i.fp();
        // (holds the peer, verdict replace, sessions held) -> passes?
        let cases = [
            (true, false, 1, false),
            (true, true, 1, true),
            (true, true, 63, true),
            (true, true, 64, false), // R7-34 default: no free index for the replacement
            (false, false, 63, true),
            (false, false, 64, false), // contact limit, Pending sessions counted by the caller
            (false, true, 64, false),
            (false, true, 0, true),
        ];
        for (holds, replace, held, passes) in cases {
            let (mut i, mut r) = nodes();
            i.sessions_held = held;
            r.sessions_held = held;
            if holds {
                i.holds.push(r_fp);
                r.holds.push(i_fp);
            }
            let label = format!("{mode:?} holds={holds} replace={replace} held={held}");
            let mut im = initiator_at(mode, "WaitPeer", &i);
            let e = i.with(|c| im.on_event(PairEvent::PeerOk { replace }, c));
            let mut rm = responder_at(mode, "WaitPeer", &r);
            let er = r.with(|c| rm.on_event(PairEvent::PeerOk { replace }, c));
            if passes {
                assert_eq!(describe(&e)[0], "SendFlight(0x13)", "I {label}");
                assert_eq!(describe(&er), ["SendFlight(0x12)"], "R {label}");
            } else {
                assert_eq!(describe(&e), failed(FailureId::P12), "I {label}");
                assert_eq!(describe(&er), failed(FailureId::P12), "R {label}");
                assert!(!im.holds_secret_material() && !rm.holds_secret_material());
            }
        }
    }
}

#[test]
fn replacement_erases_the_old_session_only_at_done() {
    let (mut i, _) = nodes();
    let r_fp = nodes().1.fp();
    i.holds.push(r_fp);
    i.sessions_held = 5;
    for mode in [Mode::Optical, Mode::Sas] {
        let h = honest(mode);
        let mut m = initiator_at(mode, "WaitPeer", &i);
        let e = i.with(|c| m.on_event(PairEvent::PeerOk { replace: true }, c));
        assert!(!describe(&e).contains(&"EraseOldSession".to_string()));
        if mode == Mode::Sas {
            let _ = i.with(|c| m.on_event(PairEvent::SasOk, c));
        }
        let e = i.with(|c| m.on_event(PairEvent::Flight(&h.f4), c));
        assert_eq!(
            describe(&e),
            [
                "SavePaired",
                "EraseOldSession",
                "ToPhone(Paired)",
                "SendHello"
            ]
        );
        assert!(e.iter().any(
            |x| matches!(x, cairn_core::pairing::PairEffect::EraseOldSession(fp) if *fp == r_fp)
        ));
        let s = take_session(e).unwrap();
        assert!(s.replaces_existing);
    }
    // R records the replacement in its Pending session; erasure waits for promotion.
    let (_, mut r) = nodes();
    r.holds.push(nodes().0.fp());
    let h = honest(Mode::Optical);
    let mut m = responder_at(Mode::Optical, "WaitPeer", &r);
    let _ = r.with(|c| m.on_event(PairEvent::PeerOk { replace: true }, c));
    let e = r.with(|c| m.on_event(PairEvent::Flight(&h.f3), c));
    assert_eq!(describe(&e), ["SavePending"]);
    assert!(take_session(e).unwrap().replaces_existing);
}

#[test]
fn erasure_at_done_pending_and_failed() {
    let (i, r) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        // While running, secrets are held.
        for state in ["WaitF2", "WaitPeer", "WaitF4"] {
            assert!(
                initiator_at(mode, state, &i).holds_secret_material(),
                "{state}"
            );
        }
        for state in ["WaitF1", "WaitPeer", "WaitF3", "Committing"] {
            assert!(
                responder_at(mode, state, &r).holds_secret_material(),
                "{state}"
            );
        }
        // Done (I Paired, R Pending) and Failed hold none.
        assert!(!initiator_at(mode, "Done", &i).holds_secret_material());
        assert!(!responder_at(mode, "Done", &r).holds_secret_material());
        assert!(!initiator_at(mode, "Failed", &i).holds_secret_material());
        assert!(!responder_at(mode, "Failed", &r).holds_secret_material());
    }
    assert!(initiator_at(Mode::Sas, "WaitSas", &i).holds_secret_material());
    assert!(responder_at(Mode::Sas, "WaitSas", &r).holds_secret_material());
}

#[test]
fn p15_commit_failure_sends_no_flight_4() {
    let (_, r) = nodes();
    for mode in [Mode::Optical, Mode::Sas] {
        let mut m = responder_at(mode, "Committing", &r);
        let e = r.with(|c| m.on_event(PairEvent::CommitFailed, c));
        assert_eq!(describe(&e), failed(FailureId::P15));
        assert!(!describe(&e).iter().any(|d| d.starts_with("SendFlight")));
        assert_eq!(m.state_name(), "Failed");
        assert!(!m.holds_secret_material());
        // Nothing afterwards releases it.
        let e = r.with(|c| m.on_event(PairEvent::CommitOk, c));
        assert_eq!(describe(&e), reject());
    }
}

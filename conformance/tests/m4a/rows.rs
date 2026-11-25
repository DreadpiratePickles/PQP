//! M4a units: the 21 rows of the §9.2 state table (lines 735 to 755 of
//! `docs/spec/cairn-wire-v0.3.md`), each as a pure transition of
//! `cairn_core::ratchet::on_event` (plan 2026-11-21, 4.3 "Split": where a row
//! names a session result, the test asserts the `RatchetEffect` or
//! `RatchetOutcome` field). The committed form of each row is M4b's
//! `m4-s9.2-rows-through-session`.
//!
//! Conventions of this file (rulings in `stages/02_build/loop/m4a/progress.md`):
//! a halt is an `Ok` outcome whose only effect is `Halt(cause)` and that
//! changes nothing; an accepted frame carries one `Deliver`; fields left as
//! they are carry `None`; an event under an epoch without a row of the state
//! is `Err(Reject(M03))`; a Halted state is `Err(Halted)` for every event.

use cairn_core::ratchet::{RatchetEvent, RatchetState, RefuseReason};
use cairn_core::{CoreError, FailureId, ShowError};
use cairn_primitives::x25519;

use crate::support::*;

const C_LIST: [u32; 2] = [6, 7];

fn rx_d(epoch: u32) -> RatchetEvent<'static> {
    RatchetEvent::RxData { epoch }
}

/// Unit `m4-s9.2-ratchet-01` (line 735): Wait/SEND seals DATA under c and
/// stays Wait, whatever the cadence and the queue (the cadence is the turn
/// holder's, line 725).
pub fn m4_s9_2_ratchet_01() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for frames in [0, n - 1, n, u16::MAX] {
            for confirmed in [false, true] {
                let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
                p.queue = queue_with(&[(3, marker32("k3"), confirmed)]);
                let (mut rng, draws) = counted(1);
                let what = format!("Wait c={c} frames={frames} oldest confirmed={confirmed}");
                let o = ok(
                    call(
                        &p,
                        &ctx(false, frames, true),
                        RatchetEvent::Send,
                        Some(&mut rng),
                    ),
                    &what,
                );
                assert_eq!(kinds(&o), vec![Kind::SendData], "{what}");
                assert_no_change(&o, &what);
                assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-02` (line 736): Wait/RX_D(c) and RX_D(c-1) deliver
/// per type and stay Wait. Line 757: at c = 0 the c-1 row does not apply (an
/// event under "epoch -1", wrapped to `u32::MAX`, has no row); an epoch the
/// Wait state holds no chain for (c+1) has no row either.
pub fn m4_s9_2_ratchet_02() {
    for c in C_LIST {
        let f = fix(c);
        let p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
        for epoch in [c, c - 1] {
            let what = format!("Wait c={c} RX_D({epoch})");
            let o = ok(call0(&p, &ctx(false, 0, true), rx_d(epoch)), &what);
            assert_deliver_only(&o, &what);
        }
        for epoch in [c + 1, c - 2] {
            let what = format!("Wait c={c} RX_D({epoch}): no row");
            let e = err(call0(&p, &ctx(false, 0, true), rx_d(epoch)), &what);
            assert_eq!(e, CoreError::Reject(FailureId::M03), "{what}");
        }
    }
    let f = fix(0);
    let p = wait_at(0, f.rk, &f.x_c, f.x_c_pub);
    let o = ok(call0(&p, &ctx(false, 0, true), rx_d(0)), "Wait c=0 RX_D(0)");
    assert_deliver_only(&o, "Wait c=0 RX_D(0)");
    let e = err(
        call0(&p, &ctx(false, 0, true), rx_d(u32::MAX)),
        "Wait c=0 RX_D(-1)",
    );
    assert_eq!(
        e,
        CoreError::Reject(FailureId::M03),
        "line 757: no epoch -1 at c = 0"
    );
}

/// Unit `m4-s9.2-ratchet-03` (line 737): Wait/RX_P(c, X, a) with the guards
/// passing: pops if a = 1, computes `S_(c+1)`, stores X and a, erases `x_c`,
/// `RK_c` and the popped key in that commit, cs := c + 1, delivers the body,
/// Turn. The sending chain is replaced (`Switched`, R7-37 release R2 (i)).
pub fn m4_s9_2_ratchet_03() {
    let k9 = marker32("braid key 9");
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            let f = fix(c);
            let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
            // The receiver must hold the oldest key, confirmed or not (line 723).
            p.queue = queue_with(&[(9, k9, false), (10, marker32("k10"), true)]);
            let (mut rng, draws) = counted(2);
            let what = format!("Wait c={c} RX_P(c, X, {absorb})");
            let o = ok(
                call(
                    &p,
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c,
                        x: &f.x_n_pub,
                        absorb,
                    },
                    Some(&mut rng),
                ),
                &what,
            );
            let absorbed = absorb.then_some((&k9, 9u64));
            assert_stepped_to(&o, c + 1, &s_next(&f, absorbed), &what);
            let mut want = vec![Kind::Stepped(c + 1), Kind::Switched(c + 1), Kind::Deliver];
            if absorb {
                want.push(Kind::Popped(9));
            }
            assert_kinds_set(&o, &want, &what);
            assert_eq!(o.state, Some(RatchetState::Turn), "{what}: next state");
            assert_eq!(o.cs, Some(c + 1), "{what}: cs := c + 1");
            assert_eq!(
                o.peer_x,
                Some((f.x_n_pub, absorb)),
                "{what}: X_(c+1) and a stored"
            );
            assert!(matches!(o.own, Some(None)), "{what}: x_c erased");
            assert_eq!(o.pop, absorb, "{what}: pop iff a = 1");
            assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
        }
    }
}

/// Unit `m4-s9.2-ratchet-04` (line 738): Wait/RX_P(c) with a = 1 and an empty
/// queue halts with R-02, with a zero X25519 output halts with R-03: drop, no
/// body, nothing changed. Both failing: R-02, the first guard of line 737.
/// (An absorb byte outside {0, 1} is M-06 before this row, line 1031; the
/// event's `absorb: bool` cannot carry one.)
pub fn m4_s9_2_ratchet_04() {
    for c in [0u32, 6, 7] {
        let f = fix(c);
        let p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
        let what = format!("Wait c={c} RX_P(c, X, 1), empty queue");
        let o = ok(
            call0(
                &p,
                &ctx(false, 0, true),
                RatchetEvent::RxProposal {
                    epoch: c,
                    x: &f.x_n_pub,
                    absorb: true,
                },
            ),
            &what,
        );
        assert_halt(&o, table(FailureId::R02), &what);
        for zero in zero_dh_points(&f.x_c) {
            for (absorb, queued, cause) in [
                (false, false, FailureId::R03),
                (true, true, FailureId::R03),
                (true, false, FailureId::R02),
            ] {
                let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
                if queued {
                    p.queue = queue_with(&[(2, marker32("k2"), true)]);
                }
                let what = format!("Wait c={c} RX_P(c, zero X, {absorb}) queued={queued}");
                let o = ok(
                    call0(
                        &p,
                        &ctx(false, 0, true),
                        RatchetEvent::RxProposal {
                            epoch: c,
                            x: &zero,
                            absorb,
                        },
                    ),
                    &what,
                );
                assert_halt(&o, table(cause), &what);
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-05` (line 739): Wait/RX_P(c-1) halts with R-01.
pub fn m4_s9_2_ratchet_05() {
    for c in C_LIST {
        for absorb in [false, true] {
            let f = fix(c);
            let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
            p.queue = queue_with(&[(2, marker32("k2"), true)]);
            let what = format!("Wait c={c} RX_P(c-1, X, {absorb})");
            let o = ok(
                call0(
                    &p,
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c - 1,
                        x: &f.x_n_pub,
                        absorb,
                    },
                ),
                &what,
            );
            assert_halt(&o, table(FailureId::R01), &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-06` (line 740, R7-33): Wait at LIMIT refuses every
/// send (`Refuse(WaitingForPeer)`; at session level `Err(Reject(M10))`,
/// shown "waiting for peer", D-15); state unchanged.
pub fn m4_s9_2_ratchet_06() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for frames in [0, n] {
            let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
            p.queue = queue_with(&[(1, marker32("k1"), true)]);
            let (mut rng, draws) = counted(3);
            let what = format!("Wait c={c} LIMIT frames={frames}");
            let o = ok(
                call(
                    &p,
                    &ctx(true, frames, true),
                    RatchetEvent::Send,
                    Some(&mut rng),
                ),
                &what,
            );
            assert_eq!(
                kinds(&o),
                vec![Kind::Refuse(RefuseReason::WaitingForPeer)],
                "{what}"
            );
            assert_no_change(&o, &what);
            assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
        }
    }
}

/// Unit `m4-s9.2-ratchet-07` (line 741): Turn/SEND with the cadence not met
/// seals DATA under c and stays Turn; with the cadence met and the RNG test
/// failed, DATA and the R-04 error (R7-14; `m4-r04-emits-show-error`).
pub fn m4_s9_2_ratchet_07() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for frames in [0, n - 1] {
            for queued in [false, true] {
                let mut p = turn_at(c, f.rk, f.x_c_pub, false);
                if queued {
                    // An unconfirmed oldest key does not meet cadence (b).
                    p.queue = queue_with(&[(5, marker32("k5"), false)]);
                }
                let (mut rng, draws) = counted(4);
                let what = format!("Turn c={c} frames={frames} queued={queued}");
                let o = ok(
                    call(
                        &p,
                        &ctx(false, frames, true),
                        RatchetEvent::Send,
                        Some(&mut rng),
                    ),
                    &what,
                );
                assert_eq!(kinds(&o), vec![Kind::SendData], "{what}");
                assert_no_change(&o, &what);
                assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
            }
        }
        let p = turn_at(c, f.rk, f.x_c_pub, false);
        let what = format!("Turn c={c} cadence met, RNG failed");
        let o = ok(call0(&p, &ctx(false, n, false), RatchetEvent::Send), &what);
        assert_kinds_set(
            &o,
            &[Kind::SendData, Kind::ShowError(ShowError::RatchetRngFailed)],
            &what,
        );
        assert_no_change(&o, &what);
    }
}

/// The proposer's checks of a fresh proposal (lines 742, 706 to 721): the
/// drawn `x_(c+1)` is stored with its public key, which the DATA_RK carries;
/// the test recomputes `S_(c+1)` from the peer's side (`x_c` is the test's).
fn check_proposal(
    o: &cairn_core::ratchet::RatchetOutcome,
    f: &Fix,
    absorbed: Option<(&[u8; 32], u64)>,
    what: &str,
) -> [u8; 32] {
    let own = new_own(o, what);
    assert_eq!(
        x25519::public_key(&own.x),
        own.public,
        "{what}: the stored x is the secret of the stored X"
    );
    assert_eq!(own.absorb, absorbed.is_some(), "{what}: stored absorb");
    let x_next = own.public;
    assert_ne!(x_next, f.x_c_pub, "{what}: a fresh X");
    let dh = x25519::dh(&f.x_c, &x_next).unwrap();
    let s = own_step(&f.rk, dh.expose(), &x_next, &f.x_c_pub, absorbed, f.c + 1);
    assert_stepped_to(o, f.c + 1, &s, what);
    let mut want = vec![
        Kind::Stepped(f.c + 1),
        Kind::SendProposal(x_next, absorbed.is_some()),
    ];
    if let Some((_, e)) = absorbed {
        want.push(Kind::Popped(e));
    }
    assert_kinds_set(o, &want, what);
    assert_eq!(o.state, Some(RatchetState::Proposing), "{what}: next state");
    assert!(
        o.cs.is_none(),
        "{what}: cs stays c until the switch (line 727)"
    );
    assert!(
        o.peer_x.is_none(),
        "{what}: X_c kept for the echo row (line 752)"
    );
    assert_eq!(o.pop, absorbed.is_some(), "{what}: pop iff absorb");
    x_next
}

/// Unit `m4-s9.2-ratchet-08` (line 742): Turn/SEND with the cadence met and
/// the RNG passing: draws `x_(c+1)`, sets absorb from the queue, pops if 1,
/// computes `S_(c+1)` and the epoch c + 1 chains, erases `RK_c` and the
/// popped key, seals DATA_RK under c, Proposing.
pub fn m4_s9_2_ratchet_08() {
    let n = cadence_frames();
    let k4 = marker32("braid key 4");
    for c in [0u32, 6, 7] {
        let f = fix(c);
        // Cadence (a), queue empty: absorb 0.
        let p = turn_at(c, f.rk, f.x_c_pub, false);
        let (mut rng, draws) = counted(5);
        let what = format!("Turn c={c} cadence (a)");
        let o = ok(
            call(&p, &ctx(false, n, true), RatchetEvent::Send, Some(&mut rng)),
            &what,
        );
        check_proposal(&o, &f, None, &what);
        assert!(draws.get() >= 1, "{what}: x_(c+1) drawn from the RNG");
        // Cadence (b), oldest confirmed: absorb 1 with that key.
        let mut p = turn_at(c, f.rk, f.x_c_pub, true);
        p.queue = queue_with(&[(4, k4, true), (5, marker32("k5"), false)]);
        let (mut rng, draws) = counted(6);
        let what = format!("Turn c={c} cadence (b)");
        let o = ok(
            call(&p, &ctx(false, 0, true), RatchetEvent::Send, Some(&mut rng)),
            &what,
        );
        check_proposal(&o, &f, Some((&k4, 4)), &what);
        assert!(draws.get() >= 1, "{what}: x_(c+1) drawn from the RNG");
    }
}

/// Unit `m4-s9.2-ratchet-09` (line 743): Turn/RX_D(c) and RX_D(c-1) deliver
/// and stay Turn; c + 1 has no row in Turn.
pub fn m4_s9_2_ratchet_09() {
    for c in C_LIST {
        let f = fix(c);
        let p = turn_at(c, f.rk, f.x_c_pub, false);
        for epoch in [c, c - 1] {
            let what = format!("Turn c={c} RX_D({epoch})");
            let o = ok(call0(&p, &ctx(false, 0, true), rx_d(epoch)), &what);
            assert_deliver_only(&o, &what);
        }
        let what = format!("Turn c={c} RX_D(c+1): no row");
        let e = err(call0(&p, &ctx(false, 0, true), rx_d(c + 1)), &what);
        assert_eq!(e, CoreError::Reject(FailureId::M03), "{what}");
    }
}

/// Unit `m4-s9.2-ratchet-10` (line 744; M4-F1, e1, e2): Turn/RX_P(c-1, X, a)
/// with X and a equal to the stored ones delivers the body with no ratchet
/// change.
pub fn m4_s9_2_ratchet_10() {
    for c in C_LIST {
        for absorb in [false, true] {
            let f = fix(c);
            let p = turn_at(c, f.rk, f.x_c_pub, absorb);
            let what = format!("Turn c={c} echo RX_P(c-1, X_c, {absorb})");
            let o = ok(
                call0(
                    &p,
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c - 1,
                        x: &f.x_c_pub,
                        absorb,
                    },
                ),
                &what,
            );
            assert_deliver_only(&o, &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-11` (line 745; M4-F1): Turn/RX_P(c-1) with X or a
/// different from the stored ones halts with R-01.
pub fn m4_s9_2_ratchet_11() {
    for c in C_LIST {
        for stored in [false, true] {
            let f = fix(c);
            let p = turn_at(c, f.rk, f.x_c_pub, stored);
            for (x, absorb, case) in [
                (f.x_n_pub, stored, "other X"),
                (f.x_c_pub, !stored, "other absorb"),
                (f.x_n_pub, !stored, "both other"),
            ] {
                let what = format!("Turn c={c} RX_P(c-1) {case}, stored absorb {stored}");
                let o = ok(
                    call0(
                        &p,
                        &ctx(false, 0, true),
                        RatchetEvent::RxProposal {
                            epoch: c - 1,
                            x: &x,
                            absorb,
                        },
                    ),
                    &what,
                );
                assert_halt(&o, table(FailureId::R01), &what);
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-12` (line 746): Turn/RX_P(c) halts with R-01 (the
/// peer may not propose on this party's turn), whatever X and a.
pub fn m4_s9_2_ratchet_12() {
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            let f = fix(c);
            let mut p = turn_at(c, f.rk, f.x_c_pub, false);
            p.queue = queue_with(&[(2, marker32("k2"), true)]);
            for x in [f.x_n_pub, f.x_c_pub] {
                let what = format!("Turn c={c} RX_P(c, X, {absorb})");
                let o = ok(
                    call0(
                        &p,
                        &ctx(false, 0, true),
                        RatchetEvent::RxProposal {
                            epoch: c,
                            x: &x,
                            absorb,
                        },
                    ),
                    &what,
                );
                assert_halt(&o, table(FailureId::R01), &what);
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-13` (line 747, R7-33, R7-12): Turn at LIMIT: the
/// next SEND is the proposal; at c = 2^32 - 1 it refuses
/// (`Refuse(RePairInPerson)`; at session level `Err(EpochLimit)`, D-15).
pub fn m4_s9_2_ratchet_13() {
    for c in [0u32, 6, 7] {
        let f = fix(c);
        let p = turn_at(c, f.rk, f.x_c_pub, false);
        let (mut rng, _) = counted(7);
        let what = format!("Turn c={c} LIMIT, cadence not met");
        let o = ok(
            call(&p, &ctx(true, 0, true), RatchetEvent::Send, Some(&mut rng)),
            &what,
        );
        check_proposal(&o, &f, None, &what);
    }
    // R7-12: c = 2^32 - 1 (u32::MAX, the largest classical epoch, line 696).
    let c = u32::MAX;
    let f = fix(c);
    let p = turn_at(c, f.rk, f.x_c_pub, false);
    let (mut rng, draws) = counted(8);
    let what = "Turn c=2^32-1 LIMIT";
    let o = ok(
        call(&p, &ctx(true, 0, true), RatchetEvent::Send, Some(&mut rng)),
        what,
    );
    assert_eq!(
        kinds(&o),
        vec![Kind::Refuse(RefuseReason::RePairInPerson)],
        "{what}"
    );
    assert_no_change(&o, what);
    assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
}

/// A Proposing party at c with its pending proposal.
fn proposing(f: &Fix, absorb: bool) -> Party {
    // The proposer's own x_(c+1) is f.x_n; it holds RK_(c+1) of its proposal.
    proposing_at(
        f.c,
        marker32(&format!("RK_{}", f.c + 1)),
        (f.x_c_pub, false),
        &f.x_n,
        f.x_n_pub,
        absorb,
    )
}

/// Unit `m4-s9.2-ratchet-14` (line 748, line 727): Proposing/SEND seals DATA_RK
/// with the same X and absorb under c and stays Proposing; nothing drawn,
/// nothing computed.
pub fn m4_s9_2_ratchet_14() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            let f = fix(c);
            for frames in [0, n, u16::MAX] {
                let p = proposing(&f, absorb);
                let (mut rng, draws) = counted(9);
                let what = format!("Proposing c={c} absorb={absorb} frames={frames}");
                let o = ok(
                    call(
                        &p,
                        &ctx(false, frames, true),
                        RatchetEvent::Send,
                        Some(&mut rng),
                    ),
                    &what,
                );
                assert_eq!(
                    kinds(&o),
                    vec![Kind::SendProposal(f.x_n_pub, absorb)],
                    "{what}"
                );
                assert_no_change(&o, &what);
                assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-15` (line 749): Proposing/RX_D(c+1): cs := c + 1,
/// the proposed chain becomes the sending chain (G14), delivers per type,
/// Wait. `x_(c+1)` and `RK_(c+1)` are kept (line 757).
pub fn m4_s9_2_ratchet_15() {
    for c in [0u32, 6, 7] {
        let f = fix(c);
        let p = proposing(&f, false);
        let what = format!("Proposing c={c} RX_D(c+1)");
        let o = ok(call0(&p, &ctx(false, 0, true), rx_d(c + 1)), &what);
        assert_kinds_set(&o, &[Kind::Switched(c + 1), Kind::Deliver], &what);
        assert_eq!(o.state, Some(RatchetState::Wait), "{what}: next state");
        assert_eq!(o.cs, Some(c + 1), "{what}: cs := c + 1");
        assert!(o.rk.is_none(), "{what}: RK_(c+1) kept");
        assert!(
            o.own.is_none(),
            "{what}: x_(c+1) kept until the proposal for c+2"
        );
        assert!(o.peer_x.is_none(), "{what}: peer X unchanged");
        assert!(!o.pop, "{what}: no pop at the switch (line 723)");
        let what = format!("Proposing c={c} RX_D(c+2): no row");
        let e = err(call0(&p, &ctx(false, 0, true), rx_d(c + 2)), &what);
        assert_eq!(e, CoreError::Reject(FailureId::M03), "{what}");
    }
}

/// Unit `m4-s9.2-ratchet-16` (line 750, M4 review e6): Proposing/RX_P(c+1, X,
/// a): cs := c + 1, then the Wait row: Turn at c + 2 when its guards pass,
/// Halted otherwise (with nothing applied, R7-26 (i)).
pub fn m4_s9_2_ratchet_16() {
    let k3 = marker32("braid key 3");
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            // This party proposed c+1 with x_(c+1) = g.x_c; the peer answers
            // with X_(c+2) = g.x_n_pub under c+1; RK_(c+1) = g.rk.
            let g = fix(c + 1);
            let mut p = proposing_at(c, g.rk, (marker32("X_c"), false), &g.x_c, g.x_c_pub, false);
            p.queue = queue_with(&[(3, k3, false)]);
            let what = format!("Proposing c={c} RX_P(c+1, X, {absorb})");
            let o = ok(
                call0(
                    &p,
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c + 1,
                        x: &g.x_n_pub,
                        absorb,
                    },
                ),
                &what,
            );
            let absorbed = absorb.then_some((&k3, 3u64));
            assert_stepped_to(&o, c + 2, &s_next(&g, absorbed), &what);
            let ks = kinds(&o);
            let switches: Vec<u32> = ks
                .iter()
                .filter_map(|k| match k {
                    Kind::Switched(cs) => Some(*cs),
                    _ => None,
                })
                .collect();
            assert_eq!(
                switches.last(),
                Some(&(c + 2)),
                "{what}: last switch to c+2"
            );
            assert!(
                switches.iter().all(|s| *s == c + 1 || *s == c + 2),
                "{what}: switches {switches:?}"
            );
            assert_eq!(
                ks.iter().filter(|k| **k == Kind::Deliver).count(),
                1,
                "{what}: one Deliver"
            );
            assert_eq!(
                ks.iter().filter(|k| matches!(k, Kind::Popped(_))).count(),
                usize::from(absorb),
                "{what}: Popped iff a = 1"
            );
            if absorb {
                assert!(ks.contains(&Kind::Popped(3)), "{what}: Popped(3)");
            }
            assert!(
                !ks.iter().any(|k| matches!(
                    k,
                    Kind::SendData | Kind::SendProposal(..) | Kind::Halt(_) | Kind::Refuse(_)
                )),
                "{what}: effects {ks:?}"
            );
            assert_eq!(o.state, Some(RatchetState::Turn), "{what}: next state");
            assert_eq!(o.cs, Some(c + 2), "{what}: cs := c + 2");
            assert_eq!(
                o.peer_x,
                Some((g.x_n_pub, absorb)),
                "{what}: X_(c+2) stored"
            );
            assert!(matches!(o.own, Some(None)), "{what}: x_(c+1) erased");
            assert_eq!(o.pop, absorb, "{what}: pop iff a = 1");
        }
        // Guards failing: Halted, cs not moved.
        let g = fix(c + 1);
        let base = || proposing_at(c, g.rk, (marker32("X_c"), false), &g.x_c, g.x_c_pub, false);
        let p = base();
        let what = format!("Proposing c={c} RX_P(c+1, X, 1), empty queue");
        let o = ok(
            call0(
                &p,
                &ctx(false, 0, true),
                RatchetEvent::RxProposal {
                    epoch: c + 1,
                    x: &g.x_n_pub,
                    absorb: true,
                },
            ),
            &what,
        );
        assert_halt(&o, table(FailureId::R02), &what);
        for zero in zero_dh_points(&g.x_c) {
            let what = format!("Proposing c={c} RX_P(c+1, zero X, 0)");
            let o = ok(
                call0(
                    &base(),
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c + 1,
                        x: &zero,
                        absorb: false,
                    },
                ),
                &what,
            );
            assert_halt(&o, table(FailureId::R03), &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-17` (line 751): Proposing/RX_D(c) and RX_D(c-1)
/// deliver and stay Proposing.
pub fn m4_s9_2_ratchet_17() {
    for c in C_LIST {
        let f = fix(c);
        let p = proposing(&f, true);
        for epoch in [c, c - 1] {
            let what = format!("Proposing c={c} RX_D({epoch})");
            let o = ok(call0(&p, &ctx(false, 0, true), rx_d(epoch)), &what);
            assert_deliver_only(&o, &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-18` (line 752; M4-F1): Proposing/RX_P(c-1) with the
/// stored X and absorb delivers and stays Proposing.
pub fn m4_s9_2_ratchet_18() {
    for c in C_LIST {
        for stored in [false, true] {
            let f = fix(c);
            let mut p = proposing(&f, false);
            p.cold.peer_absorb = stored;
            let what = format!("Proposing c={c} echo RX_P(c-1, X_c, {stored})");
            let o = ok(
                call0(
                    &p,
                    &ctx(false, 0, true),
                    RatchetEvent::RxProposal {
                        epoch: c - 1,
                        x: &f.x_c_pub,
                        absorb: stored,
                    },
                ),
                &what,
            );
            assert_deliver_only(&o, &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-19` (line 753): Proposing/RX_P(c) and RX_P(c-1)
/// otherwise halt with R-01.
pub fn m4_s9_2_ratchet_19() {
    for c in C_LIST {
        for stored in [false, true] {
            let f = fix(c);
            let mut p = proposing(&f, false);
            p.cold.peer_absorb = stored;
            p.queue = queue_with(&[(2, marker32("k2"), true)]);
            let cases = [
                (c, f.x_c_pub, stored, "RX_P(c) with the stored X"),
                (c, f.x_n_pub, !stored, "RX_P(c) other X"),
                (c - 1, f.x_n_pub, stored, "RX_P(c-1) other X"),
                (c - 1, f.x_c_pub, !stored, "RX_P(c-1) other absorb"),
            ];
            for (epoch, x, absorb, case) in cases {
                let what = format!("Proposing c={c} {case}, stored absorb {stored}");
                let o = ok(
                    call0(
                        &p,
                        &ctx(false, 0, true),
                        RatchetEvent::RxProposal {
                            epoch,
                            x: &x,
                            absorb,
                        },
                    ),
                    &what,
                );
                assert_halt(&o, table(FailureId::R01), &what);
            }
        }
    }
}

/// Unit `m4-s9.2-ratchet-20` (line 754 as amended by R7-33): Proposing at
/// LIMIT: while entries remain each SEND repeats the DATA_RK; a received
/// frame is still handled by its row (LIMIT is a sending condition).
pub fn m4_s9_2_ratchet_20() {
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            let f = fix(c);
            let p = proposing(&f, absorb);
            let (mut rng, draws) = counted(10);
            let what = format!("Proposing c={c} LIMIT absorb={absorb}");
            let o = ok(
                call(&p, &ctx(true, 0, true), RatchetEvent::Send, Some(&mut rng)),
                &what,
            );
            assert_eq!(
                kinds(&o),
                vec![Kind::SendProposal(f.x_n_pub, absorb)],
                "{what}"
            );
            assert_no_change(&o, &what);
            assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
            let what = format!("Proposing c={c} LIMIT RX_D(c)");
            let o = ok(call0(&p, &ctx(true, 0, true), rx_d(c)), &what);
            assert_deliver_only(&o, &what);
        }
    }
}

/// Unit `m4-s9.2-ratchet-21` (line 755, R7-26): Halted/any: the machine
/// refuses every event with `Err(Halted)` (at session level: no tag, M-03,
/// and `Err(Halted)` for every send).
pub fn m4_s9_2_ratchet_21() {
    let f = fix(6);
    let mut p = turn_at(6, f.rk, f.x_c_pub, false);
    p.cold.state = RatchetState::Halted;
    let n = cadence_frames();
    let events = [
        RatchetEvent::Send,
        rx_d(6),
        rx_d(5),
        rx_d(7),
        RatchetEvent::RxProposal {
            epoch: 6,
            x: &f.x_n_pub,
            absorb: false,
        },
        RatchetEvent::RxProposal {
            epoch: 5,
            x: &f.x_c_pub,
            absorb: false,
        },
    ];
    for ev in events {
        for cx in [
            ctx(false, 0, true),
            ctx(true, n, true),
            ctx(false, n, false),
        ] {
            let (mut rng, draws) = counted(11);
            let what = format!("Halted {ev:?} {cx:?}");
            let e = err(call(&p, &cx, ev, Some(&mut rng)), &what);
            assert_eq!(e, CoreError::Halted, "{what}");
            assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
        }
    }
}

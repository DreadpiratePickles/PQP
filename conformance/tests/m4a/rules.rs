//! M4a units: the rule units of plan 2026-11-21, 4.3 that are tested on the
//! pure machine (§9.1 lines 701 to 727, R7-12, R7-14, R7-25, N11), through
//! `cairn_core::ratchet::{on_event, turn_holder}`.

use cairn_core::ratchet::{turn_holder, RatchetEvent, RatchetState};
use cairn_core::{CoreError, FailureId, HaltCause, Role, RuledFailure, ShowError};
use cairn_primitives::{x25519, CheckedEntropy};

use crate::support::*;

/// Unit `m4-step-context-and-components` (lines 706 to 711): `S_(c+1)` equals
/// the test's `Combine` with ctx `u32(c+1) || u64(e_abs)` and two components
/// for absorb 0, three with `K_pq(e_abs)` for absorb 1, `e_abs` the popped
/// key's Braid epoch. Epochs with every byte distinct catch a truncated or
/// little-endian ctx; both the receiver (line 737) and the proposer (line 742).
pub fn m4_step_context_and_components() {
    let e_abs: u64 = 0x0102_0304_0506_0708;
    let key = marker32("K_pq");
    // Receiver: Wait at an odd c (I waits, R holds the turn).
    let c: u32 = 0x0A0B_0C0D;
    for absorb in [false, true] {
        let f = fix(c);
        let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
        p.queue = queue_with(&[(e_abs, key, false)]);
        let what = format!("receiver c={c:#x} absorb={absorb}");
        let o = ok(
            call0(
                &p,
                &ctx(false, 0, true),
                RatchetEvent::RxProposal {
                    epoch: c,
                    x: &f.x_n_pub,
                    absorb,
                },
            ),
            &what,
        );
        let absorbed = absorb.then_some((&key, e_abs));
        assert_stepped_to(&o, c + 1, &s_next(&f, absorbed), &what);
        let (_, keys) = stepped(&o, &what);
        let other = five(&s_next(&f, if absorb { None } else { Some((&key, e_abs)) }));
        assert_ne!(keys[0], other[0], "{what}: the component set matters");
    }
    // Proposer: Turn at an even c, absorbing by cadence (b).
    let c: u32 = 0x0A0B_0C0E;
    let f = fix(c);
    let mut p = turn_at(c, f.rk, f.x_c_pub, false);
    p.queue = queue_with(&[(e_abs, key, true)]);
    let (mut rng, _) = counted(21);
    let what = "proposer absorb=1";
    let o = ok(
        call(&p, &ctx(false, 0, true), RatchetEvent::Send, Some(&mut rng)),
        what,
    );
    let x_next = new_own(&o, what).public;
    let dh = x25519::dh(&f.x_c, &x_next).unwrap();
    let s = own_step(
        &f.rk,
        dh.expose(),
        &x_next,
        &f.x_c_pub,
        Some((&key, e_abs)),
        c + 1,
    );
    assert_stepped_to(&o, c + 1, &s, what);
}

/// Unit `m4-turn-by-parity` (line 701): over four steps I proposes the
/// even-to-odd steps and R the others. Also: `turn_holder` follows line 701,
/// and a state whose turn disagrees with the parity is refused as an
/// impossible state (`Reject(S02)`; ruling in progress.md).
pub fn m4_turn_by_parity() {
    let n = cadence_frames();
    let s0 = marker32("S_0");
    let rk0 = rk_of(&s0);
    let (x0, x0_pub) = keypair(100);
    // Epoch 0 (§9.1): R holds x_0; I holds X_0 and the turn.
    let mut parties = [
        turn_at(0, rk0, x0_pub, false),
        party(
            Role::R,
            RatchetState::Wait,
            0,
            rk0,
            None,
            Some(own(&x0, x0_pub, false)),
        ),
    ];
    assert_eq!(parties[0].role, Role::I, "I holds the turn at c = 0");
    let mut proposers = Vec::new();
    for step in 1..=4u32 {
        let c = step - 1;
        let (pi, wi) = if parties[0].cold.state == RatchetState::Turn {
            (0, 1)
        } else {
            (1, 0)
        };
        assert_eq!(parties[wi].cold.state, RatchetState::Wait, "step {step}");
        // The waiting party's SEND is DATA whatever the count (line 735).
        let o = ok(
            call0(&parties[wi], &ctx(false, n, true), RatchetEvent::Send),
            &format!("step {step}: waiting party SEND"),
        );
        assert_eq!(kinds(&o), vec![Kind::SendData], "step {step}: Wait/SEND");
        let (mut rng, _) = counted(200 + u128::from(step));
        let o = ok(
            call(
                &parties[pi],
                &ctx(false, n, true),
                RatchetEvent::Send,
                Some(&mut rng),
            ),
            &format!("step {step}: proposal"),
        );
        let x = new_own(&o, "proposal").public;
        let (_, keys_p) = stepped(&o, "proposer");
        proposers.push(parties[pi].role);
        apply(o, &mut parties[pi]);
        let o = ok(
            call0(
                &parties[wi],
                &ctx(false, 0, true),
                RatchetEvent::RxProposal {
                    epoch: c,
                    x: &x,
                    absorb: false,
                },
            ),
            &format!("step {step}: acceptance"),
        );
        let (_, keys_w) = stepped(&o, "acceptor");
        assert_eq!(keys_p, keys_w, "step {step}: both sides compute S_{step}");
        apply(o, &mut parties[wi]);
        let o = ok(
            call0(
                &parties[pi],
                &ctx(false, 0, true),
                RatchetEvent::RxData { epoch: c + 1 },
            ),
            &format!("step {step}: proposer hears c+1"),
        );
        apply(o, &mut parties[pi]);
        for p in &parties {
            assert_eq!(p.cold.cs, step, "step {step}: cs");
        }
        assert_eq!(parties[wi].cold.state, RatchetState::Turn, "step {step}");
        assert_eq!(parties[pi].cold.state, RatchetState::Wait, "step {step}");
    }
    assert_eq!(
        proposers,
        vec![Role::I, Role::R, Role::I, Role::R],
        "line 701: I proposes 0->1 and 2->3, R 1->2 and 3->4"
    );
    for c in [0u32, 1, 2, 3, 4, 5, 1000, 1001, u32::MAX - 1, u32::MAX] {
        assert_eq!(turn_holder(c), holder(c), "turn_holder({c})");
    }
    // A stored state that disagrees with the parity is impossible.
    let f = fix(6);
    let mut bad = turn_at(6, f.rk, f.x_c_pub, false);
    bad.role = other(bad.role);
    let e = err(
        call0(&bad, &ctx(false, 0, true), RatchetEvent::Send),
        "Turn, wrong role",
    );
    assert_eq!(
        e,
        CoreError::Reject(FailureId::S02),
        "Turn on the peer's parity"
    );
    let mut bad = wait_at(6, f.rk, &f.x_c, f.x_c_pub);
    bad.role = other(bad.role);
    let e = err(
        call0(
            &bad,
            &ctx(false, 0, true),
            RatchetEvent::RxData { epoch: 6 },
        ),
        "Wait, wrong role",
    );
    assert_eq!(
        e,
        CoreError::Reject(FailureId::S02),
        "Wait on this party's parity"
    );
    let mut bad = proposing_at(6, f.rk, (f.x_c_pub, false), &f.x_n, f.x_n_pub, false);
    bad.role = other(bad.role);
    let e = err(
        call0(&bad, &ctx(false, 0, true), RatchetEvent::Send),
        "Proposing, wrong role",
    );
    assert_eq!(
        e,
        CoreError::Reject(FailureId::S02),
        "Proposing on the peer's parity"
    );
}

/// Unit `m4-zero-dh-rejects` (line 721, §13 R-03): a proposal whose X gives an
/// all-zero X25519 output halts the receiver with R-03 and changes no chain.
pub fn m4_zero_dh_rejects() {
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for zero in zero_dh_points(&f.x_c) {
            for absorb in [false, true] {
                let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
                p.queue = queue_with(&[(1, marker32("k1"), true)]);
                let what = format!("Wait c={c} zero X absorb={absorb}");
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
                assert_halt(&o, table(FailureId::R03), &what);
            }
        }
    }
}

/// Unit `m4-absorb-oldest-only-when-confirmed` (line 723): with the oldest key
/// unconfirmed and the second confirmed, the proposal carries absorb 0 (and
/// cadence (b) is not met); with the oldest confirmed, absorb 1.
pub fn m4_absorb_oldest_only_when_confirmed() {
    let n = cadence_frames();
    let (k3, k4) = (marker32("k3"), marker32("k4"));
    let c = 6u32;
    let f = fix(c);
    let mut p = turn_at(c, f.rk, f.x_c_pub, false);
    p.queue = queue_with(&[(3, k3, false), (4, k4, true)]);
    let o = ok(
        call0(&p, &ctx(false, 0, true), RatchetEvent::Send),
        "second confirmed only",
    );
    assert_eq!(
        kinds(&o),
        vec![Kind::SendData],
        "cadence (b) needs the oldest confirmed"
    );
    let (mut rng, _) = counted(31);
    let what = "cadence (a), oldest unconfirmed";
    let o = ok(
        call(&p, &ctx(false, n, true), RatchetEvent::Send, Some(&mut rng)),
        what,
    );
    let x_next = new_own(&o, what).public;
    assert!(
        kinds(&o).contains(&Kind::SendProposal(x_next, false)),
        "{what}: absorb 0"
    );
    assert!(!o.pop, "{what}: no pop");
    let dh = x25519::dh(&f.x_c, &x_next).unwrap();
    assert_stepped_to(
        &o,
        c + 1,
        &own_step(&f.rk, dh.expose(), &x_next, &f.x_c_pub, None, c + 1),
        what,
    );
    let mut p = turn_at(c, f.rk, f.x_c_pub, false);
    p.queue = queue_with(&[(3, k3, true), (4, k4, false)]);
    let (mut rng, _) = counted(32);
    let what = "oldest confirmed";
    let o = ok(
        call(&p, &ctx(false, n, true), RatchetEvent::Send, Some(&mut rng)),
        what,
    );
    let x_next = new_own(&o, what).public;
    assert!(
        kinds(&o).contains(&Kind::SendProposal(x_next, true)),
        "{what}: absorb 1"
    );
    assert!(
        kinds(&o).contains(&Kind::Popped(3)),
        "{what}: the oldest is popped"
    );
    assert!(o.pop, "{what}: pop");
    let dh = x25519::dh(&f.x_c, &x_next).unwrap();
    assert_stepped_to(
        &o,
        c + 1,
        &own_step(
            &f.rk,
            dh.expose(),
            &x_next,
            &f.x_c_pub,
            Some((&k3, 3)),
            c + 1,
        ),
        what,
    );
}

/// Unit `m4-pops-at-same-step-both-sides` (line 723, review2 N12): after a
/// proposal with absorb 1 and its acceptance, both queues lost the same
/// (epoch, key) and both computed the same `S_(c+1)`.
pub fn m4_pops_at_same_step_both_sides() {
    let (k11, k12) = (marker32("k11"), marker32("k12"));
    let c = 6u32;
    let f = fix(c);
    let mut prop = turn_at(c, f.rk, f.x_c_pub, false);
    prop.queue = queue_with(&[(11, k11, true), (12, k12, false)]);
    let mut recv = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
    // The receiver must hold the key, confirmed or not (line 723).
    recv.queue = queue_with(&[(11, k11, false), (12, k12, false)]);
    let (mut rng, _) = counted(41);
    let o = ok(
        call(
            &prop,
            &ctx(false, 0, true),
            RatchetEvent::Send,
            Some(&mut rng),
        ),
        "proposal",
    );
    let x = new_own(&o, "proposal").public;
    assert!(kinds(&o).contains(&Kind::SendProposal(x, true)), "absorb 1");
    assert!(
        kinds(&o).contains(&Kind::Popped(11)),
        "proposer pops 11 at proposal time"
    );
    assert!(o.pop, "proposer pops");
    let (_, kp) = stepped(&o, "proposer");
    apply(o, &mut prop);
    let o = ok(
        call0(
            &recv,
            &ctx(false, 0, true),
            RatchetEvent::RxProposal {
                epoch: c,
                x: &x,
                absorb: true,
            },
        ),
        "acceptance",
    );
    assert!(
        kinds(&o).contains(&Kind::Popped(11)),
        "receiver pops 11 at acceptance"
    );
    assert!(o.pop, "receiver pops");
    let (_, kr) = stepped(&o, "receiver");
    assert_eq!(kp, kr, "same S_(c+1) on both sides");
    apply(o, &mut recv);
    for (who, p) in [("proposer", &mut prop), ("receiver", &mut recv)] {
        assert_eq!(p.queue.len(), 1, "{who}: one key left");
        let (e, k) = p.queue.pop().unwrap();
        assert_eq!((e, *k.expose()), (12, k12), "{who}: the second key is left");
    }
}

/// Unit `m4-cadence-b` (line 725 (b)): a confirmed oldest key makes the next
/// SEND the proposal before 32 frames.
pub fn m4_cadence_b() {
    let n = cadence_frames();
    let k = marker32("k");
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for frames in [0, 1, n - 1] {
            let mut p = turn_at(c, f.rk, f.x_c_pub, false);
            p.queue = queue_with(&[(2, k, true)]);
            let (mut rng, _) = counted(51);
            let what = format!("c={c} frames={frames} oldest confirmed");
            let o = ok(
                call(
                    &p,
                    &ctx(false, frames, true),
                    RatchetEvent::Send,
                    Some(&mut rng),
                ),
                &what,
            );
            let x = new_own(&o, &what).public;
            assert!(kinds(&o).contains(&Kind::SendProposal(x, true)), "{what}");
            assert_eq!(o.state, Some(RatchetState::Proposing), "{what}");
        }
        let p = turn_at(c, f.rk, f.x_c_pub, false);
        let o = ok(
            call0(&p, &ctx(false, n - 1, true), RatchetEvent::Send),
            "queue empty, frames below the cadence",
        );
        assert_eq!(kinds(&o), vec![Kind::SendData], "c={c}: no cadence met");
    }
}

/// Unit `m4-proposal-repeats-until-answered` (line 727, review F2): every SEND
/// in Proposing carries a byte-equal X and absorb until a frame under c + 1
/// is accepted; then SEND is DATA again (Wait).
pub fn m4_proposal_repeats_until_answered() {
    let n = cadence_frames();
    let c = 7u32;
    let f = fix(c);
    for queued in [false, true] {
        let mut p = turn_at(c, f.rk, f.x_c_pub, true);
        if queued {
            p.queue = queue_with(&[(8, marker32("k8"), true)]);
        }
        let (mut rng, draws) = counted(61);
        let o = ok(
            call(&p, &ctx(false, n, true), RatchetEvent::Send, Some(&mut rng)),
            "first proposal",
        );
        let x = new_own(&o, "first proposal").public;
        apply(o, &mut p);
        let first_draws = draws.get();
        for round in 0..6u16 {
            let what = format!("repeat {round} queued={queued}");
            let o = ok(
                call(
                    &p,
                    &ctx(round % 2 == 1, n + round, true),
                    RatchetEvent::Send,
                    Some(&mut rng),
                ),
                &what,
            );
            assert_eq!(kinds(&o), vec![Kind::SendProposal(x, queued)], "{what}");
            assert_no_change(&o, &what);
            // Frames under c and c - 1 and the echo of X_c keep Proposing.
            for ev in [
                RatchetEvent::RxData { epoch: c },
                RatchetEvent::RxData { epoch: c - 1 },
                RatchetEvent::RxProposal {
                    epoch: c - 1,
                    x: &f.x_c_pub,
                    absorb: true,
                },
            ] {
                let o = ok(call0(&p, &ctx(false, 0, true), ev), &what);
                assert_deliver_only(&o, &format!("{what} {ev:?}"));
            }
        }
        assert_eq!(draws.get(), first_draws, "repeats draw nothing");
        let o = ok(
            call0(
                &p,
                &ctx(false, 0, true),
                RatchetEvent::RxData { epoch: c + 1 },
            ),
            "answered",
        );
        apply(o, &mut p);
        assert_eq!(p.cold.state, RatchetState::Wait, "answered: Wait");
        let o = ok(
            call0(&p, &ctx(false, n, true), RatchetEvent::Send),
            "after the answer",
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::SendData],
            "no proposal after the answer"
        );
    }
}

/// Unit `m4-epoch-limit-no-proposal` (R7-12): at c = 2^32 - 1 the turn holder
/// with the cadence met sends DATA (no `S_(c+1)`, nothing drawn, no pop).
pub fn m4_epoch_limit_no_proposal() {
    let n = cadence_frames();
    let c = u32::MAX;
    let f = fix(c);
    for (frames, confirmed) in [(n, false), (u16::MAX, false), (0, true), (n, true)] {
        let mut p = turn_at(c, f.rk, f.x_c_pub, false);
        if confirmed {
            p.queue = queue_with(&[(9, marker32("k9"), true)]);
        }
        let (mut rng, draws) = counted(71);
        let what = format!("Turn c=2^32-1 frames={frames} oldest confirmed={confirmed}");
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

/// Unit `m4-epoch-limit-proposal-halts` (R7-12, R-06): a DATA_RK accepted on
/// the peer's turn at c = 2^32 - 1 drops and halts with `Ruled(R06)`, checked
/// before any other effect (and before the guards of line 737).
pub fn m4_epoch_limit_proposal_halts() {
    let r06 = HaltCause::Ruled(RuledFailure::R06);
    let c = u32::MAX;
    let f = fix(c);
    let zero = zero_dh_points(&f.x_c)[0];
    for (x, absorb, queued) in [
        (f.x_n_pub, false, false),
        (f.x_n_pub, true, true),
        (f.x_n_pub, true, false),
        (zero, false, false),
    ] {
        let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
        if queued {
            p.queue = queue_with(&[(5, marker32("k5"), true)]);
        }
        let what = format!("Wait c=2^32-1 RX_P absorb={absorb} queued={queued}");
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
        assert_halt(&o, r06, &what);
    }
    // Proposing at 2^32 - 2: the peer's answer under 2^32 - 1 would propose
    // 2^32 (line 750 applies the Wait row at c = 2^32 - 1).
    let c = u32::MAX - 1;
    let g = fix(u32::MAX);
    let p = proposing_at(c, g.rk, (marker32("X_c"), false), &g.x_c, g.x_c_pub, false);
    let what = "Proposing c=2^32-2 RX_P(2^32-1)";
    let o = ok(
        call0(
            &p,
            &ctx(false, 0, true),
            RatchetEvent::RxProposal {
                epoch: u32::MAX,
                x: &g.x_n_pub,
                absorb: false,
            },
        ),
        what,
    );
    assert_halt(&o, r06, what);
}

/// Unit `m4-no-overflow-on-epoch-u32-max` (R7-12, M4-F9, e9): every event at
/// cs = u32::MAX returns without panic; no outcome moves cs, steps or
/// switches (there is no epoch above 2^32 - 1).
pub fn m4_no_overflow_on_epoch_u32_max() {
    let n = cadence_frames();
    let c = u32::MAX;
    let f = fix(c);
    let first = ok(
        call0(
            &turn_at(c, f.rk, f.x_c_pub, false),
            &ctx(false, 0, true),
            RatchetEvent::Send,
        ),
        "Turn c=2^32-1 SEND",
    );
    assert_eq!(kinds(&first), vec![Kind::SendData], "Turn c=2^32-1 SEND");
    let states = [
        ("Wait", wait_at(c, f.rk, &f.x_c, f.x_c_pub)),
        ("Turn", turn_at(c, f.rk, f.x_c_pub, false)),
        // Not reachable (no proposal at 2^32 - 1); must still not panic.
        (
            "Proposing",
            proposing_at(c, f.rk, (f.x_c_pub, false), &f.x_n, f.x_n_pub, false),
        ),
    ];
    for (name, mut p) in states {
        for queued in [false, true] {
            p.queue = if queued {
                queue_with(&[(1, marker32("k1"), true)])
            } else {
                queue_with(&[])
            };
            let mut events = vec![RatchetEvent::Send];
            for epoch in [0u32, 1, u32::MAX - 2, u32::MAX - 1, u32::MAX] {
                events.push(RatchetEvent::RxData { epoch });
                for (x, absorb) in [(&f.x_n_pub, false), (&f.x_n_pub, true), (&f.x_c_pub, false)] {
                    events.push(RatchetEvent::RxProposal { epoch, x, absorb });
                }
            }
            for ev in events {
                for cx in [
                    ctx(false, 0, true),
                    ctx(false, n, true),
                    ctx(false, u16::MAX, false),
                    ctx(true, n, true),
                    ctx(true, 0, false),
                ] {
                    let what = format!("{name} c=2^32-1 queued={queued} {ev:?} {cx:?}");
                    match call_no_panic(&p, &cx, ev, &what) {
                        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                        Err(_) => {}
                        Ok(o) => {
                            assert!(o.cs.is_none(), "{what}: cs moved to {:?}", o.cs);
                            assert!(!has_step(&o), "{what}: a step beyond 2^32 - 1");
                            assert!(!has_switch(&o), "{what}: a switch beyond 2^32 - 1");
                            assert!(
                                !matches!(o.state, Some(RatchetState::Proposing)),
                                "{what}: a proposal at 2^32 - 1"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Unit `m4-r04-emits-show-error` (§13 R-04, R7-14, e10): a SEND with the
/// cadence met and the RNG test failed sends DATA, makes no proposal, returns
/// `ShowError(RatchetRngFailed)`, and changes nothing else. The RNG test has
/// failed when `ctx.rng_ok` is false, when no source is given, or when the
/// checked source refuses a draw (ruling in progress.md).
pub fn m4_r04_emits_show_error() {
    let n = cadence_frames();
    let want = [Kind::SendData, Kind::ShowError(ShowError::RatchetRngFailed)];
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for confirmed in [false, true] {
            let mut p = turn_at(c, f.rk, f.x_c_pub, false);
            let frames = if confirmed {
                p.queue = queue_with(&[(2, marker32("k2"), true)]);
                0
            } else {
                n
            };
            let tag = format!("c={c} cadence ({})", if confirmed { "b" } else { "a" });
            let what = format!("{tag}, rng_ok false, no source");
            let o = ok(
                call0(&p, &ctx(false, frames, false), RatchetEvent::Send),
                &what,
            );
            assert_kinds_set(&o, &want, &what);
            assert_no_change(&o, &what);
            let (mut rng, draws) = counted(81);
            let what = format!("{tag}, rng_ok false, a source given");
            let o = ok(
                call(
                    &p,
                    &ctx(false, frames, false),
                    RatchetEvent::Send,
                    Some(&mut rng),
                ),
                &what,
            );
            assert_kinds_set(&o, &want, &what);
            assert_no_change(&o, &what);
            assert_eq!(draws.get(), 0, "{what}: a failed RNG test draws nothing");
            let what = format!("{tag}, rng_ok true, no source");
            let o = ok(
                call0(&p, &ctx(false, frames, true), RatchetEvent::Send),
                &what,
            );
            assert_kinds_set(&o, &want, &what);
            assert_no_change(&o, &what);
            let mut stuck = CheckedEntropy::new(Stuck);
            let what = format!("{tag}, the checked source refuses");
            let o = ok(
                call(
                    &p,
                    &ctx(false, frames, true),
                    RatchetEvent::Send,
                    Some(&mut stuck),
                ),
                &what,
            );
            assert_kinds_set(&o, &want, &what);
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m4-send-never-switches` (plan 1.7 send step 4, N11): for every state
/// and context, `on_event(Send)` never yields `Switched` and never moves cs;
/// only a received frame switches the sending chain.
pub fn m4_send_never_switches() {
    let n = cadence_frames();
    let mut checked = 0u32;
    for c in [0u32, 1, 6, 7, u32::MAX - 1, u32::MAX] {
        let f = fix(c);
        let mut states = vec![
            ("Wait", wait_at(c, f.rk, &f.x_c, f.x_c_pub)),
            ("Turn", turn_at(c, f.rk, f.x_c_pub, false)),
        ];
        if c < u32::MAX {
            states.push((
                "Proposing",
                proposing_at(c, f.rk, (f.x_c_pub, false), &f.x_n, f.x_n_pub, true),
            ));
        }
        for (name, mut p) in states {
            for queue in [0u8, 1, 2] {
                p.queue = match queue {
                    0 => queue_with(&[]),
                    1 => queue_with(&[(1, marker32("k1"), false)]),
                    _ => queue_with(&[(1, marker32("k1"), true), (2, marker32("k2"), true)]),
                };
                for limit in [false, true] {
                    for frames in [0, n - 1, n, u16::MAX] {
                        for rng_ok in [false, true] {
                            let what = format!(
                                "{name} c={c} queue={queue} limit={limit} frames={frames} rng_ok={rng_ok}"
                            );
                            let (mut rng, _) = counted(91);
                            let o = ok(
                                call(
                                    &p,
                                    &ctx(limit, frames, rng_ok),
                                    RatchetEvent::Send,
                                    Some(&mut rng),
                                ),
                                &what,
                            );
                            assert!(!has_switch(&o), "{what}: SEND switched: {:?}", kinds(&o));
                            assert!(o.cs.is_none(), "{what}: SEND moved cs");
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 0);
}

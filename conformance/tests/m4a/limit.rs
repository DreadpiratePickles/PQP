//! M4a units: LIMIT on the pure machine (R7-33, lines 740, 747, 754 as
//! amended). LIMIT is `RatchetCtx::limit`, a condition the session reads from
//! the stored position (the next message entry is in block 2^19 - 1, line
//! 560); the machine sees no entry count, so "no entry remains" is the
//! session's gate (`resync::gate` returning `Spent`, M4b) and these units run
//! with entries remaining.

use cairn_core::ratchet::{RatchetEvent, RatchetState, RefuseReason};
use cairn_core::ShowError;
use cairn_primitives::CheckedEntropy;

use crate::support::*;

/// Unit `m4-limit-forces-proposal` (line 747, R7-33, e11): with the next entry
/// in block 2^19 - 1, Turn's next SEND is the proposal, whatever the cadence
/// count; its absorb still follows line 723 (1 only for a confirmed oldest).
pub fn m4_limit_forces_proposal() {
    let k = marker32("k");
    for c in [0u32, 6, 7] {
        for (queue, absorb) in [(0u8, false), (1, false), (2, true)] {
            let f = fix(c);
            let mut p = turn_at(c, f.rk, f.x_c_pub, false);
            p.queue = match queue {
                0 => queue_with(&[]),
                1 => queue_with(&[(2, k, false)]),
                _ => queue_with(&[(2, k, true)]),
            };
            let (mut rng, draws) = counted(101);
            let what = format!("Turn c={c} LIMIT frames=0 queue={queue}");
            let o = ok(
                call(&p, &ctx(true, 0, true), RatchetEvent::Send, Some(&mut rng)),
                &what,
            );
            let x = new_own(&o, &what).public;
            assert!(
                kinds(&o).contains(&Kind::SendProposal(x, absorb)),
                "{what}: the proposal, absorb {absorb}: {:?}",
                kinds(&o)
            );
            assert!(has_step(&o), "{what}: S_(c+1) computed");
            assert!(
                !kinds(&o).contains(&Kind::SendData),
                "{what}: no DATA at LIMIT"
            );
            assert_eq!(o.state, Some(RatchetState::Proposing), "{what}");
            assert!(draws.get() >= 1, "{what}: x_(c+1) drawn");
        }
    }
}

/// Unit `m4-limit-proposer-still-repeats` (line 754 as amended by R7-33): in
/// Proposing at LIMIT each SEND repeats the DATA_RK while entries remain.
pub fn m4_limit_proposer_still_repeats() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        for absorb in [false, true] {
            let f = fix(c);
            let p = proposing_at(c, f.rk, (f.x_c_pub, false), &f.x_n, f.x_n_pub, absorb);
            let (mut rng, draws) = counted(111);
            for round in 0..5u16 {
                let what = format!("Proposing c={c} LIMIT absorb={absorb} send {round}");
                let o = ok(
                    call(
                        &p,
                        &ctx(true, n + round, true),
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
                let o = ok(
                    call0(&p, &ctx(true, 0, true), RatchetEvent::RxData { epoch: c }),
                    &what,
                );
                assert_deliver_only(&o, &format!("{what}, RX_D(c)"));
            }
            assert_eq!(draws.get(), 0, "Proposing c={c}: repeats draw nothing");
        }
    }
}

/// Unit `m4-limit-wait-refuses` (line 740, R7-33): Wait at LIMIT refuses every
/// send, whatever the count, the queue and the RNG.
pub fn m4_limit_wait_refuses() {
    let n = cadence_frames();
    for c in [0u32, 6, 7, u32::MAX] {
        let f = fix(c);
        for frames in [0, n, u16::MAX] {
            for (queued, rng_ok) in [(false, true), (true, true), (true, false)] {
                let mut p = wait_at(c, f.rk, &f.x_c, f.x_c_pub);
                if queued {
                    p.queue = queue_with(&[(1, marker32("k1"), true)]);
                }
                let (mut rng, draws) = counted(121);
                let what =
                    format!("Wait c={c} LIMIT frames={frames} queued={queued} rng_ok={rng_ok}");
                let o = ok(
                    call(
                        &p,
                        &ctx(true, frames, rng_ok),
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
}

/// Unit `m4-limit-turn-rng-failed-sends-nothing` (R7-33 re-review, R7-14):
/// Turn at LIMIT with the RNG test failed seals nothing and returns
/// `ShowError(RatchetRngFailed)`. At c = 2^32 - 1 no proposal is due (R7-12),
/// so LIMIT refuses with "re-pair in person" and no RNG error is shown.
pub fn m4_limit_turn_rng_failed_sends_nothing() {
    let n = cadence_frames();
    for c in [0u32, 6, 7] {
        let f = fix(c);
        for frames in [0, n] {
            let p = turn_at(c, f.rk, f.x_c_pub, false);
            let what = format!("Turn c={c} LIMIT frames={frames} rng_ok false");
            let o = ok(
                call0(&p, &ctx(true, frames, false), RatchetEvent::Send),
                &what,
            );
            assert_eq!(
                kinds(&o),
                vec![Kind::ShowError(ShowError::RatchetRngFailed)],
                "{what}: nothing sealed"
            );
            assert_no_change(&o, &what);
            let mut stuck = CheckedEntropy::new(Stuck);
            let what = format!("Turn c={c} LIMIT frames={frames} source refuses");
            let o = ok(
                call(
                    &p,
                    &ctx(true, frames, true),
                    RatchetEvent::Send,
                    Some(&mut stuck),
                ),
                &what,
            );
            assert_eq!(
                kinds(&o),
                vec![Kind::ShowError(ShowError::RatchetRngFailed)],
                "{what}: nothing sealed"
            );
            assert_no_change(&o, &what);
        }
    }
    let c = u32::MAX;
    let f = fix(c);
    let p = turn_at(c, f.rk, f.x_c_pub, false);
    let what = "Turn c=2^32-1 LIMIT rng_ok false";
    let o = ok(call0(&p, &ctx(true, n, false), RatchetEvent::Send), what);
    assert_eq!(
        kinds(&o),
        vec![Kind::Refuse(RefuseReason::RePairInPerson)],
        "{what}"
    );
    assert_no_change(&o, what);
}

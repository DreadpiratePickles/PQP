//! F0 units: the stored, permanent halt (plan 2026-11-21, 1.7 halt
//! paragraph, R7-26, 4.1 "Halt").
//!
//! The halting frame is a DATA_RK whose `ratchet_pk` is the X25519
//! u-coordinate 0, a point of small order whose shared secret is all zero for
//! every scalar (RFC 7748 §6.1 asks for that check; §13 R-03). It is sealed
//! by the test under I's epoch-0 entry (0, 0) and received by R in Wait
//! (legacy ratchet, `establish_ratcheted`).

use cairn_core::codec::decode_state;
use cairn_core::{
    AuditEvent, CoreError, Entry, FailureId, HaltCause, Notice, Plain, Role, Session, SessionSeed,
    MESHTASTIC,
};
use cairn_primitives::SecretBytes;
use cairn_store::SessionStatus;

use crate::support::*;

const HALT_R03: CoreError = CoreError::HaltedBy(HaltCause::Table(FailureId::R03));

/// A DATA_RK under I's epoch-0 entry `(0, i)` proposing the point 0.
pub fn zero_point_data_rk(i: u8) -> Vec<u8> {
    cairn_core::seal_frame(
        Entry::from_bytes(&spec_entry("i2r", 0, i), false),
        &Plain::DataRk {
            ratchet_pk: [0u8; 32],
            absorb: false,
            body: b"halt".to_vec(),
        },
    )
    .unwrap()
}

/// R halted by the frame above, through `on_frame`.
fn halted_r() -> Pair {
    let mut p = ratcheted_pair();
    let result = on_frame(&mut p.r, &mut p.sr, &zero_point_data_rk(0));
    match result {
        Err(e) => assert_eq!(e, HALT_R03, "the halting call's own result (D-14)"),
        Ok(released) => panic!("the zero-point DATA_RK was accepted: {released:?}"),
    }
    p
}

/// Every entry point of a halted session: `Err(Halted)`, store unchanged.
fn assert_all_refused(s: &mut Session, store: &mut St, what: &str) {
    let mutations = store.medium().mutations();
    let stored = records(store, 0);
    let state = encoded(s);
    let frame = data_under(&spec_entry("i2r", 0, 1), b"after");
    let results: Vec<(&str, Result<(), CoreError>)> = vec![
        ("send_message", send_msg(s, store, b"x").map(drop)),
        ("on_frame", on_frame(s, store, &frame).map(drop)),
        (
            "on_slot",
            s.on_slot::<_, Seq>(store, 0, &mut NoAuditSink, None)
                .map(drop),
        ),
        (
            "poll",
            s.poll::<_, Seq>(store, 0, &mut NoAuditSink, None).map(drop),
        ),
        (
            "send",
            s.send::<_, Seq>(store, b"x", &mut NoAuditSink, None)
                .map(drop),
        ),
        (
            "recv",
            s.recv::<_, Seq>(store, &frame, &mut NoAuditSink, None)
                .map(drop),
        ),
        (
            "take_resync",
            s.take_resync::<_, Seq>(store, &mut NoAuditSink).map(drop),
        ),
    ];
    for (name, result) in results {
        assert_eq!(result, Err(CoreError::Halted), "{what}: {name}");
    }
    assert_eq!(
        store.medium().mutations(),
        mutations,
        "{what}: nothing written"
    );
    assert_eq!(records(store, 0), stored, "{what}: store unchanged");
    assert_eq!(encoded(s), state, "{what}: encode_state() unchanged");
}

/// Unit `f0-halt-by-frame-stored-in-consuming-commit`.
pub fn f0_halt_by_frame_stored_in_consuming_commit() {
    let p = halted_r();
    let (hot, cold) = records(&p.sr, 0);
    let state = must(decode_state(&hot, &cold), "decode_state");
    assert!(
        state.hot.counters.halted,
        "the stored hot record has halted = 1"
    );
    assert!(
        !contains(&hot, &spec_entry("i2r", 0, 0)),
        "the consuming commit erased the entry"
    );
    assert!(p.r.view().halted);
}

/// Unit `f0-halt-survives-reboot`.
pub fn f0_halt_survives_reboot() {
    let mut p = halted_r();
    drop(p.r);
    let mut store = reboot(p.sr, &mut p.rng);
    let (mut s, released) = must(load(&mut store, 0, MESHTASTIC), "load of a halted session");
    assert_eq!(
        released.notices,
        vec![Notice::HaltedAtLoad],
        "only HaltedAtLoad"
    );
    assert!(
        released.frames.is_empty() && released.deliver.is_none(),
        "{released:?}"
    );
    assert!(s.view().halted);
    assert!(s.tags().is_empty(), "a halted session contributes no tags");
    assert_all_refused(&mut s, &mut store, "after the reboot");
}

/// Unit `f0-halt-without-frame-committed-first` (`Session::test_halt_now`,
/// feature `test-hooks`, enabled for this crate only).
pub fn f0_halt_without_frame_committed_first() {
    use cairn_core::RuledFailure;
    let mut p = legacy_pair(MESHTASTIC);
    let before = must(
        decode_state(&records(&p.si, 0).0, &records(&p.si, 0).1),
        "decode",
    );
    let mark = p.si.medium().op_log().len();
    must(
        p.i.test_halt_now(
            &mut p.si,
            HaltCause::Ruled(RuledFailure::R05),
            Some(&mut p.rng),
        ),
        "test_halt_now",
    );
    let ops = &p.si.medium().op_log()[mark..];
    let hot_writes = ops
        .iter()
        .filter(|op| matches!(op, cairn_store::mem::MemOp::WriteRecord { record_id, .. } if *record_id == hot_id(0)))
        .count();
    let cold_writes = ops
        .iter()
        .filter(|op| matches!(op, cairn_store::mem::MemOp::WriteRecord { record_id, .. } if *record_id == cold_id(0)))
        .count();
    assert_eq!(
        (hot_writes, cold_writes),
        (1, 0),
        "exactly one commit, hot only"
    );
    let (hot, cold) = records(&p.si, 0);
    let mut after = must(decode_state(&hot, &cold), "decode");
    assert!(after.hot.counters.halted, "halted = 1 stored");
    after.hot.counters.halted = before.hot.counters.halted;
    let enc = |s: &cairn_core::session::SessionState| {
        let (h, c) = cairn_core::codec::encode_state(s).unwrap();
        (h.to_vec(), c.to_vec())
    };
    assert_eq!(enc(&after), enc(&before), "and nothing else");
    assert_all_refused(&mut p.i, &mut p.si, "after test_halt_now");
}

/// Unit `f0-halting-commit-failure-is-ram-halt`.
pub fn f0_halting_commit_failure_is_ram_halt() {
    let mutations = {
        let mut p = ratcheted_pair();
        let m0 = p.sr.medium().mutations();
        let result = on_frame(&mut p.r, &mut p.sr, &zero_point_data_rk(0));
        assert_eq!(
            result.map(drop),
            Err(HALT_R03),
            "the reference halting call"
        );
        p.sr.medium().mutations() - m0
    };
    assert!(mutations > 0, "the halting call commits");
    for k in 0..mutations {
        for torn in [false, true] {
            let what = format!("mutation {k}, torn {torn}");
            let mut p = ratcheted_pair();
            let m0 = p.sr.medium().mutations();
            let mark = p.sr.medium().op_log().len();
            p.sr.medium_mut().fail_at(m0 + k, torn);
            let result = on_frame(&mut p.r, &mut p.sr, &zero_point_data_rk(0));
            assert!(
                matches!(result, Err(CoreError::Reject(FailureId::M09))),
                "{what}: {result:?}"
            );
            assert!(p.r.view().halted, "{what}: halted in RAM");
            assert!(p.sr.poisoned().is_some(), "{what}: the store is stopped");
            let hot_done = hot_written(&p.sr.medium().op_log()[mark..], hot_id(0));
            drop(p.r);
            let mut store = reboot(p.sr, &mut p.rng);
            let (mut s, _) = must(load(&mut store, 0, MESHTASTIC), &what);
            if hot_done {
                assert!(s.view().halted, "{what}: loads halted");
            } else {
                assert!(!s.view().halted, "{what}: not halted before step 3");
                assert!(
                    contains(&records(&store, 0).0, &spec_entry("i2r", 0, 0)),
                    "{what}: the frame's entry is held"
                );
                let again = on_frame(&mut s, &mut store, &zero_point_data_rk(0));
                assert_eq!(
                    again.map(drop),
                    Err(HALT_R03),
                    "{what}: the same frame halts again"
                );
            }
        }
    }
}

fn other_seed(role: Role) -> SessionSeed {
    SessionSeed {
        s0: SecretBytes::new([0x6e; 32]),
        ..seed(role)
    }
}

/// `frame` at `s` gives M-03 with no AEAD trial.
fn assert_m03_without_trial(s: &mut Session, store: &mut St, frame: &[u8], what: &str) {
    let mut audit = Events::default();
    let result = s.on_frame::<_, Seq>(store, frame, 0, &mut audit, None);
    assert_eq!(
        result.map(drop),
        Err(CoreError::Reject(FailureId::M03)),
        "{what}: M-03 at the other session"
    );
    assert!(
        !audit
            .take()
            .iter()
            .any(|e| matches!(e, AuditEvent::AeadTrial)),
        "{what}: no AEAD trial"
    );
}

/// Unit `f0-halted-session-contributes-no-tags`.
pub fn f0_halted_session_contributes_no_tags() {
    let mut p = ratcheted_pair();
    let mut other = Session::establish(
        &mut p.sr,
        1,
        fp(9),
        other_seed(Role::R),
        MESHTASTIC,
        &mut p.rng,
    )
    .unwrap();
    let held = tag_of("i2r", 0, 1);
    let before = p.r.tags();
    let result = on_frame(&mut p.r, &mut p.sr, &zero_point_data_rk(0));
    assert_eq!(result.map(drop), Err(HALT_R03), "the halting frame");
    assert!(
        before.contains(&held),
        "before the halt, R held the tag of (0, 1)"
    );
    assert!(p.r.view().halted, "halted");
    assert!(
        p.r.tags().is_empty(),
        "a halted session contributes no tags"
    );
    let frame = data_under(&spec_entry("i2r", 0, 1), b"to the halted session");
    let mut audit = Events::default();
    let at_halted =
        p.r.on_frame::<_, Seq>(&mut p.sr, &frame, 0, &mut audit, None);
    assert_eq!(
        at_halted.map(drop),
        Err(CoreError::Halted),
        "the halted R refuses"
    );
    assert!(
        !audit
            .take()
            .iter()
            .any(|e| matches!(e, AuditEvent::AeadTrial)),
        "the halted R tries no AEAD"
    );
    assert_m03_without_trial(&mut other, &mut p.sr, &frame, "halted");
}

/// Unit `f0-lost-session-contributes-no-tags` (S-01 from the store, S-02
/// from the core codec).
pub fn f0_lost_session_contributes_no_tags() {
    for s02 in [false, true] {
        let what = if s02 { "S-02" } else { "S-01" };
        let mut r = rng(4);
        let mut store = new_store(&mut r);
        Session::establish(&mut store, 0, fp(1), seed(Role::R), MESHTASTIC, &mut r).unwrap();
        Session::establish(
            &mut store,
            1,
            fp(9),
            other_seed(Role::R),
            MESHTASTIC,
            &mut r,
        )
        .unwrap();
        if s02 {
            // A record the store opens and the core cannot parse: version 0.
            let (mut hot, cold) = records(&store, 0);
            hot[0] = 0;
            let mut fresh = new_store(&mut r);
            fresh
                .create_session(0, fp(1), SessionStatus::Paired, &hot, &cold, &mut r)
                .unwrap();
            Session::establish(
                &mut fresh,
                1,
                fp(9),
                other_seed(Role::R),
                MESHTASTIC,
                &mut r,
            )
            .unwrap();
            store = fresh;
        }
        let mut medium = store.into_medium().reboot();
        if !s02 {
            edit_record_slots(&mut medium, hot_id(0), |b| {
                let last = b.len() - 1;
                b[last] ^= 0x01;
            });
        }
        let mut store = cairn_store::Store::boot(medium, &mut r).unwrap().0;
        let want = if s02 {
            CoreError::Reject(FailureId::S02)
        } else {
            CoreError::Store(cairn_store::StoreError::Lost)
        };
        match load(&mut store, 0, MESHTASTIC) {
            Err(e) => assert_eq!(e, want, "{what}"),
            Ok(_) => panic!("{what}: the lost session was created"),
        }
        let (mut other, _) = must(load(&mut store, 1, MESHTASTIC), what);
        let frame = data_under(&spec_entry("i2r", 0, 0), b"to the lost session");
        assert_m03_without_trial(&mut other, &mut store, &frame, what);
    }
}

/// Unit `f0-halted-session-sends-and-accepts-nothing`.
pub fn f0_halted_session_sends_and_accepts_nothing() {
    let mut p = halted_r();
    assert_all_refused(&mut p.r, &mut p.sr, "halted in this run");
}

/// Unit `f0-halt-hook-commit-failure-is-ram-halt` (plan mutation 5; Stage E
/// review of PR #28). R7-26 (iii) on the path of a halt that no frame caused:
/// `test_halt_now` whose own commit fails at any mutation, refused or torn,
/// returns `Reject(M08)`, stops the store and leaves the session halted in
/// RAM (`view().halted`, no tags, every entry point refused), although the
/// hot state it staged is put back. After the reboot the session loads
/// halted exactly when commit step 3 completed.
pub fn f0_halt_hook_commit_failure_is_ram_halt() {
    use cairn_core::RuledFailure;
    let cause = HaltCause::Ruled(RuledFailure::R05);
    let mutations = {
        let mut p = legacy_pair(MESHTASTIC);
        let m0 = p.si.medium().mutations();
        must(
            p.i.test_halt_now(&mut p.si, cause, Some(&mut p.rng)),
            "the reference halt",
        );
        p.si.medium().mutations() - m0
    };
    assert!(mutations > 0, "the halt commits");
    for k in 0..mutations {
        for torn in [false, true] {
            let what = format!("mutation {k}, torn {torn}");
            let mut p = legacy_pair(MESHTASTIC);
            assert!(!p.i.tags().is_empty(), "{what}: tags before the halt");
            let m0 = p.si.medium().mutations();
            let mark = p.si.medium().op_log().len();
            p.si.medium_mut().fail_at(m0 + k, torn);
            let result = p.i.test_halt_now(&mut p.si, cause, Some(&mut p.rng));
            assert_eq!(
                result,
                Err(CoreError::Reject(FailureId::M08)),
                "{what}: the failed halting commit"
            );
            assert!(p.si.poisoned().is_some(), "{what}: the store is stopped");
            assert!(p.i.view().halted, "{what}: halted in RAM");
            assert!(
                p.i.tags().is_empty(),
                "{what}: a RAM-halted session holds no tags"
            );
            let frame = data_under(&spec_entry("r2i", 0, 0), b"after");
            assert_eq!(
                on_frame(&mut p.i, &mut p.si, &frame).map(drop),
                Err(CoreError::Halted),
                "{what}: on_frame after the RAM halt"
            );
            assert_eq!(
                send_msg(&mut p.i, &mut p.si, b"x").map(drop),
                Err(CoreError::Halted),
                "{what}: send_message after the RAM halt"
            );
            let hot_done = hot_written(&p.si.medium().op_log()[mark..], hot_id(0));
            drop(p.i);
            let mut store = reboot(p.si, &mut p.rng);
            let (s, _) = must(load(&mut store, 0, MESHTASTIC), &what);
            assert_eq!(
                s.view().halted,
                hot_done,
                "{what}: loads halted exactly when step 3 completed"
            );
        }
    }
}

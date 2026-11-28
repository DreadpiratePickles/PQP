//! Gap tests for the U5 slice (`stages/03_verify/output/c8_build_review.md`,
//! findings C8B-7 to C8B-12): each test kills a mutant the review listed as
//! surviving. The mutant of each test is named in its comment. No behaviour
//! is tested that the draft `docs/spec-drafts/v0.4/capabilities.md` does not
//! state.
#![forbid(unsafe_code)]

mod caps_support;
mod node_support;

use cairn_core::caps::{encode_statement, limits, Capabilities, Statement, APP_CAPS, APP_USER};
use cairn_core::node::{Disposition, InstallStatus, Status};
use cairn_core::{
    codec, seal_frame, CapsFailure, CoreError, FailureId, FullSeed, NoAudit, Plain, Role, Session,
    MESHTASTIC,
};
use cairn_primitives::{x25519, CheckedEntropy, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;
use node_support::{boot, fp, frames, medium, pair, seed, statuses, SeqEntropy};

// ---------------------------------------------------------------- limits

/// C8B-10, mutant M12 (the peer's `chunk_payload` ignored in `limits`). The
/// chunk limit is the least of the own and the peer's `chunk_payload` and of
/// what the smaller frame leaves. Here a payload is the smallest, so a build
/// that ignores the peer's (or the own) gives a larger number.
#[test]
fn the_chunk_limit_is_the_least_of_both_sides_payloads() {
    let own = Capabilities::of(&MESHTASTIC);
    assert!(
        own.chunk_payload > 10,
        "premise: room below the profile's P"
    );
    let small_peer = Capabilities {
        chunk_payload: 10,
        ..own
    };
    assert_eq!(limits(&own, Some(&small_peer)).chunk_payload, 10);
    let small_own = Capabilities {
        chunk_payload: 10,
        ..own
    };
    assert_eq!(limits(&small_own, Some(&own)).chunk_payload, 10);
}

// ------------------------------------------------- stored capability state

/// A paired I's stored session, decoded, with the capability state edited,
/// encoded and decoded again.
fn decode_with(edit: impl FnOnce(&mut cairn_core::CapsState)) -> Result<(), CoreError> {
    let (mut i, _) = boot(medium(), 5_000);
    i.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 81_000 });
    let store = Store::boot(i.into_medium().reboot(), &mut rng).unwrap().0;
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    edit(&mut state.hot.counters.caps);
    let (hot, cold) = codec::encode_state(&state).unwrap();
    codec::decode_state(&hot, &cold).map(drop)
}

/// C8B-12, mutants M19 and M70, and the fragmentation clause beside them
/// (draft §7.8.7: no peer fields without a peer generation, and accepted
/// peer fields were valid: in range, fragmentation bit 0 set). Each state
/// is one no build writes and is refused as S-02; the premise is the same
/// edit with valid fields, which decodes.
#[test]
fn a_stored_peer_state_that_no_build_writes_does_not_decode() {
    let s02 = Err(CoreError::Reject(FailureId::S02));
    assert_eq!(
        decode_with(|caps| {
            caps.peer_generation = 1;
            caps.peer = caps.own;
        }),
        Ok(()),
        "premise: a peer generation with the same valid fields decodes"
    );
    // M19: peer fields with no peer generation.
    assert_eq!(
        decode_with(|caps| {
            caps.peer_generation = 0;
            caps.peer = caps.own;
        }),
        s02
    );
    // M70: accepted peer fields out of range (max_frame below the floor).
    assert_eq!(
        decode_with(|caps| {
            caps.peer_generation = 1;
            caps.peer = Capabilities {
                max_frame: 100,
                ..caps.own
            };
        }),
        s02
    );
    // Accepted peer fields with fragmentation bit 0 clear.
    assert_eq!(
        decode_with(|caps| {
            caps.peer_generation = 1;
            caps.peer = Capabilities {
                fragmentation: 0,
                ..caps.own
            };
        }),
        s02
    );
}

// ------------------------------------- a statement that is K-08 and older

/// R's statements for the pairing of `fp(1)`, `fp(2)`, sealed in order under
/// R's first message entries (read from a twin that installed the same seed,
/// as `node_support::forged_statement` does). R must send nothing else.
fn forged_from_r(statements: &[Statement]) -> Vec<Vec<u8>> {
    let (mut twin, _) = boot(medium(), 77_000);
    twin.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 78_000 });
    let store = Store::boot(twin.into_medium().reboot(), &mut rng)
        .unwrap()
        .0;
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    statements
        .iter()
        .map(|statement| {
            let (entry, _) = state.hot.send.next_entry().unwrap();
            let mut body = vec![APP_CAPS];
            body.extend_from_slice(&encode_statement(statement));
            seal_frame(entry, &Plain::Data { body }).unwrap()
        })
        .collect()
}

/// C8B-11, mutants M26 and M37 (a statement that is both older than the
/// accepted one and K-08 is answered). Draft §7.8.5 "Accepting": an older
/// statement is not accepted, and only an accepted statement that asks is
/// answered. I holds R's generation 2; then R's generation 1 arrives,
/// acknowledging 2^32 - 1 (K-08) and asking for an answer. K-08 is shown,
/// nothing is taken, and no statement leaves at the next tick (nothing is
/// owed: R acknowledged generation 1 with the first statement).
#[test]
fn an_older_k08_statement_that_asks_for_an_answer_is_not_answered() {
    let caps = Capabilities::of(&MESHTASTIC);
    let newer = Statement {
        version: 1,
        wants_ack: false,
        generation: 2,
        ack_generation: 1,
        caps,
    };
    let older_k08 = Statement {
        version: 1,
        wants_ack: true,
        generation: 1,
        ack_generation: u32::MAX,
        caps,
    };
    let sent = forged_from_r(&[newer, older_k08]);
    let (mut i, _) = boot(medium(), 5_000);
    i.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    assert_eq!(frames(&i.tick(1)).len(), 1, "I's own statement");
    node_support::feed(&mut i, &sent[..1]);
    let view = i.capabilities(&fp(2)).unwrap();
    assert_eq!(
        (view.peer.map(|peer| peer.0), view.acked),
        (Some(2), 1),
        "premise: generation 2 taken, I's statement acknowledged"
    );
    assert!(frames(&i.tick(2)).is_empty(), "premise: nothing owed");

    let out = node_support::feed(&mut i, &sent[1..]);
    assert!(
        statuses(&out).contains(&(Some(fp(2)), Status::Capability(CapsFailure::K08))),
        "K-08 is shown: {out:?}"
    );
    let after = i.capabilities(&fp(2)).unwrap();
    assert_eq!(
        (
            after.peer.map(|peer| peer.0),
            after.acked,
            after.own_generation
        ),
        (Some(2), 1, 1),
        "an older statement changes nothing"
    );
    assert!(
        frames(&i.tick(3)).is_empty(),
        "an older statement is not answered, though it asks"
    );
}

// ------------------------------------------------- an empty user message

/// C8B-12, mutant M79 (an empty user message not counted as M-06). Draft
/// §7.8.6: a user message with no content from a full session is M-06: the
/// frame was authentic, so the entry is consumed and committed, nothing is
/// delivered, and the §13 count of invalid plaintexts goes up by one.
#[test]
fn an_empty_user_message_is_counted_as_an_invalid_plaintext() {
    let (i, mut r) = pair();
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 82_000 });
    let store = Store::boot(i.into_medium().reboot(), &mut rng).unwrap().0;
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    let (entry, _) = state.hot.send.next_entry().unwrap();
    let frame = seal_frame(
        entry,
        &Plain::Data {
            body: vec![APP_USER],
        },
    )
    .unwrap();

    let before = r.diagnostics(&fp(1)).unwrap();
    let (out, disposition) = r.on_carrier_with_disposition(&frame);
    assert_eq!(disposition, Disposition::Accepted, "the entry is consumed");
    assert!(
        node_support::delivered(&out).is_empty(),
        "nothing delivered"
    );
    let after = r.diagnostics(&fp(1)).unwrap();
    assert_eq!(
        after.invalid_plaintexts,
        before.invalid_plaintexts + 1,
        "counted as M-06"
    );
    assert_eq!(after.aead_failures, before.aead_failures);
}

// ---------------------------------------------------- the session API

struct SessionSide {
    store: Store<MemMedium>,
    session: Session,
    rng: CheckedEntropy<SeqEntropy>,
}

/// A full session of the pairing used by `m4b_session`, with the capability
/// exchange stored as done when `exchanged` is set.
fn session_side(role: Role, exchanged: bool) -> SessionSide {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut store = Store::format_keeping(MemMedium::new(8, 16), &mut rng).unwrap();
    let seed = FullSeed {
        role,
        s0: SecretBytes::new([0x31; 32]),
        th: [3; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
        x0_public,
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x32; 32]),
    };
    let peer = match role {
        Role::I => [2; 32],
        Role::R => [1; 32],
    };
    let session =
        Session::establish_full(&mut store, 0, peer, seed, MESHTASTIC, false, &mut rng).unwrap();
    let session = if exchanged {
        drop(session);
        caps_support::exchanged::<_, SeqEntropy>(&mut store, 0, MESHTASTIC, &mut NoAudit).unwrap()
    } else {
        session
    };
    SessionSide {
        store,
        session,
        rng,
    }
}

/// C8B-9, mutant M69 (no K-04 at `Session::on_frame`). Draft §7.8.6 K-04: a
/// frame longer than this side's own `max_frame` under a tag a full session
/// holds is refused before any AEAD trial, counted, with nothing stored
/// changed and no entry used. The session API reports `Capability(K04)`;
/// without the row the frame would be M-01. The genuine frame, whose entry
/// was not used, is then delivered.
#[test]
fn the_session_api_refuses_an_oversize_frame_under_a_held_tag_as_k04() {
    let mut i = session_side(Role::I, true);
    let mut r = session_side(Role::R, true);
    let mut sent = i
        .session
        .send_message(&mut i.store, b"genuine", 0, &mut NoAudit, Some(&mut i.rng))
        .unwrap()
        .frames;
    let frame = sent.pop().expect("the message frame");
    for earlier in &sent {
        r.session
            .on_frame(&mut r.store, earlier, 0, &mut NoAudit, Some(&mut r.rng))
            .unwrap();
    }
    let mut oversize = frame.clone();
    oversize.resize(MESHTASTIC.max_frame + 1, 0);

    let stored = r.session.encode_state().unwrap();
    let result = r
        .session
        .on_frame(&mut r.store, &oversize, 0, &mut NoAudit, Some(&mut r.rng));
    assert_eq!(
        result.map(drop),
        Err(CoreError::Capability(CapsFailure::K04))
    );
    assert_eq!(r.session.encode_state().unwrap(), stored, "nothing changed");
    assert_eq!(r.session.capabilities().unwrap().oversize_frames, 1);

    let released = r
        .session
        .on_frame(&mut r.store, &frame, 0, &mut NoAudit, Some(&mut r.rng))
        .unwrap();
    assert_eq!(
        released
            .deliver
            .as_ref()
            .map(|body| body.as_bytes().to_vec()),
        Some(b"genuine".to_vec()),
        "its entry was not used"
    );
}

/// C8B-8, mutant M67 (the committed RESYNCs dropped when the statement's
/// commit fails). A fresh I owes its hello RESYNC and its statement at the
/// first poll. Power is cut at every mutation of that poll. For a cut inside
/// the statement's commit the RESYNC is already committed: the poll must
/// release it (draft §7.8.5 "Sending"), not an error and not nothing.
#[test]
fn a_poll_whose_statement_commit_fails_still_releases_the_committed_resync() {
    let total = {
        let mut side = session_side(Role::I, false);
        let start = side.store.medium().mutations();
        let released = side
            .session
            .poll(&mut side.store, 1, &mut NoAudit, Some(&mut side.rng))
            .unwrap();
        assert_eq!(
            released.frames.len(),
            2,
            "premise: the RESYNC, then the statement"
        );
        side.store.medium().mutations() - start
    };
    let mut resync_alone = 0;
    for n in 0..total {
        for torn in [false, true] {
            let mut side = session_side(Role::I, false);
            let at = side.store.medium().mutations() + n;
            side.store.medium_mut().fail_at(at, torn);
            let result = side
                .session
                .poll(&mut side.store, 1, &mut NoAudit, Some(&mut side.rng));
            if let Ok(released) = result {
                assert_eq!(released.frames.len(), 1, "cut {n}, torn {torn}: one frame");
                assert_eq!(
                    released.frames[0][0], 0x05,
                    "cut {n}, torn {torn}: a RESYNC"
                );
                resync_alone += 1;
            }
        }
    }
    assert!(
        resync_alone > 0,
        "some cut falls in the statement's commit after the RESYNC's"
    );
}

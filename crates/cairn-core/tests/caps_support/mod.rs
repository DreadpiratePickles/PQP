//! R7-C8 (design note section 13, category 1) for session-level tests: the
//! state a completed capability exchange leaves, written into a fresh
//! session's store. At the session level only `poll` releases a statement,
//! and a statement takes a message entry, so these tests would see their
//! positions move. Like the M4b fixture `conformance/tests/m4b/limit.rs::
//! exchange`, this writes the exchanged state (the peer's generation-1
//! statement accepted, `acked` = 1) into the stored record and loads the
//! session again; no message entry is used.
#![allow(dead_code)]

use cairn_core::{codec, Audit, CoreError, Profile, Session};
use cairn_primitives::Entropy;
use cairn_store::{Medium, Store};

/// Write the exchanged state into `store`'s fresh full session `slot` and
/// load it with `profile`. Both sides of these tests state the same profile,
/// so the peer's accepted fields are this side's own. The load must release
/// nothing.
pub fn exchanged<M: Medium, E: Entropy>(
    store: &mut Store<M>,
    slot: u8,
    profile: Profile,
    audit: &mut dyn Audit,
) -> Result<Session, CoreError> {
    let (hot, cold) = store.load_session(slot).unwrap();
    let mut state = codec::decode_state(&hot, &cold)?;
    let caps = &mut state.hot.counters.caps;
    assert_eq!(
        (caps.own_generation, caps.peer_generation, caps.acked),
        (1, 0, 0),
        "a fresh full session: generation 1 stated, nothing accepted or acknowledged"
    );
    caps.peer_generation = 1;
    caps.peer = caps.own;
    caps.acked = 1;
    let (hot, cold) = codec::encode_state(&state)?;
    store
        .commit_session::<E>(slot, &hot, Some(&cold), None)
        .unwrap();
    let (session, released) = Session::load::<M, E>(store, slot, profile, false, audit, None)?;
    assert!(
        released.frames.is_empty() && released.deliver.is_none(),
        "a fresh session's load releases nothing"
    );
    Ok(session)
}

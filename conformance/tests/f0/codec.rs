//! F0 units: codec version 2 and the persisted state (plan 2026-11-21, 1.1
//! to 1.3, 1.4a, 4.1 "Codec and state").
//!
//! Offsets inside a version-2 record are this plan's own decision (1.1: the
//! field order of the tables is the byte order); each is reached from a
//! marker the test placed (see `state.rs`) and checked against the value the
//! test put there before it is patched, so a layout that departs from 1.1
//! fails with a message naming the field instead of passing by accident.

use cairn_conformance::record_bounds::{braid_last_index, record_bounds};
use cairn_conformance::spec;
use cairn_core::braid::BraidState;
use cairn_core::chain::{SendChain, MAX_BLOCK};
use cairn_core::codec::{decode_state, encode_state, hot_bound};
use cairn_core::ratchet::RatchetState;
use cairn_core::session::{ChainRole, OtherRecvChain, SessionState};
use cairn_core::{Authenticator, CoreError, FailureId, Role, Session, SessionSeed, MESHTASTIC};
use cairn_primitives::mlkem768_inc::{DK_LEN, ENCAPS_STATE_LEN};
use cairn_primitives::SecretBytes;
use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp, ReadFault};
use cairn_store::{SessionStatus, Store, StoreError};

use crate::state::{self, marker, Shape, ALL_BRAID};
use crate::support::*;

const S02: CoreError = CoreError::Reject(FailureId::S02);

/// R7-C8 (proposed ruling, `stages/00_design/output/u5_capabilities_design.md`
/// section 9; draft `docs/spec-drafts/v0.4/capabilities.md` §7.8.7): the core
/// codec version is 3, and the hot record holds 28 more bytes of capability
/// state: own generation (4), own capability fields (8), the peer's accepted
/// generation (4) and capability fields (8), and `acked` (4). They follow the
/// counters row, before the skipped section (the layout the review measured,
/// `stages/03_verify/output/c8_oracle_review.md` section 4).
const HOT_VERSION: u8 = 3;
const CAPS_HOT: usize = 4 + 8 + 4 + 8 + 4;

fn enc(st: &SessionState) -> (Vec<u8>, Vec<u8>) {
    let (hot, cold) = must(encode_state(st), "encode_state");
    (hot.to_vec(), cold.to_vec())
}

fn assert_s02(hot: &[u8], cold: &[u8], what: &str) {
    match decode_state(hot, cold) {
        Err(e) => assert_eq!(e, S02, "{what}: expected Reject(S02)"),
        Ok(_) => panic!("{what}: decoded, expected Reject(S02)"),
    }
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Offsets of the sending chain's resync part (1.1 row 3), from its `RSK`.
mod send_resync_at {
    pub const A: usize = 32;
    pub const F_FLAG: usize = 36;
    pub const F: usize = 37;
}

fn resync_part_offsets(f_len: usize) -> (usize, usize, usize, usize, usize) {
    // F, F.ack_epoch, F.ack_block, F.flags, m, A (1.1 row 3).
    let ack_epoch = send_resync_at::F + f_len;
    let ack_block = ack_epoch + 4;
    let flags = ack_block + 4;
    let m = flags + 1;
    let a_big = m + 1;
    (ack_epoch, ack_block, flags, m, a_big)
}

/// Unit `f0-hot-v2-round-trip`.
pub fn f0_hot_v2_round_trip() {
    let st = state::state(&Shape::fullest());
    let (hot, cold) = enc(&st);
    assert_eq!(hot[0], HOT_VERSION, "hot version byte is 3 (1.3, R7-C8)");
    let back = must(decode_state(&hot, &cold), "decode_state");
    let (hot2, cold2) = enc(&back);
    assert_eq!(
        hot2, hot,
        "the fullest hot state re-encodes to identical bytes"
    );
    assert_eq!(cold2, cold);
    assert_eq!(back.hot.others.len(), 2);
    assert!(back.hot.proposed.is_some());
    assert_eq!(back.hot.skipped.len(), 64);
    assert_eq!(back.hot.counters.cadence_a, state::CADENCE_A);
    assert_eq!(back.hot.counters.braid, state::BRAID_HOT);
}

/// Unit `f0-cold-v2-round-trip`.
pub fn f0_cold_v2_round_trip() {
    for ratchet in [
        RatchetState::Wait,
        RatchetState::Turn,
        RatchetState::Proposing,
    ] {
        for braid in ALL_BRAID {
            let shape = Shape {
                role: Role::I,
                ratchet,
                braid,
                two_ahead: false,
            };
            let what = format!("{ratchet:?} / {braid:?}");
            let (hot, cold) = enc(&state::state(&shape));
            assert_eq!(cold[0], 2, "{what}: cold version byte is 2 (1.3)");
            let back = must(decode_state(&hot, &cold), &what);
            assert_eq!(back.cold.queue.len(), 2, "{what}: a queue of two");
            let b = back.cold.braid.as_ref().expect("braid present");
            assert_eq!(b.state, braid, "{what}");
            assert_eq!(
                state::slots_of(&b.slots),
                state::slot_set(braid),
                "{what}: slot set"
            );
            assert_eq!(back.cold.ratchet.as_ref().unwrap().state, ratchet, "{what}");
            assert_eq!(
                enc(&back),
                (hot, cold),
                "{what}: re-encodes to identical bytes"
            );
        }
    }
}

/// Unit `f0-hot-v2-strict`: each item of the 1.3 strictness list, versions
/// 0, 1, 2, 4 and 0xFF (every version but R7-C8's 3, below and above it),
/// one byte short, one byte past the end, and the R7-C8 capability states no
/// run reaches (draft §7.8.7 "Strict decoding") give `Reject(S02)`.
pub fn f0_hot_v2_strict() {
    let shape = Shape::fullest();
    let (hot, cold) = enc(&state::state(&shape));
    must(decode_state(&hot, &cold), "the base record decodes");

    // Constructive items (encoder total over the types, state.rs).
    let mut cases: Vec<(&str, SessionState)> = Vec::new();
    let mut s = state::state(&shape);
    s.hot.send_resync.last = None;
    cases.push(("a != 0 with F absent", s));
    let mut s = state::state(&shape);
    s.hot.send_resync.announced = 0;
    cases.push(("F present with a = 0", s));
    let mut s = state::state(&shape);
    s.hot.send = SendChain::restored(
        shape.cs(),
        state::SEND_BLOCK,
        0,
        state::entries("send", 32),
        state::secret("send bk"),
        true,
        state::ANNOUNCED,
    );
    cases.push(("send_lease < a + 1", s));
    let mut s = state::state(&shape);
    s.hot.send_resync.acked = MAX_BLOCK + 1;
    cases.push(("A > MAX_BLOCK", s));
    let mut s = state::state(&shape);
    s.hot.recv_resync.opened = MAX_BLOCK;
    cases.push(("r >= MAX_BLOCK", s));
    let mut s = state::state(&shape);
    s.hot.recv_resync.kept = MAX_BLOCK;
    s.hot.recv_resync.opened = MAX_BLOCK;
    cases.push(("k >= MAX_BLOCK", s));
    let mut s = state::state(&shape);
    s.hot.recv_resync.kept = state::OPENED + 1;
    cases.push(("k > r", s));
    let mut s = state::state(&shape);
    s.hot.others.push(OtherRecvChain {
        role: ChainRole::Ahead,
        chain: state::recv_chain("third", shape.cs() + 1, 1),
        resync: Some((Default::default(), state::secret("third rsk"))),
    });
    cases.push(("three other receive chains", s));
    let mut s = state::state(&shape);
    s.hot.others[1].role = ChainRole::Retained;
    s.hot.others[1].resync = None;
    cases.push(("two retained chains", s));
    let mut s = state::state(&shape);
    s.hot.counters.braid.emit_index = braid_last_index() + 1;
    cases.push(("emission index past the last chunk index", s));
    let mut s = state::state(&shape);
    s.hot.send = SendChain::restored(
        shape.cs(),
        state::SEND_BLOCK,
        0,
        state::entries("send33", 33),
        state::secret("send bk"),
        true,
        state::LEASE,
    );
    cases.push(("33 unused sending entries", s));
    for (what, s) in &cases {
        let (h, c) = enc(s);
        assert_s02(&h, c.as_slice(), what);
    }

    // Byte items, reached from markers through the field order of 1.1.
    let f_len = state::resync_frame_len();
    let rsk = find_once(&hot, &marker("send rsk"), "send RSK");
    let (ack_epoch, _ack_block, flags, m, a_big) = resync_part_offsets(f_len);
    assert_eq!(
        be32(&hot, rsk + send_resync_at::A),
        state::ANNOUNCED,
        "layout: a after RSK"
    );
    assert_eq!(
        hot[rsk + send_resync_at::F_FLAG],
        1,
        "layout: F present flag"
    );
    assert_eq!(
        be32(&hot, rsk + ack_epoch),
        shape.cs(),
        "layout: F.ack_epoch"
    );
    assert_eq!(be32(&hot, rsk + a_big), state::ACKED, "layout: A");
    let patch = |at: usize, value: u8, what: &str| {
        let mut h = hot.clone();
        h[at] = value;
        assert_s02(&h, &cold, what);
    };
    patch(rsk + m, 2, "m = 2");
    patch(rsk + flags, 2, "F.flags = 2");
    patch(rsk + send_resync_at::F_FLAG, 2, "F present flag 2");
    assert_eq!(hot[at::SEND_ENTERED], 1, "layout: entered");
    patch(at::SEND_ENTERED, 2, "entered = 2");
    assert_eq!(hot[at::SEND_INDEX], 0, "layout: sending index");
    patch(
        at::SEND_INDEX,
        u8::try_from(entries_per_block()).unwrap(),
        "sending index past its block",
    );
    let proposed_flag = rsk + a_big + 4;
    assert_eq!(hot[proposed_flag], 1, "layout: proposed-chain present flag");
    patch(proposed_flag, 2, "proposed-chain present flag 2");
    {
        let row = record_bounds().skipped_row;
        let count_at = hot.len() - 1 - 64 * row;
        assert_eq!(hot[count_at], 64, "layout: skipped count");
        let mut h = hot.clone();
        h[count_at] = 65;
        let last = h[h.len() - row..].to_vec();
        h.extend_from_slice(&last);
        assert_s02(&h, &cold, "65 skipped rows");
    }
    // The counters row is the 12 bytes before the capability state, which is
    // the CAPS_HOT bytes before the skipped section (1.1, R7-C8).
    let b = record_bounds();
    let counters = hot.len() - (1 + b.skipped_rows * b.skipped_row) - CAPS_HOT - 12;
    assert_eq!(
        hot[counters], 1,
        "layout: halted byte (the fullest state is halted)"
    );
    assert_eq!(
        u16::from_be_bytes([hot[counters + 1], hot[counters + 2]]),
        state::CADENCE_A,
        "layout: cadence (a) count after halted"
    );
    patch(counters, 2, "halted = 2");
    // R7-C8 strict decoding (round 3, C8O-20; draft §7.8.7 "Strict
    // decoding"): the 28 capability bytes follow the counters row. The
    // fixture holds a fresh full session's state (own generation 1, peer
    // generation 0 with zero fields, `acked` 0, `state::fresh_counters`).
    let caps = counters + 12;
    assert_eq!(be32(&hot, caps), 1, "layout: own generation 1");
    assert_eq!(be32(&hot, caps + 12), 0, "layout: no peer generation");
    assert_eq!(
        &hot[caps + 16..caps + 24],
        &[0u8; 8],
        "layout: no peer fields"
    );
    assert_eq!(be32(&hot, caps + 24), 0, "layout: nothing acknowledged");
    let own_fields: [u8; 8] = hot[caps + 4..caps + 12].try_into().unwrap();
    let with = |edits: &[(usize, &[u8])]| {
        let mut h = hot.clone();
        for (at, bytes) in edits {
            h[caps + at..caps + at + bytes.len()].copy_from_slice(bytes);
        }
        h
    };
    let one = 1u32.to_be_bytes();
    let two = 2u32.to_be_bytes();
    // A reachable state decodes: the peer's generation 1 with the same
    // fields as this side's, and generation 1 acknowledged.
    let exchanged = with(&[(12, &one), (16, &own_fields), (24, &one)]);
    must(
        decode_state(&exchanged, &cold),
        "a finished exchange decodes",
    );
    assert_s02(&with(&[(0, &[0u8; 4])]), &cold, "own generation 0");
    assert_s02(&with(&[(4, &[0u8; 2])]), &cold, "own max_frame 0");
    assert_s02(
        &with(&[(12, &one), (16, &own_fields), (24, &two)]),
        &cold,
        "acked above the own generation",
    );
    assert_s02(
        &with(&[(16, &[1u8])]),
        &cold,
        "a peer field byte with no peer generation",
    );
    assert_s02(
        &with(&[(24, &one)]),
        &cold,
        "acked 1 with no peer generation",
    );
    assert_s02(
        &with(&[(12, &one), (16, &own_fields), (18, &[0u8; 2])]),
        &cold,
        "peer max_body 0",
    );
    // Current receive chain: count byte after BK_(b+1); 33 rows.
    let recv_bk = find_once(&hot, &marker("recv bk"), "recv BK");
    assert_eq!(
        hot[recv_bk + 32],
        32,
        "layout: receive entry count after BK"
    );
    patch(recv_bk + 32, 33, "33 receive rows");
    // Other chains: role byte 9 bytes before BK (role, epoch, b).
    let retained = find_once(&hot, &marker("retained bk"), "retained BK") - 9;
    let ahead = find_once(&hot, &marker("ahead bk"), "ahead BK") - 9;
    let (r0, r1) = (hot[retained], hot[ahead]);
    assert_ne!(r0, r1, "layout: retained and ahead role bytes differ");
    let other = (0..=255u8).find(|v| *v != r0 && *v != r1).unwrap();
    patch(retained, other, "unknown chain role");
    assert_eq!(
        hot[retained - 1],
        2,
        "layout: other-chain count before the first role"
    );
    patch(retained - 1, 3, "other-chain count 3");

    // Every version but R7-C8's 3: those below it and those above it
    // (C8O-17: round 2 dropped the version above the current one).
    for version in [0u8, 1, 2, 4, 0xFF] {
        patch(0, version, &format!("hot version {version}"));
    }
    assert_s02(&hot[..hot.len() - 1], &cold, "hot one byte short");
    let mut longer = hot.clone();
    longer.push(0);
    assert_s02(&longer, &cold, "hot one byte past the end");
}

/// Unit `f0-cold-v2-strict`.
pub fn f0_cold_v2_strict() {
    let shape = Shape::fullest();
    let (hot, cold) = enc(&state::state(&shape));
    must(decode_state(&hot, &cold), "the base record decodes");
    let patch_cold = |edit: &dyn Fn(&mut Vec<u8>), what: &str| {
        let mut c = cold.clone();
        edit(&mut c);
        assert_s02(&hot, &c, what);
    };
    // Role byte (version, role first, 1.1).
    let role_r = enc(&state::state(&Shape {
        role: Role::R,
        ..shape
    }))
    .1[1];
    let bad_role = (0..=255u8).find(|v| *v != cold[1] && *v != role_r).unwrap();
    patch_cold(&|c| c[1] = bad_role, "unknown role");
    // Ratchet state byte: 5 bytes before RK (state, cs, RK).
    let rk = find_once(&cold, &marker("rk"), "RK");
    assert_eq!(be32(&cold, rk - 4), shape.cs(), "layout: cs before RK");
    let mut codes = Vec::new();
    for r in [
        RatchetState::Wait,
        RatchetState::Turn,
        RatchetState::Proposing,
    ] {
        let c = enc(&state::state(&Shape {
            ratchet: r,
            ..shape
        }))
        .1;
        codes.push(c[find_once(&c, &marker("rk"), "RK") - 5]);
    }
    for value in [3u8, 0xff] {
        if !codes.contains(&value) {
            patch_cold(
                &|c| c[rk - 5] = value,
                &format!("ratchet state byte {value}"),
            );
        }
    }
    // The ratchet state "Halted" is not stored: the halt is the hot flag (1.1, R7-26).
    let mut halted = state::state(&shape);
    halted.cold.ratchet.as_mut().unwrap().state = RatchetState::Halted;
    // An encoder that has no code for it may refuse it instead (the one
    // exception to the totality assumption of state.rs).
    if let Ok((h, c)) = encode_state(&halted) {
        assert_s02(&h, &c, "ratchet state Halted in the cold record");
    }
    // Queue count: one byte before the first entry (epoch u64, key, confirmed).
    let key1 = find_once(&cold, &marker("queued 1"), "first queued key");
    assert_eq!(cold[key1 - 9], 2, "layout: queue count");
    patch_cold(&|c| c[key1 - 9] = 3, "queue count 3");
    // Braid: present flag, state, epoch u64 after the second queued entry.
    let key2 = find_once(&cold, &marker("queued 2"), "second queued key");
    let present = key2 + 32 + 1;
    assert_eq!(cold[present], 1, "layout: Braid present flag");
    let epoch_at = present + 2;
    assert_eq!(
        u64::from_be_bytes(cold[epoch_at..epoch_at + 8].try_into().unwrap()),
        shape.braid_epoch(),
        "layout: Braid epoch"
    );
    patch_cold(&|c| c[present] = 2, "Braid present flag 2");
    patch_cold(&|c| c[epoch_at..epoch_at + 8].fill(0), "Braid epoch 0");
    {
        // Epoch 2 to 0 keeps the parity, so only the epoch >= 1 rule refuses it.
        let r_shape = Shape {
            role: Role::R,
            ..shape
        };
        let (rh, rc) = enc(&state::state(&r_shape));
        let at2 = find_once(&rc, &marker("queued 2"), "second queued key") + 33 + 2;
        assert_eq!(
            u64::from_be_bytes(rc[at2..at2 + 8].try_into().unwrap()),
            2,
            "layout: R's Braid epoch"
        );
        let mut c = rc.clone();
        c[at2..at2 + 8].fill(0);
        assert_s02(&rh, &c, "Braid epoch 0 (from 2)");
    }
    // A Braid state byte whose slot set differs from the slots present.
    let mut braid_codes = Vec::new();
    for braid in ALL_BRAID {
        let c = enc(&state::state(&Shape { braid, ..shape })).1;
        let p = find_once(&c, &marker("queued 2"), "second queued key") + 33;
        braid_codes.push((braid, c[p + 1]));
    }
    for (braid, code) in &braid_codes {
        if state::slot_set(*braid) != state::slot_set(shape.braid) {
            patch_cold(
                &|c| c[present + 1] = *code,
                &format!("Braid state {braid:?} with the slots of {:?}", shape.braid),
            );
        }
    }
    assert_s02(&hot, &cold[..cold.len() - 1], "cold one byte short");
    let mut longer = cold.clone();
    longer.push(0);
    assert_s02(&hot, &longer, "cold one byte past the end");
    // The version byte: only 2 (1.3), as for the hot record. Stage E review
    // of PR #28: accepting version 1 survived without these cases.
    for version in [0u8, 1, 3] {
        patch_cold(&|c| c[0] = version, &format!("cold version {version}"));
    }
}

/// Unit `f0-cold-braid-parity` (Stage E review of PR #28; implementer's
/// ruling 4 of 2026-11-23, §10.3: the ek sender is I in odd epochs). A Braid
/// state must belong to the role's side of its epoch: every state, for both
/// roles, moved to an epoch of the other parity is S-02. The case named by
/// the review is role I, epoch 2, KeysSampled.
pub fn f0_cold_braid_parity() {
    for role in [Role::I, Role::R] {
        for braid in ALL_BRAID {
            let shape = Shape {
                role,
                braid,
                ..Shape::fullest()
            };
            let what = format!("{role:?}, {braid:?}");
            let (hot, cold) = enc(&state::state(&shape));
            must(decode_state(&hot, &cold), &what);
            let epoch_at = find_once(&cold, &marker("queued 2"), "second queued key") + 33 + 2;
            let epoch = shape.braid_epoch();
            assert_eq!(
                u64::from_be_bytes(cold[epoch_at..epoch_at + 8].try_into().unwrap()),
                epoch,
                "{what}: layout: Braid epoch"
            );
            // 1 <-> 2 flips the parity and keeps epoch >= 1, so only the
            // parity rule refuses it.
            let other = 3 - epoch;
            let mut c = cold.clone();
            c[epoch_at..epoch_at + 8].copy_from_slice(&other.to_be_bytes());
            assert_s02(&hot, &c, &format!("{what} in epoch {other}"));
        }
    }
    // The review's case, spelled out.
    let shape = Shape {
        role: Role::I,
        braid: BraidState::KeysSampled,
        ..Shape::fullest()
    };
    assert_eq!(shape.braid_epoch(), 1, "I samples keys in odd epochs");
}

fn store_records(hot: &[u8], cold: &[u8]) -> (Rng, Store<MemMedium>) {
    let mut r = rng(9);
    let mut store = new_store(&mut r);
    store
        .create_session(0, fp(2), SessionStatus::Paired, hot, cold, &mut r)
        .unwrap();
    (r, store)
}

/// Unit `f0-cross-record-checks`.
pub fn f0_cross_record_checks() {
    let base = Shape::fullest();
    let cases: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        {
            // Hot sending epoch cs + 1 against cold cs, in Turn (no proposed
            // chain whose epoch could hide the check).
            let turn = Shape {
                ratchet: RatchetState::Turn,
                ..base
            };
            let mut s = state::state(&turn);
            let cs = turn.cs();
            s.hot.send = SendChain::restored(
                cs + 1,
                state::SEND_BLOCK,
                0,
                state::entries("send", 32),
                state::secret("send bk"),
                true,
                state::LEASE,
            );
            let (h, c) = enc(&s);
            ("hot sending epoch != cold cs", h, c)
        },
        {
            // A proposed chain (hot of Proposing) with the cold of Turn.
            let h = enc(&state::state(&base)).0;
            let c = enc(&state::state(&Shape {
                ratchet: RatchetState::Turn,
                ..base
            }))
            .1;
            ("proposed chain outside Proposing", h, c)
        },
        {
            let mut s = state::state(&base);
            s.hot.others[0].chain = state::recv_chain("retained", base.cs() - 2, 32);
            let (h, c) = enc(&s);
            ("receive chain below cs - 1", h, c)
        },
        {
            let mut s = state::state(&base);
            s.hot.others[1].chain = state::recv_chain("ahead", base.cs() + 2, 32);
            let (h, c) = enc(&s);
            ("receive chain above cs + 1", h, c)
        },
    ];
    let (hot, cold) = enc(&state::state(&base));
    let (_r, mut store) = store_records(&hot, &cold);
    must(
        load(&mut store, 0, MESHTASTIC),
        "the consistent records load",
    );
    for (what, h, c) in cases {
        let (_r, mut store) = store_records(&h, &c);
        let mutations = store.medium().mutations();
        match load(&mut store, 0, MESHTASTIC) {
            Err(e) => assert_eq!(e, S02, "{what}"),
            Ok(_) => panic!("{what}: loaded, expected Reject(S02)"),
        }
        assert_eq!(
            store.medium().mutations(),
            mutations,
            "{what}: load writes nothing"
        );
        assert_eq!(
            records(&store, 0),
            (h, c),
            "{what}: the store keeps both records"
        );
    }
}

/// The M2 version-1 hot layout (`m2_support::at`, plan 1.1): version,
/// sending chain (epoch, block, index, entered, lease, BK, count), receive
/// chain (epoch, b, BK, count), skipped count.
fn v1_hot() -> Vec<u8> {
    let mut out = vec![1u8];
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&marker("v1 send bk"));
    out.push(0);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&marker("v1 recv bk"));
    out.push(0);
    out.push(0);
    out
}

/// Unit `f0-v1-record-is-s02`.
pub fn f0_v1_record_is_s02() {
    let v1 = v1_hot();
    let (_, cold) = enc(&state::state(&Shape::fullest()));
    match decode_state(&v1, &cold) {
        Err(e) => assert_eq!(e, S02, "a version-1 hot record is S-02 (1.3)"),
        Ok(_) => panic!("a version-1 hot record decoded; version 2 refuses it (1.3)"),
    }
    match cairn_core::codec::decode_hot(&v1) {
        Err(e) => assert_eq!(e, S02, "decode_hot refuses version 1 (1.3)"),
        Ok(_) => panic!("decode_hot accepted a version-1 record"),
    }
}

/// Offsets of the M2 version-1 sending chain (`crates/cairn-core/tests/m2_support/mod.rs`,
/// module `at`), which version 2 keeps (plan 1.1).
mod at {
    pub const SEND_BLOCK: usize = 5;
    pub const SEND_INDEX: usize = 9;
    pub const SEND_ENTERED: usize = 10;
    pub const SEND_LEASE: usize = 11;
    pub const SEND_COUNT: usize = 47;
}

/// Unit `f0-hot-prefix-is-m2-layout`. R sends, I receives: a fresh I's first
/// send starts at (1, 0) under rule (d) (M3), R's stays at (0, 0). Rule (b)
/// may put RESYNC(1) before R's message (1, 0); every frame is delivered in
/// order, and the RESYNC changes no position of I (1 is b + 1).
pub fn f0_hot_prefix_is_m2_layout() {
    let mut p = legacy_pair(MESHTASTIC);
    let skip = [3u32, 5];
    for n in 0..40u32 {
        let body = format!("m{n}");
        let frames = message_frames(&must(
            send_msg(&mut p.r, &mut p.sr, body.as_bytes()),
            "send",
        ));
        if skip.contains(&n) {
            assert_eq!(frames.len(), 1, "a skipped send is a message in block 0");
        } else {
            forward(&frames, Some(body.as_bytes()), "on_frame", |f| {
                on_frame(&mut p.i, &mut p.si, f)
            });
        }
    }
    let (hot, _) = records(&p.sr, 0);
    assert_eq!(hot[0], HOT_VERSION, "version byte 3 (R7-C8)");
    assert_eq!(be32(&hot, at::SEND_BLOCK), 1, "block after 40 sends");
    assert_eq!(hot[at::SEND_INDEX], 8, "index after 40 sends");
    assert_eq!(hot[at::SEND_ENTERED], 1, "entered");
    assert_eq!(be32(&hot, at::SEND_LEASE), 2, "lease of block 1");
    assert_eq!(hot[at::SEND_COUNT], 24, "unused entries of block 1");
    // I's hot record ends with the skipped count and rows (epoch, counter, entry).
    let (rhot, _) = records(&p.si, 0);
    let row = record_bounds().skipped_row;
    let start = rhot.len() - 1 - skip.len() * row;
    assert_eq!(usize::from(rhot[start]), skip.len(), "skipped count");
    for (k, n) in skip.iter().enumerate() {
        let at = start + 1 + k * row;
        assert_eq!(be32(&rhot, at), 0, "skipped epoch");
        assert_eq!(be32(&rhot, at + 4), *n, "skipped counter");
        assert_eq!(
            &rhot[at + 8..at + row],
            &spec_entry("r2i", 0, *n as u8),
            "skipped entry"
        );
    }
}

/// The fullest hot length of plan 1.2, from the 1.1 layout and the spec readers.
fn fullest_hot_len() -> (usize, usize, usize) {
    let e = entry_len();
    let key = 32; // BK, RSK, chain keys: 32 bytes (1.1)
    let send_fixed = 4 + 4 + 1 + 1 + 4 + key + 1; // epoch, block, index, entered, lease, BK, count
    let resync = key + 4 + 1 + state::resync_frame_len() + 4 + 4 + 1 + 1 + 4;
    let n = entries_per_block();
    let send = send_fixed + n * e + resync;
    let proposed = 1 + 4 + key + key;
    let recv_fixed = 4 + 4 + key + 1;
    let recv_resync = key + 4 + 4;
    let recv = recv_fixed + n * (1 + e) + recv_resync;
    let other = 1 + recv_fixed + n * (1 + e) + recv_resync;
    // Counters, then the R7-C8 capability state.
    let counters = 1 + 2 + 2 + 2 + 2 + 2 + 1 + CAPS_HOT;
    let b = record_bounds();
    let skipped = 1 + b.skipped_rows * b.skipped_row;
    let total = 1 + send + proposed + recv + (1 + 2 * other) + counters + skipped;
    (total, send, recv + 1 + 2 * other)
}

/// Unit `f0-hot-bound-fullest`.
pub fn f0_hot_bound_fullest() {
    let (total, send, recv_terms) = fullest_hot_len();
    let b = record_bounds();
    let shape = Shape {
        two_ahead: true,
        ..Shape::fullest()
    };
    let (hot, _) = enc(&state::state(&shape));
    assert_eq!(
        hot.len(),
        total,
        "the fullest hot record has the length of 1.2"
    );
    assert_eq!(hot_bound(), total, "codec::hot_bound() is the 1.2 figure");
    assert!(
        total <= b.hot_total,
        "{total} within line 687's {}",
        b.hot_total
    );
    assert!(send <= b.send_chain, "sending-chain term {send}");
    assert!(
        recv_terms <= 3 * b.recv_chain + 102,
        "three receive-chain terms {recv_terms} (Q-8, N1)"
    );
}

/// The fullest cold length of plan 1.2 for a Braid state's slot set.
fn cold_len(braid: BraidState) -> usize {
    let key = 32;
    let fixed = 1 + 1 + 3 * key; // version, role, th, fp_I, fp_R
    let ratchet = 1 + 4 + key + (1 + key + 1) + (1 + key + key + 1);
    let queue = 1 + 2 * (8 + key + 1);
    let braid_fixed = 1 + 1 + 8 + 2 * key + 6;
    let header = spec::frame_fields("Braid HDR object")
        .iter()
        .find(|(name, _)| name == "header")
        .map(|(_, n)| *n)
        .unwrap();
    let [dk, hdr, ek, ct1, ct2, encaps] = state::slot_set(braid);
    let mut slots = 0;
    if dk {
        slots += DK_LEN;
    }
    if hdr {
        slots += if state::is_sender_state(braid) {
            spec::frame_total("Braid HDR object")
        } else {
            header
        };
    }
    if ek {
        slots += spec::frame_total("Braid EK object");
    }
    if ct1 {
        slots += spec::frame_total("Braid CT1 object");
    }
    if ct2 {
        slots += spec::frame_total("Braid CT2 object");
    }
    if encaps {
        slots += ENCAPS_STATE_LEN;
    }
    fixed + ratchet + queue + braid_fixed + slots
}

/// Unit `f0-cold-bound-fullest`.
pub fn f0_cold_bound_fullest() {
    let b = record_bounds();
    let cold_terms: usize = b.cold_terms.iter().sum();
    let mut largest = 0;
    for (role, braid) in [
        (Role::I, BraidState::Ct1Received),
        (Role::I, BraidState::EkSentCt1Received),
        (Role::R, BraidState::EkReceivedCt1Sampled),
        (Role::R, BraidState::Ct1Received),
    ] {
        let shape = Shape {
            role,
            braid,
            ..Shape::fullest()
        };
        let (_, cold) = enc(&state::state(&shape));
        assert_eq!(
            cold.len(),
            cold_len(braid),
            "{role:?} {braid:?}: length of 1.2"
        );
        assert!(
            cold.len() <= cold_terms,
            "{role:?} {braid:?} within line 687's terms"
        );
        largest = largest.max(cold.len());
    }
    assert_eq!(
        largest,
        cold_len(BraidState::Ct1Received),
        "the ek sender's set is the largest"
    );
    assert!(largest <= b.cold_about, "within line 687's about 7.3 KB");
}

/// Unit `f0-cold-written-only-on-change`.
pub fn f0_cold_written_only_on_change() {
    let mut p = legacy_pair(MESHTASTIC);
    let (from_i, from_r) = (p.si.medium().op_log().len(), p.sr.medium().op_log().len());
    for n in 0..100u32 {
        let body = format!("i{n}");
        deliver(
            (&mut p.i, &mut p.si),
            (&mut p.r, &mut p.sr),
            body.as_bytes(),
        );
        let body = format!("r{n}");
        deliver(
            (&mut p.r, &mut p.sr),
            (&mut p.i, &mut p.si),
            body.as_bytes(),
        );
    }
    for (what, store, from) in [("I", &p.si, from_i), ("R", &p.sr, from_r)] {
        let cold_writes = store.medium().op_log()[from..]
            .iter()
            .filter(
                |op| matches!(op, MemOp::WriteRecord { record_id, .. } if *record_id == cold_id(0)),
            )
            .count();
        assert_eq!(
            cold_writes, 0,
            "{what}: no cold-record program after creation"
        );
    }
}

fn decoded(store: &St) -> SessionState {
    let (hot, cold) = records(store, 0);
    must(decode_state(&hot, &cold), "decode_state")
}

/// Unit `f0-establish-full-writes-every-section`.
pub fn f0_establish_full_writes_every_section() {
    let p = full_pair();
    let (_, x0_public) = x0();
    let probe = [0x5c; 64];
    let expect_mac = Authenticator::init(1, &SecretBytes::new(B_INIT))
        .unwrap()
        .mac_hdr(1, &probe)
        .unwrap();
    let i = decoded(&p.si);
    let ri = i.cold.ratchet.as_ref().expect("I has a ratchet");
    assert_eq!(
        (ri.state, ri.cs),
        (RatchetState::Turn, 0),
        "I: Turn at c = 0"
    );
    assert_eq!(ri.peer_x, Some(x0_public), "I: peer_x = X_0");
    let bi = i.cold.braid.as_ref().expect("I has a Braid");
    assert_eq!((bi.state, bi.epoch), (BraidState::KeysUnsampled, 1));
    assert_eq!(
        bi.auth.mac_hdr(1, &probe).unwrap(),
        expect_mac,
        "I: Authenticator::init(1, B_init)"
    );
    assert!(i.cold.queue.is_empty(), "I: empty queue");
    let r = decoded(&p.sr);
    let rr = r.cold.ratchet.as_ref().expect("R has a ratchet");
    assert_eq!(
        (rr.state, rr.cs),
        (RatchetState::Wait, 0),
        "R: Wait at c = 0"
    );
    let own = rr.own.as_ref().expect("R holds x_0");
    assert_eq!(own.public, x0_public, "R: its own X_0");
    assert_eq!(own.x.expose(), x0().0.expose(), "R: its own x_0");
    let br = r.cold.braid.as_ref().expect("R has a Braid");
    assert_eq!((br.state, br.epoch), (BraidState::NoHeaderReceived, 1));
    assert_eq!(
        br.auth.mac_hdr(1, &probe).unwrap(),
        expect_mac,
        "R: Authenticator::init(1, B_init)"
    );
    assert!(r.cold.queue.is_empty(), "R: empty queue");
    assert_eq!(p.i.view().ratchet, Some(RatchetState::Turn));
    assert_eq!(p.r.view().braid, Some((BraidState::NoHeaderReceived, 1)));
}

/// Unit `f0-b-init-not-stored`.
pub fn f0_b_init_not_stored() {
    let p = full_pair();
    for (what, store) in [("I", &p.si), ("R", &p.sr)] {
        let (hot, cold) = records(store, 0);
        assert!(!hot.is_empty() && !cold.is_empty());
        assert!(!contains(&hot, &B_INIT), "{what}: B_init in the hot record");
        assert!(
            !contains(&cold, &B_INIT),
            "{what}: B_init in the cold record"
        );
    }
}

/// Unit `f0-load-round-trip`.
pub fn f0_load_round_trip() {
    let mut p = full_pair();
    for (what, session, store) in [("I", p.i, p.si), ("R", p.r, p.sr)] {
        let view = session.view();
        let before = encoded(&session);
        assert_eq!(
            before,
            records(&store, 0),
            "{what}: RAM equals store after creation"
        );
        drop(session);
        let mut store = reboot(store, &mut p.rng);
        let (loaded, released) = must(load(&mut store, 0, MESHTASTIC), "load");
        assert_eq!(
            encoded(&loaded),
            records(&store, 0),
            "{what}: encode_state equals the records"
        );
        assert_eq!(
            encoded(&loaded),
            before,
            "{what}: the same state after the reboot"
        );
        assert_eq!(loaded.view(), view, "{what}: the same view");
        assert!(
            released.frames.is_empty(),
            "{what}: load seals nothing (B4)"
        );
        assert!(
            released.deliver.is_none() && released.notices.is_empty(),
            "{what}: {released:?}"
        );
    }
}

fn seed_k(role: Role, k: u8) -> SessionSeed {
    SessionSeed {
        s0: SecretBytes::new([0x30 + k; 32]),
        ..seed(role)
    }
}

struct Node3 {
    rng: Rng,
    a: Store<Faulty>,
    b: St,
    bs: Vec<Session>,
}

/// Node A holds sessions 0, 1, 2; node B holds their peers at the same indexes.
fn node3() -> Node3 {
    let mut r = rng(5);
    let mut a = Store::format_keeping(Faulty::new(MemMedium::new(8, 16)), &mut r).unwrap();
    let mut b = new_store(&mut r);
    let mut bs = Vec::new();
    for k in 0..3u8 {
        Session::establish(
            &mut a,
            k,
            fp(20 + k),
            seed_k(Role::I, k),
            MESHTASTIC,
            &mut r,
        )
        .unwrap();
        bs.push(
            Session::establish(
                &mut b,
                k,
                fp(10 + k),
                seed_k(Role::R, k),
                MESHTASTIC,
                &mut r,
            )
            .unwrap(),
        );
    }
    Node3 { rng: r, a, b, bs }
}

fn reboot_a(a: Store<Faulty>, r: &mut Rng, edit: impl FnOnce(&mut Faulty)) -> Store<Faulty> {
    let mut medium = a.into_medium();
    medium.inner = medium.inner.reboot();
    medium.io_on_record = None;
    edit(&mut medium);
    Store::boot(medium, r).unwrap().0
}

fn writes_for(ops: &[MemOp], ids: &[u16]) -> usize {
    ops.iter()
        .filter(|op| match op {
            MemOp::WriteRecord { record_id, .. } | MemOp::DestroyRecord { record_id, .. } => {
                ids.contains(record_id)
            }
            MemOp::WriteKeySlot { bytes, .. } => {
                decode_slot(bytes).is_some_and(|slot| ids.contains(&slot.record_id))
            }
            _ => false,
        })
        .count()
}

/// Unit `f0-load-out-of-service-session-is-refused-alone`.
pub fn f0_load_out_of_service_session_is_refused_alone() {
    enum Fault {
        BootCommit,
        LaterVersion,
        Lost,
        ReadError,
    }
    for fault in [
        Fault::BootCommit,
        Fault::LaterVersion,
        Fault::Lost,
        Fault::ReadError,
    ] {
        let mut n = node3();
        let (hot1, cold1) = records(&n.a, 1);
        let originals: Vec<(cairn_store::RecordSlot, Vec<u8>)> =
            [cairn_store::RecordSlot::A, cairn_store::RecordSlot::B]
                .into_iter()
                .filter_map(|slot| {
                    cairn_store::Medium::read_record(&n.a.medium().inner, hot_id(1), slot)
                        .unwrap()
                        .map(|bytes| (slot, bytes))
                })
                .collect();
        let (expect, what) = match fault {
            Fault::BootCommit => (StoreError::BootCommit, "failed boot commit (S-04, R7-38)"),
            Fault::LaterVersion => (StoreError::Unavailable, "later record version (R7-20)"),
            Fault::Lost => (StoreError::Lost, "lost record (S-01)"),
            Fault::ReadError => (
                StoreError::Medium(cairn_store::MediumError::Io),
                "unreadable record (R7-22 (ii))",
            ),
        };
        // The landed store fails a boot commit with S-04 only for a medium
        // error that is not a power loss (store_api.md); `fail_at` is a power
        // loss, so the fault is an `Io` on session 1's record write.
        let mut a = reboot_a(n.a, &mut n.rng, |m| match fault {
            Fault::BootCommit => m.io_on_record = Some(hot_id(1)),
            // A record a later build wrote: sealed at the next version under
            // the record's key, not an edited byte (which the AEAD refuses: S-01).
            Fault::LaterVersion => reseal_at_later_version(&mut m.inner, hot_id(1)),
            Fault::Lost => edit_record_slots(&mut m.inner, hot_id(1), |b| {
                let last = b.len() - 1;
                b[last] ^= 0x01;
            }),
            Fault::ReadError => {}
        });
        if let Fault::ReadError = fault {
            a.medium_mut()
                .inner
                .fail_reads(ReadFault::Record(hot_id(1)));
        }
        let mark = a.medium().inner.op_log().len();
        match Session::load::<_, Seq>(&mut a, 1, MESHTASTIC, false, &mut NoAuditSink, None) {
            Err(e) => assert_eq!(e, CoreError::Store(expect), "{what}"),
            Ok(_) => panic!("{what}: session 1 loaded"),
        }
        let mut s0 = must(
            Session::load::<_, Seq>(&mut a, 0, MESHTASTIC, false, &mut NoAuditSink, None),
            what,
        )
        .0;
        let mut s2 = must(
            Session::load::<_, Seq>(&mut a, 2, MESHTASTIC, false, &mut NoAuditSink, None),
            what,
        )
        .0;
        // Session 0 on A is I: its first send may carry the rule (d) hello
        // first (M3); every frame reaches `bs[0]` in order.
        let frames = message_frames(&must(
            s0.send_message::<_, Seq>(&mut a, b"to b0", 0, &mut NoAuditSink, None),
            what,
        ));
        forward(&frames, Some(&b"to b0"[..]), what, |f| {
            on_frame(&mut n.bs[0], &mut n.b, f)
        });
        let frames = message_frames(&must(send_msg(&mut n.bs[2], &mut n.b, b"to a2"), what));
        forward(&frames, Some(&b"to a2"[..]), what, |f| {
            s2.on_frame::<_, Seq>(&mut a, f, 0, &mut NoAuditSink, None)
        });
        assert_eq!(
            writes_for(&a.medium().inner.op_log()[mark..], &[hot_id(1), cold_id(1)]),
            0,
            "{what}: nothing written for session 1"
        );
        drop((s0, s2));
        let mut a = reboot_a(a, &mut n.rng, |m| {
            for (slot, bytes) in &originals {
                cairn_store::Medium::write_record(&mut m.inner, hot_id(1), *slot, bytes).unwrap();
            }
        });
        let (s1, _) = must(
            Session::load::<_, Seq>(&mut a, 1, MESHTASTIC, false, &mut NoAuditSink, None),
            "session 1 after the fault is removed",
        );
        assert_eq!(
            encoded(&s1),
            (hot1.clone(), cold1.clone()),
            "{what}: session 1 unchanged"
        );
    }
}

/// Unit `f0-decode-state-never-panics` (N22).
pub fn f0_decode_state_never_panics() {
    let (hot, cold) = enc(&state::state(&Shape::fullest()));
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let check = |h: &[u8], c: &[u8], what: &str| {
        let outcome = std::panic::catch_unwind(|| {
            let _ = cairn_core::codec::decode_hot(h);
            let _ = cairn_core::codec::decode_cold(c);
            decode_state(h, c).map(|st| must(encode_state(&st), "re-encode"))
        });
        match outcome {
            Err(_) => panic!("{what}: a decoder panicked"),
            Ok(Ok((h2, c2))) => {
                assert_eq!(
                    (&h2[..], &c2[..]),
                    (h, c),
                    "{what}: Ok only for records that re-encode"
                )
            }
            Ok(Err(_)) => {}
        }
    };
    for n in 0..100_000u32 {
        let len = (next() % 64) as usize + if n % 2 == 0 { 0 } else { hot.len() - 32 };
        let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        check(&bytes, &cold, "random hot");
        check(&hot, &bytes, "random cold");
    }
    for n in 0..100_000u32 {
        let (mut h, mut c) = (hot.clone(), cold.clone());
        let target = if n % 2 == 0 { &mut h } else { &mut c };
        match next() % 3 {
            0 => {
                let at = (next() as usize) % target.len();
                target[at] = next() as u8;
            }
            1 => {
                let cut = (next() as usize) % target.len();
                target.truncate(cut);
            }
            _ => {
                let extra = (next() % 8) as usize + 1;
                target.extend((0..extra).map(|_| next() as u8));
            }
        }
        check(&h, &c, "mutated record");
    }
}

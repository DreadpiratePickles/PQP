//! M4b units of the stored halt, of the halting frame and the cap, and of a
//! record on the wrong turn parity (plan 2026-11-21, 4.3 and 1.5, 1.7 halt
//! paragraph; spec §9.2 lines 701, 735 to 759, §13 R-01 to R-03 and S-02;
//! rulings R7-26 (i) to (iv), R7-37 as reviewed (iv); M4a ruling 11 and its
//! Stage C note, `stages/02_build/loop/m4a/progress.md`).
//!
//! Halting frames are DATA_RK frames the test seals under the peer's epoch-0
//! entry (0, 0) (or the epoch-1 entry the test derives with §9.1), received
//! by a session from `establish_full`:
//! - R-01: I in Turn at c = 0 gets a proposal under c (Turn/RX_P(c), line 745);
//! - R-02: R in Wait at c = 0 gets absorb = 1 with an empty queue (line 737);
//! - R-03: R in Wait gets the u-coordinate 0, whose X25519 output is all zero
//!   (line 721; the premise is checked by `m4as::zero_dh_points`).

use cairn_core::chain::{RecvChain, SendChain};
use cairn_core::codec::{decode_state, encode_state};
use cairn_core::ratchet::{OwnSecret, RatchetCold};
use cairn_core::resync::{RecvResync, SendResync};
use cairn_core::session::{ChainRole, OtherRecvChain, ProposedChain};
use cairn_core::{
    CoreError, FailureId, HaltCause, NoAudit, Notice, RatchetState, Released, Role, Session,
    MESHTASTIC,
};
use cairn_primitives::{x25519, SecretBytes};
use cairn_store::mem::MemOp;
use cairn_store::Store;

use crate::f0s;
use crate::limit::{
    boot_sending_at, count, data_rk_under, message_of, pair, proposal_of, recv, send, send_mode,
    snap, MODES,
};
use crate::m3s::{self, must, Seen, Seq, Side, St};
use crate::m4as;

// ---------------------------------------------------------------------------
// Halting frames.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    R01,
    R02,
    R03,
}

const ROWS: [Row; 3] = [Row::R01, Row::R02, Row::R03];

fn cause(row: Row) -> HaltCause {
    HaltCause::Table(match row {
        Row::R01 => FailureId::R01,
        Row::R02 => FailureId::R02,
        Row::R03 => FailureId::R03,
    })
}

/// The session the row halts: I (Turn at c = 0) for R-01, R (Wait) else.
fn victim(row: Row) -> Side {
    let (i, r) = pair();
    match row {
        Row::R01 => i,
        Row::R02 | Row::R03 => r,
    }
}

/// A public key the test draws (not a vector).
fn some_x(seed: u128) -> [u8; 32] {
    m4as::keypair(seed).1
}

/// The u-coordinate whose X25519 output with R's `x_0` is all zero.
fn zero_x() -> [u8; 32] {
    let (x0, _) = f0s::x0();
    m4as::zero_dh_points(&x0)[0]
}

/// The halting DATA_RK of `row`, under the peer's epoch-0 entry (0, `i`).
fn halting_frame(row: Row, i: u8, body: &[u8]) -> Vec<u8> {
    match row {
        Row::R01 => data_rk_under(&m3s::msg_entry("r2i", 0, i), some_x(0x01), 0, body),
        Row::R02 => data_rk_under(&m3s::msg_entry("i2r", 0, i), some_x(0x02), 1, body),
        Row::R03 => data_rk_under(&m3s::msg_entry("i2r", 0, i), zero_x(), 0, body),
    }
}

fn halted_by(row: Row) -> CoreError {
    CoreError::HaltedBy(cause(row))
}

// ---------------------------------------------------------------------------
// Checks.
// ---------------------------------------------------------------------------

/// The stored ratchet, queue length and sending chain as plain values.
type Kept = (
    (
        RatchetState,
        u32,
        [u8; 32],
        Option<[u8; 32]>,
        bool,
        Option<[u8; 32]>,
    ),
    usize,
    ((u32, u32, u8), u32, u32),
    bool,
);

fn kept(x: &Side) -> Kept {
    let st = x.stored();
    let r = st
        .cold
        .ratchet
        .as_ref()
        .expect("a full session has a ratchet");
    (
        (
            r.state,
            r.cs,
            *r.rk.expose(),
            r.peer_x,
            r.peer_absorb,
            r.own.as_ref().map(|o| o.public),
        ),
        st.cold.queue.len(),
        (
            st.hot.send.position(),
            st.hot.send.send_lease(),
            st.hot.send_resync.acked,
        ),
        st.hot.proposed.is_some(),
    )
}

/// Hot and cold record writes logged since `mark`.
fn writes_since(x: &Side, mark: usize) -> (usize, usize) {
    let ops = &x.store.medium().op_log()[mark..];
    let of = |id: u16| {
        ops.iter()
            .filter(|op| matches!(op, MemOp::WriteRecord { record_id, .. } if *record_id == id))
            .count()
    };
    (of(f0s::hot_id(0)), of(f0s::cold_id(0)))
}

/// Whether any stored receive chain (current, retained or ahead) still holds
/// the entry `entry`.
fn holds(x: &Side, entry: &[u8; 48]) -> bool {
    let tag = m3s::tag_of(entry);
    let st = x.stored();
    core::iter::once(&st.hot.recv)
        .chain(st.hot.others.iter().map(|o| &o.chain))
        .any(|chain| chain.tags().iter().any(|(t, _)| *t == tag))
}

/// `frame` halts `x` with `row`'s cause, in one hot-only receipt commit that
/// stores `halted = 1`, consumes the frame's entry and changes nothing else
/// of the ratchet, the queue or the sending chain (R7-26 (i), 1.5 "halt
/// caused by a frame"); nothing is released (the result is an `Err`).
fn assert_halts(x: &mut Side, frame: &[u8], entry: &[u8; 48], row: Row, what: &str) {
    let before = kept(x);
    assert!(holds(x, entry), "{what}: premise, the entry is held");
    let mark = x.store.medium().op_log().len();
    match recv(x, frame) {
        Err(e) => assert_eq!(e, halted_by(row), "{what}: the halting call's own result"),
        Ok(got) => panic!("{what}: the halting frame was accepted: {got:?}"),
    }
    assert_eq!(
        writes_since(x, mark),
        (1, 0),
        "{what}: one receipt commit, hot record only (no ratchet effect reaches the cold record)"
    );
    let st = x.stored();
    assert!(st.hot.counters.halted, "{what}: halted = 1 stored");
    assert!(
        !holds(x, entry),
        "{what}: the consuming commit erased the entry"
    );
    assert_eq!(kept(x), before, "{what}: nothing else of the frame applied");
    assert!(x.s.view().halted, "{what}: view().halted");
}

fn poll(x: &mut Side) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.poll::<_, Seq>(&mut x.store, 0, &mut audit, Some(&mut x.rng))
}

fn slot(x: &mut Side) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    x.s.on_slot::<_, Seq>(&mut x.store, 0, &mut audit, Some(&mut x.rng))
}

/// Every entry point of a halted session returns `Err(Halted)` and changes
/// nothing; it holds no tags (R7-26 (iv), line 755, 1.5 return rule).
fn assert_all_refused(x: &mut Side, frames: &[Vec<u8>], what: &str) {
    let before = snap(x);
    assert!(before.view.halted, "{what}: view().halted");
    assert!(
        before.tags.is_empty(),
        "{what}: a halted session holds no tags"
    );
    for mode in MODES {
        assert_eq!(
            send_mode(x, b"x", mode).map(drop),
            Err(CoreError::Halted),
            "{what}: send_message ({mode:?})"
        );
    }
    for (n, frame) in frames.iter().enumerate() {
        assert_eq!(
            recv(x, frame).map(drop),
            Err(CoreError::Halted),
            "{what}: on_frame {n}"
        );
    }
    assert_eq!(poll(x).map(drop), Err(CoreError::Halted), "{what}: poll");
    assert_eq!(slot(x).map(drop), Err(CoreError::Halted), "{what}: on_slot");
    assert_eq!(snap(x), before, "{what}: nothing changed");
}

/// `load` of a halted session: only `HaltedAtLoad`, no frame, no body.
fn assert_loads_halted(x: &mut Side, what: &str) {
    let released = must(x.reboot(), &format!("{what}: load of a halted session"));
    assert_eq!(
        released.notices,
        vec![Notice::HaltedAtLoad],
        "{what}: only HaltedAtLoad (no CapReleased, no CappedAtLoad)"
    );
    assert!(
        released.frames.is_empty() && released.deliver.is_none(),
        "{what}: load releases nothing: {released:?}"
    );
    assert!(
        x.stored().hot.counters.halted,
        "{what}: still stored halted"
    );
    assert!(x.s.view().halted, "{what}: view().halted");
}

// ---------------------------------------------------------------------------
// Units.
// ---------------------------------------------------------------------------

/// Unit `m4-halt-survives-reboot` (plan 4.3; e5; §13 R-01 to R-03 "Session
/// Halted"; line 755; R7-26 (i), (iv); plan 1.7 halt paragraph, D-14). For
/// each of R-01 (I, Turn/RX_P(c)), R-02 and R-03 (R, Wait/RX_P(c)): after an
/// accepted DATA (control), the halting DATA_RK returns `HaltedBy(Table)`,
/// stores `halted = 1` in one hot-only commit that consumes its entry and
/// applies nothing else; every entry point then returns `Err(Halted)`; after
/// each of two power losses `load` returns only `HaltedAtLoad`, the record is
/// still halted and every entry point (the halting frame replayed, a fresh
/// DATA, sends with any entropy source, `poll`, `on_slot`) is `Err(Halted)`.
pub fn m4_halt_survives_reboot() {
    for row in ROWS {
        let what = format!("{row:?}");
        let mut x = victim(row);
        let peer = x.peer_dir();
        let control = must(
            recv(&mut x, &crate::limit::data(peer, 0, 1, b"before the halt")),
            &format!("{what}: a DATA before the halt"),
        );
        assert_eq!(f0s::delivered(&control), Some(b"before the halt".to_vec()));
        let frame = halting_frame(row, 0, b"halting body");
        assert_halts(&mut x, &frame, &m3s::msg_entry(peer, 0, 0), row, &what);
        let later = vec![
            frame.clone(),
            crate::limit::data(peer, 0, 2, b"after the halt"),
        ];
        assert_all_refused(&mut x, &later, &format!("{what}: halted"));
        for b in 0..2 {
            let what = format!("{what}, boot {b}");
            assert_loads_halted(&mut x, &what);
            assert_all_refused(&mut x, &later, &what);
        }
    }
}

/// Unit `m4-halting-frame-not-delivered-after-reboot` (plan 4.3; R7-26 (i),
/// (iii); §7.4 step 7 "only after the commit succeeds, deliver"; plan 1.5
/// `commit_and_release` on Err; B6). The halting DATA_RK's body is never
/// delivered: (a) for each row, the halting call is an `Err`, and after each
/// of two power losses `load` delivers nothing and the replayed frame is
/// `Err(Halted)`. (b) R-02 with a power loss (clean and torn) at every medium
/// mutation of the halting receipt commit: the call is `Err(Reject(M09))`,
/// the session is halted in RAM (every later call `Err(Halted)`); after the
/// boot it is halted if the hot record was complete, and otherwise not
/// halted with the frame's entry still held, in which case the same frame is
/// judged again and halts (`HaltedBy(R02)`), never delivered; at the first
/// mutation the state before is kept.
pub fn m4_halting_frame_not_delivered_after_reboot() {
    let body = b"this body is never delivered";
    for row in ROWS {
        let what = format!("(a) {row:?}");
        let mut x = victim(row);
        let frame = halting_frame(row, 0, body);
        assert_eq!(
            recv(&mut x, &frame).map(drop),
            Err(halted_by(row)),
            "{what}"
        );
        for b in 0..2 {
            let released = must(x.reboot(), &format!("{what}, boot {b}"));
            assert!(
                released.deliver.is_none(),
                "{what}, boot {b}: load delivers nothing"
            );
            assert_eq!(
                recv(&mut x, &frame).map(drop),
                Err(CoreError::Halted),
                "{what}, boot {b}: the replayed frame"
            );
        }
    }

    let row = Row::R02;
    let entry = m3s::msg_entry("i2r", 0, 0);
    let frame = halting_frame(row, 0, body);
    let total = {
        let mut x = victim(row);
        let m0 = x.mutations();
        assert_eq!(
            recv(&mut x, &frame).map(drop),
            Err(halted_by(row)),
            "(b) reference"
        );
        x.mutations() - m0
    };
    assert!(total > 0, "(b): the halting call commits");
    for k in 0..total {
        for torn in [false, true] {
            let what = format!("(b) mutation {k}, torn {torn}");
            let mut x = victim(row);
            let m0 = x.mutations();
            let mark = x.store.medium().op_log().len();
            x.store.medium_mut().fail_at(m0 + k, torn);
            match recv(&mut x, &frame) {
                Err(CoreError::Reject(FailureId::M09)) => {}
                other => panic!("{what}: expected Err(Reject(M09)), got {other:?}"),
            }
            assert!(x.s.view().halted, "{what}: halted in RAM (R7-26 (iii))");
            assert_eq!(
                send(&mut x, b"x").map(drop),
                Err(CoreError::Halted),
                "{what}: send"
            );
            assert_eq!(
                recv(&mut x, &frame).map(drop),
                Err(CoreError::Halted),
                "{what}: the frame again"
            );
            let hot_done = f0s::hot_written(&x.store.medium().op_log()[mark..], f0s::hot_id(0));
            let released = must(x.reboot(), &format!("{what}: load"));
            assert!(released.deliver.is_none(), "{what}: load delivers nothing");
            if hot_done {
                assert!(x.s.view().halted, "{what}: loads halted");
                assert_eq!(recv(&mut x, &frame).map(drop), Err(CoreError::Halted));
            } else {
                assert!(!x.s.view().halted, "{what}: not halted before step 3");
                assert!(
                    x.s.tags().contains(&m3s::tag_of(&entry)),
                    "{what}: the frame's entry is still held"
                );
                assert_eq!(
                    recv(&mut x, &frame).map(drop),
                    Err(halted_by(row)),
                    "{what}: judged again, it halts again"
                );
                assert_loads_halted(&mut x, &what);
            }
            if k == 0 {
                assert!(
                    !hot_done,
                    "{what}: the first mutation keeps the state before"
                );
            }
        }
    }
}

/// R capped in chain 0: loaded with `send_lease` = A + 240, A = 0 (W3).
fn capped_r() -> Side {
    let (_i, mut r) = pair();
    boot_sending_at(&mut r, m3s::cap(), 0);
    assert!(r.s.view().capped, "R capped (G2)");
    r
}

/// I in Proposing (its proposal for epoch 1 made by cadence (a)), then
/// capped in chain 0 by a reboot with `send_lease` = 240, A = 0. Returns I
/// and the proposal's `X_1`, read from the DATA_RK with the test's entries.
fn capped_proposer() -> (Side, [u8; 32]) {
    let (mut i, _r) = pair();
    for k in 0..m4as::cadence_frames() {
        must(send(&mut i, &[0x70, k as u8]), "I's DATA");
    }
    let sent = must(send(&mut i, b"proposal"), "I's proposal");
    let msg = message_of(&sent, "I's proposal");
    let Seen::Message { ty, j, i: at } = m3s::seen("i2r", msg) else {
        panic!("I's proposal is not a message frame of chain i2r");
    };
    assert_eq!(
        ty,
        cairn_core::FrameType::DataRk,
        "cadence (a): the proposal"
    );
    let entry = cairn_core::Entry::from_bytes(&m3s::msg_entry("i2r", j, at), false);
    let (_, _, plain) = cairn_core::open_frame(&[&entry], msg).unwrap();
    let (x1, absorb) = proposal_of(&plain);
    assert_eq!(absorb, 0, "an empty queue: absorb 0");
    boot_sending_at(&mut i, m3s::cap(), 0);
    let v = i.s.view();
    assert!(v.capped, "I capped (G2): {v:?}");
    assert_eq!(v.ratchet, Some(RatchetState::Proposing));
    (i, x1)
}

/// R's epoch-1 entry (0, `i`), derived by the test (§9.1): `S_1` from
/// `RK_0`, `X25519(x_0, X_1)`, `X_1` and `X_0` (lines 706 to 711), then
/// `CK_r2i,1` (line 716) as the chain key and `entry(0, i)` (§7.2).
fn epoch1_r2i_entry(x1: &[u8; 32], i: u8) -> [u8; 48] {
    let (x0, x0_public) = f0s::x0();
    let rk0 = m4as::rk_of(&m3s::S0);
    let dh = x25519::dh(&x0, x1).unwrap();
    let s1 = m4as::own_step(&rk0, dh.expose(), x1, &x0_public, None, 1);
    let ck = m4as::five(&s1)[2];
    let mut info = m3s::label("msg");
    info.push(i);
    m3s::expand(&ck, &info)
}

/// Unit `m4-release-not-reported-for-halting-frame` (case (vii) of
/// `m3-release-is-reported-to-caller`; R7-37 as reviewed (iv); plan 1.5
/// items 2 and 4, "never by a failed call, a halting call"; R7-26 (i);
/// lines 737, 750; M4b tracking list B). On a capped session, a DATA_RK that
/// would replace the sending chain and so release the cap (each control,
/// with the guards passing, carries `CapReleased` once) but halts gives no
/// `CapReleased` (the result is `Err(HaltedBy)`), delivers nothing, and is
/// committed as the halt first: one hot-only commit, `halted = 1`, the entry
/// consumed, the ratchet, the queue and the capped sending chain (position,
/// lease, A) unchanged. After a reboot the session is halted and `load`
/// reports only `HaltedAtLoad`. (a) R, the acceptor in Wait at c = 0: R-02
/// (absorb 1, empty queue) and R-03 (zero X) under epoch 0. (b) I, the
/// capped proposer: R-02 and R-03 under epoch 1 (Proposing/RX_P(c+1), whose
/// `cs := c + 1` must not be applied before the halt).
pub fn m4_release_not_reported_for_halting_frame() {
    // (a) the acceptor.
    let entry = m3s::msg_entry("i2r", 0, 0);
    let mut r = capped_r();
    let got = must(
        recv(&mut r, &data_rk_under(&entry, some_x(0x0a), 0, b"releases")),
        "(a) control: Wait/RX_P(0) with the guards passing",
    );
    assert_eq!(count(&got, Notice::CapReleased), 1, "(a) control: R2 (i)");
    assert!(!r.s.view().capped, "(a) control: released");
    for (row, x, absorb) in [(Row::R02, some_x(0x0a), 1), (Row::R03, zero_x(), 0)] {
        let what = format!("(a) {row:?}");
        let mut r = capped_r();
        let frame = data_rk_under(&entry, x, absorb, b"never delivered");
        assert_halts(&mut r, &frame, &entry, row, &what);
        assert_loads_halted(&mut r, &what);
        assert_all_refused(&mut r, &[frame], &what);
    }

    // (b) the proposer.
    let (mut i, x1) = capped_proposer();
    let entry = epoch1_r2i_entry(&x1, 0);
    let got = must(
        recv(
            &mut i,
            &data_rk_under(&entry, some_x(0x0b), 0, b"R proposes 2"),
        ),
        "(b) control: Proposing/RX_P(c+1) with the guards passing (line 750)",
    );
    assert_eq!(count(&got, Notice::CapReleased), 1, "(b) control: R2 (ii)");
    let v = i.s.view();
    assert!(!v.capped, "(b) control: released");
    assert_eq!((v.ratchet, v.cs), (Some(RatchetState::Turn), 2));
    for (row, x, absorb) in [(Row::R02, some_x(0x0b), 1), (Row::R03, zero_x(), 0)] {
        let what = format!("(b) {row:?}");
        let (mut i, x1) = capped_proposer();
        let entry = epoch1_r2i_entry(&x1, 0);
        let frame = data_rk_under(&entry, x, absorb, b"never delivered");
        assert_halts(&mut i, &frame, &entry, row, &what);
        assert_loads_halted(&mut i, &what);
        assert_all_refused(&mut i, &[frame], &what);
    }
}

// ---------------------------------------------------------------------------
// Wrong turn parity.
// ---------------------------------------------------------------------------

/// A fresh store holding `role`'s session 0 from `establish_full`.
fn fresh(role: Role) -> (St, m3s::Rng) {
    let mut rng = m3s::rng(9);
    let mut store = m3s::new_store(&mut rng);
    let peer = match role {
        Role::I => m3s::fp(2),
        Role::R => m3s::fp(1),
    };
    must(
        Session::establish_full(
            &mut store,
            0,
            peer,
            f0s::full_seed(role),
            MESHTASTIC,
            false,
            &mut rng,
        ),
        "establish_full",
    );
    (store, rng)
}

fn secret(name: &str, c: u32) -> SecretBytes<32> {
    SecretBytes::new(m4as::marker32(&format!("{name} {c}")))
}

/// The records of `role` in `state` at `cs = c`, built through the codec's
/// own encoder from the decoded records of a fresh `establish_full` session
/// of that role (so the role, the fingerprints and the Braid state, whose
/// parity the decoder checks, are that role's). The ratchet fields follow
/// the M4a assumptions: Wait holds `own` and no peer X, Turn the peer's X and
/// no `own`, Proposing both, with the proposed chain and the ahead chain of
/// c + 1. For c > 0 the chains are new chains of epoch c with test keys.
/// `encode_state` is total over these types (codec.rs), so a record on the
/// wrong parity is built the same way.
fn parity_records(role: Role, state: RatchetState, c: u32) -> (Vec<u8>, Vec<u8>) {
    let (store, _) = fresh(role);
    let (hot, cold) = store.load_session(0).unwrap();
    let mut st = must(decode_state(&hot, &cold), "decode a fresh record");
    if c > 0 {
        st.hot.send = SendChain::new(c, secret("send", c));
        st.hot.send_resync = SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: 0,
        };
        st.hot.recv = must(RecvChain::new(c, secret("recv", c)), "a receive chain");
        st.hot.recv_resync = RecvResync::default();
    }
    let (own_x, own_public) = m4as::keypair(u128::from(c) * 3 + 1);
    let peer_public = some_x(u128::from(c) * 3 + 2);
    let own = Some(OwnSecret {
        x: own_x,
        public: own_public,
        absorb: false,
    });
    let (peer_x, own) = match state {
        RatchetState::Wait => (None, own),
        RatchetState::Turn => (Some(peer_public), None),
        RatchetState::Proposing => (Some(peer_public), own),
        RatchetState::Halted => unreachable!("never a stored ratchet state"),
    };
    st.cold.ratchet = Some(RatchetCold {
        state,
        cs: c,
        rk: secret("rk", c),
        peer_x,
        peer_absorb: false,
        own,
    });
    if state == RatchetState::Proposing {
        st.hot.proposed = Some(ProposedChain {
            epoch: c + 1,
            chain_key: secret("proposed", c),
            rsk: secret("proposed rsk", c),
        });
        st.hot.others.push(OtherRecvChain {
            role: ChainRole::Ahead,
            chain: must(RecvChain::new(c + 1, secret("ahead", c)), "ahead chain"),
            resync: Some((RecvResync::default(), secret("ahead rsk", c))),
        });
    }
    let (hot, cold) = must(encode_state(&st), "encode_state of the built record");
    (hot.to_vec(), cold.to_vec())
}

/// A booted store of `role` whose session 0 holds `records`.
fn booted_with(role: Role, records: &(Vec<u8>, Vec<u8>)) -> (St, m3s::Rng) {
    let (mut store, mut rng) = fresh(role);
    store
        .commit_session::<Seq>(0, &records.0, Some(&records.1), None)
        .unwrap();
    let medium = store.into_medium().reboot();
    let store = Store::boot(medium, &mut rng).unwrap().0;
    (store, rng)
}

fn load(store: &mut St) -> Result<(Session, Released), CoreError> {
    Session::load::<_, Seq>(store, 0, MESHTASTIC, false, &mut NoAudit, None)
}

/// `Session::reload`, the read path `Node` uses (controller's ruling on the
/// Stage C review of `oracle/m4b`, 2026-11-23).
fn reload(store: &St) -> Result<Session, CoreError> {
    Session::reload(store, 0, MESHTASTIC)
}

/// Unit `m4-wrong-turn-parity-record-is-s02` (M4a ruling 11 and its Stage C
/// note, `stages/02_build/loop/m4a/progress.md`; line 701; §13 S-02 "a
/// record opens but its contents fail to parse"; plan 1.3 strict decoding,
/// 1.6.4 `load` "Reject(S02) ... No session is created and nothing is
/// written"). For c in {0, 1, 2, 5} and each of Wait, Turn and Proposing: the
/// record of the role line 701 gives (Turn and Proposing: the turn holder;
/// Wait: the other) decodes and loads in that state (control); the same
/// record built for the other role (Turn or Proposing with role !=
/// turn_holder(c), Wait with role == turn_holder(c)) is refused by
/// `codec::decode_state` with `Reject(S02)`, by `Session::reload` (the path
/// `Node` uses) with `Reject(S02)`, and by `Session::load` with `Reject(S02)`;
/// neither creates a session or writes anything, at each of two boots. The
/// control also reloads in its state. The machine's own check (ruling 11) cannot be reached through the
/// public API: `Session` keeps its state private, `establish_full` always
/// sets the parity of line 701, and `load` is the only other way in, so no
/// live session ever holds such a state and no frame or send can be accepted
/// from it.
pub fn m4_wrong_turn_parity_record_is_s02() {
    for c in [0u32, 1, 2, 5] {
        for state in [
            RatchetState::Wait,
            RatchetState::Turn,
            RatchetState::Proposing,
        ] {
            let right = if state == RatchetState::Wait {
                m4as::other(m4as::holder(c))
            } else {
                m4as::holder(c)
            };
            let wrong = m4as::other(right);
            let what = format!("c = {c}, {state:?}");

            let records = parity_records(right, state, c);
            let st = must(
                decode_state(&records.0, &records.1),
                &format!("{what}, {right:?} (control): decode"),
            );
            let r = st.cold.ratchet.as_ref().unwrap();
            assert_eq!((r.state, r.cs), (state, c), "{what}: control decoded");
            let (mut store, _) = booted_with(right, &records);
            let (s, _) = must(
                load(&mut store),
                &format!("{what}, {right:?} (control): load"),
            );
            assert_eq!(
                (s.view().ratchet, s.view().cs),
                (Some(state), c),
                "{what}: control loaded"
            );
            let (store, _) = booted_with(right, &records);
            let s = must(
                reload(&store),
                &format!("{what}, {right:?} (control): reload"),
            );
            assert_eq!(
                (s.view().ratchet, s.view().cs),
                (Some(state), c),
                "{what}: control reloaded"
            );

            let records = parity_records(wrong, state, c);
            match decode_state(&records.0, &records.1) {
                Err(CoreError::Reject(FailureId::S02)) => {}
                Err(e) => panic!("{what}, {wrong:?}: expected Reject(S02), got {e:?}"),
                Ok(_) => panic!("{what}, {wrong:?}: the wrong turn parity decoded (ruling 11)"),
            }
            let (mut store, mut rng) = booted_with(wrong, &records);
            for boot in 0..2 {
                let held = store.load_session(0).unwrap();
                let m0 = store.medium().mutations();
                match reload(&store) {
                    Err(CoreError::Reject(FailureId::S02)) => {}
                    other => panic!(
                        "{what}, {wrong:?}, boot {boot}: reload: expected Err(Reject(S02)), got {:?}",
                        other.map(|s| s.view())
                    ),
                }
                assert_eq!(
                    store.medium().mutations(),
                    m0,
                    "{what}: reload wrote nothing"
                );
                match load(&mut store) {
                    Err(CoreError::Reject(FailureId::S02)) => {}
                    other => panic!(
                        "{what}, {wrong:?}, boot {boot}: expected Err(Reject(S02)), got {:?}",
                        other.map(|(s, released)| (s.view(), released))
                    ),
                }
                assert_eq!(store.medium().mutations(), m0, "{what}: load wrote nothing");
                assert_eq!(
                    store.load_session(0).unwrap(),
                    held,
                    "{what}: records unchanged"
                );
                let medium = store.into_medium().reboot();
                store = Store::boot(medium, &mut rng).unwrap().0;
            }
        }
    }
}

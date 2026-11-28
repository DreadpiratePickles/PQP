//! M4b rule units of plan 2026-11-21, 4.3 (Phase 1 plan Task 12, rulings
//! Part 4): the classical ratchet driven through two `Session`s from
//! `establish_full`, real in-memory stores, power loss and `Session::load`.
//!
//! Every expected key is the test's own: the five values of lines 714 to 718
//! and `S_(c+1)` of lines 706 to 711 are computed with the §3 labels from
//! `S_0` (an arbitrary input shared with F0), `x_0` (drawn from a fixed
//! source by `f0s::x0`) and the public keys the frames carry. A proposer's
//! drawn secret `x_(c+1)` is an input, not an expected value: it is read from
//! the stored cold record only after the test checked that its public key is
//! the `X_(c+1)` of the proposal frame, which the test opened with its own
//! entry. Constants (32 frames of cadence (a), 32 entries per block, the cap
//! of 64, the 64 frames of retention) are read from the frozen text.
//!
//! The shared fixtures of this file (`Duo`, sends, key derivations, record
//! searches) are also used by `m4b/retention.rs`.

use cairn_core::session::{ChainRole, OtherRecvChain, SessionState};
use cairn_core::{open_frame, CoreError, Entry, FailureId, FrameType, RecvChain, Released, Role};
use cairn_core::{Session, MESHTASTIC};
use cairn_primitives::{x25519, SecretBytes};
use cairn_store::mem::MemOp;

use crate::f0s;
use crate::m3s::{self, Side};
use crate::m4as;

// ---------------------------------------------------------------------------
// Fixtures shared with `retention.rs`.
// ---------------------------------------------------------------------------

/// Index of `RK_c` in `m4as::five` (line 714).
pub const RK: usize = 0;

/// Two nodes, each with its own store, session index 0, from `establish_full`.
pub struct Duo {
    pub i: Side,
    pub r: Side,
}

pub fn duo() -> Duo {
    let mut r = m3s::rng(1);
    let mut si = m3s::new_store(&mut r);
    let mut sr = m3s::new_store(&mut r);
    let i = m3s::must(
        Session::establish_full(
            &mut si,
            0,
            f0s::fp(2),
            f0s::full_seed(Role::I),
            MESHTASTIC,
            false,
            &mut r,
        ),
        "establish_full (I)",
    );
    let rs = m3s::must(
        Session::establish_full(
            &mut sr,
            0,
            f0s::fp(1),
            f0s::full_seed(Role::R),
            MESHTASTIC,
            false,
            &mut r,
        ),
        "establish_full (R)",
    );
    // R7-C8: the capability exchange completed at setup.
    drop((i, rs));
    let (i, rs) = crate::limit::exchange(&mut si, &mut sr, MESHTASTIC);
    let side = |role, store, s, seed| Side {
        role,
        store,
        s,
        audit: m3s::Events::default(),
        rng: m3s::rng(seed),
    };
    Duo {
        i: side(Role::I, si, i, 0x1000),
        r: side(Role::R, sr, rs, 0x2000),
    }
}

/// `send_message` with the side's entropy source (a proposal can be drawn).
pub fn send(x: &mut Side, body: &[u8], what: &str) -> Released {
    let mut audit = x.audit.clone();
    m3s::must(
        x.s.send_message::<_, m3s::Seq>(&mut x.store, body, 0, &mut audit, Some(&mut x.rng)),
        what,
    )
}

/// `send_message` with no entropy source: the RNG test fails (R-04), so the
/// turn holder sends DATA and never proposes (M4a ruling 6).
pub fn send_norng(x: &mut Side, body: &[u8], what: &str) -> Released {
    let mut audit = x.audit.clone();
    m3s::must(
        x.s.send_message::<_, m3s::Seq>(&mut x.store, body, 0, &mut audit, None),
        what,
    )
}

pub fn is_rk(frame: &[u8]) -> bool {
    f0s::frame_type(frame) == f0s::type_code("DATA_RK")
}

pub fn is_data(frame: &[u8]) -> bool {
    f0s::frame_type(frame) == f0s::type_code("DATA")
}

/// Forwards every frame of one send to `to`, in order; the last one delivers `body`.
pub fn forward(frames: &[Vec<u8>], to: &mut Side, body: &[u8], what: &str) -> Released {
    f0s::forward(frames, Some(body), what, |f| to.recv(f))
}

/// `x` sends `body` and every frame reaches `y`.
pub fn talk(x: &mut Side, y: &mut Side, body: &[u8], what: &str) {
    let frames = f0s::message_frames(&send(x, body, what));
    forward(&frames, y, body, what);
}

/// A proposal send that has not been forwarded yet.
pub struct Proposal {
    /// Message frames `x` sealed in this run of sends, the proposal included.
    pub n: usize,
    pub frames: Vec<Vec<u8>>,
    pub body: Vec<u8>,
    /// Length of `x`'s medium op log before the proposal send.
    pub mark: usize,
}

/// `x` sends until a send releases a DATA_RK; every earlier send reaches `y`.
/// The proposal send is returned, not forwarded.
pub fn until_proposal(x: &mut Side, y: &mut Side, what: &str) -> Proposal {
    let limit = 2 * usize::from(m4as::cadence_frames()) + 2;
    for n in 1..=limit {
        let body = format!("{what} {n}").into_bytes();
        let mark = log_len(x);
        let frames = f0s::message_frames(&send(x, &body, &format!("{what}: send {n}")));
        if is_rk(frames.last().unwrap()) {
            return Proposal {
                n,
                frames,
                body,
                mark,
            };
        }
        forward(&frames, y, &body, what);
    }
    panic!("{what}: no DATA_RK in {limit} sends");
}

// ---------------------------------------------------------------------------
// Keys, entries and frames, derived by the test (§7.2, §7.6, §9.1).
// ---------------------------------------------------------------------------

/// The five values of `S_0` (lines 714 to 718): RK, CK_i2r, CK_r2i, RSK_i2r, RSK_r2i.
pub fn keys0() -> [[u8; 32]; 5] {
    m4as::five(&f0s::S0)
}

/// `CK` of the direction `sender` seals in.
pub fn ck(keys: &[[u8; 32]; 5], sender: Role) -> [u8; 32] {
    match sender {
        Role::I => keys[1],
        Role::R => keys[2],
    }
}

/// `RSK` of the direction `sender` seals in.
pub fn rsk(keys: &[[u8; 32]; 5], sender: Role) -> [u8; 32] {
    match sender {
        Role::I => keys[3],
        Role::R => keys[4],
    }
}

/// `BK_j` from `BK_0 = ck` (§7.2).
pub fn block_key(ck: &[u8; 32], j: u32) -> [u8; 32] {
    let next = m3s::label("chain/next");
    let mut bk = *ck;
    for _ in 0..j {
        bk = m3s::expand(&bk, &next);
    }
    bk
}

fn entry_of_block(bk: &[u8; 32], i: u8) -> [u8; 48] {
    let mut info = m3s::label("msg");
    info.push(i);
    m3s::expand(bk, &info)
}

/// `entry(j, i)` of the chain whose `BK_0` is `ck` (§7.2).
pub fn entry_at(ck: &[u8; 32], j: u32, i: u8) -> [u8; 48] {
    entry_of_block(&block_key(ck, j), i)
}

pub fn frame_tag(frame: &[u8]) -> [u8; 4] {
    let (at, len) = m3s::field_at("message", "tag");
    frame[at..at + len].try_into().unwrap()
}

/// The message frame `frame` opened with the test's entries of the chain
/// `ck`, blocks `0..upto`: position, type and plaintext.
pub fn find_msg(ck: &[u8; 32], frame: &[u8], upto: u32) -> Option<(u32, u8, FrameType, Vec<u8>)> {
    let tag = frame_tag(frame);
    let mut bk = *ck;
    let next = m3s::label("chain/next");
    for j in 0..upto {
        for i in 0..m3s::entries_per_block() as u8 {
            let e = entry_of_block(&bk, i);
            if m3s::tag_of(&e) != tag {
                continue;
            }
            if let Ok((_, ty, pt)) = open_frame(&[&Entry::from_bytes(&e, false)], frame) {
                return Some((j, i, ty, pt));
            }
        }
        bk = m3s::expand(&bk, &next);
    }
    None
}

/// `X_(c+1)` and `absorb` of the DATA_RK that ends `frames`, opened with the
/// test's entry of the chain `ck` ("Frame: DATA_RK plaintext").
pub fn proposal_in(ck: &[u8; 32], frames: &[Vec<u8>], what: &str) -> ([u8; 32], bool) {
    let frame = frames.last().expect("frames");
    let (_, _, ty, pt) =
        find_msg(ck, frame, 16).unwrap_or_else(|| panic!("{what}: not under the test's chain"));
    assert_eq!(ty, FrameType::DataRk, "{what}: a DATA_RK");
    let (at, len) = m3s::field_at("DATA_RK plaintext", "ratchet_pk");
    let x: [u8; 32] = pt[at..at + len].try_into().unwrap();
    let (at, _) = m3s::field_at("DATA_RK plaintext", "absorb");
    assert!(pt[at] <= 1, "{what}: absorb byte is 0x00 or 0x01");
    (x, pt[at] == 1)
}

/// `S_(c+1)` (lines 706 to 711) from `RK_c`, one party's secret and the
/// other's public key (`dh_(c+1)`), with absorb 0.
pub fn step_secret(
    rk_c: &[u8; 32],
    secret: &SecretBytes<32>,
    peer_public: &[u8; 32],
    x_next: &[u8; 32],
    x_c: &[u8; 32],
    next_epoch: u32,
) -> [u8; 32] {
    let dh = x25519::dh(secret, peer_public).expect("non-zero dh");
    m4as::own_step(rk_c, dh.expose(), x_next, x_c, None, next_epoch)
}

/// The own secret `x` the side's stored cold record holds, after checking
/// that its public key is `public` (the X the test read from the frame).
pub fn stored_own(x: &Side, public: &[u8; 32], what: &str) -> SecretBytes<32> {
    let st = x.stored();
    let own = st
        .cold
        .ratchet
        .as_ref()
        .and_then(|r| r.own.as_ref())
        .unwrap_or_else(|| panic!("{what}: no own secret stored"));
    let secret = SecretBytes::new(*own.x.expose());
    assert_eq!(
        &x25519::public_key(&secret),
        public,
        "{what}: the stored x is the secret of the proposal's X"
    );
    assert_eq!(&own.public, public, "{what}: stored own X");
    secret
}

/// I proposes epoch 1 after its cadence (a) run (every send reaches R), and R
/// accepts it. Returns the test's `S_1` values and `X_1`.
pub fn step_to_1(d: &mut Duo) -> ([[u8; 32]; 5], [u8; 32]) {
    let k0 = keys0();
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    let (x1, absorb) = proposal_in(&ck(&k0, Role::I), &p.frames, "I's proposal");
    assert!(!absorb, "an empty queue gives absorb 0 (line 723)");
    forward(&p.frames, &mut d.r, &p.body, "R accepts I's proposal");
    let (x0, x0_pub) = f0s::x0();
    let s1 = step_secret(&k0[RK], &x0, &x1, &x1, &x0_pub, 1);
    (m4as::five(&s1), x1)
}

// ---------------------------------------------------------------------------
// Stored state.
// ---------------------------------------------------------------------------

/// The receive chain of `epoch` and its `RSK` (none for a retained chain).
pub fn recv_of(st: &SessionState, epoch: u32) -> Option<(&RecvChain, Option<[u8; 32]>)> {
    if st.hot.recv.epoch() == epoch {
        return Some((&st.hot.recv, Some(*st.hot.recv_rsk.expose())));
    }
    st.hot
        .others
        .iter()
        .find(|o| o.chain.epoch() == epoch)
        .map(|o| (&o.chain, o.resync.as_ref().map(|(_, k)| *k.expose())))
}

pub fn retained(st: &SessionState) -> Option<&OtherRecvChain> {
    st.hot.others.iter().find(|o| o.role == ChainRole::Retained)
}

/// Every tag the chain holds is the test's entry of `ck` at that position;
/// `fresh` also requires both blocks complete (a chain that opened nothing).
pub fn assert_chain_is(chain: &RecvChain, ck: &[u8; 32], fresh: bool, what: &str) {
    let b = chain.current_block();
    let tags = chain.tags();
    for (tag, at) in &tags {
        let want = m3s::tag_of(&entry_at(ck, b + u32::from(at.ahead), at.index));
        assert_eq!(
            *tag,
            want,
            "{what}: entry ({}, {})",
            b + u32::from(at.ahead),
            at.index
        );
    }
    if fresh {
        assert_eq!(b, 0, "{what}: a fresh chain is at block 0");
        assert_eq!(
            tags.len(),
            2 * m3s::entries_per_block() as usize,
            "{what}: blocks 0 and 1 held"
        );
    }
}

pub fn log_len(x: &Side) -> usize {
    x.store.medium().op_log().len()
}

/// Programs of record `id` logged since `from`.
pub fn programs(x: &Side, from: usize, id: u16) -> usize {
    x.store.medium().op_log()[from..]
        .iter()
        .filter(|op| matches!(op, MemOp::WriteRecord { record_id, .. } if *record_id == id))
        .count()
}

pub fn cold_programs(x: &Side, from: usize) -> usize {
    programs(x, from, f0s::cold_id(0))
}

pub fn hot_programs(x: &Side, from: usize) -> usize {
    programs(x, from, f0s::hot_id(0))
}

/// Whether the stored hot and cold plaintexts contain `secret`.
pub fn in_records(x: &Side, secret: &[u8]) -> (bool, bool) {
    let (hot, cold) = x.records();
    (f0s::contains(&hot, secret), f0s::contains(&cold, secret))
}

pub fn is_m03(r: &Result<Released, CoreError>) -> bool {
    matches!(r, Err(CoreError::Reject(FailureId::M03)))
}

// ---------------------------------------------------------------------------
// Units.
// ---------------------------------------------------------------------------

/// Unit `m4-five-derivations` (plan 4.3 "Rules"; §9.1 lines 706 to 718; e12):
/// after each of two steps (I proposes epoch 1, R proposes epoch 2) the epoch
/// c + 1 chains of both parties, stored and in use, equal the five `Expand`
/// outputs of lines 714 to 718 applied to the test's own `S_(c+1)`: the
/// stored `RK`, the proposed sending chain and the ahead receive chain of the
/// proposer, the new sending chain and receive chain of the acceptor, each
/// with its `RSK`; then frames each party seals in epoch c + 1 open under the
/// test's entries, and the test's own frames open at the peer.
pub fn m4_five_derivations() {
    let mut d = duo();
    let k0 = keys0();
    let (x0, x0_pub) = f0s::x0();

    // Step 1: I proposes. I's stored state right after its proposal commit.
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    let (x1, _) = proposal_in(&ck(&k0, Role::I), &p.frames, "I's proposal");
    let k1 = m4as::five(&step_secret(&k0[RK], &x0, &x1, &x1, &x0_pub, 1));
    check_proposer(&d.i, 1, &k1, "I after proposing epoch 1");
    forward(&p.frames, &mut d.r, &p.body, "R accepts I's proposal");
    check_acceptor(&d.r, 1, &k1, "R after accepting epoch 1");

    // Both parties use epoch 1: frames sealed under it open under the test's entries.
    let rel = send(&mut d.r, b"r in 1", "R's first frame of epoch 1");
    let frames = f0s::message_frames(&rel);
    let (j, i, ty, _) = find_msg(&ck(&k1, Role::R), frames.last().unwrap(), 2)
        .expect("R's epoch-1 frame opens under the test's CK_r2i,1");
    assert_eq!(
        (j, i, ty),
        (0, 0, FrameType::Data),
        "entry (0, 0) of epoch 1"
    );
    forward(&frames, &mut d.i, b"r in 1", "I reads R's epoch-1 frame");
    let rel = send(&mut d.i, b"i in 1", "I's first frame of epoch 1");
    let frames = f0s::message_frames(&rel);
    assert!(
        find_msg(&ck(&k1, Role::I), frames.last().unwrap(), 2).is_some(),
        "I's epoch-1 frame opens under the test's CK_i2r,1"
    );
    forward(&frames, &mut d.r, b"i in 1", "R reads I's epoch-1 frame");

    // Step 2: R proposes epoch 2. x_1 is I's stored secret of X_1.
    let p = until_proposal(&mut d.r, &mut d.i, "R in epoch 1");
    let (x2, _) = proposal_in(&ck(&k1, Role::R), &p.frames, "R's proposal");
    let x1_secret = stored_own(&d.i, &x1, "I in Wait at 1");
    let k2 = m4as::five(&step_secret(&k1[RK], &x1_secret, &x2, &x2, &x1, 2));
    check_proposer(&d.r, 2, &k2, "R after proposing epoch 2");
    forward(&p.frames, &mut d.i, &p.body, "I accepts R's proposal");
    check_acceptor(&d.i, 2, &k2, "I after accepting epoch 2");
    let rel = send(&mut d.i, b"i in 2", "I's first frame of epoch 2");
    let frames = f0s::message_frames(&rel);
    assert!(
        find_msg(&ck(&k2, Role::I), frames.last().unwrap(), 2).is_some(),
        "I's epoch-2 frame opens under the test's CK_i2r,2"
    );
    forward(&frames, &mut d.r, b"i in 2", "R reads I's epoch-2 frame");
    // The test's own frame under R's epoch-1 chain (Turn at 2, RX_D(c-1)):
    // entry (1, 20), which R did not use (its proposal was (1, 0)).
    let own = crate::limit::data_under(&entry_at(&ck(&k1, Role::R), 1, 20), b"test r");
    let got = m3s::must(d.i.recv(&own), "I opens the test's epoch-1 frame");
    assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"test r"[..]));
}

/// The proposer of `epoch` (state Proposing at `epoch - 1`): `RK` is
/// `RK_epoch`, the proposed sending chain is `CK` and `RSK` of its direction,
/// the ahead receive chain is the peer direction's chain with its `RSK`.
fn check_proposer(x: &Side, epoch: u32, k: &[[u8; 32]; 5], what: &str) {
    let st = x.stored();
    let r = st.cold.ratchet.as_ref().expect("ratchet");
    assert_eq!(r.cs, epoch - 1, "{what}: cs unchanged until the switch");
    assert_eq!(r.rk.expose(), &k[RK], "{what}: stored RK is RK_{epoch}");
    let proposed = st.hot.proposed.as_ref().expect("proposed chain stored");
    assert_eq!(proposed.epoch, epoch, "{what}: proposed epoch");
    assert_eq!(
        proposed.chain_key.expose(),
        &ck(k, x.role),
        "{what}: proposed CK"
    );
    assert_eq!(
        proposed.rsk.expose(),
        &rsk(k, x.role),
        "{what}: proposed RSK"
    );
    let peer = m4as::other(x.role);
    let (chain, chain_rsk) = recv_of(&st, epoch).expect("ahead receive chain");
    assert_chain_is(chain, &ck(k, peer), true, what);
    assert_eq!(chain_rsk, Some(rsk(k, peer)), "{what}: ahead chain RSK");
}

/// The acceptor of `epoch` (state Turn at `epoch`): `RK` is `RK_epoch`, its
/// sending chain is new at `(0, 0)` with `BK_0 = CK` and `RSK` of its
/// direction, and it holds the peer direction's chain of `epoch` with its `RSK`.
fn check_acceptor(x: &Side, epoch: u32, k: &[[u8; 32]; 5], what: &str) {
    let st = x.stored();
    let r = st.cold.ratchet.as_ref().expect("ratchet");
    assert_eq!(r.cs, epoch, "{what}: cs := c + 1");
    assert_eq!(r.rk.expose(), &k[RK], "{what}: stored RK is RK_{epoch}");
    assert_eq!(
        st.hot.send.position(),
        (epoch, 0, 0),
        "{what}: new sending chain"
    );
    assert!(
        st.hot.send.holds_block_key(&ck(k, x.role)),
        "{what}: sending BK_0 is CK of epoch {epoch}"
    );
    assert_eq!(
        st.hot.send_rsk.expose(),
        &rsk(k, x.role),
        "{what}: sending RSK"
    );
    let peer = m4as::other(x.role);
    let (chain, chain_rsk) = recv_of(&st, epoch).expect("receive chain of the new epoch");
    assert_chain_is(chain, &ck(k, peer), true, what);
    assert_eq!(chain_rsk, Some(rsk(k, peer)), "{what}: receive chain RSK");
}

/// Unit `m4-cadence-a` (plan 4.3 "Rules"; §9.1 line 725; R7-25): the 33rd
/// message frame sealed in a sending epoch is the proposal, the 32 before it
/// DATA. I's run includes its hello (a RESYNC first, rule (d)); R's run in
/// epoch 1 follows frames R sealed in epoch 0, which do not count.
pub fn m4_cadence_a() {
    let mut d = duo();
    let n = usize::from(m4as::cadence_frames());
    // R (Wait at 0) seals frames in epoch 0 first; I reads them.
    for k in 0..5 {
        talk(
            &mut d.r,
            &mut d.i,
            format!("r0 {k}").as_bytes(),
            "R in epoch 0",
        );
    }
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    assert_eq!(p.n, n + 1, "I: message frame {} is the proposal", n + 1);
    forward(&p.frames, &mut d.r, &p.body, "R accepts");
    // R in Turn at 1: its count started at the switch.
    let p = until_proposal(&mut d.r, &mut d.i, "R in epoch 1");
    assert_eq!(
        p.n,
        n + 1,
        "R: message frame {} of epoch 1 is the proposal (the 5 of epoch 0 do not count)",
        n + 1
    );
    forward(&p.frames, &mut d.i, &p.body, "I accepts");
    assert_eq!(d.i.s.view().cs, 2, "I accepted epoch 2");
}

/// Unit `m4-cadence-a-ignores-resync` (plan 4.3 "Rulings Part 4"; R7-25;
/// line 725): RESYNC frames sealed in the epoch (the hello, G8 boot RESYNCs at
/// five reboots, rule (b)) and the entries the reboots skip do not count:
/// the 33rd message frame is still the proposal, and every frame reaches R.
pub fn m4_cadence_a_ignores_resync() {
    let mut d = duo();
    let n = usize::from(m4as::cadence_frames());
    let reboots = [4usize, 9, 15, 22, 28];
    let (mut messages, mut resyncs) = (0usize, 0usize);
    let mut proposal = None;
    for k in 1..=2 * n {
        let body = format!("i {k}").into_bytes();
        let frames = f0s::message_frames(&send(&mut d.i, &body, "I sends"));
        resyncs += frames.len() - 1;
        messages += 1;
        if is_rk(frames.last().unwrap()) {
            proposal = Some(messages);
            forward(&frames, &mut d.r, &body, "R accepts the proposal");
            break;
        }
        assert!(
            is_data(frames.last().unwrap()),
            "message {messages} is DATA"
        );
        forward(&frames, &mut d.r, &body, "R reads");
        if reboots.contains(&messages) {
            let loaded = m3s::must(d.i.reboot(), "I reboots");
            for f in &loaded.frames {
                assert!(f0s::is_resync(f), "load seals RESYNCs only");
                resyncs += 1;
                let got = m3s::must(d.r.recv(f), "R reads the boot RESYNC");
                assert!(got.deliver.is_none());
            }
        }
    }
    assert!(
        resyncs > reboots.len(),
        "premise: RESYNCs sealed in epoch 0 ({resyncs})"
    );
    assert_eq!(
        proposal,
        Some(n + 1),
        "the proposal is message frame {}; {resyncs} RESYNCs do not count",
        n + 1
    );
    assert_eq!(d.r.s.view().cs, 1, "R accepted epoch 1");
}

/// Unit `m4-cadence-count-in-hot-record-zero-at-epoch-change` (plan 4.3
/// "Rulings Part 4"; R7-25; plan 1.1 session counters): the stored hot
/// `cadence_a` equals the message frames sealed in the current sending epoch
/// after every send, survives a reboot, changes with no cold program, and is
/// zero in the commit that changes the sending epoch, on the acceptor
/// (Wait/RX_P) and on the proposer (Proposing/RX_D(c+1)).
pub fn m4_cadence_count_in_hot_record_zero_at_epoch_change() {
    let mut d = duo();
    let n = m4as::cadence_frames();
    for k in 1..=3u16 {
        talk(
            &mut d.r,
            &mut d.i,
            format!("r0 {k}").as_bytes(),
            "R in epoch 0",
        );
        assert_eq!(d.r.stored().hot.counters.cadence_a, k, "R count after {k}");
    }
    for k in 1..=n {
        let mark = log_len(&d.i);
        talk(
            &mut d.i,
            &mut d.r,
            format!("i0 {k}").as_bytes(),
            "I in epoch 0",
        );
        assert_eq!(d.i.stored().hot.counters.cadence_a, k, "I count after {k}");
        assert_eq!(
            cold_programs(&d.i, mark),
            0,
            "send {k}: the count is not in cold"
        );
        if k == 10 {
            let loaded = m3s::must(d.i.reboot(), "I reboots");
            for f in &loaded.frames {
                m3s::must(d.r.recv(f), "R reads the boot RESYNC");
            }
            assert_eq!(d.i.stored().hot.counters.cadence_a, k, "after the reboot");
        }
    }
    let rel = send(&mut d.i, b"proposal", "I proposes");
    let frames = f0s::message_frames(&rel);
    assert!(
        is_rk(frames.last().unwrap()),
        "message {} is the proposal",
        n + 1
    );
    let st = d.i.stored();
    assert_eq!(st.hot.counters.cadence_a, n + 1, "the DATA_RK counts");
    assert_eq!(st.hot.send.position().0, 0, "I still sends under 0");
    forward(&frames, &mut d.r, b"proposal", "R accepts");
    let st = d.r.stored();
    assert_eq!(st.hot.send.position().0, 1, "R's sending epoch changed");
    assert_eq!(
        st.hot.counters.cadence_a, 0,
        "zero in the commit of R's switch"
    );
    talk(&mut d.r, &mut d.i, b"r1", "R in epoch 1");
    assert_eq!(d.r.stored().hot.counters.cadence_a, 1, "R counts epoch 1");
    let st = d.i.stored();
    assert_eq!(st.hot.send.position().0, 1, "I's sending epoch changed");
    assert_eq!(
        st.hot.counters.cadence_a, 0,
        "zero in the commit of I's switch"
    );
    talk(&mut d.i, &mut d.r, b"i1", "I in epoch 1");
    assert_eq!(d.i.stored().hot.counters.cadence_a, 1, "I counts epoch 1");
}

/// Unit `m4-proposer-reads-next-epoch-early` (plan 4.3 "Rules"; §9.1 line
/// 727; row 15): directly after proposing, before the peer has the proposal,
/// the proposer accepts a frame the test seals under its own entry (0, 0) of
/// the peer's epoch c + 1 chain, delivers it and switches (Wait, cs = 1).
pub fn m4_proposer_reads_next_epoch_early() {
    let mut d = duo();
    let k0 = keys0();
    let (x0, x0_pub) = f0s::x0();
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    let (x1, _) = proposal_in(&ck(&k0, Role::I), &p.frames, "I's proposal");
    let k1 = m4as::five(&step_secret(&k0[RK], &x0, &x1, &x1, &x0_pub, 1));
    let entry = entry_at(&ck(&k1, Role::R), 0, 0);
    assert!(
        d.i.s.tags().contains(&m3s::tag_of(&entry)),
        "the proposer holds the tag of epoch 1's entry (0, 0)"
    );
    let got = m3s::must(
        d.i.recv(&crate::limit::data_under(&entry, b"early")),
        "I accepts a frame under epoch 1",
    );
    assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"early"[..]));
    let v = d.i.s.view();
    assert_eq!(
        (v.ratchet, v.cs),
        (Some(cairn_core::RatchetState::Wait), 1),
        "Proposing/RX_D(c+1): cs := c + 1, Wait"
    );
}

/// Unit `m4-own-secret-kept-until-next-proposal` (plan 4.3 "Rules"; §9.2
/// line 757; line 737): I's `x_1` is in its cold record from its proposal
/// commit, through repeats, the switch and a reboot, until R's proposal for
/// epoch 2 is accepted, and is in neither record of that commit, whose `RK`
/// is the one `x_1` computes. Likewise R's `x_0` until it accepts epoch 1.
pub fn m4_own_secret_kept_until_next_proposal() {
    let mut d = duo();
    let k0 = keys0();
    let (x0, x0_pub) = f0s::x0();
    assert!(in_records(&d.r, x0.expose()).1, "premise: R stores x_0");
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    let (x1, _) = proposal_in(&ck(&k0, Role::I), &p.frames, "I's proposal");
    let x1_secret = stored_own(&d.i, &x1, "I after proposing");
    let kept = |x: &Side, what: &str| {
        assert!(
            in_records(x, x1_secret.expose()).1,
            "{what}: x_1 in I's cold record"
        )
    };
    kept(&d.i, "after the proposal commit");
    assert!(
        in_records(&d.r, x0.expose()).1,
        "R keeps x_0 until it accepts"
    );
    forward(&p.frames, &mut d.r, &p.body, "R accepts epoch 1");
    assert_eq!(
        in_records(&d.r, x0.expose()),
        (false, false),
        "x_0 erased in the Wait/RX_P commit (line 737)"
    );
    let rel = send(&mut d.i, b"repeat", "I repeats");
    assert!(is_rk(f0s::message_frames(&rel).last().unwrap()));
    kept(&d.i, "after a repeat");
    talk(&mut d.r, &mut d.i, b"r1", "R in epoch 1");
    kept(&d.i, "after the switch");
    m3s::must(d.i.reboot(), "I reboots");
    kept(&d.i, "after a reboot");
    talk(&mut d.i, &mut d.r, b"i1", "I in epoch 1");
    let k1 = m4as::five(&step_secret(&k0[RK], &x0, &x1, &x1, &x0_pub, 1));
    let p = until_proposal(&mut d.r, &mut d.i, "R in epoch 1");
    kept(&d.i, "before R's proposal is accepted");
    let (x2, _) = proposal_in(&ck(&k1, Role::R), &p.frames, "R's proposal");
    forward(&p.frames, &mut d.i, &p.body, "I accepts epoch 2");
    assert_eq!(
        in_records(&d.i, x1_secret.expose()),
        (false, false),
        "x_1 absent from the records of the commit accepting epoch 2"
    );
    let k2 = m4as::five(&step_secret(&k1[RK], &x1_secret, &x2, &x2, &x1, 2));
    let st = d.i.stored();
    let r = st.cold.ratchet.as_ref().unwrap();
    assert_eq!(r.rk.expose(), &k2[RK], "the step used x_1");
    assert!(
        r.own
            .as_ref()
            .is_none_or(|o| o.x.expose() != x1_secret.expose()),
        "no own secret x_1 stored"
    );
}

/// Unit `m4-rk-erased-in-step-commit` (plan 4.3 "Rules"; §9.1 line 721;
/// review2 N6; e4, M4-F6): `RK_c` is in neither record written by the step
/// commit (which writes the cold record), and `RK_(c+1)` is in the cold
/// record, on the proposer and on the receiver, at two steps.
pub fn m4_rk_erased_in_step_commit() {
    let mut d = duo();
    let k0 = keys0();
    let (x0, x0_pub) = f0s::x0();
    for (x, what) in [(&d.i, "I"), (&d.r, "R")] {
        assert!(in_records(x, &k0[RK]).1, "premise: {what} stores RK_0");
    }
    let p = until_proposal(&mut d.i, &mut d.r, "I in epoch 0");
    let (x1, _) = proposal_in(&ck(&k0, Role::I), &p.frames, "I's proposal");
    let k1 = m4as::five(&step_secret(&k0[RK], &x0, &x1, &x1, &x0_pub, 1));
    let rk_swapped = |x: &Side, mark: usize, old: &[u8; 32], new: &[u8; 32], what: &str| {
        assert!(
            cold_programs(x, mark) >= 1,
            "{what}: the step commit wrote cold"
        );
        assert_eq!(in_records(x, old), (false, false), "{what}: old RK erased");
        assert!(in_records(x, new).1, "{what}: new RK in the cold record");
    };
    // The proposal commit is the commit of the proposal send.
    let x1_secret = stored_own(&d.i, &x1, "I after proposing");
    rk_swapped(&d.i, p.mark, &k0[RK], &k1[RK], "I's proposal commit");
    let mark = log_len(&d.r);
    forward(&p.frames, &mut d.r, &p.body, "R accepts epoch 1");
    rk_swapped(&d.r, mark, &k0[RK], &k1[RK], "R's acceptance commit");
    talk(&mut d.r, &mut d.i, b"r1", "R in epoch 1");
    let p = until_proposal(&mut d.r, &mut d.i, "R in epoch 1");
    let (x2, _) = proposal_in(&ck(&k1, Role::R), &p.frames, "R's proposal");
    let k2 = m4as::five(&step_secret(&k1[RK], &x1_secret, &x2, &x2, &x1, 2));
    rk_swapped(&d.r, p.mark, &k1[RK], &k2[RK], "R's proposal commit");
    let mark = log_len(&d.i);
    forward(&p.frames, &mut d.i, &p.body, "I accepts epoch 2");
    rk_swapped(&d.i, mark, &k1[RK], &k2[RK], "I's acceptance commit");
}

/// Unit `m4-step-commit-writes-cold-once` (plan 4.3 "Additions"; plan 1.1
/// cold table write points; §8 line 627): the proposal commit and the
/// acceptance commit each program the cold record exactly once; a repeated
/// DATA_RK, sent or received, programs it never; nor does a DATA send or
/// receipt; the proposer's switch (a ratchet state change) programs it once.
pub fn m4_step_commit_writes_cold_once() {
    let mut d = duo();
    let n = m4as::cadence_frames();
    let counted = |x: &Side, mark: usize| (hot_programs(x, mark), cold_programs(x, mark));
    for k in 0..n {
        let body = format!("i {k}").into_bytes();
        let (mi, mr) = (log_len(&d.i), log_len(&d.r));
        talk(&mut d.i, &mut d.r, &body, "I sends DATA");
        assert_eq!(cold_programs(&d.i, mi), 0, "DATA send {k}: no cold program");
        assert_eq!(
            cold_programs(&d.r, mr),
            0,
            "DATA receipt {k}: no cold program"
        );
    }
    let mi = log_len(&d.i);
    let rel = send(&mut d.i, b"proposal", "I proposes");
    let frames = f0s::message_frames(&rel);
    assert!(is_rk(frames.last().unwrap()), "the proposal");
    let (hot, cold) = counted(&d.i, mi);
    assert!(hot >= 1, "the proposal commit writes the hot record");
    assert_eq!(cold, 1, "the proposal commit programs the cold record once");
    let mr = log_len(&d.r);
    forward(&frames, &mut d.r, b"proposal", "R accepts");
    assert_eq!(
        cold_programs(&d.r, mr),
        1,
        "the acceptance commit: one cold program"
    );
    for k in 0..3 {
        let body = format!("repeat {k}").into_bytes();
        let mi = log_len(&d.i);
        let frames = f0s::message_frames(&send(&mut d.i, &body, "I repeats"));
        assert!(
            is_rk(frames.last().unwrap()),
            "Proposing/SEND seals DATA_RK"
        );
        let (hot, cold) = counted(&d.i, mi);
        assert!(hot >= 1, "repeat {k}: a hot commit");
        assert_eq!(cold, 0, "repeat {k} sent: no cold program");
        let mr = log_len(&d.r);
        forward(&frames, &mut d.r, &body, "R reads the repeat");
        assert_eq!(
            cold_programs(&d.r, mr),
            0,
            "repeat {k} received: no cold program"
        );
    }
    let frames = f0s::message_frames(&send(&mut d.r, b"r1", "R in epoch 1"));
    let mi = log_len(&d.i);
    forward(&frames, &mut d.i, b"r1", "I switches");
    assert_eq!(
        cold_programs(&d.i, mi),
        1,
        "the switch commit: one cold program"
    );
    let mi = log_len(&d.i);
    talk(&mut d.i, &mut d.r, b"i1", "I in Wait");
    assert_eq!(cold_programs(&d.i, mi), 0, "DATA in Wait: no cold program");
}

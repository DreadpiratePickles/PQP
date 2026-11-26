//! M4b units on the §9.2 state table at session level (plan 2026-11-21, 4.3):
//! `m4-s9.2-rows-through-session` (each of the 21 rows of lines 735 to 755
//! as a committed transition of two `Session`s from `establish_full`, the
//! Braid idle in KeysUnsampled and NoHeaderReceived), the eight c = 0
//! variants of the rows that name c - 1 (line 757, review2 N29), and the §13
//! rows R-01 to R-04 (lines 1036 to 1039).
//!
//! Every expected value is the test's own: the epoch secrets `S_(c+1)` from
//! `combine` with the label, suite byte and component names parsed from the
//! §9.1 block (`m4as::own_step`), the five values of lines 714 to 718
//! (`m4as::five`), the chains and entries of §7.2 with the §3 labels, the
//! frame types from the §7.1 "Frame types" table. The receiver's own secret
//! `x_c` (R's `x_0` from the test's pairing input; a later `x_c` read from the
//! stored record before the proposal is answered, checked against `X_c`, as
//! the M4a oracle reads `x_(c+1)` from the outcome) and the peer's `X_(c+1)`
//! from the DATA_RK the test opens give the dh. Frames the peer could not
//! send are sealed by the test under entries it derives itself. Far positions
//! (block 2^19 - 1, c = 2^32 - 1) are reached through the codec, a power loss
//! and `load` (`m3s::Side::edit_stored`, `reboot`).
//!
//! Conventions, from D-15 (plan 1.5) and the M4a rulings
//! (`stages/02_build/loop/m4a/progress.md`): a halting frame is
//! `Err(HaltedBy(Table(R0x)))`, every later call `Err(Halted)`; Wait/LIMIT
//! and Proposing/LIMIT with no entry left are `Err(Reject(M10))`; Turn/LIMIT
//! at c = 2^32 - 1 is `Err(EpochLimit)`; a row that "stays" leaves the cold
//! record byte-identical; every frame a send releases before its message is a
//! RESYNC (M3 rules (b), (d), G8), and every frame is forwarded in order.

use std::panic::{catch_unwind, AssertUnwindSafe};

use cairn_core::chain::{RecvChain, SendChain};
use cairn_core::ratchet::{self, RatchetCold, RatchetCtx, RatchetEvent, RatchetState};
use cairn_core::resync::SendResync;
use cairn_core::session::{ChainRole, SessionState};
use cairn_core::{
    open_frame, seal_frame, CoreError, Entry, FailureId, FrameType, HaltCause, Notice, Plain,
    Released, Role, ShowError, Skipped,
};
use cairn_primitives::{x25519, CheckedEntropy, Entropy, SecretBytes};

use crate::f0s;
use crate::m3s::{self, Side};
use crate::m4as;

type Res = Result<Released, CoreError>;

const R01: CoreError = CoreError::HaltedBy(HaltCause::Table(FailureId::R01));
const R02: CoreError = CoreError::HaltedBy(HaltCause::Table(FailureId::R02));
const R03: CoreError = CoreError::HaltedBy(HaltCause::Table(FailureId::R03));
const M03: CoreError = CoreError::Reject(FailureId::M03);
const M10: CoreError = CoreError::Reject(FailureId::M10);

// ---------------------------------------------------------------------------
// Calls (every call passes the node's checked source, plan 1.6.4).
// ---------------------------------------------------------------------------

fn send(x: &mut Side, body: &[u8]) -> Res {
    let mut audit = x.audit.clone();
    x.s.send_message::<_, m3s::Seq>(&mut x.store, body, 0, &mut audit, Some(&mut x.rng))
}

fn send_with<E: Entropy>(x: &mut Side, body: &[u8], rng: Option<&mut CheckedEntropy<E>>) -> Res {
    let mut audit = x.audit.clone();
    x.s.send_message::<_, E>(&mut x.store, body, 0, &mut audit, rng)
}

fn recv(x: &mut Side, frame: &[u8]) -> Res {
    let mut audit = x.audit.clone();
    x.s.on_frame::<_, m3s::Seq>(&mut x.store, frame, 0, &mut audit, Some(&mut x.rng))
}

fn poll(x: &mut Side) -> Res {
    let mut audit = x.audit.clone();
    x.s.poll::<_, m3s::Seq>(&mut x.store, 0, &mut audit, Some(&mut x.rng))
}

/// R7-16 hook: a queued Braid key placed through a normal commit.
fn push(x: &mut Side, epoch: u64, key: [u8; 32], confirmed: bool) {
    let result = x.s.test_push_queued_key::<_, m3s::Seq>(
        &mut x.store,
        epoch,
        key,
        confirmed,
        Some(&mut x.rng),
    );
    m3s::must(result, "test_push_queued_key");
}

fn must(result: Res, what: &str) -> Released {
    m3s::must(result, what)
}

fn dropped(result: Res) -> Result<(), CoreError> {
    result.map(drop)
}

// ---------------------------------------------------------------------------
// Frames, read with the §7.1 table and the test's own entries.
// ---------------------------------------------------------------------------

fn code(name: &str) -> u8 {
    f0s::type_code(name)
}

/// The message frame of a send: every frame before it is a RESYNC; the last
/// has the type `name`.
fn message(released: &Released, name: &str, what: &str) -> Vec<u8> {
    let frames = f0s::message_frames(released);
    let last = frames.last().unwrap().clone();
    assert_eq!(
        f0s::frame_type(&last),
        code(name),
        "{what}: the message frame is {name} (§7.1 Frame types)"
    );
    last
}

/// A receipt releases no message frame: at most owed RESYNCs (1.5, 1.7 step 12).
fn only_resyncs(released: &Released, what: &str) {
    for frame in &released.frames {
        assert!(
            f0s::is_resync(frame),
            "{what}: a receipt released a message frame: {released:?}"
        );
    }
}

fn next_bk(bk: &[u8; 32]) -> [u8; 32] {
    f0s::expand(bk, &f0s::label("chain/next"))
}

/// `entry(j, i) = Expand(BK_j, "cairn/v1/msg" || u8(i), 48)` (§7.2).
fn entry_of(bk: &[u8; 32], i: u8) -> [u8; 48] {
    let mut info = f0s::label("msg");
    info.push(i);
    f0s::expand(bk, &info)
}

fn tag_of(entry: &[u8; 48]) -> [u8; 4] {
    let (at, len) = f0s::field_at("message entry", "tag");
    entry[at..at + len].try_into().unwrap()
}

/// Entry `(j, i)` of the chain whose `BK_0` is `ck`.
fn entry_at(ck: [u8; 32], j: u32, i: u8) -> [u8; 48] {
    let mut bk = ck;
    for _ in 0..j {
        bk = next_bk(&bk);
    }
    entry_of(&bk, i)
}

/// Blocks the reader searches from a chain's first block (enough for every
/// position these units reach).
const READ_BLOCKS: u32 = 6;

/// A message frame, opened by the test.
struct Msg {
    j: u32,
    i: u8,
    ty: FrameType,
    /// `ratchet_pk` and `absorb` of a DATA_RK.
    rk: Option<([u8; 32], bool)>,
    body: Vec<u8>,
}

/// Opens `frame` with the entries of blocks `first..first + READ_BLOCKS`
/// of the chain whose block key at `first` is `bk`.
fn open_from(bk: [u8; 32], first: u32, frame: &[u8]) -> Option<Msg> {
    let (tat, tlen) = f0s::field_at("message", "tag");
    let tag: [u8; 4] = frame.get(tat..tat + tlen)?.try_into().ok()?;
    let mut key = bk;
    for j in first..first + READ_BLOCKS {
        for i in 0..f0s::entries_per_block() as u8 {
            let e = entry_of(&key, i);
            if tag_of(&e) != tag {
                continue;
            }
            let entry = Entry::from_bytes(&e, false);
            if let Ok((_, ty, bytes)) = open_frame(&[&entry], frame) {
                let plain = Plain::parse(ty, &bytes).ok()?;
                let (rk, body) = match &plain {
                    Plain::Data { body } => (None, body.clone()),
                    Plain::DataRk {
                        ratchet_pk,
                        absorb,
                        body,
                    } => (Some((*ratchet_pk, *absorb)), body.clone()),
                    _ => (None, Vec::new()),
                };
                // R7-C8 (draft §7.8.1): a full session's non-empty body is
                // `app_type || content`; every body these units send is a
                // user message (0x00), read here as its content.
                let body = match body.split_first() {
                    None => body,
                    Some((&app_type, content)) => {
                        assert_eq!(
                            app_type,
                            crate::limit::APP_USER,
                            "a body sealed by the session is a user message (R7-C8)"
                        );
                        content.to_vec()
                    }
                };
                return Some(Msg { j, i, ty, rk, body });
            }
        }
        key = next_bk(&key);
    }
    None
}

/// A DATA_RK sealed by the test under entry `(j, i)` of the chain `ck`; its
/// body is the user message `body` (R7-C8: `0x00 || body`, `limit::user_body`).
fn forge_rk(ck: [u8; 32], pos: (u32, u8), x: [u8; 32], absorb: bool, body: &[u8]) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(&entry_at(ck, pos.0, pos.1), false),
        &Plain::DataRk {
            ratchet_pk: x,
            absorb,
            body: crate::limit::user_body(body),
        },
    )
    .unwrap()
}

/// A DATA sealed by the test under entry `(j, i)` of the chain `ck`; its body
/// is the user message `body` (R7-C8: `0x00 || body`).
fn forge_data(ck: [u8; 32], pos: (u32, u8), body: &[u8]) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(&entry_at(ck, pos.0, pos.1), false),
        &Plain::Data {
            body: crate::limit::user_body(body),
        },
    )
    .unwrap()
}

/// `(epoch, j, i)` of the entry the next message frame of `x` would use, from
/// its stored sending chain (a position, never a key).
fn next_pos(x: &Side) -> (u32, (u32, u8)) {
    let st = x.stored();
    let (epoch, _, _) = st.hot.send.position();
    let (j, i, _) = st
        .hot
        .send
        .next_position()
        .expect("a next entry of the stored sending chain");
    (epoch, (j, i))
}

// ---------------------------------------------------------------------------
// Stored ratchet fields (decoded records).
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
struct Cold {
    state: RatchetState,
    cs: u32,
    rk: [u8; 32],
    /// The stored peer `X` and its absorb flag.
    peer_x: Option<([u8; 32], bool)>,
    /// The own public `X` and absorb flag (the secret is checked against it).
    own: Option<([u8; 32], bool)>,
    /// The absorb queue, oldest first: (Braid epoch, key).
    queue: Vec<(u64, [u8; 32])>,
}

/// What a row expects; `None` is not checked.
#[derive(Default)]
struct Want {
    state: Option<RatchetState>,
    cs: Option<u32>,
    rk: Option<[u8; 32]>,
    peer_x: Option<Option<([u8; 32], bool)>>,
    own: Option<Option<([u8; 32], bool)>>,
    queue: Option<Vec<(u64, [u8; 32])>>,
}

fn decoded(x: &Side) -> SessionState {
    x.stored()
}

/// The stored ratchet fields; the stored own secret is checked against its
/// public key (`X = X25519(x, 9)`).
fn cold(x: &Side) -> Cold {
    let mut st = decoded(x);
    let (state, cs, rk, peer_x, own) = {
        let r = st
            .cold
            .ratchet
            .as_ref()
            .expect("a session of establish_full stores a ratchet (1.6.4)");
        if let Some(o) = &r.own {
            assert_eq!(
                x25519::public_key(&o.x),
                o.public,
                "the stored own secret is the secret of the stored own X"
            );
        }
        (
            r.state,
            r.cs,
            *r.rk.expose(),
            r.peer_x.map(|p| (p, r.peer_absorb)),
            r.own.as_ref().map(|o| (o.public, o.absorb)),
        )
    };
    let mut queue = Vec::new();
    while let Some((e, k)) = st.cold.queue.pop() {
        queue.push((e, *k.expose()));
    }
    Cold {
        state,
        cs,
        rk,
        peer_x,
        own,
        queue,
    }
}

fn own_secret(x: &Side) -> SecretBytes<32> {
    let st = decoded(x);
    let r = st.cold.ratchet.as_ref().unwrap();
    let o = r.own.as_ref().expect("a stored own secret x_c");
    SecretBytes::new(*o.x.expose())
}

fn assert_cold(x: &Side, want: &Want, what: &str) {
    let got = cold(x);
    if let Some(s) = want.state {
        assert_eq!(got.state, s, "{what}: stored ratchet state");
    }
    if let Some(cs) = want.cs {
        assert_eq!(got.cs, cs, "{what}: stored cs");
    }
    if let Some(rk) = want.rk {
        assert!(got.rk == rk, "{what}: stored RK is the test's RK");
    }
    if let Some(p) = want.peer_x {
        assert_eq!(got.peer_x, p, "{what}: stored peer X and absorb");
    }
    if let Some(o) = want.own {
        assert_eq!(got.own, o, "{what}: stored own X and absorb");
    }
    if let Some(q) = &want.queue {
        assert!(&got.queue == q, "{what}: stored absorb queue");
    }
    assert!(
        !x.s.view().halted && !decoded(x).hot.counters.halted,
        "{what}: not halted"
    );
}

/// Every receive chain the record holds: (epoch, role), the current one
/// first with role `None`.
fn recv_epochs(x: &Side) -> Vec<(u32, Option<ChainRole>)> {
    let st = decoded(x);
    let mut out = vec![(st.hot.recv.epoch(), None)];
    for o in &st.hot.others {
        out.push((o.chain.epoch(), Some(o.role)));
    }
    out
}

/// The record holds a receive chain of `epoch` with the tag of entry (0, 0)
/// of the chain `ck` (the test's chain of the peer for that epoch).
fn holds_chain(x: &Side, epoch: u32, ck: [u8; 32], what: &str) {
    let st = decoded(x);
    let tag = tag_of(&entry_at(ck, 0, 0));
    let chains = std::iter::once(&st.hot.recv).chain(st.hot.others.iter().map(|o| &o.chain));
    let found = chains
        .filter(|c| c.epoch() == epoch)
        .any(|c| c.tags().iter().any(|(t, _)| *t == tag));
    assert!(
        found,
        "{what}: a receive chain of epoch {epoch} from the test's five values (lines 714 to 718)"
    );
}

/// The stored sending chain is at `epoch`, not entered, holding `BK_0 = ck`.
fn sends_fresh_chain(x: &Side, epoch: u32, ck: [u8; 32], what: &str) {
    let st = decoded(x);
    assert_eq!(
        st.hot.send.position().0,
        epoch,
        "{what}: sending epoch (cross-record check, 1.3)"
    );
    // Not entered yet: it holds BK_0 = CK (a later send is opened under the
    // test's chain as well).
    if !st.hot.send.entered() {
        assert!(
            st.hot.send.holds_block_key(&ck),
            "{what}: the sending chain is the test's chain key of epoch {epoch}"
        );
    }
    assert!(st.hot.proposed.is_none(), "{what}: no proposed chain");
}

/// The stored plaintexts contain none of `secrets` (erasure, lines 721, 737).
fn erased(x: &Side, secrets: &[(&str, [u8; 32])], what: &str) {
    let (hot, cold) = x.records();
    for (name, s) in secrets {
        assert!(
            !f0s::contains(&cold, s) && !f0s::contains(&hot, s),
            "{what}: {name} is erased from the stored records"
        );
    }
}

// ---------------------------------------------------------------------------
// The two parties and the test's key model.
// ---------------------------------------------------------------------------

struct W {
    i: Side,
    r: Side,
    /// `S_c` as the test computed it, by epoch.
    s: Vec<[u8; 32]>,
    /// `X_c` by epoch (`X_0` from the pairing input).
    xs: Vec<[u8; 32]>,
}

fn peer(role: Role) -> Role {
    m4as::other(role)
}

fn side_of(role: Role, store: f0s::St, s: cairn_core::Session, seed: u128) -> Side {
    Side {
        role,
        store,
        s,
        audit: m3s::Events::default(),
        rng: m3s::rng(seed),
    }
}

impl W {
    fn new() -> W {
        // R7-C8: the capability exchange completed at setup.
        let p = crate::limit::full_pair();
        let (x0, x0_pub) = f0s::x0();
        let w = W {
            i: side_of(Role::I, p.si, p.i, 0x4b00_0000),
            r: side_of(Role::R, p.sr, p.r, 0x9c00_0000),
            s: vec![f0s::S0],
            xs: vec![x0_pub],
        };
        // The Braid is idle (KeysUnsampled, NoHeaderReceived) throughout.
        assert!(w.i.s.view().braid.is_some() && w.r.s.view().braid.is_some());
        assert!(
            own_secret(&w.r).expose() == x0.expose(),
            "R stores x_0 (§9.1)"
        );
        w
    }

    fn side(&mut self, who: Role) -> &mut Side {
        match who {
            Role::I => &mut self.i,
            Role::R => &mut self.r,
        }
    }

    /// `CK` of the chain `sender` seals in at `epoch` (lines 715, 716).
    fn ck(&self, epoch: u32, sender: Role) -> [u8; 32] {
        let f = m4as::five(&self.s[epoch as usize]);
        match sender {
            Role::I => f[1],
            Role::R => f[2],
        }
    }

    /// `RSK` of `sender` at `epoch` (lines 717, 718).
    fn rsk(&self, epoch: u32, sender: Role) -> [u8; 32] {
        let f = m4as::five(&self.s[epoch as usize]);
        match sender {
            Role::I => f[3],
            Role::R => f[4],
        }
    }

    /// `RK_c` (line 714).
    fn rk(&self, epoch: u32) -> [u8; 32] {
        m4as::rk_of(&self.s[epoch as usize])
    }

    /// Opens a frame `sender` sealed under its chain of `epoch`.
    fn open(&self, epoch: u32, sender: Role, frame: &[u8], what: &str) -> Msg {
        open_from(self.ck(epoch, sender), 0, frame).unwrap_or_else(|| {
            panic!("{what}: the frame does not open under the test's chain of epoch {epoch}")
        })
    }

    fn send(&mut self, by: Role, body: &[u8], what: &str) -> Released {
        must(send(self.side(by), body), what)
    }

    /// Every frame of a send delivered in order to the peer; the last one
    /// delivers `body`. Returns the frames.
    fn say(&mut self, by: Role, body: &[u8], what: &str) -> Vec<Vec<u8>> {
        let released = self.send(by, body, what);
        let frames = f0s::message_frames(&released);
        deliver(self.side(peer(by)), &frames, body, what);
        frames
    }

    /// `by` proposes epoch c + 1 from its Turn at cs = c: with absorb 1 by
    /// cadence (b) (a confirmed key the test places at the proposer, and at
    /// the receiver when `receiver_holds`), with absorb 0 by cadence (a)
    /// (DATA frames delivered to the peer until the proposal). The test opens
    /// the DATA_RK, takes `X_(c+1)` and computes `S_(c+1)` from the
    /// receiver's stored `x_c` (lines 706 to 711). Nothing of the proposal
    /// send is delivered. Returns its frames.
    fn propose(
        &mut self,
        by: Role,
        absorb: bool,
        receiver_holds: bool,
        body: &[u8],
    ) -> Vec<Vec<u8>> {
        let what = format!("{by:?} proposes");
        let c = self.side(by).s.view().cs;
        assert_eq!(self.s.len() as u32, c + 1, "{what}: the test knows S_{c}");
        assert_eq!(
            m4as::holder(c),
            by,
            "{what}: {by:?} holds the turn at c={c} (line 701)"
        );
        let key = absorb.then(|| (u64::from(c) + 1, m4as::marker32(&format!("braid key {c}"))));
        if let Some((e, k)) = key {
            push(self.side(by), e, k, true);
            if receiver_holds {
                push(self.side(peer(by)), e, k, false);
            }
        }
        let x_c = own_secret(self.side(peer(by)));
        assert_eq!(
            x25519::public_key(&x_c),
            self.xs[c as usize],
            "{what}: the receiver holds x_{c} of X_{c}"
        );
        let n = m4as::cadence_frames();
        let mut released = None;
        for k in 0..=n {
            let got = self.send(by, body, &format!("{what}: send {k}"));
            let frames = f0s::message_frames(&got);
            if f0s::frame_type(frames.last().unwrap()) == code("DATA_RK") {
                released = Some(got);
                break;
            }
            assert!(!absorb, "{what}: a confirmed oldest key makes this SEND the proposal (cadence (b), line 725)");
            deliver(
                self.side(peer(by)),
                &frames,
                body,
                &format!("{what}: DATA {k} before the proposal"),
            );
        }
        let released = released.unwrap_or_else(|| {
            panic!(
                "{what}: no proposal within {} frames (cadence (a), line 725)",
                n + 1
            )
        });
        let frame = message(&released, "DATA_RK", &what);
        let m = self.open(c, by, &frame, &what);
        assert_eq!(m.ty, FrameType::DataRk);
        let (x_next, a) = m.rk.unwrap();
        assert_eq!(a, absorb, "{what}: absorb byte (line 722)");
        assert_eq!(m.body, body, "{what}: the body travels in the DATA_RK");
        let dh = x25519::dh(&x_c, &x_next).expect("dh of the receiver");
        let s_next = m4as::own_step(
            &self.rk(c),
            dh.expose(),
            &x_next,
            &self.xs[c as usize],
            key.as_ref().map(|(e, k)| (k, *e)),
            c + 1,
        );
        self.s.push(s_next);
        self.xs.push(x_next);
        released.frames
    }
}

/// Every frame delivered in order to `to`: RESYNCs deliver nothing, the last
/// frame delivers `body`; receipts release no message frame and no notice.
fn deliver(to: &mut Side, frames: &[Vec<u8>], body: &[u8], what: &str) -> Released {
    let (last, before) = frames.split_last().expect("frames of a send");
    for f in before {
        let got = must(recv(to, f), &format!("{what}: RESYNC receipt"));
        assert!(got.deliver.is_none(), "{what}: a RESYNC delivers nothing");
        only_resyncs(&got, what);
    }
    accept(to, last, body, what)
}

/// Delivers every frame but the last (the RESYNCs of a send) and returns
/// the last, which the test holds.
fn hold_last(to: &mut Side, frames: &[Vec<u8>], what: &str) -> Vec<u8> {
    let (last, before) = frames.split_last().expect("frames of a send");
    for f in before {
        let got = must(recv(to, f), &format!("{what}: RESYNC receipt"));
        assert!(got.deliver.is_none(), "{what}: a RESYNC delivers nothing");
        only_resyncs(&got, what);
    }
    last.clone()
}

/// An accepted frame: the body is delivered after the receipt commit; no
/// message frame and no notice are released.
fn accept(x: &mut Side, frame: &[u8], body: &[u8], what: &str) -> Released {
    let got = must(recv(x, frame), &format!("{what}: receipt"));
    assert_eq!(
        f0s::delivered(&got).as_deref(),
        Some(body),
        "{what}: the body is delivered"
    );
    only_resyncs(&got, what);
    assert!(
        got.notices.is_empty(),
        "{what}: no notice: {:?}",
        got.notices
    );
    got
}

/// A replayed accepted frame finds no tag: its entry is erased (§7.4 step 7).
fn replay_m03(x: &mut Side, frame: &[u8], what: &str) {
    let before = (x.records(), x.mutations());
    assert_eq!(dropped(recv(x, frame)), Err(M03), "{what}: replay is M-03");
    assert!(
        (x.records(), x.mutations()) == before,
        "{what}: the replay changed the store"
    );
}

/// A row that stays: accepted, delivered, cold record byte-identical.
fn accept_stays(x: &mut Side, frame: &[u8], body: &[u8], what: &str) {
    let before = cold(x);
    let cold_bytes = x.records().1;
    accept(x, frame, body, what);
    assert!(
        x.records().1 == cold_bytes,
        "{what}: no ratchet change: the cold record is unchanged"
    );
    assert_eq!(cold(x), before, "{what}: stored ratchet fields");
    replay_m03(x, frame, what);
}

/// A send that stays: DATA (or `ty`), the cold record byte-identical.
fn send_stays(x: &mut Side, body: &[u8], ty: &str, what: &str) -> Vec<Vec<u8>> {
    let before = cold(x);
    let cold_bytes = x.records().1;
    let released = must(send(x, body), what);
    message(&released, ty, what);
    assert!(released.notices.is_empty(), "{what}: no notice");
    assert!(
        x.records().1 == cold_bytes,
        "{what}: no ratchet change: the cold record is unchanged"
    );
    assert_eq!(cold(x), before, "{what}: stored ratchet fields");
    released.frames
}

/// Every entry point refused with `Err(Halted)` and nothing written.
fn refused_all(x: &mut Side, frame: &[u8], what: &str) {
    let before = (x.records(), x.mutations());
    assert_eq!(
        dropped(send(x, b"after")),
        Err(CoreError::Halted),
        "{what}: send_message"
    );
    assert_eq!(
        dropped(recv(x, frame)),
        Err(CoreError::Halted),
        "{what}: on_frame"
    );
    assert_eq!(dropped(poll(x)), Err(CoreError::Halted), "{what}: poll");
    assert!(x.s.tags().is_empty(), "{what}: no tags (R7-26 (iv))");
    assert!(x.s.view().halted, "{what}: view().halted");
    assert!(
        (x.records(), x.mutations()) == before,
        "{what}: a refused call changed the store"
    );
}

/// The frame halts `x` with `want` (D-14): nothing delivered, Halted stored
/// in the consuming commit, the cold record unchanged (drop, R7-26 (i)).
fn assert_halts(x: &mut Side, frame: &[u8], want: CoreError, what: &str) {
    let cold_bytes = x.records().1;
    match recv(x, frame) {
        Err(e) => assert_eq!(e, want, "{what}: the halting call's own result"),
        Ok(r) => panic!("{what}: the frame was accepted, expected {want:?}: {r:?}"),
    }
    assert!(decoded(x).hot.counters.halted, "{what}: halted = 1 stored");
    assert!(
        x.records().1 == cold_bytes,
        "{what}: drop: the cold record is unchanged"
    );
    refused_all(x, frame, what);
}

/// The halt survives a power loss: `load` reports `HaltedAtLoad` only, and
/// the halting frame is still not delivered.
fn halt_survives_reboot(x: &mut Side, frame: &[u8], what: &str) {
    let released = must(x.reboot(), &format!("{what}: load after the halt"));
    assert_eq!(released.notices, vec![Notice::HaltedAtLoad], "{what}: load");
    assert!(
        released.frames.is_empty() && released.deliver.is_none(),
        "{what}: load releases nothing"
    );
    refused_all(x, frame, &format!("{what}, after a reboot"));
}

// ---------------------------------------------------------------------------
// Far positions through the codec (plan 4.3: never by millions of sends).
// ---------------------------------------------------------------------------

fn top_block() -> u32 {
    m3s::max_block() - 1
}

/// An arbitrary block key at block 2^19 - 1 (the test derives the entries
/// from it; no vector).
fn limit_bk() -> [u8; 32] {
    m4as::marker32("m4b rows: BK of block 2^19 - 1")
}

/// `x`'s sending chain moved to block 2^19 - 1, not entered, `send_lease`
/// there, A one block below it (so not capped, G2); then a power loss and
/// `load`. The next message entry is (2^19 - 1, 0): LIMIT (R7-33).
fn edit_to_limit(x: &mut Side) {
    let top = top_block();
    x.edit_stored(|st| {
        let epoch = st.hot.send.position().0;
        st.hot.send = SendChain::restored(
            epoch,
            top,
            0,
            vec![],
            SecretBytes::new(limit_bk()),
            false,
            top,
        );
        st.hot.send_resync = SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: top - 1,
        };
    });
    let _ = must(x.reboot(), "load at LIMIT");
}

fn open_at_limit(frame: &[u8], what: &str) -> Msg {
    let m = open_from(limit_bk(), top_block(), frame)
        .unwrap_or_else(|| panic!("{what}: the frame does not open under block 2^19 - 1"));
    assert_eq!(m.j, top_block(), "{what}: sealed in block 2^19 - 1");
    m
}

// ---------------------------------------------------------------------------
// Scenarios.
// ---------------------------------------------------------------------------

/// One exchange at epoch 0: I's hello and R's reply, both delivered.
fn warm() -> W {
    let mut w = W::new();
    w.say(Role::I, b"hello", "I's first message");
    w.say(Role::R, b"reply", "R's first message");
    w
}

/// I proposes epoch 1 (absorb as given) after one exchange; R accepts.
/// Returns the world, the proposal frames and R's epoch-0 next position
/// before the acceptance.
fn accepted(absorb: bool) -> (W, Vec<Vec<u8>>, (u32, u8)) {
    let mut w = warm();
    let frames = w.propose(Role::I, absorb, true, b"p1");
    let r0 = next_pos(&w.r).1;
    deliver(&mut w.r, &frames, b"p1", "R accepts I's proposal");
    (w, frames, r0)
}

// ---------------------------------------------------------------------------
// The 21 rows.
// ---------------------------------------------------------------------------

/// Row 01 (line 735): Wait/SEND seals DATA under c and stays Wait.
fn row_01() {
    // c = 0: R.
    let mut w = warm();
    let what = "row 01 Wait c=0 SEND";
    let frames = send_stays(&mut w.r, b"w0", "DATA", what);
    let m = w.open(0, Role::R, frames.last().unwrap(), what);
    assert_eq!((m.ty, m.body.as_slice()), (FrameType::Data, &b"w0"[..]));
    assert_cold(
        &w.r,
        &Want {
            state: Some(RatchetState::Wait),
            cs: Some(0),
            rk: Some(w.rk(0)),
            own: Some(Some((w.xs[0], false))),
            ..Want::default()
        },
        what,
    );
    deliver(&mut w.i, &frames, b"w0", what);
    // c = 1: I, after the step, seals under its epoch-1 chain.
    let (mut w, _, _) = accepted(true);
    w.say(Role::R, b"r1", "R's first frame under 1");
    let what = "row 01 Wait c=1 SEND";
    let frames = send_stays(&mut w.i, b"w1", "DATA", what);
    let m = w.open(1, Role::I, frames.last().unwrap(), what);
    assert_eq!((m.ty, m.body.as_slice()), (FrameType::Data, &b"w1"[..]));
    deliver(&mut w.r, &frames, b"w1", what);
}

/// Row 02 (line 736): Wait/RX_D(c) and RX_D(c-1) deliver and stay Wait.
fn row_02() {
    let mut w = warm();
    let late = hold_last(
        &mut w.i,
        &must(send(&mut w.r, b"late0"), "R's late epoch-0 DATA").frames,
        "late",
    );
    let frames = w.propose(Role::I, true, true, b"p1");
    deliver(&mut w.r, &frames, b"p1", "R accepts");
    w.say(Role::R, b"r1a", "R's first frame under 1 (I switches)");
    let what = "row 02 Wait c=1 RX_D(1)";
    let r1b = w.send(Role::R, b"r1b", what);
    let r1b = hold_last(&mut w.i, &r1b.frames, what);
    accept_stays(&mut w.i, &r1b, b"r1b", what);
    let what = "row 02 Wait c=1 RX_D(0) (retained chain)";
    accept_stays(&mut w.i, &late, b"late0", what);
    assert_cold(
        &w.i,
        &Want {
            state: Some(RatchetState::Wait),
            cs: Some(1),
            ..Want::default()
        },
        what,
    );
}

/// Row 03 (line 737): Wait/RX_P(c) with the guards passing.
fn row_03() {
    for absorb in [false, true] {
        let what = format!("row 03 Wait c=0 RX_P(0, X, {absorb})");
        let mut w = warm();
        let frames = w.propose(Role::I, absorb, true, b"p1");
        let before = cold(&w.r);
        let popped: Vec<(u64, [u8; 32])> = if absorb {
            assert_eq!(before.queue.len(), 1, "{what}: R holds the key");
            before.queue.clone()
        } else {
            vec![]
        };
        deliver(&mut w.r, &frames, b"p1", &what);
        assert_cold(
            &w.r,
            &Want {
                state: Some(RatchetState::Turn),
                cs: Some(1),
                rk: Some(w.rk(1)),
                peer_x: Some(Some((w.xs[1], absorb))),
                own: Some(None),
                queue: Some(vec![]),
            },
            &what,
        );
        let (x0, _) = f0s::x0();
        let mut gone = vec![("x_0", *x0.expose()), ("RK_0", w.rk(0))];
        for (_, k) in &popped {
            gone.push(("the popped key", *k));
        }
        erased(&w.r, &gone, &what);
        sends_fresh_chain(&w.r, 1, w.ck(1, Role::R), &what);
        holds_chain(&w.r, 1, w.ck(1, Role::I), &what);
        replay_m03(&mut w.r, frames.last().unwrap(), &what);
        // The new sending chain is the test's epoch-1 chain.
        let r1 = w.send(Role::R, b"r1", &what);
        let m = w.open(1, Role::R, &message(&r1, "DATA", &what), &what);
        assert_eq!(m.body, b"r1", "{what}: R seals under its epoch-1 chain");
    }
}

/// Row 04 (line 738): Wait/RX_P(c) with a guard failing halts (R-02, R-03).
fn row_04() {
    let what = "row 04 Wait c=0 RX_P absorb 1, empty queue";
    let mut w = warm();
    let frames = w.propose(Role::I, true, false, b"p1");
    let last = hold_last(&mut w.r, &frames, what);
    assert_halts(&mut w.r, &last, R02, what);
    for (k, zero) in m4as::zero_dh_points(&f0s::x0().0).into_iter().enumerate() {
        let what = format!("row 04 Wait c=0 RX_P zero dh, point {k}");
        let mut w = warm();
        let (_, pos) = next_pos(&w.i);
        let frame = forge_rk(w.ck(0, Role::I), pos, zero, false, b"zero");
        assert_halts(&mut w.r, &frame, R03, &what);
    }
}

/// Row 05 (line 739): Wait/RX_P(c-1) halts with R-01.
fn row_05() {
    let what = "row 05 Wait c=1 RX_P(0)";
    let (mut w, _, r0) = accepted(true);
    w.say(Role::R, b"r1", "R's first frame under 1 (I switches)");
    let (_, x) = m4as::keypair(51);
    let frame = forge_rk(w.ck(0, Role::R), r0, x, false, b"wrong turn");
    assert_halts(&mut w.i, &frame, R01, what);
}

/// Row 06 (line 740): Wait at LIMIT refuses every send, state unchanged.
fn row_06() {
    let what = "row 06 Wait c=0 LIMIT";
    let mut w = warm();
    edit_to_limit(&mut w.r);
    assert!(w.r.s.view().limit, "{what}: view().limit (R7-33)");
    let before = (w.r.records(), w.r.mutations(), w.r.encoded());
    for n in 0..3 {
        assert_eq!(
            dropped(send(&mut w.r, b"refused")),
            Err(M10),
            "{what}: send {n}"
        );
    }
    assert!(
        (w.r.records(), w.r.mutations(), w.r.encoded()) == before,
        "{what}: state unchanged"
    );
    assert!(w.r.s.view().limit, "{what}: view().limit after the refusal");
    assert_cold(
        &w.r,
        &Want {
            state: Some(RatchetState::Wait),
            cs: Some(0),
            ..Want::default()
        },
        what,
    );
}

/// Row 07 (line 741): Turn/SEND with the cadence not met seals DATA under c
/// and stays Turn (the RNG-failed half is `m4-s13-r-04`).
fn row_07() {
    let mut w = W::new();
    let what = "row 07 Turn c=0 SEND";
    let frames = send_stays(&mut w.i, b"t0", "DATA", what);
    assert_eq!(w.open(0, Role::I, frames.last().unwrap(), what).body, b"t0");
    assert_cold(
        &w.i,
        &Want {
            state: Some(RatchetState::Turn),
            cs: Some(0),
            rk: Some(w.rk(0)),
            peer_x: Some(Some((w.xs[0], false))),
            own: Some(None),
            ..Want::default()
        },
        what,
    );
    deliver(&mut w.r, &frames, b"t0", what);
    let (mut w, _, _) = accepted(true);
    let what = "row 07 Turn c=1 SEND";
    let frames = send_stays(&mut w.r, b"t1", "DATA", what);
    assert_eq!(w.open(1, Role::R, frames.last().unwrap(), what).body, b"t1");
}

/// Row 08 (line 742): Turn/SEND with the cadence met and the RNG passing.
fn row_08() {
    for absorb in [false, true] {
        let what = format!("row 08 Turn c=0 SEND, cadence met, absorb {absorb}");
        let mut w = warm();
        let frames = w.propose(Role::I, absorb, true, b"p1");
        let mut gone = vec![("RK_0", w.rk(0))];
        let key = m4as::marker32("braid key 0");
        if absorb {
            gone.push(("the popped key", key));
        }
        assert_cold(
            &w.i,
            &Want {
                state: Some(RatchetState::Proposing),
                cs: Some(0),
                rk: Some(w.rk(1)),
                peer_x: Some(Some((w.xs[0], false))),
                own: Some(Some((w.xs[1], absorb))),
                queue: Some(vec![]),
            },
            &what,
        );
        erased(&w.i, &gone, &what);
        let st = decoded(&w.i);
        assert_eq!(st.hot.send.position().0, 0, "{what}: still sending under 0");
        let p = st.hot.proposed.as_ref().expect("the proposed chain");
        assert_eq!(p.epoch, 1, "{what}: proposed epoch");
        assert!(
            p.chain_key.expose() == &w.ck(1, Role::I) && p.rsk.expose() == &w.rsk(1, Role::I),
            "{what}: the proposed chain is the test's CK_i2r,1 and RSK_i2r,1"
        );
        holds_chain(&w.i, 1, w.ck(1, Role::R), &what);
        deliver(&mut w.r, &frames, b"p1", &what);
    }
}

/// Row 09 (line 743): Turn/RX_D(c) and RX_D(c-1) deliver and stay Turn.
fn row_09() {
    let mut w = W::new();
    let hello = w.send(Role::I, b"h", "I's hello");
    let late = hold_last(&mut w.r, &hello.frames, "hold I's first DATA");
    let frames = w.propose(Role::I, true, true, b"p1");
    deliver(&mut w.r, &frames, b"p1", "R accepts");
    accept_stays(&mut w.r, &late, b"h", "row 09 Turn c=1 RX_D(0)");
    w.say(Role::R, b"r1", "R's first frame under 1 (I switches)");
    let i1 = w.send(Role::I, b"i1", "I under 1");
    let i1 = hold_last(&mut w.r, &i1.frames, "I under 1");
    assert_eq!(w.open(1, Role::I, &i1, "I under 1").body, b"i1");
    accept_stays(&mut w.r, &i1, b"i1", "row 09 Turn c=1 RX_D(1)");
    assert_cold(
        &w.r,
        &Want {
            state: Some(RatchetState::Turn),
            cs: Some(1),
            peer_x: Some(Some((w.xs[1], true))),
            ..Want::default()
        },
        "row 09",
    );
}

/// Row 10 (line 744): Turn/RX_P(c-1) with the stored X and absorb delivers,
/// no ratchet change (M4-F1, e1, e2).
fn row_10() {
    for absorb in [false, true] {
        let what = format!("row 10 Turn c=1 RX_P(0, X_1, {absorb})");
        let (mut w, _, _) = accepted(absorb);
        let rep = w.send(Role::I, b"p1b", &what);
        let rep = hold_last(&mut w.r, &rep.frames, &what);
        let rep2 = w.send(Role::I, b"p1c", &what);
        let rep2 = hold_last(&mut w.r, &rep2.frames, &what);
        accept_stays(&mut w.r, &rep, b"p1b", &what);
        // After R accepts I's first frame under 1, the repeat still opens
        // under the retained epoch-0 chain (e7b).
        w.say(Role::R, b"r1", "R under 1 (I switches)");
        w.say(Role::I, b"i1", "I's first frame under 1");
        accept_stays(&mut w.r, &rep2, b"p1c", &format!("{what}, retained chain"));
    }
}

/// Row 11 (line 745): Turn/RX_P(c-1) with X or absorb different halts (R-01).
fn row_11() {
    for differs in ["X", "absorb"] {
        let what = format!("row 11 Turn c=1 RX_P(0) with another {differs}");
        let (mut w, _, _) = accepted(true);
        let (_, pos) = next_pos(&w.i);
        let (x, a) = match differs {
            "X" => (m4as::keypair(111).1, true),
            _ => (w.xs[1], false),
        };
        let frame = forge_rk(w.ck(0, Role::I), pos, x, a, b"differs");
        assert_halts(&mut w.r, &frame, R01, &what);
    }
}

/// Row 12 (line 746): Turn/RX_P(c) halts (R-01).
fn row_12() {
    let what = "row 12 Turn c=0 RX_P(0)";
    let mut w = warm();
    let (_, pos) = next_pos(&w.r);
    let frame = forge_rk(w.ck(0, Role::R), pos, m4as::keypair(121).1, false, b"t");
    assert_halts(&mut w.i, &frame, R01, what);
    let what = "row 12 Turn c=1 RX_P(1)";
    let (mut w, _, _) = accepted(true);
    let frame = forge_rk(w.ck(1, Role::I), (0, 0), m4as::keypair(122).1, false, b"t");
    assert_halts(&mut w.r, &frame, R01, what);
}

/// Row 13 (line 747, R7-33, R7-12): Turn at LIMIT: the next SEND is the
/// proposal; at c = 2^32 - 1 it is `Err(EpochLimit)` with no state change,
/// and again after a reboot. At c = 2^32 - 1 `view()` shows neither `limit`
/// nor `capped` (1.6.4): `EpochLimit` is final and the caller stops offering
/// messages (controller's ruling on the Stage C review of `oracle/m4b`,
/// 2026-11-23).
fn row_13() {
    let what = "row 13 Turn c=0 LIMIT";
    let mut w = warm();
    edit_to_limit(&mut w.i);
    assert!(
        !w.i.s.view().limit,
        "{what}: view().limit is false in Turn (1.6.4)"
    );
    let released = must(send(&mut w.i, b"forced"), what);
    let m = open_at_limit(&message(&released, "DATA_RK", what), what);
    let (x, a) = m.rk.unwrap();
    assert!(!a, "{what}: absorb 0 (empty queue)");
    assert_eq!(m.body, b"forced");
    let dh = x25519::dh(&f0s::x0().0, &x).unwrap();
    let s1 = m4as::own_step(&w.rk(0), dh.expose(), &x, &w.xs[0], None, 1);
    assert_cold(
        &w.i,
        &Want {
            state: Some(RatchetState::Proposing),
            cs: Some(0),
            rk: Some(m4as::rk_of(&s1)),
            own: Some(Some((x, false))),
            ..Want::default()
        },
        what,
    );
    assert!(
        decoded(&w.i).hot.proposed.is_some(),
        "{what}: proposed chain"
    );

    let what = "row 13 Turn c=2^32-1 LIMIT";
    let mut w = W::new();
    let max = u32::MAX;
    assert_eq!(
        m4as::holder(max),
        Role::R,
        "line 701: R holds the turn at c odd"
    );
    let top = top_block();
    w.r.edit_stored(|st| {
        st.cold.ratchet = Some(RatchetCold {
            state: RatchetState::Turn,
            cs: max,
            rk: SecretBytes::new(m4as::marker32("RK at 2^32 - 1")),
            peer_x: Some(m4as::keypair(131).1),
            peer_absorb: false,
            own: None,
        });
        st.hot.send = SendChain::restored(
            max,
            top,
            0,
            vec![],
            SecretBytes::new(limit_bk()),
            false,
            top,
        );
        st.hot.send_resync = SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: top - 1,
        };
        st.hot.recv =
            RecvChain::new(max, SecretBytes::new(m4as::marker32("CK_i2r at 2^32 - 1"))).unwrap();
        st.hot.recv_resync = Default::default();
        st.hot.others.clear();
        st.hot.proposed = None;
        st.hot.skipped = Skipped::new();
    });
    let _ = must(w.r.reboot(), "load at c = 2^32 - 1");
    let view = w.r.s.view();
    assert!(
        !view.limit && !view.capped,
        "{what}: view() shows neither limit nor capped (1.6.4; EpochLimit is final): {view:?}"
    );
    let before = (w.r.records(), w.r.mutations(), w.r.encoded(), w.r.s.view());
    assert_eq!(
        dropped(send(&mut w.r, b"x")),
        Err(CoreError::EpochLimit),
        "{what}"
    );
    assert!(
        (w.r.records(), w.r.mutations(), w.r.encoded(), w.r.s.view()) == before,
        "{what}: no state change (R7-12)"
    );
    let _ = must(w.r.reboot(), "reload at c = 2^32 - 1");
    let view = w.r.s.view();
    assert!(
        !view.limit && !view.capped,
        "{what}, after a reboot: view() shows neither limit nor capped: {view:?}"
    );
    let before = (w.r.records(), w.r.mutations(), w.r.encoded(), w.r.s.view());
    assert_eq!(
        dropped(send(&mut w.r, b"x")),
        Err(CoreError::EpochLimit),
        "{what}, after a reboot: EpochLimit again"
    );
    assert!(
        (w.r.records(), w.r.mutations(), w.r.encoded(), w.r.s.view()) == before,
        "{what}, after a reboot: no state change (R7-12)"
    );
}

/// Row 14 (line 748): Proposing/SEND repeats the same proposal under c.
fn row_14() {
    for absorb in [false, true] {
        let what = format!("row 14 Proposing c=0 SEND, absorb {absorb}");
        let mut w = warm();
        let first = w.propose(Role::I, absorb, true, b"p1");
        let frames = send_stays(&mut w.i, b"p1b", "DATA_RK", &what);
        let m = w.open(0, Role::I, frames.last().unwrap(), &what);
        assert_eq!(m.rk, Some((w.xs[1], absorb)), "{what}: same X and absorb");
        assert_eq!(m.body, b"p1b");
        deliver(&mut w.r, &first, b"p1", &what);
        deliver(&mut w.r, &frames, b"p1b", &what);
    }
}

/// Row 15 (line 749, G14): Proposing/RX_D(c+1): cs := c + 1, the proposed
/// chain becomes the sending chain, Wait.
fn row_15() {
    let what = "row 15 Proposing c=0 RX_D(1)";
    let (mut w, _, _) = accepted(true);
    let r1 = w.send(Role::R, b"r1", what);
    let r1 = hold_last(&mut w.i, &r1.frames, what);
    accept(&mut w.i, &r1, b"r1", what);
    assert_cold(
        &w.i,
        &Want {
            state: Some(RatchetState::Wait),
            cs: Some(1),
            rk: Some(w.rk(1)),
            own: Some(Some((w.xs[1], true))),
            ..Want::default()
        },
        what,
    );
    sends_fresh_chain(&w.i, 1, w.ck(1, Role::I), what);
    replay_m03(&mut w.i, &r1, what);
    let i1 = w.send(Role::I, b"i1", what);
    let m = w.open(1, Role::I, &message(&i1, "DATA", what), what);
    assert_eq!(m.body, b"i1", "{what}: I seals under epoch 1");
    deliver(&mut w.r, &i1.frames, b"i1", what);
}

/// Row 16 (line 750, e6): Proposing/RX_P(c+1): cs := c + 1, then the Wait
/// row: Turn at c + 2, or Halted when a guard fails.
fn row_16() {
    let what = "row 16 Proposing c=0 RX_P(1, X_2, 1)";
    let (mut w, _, _) = accepted(true);
    let x1 = *own_secret(&w.i).expose();
    let frames = w.propose(Role::R, true, true, b"p2");
    let key = m4as::marker32("braid key 1");
    deliver(&mut w.i, &frames, b"p2", what);
    assert_cold(
        &w.i,
        &Want {
            state: Some(RatchetState::Turn),
            cs: Some(2),
            rk: Some(w.rk(2)),
            peer_x: Some(Some((w.xs[2], true))),
            own: Some(None),
            queue: Some(vec![]),
        },
        what,
    );
    erased(
        &w.i,
        &[("x_1", x1), ("RK_1", w.rk(1)), ("the popped key", key)],
        what,
    );
    sends_fresh_chain(&w.i, 2, w.ck(2, Role::I), what);
    let i2 = w.send(Role::I, b"i2", what);
    assert_eq!(
        w.open(2, Role::I, &message(&i2, "DATA", what), what).body,
        b"i2"
    );

    let what = "row 16 Proposing c=0 RX_P(1, X_2, 1), I's queue empty";
    let (mut w, _, _) = accepted(true);
    let frames = w.propose(Role::R, true, false, b"p2");
    let last = hold_last(&mut w.i, &frames, what);
    assert_halts(&mut w.i, &last, R02, what);
}

/// R at Proposing c = 1 with I at Wait c = 1, and frames the test holds: I's
/// DATA under 0 (`d0`), I's repeated DATA_RK under 0 (`p1b`, `p1c`), I's
/// DATA under 1 (`d1`), and R's proposal (`p2`). `i0` is I's epoch-0 next
/// position at the switch.
struct P1 {
    w: W,
    d0: Vec<u8>,
    p1b: Vec<u8>,
    p1c: Vec<u8>,
    d1: Vec<u8>,
    i0: (u32, u8),
}

fn proposing_at_1() -> P1 {
    let mut w = W::new();
    let hello = w.send(Role::I, b"d0", "I's hello");
    let d0 = hold_last(&mut w.r, &hello.frames, "hold d0");
    let frames = w.propose(Role::I, true, true, b"p1");
    deliver(&mut w.r, &frames, b"p1", "R accepts");
    let p1b = w.send(Role::I, b"p1b", "repeat");
    let p1b = hold_last(&mut w.r, &p1b.frames, "hold p1b");
    let p1c = w.send(Role::I, b"p1c", "repeat");
    let p1c = hold_last(&mut w.r, &p1c.frames, "hold p1c");
    let i0 = next_pos(&w.i).1;
    w.say(Role::R, b"r1", "R under 1 (I switches)");
    let d1 = w.send(Role::I, b"d1", "I under 1");
    let d1 = hold_last(&mut w.r, &d1.frames, "hold d1");
    let _p2 = w.propose(Role::R, true, true, b"p2");
    assert_cold(
        &w.r,
        &Want {
            state: Some(RatchetState::Proposing),
            cs: Some(1),
            rk: Some(w.rk(2)),
            peer_x: Some(Some((w.xs[1], true))),
            own: Some(Some((w.xs[2], true))),
            ..Want::default()
        },
        "R proposed epoch 2",
    );
    P1 {
        w,
        d0,
        p1b,
        p1c,
        d1,
        i0,
    }
}

/// Row 17 (line 751): Proposing/RX_D(c) and RX_D(c-1) deliver, stay Proposing.
fn row_17() {
    let mut p = proposing_at_1();
    accept_stays(&mut p.w.r, &p.d0, b"d0", "row 17 Proposing c=1 RX_D(0)");
    accept_stays(&mut p.w.r, &p.d1, b"d1", "row 17 Proposing c=1 RX_D(1)");
}

/// Row 18 (line 752): Proposing/RX_P(c-1) with the stored X and absorb
/// delivers and stays Proposing.
fn row_18() {
    let mut p = proposing_at_1();
    accept_stays(
        &mut p.w.r,
        &p.p1b,
        b"p1b",
        "row 18 Proposing c=1 RX_P(0, X_1, 1)",
    );
    accept_stays(&mut p.w.r, &p.d1, b"d1", "row 18: I's first frame under 1");
    accept_stays(
        &mut p.w.r,
        &p.p1c,
        b"p1c",
        "row 18 Proposing c=1 RX_P(0, X_1, 1), retained chain",
    );
}

/// Row 19 (line 753): Proposing/RX_P(c) or RX_P(c-1) otherwise halt (R-01).
fn row_19() {
    for case in ["RX_P(1)", "RX_P(0) other X", "RX_P(0) other absorb"] {
        let what = format!("row 19 Proposing c=1 {case}");
        let mut p = proposing_at_1();
        let frame = match case {
            "RX_P(1)" => {
                let (_, pos) = next_pos(&p.w.i);
                forge_rk(p.w.ck(1, Role::I), pos, m4as::keypair(191).1, true, b"x")
            }
            "RX_P(0) other X" => {
                forge_rk(p.w.ck(0, Role::I), p.i0, m4as::keypair(192).1, true, b"x")
            }
            _ => forge_rk(p.w.ck(0, Role::I), p.i0, p.w.xs[1], false, b"x"),
        };
        assert_halts(&mut p.w.r, &frame, R01, &what);
    }
    let what = "row 19 Proposing c=0 RX_P(0)";
    let mut w = warm();
    let _ = w.propose(Role::I, true, true, b"p1");
    let (_, pos) = next_pos(&w.r);
    let frame = forge_rk(w.ck(0, Role::R), pos, m4as::keypair(193).1, false, b"x");
    assert_halts(&mut w.i, &frame, R01, what);
}

/// Row 20 (line 754, R7-33): Proposing at LIMIT repeats the DATA_RK while
/// entries remain; then every send is `Err(Reject(M10))`.
fn row_20() {
    let what = "row 20 Proposing c=0 LIMIT";
    let mut w = warm();
    let _ = w.propose(Role::I, true, true, b"p1");
    edit_to_limit(&mut w.i);
    let n = f0s::entries_per_block();
    let mut seen = Vec::new();
    for k in 0..n {
        assert!(
            !w.i.s.view().limit,
            "{what}: view().limit false while entries remain"
        );
        let frames = send_stays(&mut w.i, b"rep", "DATA_RK", &format!("{what}: send {k}"));
        let m = open_at_limit(frames.last().unwrap(), what);
        assert_eq!(
            m.rk,
            Some((w.xs[1], true)),
            "{what}: send {k} repeats X_1 and absorb"
        );
        assert!(!seen.contains(&m.i), "{what}: entry reused");
        seen.push(m.i);
    }
    assert!(w.i.s.view().limit, "{what}: no entry remains");
    let before = (w.i.records(), w.i.mutations(), w.i.encoded());
    assert_eq!(
        dropped(send(&mut w.i, b"refused")),
        Err(M10),
        "{what}: refused"
    );
    assert!(
        (w.i.records(), w.i.mutations(), w.i.encoded()) == before,
        "{what}: state unchanged"
    );
}

/// Row 21 (line 755, R7-26 (iv)): Halted: every frame finds no tag and every
/// call is `Err(Halted)`, also after a reboot.
fn row_21() {
    let what = "row 21 Halted";
    let mut w = warm();
    let (_, pos) = next_pos(&w.r);
    let frame = forge_rk(w.ck(0, Role::R), pos, m4as::keypair(211).1, false, b"t");
    assert_halts(&mut w.i, &frame, R01, what);
    let genuine = w.send(Role::R, b"genuine", what);
    for f in &genuine.frames {
        refused_all(&mut w.i, f, what);
    }
    halt_survives_reboot(&mut w.i, genuine.frames.last().unwrap(), what);
}

/// Unit `m4-s9.2-rows-through-session` (plan 4.3 "Additions of this plan";
/// spec lines 735 to 755; D-15; R7-07, R7-12, R7-26, R7-33; M4a rulings 1 to
/// 11): each §9.2 row through two `Session`s from `establish_full`, the
/// Braid idle, checked by its committed result: the frames released, the
/// stored cold fields after the commit, the body delivered or not, and the
/// D-15 error of a refusal or a halt. Table-driven: every row runs; the
/// unit fails naming each row that failed.
pub fn m4_s9_2_rows_through_session() {
    let rows: [(&str, fn()); 21] = [
        ("01 (line 735)", row_01),
        ("02 (line 736)", row_02),
        ("03 (line 737)", row_03),
        ("04 (line 738)", row_04),
        ("05 (line 739)", row_05),
        ("06 (line 740)", row_06),
        ("07 (line 741)", row_07),
        ("08 (line 742)", row_08),
        ("09 (line 743)", row_09),
        ("10 (line 744)", row_10),
        ("11 (line 745)", row_11),
        ("12 (line 746)", row_12),
        ("13 (line 747)", row_13),
        ("14 (line 748)", row_14),
        ("15 (line 749)", row_15),
        ("16 (line 750)", row_16),
        ("17 (line 751)", row_17),
        ("18 (line 752)", row_18),
        ("19 (line 753)", row_19),
        ("20 (line 754)", row_20),
        ("21 (line 755)", row_21),
    ];
    let table = cairn_conformance::spec::state_rows("9.2", 0);
    let lines: Vec<usize> = table.iter().map(|r| r.line).collect();
    let want: Vec<usize> = (735..=755).collect();
    assert_eq!(lines, want, "the 21 rows of §9.2 are lines 735 to 755");
    let mut failed = Vec::new();
    for (name, row) in rows {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(row)) {
            let message = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            failed.push(format!("row {name}: {message}"));
        }
    }
    assert!(
        failed.is_empty(),
        "§9.2 rows failing at session level: {failed:?}"
    );
}

// ---------------------------------------------------------------------------
// The c = 0 variants (line 757, review2 N29).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum C0State {
    Wait,
    Turn,
    Proposing,
}

#[derive(Clone, Copy)]
enum C0Frame {
    /// RX_D: a DATA.
    Data,
    /// RX_P with the stored X_c and absorb (I: X_0, 0).
    StoredX,
    /// RX_P otherwise (another X, or the stored X with the other absorb in
    /// the machine call).
    OtherX,
}

/// The subject (R for Wait, I otherwise) at c = 0 after traffic, and its peer.
fn c0_world(state: C0State) -> (W, Role) {
    let mut w = warm();
    match state {
        C0State::Wait => (w, Role::R),
        C0State::Turn => (w, Role::I),
        C0State::Proposing => {
            let _ = w.propose(Role::I, true, true, b"p1");
            (w, Role::I)
        }
    }
}

/// At c = 0 the c - 1 row does not apply: no receive chain below epoch 0, a
/// frame under a key of a nonexistent epoch is M-03 (and halts nothing),
/// `ratchet::on_event` below cs - 1 is an error and never panics.
fn c0_variant(id: &str, state: C0State, kind: C0Frame) {
    let (mut w, who) = c0_world(state);
    let what = format!("{id} at c=0");
    let want_state = match state {
        C0State::Wait => RatchetState::Wait,
        C0State::Turn => RatchetState::Turn,
        C0State::Proposing => RatchetState::Proposing,
    };
    let view = w.side(who).s.view();
    assert_eq!(
        (view.ratchet, view.cs),
        (Some(want_state), 0),
        "{what}: view"
    );
    // No receive chain below epoch 0 (nothing wrapped to 2^32 - 1).
    let epochs = recv_epochs(w.side(who));
    let ahead = matches!(state, C0State::Proposing);
    for (e, _) in &epochs {
        assert!(
            *e == 0 || (ahead && *e == 1),
            "{what}: receive chain of epoch {e} held (only 0, and 1 ahead in Proposing): {epochs:?}"
        );
    }
    for (_, e, _) in decoded(w.side(who)).hot.skipped.tags() {
        assert_eq!(e, 0, "{what}: a skipped row of epoch {e}");
    }
    // Frames under keys of epochs this party does not hold.
    let sender = peer(who);
    let dir = match sender {
        Role::I => "chain/i2r",
        Role::R => "chain/r2i",
    };
    let ghost: [u8; 32] = f0s::expand(
        &m4as::marker32("S_(-1): no epoch below 0 (line 757)"),
        &f0s::label(dir),
    );
    let mut chains = vec![("a chain of epoch -1", ghost)];
    if !ahead {
        // Epoch 1 is not computed in Wait or Turn at c = 0.
        let (xt, xt_pub) = m4as::keypair(700);
        let x_c = w.xs[0];
        let dh = x25519::dh(&xt, &x_c).unwrap();
        let s1 = m4as::own_step(&w.rk(0), dh.expose(), &xt_pub, &x_c, None, 1);
        let f = m4as::five(&s1);
        chains.push((
            "a chain of the not yet computed epoch 1",
            if sender == Role::I { f[1] } else { f[2] },
        ));
    }
    let stored_x = match state {
        C0State::Wait => m4as::keypair(701).1,
        _ => w.xs[0],
    };
    for (name, ck) in chains {
        for pos in [(0u32, 0u8), (0, 1), (1, 0)] {
            let frame = match kind {
                C0Frame::Data => forge_data(ck, pos, b"ghost"),
                C0Frame::StoredX => forge_rk(ck, pos, stored_x, false, b"ghost"),
                C0Frame::OtherX => forge_rk(ck, pos, m4as::keypair(702).1, false, b"ghost"),
            };
            let x = w.side(who);
            let before = (x.records(), x.mutations(), x.encoded());
            assert_eq!(
                dropped(recv(x, &frame)),
                Err(M03),
                "{what}: {name} at {pos:?}"
            );
            assert!(
                (x.records(), x.mutations(), x.encoded()) == before && !x.s.view().halted,
                "{what}: {name}: nothing changed, not halted"
            );
        }
    }
    // The machine below cs - 1: an error, never a panic (R9, M4a ruling 8).
    {
        let st = decoded(w.side(who));
        let r = st.cold.ratchet.as_ref().unwrap();
        let ctx = RatchetCtx {
            limit: false,
            frames_in_epoch: st.hot.counters.cadence_a,
            rng_ok: true,
        };
        for epoch in [u32::MAX, u32::MAX - 1] {
            let ev = match kind {
                C0Frame::Data => RatchetEvent::RxData { epoch },
                C0Frame::StoredX => RatchetEvent::RxProposal {
                    epoch,
                    x: &stored_x,
                    absorb: false,
                },
                C0Frame::OtherX => RatchetEvent::RxProposal {
                    epoch,
                    x: &w.xs[0],
                    absorb: true,
                },
            };
            let got = catch_unwind(AssertUnwindSafe(|| {
                ratchet::on_event::<m3s::Seq>(
                    r,
                    &st.cold.queue,
                    &ctx,
                    st.cold.role,
                    &st.cold.fp_i,
                    &st.cold.fp_r,
                    &st.cold.th,
                    ev,
                    None,
                )
            }));
            match got {
                Err(_) => panic!("{what}: on_event panicked at epoch {epoch} (R9)"),
                Ok(Ok(o)) => panic!(
                    "{what}: on_event accepted epoch {epoch} with {} effects",
                    o.effects.len()
                ),
                Ok(Err(e)) => assert_eq!(e, M03, "{what}: epoch {epoch} (M4a ruling 8)"),
            }
        }
    }
    // The session still works both ways.
    w.say(who, b"after", &format!("{what}: the subject sends"));
    w.say(sender, b"back", &format!("{what}: the peer sends"));
}

/// Unit `m4-s9.2-ratchet-02-c0` (line 736, line 757): Wait/RX_D(c-1) at c = 0.
pub fn m4_s9_2_ratchet_02_c0() {
    c0_variant("row 02 Wait RX_D(-1)", C0State::Wait, C0Frame::Data);
}

/// Unit `m4-s9.2-ratchet-05-c0` (line 739, line 757): Wait/RX_P(c-1) at c = 0.
pub fn m4_s9_2_ratchet_05_c0() {
    c0_variant("row 05 Wait RX_P(-1)", C0State::Wait, C0Frame::OtherX);
}

/// Unit `m4-s9.2-ratchet-09-c0` (line 743, line 757): Turn/RX_D(c-1) at c = 0.
pub fn m4_s9_2_ratchet_09_c0() {
    c0_variant("row 09 Turn RX_D(-1)", C0State::Turn, C0Frame::Data);
}

/// Unit `m4-s9.2-ratchet-10-c0` (line 744, line 757): Turn/RX_P(c-1) with
/// the stored X_c (X_0) at c = 0.
pub fn m4_s9_2_ratchet_10_c0() {
    c0_variant("row 10 Turn RX_P(-1, X_0)", C0State::Turn, C0Frame::StoredX);
}

/// Unit `m4-s9.2-ratchet-11-c0` (line 745, line 757): Turn/RX_P(c-1) with
/// another X at c = 0.
pub fn m4_s9_2_ratchet_11_c0() {
    c0_variant(
        "row 11 Turn RX_P(-1, other X)",
        C0State::Turn,
        C0Frame::OtherX,
    );
}

/// Unit `m4-s9.2-ratchet-17-c0` (line 751, line 757): Proposing/RX_D(c-1).
pub fn m4_s9_2_ratchet_17_c0() {
    c0_variant(
        "row 17 Proposing RX_D(-1)",
        C0State::Proposing,
        C0Frame::Data,
    );
}

/// Unit `m4-s9.2-ratchet-18-c0` (line 752, line 757): Proposing/RX_P(c-1)
/// with the stored X_c (X_0).
pub fn m4_s9_2_ratchet_18_c0() {
    c0_variant(
        "row 18 Proposing RX_P(-1, X_0)",
        C0State::Proposing,
        C0Frame::StoredX,
    );
}

/// Unit `m4-s9.2-ratchet-19-c0` (line 753, line 757): Proposing/RX_P(c-1)
/// otherwise.
pub fn m4_s9_2_ratchet_19_c0() {
    c0_variant(
        "row 19 Proposing RX_P(-1, other X)",
        C0State::Proposing,
        C0Frame::OtherX,
    );
}

// ---------------------------------------------------------------------------
// §13 R-01 to R-04 at session level.
// ---------------------------------------------------------------------------

/// Unit `m4-s13-r-01` (line 1036; rows of lines 739, 745, 746, 753; R7-26;
/// e5): a proposal on the wrong turn, or a repeat that differs from the
/// stored X or absorb, drops and halts; Halted survives a reboot.
pub fn m4_s13_r_01() {
    // Wrong turn, Turn/RX_P(c) at c = 0.
    let mut w = warm();
    let (_, pos) = next_pos(&w.r);
    let frame = forge_rk(w.ck(0, Role::R), pos, m4as::keypair(1).1, false, b"t");
    assert_halts(&mut w.i, &frame, R01, "R-01 wrong turn, Turn c=0");
    halt_survives_reboot(&mut w.i, &frame, "R-01 wrong turn, Turn c=0");
    // Wrong turn, Wait/RX_P(c-1) at c = 1.
    let (mut w, _, r0) = accepted(false);
    w.say(Role::R, b"r1", "R under 1 (I switches)");
    let frame = forge_rk(w.ck(0, Role::R), r0, m4as::keypair(2).1, false, b"t");
    assert_halts(&mut w.i, &frame, R01, "R-01 wrong turn, Wait c=1");
    halt_survives_reboot(&mut w.i, &frame, "R-01 wrong turn, Wait c=1");
    // A repeat that differs, Turn/RX_P(c-1) at c = 1, X or absorb.
    for differs in ["X", "absorb"] {
        let what = format!("R-01 repeat with another {differs}");
        let (mut w, _, _) = accepted(false);
        let (_, pos) = next_pos(&w.i);
        let (x, a) = match differs {
            "X" => (m4as::keypair(3).1, false),
            _ => (w.xs[1], true),
        };
        let frame = forge_rk(w.ck(0, Role::I), pos, x, a, b"differs");
        assert_halts(&mut w.r, &frame, R01, &what);
        halt_survives_reboot(&mut w.r, &frame, &what);
    }
}

/// Unit `m4-s13-r-02` (line 1037; lines 737, 738, 750): absorb = 1 with an
/// empty queue drops and halts.
pub fn m4_s13_r_02() {
    let what = "R-02 Wait c=0";
    let mut w = warm();
    let frames = w.propose(Role::I, true, false, b"p1");
    let last = hold_last(&mut w.r, &frames, what);
    assert_halts(&mut w.r, &last, R02, what);
    halt_survives_reboot(&mut w.r, &last, what);
    let what = "R-02 Proposing c=0 RX_P(1)";
    let (mut w, _, _) = accepted(true);
    let frames = w.propose(Role::R, true, false, b"p2");
    let last = hold_last(&mut w.i, &frames, what);
    assert_halts(&mut w.i, &last, R02, what);
    halt_survives_reboot(&mut w.i, &last, what);
}

/// Unit `m4-s13-r-03` (line 1038; lines 721, 737, 750): an all-zero X25519
/// output drops and halts.
pub fn m4_s13_r_03() {
    for (k, zero) in m4as::zero_dh_points(&f0s::x0().0).into_iter().enumerate() {
        let what = format!("R-03 Wait c=0, point {k}");
        let mut w = warm();
        let (_, pos) = next_pos(&w.i);
        let frame = forge_rk(w.ck(0, Role::I), pos, zero, false, b"zero");
        assert_halts(&mut w.r, &frame, R03, &what);
        halt_survives_reboot(&mut w.r, &frame, &what);
        // Proposing/RX_P(c+1): the Wait row's guard at the proposer, whose x_1
        // the test reads to check its own premise.
        let what = format!("R-03 Proposing c=0 RX_P(1), point {k}");
        let (mut w, _, _) = accepted(false);
        let x1 = own_secret(&w.i);
        assert!(
            x25519::dh(&x1, &zero).is_err(),
            "{what}: premise: the point gives an all-zero output for x_1"
        );
        let frame = forge_rk(w.ck(1, Role::R), (0, 0), zero, false, b"zero");
        assert_halts(&mut w.i, &frame, R03, &what);
        halt_survives_reboot(&mut w.i, &frame, &what);
    }
}

/// Unit `m4-s13-r-04` (line 1039; line 741; R7-14; e10; M4a ruling 6): the
/// RNG test failed with a proposal due: DATA is sent, no proposal,
/// `Notice::ShowError(RatchetRngFailed)`, state unchanged apart from the DATA.
pub fn m4_s13_r_04() {
    for cadence in ["(a)", "(b)"] {
        let what = format!("R-04 cadence {cadence}");
        let mut w = warm();
        if cadence == "(b)" {
            push(&mut w.i, 1, m4as::marker32("braid key 0"), true);
            push(&mut w.r, 1, m4as::marker32("braid key 0"), false);
        } else {
            // Cadence (a): fill the epoch with DATA frames (one already sent).
            for k in 1..m4as::cadence_frames() {
                w.say(Role::I, format!("fill {k}").as_bytes(), &what);
            }
        }
        for source in ["a stuck source", "no source"] {
            let what = format!("{what}, {source}");
            let cold_bytes = w.i.records().1;
            let before = cold(&w.i);
            let others = decoded(&w.i).hot.others.len();
            let mut stuck = CheckedEntropy::new(m4as::Stuck);
            let result = if source == "no source" {
                send_with::<m4as::Stuck>(&mut w.i, b"plain", None)
            } else {
                send_with(&mut w.i, b"plain", Some(&mut stuck))
            };
            let released = must(result, &what);
            let frame = message(&released, "DATA", &what);
            assert_eq!(
                released.notices,
                vec![Notice::ShowError(ShowError::RatchetRngFailed)],
                "{what}: the R-04 notice (R7-14)"
            );
            assert_eq!(w.open(0, Role::I, &frame, &what).body, b"plain");
            assert!(
                w.i.records().1 == cold_bytes,
                "{what}: the cold record is unchanged"
            );
            assert_eq!(cold(&w.i), before, "{what}: no proposal stored");
            let st = decoded(&w.i);
            assert!(st.hot.proposed.is_none(), "{what}: no proposed chain");
            assert_eq!(st.hot.others.len(), others, "{what}: no ahead chain");
            let r_cold = w.r.records().1;
            deliver(&mut w.r, &released.frames, b"plain", &what);
            assert!(
                w.r.records().1 == r_cold,
                "{what}: R is unchanged by the DATA"
            );
        }
        // The proposal is still due: the next SEND with a passing RNG test is it.
        let released = must(send(&mut w.i, b"now"), &what);
        let frame = message(&released, "DATA_RK", &format!("{what}: the next SEND"));
        assert!(
            released.notices.is_empty(),
            "{what}: no notice with the proposal"
        );
        let m = w.open(0, Role::I, &frame, &what);
        assert_eq!(
            m.rk.map(|(_, a)| a),
            Some(cadence == "(b)"),
            "{what}: absorb"
        );
        assert_cold(
            &w.i,
            &Want {
                state: Some(RatchetState::Proposing),
                ..Want::default()
            },
            &what,
        );
    }
}

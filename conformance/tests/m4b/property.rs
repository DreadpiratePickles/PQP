//! M4b property, reboot and power-loss units (plan 2026-11-21, 4.3, "Rulings
//! Part 4 and Part 2" and "Additions of this plan"; rulings R7-07, B6, R5).
//!
//! Session level: two `Session`s from `establish_full` (`f0s::full_pair`),
//! real in-memory stores, power loss with `into_medium().reboot()`,
//! `Store::boot` and `Session::load`. Every key the tests use to read a frame
//! is derived here from the specification (§9.1 lines 706 to 718, §7.2,
//! §7.6 line 595, labels of §3), never taken from the code under test. A
//! proposal is triggered either by cadence (a) (the count read from line 725
//! by `m4as::cadence_frames`) or by cadence (b), with a confirmed key placed
//! on both sides through `test_push_queued_key` (R7-16). Seeded randomness is
//! the splitmix generator of `m3/liveness.rs` (`Walk`, copied below) and the
//! deterministic `f0s::Seq` entropy source.
//!
//! Every frame a call releases is forwarded in order (rule (d) hello, G8 boot
//! RESYNC at `load`, rule (b) at block starts: a send may release RESYNCs
//! before its message frame).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use cairn_core::codec::{decode_state, encode_state};
use cairn_core::session::{ChainRole, SessionState};
use cairn_core::{
    open_frame, AuditEvent, CoreError, Entry, FailureId, FrameType, Notice, Plain, RatchetState,
    Released, ResyncFields, Role, Session, ShowError, MESHTASTIC,
};
use cairn_primitives::hash::sha256;
use cairn_primitives::x25519;
use cairn_store::mem::MemOp;

use crate::f0s::{self, Events, Rng, Seq, St};
use crate::m4as;

// ---------------------------------------------------------------------------
// Seeded generator (a copy of `Walk` in `conformance/tests/m3/liveness.rs`).
// ---------------------------------------------------------------------------

/// A small deterministic generator (splitmix64); not a vector.
pub struct Walk(u64);

impl Walk {
    pub fn new(seed: u64) -> Self {
        Walk(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn chance(&mut self, per_mille: u64) -> bool {
        self.below(1000) < per_mille
    }
}

// ---------------------------------------------------------------------------
// Keys and frames, derived by the test (§9.1, §7.2, §7.6 line 595).
// ---------------------------------------------------------------------------

/// The chain key and resync key of one direction of one epoch, from `S_c`
/// (§9.1 lines 714 to 718: `CK_dir,c = Expand(S_c, "cairn/v1/chain/<dir>",
/// 32)`, `RSK_dir,c = Expand(S_c, "cairn/v1/resync/<dir>", 32)`).
#[derive(Clone, Copy, Debug)]
pub struct ChainKeys {
    pub epoch: u32,
    pub ck: [u8; 32],
    pub rsk: [u8; 32],
}

pub fn chain_keys(epoch: u32, s: &[u8; 32], dir: &str) -> ChainKeys {
    ChainKeys {
        epoch,
        ck: f0s::expand(s, &f0s::label(&format!("chain/{dir}"))),
        rsk: f0s::expand(s, &f0s::label(&format!("resync/{dir}"))),
    }
}

/// `RK_c = Expand(S_c, "cairn/v1/ratchet/root", 32)` (line 714).
pub fn rk_of(s: &[u8; 32]) -> [u8; 32] {
    f0s::expand(s, &f0s::label("ratchet/root"))
}

/// `resync_entry(j) = Expand(RSK, "cairn/v1/resync/msg" || u32(j), 48)`, line 595.
pub fn resync_entry_of(rsk: &[u8; 32], j: u32) -> [u8; 48] {
    let mut info = f0s::label("resync/msg");
    info.extend_from_slice(&j.to_be_bytes());
    f0s::expand(rsk, &info)
}

/// What a frame is, read with the test's own keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Msg {
        ty: FrameType,
        epoch: u32,
        j: u32,
        i: u8,
        plain: Vec<u8>,
    },
    Resync {
        epoch: u32,
        j: u32,
        fields: ResyncFields,
    },
}

fn tag_of_entry(entry: &[u8; 48]) -> [u8; 4] {
    let (at, len) = f0s::field_at("message entry", "tag");
    entry[at..at + len].try_into().unwrap()
}

fn frame_tag(frame: &[u8]) -> Option<[u8; 4]> {
    let (at, len) = f0s::field_at("message", "tag");
    frame.get(at..at + len).map(|t| t.try_into().unwrap())
}

/// Opens `frame` with the message entries of blocks `0..blocks` and the
/// resync entries of blocks `0..=blocks` of each chain in `chains` (§7.2:
/// `BK_0 = CK`, `BK_(j+1) = Expand(BK_j, "cairn/v1/chain/next", 32)`,
/// `entry(j, i) = Expand(BK_j, "cairn/v1/msg" || u8(i), 48)`).
pub fn open_with(chains: &[ChainKeys], frame: &[u8], blocks: u32) -> Option<Opened> {
    let tag = frame_tag(frame)?;
    let epb = f0s::entries_per_block() as u8;
    let next = f0s::label("chain/next");
    for c in chains {
        let mut bk = c.ck;
        for j in 0..blocks {
            for i in 0..epb {
                let mut info = f0s::label("msg");
                info.push(i);
                let entry: [u8; 48] = f0s::expand(&bk, &info);
                if tag_of_entry(&entry) != tag {
                    continue;
                }
                if let Ok((_, ty, plain)) = open_frame(&[&Entry::from_bytes(&entry, false)], frame)
                {
                    return Some(Opened::Msg {
                        ty,
                        epoch: c.epoch,
                        j,
                        i,
                        plain,
                    });
                }
            }
            bk = f0s::expand(&bk, &next);
        }
        for j in 0..=blocks {
            let entry = resync_entry_of(&c.rsk, j);
            if tag_of_entry(&entry) != tag {
                continue;
            }
            if let Ok((_, FrameType::Resync, plain)) =
                open_frame(&[&Entry::from_bytes(&entry, true)], frame)
            {
                if let Ok(Plain::Resync(fields)) = Plain::parse(FrameType::Resync, &plain) {
                    return Some(Opened::Resync {
                        epoch: c.epoch,
                        j,
                        fields,
                    });
                }
            }
        }
    }
    None
}

/// `ratchet_pk` and `absorb` of a DATA_RK plaintext (§7.1 "Frame: DATA_RK plaintext").
pub fn proposal_fields(plain: &[u8]) -> ([u8; 32], u8) {
    let (pk_at, pk_len) = f0s::field_at("DATA_RK plaintext", "ratchet_pk");
    let (ab_at, ab_len) = f0s::field_at("DATA_RK plaintext", "absorb");
    assert_eq!((pk_len, ab_len), (32, 1), "DATA_RK plaintext layout (§7.1)");
    (
        plain[pk_at..pk_at + pk_len].try_into().unwrap(),
        plain[ab_at],
    )
}

/// The epoch-0 chains of `dir`, from `S_0` (§9.1, "from any epoch secret S_c").
pub fn epoch0(dir: &str) -> ChainKeys {
    chain_keys(0, &f0s::S0, dir)
}

/// `S_1` from I's proposal `X_1` with absorb 0, computed on R's side with R's
/// `x_0` (§9.1 lines 704 to 711: `dh_1 = X25519(x_0, X_1)`, ctx `u32(1) ||
/// u64(0)`, components root and x25519).
pub fn s1_from(x1: &[u8; 32]) -> [u8; 32] {
    assert_eq!(
        m4as::TH,
        f0s::TH,
        "one pairing transcript hash in both fixtures"
    );
    assert_eq!(
        (m4as::fp(1), m4as::fp(2)),
        (f0s::fp(1), f0s::fp(2)),
        "one pair of fingerprints in both fixtures"
    );
    let (x0, x0_pub) = f0s::x0();
    let dh = x25519::dh(&x0, x1).expect("an honest X_1 gives a non-zero dh");
    m4as::own_step(&rk_of(&f0s::S0), dh.expose(), x1, &x0_pub, None, 1)
}

/// The type code of `name` (§7.1 "Frame types").
pub fn code(name: &str) -> u8 {
    f0s::type_code(name)
}

pub fn is_proposal(frame: &[u8]) -> bool {
    f0s::frame_type(frame) == code("DATA_RK")
}

// ---------------------------------------------------------------------------
// Nodes.
// ---------------------------------------------------------------------------

/// One node: its store, its session (index 0), its audit sink and its entropy
/// source (passed to every call that may draw: a proposal draws `x_(c+1)`).
pub struct Node {
    pub role: Role,
    pub store: St,
    pub s: Session,
    pub audit: Events,
    pub rng: Rng,
    pub ms: u64,
}

impl Node {
    pub fn name(&self) -> &'static str {
        match self.role {
            Role::I => "I",
            Role::R => "R",
        }
    }

    pub fn send(&mut self, body: &[u8]) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s.send_message::<_, Seq>(
            &mut self.store,
            body,
            self.ms,
            &mut audit,
            Some(&mut self.rng),
        )
    }

    pub fn recv(&mut self, frame: &[u8]) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s.on_frame::<_, Seq>(
            &mut self.store,
            frame,
            self.ms,
            &mut audit,
            Some(&mut self.rng),
        )
    }

    pub fn poll(&mut self) -> Result<Released, CoreError> {
        let mut audit = self.audit.clone();
        self.s
            .poll::<_, Seq>(&mut self.store, self.ms, &mut audit, Some(&mut self.rng))
    }

    /// A confirmed key placed in the absorb queue (R7-16 test hook).
    pub fn push_key(&mut self, epoch: u64, key: [u8; 32]) -> Result<(), CoreError> {
        self.s.test_push_queued_key::<_, Seq>(
            &mut self.store,
            epoch,
            key,
            true,
            Some(&mut self.rng),
        )
    }

    /// Power loss and boot (`into_medium`, `reboot`, `Store::boot`), then
    /// `Session::load`; returns what `load` released.
    pub fn power_loss(&mut self) -> Result<Released, CoreError> {
        let placeholder = f0s::new_store(&mut f0s::rng(0xdead));
        let store = std::mem::replace(&mut self.store, placeholder);
        self.store = f0s::reboot(store, &mut self.rng);
        let mut audit = self.audit.clone();
        let (s, released) =
            Session::load::<_, Seq>(&mut self.store, 0, MESHTASTIC, false, &mut audit, None)?;
        self.s = s;
        Ok(released)
    }

    /// The stored state, decoded with the version-2 codec.
    pub fn stored(&self) -> SessionState {
        let (hot, cold) = f0s::records(&self.store, 0);
        f0s::must(
            decode_state(&hot, &cold),
            "decode_state of the stored records",
        )
    }

    pub fn encoded(&self) -> (Vec<u8>, Vec<u8>) {
        f0s::encoded(&self.s)
    }

    pub fn mutations(&self) -> u64 {
        self.store.medium().mutations()
    }

    pub fn cs(&self) -> u32 {
        self.s.view().cs
    }
}

/// Two nodes from `establish_full`; [0] is I, [1] is R.
pub fn nodes() -> [Node; 2] {
    // R7-C8: the capability exchange completed at setup.
    let p = crate::limit::full_pair();
    [
        Node {
            role: Role::I,
            store: p.si,
            s: p.i,
            audit: Events::default(),
            rng: f0s::rng(1 << 64),
            ms: 0,
        },
        Node {
            role: Role::R,
            store: p.sr,
            s: p.r,
            audit: Events::default(),
            rng: f0s::rng(2 << 64),
            ms: 0,
        },
    ]
}

/// `Err(e)` panics naming `NotImplemented` for a skeleton body.
pub fn must<T>(result: Result<T, CoreError>, what: &str) -> T {
    f0s::must(result, what)
}

// ---------------------------------------------------------------------------
// Safety bookkeeping: entries, bodies.
// ---------------------------------------------------------------------------

/// Every committed seal, by entry digest (as `conformance/tests/f0/resync.rs`
/// `Seals` does). A seal is committed when its frame is released (commit
/// before release, 1.5): a `Sealed` event whose frame the call did not
/// release belongs to a failed commit and is not recorded.
#[derive(Default)]
pub struct Seals {
    by_entry: HashMap<[u8; 32], ([u8; 32], String)>,
    pub count: usize,
}

impl Seals {
    pub fn note(&mut self, events: Vec<AuditEvent>, released: &[Vec<u8>], when: &str) {
        let digests: HashSet<[u8; 32]> = released.iter().map(|f| sha256(&[f])).collect();
        let mut sealed_here = HashSet::new();
        for event in events {
            let AuditEvent::Sealed {
                entry_digest,
                frame_digest,
                counter,
                resync,
                epoch,
                ..
            } = event
            else {
                continue;
            };
            if !digests.contains(&frame_digest) {
                continue;
            }
            sealed_here.insert(frame_digest);
            self.count += 1;
            let here = format!("{when} (epoch {epoch}, counter {counter}, resync {resync})");
            match self.by_entry.get(&entry_digest) {
                Some((seen, first)) => assert_eq!(
                    *seen, frame_digest,
                    "R5: one entry sealed over two different plaintexts: first at {first}, again at {here}"
                ),
                None => {
                    self.by_entry.insert(entry_digest, (frame_digest, here));
                }
            }
        }
        // Every released message frame is reported sealed, so the check above
        // is not vacuous (a RESYNC retransmission is not a fresh seal).
        for f in released {
            if !f0s::is_resync(f) {
                assert!(
                    sealed_here.contains(&sha256(&[f])),
                    "{when}: a released message frame has no Sealed audit event"
                );
            }
        }
    }
}

/// Bodies each party sent (taken) and delivered: a delivered body was sent by
/// the peer and is delivered once.
#[derive(Default)]
pub struct Bodies {
    sent: [HashSet<Vec<u8>>; 2],
    delivered: [HashSet<Vec<u8>>; 2],
    pub count: usize,
}

impl Bodies {
    pub fn sent(&mut self, x: usize, body: &[u8]) {
        assert!(self.sent[x].insert(body.to_vec()), "test bodies are unique");
    }

    /// `y` delivered `released.deliver` (if any), a frame from `1 - y`.
    pub fn delivered(&mut self, y: usize, released: &Released, what: &str) {
        if let Some(body) = &released.deliver {
            let body = body.as_bytes().to_vec();
            assert!(
                self.sent[1 - y].contains(&body),
                "{what}: party {y} delivered a body the peer never sent"
            );
            assert!(
                self.delivered[y].insert(body),
                "{what}: party {y} delivered a body twice"
            );
            self.count += 1;
        }
    }
}

// ---------------------------------------------------------------------------
// Units 1 and 2: the seeded runs (R7-07).
// ---------------------------------------------------------------------------

/// Runs of the generator (plan 4.3: "over 1,000 seeded runs").
const RUNS: u64 = 1_000;
/// Moves per run.
const MOVES: u64 = 120;

/// The receive chains a stored state holds, as (role, epoch); the current
/// chain first.
#[derive(Clone, Debug)]
pub struct Held {
    pub chains: Vec<(&'static str, u32)>,
    /// Epochs of the stored skipped rows.
    pub skipped: Vec<u32>,
    pub cs: u32,
    pub ratchet: Option<RatchetState>,
}

pub fn held(state: &SessionState) -> Held {
    let mut chains = vec![("current", state.hot.recv.epoch())];
    for other in &state.hot.others {
        let role = match other.role {
            ChainRole::Retained => "retained",
            ChainRole::Ahead => "ahead",
        };
        chains.push((role, other.chain.epoch()));
    }
    let ratchet = state.cold.ratchet.as_ref();
    Held {
        chains,
        skipped: state
            .hot
            .skipped
            .tags()
            .iter()
            .map(|(_, e, _)| *e)
            .collect(),
        cs: ratchet.map_or(0, |r| r.cs),
        ratchet: ratchet.map(|r| r.state),
    }
}

/// What the runs reached (so that a generator or an implementation that never
/// steps cannot pass the units vacuously).
#[derive(Clone, Copy, Debug, Default)]
pub struct Coverage {
    pub states: u64,
    pub runs_cs_2: u64,
    pub runs_three_chains: u64,
    pub runs_retained: u64,
    pub runs_ahead: u64,
    pub runs_boot_proposing: u64,
    pub runs_both_ends: u64,
    pub max_cs: u32,
    pub bodies: u64,
    pub seals: u64,
}

/// Coverage floors. Not measured against an implementation (none exists at
/// oracle time); set by reasoning at about a tenth of what the move mix makes
/// likely (every run places up to two confirmed keys at a time, so the turn
/// holder proposes at its next send, cadence (b)). Stage D prints the reached
/// values; a floor that a correct implementation misses is an oracle defect
/// to report, never a reason to change the generator silently.
const FLOORS: Coverage = Coverage {
    states: 100_000,
    runs_cs_2: 200,
    runs_three_chains: 20,
    runs_retained: 100,
    runs_ahead: 200,
    runs_boot_proposing: 30,
    runs_both_ends: 10,
    max_cs: 4,
    bodies: 10_000,
    seals: 10_000,
};

fn assert_floors(c: &Coverage) {
    let checks: [(&str, u64, u64); 10] = [
        ("states checked", c.states, FLOORS.states),
        ("runs reaching cs 2", c.runs_cs_2, FLOORS.runs_cs_2),
        (
            "runs holding three receive chains",
            c.runs_three_chains,
            FLOORS.runs_three_chains,
        ),
        (
            "runs holding a retained chain",
            c.runs_retained,
            FLOORS.runs_retained,
        ),
        (
            "runs holding an ahead chain",
            c.runs_ahead,
            FLOORS.runs_ahead,
        ),
        (
            "runs rebooting a proposer",
            c.runs_boot_proposing,
            FLOORS.runs_boot_proposing,
        ),
        (
            "runs holding cs - 1 and cs + 1 at once",
            c.runs_both_ends,
            FLOORS.runs_both_ends,
        ),
        ("highest cs", u64::from(c.max_cs), u64::from(FLOORS.max_cs)),
        ("bodies delivered", c.bodies, FLOORS.bodies),
        ("committed seals", c.seals, FLOORS.seals),
    ];
    for (name, got, floor) in checks {
        assert!(
            got >= floor,
            "coverage floor: {name} {got} < {floor} ({c:?})"
        );
    }
}

/// The seeded runs shared by `m4-receive-chains-within-cs-minus-1-to-plus-1`
/// and `m4-at-most-three-receive-chains`. Moves: a send by either party, the
/// delivery of a frame in flight (oldest first or any, sometimes kept in
/// flight as a duplicate), the loss of a frame, a confirmed key placed on both
/// sides (cadence (b) at the turn holder's next send), a power loss and
/// reboot, a poll, and a flush of everything in flight. After every call the
/// stored state of the party called is handed to `check`. Honest traffic:
/// every send, poll, load and key placement succeeds, a frame is accepted or
/// finds no tag (M-03; M-04 for a tag collision), nothing halts, no entry seals
/// two plaintexts and no body is delivered twice.
pub fn seeded_runs(mut check: impl FnMut(&Held, &str)) -> Coverage {
    let mut cov = Coverage::default();
    let t = Instant::now();
    for run in 0..RUNS {
        let mut rnd = Walk::new(0x4D34_B000 + run);
        let mut n = nodes();
        let mut net: VecDeque<(usize, Vec<u8>)> = VecDeque::new();
        let mut seals = Seals::default();
        let mut bodies = Bodies::default();
        let mut next_key = 1u64;
        let mut seen = RunSeen::default();
        let mut sent = 0u64;
        for mv in 0..MOVES {
            for node in n.iter_mut() {
                // Two hours per move: every reply the limiter governs is granted.
                node.ms = (mv + 1) * 2 * 3_600_000;
            }
            let roll = rnd.below(100);
            let x = rnd.below(2) as usize;
            let what = format!("run {run}, move {mv}");
            if roll < 34 {
                sent += 1;
                let body = format!("{run}:{x}:{sent}").into_bytes();
                let got = must(n[x].send(&body), &format!("{what}: {} sends", n[x].name()));
                bodies.sent(x, &body);
                after_call(&mut n, x, got, &mut net, &mut seals, &mut bodies, &what);
                observe(&n[x], &mut check, &mut seen, &what);
            } else if roll < 64 {
                if net.is_empty() {
                    continue;
                }
                let k = if rnd.chance(600) {
                    0
                } else {
                    rnd.below(net.len() as u64) as usize
                };
                let (from, frame) = if rnd.chance(60) {
                    net[k].clone()
                } else {
                    net.remove(k).unwrap()
                };
                deliver(
                    &mut n,
                    from,
                    &frame,
                    &mut net,
                    &mut seals,
                    &mut bodies,
                    &what,
                );
                observe(&n[1 - from], &mut check, &mut seen, &what);
            } else if roll < 70 {
                if !net.is_empty() {
                    let k = rnd.below(net.len() as u64) as usize;
                    net.remove(k);
                }
            } else if roll < 78 {
                let room = n.iter().all(|node| node.s.view().queue_len < 2);
                if room {
                    let key = sha256(&[
                        b"m4b queued key",
                        &run.to_be_bytes(),
                        &next_key.to_be_bytes(),
                    ]);
                    for node in n.iter_mut() {
                        must(
                            node.push_key(next_key, key),
                            &format!("{what}: key placed at {}", node.name()),
                        );
                    }
                    next_key += 1;
                    for node in &n {
                        observe(node, &mut check, &mut seen, &what);
                    }
                }
            } else if roll < 83 {
                if n[x].s.view().ratchet == Some(RatchetState::Proposing) {
                    seen.boot_proposing = true;
                }
                let got = must(n[x].power_loss(), &format!("{what}: load {}", n[x].name()));
                after_call(&mut n, x, got, &mut net, &mut seals, &mut bodies, &what);
                observe(&n[x], &mut check, &mut seen, &what);
            } else if roll < 87 {
                let got = must(n[x].poll(), &format!("{what}: poll {}", n[x].name()));
                after_call(&mut n, x, got, &mut net, &mut seals, &mut bodies, &what);
                observe(&n[x], &mut check, &mut seen, &what);
            } else {
                let mut budget = 200;
                while let Some((from, frame)) = net.pop_front() {
                    budget -= 1;
                    if budget == 0 {
                        break;
                    }
                    deliver(
                        &mut n,
                        from,
                        &frame,
                        &mut net,
                        &mut seals,
                        &mut bodies,
                        &what,
                    );
                    observe(&n[1 - from], &mut check, &mut seen, &what);
                }
            }
        }
        cov.states += seen.states;
        cov.runs_cs_2 += u64::from(seen.max_cs >= 2);
        cov.runs_three_chains += u64::from(seen.three);
        cov.runs_retained += u64::from(seen.retained);
        cov.runs_ahead += u64::from(seen.ahead);
        cov.runs_boot_proposing += u64::from(seen.boot_proposing);
        cov.runs_both_ends += u64::from(seen.both_ends);
        cov.max_cs = cov.max_cs.max(seen.max_cs);
        cov.bodies += bodies.count as u64;
        cov.seals += seals.count as u64;
    }
    println!(
        "seeded runs: {RUNS} runs of {MOVES} moves: {cov:?}, {:?}",
        t.elapsed()
    );
    cov
}

#[derive(Default)]
struct RunSeen {
    states: u64,
    max_cs: u32,
    three: bool,
    retained: bool,
    ahead: bool,
    boot_proposing: bool,
    both_ends: bool,
}

/// The stored state of `node` after a call: not halted, `view()` and the
/// record agree on cs, then the unit's check.
fn observe(node: &Node, check: &mut impl FnMut(&Held, &str), seen: &mut RunSeen, what: &str) {
    let view = node.s.view();
    assert!(
        !view.halted,
        "{what}: {} halted on honest traffic",
        node.name()
    );
    let h = held(&node.stored());
    assert_eq!(
        h.cs,
        view.cs,
        "{what}: {}: view().cs and the stored cs",
        node.name()
    );
    assert_eq!(
        h.ratchet,
        view.ratchet,
        "{what}: {}: view().ratchet and the stored state",
        node.name()
    );
    check(
        &h,
        &format!("{what}, {} (cs {}, {:?})", node.name(), h.cs, h.chains),
    );
    seen.states += 1;
    seen.max_cs = seen.max_cs.max(h.cs);
    seen.three |= h.chains.len() == 3;
    seen.retained |= h.chains.iter().any(|(r, _)| *r == "retained");
    seen.ahead |= h.chains.iter().any(|(r, _)| *r == "ahead");
    seen.both_ends |= h.cs > 0
        && h.chains.iter().any(|(_, e)| *e + 1 == h.cs)
        && h.chains.iter().any(|(_, e)| *e == h.cs + 1);
}

/// Book-keeping of a call's result at `x`: its frames go on the air, its
/// committed seals and its delivery are recorded.
fn after_call(
    n: &mut [Node; 2],
    x: usize,
    got: Released,
    net: &mut VecDeque<(usize, Vec<u8>)>,
    seals: &mut Seals,
    bodies: &mut Bodies,
    what: &str,
) {
    seals.note(n[x].audit.take(), &got.frames, what);
    bodies.delivered(x, &got, what);
    for f in got.frames {
        net.push_back((x, f));
    }
}

/// Delivery of `frame` from `from` to its peer. Honest traffic: accepted, or
/// no tag (M-03, an entry consumed or never held), or a tag collision (M-04).
fn deliver(
    n: &mut [Node; 2],
    from: usize,
    frame: &[u8],
    net: &mut VecDeque<(usize, Vec<u8>)>,
    seals: &mut Seals,
    bodies: &mut Bodies,
    what: &str,
) {
    let y = 1 - from;
    match n[y].recv(frame) {
        Ok(got) => after_call(n, y, got, net, seals, bodies, what),
        Err(CoreError::Reject(FailureId::M03 | FailureId::M04)) => {
            let _ = n[y].audit.take();
        }
        Err(e) => panic!(
            "{what}: {} refused an honest frame (type {:#04x}): {e:?}",
            n[y].name(),
            f0s::frame_type(frame)
        ),
    }
}

/// Unit `m4-receive-chains-within-cs-minus-1-to-plus-1` (plan 4.3 line 1143;
/// R7-07 items 1, 2 and 4; §9.2 lines 731, 757; §7.5 line 590): over 1,000
/// seeded runs of random sends, proposals, acceptances, losses and reboots,
/// every receive epoch held in the stored state, and the epoch of every stored
/// skipped row, is within cs - 1 to cs + 1; the held epochs are distinct; the
/// retained chain (at most one) is one below the current chain; every ahead
/// chain is above it; no skipped row is held for an epoch whose chain is not
/// held. The same runs are honest traffic: no halt, no entry sealed twice, no
/// body delivered twice.
pub fn m4_receive_chains_within_cs_minus_1_to_plus_1() {
    let cov = seeded_runs(|h, what| {
        let lo = h.cs.saturating_sub(1);
        let hi = h.cs.checked_add(1);
        for (role, e) in &h.chains {
            assert!(
                *e >= lo && hi.is_none_or(|hi| *e <= hi),
                "R7-07: {what}: the {role} receive chain of epoch {e} is outside cs - 1 to cs + 1"
            );
        }
        let mut epochs: Vec<u32> = h.chains.iter().map(|(_, e)| *e).collect();
        epochs.sort_unstable();
        epochs.dedup();
        assert_eq!(
            epochs.len(),
            h.chains.len(),
            "R7-07: {what}: two receive chains of one epoch"
        );
        let current = h.chains[0].1;
        let retained: Vec<u32> = h
            .chains
            .iter()
            .filter(|(r, _)| *r == "retained")
            .map(|(_, e)| *e)
            .collect();
        assert!(
            retained.len() <= 1,
            "R7-07 item 1: {what}: two retained chains"
        );
        for e in &retained {
            assert_eq!(
                *e + 1,
                current,
                "R7-07 item 1: {what}: the retained chain is not just below the current one"
            );
        }
        for (role, e) in &h.chains {
            if *role == "ahead" {
                assert!(
                    *e > current,
                    "R7-07 item 1: {what}: an ahead chain at or below the current one"
                );
            }
        }
        for e in &h.skipped {
            assert!(
                epochs.contains(e),
                "R7-07 item 4: {what}: a skipped row of epoch {e}, whose chain is not held"
            );
        }
    });
    assert_floors(&cov);
}

/// Unit `m4-at-most-three-receive-chains` (plan 4.3 line 1144; R7-07
/// "Consequences"; §8 line 687; §7.4 line 581): the runs of
/// `m4-receive-chains-within-cs-minus-1-to-plus-1` never hold more than three
/// receive chains (current plus at most two others) in the stored state.
pub fn m4_at_most_three_receive_chains() {
    let cov = seeded_runs(|h, what| {
        assert!(
            h.chains.len() <= 3,
            "R7-07, line 687: {what}: {} receive chains held",
            h.chains.len()
        );
    });
    assert_floors(&cov);
}

// ---------------------------------------------------------------------------
// Exchanges for the scripted units.
// ---------------------------------------------------------------------------

/// Deliver `q` and every frame the deliveries release, in order, at most
/// `limit` deliveries. A message frame must open; a RESYNC may find no tag
/// (one the peer can no longer open delivers nothing either way).
pub fn exchange(
    n: &mut [Node; 2],
    mut q: VecDeque<(usize, Vec<u8>)>,
    seals: &mut Seals,
    bodies: &mut Bodies,
    what: &str,
) {
    let mut budget = 500;
    while let Some((from, frame)) = q.pop_front() {
        budget -= 1;
        assert!(budget > 0, "{what}: reply storm");
        let y = 1 - from;
        match n[y].recv(&frame) {
            Ok(got) => {
                seals.note(n[y].audit.take(), &got.frames, what);
                bodies.delivered(y, &got, what);
                q.extend(got.frames.into_iter().map(|f| (y, f)));
            }
            Err(CoreError::Reject(FailureId::M03)) if f0s::is_resync(&frame) => {
                let _ = n[y].audit.take();
            }
            Err(e) => panic!(
                "{what}: {} refused frame type {:#04x}: {e:?}",
                n[y].name(),
                f0s::frame_type(&frame)
            ),
        }
    }
}

/// One send of `body` by `x`, recorded, every frame delivered (and the replies).
/// Returns the frames of the send.
pub fn talk(
    n: &mut [Node; 2],
    x: usize,
    body: &[u8],
    seals: &mut Seals,
    bodies: &mut Bodies,
    what: &str,
) -> Vec<Vec<u8>> {
    let got = must(n[x].send(body), &format!("{what}: {} sends", n[x].name()));
    let frames = f0s::message_frames(&got);
    seals.note(n[x].audit.take(), &frames, what);
    bodies.sent(x, body);
    let before = bodies.count;
    exchange(
        n,
        frames.iter().cloned().map(|f| (x, f)).collect(),
        seals,
        bodies,
        what,
    );
    assert_eq!(bodies.count, before + 1, "{what}: the body is delivered");
    frames
}

/// I's sends, each delivered, until one is the proposal (cadence (a), line
/// 725). Returns the frames of the proposal send, not delivered.
pub fn to_first_proposal(
    n: &mut [Node; 2],
    seals: &mut Seals,
    bodies: &mut Bodies,
) -> Vec<Vec<u8>> {
    let bound = u32::from(m4as::cadence_frames()) + 8;
    for k in 0..bound {
        let body = format!("before the proposal {k}").into_bytes();
        let got = must(n[0].send(&body), "I sends before the proposal");
        let frames = f0s::message_frames(&got);
        seals.note(n[0].audit.take(), &frames, "I sends before the proposal");
        bodies.sent(0, &body);
        if is_proposal(frames.last().unwrap()) {
            return frames;
        }
        exchange(
            n,
            frames.into_iter().map(|f| (0, f)).collect(),
            seals,
            bodies,
            "before the proposal",
        );
    }
    panic!("cadence (a): no DATA_RK within {bound} sends of I");
}

/// The proposal's `X` and absorb, read with I's epoch-0 chain.
pub fn read_proposal(frame: &[u8], what: &str) -> ([u8; 32], u8) {
    match open_with(&[epoch0("i2r")], frame, 4) {
        Some(Opened::Msg {
            ty: FrameType::DataRk,
            epoch: 0,
            plain,
            ..
        }) => proposal_fields(&plain),
        other => panic!("{what}: I's proposal is not a DATA_RK under epoch 0: {other:?}"),
    }
}

/// The epoch the message frame `frame` of direction `dir` is sealed under,
/// among `chains`.
pub fn message_epoch(chains: &[ChainKeys], frame: &[u8], what: &str) -> (FrameType, u32) {
    match open_with(chains, frame, 4) {
        Some(Opened::Msg { ty, epoch, .. }) => (ty, epoch),
        other => panic!("{what}: not a message frame under the test's keys: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Unit 3: commit before release of the proposal (B6).
// ---------------------------------------------------------------------------

/// How the proposal is made due.
#[derive(Clone, Copy, Debug)]
enum Due {
    /// Cadence (a): 32 DATA frames first, absorb 0.
    Frames,
    /// Cadence (b): a confirmed key placed on both sides, absorb 1.
    Key,
}

/// Two fresh nodes brought to "I's next send is the proposal". Returns the
/// nodes and the number of sends before the proposal.
fn ready(due: Due, seals: &mut Seals, bodies: &mut Bodies) -> [Node; 2] {
    let mut n = nodes();
    talk(&mut n, 0, b"first", seals, bodies, "hello exchange");
    match due {
        Due::Key => {
            let key = sha256(&[b"m4b proposal key"]);
            for node in n.iter_mut() {
                must(node.push_key(1, key), "key placed");
            }
        }
        Due::Frames => {
            let cadence = u32::from(m4as::cadence_frames());
            // "first" was frame 1 of the epoch.
            for k in 1..cadence {
                talk(
                    &mut n,
                    0,
                    format!("data {k}").as_bytes(),
                    seals,
                    bodies,
                    "cadence",
                );
            }
        }
    }
    n
}

/// Unit `m4-proposal-released-only-after-commit` (plan 4.3 line 1171; plan
/// 1.5 commit then release; B6; §9.2 line 742 "commit; send DATA_RK"; §9.1
/// line 727): for a proposal made due by cadence (a) and by cadence (b), with
/// `fail_at` on each mutation of the proposal send (plain and torn): the call
/// fails and releases no frame; `encode_state()` is unchanged by the call and
/// still holds `RK_0` (derived by the test); a second call on the stopped
/// store hands out no frame of the failed call; after a power loss the stored
/// state is the state before the proposal or the state after it, both cases
/// occur; after it, `x_1` is stored (Proposing, the public key of the
/// reference proposal) and the next SEND repeats the same DATA_RK (same
/// `X_1`, same absorb); in both cases the peer accepts the next proposal and
/// the two parties exchange under epoch 1. No frame sealed in a failed call
/// is ever released later.
pub fn m4_proposal_released_only_after_commit() {
    let rk0 = rk_of(&f0s::S0);
    for due in [Due::Frames, Due::Key] {
        // Reference run.
        let (before_ref, after_ref, x_ref, absorb_ref, count) = {
            let mut seals = Seals::default();
            let mut bodies = Bodies::default();
            let mut n = ready(due, &mut seals, &mut bodies);
            let before = n[0].encoded();
            assert!(
                f0s::contains(&before.1, &rk0),
                "{due:?}: the premise: RK_0 is in I's cold record before the proposal"
            );
            let m0 = n[0].mutations();
            let got = must(
                n[0].send(b"the proposal"),
                &format!("{due:?}: reference proposal"),
            );
            let count = n[0].mutations() - m0;
            let frames = f0s::message_frames(&got);
            let last = frames.last().unwrap();
            assert!(
                is_proposal(last),
                "{due:?}: the send after the cadence is the proposal"
            );
            let (x, absorb) = read_proposal(last, &format!("{due:?}"));
            let want_absorb = u8::from(matches!(due, Due::Key));
            assert_eq!(absorb, want_absorb, "{due:?}: the proposal's absorb byte");
            assert!(count > 0, "{due:?}: the proposal commits");
            (before, n[0].encoded(), x, absorb, count)
        };
        let mut outcomes = [0u32; 2];
        for k in 0..count {
            for torn in [false, true] {
                let what = format!("{due:?}, mutation {k} of {count}, torn {torn}");
                let mut seals = Seals::default();
                let mut bodies = Bodies::default();
                let mut n = ready(due, &mut seals, &mut bodies);
                assert_eq!(
                    n[0].encoded(),
                    before_ref,
                    "{what}: the run is deterministic (same state as the reference)"
                );
                let m0 = n[0].mutations();
                n[0].store.medium_mut().fail_at(m0 + k, torn);
                let result = n[0].send(b"the proposal");
                let failed: Vec<[u8; 32]> = n[0]
                    .audit
                    .take()
                    .into_iter()
                    .filter_map(|e| match e {
                        AuditEvent::Sealed { frame_digest, .. } => Some(frame_digest),
                        _ => None,
                    })
                    .collect();
                match result {
                    Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                    Err(_) => {}
                    Ok(r) => panic!("{what}: a failed commit released {r:?}"),
                }
                let now = n[0].encoded();
                assert!(
                    now == before_ref,
                    "{what}: encode_state() changed by the failed call"
                );
                assert!(
                    f0s::contains(&now.1, &rk0),
                    "{what}: RK_0 still held in RAM"
                );
                // The store is stopped until a boot: nothing sealed in the failed
                // call comes out of a second call.
                if let Ok(r) = n[0].send(b"on the stopped store") {
                    for f in &r.frames {
                        assert!(
                            !failed.contains(&sha256(&[f])),
                            "{what}: a frame of the failed call handed out later"
                        );
                    }
                }
                let _ = n[0].audit.take();
                // Power loss: the stored state is before or after (B6).
                let placeholder = f0s::new_store(&mut f0s::rng(0xdead));
                let store = std::mem::replace(&mut n[0].store, placeholder);
                n[0].store = f0s::reboot(store, &mut n[0].rng);
                let stored = n[0].stored();
                let (hot, cold) = must(encode_state(&stored), "encode_state of the stored state");
                let stored_bytes = (hot.to_vec(), cold.to_vec());
                let after = if stored_bytes == before_ref {
                    false
                } else if stored_bytes == after_ref {
                    true
                } else {
                    panic!("{what}: after the power loss the store holds neither the state before the proposal nor the state after it (B6)");
                };
                outcomes[usize::from(after)] += 1;
                if after {
                    let r = stored.cold.ratchet.as_ref().expect("a ratchet");
                    assert_eq!(r.state, RatchetState::Proposing, "{what}: Proposing stored");
                    let own = r.own.as_ref().expect("x_1 stored");
                    assert_eq!(
                        own.public, x_ref,
                        "{what}: the stored x_1 is the proposal's"
                    );
                    assert_eq!(
                        x25519::public_key(&own.x),
                        x_ref,
                        "{what}: the stored secret is x_1"
                    );
                }
                let mut audit = n[0].audit.clone();
                let (s, boot) = must(
                    Session::load::<_, Seq>(
                        &mut n[0].store,
                        0,
                        MESHTASTIC,
                        false,
                        &mut audit,
                        None,
                    ),
                    &format!("{what}: load"),
                );
                n[0].s = s;
                seals.note(n[0].audit.take(), &boot.frames, &what);
                for f in &boot.frames {
                    assert!(
                        !failed.contains(&sha256(&[f])),
                        "{what}: load released a frame of the failed call"
                    );
                }
                exchange(
                    &mut n,
                    boot.frames.into_iter().map(|f| (0, f)).collect(),
                    &mut seals,
                    &mut bodies,
                    &format!("{what}: boot frames"),
                );
                // The next SEND.
                let got = must(
                    n[0].send(b"after the power loss"),
                    &format!("{what}: next send"),
                );
                let frames = f0s::message_frames(&got);
                seals.note(n[0].audit.take(), &frames, &what);
                bodies.sent(0, b"after the power loss");
                for f in &frames {
                    assert!(
                        !failed.contains(&sha256(&[f])),
                        "{what}: a frame of the failed call released later"
                    );
                }
                let last = frames.last().unwrap();
                assert!(is_proposal(last), "{what}: the next send is a DATA_RK");
                let (x, absorb) = read_proposal(last, &what);
                if after {
                    assert_eq!(
                        (x, absorb),
                        (x_ref, absorb_ref),
                        "{what}: the next SEND repeats the same proposal (B6, line 727)"
                    );
                }
                exchange(
                    &mut n,
                    frames.into_iter().map(|f| (0, f)).collect(),
                    &mut seals,
                    &mut bodies,
                    &what,
                );
                assert_eq!(
                    (n[1].cs(), n[1].s.view().ratchet),
                    (1, Some(RatchetState::Turn)),
                    "{what}: R accepted the proposal"
                );
                talk(
                    &mut n,
                    1,
                    b"R under epoch 1",
                    &mut seals,
                    &mut bodies,
                    &what,
                );
                assert_eq!(
                    n[0].cs(),
                    1,
                    "{what}: I switched on R's frame under epoch 1"
                );
                talk(
                    &mut n,
                    0,
                    b"I under epoch 1",
                    &mut seals,
                    &mut bodies,
                    &what,
                );
            }
        }
        println!(
            "{due:?}: {count} mutations; outcomes before {} after {}",
            outcomes[0], outcomes[1]
        );
        assert!(
            outcomes[0] > 0 && outcomes[1] > 0,
            "{due:?}: both B6 outcomes are reached (before {}, after {})",
            outcomes[0],
            outcomes[1]
        );
    }
}

// ---------------------------------------------------------------------------
// Unit 4: a reboot after a step (e3, e3b).
// ---------------------------------------------------------------------------

/// Exchange `rounds` bodies each way and check that each message frame is
/// sealed under epoch 1 with the test's own keys.
fn exchange_under_1(
    n: &mut [Node; 2],
    s1: &[u8; 32],
    rounds: usize,
    seals: &mut Seals,
    bodies: &mut Bodies,
    what: &str,
) {
    let dirs = ["i2r", "r2i"];
    for k in 0..rounds {
        for x in [1usize, 0] {
            let body = format!("{what} {k} from {x}").into_bytes();
            let frames = talk(n, x, &body, seals, bodies, what);
            let chains = [chain_keys(1, s1, dirs[x]), chain_keys(0, &f0s::S0, dirs[x])];
            let (ty, epoch) = message_epoch(&chains, frames.last().unwrap(), what);
            assert_eq!(
                (ty, epoch),
                (FrameType::Data, 1),
                "{what}: {} sends DATA under epoch 1",
                n[x].name()
            );
            assert_eq!(n[x].cs(), 1, "{what}: cs");
        }
    }
}

/// Power loss of `x`; the frames `load` releases are delivered.
fn reboot(n: &mut [Node; 2], x: usize, seals: &mut Seals, bodies: &mut Bodies, what: &str) {
    let before = n[x].s.view();
    let boot = must(n[x].power_loss(), &format!("{what}: load"));
    seals.note(n[x].audit.take(), &boot.frames, what);
    assert_eq!(
        boot.deliver.as_ref().map(|b| b.len()),
        None,
        "{what}: load delivers nothing"
    );
    let after = n[x].s.view();
    assert_eq!(
        (after.cs, after.ratchet, after.halted),
        (before.cs, before.ratchet, false),
        "{what}: the reboot keeps cs and the ratchet state"
    );
    exchange(
        n,
        boot.frames.into_iter().map(|f| (x, f)).collect(),
        seals,
        bodies,
        what,
    );
}

/// Unit `m4-reboot-after-step-keeps-session` (plan 4.3 line 1177; e3, e3b of
/// `stages/03_verify/output/experiments/m4_review.rs`, M4-F2; §8 line 625;
/// §9.2 lines 737, 742, 749): (e3) R reboots after accepting I's proposal,
/// then R's frames are DATA under epoch 1 that I reads (I switches, cs 1)
/// and I's frames under epoch 1 are read by R; (e3b) I reboots after
/// proposing: (i) R accepts the original DATA_RK and I, rebooted, reads R's
/// epoch-1 frame; (ii) the DATA_RK is lost and I's first send after the
/// reboot repeats the same proposal, which R accepts; (iii) both reboot
/// after the step. In each case several frames are exchanged each way under
/// epoch 1, whose keys the test derives from `X_1` and R's `x_0`.
pub fn m4_reboot_after_step_keeps_session() {
    // e3: the acceptor reboots after accepting.
    {
        let what = "e3";
        let mut seals = Seals::default();
        let mut bodies = Bodies::default();
        let mut n = nodes();
        let p1 = to_first_proposal(&mut n, &mut seals, &mut bodies);
        let (x1, absorb) = read_proposal(p1.last().unwrap(), what);
        assert_eq!(absorb, 0, "{what}: an empty queue gives absorb 0");
        let s1 = s1_from(&x1);
        exchange(
            &mut n,
            p1.into_iter().map(|f| (0, f)).collect(),
            &mut seals,
            &mut bodies,
            what,
        );
        assert_eq!(
            (n[1].cs(), n[1].s.view().ratchet),
            (1, Some(RatchetState::Turn)),
            "{what}: R accepted"
        );
        reboot(
            &mut n,
            1,
            &mut seals,
            &mut bodies,
            "e3: R reboots after accepting",
        );
        exchange_under_1(
            &mut n,
            &s1,
            3,
            &mut seals,
            &mut bodies,
            "e3 after R's reboot",
        );
        assert_eq!(
            n[0].s.view().ratchet,
            Some(RatchetState::Wait),
            "{what}: I in Wait"
        );
        reboot(&mut n, 0, &mut seals, &mut bodies, "e3: I reboots");
        reboot(&mut n, 1, &mut seals, &mut bodies, "e3: R reboots again");
        exchange_under_1(
            &mut n,
            &s1,
            2,
            &mut seals,
            &mut bodies,
            "e3 after both reboot",
        );
    }
    // e3b (i): the proposer reboots; the peer accepts the original DATA_RK.
    // (ii): the DATA_RK is lost; the repeat after the reboot is the same.
    for lost in [false, true] {
        let what = if lost { "e3b (ii)" } else { "e3b (i)" };
        let mut seals = Seals::default();
        let mut bodies = Bodies::default();
        let mut n = nodes();
        let p1 = to_first_proposal(&mut n, &mut seals, &mut bodies);
        let (x1, absorb) = read_proposal(p1.last().unwrap(), what);
        let s1 = s1_from(&x1);
        assert_eq!(
            n[0].s.view().ratchet,
            Some(RatchetState::Proposing),
            "{what}"
        );
        reboot(
            &mut n,
            0,
            &mut seals,
            &mut bodies,
            &format!("{what}: I reboots after proposing"),
        );
        let frames = if lost {
            let body = b"the repeat after the reboot";
            let got = must(n[0].send(body), &format!("{what}: I sends again"));
            let frames = f0s::message_frames(&got);
            seals.note(n[0].audit.take(), &frames, what);
            bodies.sent(0, body);
            let last = frames.last().unwrap();
            assert!(is_proposal(last), "{what}: the repeat is a DATA_RK");
            assert_eq!(
                read_proposal(last, what),
                (x1, absorb),
                "{what}: the repeat carries the same X_1 and absorb (B6, line 727)"
            );
            frames
        } else {
            p1
        };
        exchange(
            &mut n,
            frames.into_iter().map(|f| (0, f)).collect(),
            &mut seals,
            &mut bodies,
            what,
        );
        assert_eq!(n[1].cs(), 1, "{what}: R accepted the proposal");
        exchange_under_1(&mut n, &s1, 3, &mut seals, &mut bodies, what);
    }
    // (iii): both reboot after the step, then traffic under epoch 1.
    {
        let what = "e3b (iii)";
        let mut seals = Seals::default();
        let mut bodies = Bodies::default();
        let mut n = nodes();
        let p1 = to_first_proposal(&mut n, &mut seals, &mut bodies);
        let (x1, _) = read_proposal(p1.last().unwrap(), what);
        let s1 = s1_from(&x1);
        exchange(
            &mut n,
            p1.into_iter().map(|f| (0, f)).collect(),
            &mut seals,
            &mut bodies,
            what,
        );
        reboot(&mut n, 0, &mut seals, &mut bodies, "e3b (iii): I reboots");
        reboot(&mut n, 1, &mut seals, &mut bodies, "e3b (iii): R reboots");
        exchange_under_1(&mut n, &s1, 3, &mut seals, &mut bodies, what);
    }
}

// ---------------------------------------------------------------------------
// Unit 5: a power loss at every medium mutation.
// ---------------------------------------------------------------------------

/// The scripted conversation of `m4-power-loss-at-every-mutation`, run with at
/// most one injected power loss: party `armed.0`'s medium fails at mutation
/// `armed.1` (plain or torn) counted from the start of the script. After the
/// failing call the party loses power and boots; the operation is then
/// repeated as its holder would (a send whose call failed released nothing and
/// is offered again; a frame whose receipt failed is delivered again; a key
/// whose placement did not land is placed again).
///
/// Erratum of 2026-11-24 (decisions.md). Every body a party takes is
/// delivered, with one exception the specification makes unavoidable: the
/// receipt commit failed at §8 commit step 4 (the key destruction, after the
/// new hot record landed). That commit is not complete (R7-23 (b)), so nothing
/// is delivered (line 579, R9); the boot loads the new record (line 678),
/// where the entry is erased, so the frame delivered again is M-03; and no §8
/// record holds an undelivered body (line 687). M2 (line 613) asks for at most
/// one delivery. `lost` holds such a body's receiver.
struct Script {
    n: [Node; 2],
    seals: Seals,
    bodies: Bodies,
    /// (party, absolute mutation index at which its medium fails).
    armed: Option<(usize, u64)>,
    fired: bool,
    sent: u64,
    label: String,
    /// The last failed receipt stopped at step 4 of its one commit.
    at_step_4: bool,
    /// Receivers of the bodies lost to a receipt that failed at step 4.
    lost: Vec<usize>,
    /// (party, mutation index) of the key destruction of each receipt commit
    /// that delivered a body with no power loss.
    destructions: Vec<(usize, u64)>,
}

/// The hot record of session 0: `record_id` 2s + 1 (§8 "Records", line 624).
const HOT_ID: u16 = 1;

/// Whether `op` is the complete write of the session's hot record (step 3).
fn hot_landed(op: &MemOp) -> bool {
    matches!(
        op,
        MemOp::WriteRecord {
            record_id: HOT_ID,
            complete: true,
            ..
        }
    )
}

/// Whether a failed call that logged `ops` stopped at step 4 of its first
/// commit: the hot record landed, once, and after it nothing completed (at
/// most the key destruction, torn).
fn stopped_at_step_4(ops: &[MemOp]) -> bool {
    match ops.iter().position(hot_landed) {
        Some(at) => match &ops[at + 1..] {
            [] => true,
            [op] => matches!(
                op,
                MemOp::DestroyKeySlot {
                    complete: false,
                    ..
                }
            ),
            _ => false,
        },
        None => false,
    }
}

impl Script {
    fn new(armed: Option<(usize, u64, bool)>, label: String) -> Self {
        let mut n = nodes();
        let mut target = None;
        if let Some((x, k, torn)) = armed {
            let m0 = n[x].mutations();
            n[x].store.medium_mut().fail_at(m0 + k, torn);
            target = Some((x, m0 + k));
        }
        Script {
            n,
            seals: Seals::default(),
            bodies: Bodies::default(),
            armed: target,
            fired: false,
            sent: 0,
            label,
            at_step_4: false,
            lost: Vec::new(),
            destructions: Vec::new(),
        }
    }

    /// Whether `x`'s medium has failed: the failing mutation was tried. The
    /// medium counts it, plain or torn, so the counter is then past its index;
    /// a counter equal to the index means that every mutation before it
    /// succeeded and the failing one is still to come.
    fn dead(&self, x: usize) -> bool {
        matches!(self.armed, Some((y, at)) if y == x && !self.fired && self.n[x].mutations() > at)
    }

    /// The key destruction (step 4) of the first commit of a call of `y` that
    /// began at mutation `from` and log length `log`, with no fault.
    fn note_destruction(&mut self, y: usize, from: u64, log: usize) {
        let ops = &self.n[y].store.medium().op_log()[log..];
        assert_eq!(
            ops.len() as u64,
            self.n[y].mutations() - from,
            "one log entry per mutation"
        );
        let at = ops
            .iter()
            .position(hot_landed)
            .expect("a delivered body was committed first (line 579)")
            + 1;
        assert!(
            matches!(
                ops.get(at),
                Some(MemOp::DestroyKeySlot { complete: true, .. })
            ),
            "§8 commit step 4 follows step 3: {:?}",
            ops.get(at)
        );
        self.destructions.push((y, from + at as u64));
    }

    /// The power loss of `x` and its boot; `load`'s frames are delivered.
    fn lose_power(&mut self, x: usize) {
        self.fired = true;
        let what = format!(
            "{}: load after the power loss of {}",
            self.label,
            self.n[x].name()
        );
        let boot = must(self.n[x].power_loss(), &what);
        self.seals.note(self.n[x].audit.take(), &boot.frames, &what);
        assert!(boot.deliver.is_none(), "{what}: load delivers nothing");
        assert!(!self.n[x].s.view().halted, "{what}: not halted");
        self.deliver(boot.frames.into_iter().map(|f| (x, f)).collect());
    }

    fn deliver(&mut self, q: Vec<(usize, Vec<u8>)>) {
        let mut q: VecDeque<(usize, Vec<u8>, bool)> =
            q.into_iter().map(|(x, f)| (x, f, false)).collect();
        let mut budget = 2_000;
        while let Some((from, frame, again)) = q.pop_front() {
            budget -= 1;
            assert!(budget > 0, "{}: reply storm", self.label);
            let y = 1 - from;
            let what = format!(
                "{}: {} receives type {:#04x}",
                self.label,
                self.n[y].name(),
                f0s::frame_type(&frame)
            );
            let from_mutation = self.n[y].mutations();
            let log = self.n[y].store.medium().op_log().len();
            let result = self.n[y].recv(&frame);
            let dead = self.dead(y);
            match result {
                Ok(got) => {
                    if self.armed.is_none() && got.deliver.is_some() {
                        self.note_destruction(y, from_mutation, log);
                    }
                    self.seals.note(self.n[y].audit.take(), &got.frames, &what);
                    self.bodies.delivered(y, &got, &what);
                    if !dead {
                        assert!(
                            !got.notices
                                .contains(&Notice::ShowError(ShowError::CommitFailed)),
                            "{what}: a commit failed with no power loss"
                        );
                    }
                    q.extend(got.frames.into_iter().map(|f| (y, f, false)));
                }
                Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                Err(_) if dead => {
                    let _ = self.n[y].audit.take();
                    self.at_step_4 = stopped_at_step_4(&self.n[y].store.medium().op_log()[log..]);
                    self.lose_power(y);
                    // The carrier delivers the frame again.
                    q.push_front((from, frame, true));
                    continue;
                }
                Err(CoreError::Reject(FailureId::M03)) if again || f0s::is_resync(&frame) => {
                    let _ = self.n[y].audit.take();
                    if again && !f0s::is_resync(&frame) {
                        assert!(
                            self.at_step_4,
                            "{what}: M-03 after a receipt whose commit did not fail at \
                             its key destruction: the body is lost"
                        );
                        self.lost.push(y);
                    }
                }
                Err(e) => panic!("{what}: {e:?}"),
            }
            if dead {
                self.lose_power(y);
            }
        }
    }

    /// `x` sends a new body (offered again after a failed call); its frames
    /// are delivered, and the body with them unless its receipt failed at step
    /// 4 (see `Script`). Returns the frames of the send that was taken.
    fn send(&mut self, x: usize) -> Vec<Vec<u8>> {
        self.sent += 1;
        let body = format!("{} body {}", self.n[x].name(), self.sent).into_bytes();
        for _attempt in 0..2 {
            let what = format!("{}: {} sends {}", self.label, self.n[x].name(), self.sent);
            let result = self.n[x].send(&body);
            let dead = self.dead(x);
            match result {
                Ok(got) => {
                    let frames = f0s::message_frames(&got);
                    self.seals.note(self.n[x].audit.take(), &frames, &what);
                    self.bodies.sent(x, &body);
                    if dead {
                        self.lose_power(x);
                    }
                    let lost = self.lost.len();
                    self.deliver(frames.iter().cloned().map(|f| (x, f)).collect());
                    let excused = self.lost[lost..].contains(&(1 - x));
                    assert_eq!(
                        self.bodies.delivered[1 - x].contains(&body),
                        !excused,
                        "{what}: the body is delivered, unless its receipt failed at the \
                         key destruction (then it must not be)"
                    );
                    return frames;
                }
                Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
                Err(_) if dead => {
                    let _ = self.n[x].audit.take();
                    self.lose_power(x);
                }
                Err(e) => panic!("{what}: {e:?}"),
            }
        }
        panic!("{}: a send failed twice", self.label);
    }

    /// The same confirmed key placed on both sides (R7-16), placed again where
    /// a power loss stopped it before it landed.
    fn place_key(&mut self) {
        let key = sha256(&[b"m4b power-loss key"]);
        for x in 0..2 {
            for _attempt in 0..2 {
                if self.n[x].s.view().queue_len == 1 {
                    break;
                }
                let result = self.n[x].push_key(1, key);
                let dead = self.dead(x);
                match result {
                    Ok(()) if !dead => break,
                    Ok(()) => self.lose_power(x),
                    Err(CoreError::NotImplemented) => panic!("NotImplemented"),
                    Err(_) if dead => self.lose_power(x),
                    Err(e) => panic!("{}: key placement: {e:?}", self.label),
                }
            }
            assert_eq!(
                self.n[x].s.view().queue_len,
                1,
                "{}: the key is placed at {}",
                self.label,
                self.n[x].name()
            );
        }
    }

    /// The conversation: a hello, then three steps (epoch 0 to 1 by I with
    /// cadence (a), 1 to 2 by R with cadence (a), 2 to 3 by I with cadence
    /// (b), absorbing the placed key), each answered under the new epoch, then
    /// one body each way.
    fn run(&mut self) {
        let cadence = u64::from(m4as::cadence_frames());
        self.send(0);
        for step in 0u32..3 {
            let holder = if step % 2 == 0 { 0 } else { 1 };
            let peer = 1 - holder;
            if step == 2 {
                self.place_key();
            }
            let mut proposed = false;
            for _ in 0..cadence + 8 {
                let frames = self.send(holder);
                proposed |= is_proposal(frames.last().unwrap());
                if self.n[peer].cs() == step + 1 {
                    break;
                }
            }
            assert!(proposed, "{}: step {step}: no proposal", self.label);
            assert_eq!(
                self.n[peer].cs(),
                step + 1,
                "{}: step {step} accepted",
                self.label
            );
            for _ in 0..4 {
                self.send(peer);
                if self.n[holder].cs() == step + 1 {
                    break;
                }
            }
            assert_eq!(
                self.n[holder].cs(),
                step + 1,
                "{}: step {step}: the proposer switched",
                self.label
            );
        }
        for x in [0, 1] {
            let before = (self.bodies.count, self.lost.len());
            self.send(x);
            let lost = self.lost.len() - before.1;
            assert_eq!(
                self.bodies.count + lost,
                before.0 + 1,
                "{}: a last body from {x} is delivered, or lost with its receipt's commit",
                self.label
            );
        }
        for node in &self.n {
            let view = node.s.view();
            assert!(!view.halted, "{}: {} halted", self.label, node.name());
            assert_eq!(
                view.queue_len,
                0,
                "{}: the key was absorbed at {}",
                self.label,
                node.name()
            );
        }
        assert_eq!(
            (self.n[0].cs(), self.n[1].cs()),
            (3, 3),
            "{}: both parties reach the same cs",
            self.label
        );
    }
}

/// Unit `m4-power-loss-at-every-mutation` (plan 4.3 line 1178; plan 1.5;
/// §8 commit steps; R5; B6; R7-16): a scripted conversation with three steps,
/// the third absorbing a key placed with `test_push_queued_key`, survives a
/// power loss at every medium mutation of either party (plain and torn):
/// after the boot the conversation goes on, no committed `Sealed` audit event
/// pairs one entry digest with two frame digests (no entry reused, as
/// `conformance/tests/f0/resync.rs` `Seals` checks), no body is delivered
/// twice or without having been sent, nothing halts, and both parties reach
/// cs 3. A body is lost exactly in the runs whose power loss is the key
/// destruction (§8 commit step 4) of that body's receipt commit, as the
/// fault-free conversation placed it (erratum of 2026-11-24, see `Script`):
/// in no other run, and never more than one.
pub fn m4_power_loss_at_every_mutation() {
    let t = Instant::now();
    let mut reference = Script::new(None, "reference".into());
    let m0 = [reference.n[0].mutations(), reference.n[1].mutations()];
    reference.run();
    let total = [
        reference.n[0].mutations() - m0[0],
        reference.n[1].mutations() - m0[1],
    ];
    println!(
        "reference conversation: mutations I {} R {}",
        total[0], total[1]
    );
    assert!(reference.lost.is_empty(), "no power loss, no body lost");
    assert_eq!(
        reference.destructions.len(),
        reference.bodies.count,
        "one receipt commit per body"
    );
    let destructions: HashSet<(usize, u64)> = reference
        .destructions
        .iter()
        .map(|&(x, at)| (x, at - m0[x]))
        .collect();
    // The last body to each party: the last receipt of that party.
    let last: HashSet<(usize, u64)> = (0..2)
        .map(|x| {
            let at = destructions.iter().filter(|d| d.0 == x).map(|d| d.1).max();
            (x, at.expect("each party received a body"))
        })
        .collect();
    let mut lost_runs = 0usize;
    let mut lost_last_runs = 0usize;
    let mut runs = 0u64;
    for x in 0..2 {
        for k in 0..total[x] {
            for torn in [false, true] {
                let label = format!("power loss at {} mutation {k} (torn {torn})", ["I", "R"][x]);
                let mut s = Script::new(Some((x, k, torn)), label.clone());
                s.run();
                assert!(s.fired, "{label}: the power loss happened");
                let expected = if destructions.contains(&(x, k)) {
                    vec![x]
                } else {
                    Vec::new()
                };
                assert_eq!(
                    s.lost, expected,
                    "{label}: a body is lost exactly when the power loss is the key \
                     destruction of its receipt commit"
                );
                lost_runs += s.lost.len();
                lost_last_runs += usize::from(!s.lost.is_empty() && last.contains(&(x, k)));
                runs += 1;
            }
        }
    }
    assert_eq!(
        lost_runs,
        2 * destructions.len(),
        "one run plain and one torn per receipt commit of a body"
    );
    assert_eq!(
        lost_last_runs, 4,
        "the last body to each party, plain and torn"
    );
    println!(
        "power loss: {runs} runs, {lost_runs} lost a body at its receipt's key \
         destruction ({lost_last_runs} of them a last body), {:?}",
        t.elapsed()
    );
}

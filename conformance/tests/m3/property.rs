//! M3 property units (plan 2026-11-21, 4.2 "Liveness and properties").
//! Sessions come from `support::pair()` (legacy `establish`, epoch 0, no
//! ratchet); capped states are reached by state surgery through the codec
//! and a reboot (`support::boot_at`), not by 7,680 sends. Party 0 is I, 1 is R.

use std::collections::{HashMap, HashSet, VecDeque};

use cairn_core::{AuditEvent, CoreError, Released, Role, Session, MESHTASTIC};
use cairn_sim::{Channel, ChannelConfig, LossModel, BURSTY_20, BURSTY_40};
use cairn_store::Store;

use crate::liveness::Walk;
use crate::support::*;

fn side(p: &mut Pair, x: usize) -> &mut Side {
    if x == 0 {
        &mut p.i
    } else {
        &mut p.r
    }
}

fn dir(x: usize) -> &'static str {
    dir_of(if x == 0 { Role::I } else { Role::R })
}

/// Two hours per step: every reply the limiter governs is granted.
fn ms(step: u64) -> u64 {
    (step + 1) * 2 * HOUR_S * 1000
}

/// A call's frames, or nothing for a refusal; `NotImplemented` panics.
fn frames_of(result: Result<Released, CoreError>, what: &str) -> Vec<Vec<u8>> {
    match result {
        Ok(r) => r.frames,
        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
        Err(_) => Vec::new(),
    }
}

/// Every frame the parties release, keyed by the entry that sealed it
/// (sender, kind, block, index): two different byte strings under one key are
/// one entry sealing two plaintexts (R5, §7.6 line 600, I3).
#[derive(Default)]
struct Entries {
    sealed: HashMap<(usize, bool, u32, u8), Vec<u8>>,
}

impl Entries {
    fn note(&mut self, from: usize, frame: &[u8], what: &str) {
        let key = match seen(dir(from), frame) {
            Seen::Resync { j, f } => {
                assert_eq!(
                    f.block, j,
                    "{what}: RESYNC plaintext block equals its entry's"
                );
                (from, true, j, 0)
            }
            Seen::Message { j, i, .. } => (from, false, j, i),
            Seen::Unknown => panic!("{what}: party {from} released a frame no entry opens"),
        };
        match self.sealed.get(&key) {
            Some(old) => assert_eq!(
                old.as_slice(),
                frame,
                "{what}: entry {key:?} sealed two different plaintexts"
            ),
            None => {
                self.sealed.insert(key, frame.to_vec());
            }
        }
    }
}

/// Deliver each queued frame to the other party and keep delivering what
/// that releases, at most `limit` deliveries. Returns every frame released.
fn exchange(p: &mut Pair, mut q: VecDeque<(usize, Vec<u8>)>, step: &mut u64, limit: usize) {
    let mut n = 0;
    while let Some((from, frame)) = q.pop_front() {
        n += 1;
        assert!(n <= limit, "more than {limit} deliveries: a reply storm");
        *step += 1;
        let to = 1 - from;
        let got = side(p, to).recv_at(&frame, ms(*step));
        for f in frames_of(got, "on_frame") {
            q.push_back((to, f));
        }
    }
}

/// `m3-both-capped-many-boots-then-contact-recovers` (R7-02, the reviewer's
/// counter-execution as a test that must pass; walked execution W3): both
/// parties capped at A + 240 with the link cut, 16 boots each, then contact:
/// both are released (`view().capped` false) and a message goes each way.
/// While capped and booting, no fresh RESYNC is sealed and the stored
/// announced block and lease do not move (G7 item 3, G8).
pub fn m3_both_capped_many_boots_then_contact_recovers() {
    let mut p = pair();
    let cap = cap();
    let mut latest = [Vec::new(), Vec::new()];
    for x in 0..2 {
        // Booted with lease A + 240: capped, no capped announcement, so the
        // load seals the flagged RESYNC(A + 240) (G7 item 1, which discharges rule (a)).
        let got = must(boot_at(side(&mut p, x), cap, 0), "boot at the cap");
        assert_eq!(
            got.frames.len(),
            1,
            "party {x}: one RESYNC at the capped boot"
        );
        let (j, f) = as_resync(dir(x), &got.frames[0], "capped boot");
        assert_eq!(
            (j, f.ack_block, f.capped),
            (cap, 0, true),
            "party {x}: RESYNC(240), flagged"
        );
        latest[x] = got.frames[0].clone();
    }
    for boot in 0..16 {
        for x in 0..2 {
            let s = side(&mut p, x);
            let got = must(s.reboot(), "a capped boot");
            for f in &got.frames {
                assert_eq!(
                    f, &latest[x],
                    "boot {boot}, party {x}: only F, byte-identical"
                );
            }
            let st = s.stored();
            assert_eq!(
                st.hot.send_resync.announced, cap,
                "boot {boot}: a unchanged"
            );
            assert_eq!(
                st.hot.send.send_lease(),
                cap + 1,
                "boot {boot}: lease unchanged"
            );
            assert!(s.s.view().capped, "boot {boot}, party {x}: still capped");
        }
    }
    let mut step = 0;
    let q: VecDeque<(usize, Vec<u8>)> = (0..2).map(|x| (x, latest[x].clone())).collect();
    exchange(&mut p, q, &mut step, 200);
    for round in 0..4 {
        let mut q = VecDeque::new();
        for x in 0..2 {
            if side(&mut p, x).s.view().capped {
                step += 1;
                let got = side(&mut p, x).poll_at(ms(step));
                for f in frames_of(got, "poll") {
                    q.push_back((x, f));
                }
            }
        }
        if q.is_empty() {
            break;
        }
        assert!(
            round < 3,
            "still capped after three rounds of retransmission"
        );
        exchange(&mut p, q, &mut step, 200);
    }
    for x in 0..2 {
        assert!(!side(&mut p, x).s.view().capped, "party {x} is released");
    }
    for x in 0..2 {
        let body = format!("after contact {x}").into_bytes();
        step += 1;
        let got = must(
            side(&mut p, x).send_at(&body, ms(step)),
            "send after release",
        );
        let mut delivered = false;
        for f in got.frames {
            step += 1;
            let r = side(&mut p, 1 - x).recv_at(&f, ms(step));
            if let Ok(r) = r {
                if r.deliver.as_ref().map(|b| b.as_bytes().to_vec()) == Some(body.clone()) {
                    delivered = true;
                }
            }
        }
        assert!(delivered, "party {x}'s message after contact is delivered");
    }
}

/// `m3-one-way-link-spends-at-most-rule-c-and-f` (walked execution W2;
/// R7-02 "Against the reviewer's replacement", point 2; G7): only Y's frames
/// reach X. X, capped with its rule (e) RESYNC(240) lost, seals a fresh
/// RESYNC only under rule (c) (Y's boot RESYNC moves X's b 236 blocks past
/// X's last report) and rule (f) with news (Y's own flagged RESYNC(240)); Y's
/// rule (b) RESYNCs make rule (g) fire at X, which only retransmits F. Every
/// other frame X releases is its latest F, byte-identical; X seals no message
/// frame; all of Y's user frames up to Y's cap are delivered.
pub fn m3_one_way_link_spends_at_most_rule_c_and_f() {
    let mut p = pair();
    let (cap, top) = (cap(), headroom_top());
    let (x, y) = (0usize, 1usize);
    let fx = must(boot_at(side(&mut p, x), cap, 0), "X boots capped");
    assert_eq!(fx.frames.len(), 1, "X's rule (e) RESYNC at load");
    let mut f_latest = fx.frames[0].clone();
    let mut fresh = vec![as_resync(dir(x), &f_latest, "X rule (e)")];
    let mut seen_x: HashSet<Vec<u8>> = HashSet::from([f_latest.clone()]);
    let start = cap - 4;
    let fy = must(boot_at(side(&mut p, y), start, 0), "Y boots at 236");
    let mut step = 0u64;
    let mut delivered = 0usize;
    let mut sent = 0usize;
    // Deliver one Y frame to X; check what X releases. Returns the fresh ones.
    let mut to_x = |p: &mut Pair, frame: &[u8], step: &mut u64, delivered: &mut usize| {
        *step += 1;
        let got = must(side(p, x).recv_at(frame, ms(*step)), "X on_frame");
        if got.deliver.is_some() {
            *delivered += 1;
        }
        let mut new = Vec::new();
        for f in got.frames {
            match seen(dir(x), &f) {
                Seen::Resync { j, f: fields } => {
                    if seen_x.insert(f.clone()) {
                        new.push((j, fields));
                        f_latest = f.clone();
                    } else {
                        assert_eq!(f, f_latest, "X retransmits only its latest F");
                    }
                }
                other => panic!("X, capped, released {other:?}"),
            }
        }
        assert!(
            side(p, x).s.view().capped,
            "X stays capped: none of its frames arrive"
        );
        new
    };
    // Y's boot RESYNC(236): X's b moves to 236 >= L (0) + 64: rule (c).
    let new = to_x(&mut p, &fy.frames[0], &mut step, &mut delivered);
    assert_eq!(new.len(), 1, "rule (c): one fresh RESYNC");
    fresh.extend(new);
    // Y sends until it is capped; each block start with nothing heard has a
    // rule (b) RESYNC, which fires rule (g) at X.
    loop {
        step += 1;
        sent += 1;
        let body = format!("y{sent}").into_bytes();
        match side(&mut p, y).send_at(&body, ms(step)) {
            Ok(r) => {
                for f in r.frames {
                    let new = to_x(&mut p, &f, &mut step, &mut delivered);
                    assert!(
                        new.is_empty(),
                        "no fresh RESYNC of X for Y's block-start frames: {new:?}"
                    );
                }
            }
            Err(CoreError::Capped) => {
                sent -= 1;
                break;
            }
            Err(e) => panic!("Y's send: {e:?}"),
        }
        assert!(sent < 4 * 33 + 8, "Y reaches its cap after four blocks");
    }
    // Y's rule (e) RESYNC(240), flagged: rule (f) at X, with news.
    step += 1;
    let ey = must(side(&mut p, y).poll_at(ms(step)), "Y's poll at its cap");
    assert_eq!(ey.frames.len(), 1, "Y's rule (e) RESYNC");
    let new = to_x(&mut p, &ey.frames[0], &mut step, &mut delivered);
    assert_eq!(new.len(), 1, "rule (f) with news: one fresh RESYNC");
    fresh.extend(new);
    // Y retransmits; X reopens the kept entry and replies with F (no news).
    for _ in 0..10 {
        step += 1;
        let again = must(side(&mut p, y).poll_at(ms(step)), "Y retransmits");
        for f in again.frames {
            let new = to_x(&mut p, &f, &mut step, &mut delivered);
            assert!(new.is_empty(), "no fresh RESYNC without news: {new:?}");
        }
    }
    let blocks: Vec<(u32, u32, bool)> = fresh
        .iter()
        .map(|(j, f)| (*j, f.ack_block, f.capped))
        .collect();
    assert_eq!(
        blocks,
        vec![
            (cap, 0, true),
            (cap + 1, start, true),
            (cap + 2, cap - 1, true)
        ],
        "X's fresh RESYNCs: rule (e), rule (c), rule (f) with news; Y's RESYNC(240) \
         is j' = b + 1, so X's b stays 239 (line 605; M3 erratum of 2026-11-23)"
    );
    let st = side(&mut p, x).stored();
    assert_eq!(
        st.hot.send_resync.announced,
        cap + 2,
        "a: three headroom blocks at most"
    );
    assert!(st.hot.send_resync.announced <= top, "within A + 255");
    assert_eq!(
        delivered, sent,
        "every user frame of Y is delivered (line 607 claim 2)"
    );
}

/// One random session action of `m3-resync-entry-single-use`.
#[derive(Clone, Copy, Debug)]
enum Act {
    Send(usize),
    Fill(usize),
    Deliver,
    Reboot(usize),
    Poll(usize),
    PowerLoss(usize, u64, bool),
}

/// Power returns, the store boots and the session loads; a pending fault at
/// absolute mutation `arm` is re-armed after the boot commit.
fn power_cycle(s: &mut Side, arm: Option<u64>) -> Result<Released, CoreError> {
    let placeholder = new_store(&mut rng(0xdead));
    let store = std::mem::replace(&mut s.store, placeholder);
    let medium = store.into_medium().reboot();
    s.store = Store::boot(medium, &mut s.rng).unwrap().0;
    if let Some(n) = arm {
        if s.store.medium().mutations() <= n {
            s.store.medium_mut().fail_at(n, false);
        }
    }
    let mut audit = s.audit.clone();
    let (session, released) =
        Session::load::<_, Seq>(&mut s.store, 0, MESHTASTIC, false, &mut audit, None)?;
    s.s = session;
    Ok(released)
}

/// Reboot until `load` succeeds (a power loss during `load` reboots again).
fn reboot_until_loaded(s: &mut Side, what: &str) -> Vec<Vec<u8>> {
    for _ in 0..4 {
        match power_cycle(s, None) {
            Ok(r) => return r.frames,
            Err(CoreError::NotImplemented) => panic!("{what}: load NotImplemented"),
            Err(_) => continue,
        }
    }
    panic!("{what}: load fails after four reboots");
}

/// Every committed seal of either party, read from the `Sealed` audit events
/// (the core emits one per fresh seal, after its commit): by party and entry
/// digest, the frame digest sealed. The property of F0's
/// `f0-resync-entry-never-seals-two-plaintexts` (Stage E review of PR #28):
/// no entry seals two different plaintexts, also for seals whose frame was
/// never released or seen by the test.
#[derive(Default)]
struct Seals(HashMap<(usize, [u8; 32]), ([u8; 32], String)>);

impl Seals {
    fn take(&mut self, p: &mut Pair, when: &str) {
        for x in 0..2 {
            for event in side(p, x).audit.take() {
                if let AuditEvent::Sealed {
                    entry_digest,
                    frame_digest,
                    resync,
                    ..
                } = event
                {
                    let here = format!("{when} (party {x}, resync {resync})");
                    match self.0.get(&(x, entry_digest)) {
                        Some((seen, first)) => assert_eq!(
                            *seen, frame_digest,
                            "one entry sealed over two different plaintexts: first at {first}, again at {here}"
                        ),
                        None => {
                            self.0.insert((x, entry_digest), (frame_digest, here));
                        }
                    }
                }
            }
        }
    }
}

/// Deliver `frames` from `from` to the other party, noting every frame either
/// party releases (`limit` deliveries at most).
fn deliver_all(
    p: &mut Pair,
    from: usize,
    frames: Vec<Vec<u8>>,
    entries: &mut Entries,
    step: &mut u64,
    what: &str,
) {
    let mut q: VecDeque<(usize, Vec<u8>)> = VecDeque::new();
    for f in frames {
        entries.note(from, &f, what);
        q.push_back((from, f));
    }
    let mut n = 0;
    while let Some((from, frame)) = q.pop_front() {
        n += 1;
        assert!(n <= 400, "{what}: a reply storm");
        *step += 1;
        let to = 1 - from;
        for f in frames_of(side(p, to).recv_at(&frame, ms(*step)), what) {
            entries.note(to, &f, what);
            q.push_back((to, f));
        }
    }
}

/// The review's sequence of F0's `f0-resync-entry-never-seals-two-plaintexts`
/// over M3's paths: I's hello by `poll`; a reboot (boot RESYNC at
/// `send_lease`, G8); 40 of R's frames received; a second reboot; then rounds
/// in which I receives 0, 40, 1, 31, 32, 64, 0 and 40 of R's frames, polls,
/// sends one message and reboots. Every frame released is checked by
/// `Entries`, and every committed seal by `Seals`.
fn review_sequence_m3() {
    let what = "review sequence";
    let mut p = pair();
    let mut entries = Entries::default();
    let mut seals = Seals::default();
    let mut step = 0u64;
    let hello = frames_of(p.i.poll_at(ms(step)), what);
    assert!(!hello.is_empty(), "{what}: I's hello (rule (d))");
    for f in &hello {
        entries.note(0, f, what);
    }
    seals.take(&mut p, "the hello");
    let boot = reboot_until_loaded(&mut p.i, what);
    for f in &boot {
        entries.note(0, f, what);
    }
    seals.take(&mut p, "the first reboot");
    for round in 0..9usize {
        let n = [40usize, 0, 40, 1, 31, 32, 64, 0, 40][round];
        let when = format!("{what}, round {round}");
        for k in 0..n {
            step += 1;
            let body = format!("{when} r{k}").into_bytes();
            let got = frames_of(p.r.send_at(&body, ms(step)), &when);
            deliver_all(&mut p, 1, got, &mut entries, &mut step, &when);
        }
        seals.take(&mut p, &format!("{when}, R's frames"));
        if round > 0 {
            step += 1;
            let polled = frames_of(p.i.poll_at(ms(step)), &when);
            deliver_all(&mut p, 0, polled, &mut entries, &mut step, &when);
            step += 1;
            let sent = frames_of(p.i.send_at(when.as_bytes(), ms(step)), &when);
            assert!(!sent.is_empty(), "{when}: I sends");
            deliver_all(&mut p, 0, sent, &mut entries, &mut step, &when);
            seals.take(&mut p, &format!("{when}, I's frames"));
        }
        let boot = reboot_until_loaded(&mut p.i, &when);
        for f in &boot {
            entries.note(0, f, &when);
        }
        seals.take(&mut p, &format!("{when}, reboot"));
    }
}

/// `m3-resync-entry-single-use` (R7-01, G3, I3; reviewer's experiment c1 and
/// e14): over 1,000 seeded runs with loss, reordering, reboots and power loss
/// at random medium mutations (`MemMedium::fail_at`, torn and not), no
/// resync entry of either direction and no message entry seals two different
/// plaintexts. Half of the runs start from both parties booted two blocks
/// below the cap, so capped announcements and replies are sealed too. The
/// check reads both the frames released (`Entries`) and every committed seal
/// from the `Sealed` audit events (`Seals`), and first runs the Stage E
/// review's reboot sequence of F0's `f0-resync-entry-never-seals-two-plaintexts`
/// over M3's paths (the M3 successor of that unit's property).
pub fn m3_resync_entry_single_use() {
    review_sequence_m3();
    let mut rnd = Walk::new(0xC1);
    for run in 0..1_000u64 {
        let what = format!("run {run}");
        let mut p = pair();
        let mut entries = Entries::default();
        let mut seals = Seals::default();
        let mut air: Vec<(usize, Vec<u8>)> = Vec::new();
        let mut step = 0u64;
        if run % 2 == 1 {
            for x in 0..2 {
                let got = must(boot_at(side(&mut p, x), cap() - 2, 0), "boot_at");
                for f in got.frames {
                    entries.note(x, &f, &what);
                    air.push((x, f));
                }
            }
        }
        for _ in 0..16 {
            let r = rnd.below(100);
            let x = rnd.below(2) as usize;
            let act = match r {
                0..=24 => Act::Send(x),
                25..=31 => Act::Fill(x),
                32..=69 => Act::Deliver,
                70..=79 => Act::Reboot(x),
                80..=89 => Act::Poll(x),
                _ => Act::PowerLoss(x, rnd.below(6), rnd.chance(500)),
            };
            step += 1;
            let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
            match act {
                Act::Send(x) => {
                    let body = format!("{run}.{step}").into_bytes();
                    let got = side(&mut p, x).send_at(&body, ms(step));
                    out.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                }
                Act::Fill(x) => {
                    for n in 0..entries_per_block() {
                        let body = format!("{run}.{step}.{n}").into_bytes();
                        let got = side(&mut p, x).send_at(&body, ms(step));
                        out.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                    }
                }
                Act::Deliver => {
                    if !air.is_empty() {
                        // Reordering: any frame on the air; loss: some never are.
                        let k = rnd.below(air.len() as u64) as usize;
                        let (from, f) = air[k].clone();
                        let got = side(&mut p, 1 - from).recv_at(&f, ms(step));
                        out.extend(frames_of(got, &what).into_iter().map(|f| (1 - from, f)));
                    }
                }
                Act::Reboot(x) => {
                    let got = reboot_until_loaded(side(&mut p, x), &what);
                    out.extend(got.into_iter().map(|f| (x, f)));
                }
                Act::Poll(x) => {
                    let got = side(&mut p, x).poll_at(ms(step));
                    out.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                }
                Act::PowerLoss(x, k, torn) => {
                    let s = side(&mut p, x);
                    let at = s.mutations() + k;
                    s.store.medium_mut().fail_at(at, torn);
                    let body = format!("{run}.{step}.lost").into_bytes();
                    let got = s.send_at(&body, ms(step));
                    out.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                    let got = reboot_until_loaded(side(&mut p, x), &what);
                    out.extend(got.into_iter().map(|f| (x, f)));
                }
            }
            for (from, f) in out {
                entries.note(from, &f, &format!("{what}, {act:?}"));
                if !air.iter().any(|(_, g)| *g == f) {
                    air.push((from, f));
                }
            }
            seals.take(&mut p, &format!("{what}, step {step}, {act:?}"));
        }
    }
}

/// One direction of `m3-claim-1-assertion`.
fn channel(loss: LossModel, seed: u64) -> Channel {
    // Test choices, not specification values: reordering of up to 4 frames
    // and 5 % duplicates on top of the loss model.
    Channel::new(ChannelConfig {
        loss,
        seed,
        max_reorder: 4,
        duplicate_ppm: 50_000,
        radio: None,
    })
}

/// `m3-claim-1-assertion` (§7.6 line 607 claim (1), I1, I2; R7-02): under
/// `cairn-sim` loss (independent 30 %, bursty 20 % and 40 %, with reordering
/// and duplicates), at the real constants, every RESYNC a sender seals lies
/// inside the receiver's window when it is sealed (above max(b, r), at most
/// b + 256) and at most A + 255; and A is never larger than the peer's b.
/// Both parties start booted 4 blocks below the cap, so capped periods occur.
pub fn m3_claim_1_assertion() {
    let (top, window) = (headroom_top(), window());
    let models = [
        LossModel::Independent { loss_ppm: 300_000 },
        BURSTY_20,
        BURSTY_40,
    ];
    for (mi, loss) in models.iter().enumerate() {
        for seed in 0..2u64 {
            let what = format!("loss model {mi}, seed {seed}");
            let mut p = pair();
            let mut chans = [channel(*loss, seed * 2 + 1), channel(*loss, seed * 2 + 2)];
            let mut rnd = Walk::new(seed ^ 0xC1A1 ^ mi as u64);
            let mut seen_bytes: HashSet<Vec<u8>> = HashSet::new();
            let mut step = 0u64;
            let mut emitted: Vec<(usize, Vec<u8>)> = Vec::new();
            for x in 0..2 {
                let got = must(boot_at(side(&mut p, x), cap() - 4, 0), "boot_at");
                emitted.extend(got.frames.into_iter().map(|f| (x, f)));
            }
            for _ in 0..600 {
                // Check and transmit what was released since the last step.
                for (x, f) in emitted.drain(..) {
                    if seen_bytes.insert(f.clone()) {
                        if let Seen::Resync { j, .. } = seen(dir(x), &f) {
                            let me = side(&mut p, x).stored();
                            let peer = side(&mut p, 1 - x).stored();
                            let a_big = me.hot.send_resync.acked;
                            let (b, r) =
                                (peer.hot.recv.current_block(), peer.hot.recv_resync.opened);
                            assert!(
                                j <= a_big + top,
                                "{what}: RESYNC({j}) above A ({a_big}) + 255"
                            );
                            assert!(
                                j > b.max(r) && j <= b + window,
                                "{what}: RESYNC({j}) outside the peer's window (b {b}, r {r})"
                            );
                        }
                    }
                    chans[x].send(f);
                }
                for x in 0..2 {
                    let me = side(&mut p, x).stored().hot.send_resync.acked;
                    let b = side(&mut p, 1 - x).stored().hot.recv.current_block();
                    assert!(me <= b, "{what}: I1, A {me} above the peer's b {b}");
                }
                step += 1;
                let x = rnd.below(2) as usize;
                let r = rnd.below(100);
                if r < 45 {
                    let body = format!("{step}").into_bytes();
                    match side(&mut p, x).send_at(&body, ms(step)) {
                        Ok(rel) => emitted.extend(rel.frames.into_iter().map(|f| (x, f))),
                        Err(CoreError::Capped) => {
                            let got = side(&mut p, x).poll_at(ms(step));
                            emitted.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                        }
                        Err(e) => panic!("{what}: send {e:?}"),
                    }
                } else if r < 55 {
                    let got = side(&mut p, x).poll_at(ms(step));
                    emitted.extend(frames_of(got, &what).into_iter().map(|f| (x, f)));
                } else if r < 58 {
                    let got = must(side(&mut p, x).reboot(), "reboot");
                    emitted.extend(got.frames.into_iter().map(|f| (x, f)));
                } else {
                    // Deliver what the channel toward x releases, up to 3 frames.
                    for _ in 0..3 {
                        let Some(f) = chans[1 - x].deliver() else {
                            break;
                        };
                        let got = side(&mut p, x).recv_at(&f, ms(step));
                        emitted.extend(frames_of(got, &what).into_iter().map(|g| (x, g)));
                    }
                }
            }
            for c in &chans {
                assert_eq!(c.oversize(), 0, "{what}: no frame exceeds the channel");
            }
        }
    }
}

/// The scripted conversation of `m3-power-loss-at-every-mutation`, with an
/// optional power loss at absolute mutation `n` of party `x`'s medium.
struct Conv {
    p: Pair,
    arm: [Option<u64>; 2],
    entries: Entries,
    delivered: HashMap<Vec<u8>, usize>,
    taken: Vec<Vec<u8>>,
    step: u64,
    faults: usize,
    /// Whether frames from Y reach X (see `pump`).
    y_to_x: bool,
}

impl Conv {
    /// Whether party `x`'s armed fault has fired; then power-cycle it and
    /// return what `load` released.
    fn after_fault(&mut self, x: usize, what: &str) -> Option<Vec<Vec<u8>>> {
        let n = self.arm[x]?;
        if side(&mut self.p, x).mutations() <= n {
            return None;
        }
        self.arm[x] = None;
        self.faults += 1;
        Some(reboot_until_loaded(side(&mut self.p, x), what))
    }

    fn note(&mut self, x: usize, frames: &[Vec<u8>], what: &str) {
        for f in frames {
            self.entries.note(x, f, what);
        }
    }

    /// Deliver queued frames and everything they cause; a receipt hit by the
    /// power loss is delivered again after the reboot (the same bytes).
    ///
    /// Until step 3 of the script, the link from Y (party 0) to X is down
    /// (`y_to_x` false): every frame Y releases is noted when released (its
    /// entries count) and then lost (M3 erratum part 3, 2026-11-23). A power
    /// loss of Y owes rule (a) at Y's next boot (line 602, G8), released at
    /// `load` or deferred to Y's next call, and it reports Y's b. At X that
    /// report raises A (line 605) and moves X's cap 240 blocks on, so the
    /// script's premise, that X hears nothing from Y before step 3, must hold
    /// under any reboot of Y. In the run without a power loss Y releases
    /// nothing before step 3, so that run is unchanged.
    fn pump(&mut self, mut q: VecDeque<(usize, Vec<u8>)>, what: &str) {
        let mut n = 0;
        while let Some((from, frame)) = q.pop_front() {
            n += 1;
            assert!(n < 400, "{what}: reply storm");
            if from == 0 && !self.y_to_x {
                continue;
            }
            self.step += 1;
            let to = 1 - from;
            let ms = ms(self.step);
            let got = side(&mut self.p, to).recv_at(&frame, ms);
            match got {
                Ok(r) => {
                    if let Some(body) = &r.deliver {
                        *self.delivered.entry(body.as_bytes().to_vec()).or_default() += 1;
                    }
                    self.note(to, &r.frames, what);
                    q.extend(r.frames.into_iter().map(|f| (to, f)));
                    // The receipt commit landed and the emission commit
                    // failed: `Ok` with `ShowError(CommitFailed)` and the
                    // store stopped (plan 1.5 path table, B1; R7-23 (b);
                    // Q-16). The holder reboots; the frame is not offered
                    // again, since its receipt is committed (M3 erratum part
                    // 3, 2026-11-23).
                    if let Some(load) = self.after_fault(to, what) {
                        self.note(to, &load, what);
                        q.extend(load.into_iter().map(|f| (to, f)));
                    }
                }
                Err(CoreError::NotImplemented) => panic!("{what}: on_frame NotImplemented"),
                Err(_) => {
                    if let Some(load) = self.after_fault(to, what) {
                        self.note(to, &load, what);
                        q.extend(load.into_iter().map(|f| (to, f)));
                        q.push_front((from, frame));
                    }
                }
            }
        }
    }

    /// Offer `body` until it is taken (the holder's duty, R7-37); `false` if
    /// the sender is capped.
    fn offer(&mut self, x: usize, body: &[u8], what: &str) -> bool {
        for _ in 0..4 {
            self.step += 1;
            let ms = ms(self.step);
            match side(&mut self.p, x).send_at(body, ms) {
                Ok(r) => {
                    self.taken.push(body.to_vec());
                    self.note(x, &r.frames, what);
                    self.pump(r.frames.into_iter().map(|f| (x, f)).collect(), what);
                    return true;
                }
                Err(CoreError::Capped) => return false,
                Err(CoreError::NotImplemented) => panic!("{what}: send NotImplemented"),
                Err(_) => {
                    let load = self.after_fault(x, what).unwrap_or_default();
                    self.note(x, &load, what);
                    self.pump(load.into_iter().map(|f| (x, f)).collect(), what);
                }
            }
        }
        panic!("{what}: a body is not taken after four offers");
    }
}

/// Runs the conversation; `fault` = (party, mutation index from the start of
/// the script, torn). Returns the mutations of each party's medium.
fn conversation(fault: Option<(usize, u64, bool)>) -> [u64; 2] {
    let what = format!("power loss {fault:?}");
    let (x, y) = (1usize, 0usize);
    let mut p = pair();
    // Setup, not under fault: X (R) booted at block 237 with A = 0.
    let boot = must(boot_at(side(&mut p, x), cap() - 3, 0), "boot_at");
    let mut c = Conv {
        p,
        arm: [None, None],
        entries: Entries::default(),
        delivered: HashMap::new(),
        taken: Vec::new(),
        step: 0,
        faults: 0,
        y_to_x: false,
    };
    c.note(x, &boot.frames, &what);
    // X's boot frames reach Y; what Y releases in answer is noted (its
    // entries count) but not delivered to X (M3 erratum of 2026-11-23: under
    // G1 and G10 such a reply would already move X's position before the
    // script starts; without it, Y's rule (f) reply in step 3 reports 239).
    for f in &boot.frames {
        c.step += 1;
        let got = must(
            side(&mut c.p, y).recv_at(f, ms(c.step)),
            "setup: Y receives X's boot frame",
        );
        c.note(y, &got.frames, &what);
    }
    let start = [side(&mut c.p, 0).mutations(), side(&mut c.p, 1).mutations()];
    if let Some((z, k, torn)) = fault {
        let n = start[z] + k;
        c.arm[z] = Some(n);
        side(&mut c.p, z).store.medium_mut().fail_at(n, torn);
    }
    // 1. Boot: the G8 RESYNC at the leased block 238.
    let arm = c.arm[x];
    let load = match power_cycle(side(&mut c.p, x), arm) {
        Ok(r) => r.frames,
        Err(CoreError::NotImplemented) => panic!("{what}: load NotImplemented"),
        Err(_) => c.after_fault(x, &what).unwrap_or_default(),
    };
    c.note(x, &load, &what);
    c.pump(load.into_iter().map(|f| (x, f)).collect(), &what);
    // 2. User frames to the cap: block 238, then rule (b) at block 239
    //    (X hears nothing), then block 239 filled.
    let mut n = 0;
    loop {
        n += 1;
        assert!(n < 200, "{what}: X never reaches its cap");
        if !c.offer(x, format!("x{n}").as_bytes(), &what) {
            break;
        }
    }
    c.y_to_x = true;
    // 3. Capped: rule (e) at the first poll (held back), its byte-identical
    //    retransmission at the next (delivered); Y replies under rule (f); the
    //    reply releases X; the held copy reopens Y's kept entry.
    let mut held = Vec::new();
    for round in 0..12 {
        if !side(&mut c.p, x).s.view().capped {
            break;
        }
        assert!(round < 11, "{what}: X is not released");
        c.step += 1;
        let ms = ms(c.step);
        let frames = match side(&mut c.p, x).poll_at(ms) {
            Ok(r) => r.frames,
            Err(CoreError::NotImplemented) => panic!("{what}: poll NotImplemented"),
            Err(_) => c.after_fault(x, &what).unwrap_or_default(),
        };
        c.note(x, &frames, &what);
        if round == 0 {
            held = frames;
        } else {
            c.pump(frames.into_iter().map(|f| (x, f)).collect(), &what);
        }
    }
    c.pump(held.into_iter().map(|f| (x, f)).collect(), &what);
    // 4. After the release: user frames until one is delivered.
    let mut done = false;
    for k in 0..3 {
        let body = format!("final{k}").into_bytes();
        assert!(
            c.offer(x, &body, &what),
            "{what}: X capped after the release"
        );
        if c.delivered.get(&body) == Some(&1) {
            done = true;
            break;
        }
    }
    assert!(done, "{what}: the conversation completes");
    for (body, count) in &c.delivered {
        assert_eq!(*count, 1, "{what}: body {body:?} delivered {count} times");
    }
    let lost = c
        .taken
        .iter()
        .filter(|b| !c.delivered.contains_key(*b))
        .count();
    assert!(
        lost <= c.faults,
        "{what}: {lost} taken bodies never delivered with {} power losses",
        c.faults
    );
    if fault.is_none() {
        assert_eq!(lost, 0, "no body is lost without a power loss");
    }
    let _ = y;
    [
        side(&mut c.p, 0).mutations() - start[0],
        side(&mut c.p, 1).mutations() - start[1],
    ]
}

/// `m3-power-loss-at-every-mutation` (plan 1.5 table, every RESYNC path:
/// boot (G8), rule (b), rule (e) and the capped retransmission, the rule (f)
/// reply, the release; §7.3 step 4, §7.4 step 7, R5): a scripted conversation
/// survives a power loss at every medium mutation of either party (counted
/// from the start of the script; torn on every second index): no entry or
/// resync entry seals two plaintexts, no body is delivered twice, at most the
/// body in flight at the power loss is lost, and the conversation completes.
/// A mutation inside a boot commit is not faulted (the store's own units, M1).
pub fn m3_power_loss_at_every_mutation() {
    let total = conversation(None);
    assert!(total[0] > 0 && total[1] > 0, "both media are written");
    for z in 0..2 {
        for k in 0..total[z] {
            conversation(Some((z, k, k % 2 == 1)));
        }
    }
}

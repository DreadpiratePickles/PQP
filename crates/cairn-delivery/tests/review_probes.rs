//! Probes of the C9 build review (`stages/03_verify/output/c9_build_review.md`,
//! question 3 and 5). Written by the reviewing session, which wrote none of
//! the crate. Each probe tries to make one body be delivered twice, or one
//! message entry be used twice, through the public API only: power loss at
//! every write (the store's fault medium, plain and torn), a refused seal,
//! a session deleted or re-paired between seal and resend, a session
//! unavailable at a boot and then available, a clock that goes back, two
//! peers, and `cancel` and `carried` between pumps. No flash is written by
//! hand.
//!
//! Invariants checked at the receivers R (`fp(2)`) and R2 (`fp(3)`), which
//! never lose power and hear every frame (a broadcast medium):
//! - no body is delivered twice (every body is unique);
//! - no two different message frames (DATA, DATA_RK) on air share their
//!   type and 4-byte tag, which an entry fixes (§7.1, §7.2): a second frame
//!   under one entry would be a used entry used again;
//! - a body is delivered only if `accept` returned `Ok` or `Unknown`, and
//!   never after `cancel` of it returned `Ok`;
//! - on a lossless channel with no re-pairing, every body accepted `Ok` and
//!   never cancelled is delivered exactly once when the outbox settles.
#![forbid(unsafe_code)]

mod support;

use std::collections::{BTreeMap, VecDeque};

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{FullSeed, Role, MESHTASTIC};
use cairn_delivery::{
    Carriers, DeliveryError, EntryState, Event, MessageId, Outbox, OutboxConfig, RegionGeometry,
};
use cairn_primitives::{x25519, SecretBytes};
use cairn_store::mem::{MemMedium, ReadFault};
use cairn_store::{MediumError, StoreError};
use support::SeqEntropy;

type N = Node<MemMedium, SeqEntropy>;
type O = Outbox<MemMedium>;

fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

fn seed(role: Role, generation: u8, responder: [u8; 32]) -> FullSeed {
    let x0 = SecretBytes::new([0x6b; 32]);
    FullSeed {
        role,
        // Distinct for every (generation, responder): a pairing of R must
        // never repeat R2's keys.
        s0: SecretBytes::new([responder[0].wrapping_mul(64).wrapping_add(generation); 32]),
        th: [responder[0].wrapping_mul(64).wrapping_add(generation) ^ 0xa5; 32],
        fp_i: fp(1),
        fp_r: responder,
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

fn boot(medium: MemMedium, start: u128) -> (N, Vec<Output>) {
    match N::boot(
        medium,
        SeqEntropy { next: start },
        NodeConfig::new(MESHTASTIC),
    ) {
        Ok(booted) => booted,
        Err(error) => panic!("Node::boot: {error:?}"),
    }
}

/// R7-C8 (design note U5 section 13 category 2): the capability exchange of
/// I and R, three ticks at 0 (I's statement, R's answer, I's answer), each
/// frame carried to the other side; both gates open afterwards.
fn exchange_pair(i: &mut N, r: &mut N) {
    for i_ticks in [true, false, true] {
        let (from, to) = if i_ticks {
            (&mut *i, &mut *r)
        } else {
            (&mut *r, &mut *i)
        };
        for frame in frames_of(&from.tick(0)) {
            let _ = to.on_carrier(&frame);
        }
    }
    assert!(
        i.max_user_body(&fp(2)).is_some() && r.max_user_body(&fp(1)).is_some(),
        "the capability exchange opened the gate at both ends"
    );
}

fn frames_of(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

/// xorshift64*, deterministic per seed.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// `accept` returned `Ok`.
    Accepted,
    /// `accept` returned `Unknown`: at most once.
    Unknown,
    /// `cancel` returned `Ok` on an entry that kept its body: never.
    Cancelled,
    /// `accept` refused: never given to the outbox.
    Refused,
    /// `cancel` was tried and failed, or the entry was shown not sent or
    /// expired, or its peer was re-paired: at most once.
    AtMostOnce,
}

#[derive(Clone, Copy)]
struct Mode {
    lossy: bool,
    repair: bool,
    faults: bool,
    unavailable: bool,
    clock_back: bool,
    region: Option<(u16, u16)>,
    capacity: usize,
}

struct Sim {
    i: Option<N>,
    ob: Option<O>,
    r: N,
    r2: N,
    config: OutboxConfig,
    dice: Dice,
    mode: Mode,
    /// Every body each receiver delivered.
    got: BTreeMap<u8, Vec<Vec<u8>>>,
    /// The first message frame seen on air under each (type, tag).
    on_air: BTreeMap<[u8; 5], Vec<u8>>,
    fates: BTreeMap<Vec<u8>, (Fate, Option<MessageId>, u8)>,
    ids: BTreeMap<MessageId, Vec<u8>>,
    boots: u128,
    now: u64,
    generation: u8,
    serial: u32,
    violations: Vec<String>,
    trace: bool,
    /// `Store(NoErasedLocation)` seen outside a power loss.
    refusals: Vec<String>,
}

impl Sim {
    fn new(seed_value: u64, mode: Mode) -> Self {
        let (mut i, _) = boot(MemMedium::new(8, 16), 1);
        let (mut r, _) = boot(MemMedium::new(8, 16), 1_000);
        let (mut r2, _) = boot(MemMedium::new(8, 16), 2_000);
        let mut hellos = frames_of(
            &i.install_session(seed(Role::I, 0, fp(2)), InstallStatus::Paired)
                .unwrap(),
        );
        hellos.extend(frames_of(
            &i.install_session(seed(Role::I, 0, fp(3)), InstallStatus::Paired)
                .unwrap(),
        ));
        r.install_session(seed(Role::R, 0, fp(2)), InstallStatus::Pending)
            .unwrap();
        r2.install_session(seed(Role::R, 0, fp(3)), InstallStatus::Pending)
            .unwrap();
        let mut config = OutboxConfig::new(MESHTASTIC);
        config.capacity = mode.capacity;
        config.per_peer = mode.capacity.min(8);
        config.retry_base_ms = 500;
        config.retry_max_ms = 4_000;
        config.not_sent_retention_ms = 20_000;
        let region = match mode.region {
            Some((sectors, per)) => {
                config.region = Some(RegionGeometry {
                    sectors,
                    slots_per_sector: per,
                });
                MemMedium::new(sectors, per)
            }
            None => MemMedium::new(8, 16),
        };
        let (ob, recovered) = match O::open(region, &mut i, config) {
            Ok(opened) => opened,
            Err(refused) => panic!("open: {:?}", refused.error),
        };
        assert!(recovered.is_empty());
        let mut sim = Self {
            i: Some(i),
            ob: Some(ob),
            r,
            r2,
            config,
            dice: Dice(seed_value.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            mode,
            got: BTreeMap::new(),
            on_air: BTreeMap::new(),
            fates: BTreeMap::new(),
            ids: BTreeMap::new(),
            boots: 1,
            now: 0,
            generation: 0,
            serial: 0,
            violations: Vec::new(),
            trace: std::env::var("PROBE_TRACE").is_ok_and(|v| v == seed_value.to_string()),
            refusals: Vec::new(),
        };
        sim.air(hellos);
        // R7-C8: the capability exchange with R and R2 before any user
        // message (design note U5 section 13 category 2).
        sim.exchange_caps();
        let gates_open = [fp(2), fp(3)].map(|peer| sim.i().max_user_body(&peer).is_some());
        assert_eq!(gates_open, [true, true], "the exchange opened I's gates");
        sim
    }

    /// R7-C8: I's statements, the receivers' answers and I's answers, each
    /// released by a tick at the current time and carried losslessly.
    fn exchange_caps(&mut self) {
        let now = self.now;
        let out = self.i().tick(now);
        self.air(frames_of(&out));
        self.tick_peers(now);
        let out = self.i().tick(now);
        self.air(frames_of(&out));
    }

    /// R7-C8: R and R2 tick as nodes do (their statements and answers leave
    /// only at a tick); what they release is carried to I, and what I
    /// answers in the receipt goes on the air.
    fn tick_peers(&mut self, now: u64) {
        let mut back = frames_of(&self.r.tick(now));
        back.extend(frames_of(&self.r2.tick(now)));
        let mut forward = Vec::new();
        if let Some(i) = self.i.as_mut() {
            for frame in &back {
                forward.extend(frames_of(&i.on_carrier(frame)));
            }
        }
        self.air(forward);
    }

    fn i(&mut self) -> &mut N {
        self.i.as_mut().unwrap()
    }

    fn parts(&mut self) -> (&mut O, &mut N) {
        (self.ob.as_mut().unwrap(), self.i.as_mut().unwrap())
    }

    /// Every receiver hears `frames`; replies go to I and back, until quiet.
    fn air(&mut self, frames: Vec<Vec<u8>>) {
        let mut for_r: VecDeque<Vec<u8>> = frames.into();
        let mut for_i: VecDeque<Vec<u8>> = VecDeque::new();
        for _ in 0..64 {
            if for_r.is_empty() && for_i.is_empty() {
                return;
            }
            while let Some(frame) = for_r.pop_front() {
                if matches!(frame.first(), Some(0x01 | 0x02)) && frame.len() >= 5 {
                    let header: [u8; 5] = frame[..5].try_into().unwrap();
                    match self.on_air.get(&header) {
                        Some(first) if *first != frame => self.violations.push(format!(
                            "two different message frames under one entry (header {header:02x?})"
                        )),
                        Some(_) => {}
                        None => {
                            self.on_air.insert(header, frame.clone());
                        }
                    }
                }
                for (n, node) in [(2u8, &mut self.r), (3u8, &mut self.r2)] {
                    for output in node.on_carrier(&frame) {
                        match output {
                            Output::Deliver { body, .. } => {
                                self.got.entry(n).or_default().push(body)
                            }
                            Output::Carrier { frame, .. } => for_i.push_back(frame),
                            _ => {}
                        }
                    }
                }
            }
            while let Some(frame) = for_i.pop_front() {
                if let Some(i) = self.i.as_mut() {
                    for output in i.on_carrier(&frame) {
                        if let Output::Carrier { frame, .. } = output {
                            for_r.push_back(frame);
                        }
                    }
                }
            }
        }
    }

    /// The platform: hand the frames of `events` to the carrier (some lost
    /// on a lossy channel), then report each entry carried (sometimes not).
    fn platform(&mut self, events: &[Event], may_report: bool) {
        let mut frames = Vec::new();
        let mut ids = Vec::new();
        for event in events {
            match event {
                Event::Carrier { id, frame, .. } => {
                    if !(self.mode.lossy && self.dice.chance(25)) {
                        frames.push(frame.clone());
                    }
                    if !ids.contains(id) {
                        ids.push(*id);
                    }
                }
                Event::Node(Output::Carrier { frame, .. }) => {
                    if !(self.mode.lossy && self.dice.chance(25)) {
                        frames.push(frame.clone());
                    }
                }
                Event::NotSent { id, .. } | Event::Expired { id } => self.at_most_once(id),
                _ => {}
            }
        }
        self.air(frames);
        if may_report {
            for id in ids {
                if self.mode.lossy && self.dice.chance(30) {
                    continue;
                }
                let (ob, i) = self.parts();
                let result = ob.carried(i, &id);
                self.note_error("carried", result.err());
            }
        }
    }

    fn at_most_once(&mut self, id: &MessageId) {
        if let Some(body) = self.ids.get(id) {
            if let Some(entry) = self.fates.get_mut(body) {
                if entry.0 == Fate::Accepted {
                    entry.0 = Fate::AtMostOnce;
                }
            }
        }
    }

    fn note_error(&mut self, what: &str, error: Option<DeliveryError>) {
        if self.trace {
            let ob = self.ob.as_ref().unwrap();
            eprintln!(
                "TRACE {what}: {error:?}; region mutations {}, entries {:?}",
                ob.medium().mutations(),
                ob.entries().iter().map(|e| e.state).collect::<Vec<_>>()
            );
        }
        if let Some(
            DeliveryError::Store(StoreError::Medium(MediumError::NoErasedLocation))
            | DeliveryError::Unknown { .. },
        ) = error
        {
            self.refusals.push(format!("{what}: {error:?}"));
        }
    }

    fn body(&mut self, peer: u8) -> Vec<u8> {
        self.serial += 1;
        format!(
            "probe body {} to {} gen {}",
            self.serial, peer, self.generation
        )
        .into_bytes()
    }

    fn op_accept(&mut self) {
        let peer = if self.dice.chance(50) { 2 } else { 3 };
        let body = self.body(peer);
        let (ob, i) = self.parts();
        let result = ob.accept(i, &fp(peer), &body, Carriers::MESH);
        match result {
            Ok(id) => {
                self.fates
                    .insert(body.clone(), (Fate::Accepted, Some(id), peer));
                self.ids.insert(id, body);
            }
            Err(DeliveryError::Unknown { id }) => {
                self.fates
                    .insert(body.clone(), (Fate::Unknown, Some(id), peer));
                self.ids.insert(id, body);
            }
            Err(error) => {
                self.note_error("accept", Some(error));
                self.fates.insert(body, (Fate::Refused, None, peer));
            }
        }
    }

    fn op_pump(&mut self) {
        if self.mode.clock_back && self.dice.chance(15) {
            self.now = self.now.saturating_sub(self.dice.below(30_000));
        } else {
            self.now += 200 + self.dice.below(3_000);
        }
        let now = self.now;
        let out = self.i().tick(now);
        self.air(frames_of(&out));
        self.tick_peers(now);
        let (ob, i) = self.parts();
        let pumped = ob.pump(i, now);
        self.note_error("pump", pumped.error);
        self.platform(&pumped.events, true);
    }

    fn op_cancel(&mut self) {
        let ids: Vec<MessageId> = self
            .ob
            .as_ref()
            .unwrap()
            .entries()
            .iter()
            .map(|e| e.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let id = ids[usize::try_from(self.dice.below(ids.len() as u64)).unwrap()];
        // A not-sent entry after a seal, or an unreadable one, may have had
        // its frames on air: cancelling it says nothing about delivery.
        let kept = self
            .ob
            .as_ref()
            .unwrap()
            .entries()
            .iter()
            .any(|e| e.id == id && e.body_kept);
        let (ob, i) = self.parts();
        let result = ob.cancel(i, &id);
        let body = self.ids.get(&id).cloned();
        if let Some(body) = body {
            if let Some(entry) = self.fates.get_mut(&body) {
                entry.0 = match result {
                    Ok(()) if kept => Fate::Cancelled,
                    Ok(()) => Fate::AtMostOnce,
                    Err(DeliveryError::WrongState) => entry.0,
                    Err(_) => Fate::AtMostOnce,
                };
            }
        }
        self.note_error("cancel", result.err());
    }

    /// Power loss of I's device, then boot, open, recovered frames first
    /// (ruling item 9), then the boot outputs.
    fn reboot(&mut self, unavailable: bool) {
        let i = self.i.take().unwrap();
        let ob = self.ob.take().unwrap();
        if self.trace {
            eprintln!("TRACE reboot (unavailable {unavailable})");
        }
        let mut node_medium = i.into_medium().reboot();
        let ob_medium = ob.into_medium().reboot();
        if unavailable {
            // R's session is row 0 at first (records 1 and 2).
            node_medium.fail_reads(ReadFault::Record(1));
        }
        self.boots += 1;
        let (mut i, boot_out) = boot(node_medium, 100_000 * self.boots);
        let mut medium = ob_medium;
        let mut tries = 0;
        loop {
            match O::open(medium, &mut i, self.config) {
                Ok((ob, recovered)) => {
                    if tries > 0 {
                        self.refusals
                            .push(format!("open opened at try {} after a refusal", tries + 1));
                    }
                    self.i = Some(i);
                    self.ob = Some(ob);
                    self.platform(&recovered, true);
                    break;
                }
                Err(refused) => {
                    self.refusals.push(format!(
                        "open refused {:?} (try {}, {} mutations on the region)",
                        refused.error,
                        tries + 1,
                        refused.medium.mutations()
                    ));
                    tries += 1;
                    if tries == 3 {
                        panic!("open refused three times: {:?}", self.refusals);
                    }
                    medium = refused.medium.reboot();
                }
            }
        }
        // The node's clock restarts at a boot.
        self.now = 0;
        self.air(frames_of(&boot_out));
    }

    /// I and R re-pair: a new `th`. Every entry held for R is now another
    /// session's and must never reach the new one.
    fn op_repair(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        let g = self.generation;
        // While a read fault of this boot is armed the node may refuse; the
        // entries held for R are then at most once in any case.
        for entry in self.fates.values_mut() {
            if entry.2 == 2 && entry.0 == Fate::Accepted {
                entry.0 = Fate::AtMostOnce;
            }
        }
        let _ = self.i().delete_session(&fp(2));
        let Ok(installed) = self
            .i()
            .install_session(seed(Role::I, g, fp(2)), InstallStatus::Paired)
        else {
            return;
        };
        let hellos = frames_of(&installed);
        let _ = self.r.delete_session(&fp(1));
        self.r
            .install_session(seed(Role::R, g, fp(2)), InstallStatus::Pending)
            .unwrap();
        self.air(hellos);
        // R7-C8: the new session's own exchange.
        self.exchange_caps();
    }

    fn one_op(&mut self) {
        match self.dice.below(10) {
            0..=3 => self.op_accept(),
            4..=7 => self.op_pump(),
            8 => self.op_cancel(),
            _ => {
                if self.mode.repair && self.dice.chance(30) {
                    self.op_repair();
                } else {
                    let unavailable = self.mode.unavailable && self.dice.chance(40);
                    self.reboot(unavailable);
                }
            }
        }
    }

    /// One operation with a power loss armed at a random later mutation of
    /// one of I's media, then a reboot. The events the op returned before
    /// the power went are handed to the carrier anyway (adversarial: the
    /// radio may have taken them).
    fn faulted_op(&mut self) {
        let torn = self.dice.chance(50);
        let k = self.dice.below(10);
        if self.trace {
            eprintln!("TRACE fault armed: +{k} torn {torn}");
        }
        if self.dice.chance(50) {
            let medium = self.ob.as_mut().unwrap().medium_mut();
            let at = medium.mutations() + k;
            medium.fail_at(at, torn);
        } else {
            let medium = self.i().medium_mut();
            let at = medium.mutations() + k;
            medium.fail_at(at, torn);
        }
        let refusals = self.refusals.len();
        match self.dice.below(4) {
            0 => self.op_accept(),
            1 | 2 => self.op_pump(),
            _ => self.op_cancel(),
        }
        // A refusal after the power went is expected, not a sizing failure.
        self.refusals.truncate(refusals);
        self.reboot(false);
    }

    /// Pump, tick and carry until nothing is queued or sealed.
    fn settle(&mut self) -> bool {
        for _ in 0..200 {
            let busy = self
                .ob
                .as_ref()
                .unwrap()
                .entries()
                .iter()
                .any(|e| matches!(e.state, EntryState::Queued | EntryState::Sealed));
            if !busy {
                return true;
            }
            self.now += 5_000;
            let now = self.now;
            let out = self.i().tick(now);
            self.air(frames_of(&out));
            self.tick_peers(now);
            let (ob, i) = self.parts();
            let pumped = ob.pump(i, now);
            self.note_error("settle pump", pumped.error);
            self.platform(&pumped.events, true);
        }
        false
    }

    fn check(&mut self, exact: bool) {
        let mut seen: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
        for bodies in self.got.values() {
            for body in bodies {
                *seen.entry(body.clone()).or_default() += 1;
            }
        }
        for (body, count) in &seen {
            let text = String::from_utf8_lossy(body).to_string();
            if *count > 1 {
                self.violations
                    .push(format!("delivered {count} times: {text}"));
            }
            match self.fates.get(body) {
                None => self.violations.push(format!("never accepted: {text}")),
                Some((Fate::Cancelled, _, _)) => self.violations.push(format!(
                    "delivered after an Ok cancel of a kept body: {text}"
                )),
                Some((Fate::Refused, _, _)) => self
                    .violations
                    .push(format!("delivered after a refused accept: {text}")),
                _ => {}
            }
        }
        if exact {
            for (body, (fate, _, _)) in &self.fates {
                if *fate == Fate::Accepted && !seen.contains_key(body) {
                    self.violations.push(format!(
                        "accepted Ok, never cancelled, not delivered: {}",
                        String::from_utf8_lossy(body)
                    ));
                }
            }
        }
    }
}

fn run(seed_value: u64, mode: Mode, ops: usize) -> (Vec<String>, Vec<String>) {
    let mut sim = Sim::new(seed_value, mode);
    for _ in 0..ops {
        if mode.faults && sim.dice.chance(12) {
            sim.faulted_op();
        } else {
            sim.one_op();
        }
    }
    // A last plain reboot, then settle.
    sim.reboot(false);
    let settled = sim.settle();
    let exact = !mode.lossy && !mode.repair;
    if exact && !settled {
        sim.violations.push(format!(
            "did not settle: {:?}",
            sim.ob.as_ref().unwrap().entries()
        ));
    }
    sim.check(exact);
    (sim.violations, sim.refusals)
}

fn report(name: &str, mode: Mode, seeds: std::ops::Range<u64>, ops: usize) -> usize {
    let mut bad = 0;
    let mut refusal_runs = 0;
    let count = seeds.end - seeds.start;
    for s in seeds {
        let outcome = std::panic::catch_unwind(|| run(s, mode, ops));
        let (violations, refusals) = match outcome {
            Ok(result) => result,
            Err(_) => (
                vec!["panicked (see the message above)".to_string()],
                vec!["panic".to_string()],
            ),
        };
        if !refusals.is_empty() {
            refusal_runs += 1;
            if mode.region.is_some() {
                eprintln!("{name} seed {s}: refusals at the sizing rule: {refusals:?}");
                if violations.is_empty() {
                    bad += 1;
                }
            }
        }
        if !violations.is_empty() {
            bad += 1;
            eprintln!("{name} seed {s}: {violations:?}");
        }
    }
    eprintln!("PROBE {name}: {count} runs, {bad} with a violation, {refusal_runs} with a NoErasedLocation/Unknown refusal");
    bad
}

const BASE: Mode = Mode {
    lossy: false,
    repair: false,
    faults: false,
    unavailable: false,
    clock_back: false,
    region: None,
    capacity: 16,
};

/// P1: power loss, plain and torn, at random mutations of either medium,
/// inside accept, pump (seal, not-sent, expiry) and cancel, on a lossless
/// channel with two peers: exactly once for every `Ok` accept.
#[test]
fn p1_power_loss_two_peers_lossless_exactly_once() {
    let mode = Mode {
        faults: true,
        ..BASE
    };
    assert_eq!(report("p1", mode, 0..600, 40), 0);
}

/// P2: as P1, and lossy channel, re-pairing of R between seal and resend,
/// R's session unavailable at some boots, and a clock that goes back: at
/// most once, no entry used twice, nothing after an `Ok` cancel.
#[test]
fn p2_power_loss_repair_unavailable_clock_back_at_most_once() {
    let mode = Mode {
        lossy: true,
        repair: true,
        faults: true,
        unavailable: true,
        clock_back: true,
        ..BASE
    };
    assert_eq!(report("p2", mode, 1_000..1_600, 50), 0);
}

/// P3: the sizing rule declared and the region exactly at it (C9O-11, and
/// since C9B-1 the rule that replaced it): a full or nearly full outbox, two
/// peers, power losses: no `NoErasedLocation` outside a power loss, no
/// wedged region, exactly once. (Changed by the build for C9B-1: the
/// geometries are exactly at the new rule, `sectors = capacity + 5`, and a
/// run with a refusal at the rule now fails the probe as a run with a
/// violation does; before, refusals were only printed.)
#[test]
fn p3_region_at_the_sizing_rule_never_refuses() {
    let mut bad = 0;
    let geometries: Vec<(usize, u16, u16)> = match std::env::var("PROBE_GEOMETRIES") {
        Ok(_) => vec![
            (4, 9, 2),
            (6, 11, 4),
            (8, 13, 3),
            (3, 8, 3),
            (10, 15, 4),
            (1, 6, 1),
            (6, 11, 3),
            (12, 17, 7),
            (16, 21, 6),
        ],
        Err(_) => vec![(4, 9, 2), (6, 11, 4), (8, 13, 3), (3, 8, 3)],
    };
    let runs: u64 = std::env::var("PROBE_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    for (n, (capacity, sectors, per)) in geometries.into_iter().enumerate() {
        let region = RegionGeometry {
            sectors,
            slots_per_sector: per,
        };
        assert!(region.holds(capacity) && !region.holds(capacity + 1));
        let mode = Mode {
            faults: true,
            region: Some((sectors, per)),
            capacity,
            ..BASE
        };
        let start = 2_000 + 10_000 * n as u64;
        bad += report(
            &format!("p3 {capacity} on {sectors}x{per}"),
            mode,
            start..start + runs,
            40,
        );
    }
    assert_eq!(bad, 0);
}

/// P3b, finding C9B-1: one run of P3's random script on a region exactly at
/// the sizing rule of C9O-11 (6 entries, 3 sectors of 4 slots) where a torn
/// power loss inside a seal leaves a region that boots with every entry
/// unreadable, refuses `cancel` with `NoErasedLocation`, and then refuses
/// `Outbox::open` with `Store(BootCommit)` at every boot. Ignored while the
/// finding stood. (Changed by the build for C9B-1 and no longer ignored:
/// that region is now refused `Config` when declared, and the same script,
/// seed 2149, on a region of 6 entries exactly at the rule that replaced it,
/// 11 sectors of 4 slots, neither wedges nor refuses.)
#[test]
fn p3b_a_power_loss_wedges_a_region_at_the_sizing_rule() {
    let (mut i, _) = boot(MemMedium::new(8, 16), 1);
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.capacity = 6;
    config.per_peer = 6;
    config.region = Some(RegionGeometry {
        sectors: 3,
        slots_per_sector: 4,
    });
    let refused = O::open(MemMedium::new(3, 4), &mut i, config).err();
    assert_eq!(refused.map(|r| r.error), Some(DeliveryError::Config));
    let mode = Mode {
        faults: true,
        region: Some((11, 4)),
        capacity: 6,
        ..BASE
    };
    let (violations, refusals) = run(2149, mode, 40);
    assert!(violations.is_empty(), "{violations:?}");
    assert!(refusals.is_empty(), "{refusals:?}");
}

/// P4: a refused seal (an undersized region, `region: None`): what the
/// platform sees, and that nothing is delivered twice when the region is
/// later moved to a larger medium is not possible; so: the refusal is loud
/// at every pump, a T13 erase and `cancel` are refused loudly too, and the
/// body is never delivered twice.
#[test]
fn p4_undersized_region_refuses_loudly() {
    let mut i = {
        let (mut i, _) = boot(MemMedium::new(8, 16), 1);
        i.install_session(seed(Role::I, 0, fp(2)), InstallStatus::Paired)
            .unwrap();
        i
    };
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.capacity = 8;
    config.per_peer = 8;
    config.not_sent_retention_ms = 0;
    let (mut ob, _) = O::open(MemMedium::new(3, 2), &mut i, config).unwrap();
    let mut accepted = 0;
    let mut first_refusal = None;
    for k in 0..8 {
        match ob.accept(&mut i, &fp(2), format!("u{k}").as_bytes(), Carriers::MESH) {
            Ok(_) => accepted += 1,
            Err(error) => {
                first_refusal = Some(error);
                break;
            }
        }
    }
    eprintln!("PROBE p4: accepted {accepted} on 3x2, then {first_refusal:?}");
    let mut errors = Vec::new();
    for t in 1..=3u64 {
        let pumped = ob.pump(&mut i, t * 10_000);
        errors.push(pumped.error);
    }
    eprintln!("PROBE p4: pumps: {errors:?}");
    i.delete_session(&fp(2)).unwrap();
    let mut after = Vec::new();
    for t in 4..=6u64 {
        let pumped = ob.pump(&mut i, t * 10_000);
        after.push((pumped.events.len(), pumped.error));
    }
    let states: Vec<EntryState> = ob.entries().iter().map(|e| e.state).collect();
    eprintln!("PROBE p4: after the session ended: pumps {after:?}, states {states:?}");
    let id = ob.entries()[0].id;
    let cancelled = ob.cancel(&mut i, &id);
    eprintln!("PROBE p4: cancel: {cancelled:?}");
    // Power cycle: what does the platform get back?
    let region = ob.into_medium().reboot();
    let node_medium = i.into_medium().reboot();
    let (mut i, _) = boot(node_medium, 50_000);
    match O::open(region, &mut i, config) {
        Ok((mut ob, recovered)) => {
            let states: Vec<EntryState> = ob.entries().iter().map(|e| e.state).collect();
            eprintln!(
                "PROBE p4: reopened: {} recovered, states {states:?}",
                recovered.len()
            );
            let pumped = ob.pump(&mut i, 1_000);
            eprintln!(
                "PROBE p4: first pump after reopen: {} events, {:?}",
                pumped.events.len(),
                pumped.error
            );
            let id = ob.entries()[0].id;
            eprintln!(
                "PROBE p4: cancel after reopen: {:?}",
                ob.cancel(&mut i, &id)
            );
        }
        Err(refused) => eprintln!("PROBE p4: reopen refused: {:?}", refused.error),
    }
    assert!(
        first_refusal.is_some(),
        "an undersized region refused nothing"
    );
    assert!(
        after.iter().all(|(_, error)| error.is_some()),
        "a refused erase or not-sent commit was silent"
    );
}

/// P5: a node region with no session (a node booted on a blank medium and
/// never paired) given to `Outbox::open`: it has no row, no settings and no
/// secret settings, so the design's "interrupted first open" rule takes it.
#[test]
fn p5_a_fresh_node_region_is_taken_as_an_outbox() {
    let (node, _) = boot(MemMedium::new(8, 16), 7);
    let node_region = node.into_medium().reboot();
    let (mut i, _) = boot(MemMedium::new(8, 16), 1);
    i.install_session(seed(Role::I, 0, fp(2)), InstallStatus::Paired)
        .unwrap();
    let config = OutboxConfig::new(MESHTASTIC);
    let opened = O::open(node_region, &mut i, config);
    let outcome = match &opened {
        Ok(_) => "opened as an outbox (marker written)".to_string(),
        Err(refused) => format!("refused {:?}", refused.error),
    };
    eprintln!("PROBE p5: a never-paired node's region: {outcome}");
    if let Ok((mut ob, _)) = opened {
        ob.accept(&mut i, &fp(2), b"in the node's region", Carriers::MESH)
            .unwrap();
        let region = ob.into_medium().reboot();
        let back = N::boot(region, SeqEntropy { next: 9 }, NodeConfig::new(MESHTASTIC));
        match back {
            Ok((node, _)) => eprintln!(
                "PROBE p5: Node::boot on it afterwards: {} rows, {:?}",
                node.sessions().len(),
                node.sessions().iter().map(|r| r.status).collect::<Vec<_>>()
            ),
            Err(error) => eprintln!("PROBE p5: Node::boot on it afterwards: {error:?}"),
        }
    }
}

/// P6: order of one peer's entries around an unreadable row. A (seq 0),
/// B (seq 1), X (seq 2) are accepted for R; A is cancelled, freeing row 0.
/// At the next open X's record does not read (T10), so `accept` of C takes
/// `seq` = 1 + the largest readable (B's) = 2, X's own, in row 0. At the
/// open after that X reads again: X and C share seq 2 and C (row 0) sorts
/// before X (row 2), so the later message C is offered before X.
#[test]
fn p6_unreadable_row_and_seq_order() {
    let (mut i, _) = boot(MemMedium::new(8, 16), 1);
    let hello = frames_of(
        &i.install_session(seed(Role::I, 0, fp(2)), InstallStatus::Paired)
            .unwrap(),
    );
    let (mut r, _) = boot(MemMedium::new(8, 16), 1_000);
    r.install_session(seed(Role::R, 0, fp(2)), InstallStatus::Pending)
        .unwrap();
    for frame in &hello {
        r.on_carrier(frame);
    }
    exchange_pair(&mut i, &mut r);
    let config = OutboxConfig::new(MESHTASTIC);
    let (mut ob, _) = O::open(MemMedium::new(8, 16), &mut i, config).unwrap();
    let a = ob.accept(&mut i, &fp(2), b"A", Carriers::MESH).unwrap();
    let _b = ob.accept(&mut i, &fp(2), b"B", Carriers::MESH).unwrap();
    let _x = ob.accept(&mut i, &fp(2), b"X", Carriers::MESH).unwrap();
    ob.cancel(&mut i, &a).unwrap();
    // X is row 2: hot record 5, cold record 6.
    let mut region = ob.into_medium().reboot();
    region.fail_reads(ReadFault::Record(5));
    let (mut ob, _) = O::open(region, &mut i, config).unwrap();
    let views = ob.entries();
    eprintln!(
        "PROBE p6: with X unreadable: {:?}",
        views.iter().map(|e| (e.seq, e.state)).collect::<Vec<_>>()
    );
    ob.accept(&mut i, &fp(2), b"C", Carriers::MESH).unwrap();
    let region = ob.into_medium().reboot();
    let (mut ob, _) = O::open(region, &mut i, config).unwrap();
    eprintln!(
        "PROBE p6: after X reads again: {:?}",
        ob.entries().iter().map(|e| e.seq).collect::<Vec<_>>()
    );
    let mut order = Vec::new();
    for t in 1..=4u64 {
        let pumped = ob.pump(&mut i, t * 1_000);
        for event in &pumped.events {
            if let Event::Carrier { frame, id, .. } = event {
                for output in r.on_carrier(frame) {
                    if let Output::Deliver { body, .. } = output {
                        order.push(body);
                    }
                }
                let _ = ob.carried(&mut i, id);
            }
        }
    }
    let order: Vec<String> = order
        .iter()
        .map(|b| String::from_utf8_lossy(b).to_string())
        .collect();
    eprintln!("PROBE p6: R delivered in the order {order:?}");
    assert_eq!(order.len(), 3, "each once");
}

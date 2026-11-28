//! C9B-1 (build review): the sizing rule must hold after a power loss, not
//! only while the region runs. One power loss, plain or torn, at **every**
//! mutation of the region in a script that keeps the outbox full (accept,
//! seal, carried, cancel, not sent, expiry, reboots), on regions exactly at
//! the rule of `RegionGeometry::holds`; after it, a reboot. The region must
//! then open, and every later operation must succeed: `cancel` or `carried`
//! of every entry, a refill to `capacity`, a seal of every entry and the
//! erase of every one, across reboots. A refusal of any of these is a
//! wedge: bodies on flash that the outbox can neither send nor erase.
//!
//! Defaults run in `make verify`; `SIZING_POWER_SEEDS` (scripts per
//! geometry) and `SIZING_POWER_GEOMETRIES` (`capacity,sectors,slots;...`)
//! widen it.
#![forbid(unsafe_code)]

mod support;

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{FullSeed, Role, MESHTASTIC};
use cairn_delivery::{
    Carriers, DeliveryError, EntryState, Event, MessageId, Outbox, OutboxConfig, RegionGeometry,
};
use cairn_primitives::{x25519, SecretBytes};
use cairn_store::mem::MemMedium;
use support::SeqEntropy;

type N = Node<MemMedium, SeqEntropy>;
type O = Outbox<MemMedium>;

const FP_I: [u8; 32] = [0x61; 32];
const FP_R: [u8; 32] = [0x62; 32];

/// A pairing of generation `g`: every re-pairing has its own `th`.
fn seed(role: Role, g: u8) -> FullSeed {
    let x0 = SecretBytes::new([0x6b; 32]);
    FullSeed {
        role,
        s0: SecretBytes::new([0x5a ^ g; 32]),
        th: [0x11 ^ g; 32],
        fp_i: FP_I,
        fp_r: FP_R,
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

fn pair() -> (N, N) {
    let boot = |start| {
        N::boot(
            MemMedium::new(8, 16),
            SeqEntropy { next: start },
            NodeConfig::new(MESHTASTIC),
        )
        .unwrap()
        .0
    };
    let (mut i, mut r) = (boot(1), boot(1_000));
    let hello = i
        .install_session(seed(Role::I, 0), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 0), InstallStatus::Pending)
        .unwrap();
    air(&mut i, &mut r, frames(&hello));
    exchange(&mut i, &mut r);
    (i, r)
}

/// R7-C8 (design note U5 section 13 category 2): the capability exchange of
/// a new session, I's statement, R's answer and I's answer, each released by
/// a tick at 0 and carried losslessly; both gates open afterwards.
fn exchange(i: &mut N, r: &mut N) {
    let out = i.tick(0);
    air(i, r, frames(&out));
    let out = r.tick(0);
    let mut to_r = Vec::new();
    for frame in frames(&out) {
        to_r.extend(frames(&i.on_carrier(&frame)));
    }
    air(i, r, to_r);
    let out = i.tick(0);
    air(i, r, frames(&out));
    assert!(
        i.max_user_body(&FP_R).is_some() && r.max_user_body(&FP_I).is_some(),
        "the capability exchange opened the gate at both ends"
    );
}

fn frames(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

/// R hears `to_r`; its replies go to I, and I's back, until quiet. Returns
/// how many bodies R delivered.
fn air(i: &mut N, r: &mut N, mut to_r: Vec<Vec<u8>>) -> u64 {
    let mut delivered = 0;
    for _ in 0..32 {
        if to_r.is_empty() {
            return delivered;
        }
        let mut to_i = Vec::new();
        for frame in to_r.drain(..) {
            let out = r.on_carrier(&frame);
            delivered += out
                .iter()
                .filter(|o| matches!(o, Output::Deliver { .. }))
                .count() as u64;
            to_i.extend(frames(&out));
        }
        for frame in to_i {
            to_r.extend(frames(&i.on_carrier(&frame)));
        }
    }
    delivered
}

/// The key ring, for a wedge's report: record id and generation of each
/// slot that is not erased, `-` for a destroyed one, `?` for one that fails
/// its check.
fn ring(medium: &MemMedium) -> String {
    use cairn_store::Medium;
    let Ok(slots) = medium.key_slots() else {
        return "unreadable".into();
    };
    slots
        .iter()
        .map(|(addr, bytes)| {
            let what = match cairn_store::keyring::decode_slot(bytes) {
                Some(slot) => format!("r{}g{}", slot.record_id, slot.generation),
                None if bytes.iter().all(|b| *b == 0) => "-".into(),
                None => "?".into(),
            };
            format!("{}.{}:{what}", addr.sector, addr.index)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d) % n
    }
}

#[derive(Clone, Copy, Debug)]
enum Op {
    /// Accept until the outbox is full.
    Fill,
    Pump,
    /// `carried` for every sealed entry.
    Carried,
    /// `cancel` of the entry at this position among the others.
    Cancel(u64),
    Reboot,
    /// Delete and re-install R: every entry becomes not sent at the next
    /// pump, and expires at the one after the retention.
    Repair,
}

fn script(seed_value: u64, len: usize) -> Vec<Op> {
    let mut dice = Dice(seed_value.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut ops = vec![Op::Fill];
    for _ in 0..len {
        ops.push(match dice.below(12) {
            0..=2 => Op::Fill,
            3..=6 => Op::Pump,
            7 => Op::Carried,
            8 | 9 => Op::Cancel(dice.below(64)),
            10 => Op::Reboot,
            _ => Op::Repair,
        });
    }
    ops
}

struct Run {
    i: N,
    r: N,
    ob: Option<O>,
    config: OutboxConfig,
    now: u64,
    serial: u32,
    generation: u8,
    /// R7-C8 premise: message frames the outbox handed over (sealed
    /// entries), and bodies R delivered.
    released: u64,
    delivered: u64,
}

/// What stopped a run: the power loss armed on the region (expected), or a
/// refusal on a region at the rule (a wedge).
#[derive(Debug)]
enum Stop {
    PowerLoss,
    Wedge(String),
}

impl Run {
    fn ob(&mut self) -> &mut O {
        self.ob.as_mut().unwrap()
    }

    fn dead(&mut self) -> bool {
        self.ob().poisoned().is_some()
    }

    /// The error of an operation: a power loss while one is armed is
    /// expected; anything else on a region at the rule is a wedge.
    fn check(&mut self, what: &str, error: Option<DeliveryError>) -> Result<(), Stop> {
        match error {
            None => Ok(()),
            Some(_) if self.dead() => Err(Stop::PowerLoss),
            Some(error) => Err(Stop::Wedge(format!(
                "{what}: {error:?}; ring {}",
                ring(self.ob().medium())
            ))),
        }
    }

    fn platform(&mut self, events: &[Event]) {
        let mut out = Vec::new();
        for event in events {
            match event {
                Event::Carrier { frame, .. } => {
                    self.released += 1;
                    out.push(frame.clone());
                }
                Event::Node(Output::Carrier { frame, .. }) => out.push(frame.clone()),
                _ => {}
            }
        }
        self.delivered += air(&mut self.i, &mut self.r, out);
    }

    fn step(&mut self, op: Op) -> Result<(), Stop> {
        match op {
            Op::Fill => loop {
                self.serial += 1;
                let body = format!("sizing power {}", self.serial).into_bytes();
                let (ob, i) = (self.ob.as_mut().unwrap(), &mut self.i);
                match ob.accept(i, &FP_R, &body, Carriers::MESH) {
                    Ok(_) => {}
                    Err(
                        DeliveryError::Full | DeliveryError::PeerFull | DeliveryError::NoSession,
                    ) => return Ok(()),
                    Err(error) => return self.check("accept", Some(error)),
                }
            },
            Op::Pump => {
                self.now += 1_500;
                let now = self.now;
                let tick = self.i.tick(now);
                self.delivered += air(&mut self.i, &mut self.r, frames(&tick));
                // R7-C8: R ticks too (its answers leave only at a tick).
                let tick = self.r.tick(now);
                let mut to_r = Vec::new();
                for frame in frames(&tick) {
                    to_r.extend(frames(&self.i.on_carrier(&frame)));
                }
                self.delivered += air(&mut self.i, &mut self.r, to_r);
                let (ob, i) = (self.ob.as_mut().unwrap(), &mut self.i);
                let pumped = ob.pump(i, now);
                self.platform(&pumped.events);
                self.check("pump", pumped.error)
            }
            Op::Carried => {
                let sealed: Vec<MessageId> = self
                    .ob()
                    .entries()
                    .iter()
                    .filter(|e| e.state == EntryState::Sealed)
                    .map(|e| e.id)
                    .collect();
                for id in sealed {
                    let (ob, i) = (self.ob.as_mut().unwrap(), &mut self.i);
                    let result = ob.carried(i, &id).err();
                    self.check("carried", result)?;
                }
                Ok(())
            }
            Op::Cancel(k) => {
                let ids: Vec<(MessageId, EntryState)> = self
                    .ob()
                    .entries()
                    .iter()
                    .map(|e| (e.id, e.state))
                    .collect();
                if ids.is_empty() {
                    return Ok(());
                }
                let (id, state) = ids[usize::try_from(k).unwrap() % ids.len()];
                let (ob, i) = (self.ob.as_mut().unwrap(), &mut self.i);
                let result = if state == EntryState::Sealed {
                    ob.carried(i, &id).err()
                } else {
                    ob.cancel(i, &id).err()
                };
                self.check("cancel", result)
            }
            Op::Reboot => self.reboot(),
            Op::Repair => {
                self.generation = self.generation.wrapping_add(1);
                let g = self.generation;
                let _ = self.i.delete_session(&FP_R);
                let hello = self
                    .i
                    .install_session(seed(Role::I, g), InstallStatus::Paired)
                    .unwrap();
                let _ = self.r.delete_session(&FP_I);
                self.r
                    .install_session(seed(Role::R, g), InstallStatus::Pending)
                    .unwrap();
                air(&mut self.i, &mut self.r, frames(&hello));
                // R7-C8: the new session's own exchange.
                exchange(&mut self.i, &mut self.r);
                Ok(())
            }
        }
    }

    /// Power off the region and open it again (the node keeps running: only
    /// the region's behaviour is under test).
    fn reboot(&mut self) -> Result<(), Stop> {
        let medium = self.ob.take().unwrap().into_medium().reboot();
        match O::open(medium, &mut self.i, self.config) {
            Ok((ob, recovered)) => {
                self.ob = Some(ob);
                self.platform(&recovered);
                Ok(())
            }
            Err(refused) => Err(Stop::Wedge(format!(
                "open: {:?}; ring {}",
                refused.error,
                ring(&refused.medium)
            ))),
        }
    }

    /// After the power loss: everything the outbox must still be able to do
    /// on a region at the rule.
    fn recover(&mut self) -> Result<(), Stop> {
        self.reboot()?;
        for at in 0..self.config.capacity as u64 {
            self.step(Op::Cancel(at))?;
        }
        self.step(Op::Carried)?;
        self.reboot()?;
        for _ in 0..2 {
            self.step(Op::Fill)?;
            self.reboot()?;
            for _ in 0..self.config.capacity + 2 {
                self.step(Op::Pump)?;
            }
            self.reboot()?;
            self.step(Op::Carried)?;
            self.step(Op::Fill)?;
            self.step(Op::Repair)?;
            // T5 takes one peer's head per pump.
            for _ in 0..self.config.capacity {
                self.step(Op::Pump)?;
            }
            self.reboot()?;
            self.now += self.config.not_sent_retention_ms;
            self.step(Op::Pump)?;
            let left = self.ob().entries().len();
            if left != 0 {
                return Err(Stop::Wedge(format!("{left} entries left after expiry")));
            }
        }
        Ok(())
    }
}

fn config(capacity: usize, sectors: u16, slots_per_sector: u16) -> OutboxConfig {
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.capacity = capacity;
    config.per_peer = capacity;
    config.retry_base_ms = 1;
    config.retry_max_ms = 1;
    config.not_sent_retention_ms = 50_000;
    config.region = Some(RegionGeometry {
        sectors,
        slots_per_sector,
    });
    config
}

fn start(config: OutboxConfig, sectors: u16, per: u16) -> Run {
    let (mut i, r) = pair();
    let (ob, _) = O::open(MemMedium::new(sectors, per), &mut i, config).unwrap();
    Run {
        i,
        r,
        ob: Some(ob),
        config,
        now: 0,
        serial: 0,
        generation: 0,
        released: 0,
        delivered: 0,
    }
}

/// One script with the power lost at region mutation `fault` (or never).
/// `Ok(mutations)` of a run that never lost power; `Err` describes a wedge.
fn one(
    config: OutboxConfig,
    (sectors, per): (u16, u16),
    ops: &[Op],
    fault: Option<(u64, bool)>,
) -> Result<u64, String> {
    let mut run = start(config, sectors, per);
    if let Some((at, torn)) = fault {
        let medium = run.ob().medium_mut();
        let at = medium.mutations() + at;
        medium.fail_at(at, torn);
    }
    for (n, op) in ops.iter().enumerate() {
        match run.step(*op) {
            Ok(()) => {}
            Err(Stop::PowerLoss) => {
                return match run.recover() {
                    Ok(()) => Ok(0),
                    Err(Stop::Wedge(why)) => Err(format!("after the power loss at op {n}: {why}")),
                    Err(Stop::PowerLoss) => Err("a second power loss".into()),
                };
            }
            Err(Stop::Wedge(why)) => return Err(format!("op {n} {op:?}: {why}")),
        }
    }
    let total = run.ob().medium().mutations();
    run.recover()
        .map_err(|stop| format!("no power loss: {stop:?}"))?;
    // R7-C8 premise: the run without a power loss really seals and
    // delivers, so the sweep's power losses cover the seal and `carried`
    // mutations (C9B-1), not only the queued path.
    if run.released == 0 || run.delivered == 0 {
        return Err(format!(
            "premise: the run sealed {} frames and delivered {} bodies",
            run.released, run.delivered
        ));
    }
    Ok(total)
}

/// Every geometry exactly at the rule: `holds(capacity)` and not
/// `holds(capacity + 1)`.
fn at_the_rule(sectors: u16, per: u16) -> Option<(usize, u16, u16)> {
    let region = RegionGeometry {
        sectors,
        slots_per_sector: per,
    };
    let capacity = (1..=64).rev().find(|c| region.holds(*c))?;
    Some((capacity, sectors, per))
}

fn geometries() -> Vec<(usize, u16, u16)> {
    if let Ok(list) = std::env::var("SIZING_POWER_GEOMETRIES") {
        return list
            .split(';')
            .map(|g| {
                let v: Vec<usize> = g.split(',').map(|x| x.trim().parse().unwrap()).collect();
                (
                    v[0],
                    u16::try_from(v[1]).unwrap(),
                    u16::try_from(v[2]).unwrap(),
                )
            })
            .collect();
    }
    [(6, 1), (6, 4), (8, 2), (10, 3), (12, 4), (7, 6)]
        .into_iter()
        .filter_map(|(s, p)| at_the_rule(s, p))
        .collect()
}

/// Every run of the sweep: each script of `seeds` per geometry, first with
/// no power loss, then once per region mutation, plain and torn. The region
/// is declared (`region: Some`) only when `declared`.
fn sweep(geometries: &[(usize, u16, u16)], seeds: u64, declared: bool) -> (u64, Vec<String>) {
    let mut wedges = Vec::new();
    let mut runs = 0u64;
    for &(capacity, sectors, per) in geometries {
        let mut config = config(capacity, sectors, per);
        if !declared {
            config.region = None;
        }
        for s in 0..seeds {
            let ops = script(s, 24);
            let total = match one(config, (sectors, per), &ops, None) {
                Ok(total) => total,
                Err(why) => {
                    wedges.push(format!("{capacity} on {sectors}x{per} seed {s}: {why}"));
                    continue;
                }
            };
            for at in 0..total {
                for torn in [false, true] {
                    runs += 1;
                    if let Err(why) = one(config, (sectors, per), &ops, Some((at, torn))) {
                        wedges.push(format!(
                            "{capacity} on {sectors}x{per} seed {s}, power loss at {at} torn {torn}: {why}"
                        ));
                    }
                }
            }
        }
    }
    (runs, wedges)
}

#[test]
fn a_power_loss_at_every_mutation_never_wedges_a_region_at_the_rule() {
    let seeds: u64 = std::env::var("SIZING_POWER_SEEDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2);
    let geometries = geometries();
    for &(capacity, sectors, per) in &geometries {
        let region = RegionGeometry {
            sectors,
            slots_per_sector: per,
        };
        assert!(
            region.holds(capacity),
            "premise: {capacity} on {sectors}x{per}"
        );
    }
    let (runs, wedges) = sweep(&geometries, seeds, true);
    eprintln!("SIZING_POWER: {runs} runs, {} wedged", wedges.len());
    for wedge in wedges.iter().take(20) {
        eprintln!("  {wedge}");
    }
    assert!(wedges.is_empty(), "{} wedged runs", wedges.len());
}

/// The control: the same sweep finds the wedge of C9B-1 on a region that met
/// the rule of C9O-11 (6 entries on 3 sectors of 4 slots, declared there,
/// undeclared here because the rule of C9B-1 refuses it).
#[test]
fn the_sweep_wedges_a_region_at_the_earlier_rule() {
    let (runs, wedges) = sweep(&[(6, 3, 4)], 1, false);
    assert!(runs > 100, "premise: {runs} runs");
    assert!(
        wedges
            .iter()
            .any(|w| w.contains("torn true") && w.contains("NoErasedLocation")),
        "the sweep found no wedge: {wedges:?}"
    );
}

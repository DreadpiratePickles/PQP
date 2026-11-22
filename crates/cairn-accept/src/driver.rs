//! The conversation driver: two nodes, one lossy channel per direction.

use std::cell::RefCell;
use std::rc::Rc;

use cairn_airtime::LoraParams;
use cairn_core::node::{InstallStatus, Node, NodeConfig, Output, Status};
use cairn_core::{Audit, AuditEvent, CoreError, Fingerprint, Role, SessionSeed, MESHTASTIC};
use cairn_primitives::{Entropy, PrimError, SecretBytes};
use cairn_sim::{Channel, ChannelConfig, LossModel};
use cairn_store::mem::MemMedium;
use cairn_store::SessionStatus;
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use crate::checker::{check, Event, Violation};
use crate::scenario::{Scenario, Step};

const GAP_MS: u64 = 1_000;
const STEP_MS: u64 = 400;
/// Meshtastic header bytes added to every frame on the air.
const HEADER_LEN: u8 = 16;

struct SeededEntropy(ChaCha8Rng);

impl Entropy for SeededEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.0.fill_bytes(out);
        Ok(())
    }
}

type N = Node<MemMedium, SeededEntropy>;
type Tap = Rc<RefCell<Vec<AuditEvent>>>;

struct TapAudit(Tap);

impl Audit for TapAudit {
    fn event(&mut self, event: AuditEvent) {
        self.0.borrow_mut().push(event);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub sent: u64,
    pub delivered: u64,
    pub capped: u64,
    pub send_errors: u64,
    pub reboots: u64,
    pub power_losses: u64,
    pub frames: u64,
    /// Drain rounds (one message per side each) before both had heard the other.
    pub drain_rounds: u64,
}

pub struct Outcome {
    pub events: Vec<Event>,
    pub violations: Vec<Violation>,
    pub stats: Stats,
    /// Human-readable trace; filled only when `verbose`.
    pub log: Vec<String>,
}

fn fp(n: u8) -> Fingerprint {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

fn name(side: usize) -> char {
    if side == 0 {
        'I'
    } else {
        'R'
    }
}

fn radio() -> Option<(LoraParams, u8)> {
    Some((
        LoraParams {
            sf: 9,
            bw_hz: 125_000,
            cr: 1,
            preamble_symbols: 8,
            crc_on: true,
            explicit_header: true,
        },
        HEADER_LEN,
    ))
}

enum Op {
    Send(Vec<u8>),
    Carrier(Vec<u8>),
    Tick,
}

struct Driver {
    seed: u64,
    nodes: [Option<N>; 2],
    chans: [Channel; 2],
    taps: [Tap; 2],
    armed: [bool; 2],
    events: Vec<Event>,
    stats: Stats,
    log: Option<Vec<String>>,
    now_ms: u64,
    boots: u64,
    next_idx: [u32; 2],
    oversize_old: u64,
    arrived: u64,
}

fn channels(seed: u64, loss: LossModel, dup_ppm: u32) -> [Channel; 2] {
    let make = |d: u64| {
        Channel::new(ChannelConfig {
            loss,
            seed: seed.wrapping_add(d.wrapping_mul(0x9E37_79B9)),
            max_reorder: 2,
            duplicate_ppm: dup_ppm,
            radio: radio(),
        })
    };
    [make(1), make(2)]
}

impl Driver {
    fn say(&mut self, line: impl FnOnce() -> String) {
        if let Some(log) = self.log.as_mut() {
            log.push(line());
        }
    }

    fn boot_node(&mut self, medium: MemMedium) -> Option<(N, Vec<Output>)> {
        self.boots += 1;
        let rng =
            ChaCha8Rng::seed_from_u64(self.seed ^ self.boots.wrapping_mul(0xA5A5_A5A5_1234_5677));
        let mut config = NodeConfig::new(MESHTASTIC);
        config.boot_resync_gap_ms = GAP_MS;
        N::boot(medium, SeededEntropy(rng), config).ok()
    }

    fn transmit(&mut self, side: usize, frame: Vec<u8>) {
        self.stats.frames += 1;
        self.events.push(Event::Frame { checked: true });
        let _ = self.chans[side].send_checked(frame);
    }

    /// One call into a node, its audit events and outputs recorded. A
    /// commit failure (power loss) reboots the node from its kept medium.
    fn call(&mut self, side: usize, op: Op) -> Result<(), CoreError> {
        let peer = fp(2 - side as u8);
        let Some(node) = self.nodes[side].as_mut() else {
            return Ok(());
        };
        self.taps[side].borrow_mut().clear();
        let result = match &op {
            Op::Send(body) => node.send(&peer, body),
            Op::Carrier(frame) => Ok(node.on_carrier(frame)),
            Op::Tick => Ok(node.tick(self.now_ms)),
        };
        let audit: Vec<AuditEvent> = self.taps[side].borrow_mut().drain(..).collect();
        let mut store_failed = matches!(
            result,
            Err(CoreError::Store(_) | CoreError::Reject(_) | CoreError::Halted)
        );
        if let Ok(outputs) = &result {
            store_failed |= outputs.iter().any(|o| {
                matches!(
                    o,
                    Output::Status {
                        status: Status::StoreError,
                        ..
                    }
                )
            });
        }
        // A Sealed event of a call whose commit failed released nothing.
        let keep_sealed = result.is_ok() && !store_failed;
        for event in audit {
            match event {
                AuditEvent::Sealed {
                    session,
                    dir,
                    epoch,
                    counter,
                    ..
                } if keep_sealed => self.events.push(Event::Sealed {
                    node: side as u8,
                    session,
                    dir,
                    epoch,
                    counter,
                }),
                AuditEvent::Opened {
                    resync,
                    reopen_of_kept,
                    ..
                } => self.events.push(Event::Opened {
                    node: side as u8,
                    resync,
                    reopen_of_kept,
                }),
                _ => {}
            }
        }
        if let Op::Send(body) = &op {
            if result.is_ok() {
                self.stats.sent += 1;
                self.events.push(Event::Sent {
                    from: side as u8,
                    body: body.clone(),
                });
            }
        }
        if let Ok(outputs) = &result {
            self.handle(side, outputs);
        }
        if store_failed {
            self.reboot(side);
        }
        result.map(|_| ())
    }

    fn handle(&mut self, side: usize, outputs: &[Output]) {
        for output in outputs {
            match output {
                Output::Carrier { frame, .. } => self.transmit(side, frame.clone()),
                Output::Deliver { body, .. } => {
                    self.stats.delivered += 1;
                    self.events.push(Event::Delivered {
                        to: side as u8,
                        body: body.clone(),
                    });
                    let text = String::from_utf8_lossy(body)
                        .trim_end_matches('~')
                        .trim_end()
                        .to_string();
                    self.say(|| format!("      {} receives  {text}", name(side)));
                }
                Output::Status { status, .. } => {
                    if matches!(status, Status::RePairInPerson | Status::SessionLost) {
                        self.events.push(Event::Halted { node: side as u8 });
                    }
                }
            }
        }
    }

    fn reboot(&mut self, side: usize) {
        self.stats.reboots += 1;
        if self.armed[side] {
            self.stats.power_losses += 1;
        }
        self.armed[side] = false;
        let Some(node) = self.nodes[side].take() else {
            return;
        };
        let medium = node.into_medium().reboot();
        match self.boot_node(medium) {
            Some((mut node, outputs)) => {
                node.set_audit(Box::new(TapAudit(self.taps[side].clone())));
                self.nodes[side] = Some(node);
                self.say(|| {
                    format!(
                        "      {} lost power and rebooted from its medium",
                        name(side)
                    )
                });
                self.handle(side, &outputs);
            }
            None => self.events.push(Event::BootFailed { node: side as u8 }),
        }
    }

    fn pump(&mut self) {
        let mut frames = 0u32;
        loop {
            let mut any = false;
            for d in 0..2 {
                while let Some(frame) = self.chans[d].deliver() {
                    any = true;
                    frames += 1;
                    self.arrived += 1;
                    if frames > 20_000 {
                        self.events.push(Event::Livelock);
                        return;
                    }
                    let _ = self.call(1 - d, Op::Carrier(frame));
                }
            }
            if !any {
                break;
            }
        }
    }

    fn tick_both(&mut self) {
        for side in 0..2 {
            let _ = self.call(side, Op::Tick);
        }
    }

    fn body(&mut self, side: usize, len: usize) -> Vec<u8> {
        let idx = self.next_idx[side];
        self.next_idx[side] += 1;
        let mut body = format!("{}#{idx:04} ", name(side)).into_bytes();
        while body.len() < len {
            body.push(b'~');
        }
        body
    }

    fn send_step(&mut self, side: usize, len: usize) {
        let body = self.body(side, len);
        let text = String::from_utf8_lossy(&body)
            .trim_end_matches('~')
            .trim_end()
            .to_string();
        let sent_before = self.chans[0].sent() + self.chans[1].sent();
        let arrived_before = self.arrived;
        // A send refused after a power loss is offered again once, as the
        // application would; a send at the cap is not retried.
        for attempt in 0..2 {
            match self.call(side, Op::Send(body.clone())) {
                Ok(()) => {
                    self.say(|| format!("{} sends      {text}", name(side)));
                    break;
                }
                Err(CoreError::Capped) => {
                    self.stats.capped += 1;
                    self.say(|| {
                        format!(
                            "{} cannot send {text}: waiting for the peer to be heard",
                            name(side)
                        )
                    });
                    break;
                }
                Err(error) => {
                    self.stats.send_errors += 1;
                    self.say(|| {
                        format!(
                            "{} send of {text} failed ({error:?}); nothing was sent",
                            name(side)
                        )
                    });
                    if attempt == 1 {
                        break;
                    }
                }
            }
        }
        self.pump();
        let sent = self.chans[0].sent() + self.chans[1].sent() - sent_before;
        let arrived = self.arrived - arrived_before;
        let lost = sent.saturating_sub(arrived);
        if lost > 0 {
            self.say(|| format!("      radio: {sent} frames sent, {arrived} arrived, {lost} lost"));
        }
    }

    fn run_steps(&mut self, steps: &[Step]) {
        for step in steps {
            self.now_ms += STEP_MS;
            self.tick_both();
            self.pump();
            match *step {
                Step::Send { side, len } => self.send_step(usize::from(side & 1), len),
                Step::PowerLoss { side, after, torn } => {
                    let side = usize::from(side & 1);
                    if let Some(node) = self.nodes[side].as_mut() {
                        let at = node.medium().mutations() + after;
                        node.medium_mut().fail_at(at, torn);
                        self.armed[side] = true;
                    }
                }
            }
        }
    }

    #[allow(clippy::needless_range_loop)]
    fn drain(&mut self, loss_free_seed: u64) {
        self.say(|| "-- drain: loss off, one probe each way".to_string());
        // A medium still armed to fail would break the drain: power it first.
        for side in 0..2 {
            if self.armed[side] {
                self.reboot(side);
            }
        }
        self.pump();
        self.oversize_old = self.chans[0].oversize() + self.chans[1].oversize();
        self.chans = channels(loss_free_seed, LossModel::Independent { loss_ppm: 0 }, 0);
        // Controller's ruling: spec 7.6 recovers a dead direction only through
        // traffic, so with loss off both sides alternate messages until each
        // has delivered one the peer sent after the drain began, or 128 each.
        let drain_start = self.events.len();
        for round in 0..128u64 {
            let heard = |events: &[Event], side: u8| {
                let prefix = format!("{}-d", name(usize::from(1 - side)));
                events[drain_start..].iter().any(|e| {
                    matches!(e, Event::Delivered { to, body }
                        if *to == side && body.starts_with(prefix.as_bytes()))
                })
            };
            if heard(&self.events, 0) && heard(&self.events, 1) {
                break;
            }
            self.stats.drain_rounds = round + 1;
            self.now_ms += GAP_MS;
            self.tick_both();
            self.pump();
            for side in 0..2 {
                let body = format!("{}-d{round}", name(side)).into_bytes();
                let _ = self.call(side, Op::Send(body));
                self.pump();
            }
        }
        let mut probed = [false; 2];
        for round in 0..60 {
            self.now_ms += GAP_MS;
            self.tick_both();
            self.pump();
            for side in 0..2 {
                if probed[side] {
                    continue;
                }
                let body = format!("{}-probe", name(side)).into_bytes();
                match self.call(side, Op::Send(body.clone())) {
                    Ok(()) => {
                        probed[side] = true;
                        self.events.push(Event::ProbeSent {
                            from: side as u8,
                            body,
                        });
                        // `call` recorded it as an ordinary send too.
                    }
                    Err(_) => {
                        // Capped: power both nodes so each sends its boot RESYNC.
                        if round % 3 == 2 {
                            self.reboot(0);
                            self.reboot(1);
                        }
                    }
                }
                self.pump();
            }
            if probed == [true, true] && round >= 2 {
                break;
            }
        }
        for side in 0..2 {
            if !probed[side] {
                self.events.push(Event::ProbeUnsent { from: side as u8 });
            }
        }
        self.pump();
        for side in 0..2 {
            if let Some(node) = self.nodes[side].as_ref() {
                if node
                    .sessions()
                    .iter()
                    .any(|(_, s)| matches!(s, SessionStatus::Halted | SessionStatus::Lost))
                {
                    self.events.push(Event::Halted { node: side as u8 });
                }
            }
        }
        let oversize = self.oversize_old + self.chans[0].oversize() + self.chans[1].oversize();
        self.events.push(Event::Oversize(oversize));
        self.events.push(Event::DrainEnd);
    }
}

fn session_seed(role: Role, bytes: [u8; 32]) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(bytes),
        th: [0x11; 32],
        fp_i: fp(1),
        fp_r: fp(2),
    }
}

/// Run one scenario and check it. `verbose` fills [`Outcome::log`].
#[must_use]
pub fn run(scenario: &Scenario, verbose: bool) -> Outcome {
    let mut rng = ChaCha8Rng::seed_from_u64(scenario.seed ^ 0x5345_4544_5F5F);
    let mut s0 = [0u8; 32];
    rng.fill_bytes(&mut s0);
    let mut driver = Driver {
        seed: scenario.seed,
        nodes: [None, None],
        chans: channels(scenario.seed, scenario.loss, scenario.duplicate_ppm),
        taps: [
            Rc::new(RefCell::new(Vec::new())),
            Rc::new(RefCell::new(Vec::new())),
        ],
        armed: [false; 2],
        events: Vec::new(),
        stats: Stats::default(),
        log: verbose.then(Vec::new),
        now_ms: 0,
        boots: 0,
        next_idx: [0; 2],
        oversize_old: 0,
        arrived: 0,
    };
    // Setup: both devices start from one shared test seed (the pairing
    // wiring is not built); the hello travels directly, not over the channel.
    let mut hello = Vec::new();
    for side in 0..2 {
        let Some((mut node, _)) = driver.boot_node(MemMedium::new(8, 32)) else {
            driver.events.push(Event::BootFailed { node: side as u8 });
            let violations = check(&driver.events);
            return Outcome {
                events: driver.events,
                violations,
                stats: driver.stats,
                log: driver.log.unwrap_or_default(),
            };
        };
        let (role, status) = if side == 0 {
            (Role::I, InstallStatus::Paired)
        } else {
            (Role::R, InstallStatus::Pending)
        };
        if let Ok(outputs) = node.install_session(session_seed(role, s0), status) {
            for output in outputs {
                if let Output::Carrier { frame, .. } = output {
                    hello.push(frame);
                }
            }
        }
        node.set_audit(Box::new(TapAudit(driver.taps[side].clone())));
        driver.nodes[side] = Some(node);
    }
    for frame in hello {
        let _ = driver.call(1, Op::Carrier(frame));
    }
    driver.pump();
    driver.say(|| "-- paired from a shared test seed".to_string());
    driver.run_steps(&scenario.steps);
    driver.drain(scenario.seed ^ 0xD4A1_4E00);
    let violations = check(&driver.events);
    Outcome {
        events: driver.events,
        violations,
        stats: driver.stats,
        log: driver.log.unwrap_or_default(),
    }
}

//! C9O-11 (delta review of the C9 oracle): the region's sizing rule is
//! enforced when the platform declares the region's geometry.
//!
//! Design note section 4: a region must hold `capacity + 1` live key slots,
//! one transient slot and the reclaim reserve of one sector, or a full region
//! can refuse a seal, `cancel` and the T13 erase alike, and a not-sent body
//! then outlives its retention. `OutboxConfig::region` declares the ring;
//! `Outbox::open` refuses `Config`, touching nothing, when it is too small,
//! and a region exactly at the rule runs a full outbox through every commit
//! the outbox makes, across reboots, without one refusal.
#![forbid(unsafe_code)]

use cairn_core::node::{InstallStatus, Node, NodeConfig};
use cairn_core::{FullSeed, Role, MESHTASTIC};
use cairn_delivery::{
    Carriers, DeliveryError, EntryState, Event, MessageId, Outbox, OutboxConfig, RegionGeometry,
};
use cairn_primitives::{x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

type N = Node<MemMedium, SeqEntropy>;
type O = Outbox<MemMedium>;

const FP_I: [u8; 32] = [0x51; 32];
const FP_R: [u8; 32] = [0x52; 32];

fn seed() -> FullSeed {
    let x0 = SecretBytes::new([0x6b; 32]);
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([0x5a; 32]),
        th: [0x11; 32],
        fp_i: FP_I,
        fp_r: FP_R,
        x0_public: x25519::public_key(&x0),
        x0_secret: None,
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

fn node() -> N {
    let (mut i, _) = N::boot(
        MemMedium::new(8, 32),
        SeqEntropy { next: 1 },
        NodeConfig::new(MESHTASTIC),
    )
    .unwrap();
    i.install_session(seed(), InstallStatus::Paired).unwrap();
    i
}

fn config(capacity: usize, sectors: u16, slots_per_sector: u16) -> OutboxConfig {
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.capacity = capacity;
    config.per_peer = capacity;
    config.not_sent_retention_ms = 10_000;
    config.region = Some(RegionGeometry {
        sectors,
        slots_per_sector,
    });
    config
}

fn reopen(ob: O, i: &mut N, config: OutboxConfig) -> (O, Vec<Event>) {
    match O::open(ob.into_medium().reboot(), i, config) {
        Ok(opened) => opened,
        Err(refused) => panic!("reopen: {:?}", refused.error),
    }
}

fn fill(ob: &mut O, i: &mut N, capacity: usize, round: usize) -> Vec<MessageId> {
    let ids: Vec<MessageId> = (0..capacity)
        .map(|k| {
            let body = format!("sizing round {round} entry {k}").into_bytes();
            ob.accept(i, &FP_R, &body, Carriers::MESH)
                .unwrap_or_else(|error| panic!("round {round}: accept {k}: {error:?}"))
        })
        .collect();
    let more = ob.accept(i, &FP_R, b"one too many", Carriers::MESH);
    assert_eq!(more, Err(DeliveryError::Full), "round {round}");
    ids
}

fn clean_pump(ob: &mut O, i: &mut N, now: u64, what: &str) -> Vec<Event> {
    let pumped = ob.pump(i, now);
    assert_eq!(pumped.error, None, "{what}: {pumped:?}");
    pumped.events
}

/// A declared ring below the rule: `open` refuses `Config` before it reads
/// or writes the medium, and the medium comes back.
#[test]
fn a_declared_region_below_the_sizing_rule_is_refused() {
    let mut i = node();
    for (capacity, sectors, per_sector) in [(4, 3, 2), (4, 4, 1), (6, 3, 3), (2, 2, 8), (1, 8, 0)] {
        let region = MemMedium::new(sectors, per_sector);
        let refused = match O::open(region, &mut i, config(capacity, sectors, per_sector)) {
            Ok(_) => panic!("{capacity} entries opened on {sectors} x {per_sector}"),
            Err(refused) => refused,
        };
        assert_eq!(refused.error, DeliveryError::Config);
        assert_eq!(refused.medium.mutations(), 0, "open wrote");
        assert!(refused.medium.op_log().is_empty(), "open wrote");
    }
    // The undersized geometry of `c9-a-refused-seal-backs-off-and-keeps-the-
    // resync` is refused when declared.
    let refused = O::open(MemMedium::new(3, 2), &mut i, config(8, 3, 2)).err();
    assert_eq!(refused.map(|r| r.error), Some(DeliveryError::Config));
}

/// A region exactly at the rule, kept full: every create, seal, boot commit,
/// erase, not-sent commit and T13 erase succeeds, over several rounds.
#[test]
fn a_region_at_the_sizing_rule_never_refuses_a_full_outbox() {
    for (capacity, sectors, per_sector) in [(4, 4, 2), (6, 3, 4), (8, 5, 3), (10, 4, 4), (1, 4, 1)]
    {
        let geometry = RegionGeometry {
            sectors,
            slots_per_sector: per_sector,
        };
        assert!(geometry.holds(capacity), "premise: at the rule");
        let smaller = RegionGeometry {
            sectors,
            slots_per_sector: per_sector - 1,
        };
        let fewer = RegionGeometry {
            sectors: sectors - 1,
            slots_per_sector: per_sector,
        };
        assert!(
            !smaller.holds(capacity) && !fewer.holds(capacity),
            "premise: exactly at the rule for {capacity} on {sectors} x {per_sector}"
        );
        run_full_region(capacity, sectors, per_sector);
    }
}

fn run_full_region(capacity: usize, sectors: u16, per_sector: u16) {
    let what = format!("{capacity} entries on {sectors} x {per_sector}");
    let config = config(capacity, sectors, per_sector);
    let mut i = node();
    let (mut ob, _) = O::open(MemMedium::new(sectors, per_sector), &mut i, config).unwrap();
    let mut now = 0;
    for round in 0..4 {
        // Full of queued entries; a reboot with all of them listed.
        let ids = fill(&mut ob, &mut i, capacity, round);
        let (next, recovered) = reopen(ob, &mut i, config);
        ob = next;
        assert!(recovered.is_empty(), "{what}");
        // Every one sealed, one per pump, while the region is full.
        for _ in 0..capacity {
            now += 1_000;
            clean_pump(&mut ob, &mut i, now, &what);
        }
        assert!(
            ob.entries().iter().all(|e| e.state == EntryState::Sealed),
            "{what}: round {round}: {:?}",
            ob.entries()
        );
        // A reboot re-releases them all; each is carried.
        let (next, recovered) = reopen(ob, &mut i, config);
        ob = next;
        let mut released: Vec<MessageId> = Vec::new();
        for event in &recovered {
            if let Event::Carrier { id, .. } = event {
                if !released.contains(id) {
                    released.push(*id);
                }
            }
        }
        assert_eq!(released, ids, "{what}: round {round}");
        for id in &ids {
            ob.carried(&mut i, id)
                .unwrap_or_else(|error| panic!("{what}: carried: {error:?}"));
        }
        // Full again, then every one cancelled, across a reboot.
        let ids = fill(&mut ob, &mut i, capacity, round + 100);
        let (next, _) = reopen(ob, &mut i, config);
        ob = next;
        for id in &ids {
            ob.cancel(&mut i, id)
                .unwrap_or_else(|error| panic!("{what}: cancel: {error:?}"));
        }
        assert!(ob.entries().is_empty(), "{what}");
    }
    // Full, the session deleted: every entry is committed not sent, survives
    // a reboot, and is erased at the retention bound (T5, T13).
    fill(&mut ob, &mut i, capacity, 999);
    i.delete_session(&FP_R).unwrap();
    for _ in 0..capacity {
        now += 1;
        assert_eq!(clean_pump(&mut ob, &mut i, now, &what).len(), 1, "{what}");
    }
    let (next, _) = reopen(ob, &mut i, config);
    ob = next;
    let events = clean_pump(&mut ob, &mut i, now + 10_000, &what);
    assert_eq!(events.len(), capacity, "{what}: {events:?}");
    assert!(events.iter().all(|e| matches!(e, Event::Expired { .. })));
    assert!(ob.entries().is_empty(), "{what}");
}

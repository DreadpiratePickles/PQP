//! Seeded scenarios.

use cairn_sim::{LossModel, BURSTY_20, BURSTY_40};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// One step of a conversation. `side` is 0 (I) or 1 (R).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The application sends a body of `len` bytes (at least 8).
    Send { side: u8, len: usize },
    /// Arm power loss on `side` at its `after`-th next medium mutation.
    PowerLoss { side: u8, after: u64, torn: bool },
    /// A one-way outage: every frame `lost_from` sends is lost from here
    /// until a send of the other side is refused at the send cap (spec 7.6);
    /// from that refusal on both directions carry frames again. Only
    /// [`generate_capped`] plans one.
    Outage { lost_from: u8 },
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub seed: u64,
    pub loss: LossModel,
    pub duplicate_ppm: u32,
    pub steps: Vec<Step>,
}

/// A cell of the acceptance matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    /// 0, 20 or 40.
    pub loss_pct: u32,
    pub bursty: bool,
}

impl Cell {
    #[must_use]
    pub fn loss_model(self) -> LossModel {
        match (self.loss_pct, self.bursty) {
            (20, true) => BURSTY_20,
            (40, true) => BURSTY_40,
            (pct, _) => LossModel::Independent {
                loss_ppm: pct * 10_000,
            },
        }
    }
}

/// A conversation of 20 to 120 messages, with one to four seeded power losses
/// on either node.
#[must_use]
pub fn generate(seed: u64, cell: Cell) -> Scenario {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5343_454E_4152_494F);
    let messages = 20 + (rng.next_u64() % 101) as usize;
    let losses = 1 + (rng.next_u64() % 4) as usize;
    let mut at: Vec<usize> = (0..losses)
        .map(|_| (rng.next_u64() % messages as u64) as usize)
        .collect();
    at.sort_unstable();
    let mut steps = Vec::new();
    for m in 0..messages {
        for _ in at.iter().filter(|&&i| i == m) {
            steps.push(Step::PowerLoss {
                side: (rng.next_u64() & 1) as u8,
                after: rng.next_u64() % 10,
                torn: rng.next_u64() & 1 == 1,
            });
        }
        steps.push(Step::Send {
            side: (rng.next_u64() & 1) as u8,
            len: 8 + (rng.next_u64() % 90) as usize,
        });
    }
    Scenario {
        seed,
        loss: cell.loss_model(),
        duplicate_ppm: 20_000,
        steps,
    }
}

/// Sends I plans during the outage of [`generate_capped`]. The cap (spec
/// 7.6) refuses a user frame in block 240 beyond the largest block R has
/// acknowledged; with nothing heard from R that is 240 blocks of 32 entries
/// (7,680), so 8,000 reach it with room to spare. The sends left once the cap
/// is reached are refused until it is released, then go on as usual.
pub const CAPPED_SENDS: usize = 8_000;

/// `count` sends, each from a seeded side with a seeded length.
fn two_way(rng: &mut ChaCha8Rng, steps: &mut Vec<Step>, count: usize) {
    for _ in 0..count {
        steps.push(Step::Send {
            side: (rng.next_u64() & 1) as u8,
            len: 8 + (rng.next_u64() % 90) as usize,
        });
    }
}

/// A conversation in which I reaches the send cap and recovers (U11). No
/// loss, no power loss. A short two-way prelude; then a one-way outage that
/// loses every frame R sends ([`Step::Outage`]) while I sends
/// [`CAPPED_SENDS`] messages, so I never hears an acknowledgement and its
/// sends are refused at the cap; the outage ends at the first refusal; then a
/// two-way tail and the drain. R plans no send during the outage, so every
/// message accepted from either side has its frames carried.
#[must_use]
pub fn generate_capped(seed: u64) -> Scenario {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x4341_5050_4544_0000);
    let mut steps = Vec::new();
    let prelude = 4 + (rng.next_u64() % 9) as usize;
    two_way(&mut rng, &mut steps, prelude);
    steps.push(Step::Outage { lost_from: 1 });
    for _ in 0..CAPPED_SENDS {
        steps.push(Step::Send {
            side: 0,
            len: 8 + (rng.next_u64() % 90) as usize,
        });
    }
    let tail = 10 + (rng.next_u64() % 21) as usize;
    two_way(&mut rng, &mut steps, tail);
    Scenario {
        seed,
        loss: LossModel::Independent { loss_ppm: 0 },
        duplicate_ppm: 20_000,
        steps,
    }
}

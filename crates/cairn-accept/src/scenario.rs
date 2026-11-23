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

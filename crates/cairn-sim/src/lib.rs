#![forbid(unsafe_code)]
//! Seeded, deterministic simulator of a lossy radio channel: independent or burst
//! loss, duplicates, bounded reordering and airtime accounting. Uses the standard
//! library; every other Cairn crate is `no_std`.

use std::collections::VecDeque;

use cairn_airtime::{time_on_air_us, LoraParams};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

const PPM: u64 = 1_000_000;
/// Largest LoRa PHY payload in bytes.
const MAX_PHY_PAYLOAD: usize = 255;

/// How frames are lost. Probabilities are parts per million.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossModel {
    Independent {
        loss_ppm: u32,
    },
    /// Two-state Markov channel, starting in the good state. The state moves, then
    /// the frame is lost with the probability of the new state.
    GilbertElliott {
        good_to_bad_ppm: u32,
        bad_to_good_ppm: u32,
        loss_good_ppm: u32,
        loss_bad_ppm: u32,
    },
}

/// Mean loss 1/6 and mean lost run of 4 frames.
pub const BURSTY_16: LossModel = LossModel::GilbertElliott {
    good_to_bad_ppm: 50_000,
    bad_to_good_ppm: 250_000,
    loss_good_ppm: 0,
    loss_bad_ppm: 1_000_000,
};

#[derive(Debug, Clone, Copy)]
pub struct ChannelConfig {
    pub loss: LossModel,
    pub seed: u64,
    /// No delivered frame is overtaken by more than this many later delivered frames.
    pub max_reorder: usize,
    pub duplicate_ppm: u32,
    /// Radio and carrier header bytes added to every frame. `None` means no airtime
    /// accounting and no size limit. Invalid radio parameters make every frame count
    /// as oversize (sent, lost, zero airtime) rather than panic.
    pub radio: Option<(LoraParams, u8)>,
}

struct Held {
    frame: Vec<u8>,
    /// Delivered frames sent after this one that were released before it.
    overtaken: usize,
}

pub struct Channel {
    config: ChannelConfig,
    rng: ChaCha8Rng,
    in_bad_state: bool,
    /// Frames waiting to be released, oldest first.
    held: Vec<Held>,
    ready: VecDeque<Vec<u8>>,
    sent_since_deliver: bool,
    sent: u64,
    airtime_us: u64,
    oversize: u64,
}

impl Channel {
    pub fn new(config: ChannelConfig) -> Self {
        Self {
            rng: ChaCha8Rng::seed_from_u64(config.seed),
            config,
            in_bad_state: false,
            held: Vec::new(),
            ready: VecDeque::new(),
            sent_since_deliver: false,
            sent: 0,
            airtime_us: 0,
            oversize: 0,
        }
    }

    fn chance(&mut self, ppm: u32) -> bool {
        self.rng.next_u64() % PPM < u64::from(ppm)
    }

    fn is_lost(&mut self) -> bool {
        match self.config.loss {
            LossModel::Independent { loss_ppm } => self.chance(loss_ppm),
            LossModel::GilbertElliott {
                good_to_bad_ppm,
                bad_to_good_ppm,
                loss_good_ppm,
                loss_bad_ppm,
            } => {
                let flip = if self.in_bad_state {
                    bad_to_good_ppm
                } else {
                    good_to_bad_ppm
                };
                if self.chance(flip) {
                    self.in_bad_state = !self.in_bad_state;
                }
                let loss_ppm = if self.in_bad_state {
                    loss_bad_ppm
                } else {
                    loss_good_ppm
                };
                self.chance(loss_ppm)
            }
        }
    }

    /// Charges airtime. Returns false when the frame cannot be sent at all.
    fn charge_airtime(&mut self, frame_len: usize) -> bool {
        let Some((params, header_len)) = self.config.radio else {
            return true;
        };
        let phy_len = usize::from(header_len) + frame_len;
        let airtime = u8::try_from(phy_len)
            .ok()
            .filter(|&len| usize::from(len) <= MAX_PHY_PAYLOAD)
            .and_then(|len| time_on_air_us(&params, len).ok());
        match airtime {
            Some(us) => {
                self.airtime_us = self.airtime_us.saturating_add(us);
                true
            }
            None => {
                self.oversize += 1;
                false
            }
        }
    }

    pub fn send(&mut self, frame: Vec<u8>) {
        self.sent += 1;
        self.sent_since_deliver = true;
        if !self.charge_airtime(frame.len()) {
            return;
        }
        if self.is_lost() {
            return;
        }
        if self.chance(self.config.duplicate_ppm) {
            self.held.push(Held {
                frame: frame.clone(),
                overtaken: 0,
            });
        }
        self.held.push(Held {
            frame,
            overtaken: 0,
        });
        while self.held.len() > self.config.max_reorder {
            self.release_one();
        }
    }

    /// Moves one held frame to the ready queue. A frame that has already been
    /// overtaken `max_reorder` times is released first, which keeps the bound.
    fn release_one(&mut self) {
        let index = if self.held[0].overtaken >= self.config.max_reorder {
            0
        } else {
            (self.rng.next_u64() % self.held.len() as u64) as usize
        };
        for older in &mut self.held[..index] {
            older.overtaken += 1;
        }
        let released = self.held.remove(index);
        self.ready.push_back(released.frame);
    }

    /// Next delivered frame, or `None` when nothing is waiting. Frames held for
    /// reordering come out once `send` has not been called since the previous `deliver`.
    pub fn deliver(&mut self) -> Option<Vec<u8>> {
        let sent_since_last = std::mem::replace(&mut self.sent_since_deliver, false);
        if self.ready.is_empty() && !sent_since_last && !self.held.is_empty() {
            self.release_one();
        }
        self.ready.pop_front()
    }

    pub fn sent(&self) -> u64 {
        self.sent
    }

    /// Airtime of every sent frame in microseconds; 0 when `radio` is `None`.
    pub fn airtime_us(&self) -> u64 {
        self.airtime_us
    }

    /// Frames that did not fit in 255 PHY bytes, or whose radio parameters are invalid.
    pub fn oversize(&self) -> u64 {
        self.oversize
    }
}

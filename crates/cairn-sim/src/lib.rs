#![forbid(unsafe_code)]
//! Seeded, deterministic simulator of a lossy radio channel: independent or burst
//! loss, duplicates, bounded reordering and airtime accounting. Uses the standard
//! library; every other Cairn crate is `no_std`.
//!
//! Loss, duplication and reordering draw from three independent ChaCha8 streams
//! derived from the seed. Which frames are lost depends only on the seed, the loss
//! model and the send count; which are duplicated, only on the seed, `duplicate_ppm`
//! and the send count. Delivery order does depend on how sends and delivers are
//! interleaved: a frame can only be overtaken by frames sent before it is delivered.
//!
//! A caller must assert that [`Channel::oversize`] is zero after every run: a frame
//! that does not fit is counted there and otherwise looks like an ordinary loss.
//! Carriers whose frames exceed the 255-byte LoRa PHY limit (the specification's
//! Reticulum profile uses 276-byte chunk frames) cannot be simulated by this crate
//! as it stands.

pub mod phone;

use std::collections::VecDeque;

use cairn_airtime::{time_on_air_us, LoraParams};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// Stream tags XORed into the seed; each stream is `seed_from_u64(seed ^ tag)`.
const LOSS_STREAM_TAG: u64 = 0x4C4F_5353_5F5F_5F31;
const DUPLICATE_STREAM_TAG: u64 = 0x4455_504C_5F5F_5F32;
const REORDER_STREAM_TAG: u64 = 0x5245_4F52_445F_5F33;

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

/// Mean loss 1/5 and mean lost run of 4 frames. Stationary loss is
/// g / (g + b) with g = `good_to_bad_ppm` = 62_500 and b = `bad_to_good_ppm` =
/// 250_000: 62_500 / 312_500 = 0.2.
pub const BURSTY_20: LossModel = LossModel::GilbertElliott {
    good_to_bad_ppm: 62_500,
    bad_to_good_ppm: 250_000,
    loss_good_ppm: 0,
    loss_bad_ppm: 1_000_000,
};

/// Mean loss 2/5 and mean lost run of 4 frames. Stationary loss is g / (g + b)
/// with g = 166_667 and b = 250_000: 166_667 / 416_667 = 0.4 (to 6 digits).
pub const BURSTY_40: LossModel = LossModel::GilbertElliott {
    good_to_bad_ppm: 166_667,
    bad_to_good_ppm: 250_000,
    loss_good_ppm: 0,
    loss_bad_ppm: 1_000_000,
};

/// A configuration field in parts per million is above 1,000,000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    PpmOutOfRange,
}

/// The frame does not fit in 255 PHY bytes, or the radio parameters are invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Oversize;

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
    loss_rng: ChaCha8Rng,
    duplicate_rng: ChaCha8Rng,
    reorder_rng: ChaCha8Rng,
    in_bad_state: bool,
    /// Frames waiting to be released, oldest first.
    held: Vec<Held>,
    ready: VecDeque<Vec<u8>>,
    sent: u64,
    airtime_us: u64,
    oversize: u64,
}

impl Channel {
    pub fn new(config: ChannelConfig) -> Self {
        Self {
            loss_rng: ChaCha8Rng::seed_from_u64(config.seed ^ LOSS_STREAM_TAG),
            duplicate_rng: ChaCha8Rng::seed_from_u64(config.seed ^ DUPLICATE_STREAM_TAG),
            reorder_rng: ChaCha8Rng::seed_from_u64(config.seed ^ REORDER_STREAM_TAG),
            config,
            in_bad_state: false,
            held: Vec::new(),
            ready: VecDeque::new(),
            sent: 0,
            airtime_us: 0,
            oversize: 0,
        }
    }

    /// Like [`Channel::new`], but rejects any ppm field above 1,000,000.
    pub fn try_new(config: ChannelConfig) -> Result<Self, ConfigError> {
        let loss_ppms = match config.loss {
            LossModel::Independent { loss_ppm } => [loss_ppm, 0, 0, 0],
            LossModel::GilbertElliott {
                good_to_bad_ppm,
                bad_to_good_ppm,
                loss_good_ppm,
                loss_bad_ppm,
            } => [
                good_to_bad_ppm,
                bad_to_good_ppm,
                loss_good_ppm,
                loss_bad_ppm,
            ],
        };
        let all_ppm = loss_ppms.iter().chain([&config.duplicate_ppm]);
        if all_ppm.into_iter().any(|&ppm| u64::from(ppm) > PPM) {
            return Err(ConfigError::PpmOutOfRange);
        }
        Ok(Self::new(config))
    }

    fn chance(rng: &mut ChaCha8Rng, ppm: u32) -> bool {
        rng.next_u64() % PPM < u64::from(ppm)
    }

    fn is_lost(&mut self) -> bool {
        match self.config.loss {
            LossModel::Independent { loss_ppm } => Self::chance(&mut self.loss_rng, loss_ppm),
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
                if Self::chance(&mut self.loss_rng, flip) {
                    self.in_bad_state = !self.in_bad_state;
                }
                let loss_ppm = if self.in_bad_state {
                    loss_bad_ppm
                } else {
                    loss_good_ppm
                };
                Self::chance(&mut self.loss_rng, loss_ppm)
            }
        }
    }

    /// Airtime of a frame in microseconds; 0 without a radio. `None` when the frame
    /// cannot be sent at all.
    fn airtime_of(&self, frame_len: usize) -> Option<u64> {
        let Some((params, header_len)) = self.config.radio else {
            return Some(0);
        };
        let phy_len = usize::from(header_len) + frame_len;
        u8::try_from(phy_len)
            .ok()
            .filter(|&len| usize::from(len) <= MAX_PHY_PAYLOAD)
            .and_then(|len| time_on_air_us(&params, len).ok())
    }

    /// Like [`Channel::send`], but a frame that does not fit is refused: it is not
    /// counted as sent or lost, draws no random numbers and is never delivered. It
    /// is counted by [`Channel::oversize`].
    pub fn send_checked(&mut self, frame: Vec<u8>) -> Result<(), Oversize> {
        if self.airtime_of(frame.len()).is_none() {
            self.oversize += 1;
            return Err(Oversize);
        }
        self.send(frame);
        Ok(())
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
        // Draw both decisions for every send, whatever happens to the frame, so the
        // loss and duplicate realizations depend only on the send count.
        let is_lost = self.is_lost();
        let is_duplicated = Self::chance(&mut self.duplicate_rng, self.config.duplicate_ppm);
        if !self.charge_airtime(frame.len()) || is_lost {
            return;
        }
        if is_duplicated {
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
            (self.reorder_rng.next_u64() % self.held.len() as u64) as usize
        };
        for older in &mut self.held[..index] {
            older.overtaken += 1;
        }
        let released = self.held.remove(index);
        self.ready.push_back(released.frame);
    }

    /// Next delivered frame. When nothing is ready, one held frame is released from
    /// the reorder buffer; `None` only when nothing at all is waiting.
    pub fn deliver(&mut self) -> Option<Vec<u8>> {
        if self.ready.is_empty() && !self.held.is_empty() {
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

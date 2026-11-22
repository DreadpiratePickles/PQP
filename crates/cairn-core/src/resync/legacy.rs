//! M2's resync sender state and receiver window, moved verbatim from
//! `resync.rs` by the F0 oracle author (rebuild plan 2026-11-21, 1.6 "The
//! legacy move", B4).
//!
//! Not an oracle file: F0 Stage D may change it only to wire it. M3 deletes it.
//! The items stay `pub` and re-exported at the crate root (not `pub(crate)` as
//! the plan says), because `crates/cairn-core/tests/resync.rs`,
//! `review_m2_fix.rs` and `conformance/tests/m2_constants.rs` on `main` still
//! import `ResyncSend`, `ResyncWindow` and `ResyncAccept` from the root and
//! their retirement (task C0) is parked for the owner. `ResyncRule` is not
//! here: the new `resync::ResyncRule` has the same seven variants.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use super::{resync_entry, ResyncRule};
use crate::chain::MAX_BLOCK;
use crate::frame::Entry;

/// User traffic must not enter block `j >= A + 240`.
pub const USER_AHEAD: u32 = 239;
/// A fresh RESYNC while capped may announce up to `A + 255`.
pub const RESYNC_AHEAD: u32 = 255;
/// Rule (c): the peer's receive block is this far past our last report.
pub const STALE_BLOCKS: u32 = 64;
/// Tags are held from the floor through `b + 256`.
pub const WINDOW_REACH: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResyncAccept {
    Fresh,
    RetransmissionOfKept,
    Unknown,
}

pub struct ResyncSend {
    /// Largest `ack_block` whose `ack_epoch` is our sending epoch. 0 at epoch start.
    a: u32,
    /// `ack_block` of the last RESYNC we sent. 0 until the first one.
    last_report: u32,
    last_frame: Option<Vec<u8>>,
    capped: bool,
    capped_announced: bool,
    boot_due: bool,
    hello_due: bool,
    reply_due: bool,
    peer_behind: bool,
}

impl ResyncSend {
    pub fn new() -> Self {
        Self {
            a: 0,
            last_report: 0,
            last_frame: None,
            capped: false,
            capped_announced: false,
            boot_due: false,
            hello_due: false,
            reply_due: false,
            peer_behind: false,
        }
    }

    pub fn ack_floor(&self) -> u32 {
        self.a
    }

    pub fn last_report(&self) -> u32 {
        self.last_report
    }

    pub fn is_capped(&self) -> bool {
        self.capped
    }

    /// `flags` byte. Every RESYNC sent while capped carries 0x01.
    pub fn flag_byte(&self) -> u8 {
        u8::from(self.capped)
    }

    pub fn mark_boot(&mut self) {
        self.boot_due = true;
    }

    pub fn mark_hello(&mut self) {
        self.hello_due = true;
    }

    pub fn mark_capped(&mut self) {
        if !self.capped {
            self.capped = true;
            self.capped_announced = false;
        }
    }

    pub fn mark_reply(&mut self) {
        self.reply_due = true;
    }

    /// Rule (g): the peer's report of our sending epoch says we are at least two blocks ahead.
    pub fn note_peer_behind(&mut self, our_block: u32, their_ack: u32, epochs_match: bool) {
        if epochs_match && our_block >= their_ack.saturating_add(2) {
            self.peer_behind = true;
        }
    }

    pub fn on_peer_ack(&mut self, ack_epoch: u32, ack_block: u32, sending_epoch: u32) {
        if ack_epoch == sending_epoch && ack_block > self.a {
            self.a = ack_block;
        }
    }

    /// Drop the capped flag once a user block is allowed again.
    pub fn relax_cap(&mut self, next_user_block: u32) {
        if self.capped && self.may_enter(next_user_block, false) {
            self.capped = false;
            self.capped_announced = false;
        }
    }

    /// `false` when the block is past the send cap or past `2^19 - 1`.
    pub fn may_enter(&self, block: u32, for_fresh_resync: bool) -> bool {
        if block >= MAX_BLOCK {
            return false;
        }
        let ahead = if for_fresh_resync {
            RESYNC_AHEAD
        } else {
            USER_AHEAD
        };
        block <= self.a.saturating_add(ahead)
    }

    pub fn due(
        &self,
        at_block_start: bool,
        heard_peer_since_block_start: bool,
        recv_block: u32,
    ) -> Option<ResyncRule> {
        if self.boot_due && at_block_start {
            return Some(ResyncRule::Boot);
        }
        if self.hello_due && at_block_start {
            return Some(ResyncRule::Hello);
        }
        if self.reply_due {
            return Some(ResyncRule::Reply);
        }
        if self.capped && !self.capped_announced {
            return Some(ResyncRule::Capped);
        }
        let stale = recv_block >= self.last_report.saturating_add(STALE_BLOCKS);
        if at_block_start && self.peer_behind {
            return Some(ResyncRule::PeerBehind);
        }
        if stale {
            return Some(ResyncRule::ReportStale);
        }
        if at_block_start && !heard_peer_since_block_start {
            return Some(ResyncRule::QuietBlock);
        }
        None
    }

    pub fn note_sent(&mut self, rule: ResyncRule, ack_block: u32, frame: Vec<u8>) {
        self.last_report = ack_block;
        self.last_frame = Some(frame);
        match rule {
            ResyncRule::Boot => self.boot_due = false,
            ResyncRule::Hello => self.hello_due = false,
            ResyncRule::Reply => self.reply_due = false,
            ResyncRule::Capped => self.capped_announced = true,
            ResyncRule::PeerBehind => self.peer_behind = false,
            ResyncRule::QuietBlock | ResyncRule::ReportStale => {}
        }
    }

    /// Byte-identical retransmission of the latest RESYNC, used while capped.
    pub fn retransmit(&self) -> Option<&[u8]> {
        self.last_frame.as_deref()
    }
}

impl Default for ResyncSend {
    fn default() -> Self {
        Self::new()
    }
}

pub struct ResyncWindow {
    b: u32,
    floor: u32,
    last_accepted: Option<u32>,
    kept_block: Option<u32>,
    kept: Option<Entry>,
    rsk: SecretBytes<32>,
}

impl ResyncWindow {
    pub fn new(receive_block: u32, rsk: SecretBytes<32>) -> Self {
        let mut window = Self {
            b: 0,
            floor: 1,
            last_accepted: None,
            kept_block: None,
            kept: None,
            rsk,
        };
        window.set_receive_block(receive_block);
        window
    }

    pub fn set_receive_block(&mut self, b: u32) {
        self.b = b;
        let base = self.last_accepted.map(|j| b.max(j)).unwrap_or(b);
        let floor = base.saturating_add(1);
        if floor > self.floor {
            self.floor = floor;
        }
    }

    pub fn floor(&self) -> u32 {
        self.floor
    }

    pub fn tags(&self) -> Vec<([u8; 4], u32)> {
        let end = self.b.saturating_add(WINDOW_REACH);
        let mut out = Vec::new();
        let mut block = self.floor;
        while block <= end && block < MAX_BLOCK {
            out.push((resync_entry(&self.rsk, block).tag(), block));
            block = block.saturating_add(1);
        }
        if let Some(kept) = self.kept_block {
            if !out.iter().any(|(_, block)| *block == kept) && kept < MAX_BLOCK {
                out.push((resync_entry(&self.rsk, kept).tag(), kept));
            }
        }
        out
    }

    pub fn entry(&self, block: u32) -> Entry {
        resync_entry(&self.rsk, block)
    }

    pub fn accept(&mut self, block: u32) -> ResyncAccept {
        if self.kept_block == Some(block) {
            return ResyncAccept::RetransmissionOfKept;
        }
        let end = self.b.saturating_add(WINDOW_REACH);
        if block < self.floor || block > end || block >= MAX_BLOCK {
            return ResyncAccept::Unknown;
        }
        self.last_accepted = Some(block);
        self.floor = block.saturating_add(1);
        self.kept = Some(resync_entry(&self.rsk, block));
        self.kept_block = Some(block);
        ResyncAccept::Fresh
    }

    pub fn drop_kept(&mut self) {
        self.kept = None;
        self.kept_block = None;
    }

    pub fn kept_block(&self) -> Option<u32> {
        self.kept_block
    }
}

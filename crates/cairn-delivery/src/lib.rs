#![no_std]
#![forbid(unsafe_code)]
//! The persistent outbox (plan unit U6, ruling R7-C9): the holder of ruling
//! R7-37 for every message the application gives it.
//!
//! **Unreviewed and unaudited.** No human cryptographer has reviewed this
//! crate or the Cairn specification under it (gate G3).
//!
//! The design is `stages/00_design/output/u6_outbox_design.md`; "T1" to
//! "T13", "O1" and "O2" below are its state machine rows and commit rules.
//! An [`Outbox`] keeps each message as one entry on a flash region of its
//! own, through an unchanged `cairn_store::Store`, so a message survives a
//! power loss (R7-37 (v), first branch). It commits an entry before the core
//! is asked for a frame (O1), commits the frames the core released before it
//! hands them to the platform (O2), and after a power loss re-releases those
//! frames byte-identically instead of asking the core again, so the receiver
//! delivers each body at most once (§7.4 line 581, M2 line 613). It never
//! asks the core twice for one entry once a frame of it may be on air.
//!
//! What it does not give: delivery (no receipt; LoRa loses frames), secrecy
//! of a waiting or not-sent body against whoever holds the device (the
//! region's wrapping keys are on the same flash; `docs/pq-claims.md` P10),
//! and detection of a region written back (P7): a rolled-back entry is
//! offered again and delivered a second time under a new counter.
//!
//! Randomness: the outbox draws nothing itself. Its store calls that draw go
//! through the node's six holder methods (`Node::holder_boot` and the rest),
//! which use the node's checked source and refuse while `Node::rng_ok` is
//! false (ruling R7-C9 item 8). This crate never holds or names that source.

extern crate alloc;

mod outbox;
mod record;

use alloc::vec::Vec;
use cairn_core::node::Output;
use cairn_core::{Fingerprint, Profile};
use cairn_store::StoreError;
use zeroize::Zeroize;

pub use outbox::Outbox;

/// One store row per entry: the store's row limit, the contact limit of
/// specification line 62 (design note section 4).
pub const MAX_ENTRIES: usize = cairn_store::MAX_SESSIONS;

/// Default retention of a not-sent entry: 72 hours of the node's clock
/// (design note section 7, C9O-4).
pub const NOT_SENT_RETENTION_MS: u64 = 72 * 3_600_000;

/// Default `capacity` (design note section 4).
pub const DEFAULT_CAPACITY: usize = 32;
/// Default `per_peer` (design note section 4).
pub const DEFAULT_PER_PEER: usize = 8;
/// Default first backoff (design note section 2, the retry bound).
pub const DEFAULT_RETRY_BASE_MS: u64 = 1_000;
/// Default backoff ceiling: one hour, the ceiling of the §7.6 reply limiter
/// (line 606).
pub const DEFAULT_RETRY_MAX_MS: u64 = 3_600_000;

/// The fixed part of a DATA_RK plaintext: `ratchet_pk` 32 and `absorb` 1,
/// "Total: 33" (§7.1 "Frame: DATA_RK plaintext", line 516 of
/// `docs/spec/cairn-wire-v0.3.md`, SHA-256
/// 24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894). Any
/// send may have to carry a proposal (R7-11), so a body must fit beside it.
const DATA_RK_FIXED: usize = 32 + 1;

/// The application type byte of every user body (R7-C8): "Total: 1"
/// (draft §7.8 "Frame: application message", line 32 of
/// `docs/spec-drafts/v0.4/capabilities.md`, SHA-256
/// a3df2a69cecc04a9c2d4373086245efdb844106c2773733e425308d7985cde73).
const APP_TYPE_LEN: usize = 1;

/// The application's handle of one entry: 16 bytes from the node's checked
/// source at accept. Never sent on air.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MessageId(pub [u8; 16]);

/// The carriers that may carry an entry. Only [`Carriers::MESH`] exists; any
/// other bit is refused at accept (O-9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Carriers(u8);

impl Carriers {
    /// The node's §12 profile carrier.
    pub const MESH: Carriers = Carriers(0x01);

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Any bits; `accept` refuses unknown ones.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Carriers {
        Carriers(bits)
    }
}

/// The key ring of an outbox region as the platform built it: `sectors`
/// erase sectors of `slots_per_sector` key locations (C9O-11). The outbox
/// cannot read it through `cairn_store::Medium`; the platform declares it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RegionGeometry {
    pub sectors: u16,
    pub slots_per_sector: u16,
}

impl RegionGeometry {
    /// The sizing rule for `capacity` entries (C9B-1, replacing the rule of
    /// C9O-11): `sectors >= capacity + 5`, and at least one slot per sector.
    ///
    /// Why sectors and not slots. The ring keeps one sector's worth of erased
    /// locations in reserve and reclaims when it falls below that
    /// (`cairn_store::mem::MemMedium`, `keep_reserve`). A sector with nothing
    /// live in it is erased with no copy. Otherwise a sector's live slots are
    /// copied out first, and the ring may start such a copy with exactly as
    /// many erased locations as it needs. One torn copy then leaves no room
    /// to finish it, and the region never opens again (C9B-1). Spare slots
    /// do not prevent this, because the reserve that triggers a reclaim is
    /// one sector whatever the size: a region with two sectors' worth of
    /// spare slots still wedged (`tests/sizing_power.rs`, 34,064 runs, one
    /// wedge). What prevents it is that a sector with nothing live always
    /// exists when a reclaim is due, so no copy is ever needed. Live slots
    /// occupy at most `capacity + 3` sectors: `capacity + 1` records (one
    /// per entry and the global record), the transient slot of a commit, and
    /// what one power loss leaves (a record's next slot written before its
    /// old one was destroyed, a torn slot, or the half-programmed slots of a
    /// torn sector erase, all in one sector). Two more sectors with nothing
    /// live hold, while at most one sector's worth of locations is erased,
    /// at least one destroyed slot, so one of them can be erased.
    ///
    /// The rule is derived for the store's medium as `MemMedium` models it
    /// and shown on it (`tests/sizing_power.rs`; the build review's sweep in
    /// `stages/02_build/loop/c9/progress.md`). A real flash medium with
    /// another reclaim has to be checked again (Phase 3). One power loss at
    /// a time: a second one inside the recovery boot is not covered.
    #[must_use]
    pub fn holds(&self, capacity: usize) -> bool {
        self.slots_per_sector >= 1 && usize::from(self.sectors) >= capacity.saturating_add(5)
    }
}

/// The outbox's bounds and timings (design note 9.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutboxConfig {
    /// Entries in all, 1 to [`MAX_ENTRIES`]. `NotSent`, unreadable and
    /// `Sealed` entries count.
    pub capacity: usize,
    /// Entries of one peer, 1 to `capacity`.
    pub per_peer: usize,
    /// The longest body, at least 1.
    pub max_body: usize,
    /// The first backoff after a retryable refusal, at least 1.
    pub retry_base_ms: u64,
    /// The backoff ceiling, at least `retry_base_ms`.
    pub retry_max_ms: u64,
    /// Time of the node's clock after which a not-sent entry is erased (T13);
    /// any value, 0 erases at the first pump after it became not sent.
    pub not_sent_retention_ms: u64,
    /// The region's key ring, when the platform declares it (C9O-11, C9B-1).
    /// `Some`: [`Outbox::open`] refuses [`DeliveryError::Config`] unless
    /// [`RegionGeometry::holds`] `capacity`; such a region, on the store's
    /// in-memory medium, keeps working after any one power loss (plain or
    /// torn) at any write. `None`: nothing is checked. An undersized region
    /// can then poison the outbox on `accept` (`Unknown`, then `Poisoned`),
    /// refuse `cancel` and the T13 erase, and after a power loss refuse
    /// every later `open` (`Store(BootCommit)`): its bodies then stay on
    /// flash with no bound (C9B-2). The default is `None` only because the
    /// frozen C9 oracle opens regions without declaring them.
    pub region: Option<RegionGeometry>,
}

impl OutboxConfig {
    /// capacity 32, per_peer 8, `max_body = profile.max_frame - 21 - 33 - 1`
    /// (R7-C8: the largest user body to a peer of the same profile, the
    /// application type byte taken off, draft §7.8.4),
    /// retry_base_ms 1 000, retry_max_ms 3 600 000, not_sent_retention_ms
    /// [`NOT_SENT_RETENTION_MS`], no declared region.
    #[must_use]
    pub fn new(profile: Profile) -> Self {
        let overhead = cairn_core::frame::FRAME_OVERHEAD + DATA_RK_FIXED;
        Self {
            capacity: DEFAULT_CAPACITY,
            per_peer: DEFAULT_PER_PEER,
            max_body: profile.max_frame.saturating_sub(overhead + APP_TYPE_LEN),
            retry_base_ms: DEFAULT_RETRY_BASE_MS,
            retry_max_ms: DEFAULT_RETRY_MAX_MS,
            not_sent_retention_ms: NOT_SENT_RETENTION_MS,
            region: None,
        }
    }

    /// Every bound of the fields in range, and a declared region that holds
    /// `capacity`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        (1..=MAX_ENTRIES).contains(&self.capacity)
            && (1..=self.capacity).contains(&self.per_peer)
            && self.max_body >= 1
            && self.retry_base_ms >= 1
            && self.retry_max_ms >= self.retry_base_ms
            && self.region.is_none_or(|region| region.holds(self.capacity))
    }

    /// `min(retry_base_ms * 2^(attempts - 1), retry_max_ms)` (T4).
    pub(crate) fn backoff(&self, attempts: u32) -> u64 {
        let doublings = attempts.saturating_sub(1);
        let factor = 1u64.checked_shl(doublings).unwrap_or(u64::MAX);
        self.retry_base_ms
            .saturating_mul(factor)
            .min(self.retry_max_ms)
    }
}

/// Why an entry was not sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotSentReason {
    /// The session was deleted (Gone), or the node does not know the peer.
    NoSession,
    /// A new pairing with the peer is the send row (another `th`).
    Replaced,
    /// The session halted (§10.3).
    Halted,
    /// R7-12: the last epoch; re-pair in person.
    EpochLimit,
    /// The core refused the body's length (a profile changed between boots).
    TooLong,
    /// T10: the row's records did not load at this open, or are not version
    /// `0x01` of the outbox format. Kept, never offered, never expires.
    Unreadable,
}

/// The state of an entry as `entries()` shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntryState {
    Queued,
    Sealed,
    /// An unreadable row is `NotSent(NotSentReason::Unreadable)`.
    NotSent(NotSentReason),
}

/// One row of the outbox.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntryView {
    pub id: MessageId,
    /// 0 for an unreadable row.
    pub seq: u64,
    /// `None` for an unreadable row.
    pub peer: Option<Fingerprint>,
    /// The session generation (the pairing's `th`); `None` for an unreadable
    /// row.
    pub th: Option<[u8; 32]>,
    pub carriers: Carriers,
    pub state: EntryState,
    /// `Queued`, and `NotSent` before a seal.
    pub body_kept: bool,
    /// `Some` for `NotSent` (not unreadable).
    pub not_sent_at_ms: Option<u64>,
    /// RAM: the last pump found the session capped, at LIMIT, Pending or
    /// unavailable.
    pub waiting: bool,
    /// RAM: retryable refusals since the outbox was opened.
    pub attempts: u32,
    /// RAM: the earliest `now_ms` of the next offer after a refusal.
    pub next_retry_ms: Option<u64>,
}

/// What the platform is asked to do or show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// A frame of entry `id`: hand to the carrier in order. Call `carried(id)`
    /// once every frame of `id` has been taken.
    Carrier {
        id: MessageId,
        peer: Fingerprint,
        frame: Vec<u8>,
    },
    /// Another output of `Node::send`, unchanged: a status, or a RESYNC frame
    /// of a send whose seal failed (T2f), which the platform hands to the
    /// carrier.
    Node(Output),
    /// Shown "waiting for peer", once per episode (T3): the cap, a Pending
    /// or unavailable session, or (R7-C8) the exchange gate, K-09.
    Waiting { id: MessageId },
    /// Shown "not sent" (T5, T7).
    NotSent {
        id: MessageId,
        reason: NotSentReason,
    },
    /// T13: erased at the retention bound; shown "expired, not sent".
    Expired { id: MessageId },
}

/// What one pump did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pumped {
    pub events: Vec<Event>,
    /// An error during the pump; the events before it stand, and the pump
    /// stopped there.
    pub error: Option<DeliveryError>,
}

/// Why the outbox refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeliveryError {
    /// `OutboxConfig` out of range, or a declared region too small for
    /// `capacity`; nothing read or written.
    Config,
    /// `capacity` reached; nothing written.
    Full,
    /// `per_peer` reached; nothing written.
    PeerFull,
    BodyEmpty,
    /// Longer than `max_body`, or (R7-C8) than the peer's exchanged limit
    /// (`Node::max_user_body`); nothing written.
    BodyTooLong,
    /// Not exactly [`Carriers::MESH`].
    Carrier,
    /// The session is not available.
    NoSession,
    /// `node.rng_ok()` is false, or a draw was refused.
    Rng,
    NotFound,
    WrongState,
    /// Design note section 6, "Opening a region".
    NotAnOutbox,
    /// The call failed after the region may have changed; the outbox is
    /// poisoned and the next open decides (M1-F13).
    Unknown {
        id: MessageId,
    },
    /// The region's store refused; nothing was written.
    Store(StoreError),
    /// An earlier call poisoned the region; reboot.
    Poisoned(StoreError),
}

/// A body read back from the region. Zeroized on drop; neither `Clone` nor
/// `Debug`.
pub struct Body(Vec<u8>);

impl Body {
    /// The bytes, lent.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// `open` refused: the error and the medium, as `KeptMedium` does for the
/// store.
pub struct Refused<M> {
    pub error: DeliveryError,
    pub medium: M,
}

impl<M> core::fmt::Debug for Refused<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Refused")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_config_follows_the_design_note() {
        let config = OutboxConfig::new(cairn_core::MESHTASTIC);
        assert_eq!(config.max_body, 233 - 21 - 33 - 1);
        assert_eq!((config.capacity, config.per_peer), (32, 8));
        assert_eq!(
            (config.retry_base_ms, config.retry_max_ms),
            (1_000, 3_600_000)
        );
        assert!(config.is_valid());
    }

    #[test]
    fn backoff_doubles_to_its_ceiling() {
        let mut config = OutboxConfig::new(cairn_core::MESHTASTIC);
        config.retry_base_ms = 1_000;
        config.retry_max_ms = 8_000;
        let delays: Vec<u64> = (1..=6).map(|a| config.backoff(a)).collect();
        assert_eq!(
            delays,
            alloc::vec![1_000, 2_000, 4_000, 8_000, 8_000, 8_000]
        );
        assert_eq!(config.backoff(u32::MAX), 8_000);
        assert_eq!(config.backoff(65), 8_000);
    }

    #[test]
    fn a_config_out_of_range_is_invalid() {
        let good = OutboxConfig::new(cairn_core::MESHTASTIC);
        let cases: [fn(&mut OutboxConfig); 8] = [
            |c| c.capacity = 0,
            |c| c.capacity = MAX_ENTRIES + 1,
            |c| c.per_peer = 0,
            |c| c.per_peer = c.capacity + 1,
            |c| c.max_body = 0,
            |c| c.retry_base_ms = 0,
            |c| c.retry_max_ms = c.retry_base_ms - 1,
            |c| {
                c.region = Some(RegionGeometry {
                    sectors: 3,
                    slots_per_sector: 2,
                })
            },
        ];
        for change in cases {
            let mut config = good;
            change(&mut config);
            assert!(!config.is_valid(), "{config:?}");
        }
    }

    #[test]
    fn the_sizing_rule_counts_sectors() {
        let g = |sectors, slots_per_sector| RegionGeometry {
            sectors,
            slots_per_sector,
        };
        // C9B-1: capacity + 5 sectors, whatever their size.
        assert!(g(9, 1).holds(4));
        assert!(!g(8, 64).holds(4), "spare slots do not replace sectors");
        assert!(!g(4, 2).holds(4), "the rule of C9O-11 is not enough");
        assert!(!g(9, 0).holds(4), "no slot");
        assert!(g(69, 2).holds(MAX_ENTRIES));
        assert!(!g(68, 2).holds(MAX_ENTRIES));
        assert!(!g(8, 16).holds(DEFAULT_CAPACITY));
    }
}

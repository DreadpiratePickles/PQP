//! Storage medium and the store's public data types.
//!
//! A medium is raw flash: key slots in erase sectors, and two record slots per
//! record. The trait is the whole device. [`crate::mem::MemMedium`] is the
//! in-memory one used by tests; a device medium is a later crate.

use alloc::vec::Vec;

use crate::keyring::KEY_SLOT_LEN;

/// Contact limit (§2): sessions per node, Pending sessions included.
pub const MAX_SESSIONS: usize = 64;

/// Where a key slot was programmed. `sector` is the erase sector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SlotAddr {
    pub sector: u16,
    pub index: u16,
}

/// The two record slots of one record_id. A new generation is written to the
/// slot that does not hold the generation currently loaded (§8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordSlot {
    A,
    B,
}

impl RecordSlot {
    pub(crate) fn other(self) -> Self {
        match self {
            RecordSlot::A => RecordSlot::B,
            RecordSlot::B => RecordSlot::A,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            RecordSlot::A => 0,
            RecordSlot::B => 1,
        }
    }
}

/// The medium could not finish a program or an erase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MediumError {
    /// Power failed during this call. A later call fails the same way until
    /// the device is powered again ([`crate::mem::MemMedium::reboot`]).
    PowerLoss,
    /// No erased key location in a sector the caller allowed.
    NoErasedLocation,
    /// The address is not on this medium, or the read could not be finished.
    Io,
}

/// Why the store refused. Variants carry no key material and no plaintext.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StoreError {
    /// Skeleton placeholder. No path in this crate returns it.
    NotImplemented,
    /// The medium returned [`MediumError`].
    Medium(MediumError),
    /// No loadable generation (failure S-01).
    Lost,
    /// A record opened but its contents are not the store's encoding (S-02),
    /// or an argument cannot be stored.
    Parse,
    /// The boot commit did not finish (S-04). Not a power loss: that is
    /// [`StoreError::Medium`] with [`MediumError::PowerLoss`], so a test can
    /// reboot the medium. From `boot` it is the global record's commit and
    /// there is no store. From `load_session` and `commit_session` it is that
    /// session's commit: the session is out of service until the next boot.
    BootCommit,
    /// No session is stored at that index.
    NoSuchSession,
    /// That index is taken, or the fingerprint is already in the table.
    SessionExists,
    /// The entropy source refused a draw the store cannot skip.
    Entropy,
}

/// Per-session status stored in the global record (§8, §13).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionStatus {
    Pending,
    Paired,
    Halted,
    Lost,
}

/// Global record: one row per contact slot, plus node-wide settings.
///
/// The row index is the session index `s`. The hot record id is `2s+1` and
/// the cold record id is `2s+2`; those ids are not stored again.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SessionTable {
    pub entries: [Option<([u8; 32], SessionStatus)>; MAX_SESSIONS],
    pub settings: Vec<u8>,
}

impl SessionTable {
    /// No sessions and no settings.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            entries: [None; MAX_SESSIONS],
            settings: Vec::new(),
        }
    }
}

/// What boot did besides returning a store.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BootReport {
    /// Sessions marked lost because their hot or cold record did not load (S-01, S-02).
    pub lost_sessions: Vec<u8>,
    /// Record ids destroyed because the global record does not list them.
    pub destroyed_unlisted: Vec<u16>,
    /// Sessions whose boot commit failed for a reason other than a power loss
    /// (S-04). They are not lost: nothing is sent or accepted for them until a
    /// later boot commits them. [`crate::Store::load_session`] and
    /// [`crate::Store::commit_session`] return [`StoreError::BootCommit`].
    pub unavailable_sessions: Vec<u8>,
}

/// Raw flash the store programs. Methods return the medium's own error and
/// never panic. `write_record` erases that record slot before programming it.
pub trait Medium {
    /// Every programmed key location, valid or not. Erased locations are omitted.
    ///
    /// The result holds every wrapping key on the device. The store wipes the
    /// `Vec` it receives as soon as it has used it. An implementation must
    /// allocate the `Vec` once at its final size (a growing `Vec` leaves
    /// unwiped copies behind) and must keep no other copy.
    fn key_slots(&self) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>;

    /// Program `bytes` into an erased location. When `not_in_sector_of` is
    /// `Some`, the location is not in that slot's erase sector (§8).
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError>;

    /// [`Medium::write_key_slot`] with a second, weaker wish. `not_in_sector_of`
    /// is the rule of §8 and is never broken. When the ring has an erased
    /// location that satisfies it and is also outside the erase sector of
    /// `prefer_not_in_sector_of`, that location is used.
    ///
    /// Boot uses it when it loaded a generation G below the highest key H:
    /// the new slot must not share a sector with H (the slot it supersedes)
    /// and should not share one with G, the only loadable generation. A ring
    /// of two sectors cannot grant the wish. The default ignores it.
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        let _ = prefer_not_in_sector_of;
        self.write_key_slot(bytes, not_in_sector_of)
    }

    /// Destroy the key at `at` so a dump no longer contains it (§8).
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError>;

    /// Record ids that still have a programmed record slot.
    fn record_ids(&self) -> Vec<u16>;

    /// Bytes last programmed into that record slot, if any.
    fn read_record(&self, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>>;

    /// Erase the slot, then program `bytes`.
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError>;

    /// Make the record slot unreadable.
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError>;
}

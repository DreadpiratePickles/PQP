//! First boot and every later boot (§8 steps 1 to 3).
//!
//! Boot loads the highest generation that opens, commits it as one past the
//! highest valid key (so a generation is never sealed twice), and only then
//! destroys older and invalid key slots. A session that does not load is lost
//! for this boot only: nothing of it is written or destroyed, and the next
//! boot determines it again (R7-20). Record ids the global record does not
//! list are destroyed.
//!
//! A medium read error is not a lost record and not an invalid or erased slot
//! (R7-22 ii). In the key ring or the global record it stops the boot, at
//! whatever point of the boot the read was made (a session's scan, boot
//! commit or clean-up included), and nothing is written after it; in one
//! session's record slots it takes that session out of service. A boot that
//! saw a read error destroys nothing in boot step 3, and `format` wipes
//! nothing unless every read succeeded (R7-21).

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use core::cell::Cell;

use crate::commit::{
    advance_lent, claims_record, destroy_slots, write_initial, LoadedKey, LoadedSession, StepError,
};
use crate::keyring::{copy_key, decode_slot};
use crate::medium::{Medium, MediumError, RecordSlot, SecretSettings, SessionTable};
use crate::record::{self, cold_id, hot_id, GLOBAL_ID};
use crate::wipe::{is_blank, KeySlots, SecretBuf};
use crate::{BootReport, SlotAddr, Store, StoreError, KEY_SLOT_LEN, MAX_SESSIONS};

/// A failed [`Store::format`] or [`Store::boot`] that still holds the medium.
///
/// The specified functions drop the medium on error. Real flash outlives the
/// call; the in-memory medium does not, so power-loss tests use these.
pub struct KeptMedium<M> {
    pub error: StoreError,
    pub medium: M,
}

impl<M> core::fmt::Debug for KeptMedium<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeptMedium")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

struct Found {
    /// Record slot the opened plaintext was read from.
    slot: RecordSlot,
    plaintext: SecretBuf,
    highest_generation: u64,
    highest_key: SecretBytes<32>,
    /// Slot of the generation that opened, when that is not the highest one.
    loaded_elsewhere: Option<SlotAddr>,
}

enum Scan {
    /// No valid key slot while no slot on the ring fails its check, or no
    /// generation opens under its own slot (S-01).
    Missing,
    /// No valid key slot of the record, while the ring holds a slot that
    /// fails its check. A slot's record id is not authenticated, so that slot
    /// may be this record's key read wrongly (ruling U7-S3): for a session
    /// that is unavailable, not lost, and boot step 3 keeps every such slot.
    OnlyInvalid,
    /// Two valid key slots of one generation hold different keys (R7-19 iii),
    /// or both record slots of one generation open to different plaintexts.
    /// The record is lost (S-01).
    Conflict,
    /// The highest generation of the record that opens at all opens only as
    /// a `version` byte this build does not know (R7-20, ruling U7-S1):
    /// unavailable.
    OtherVersion,
    /// The key ring or a record slot of the record could not be read
    /// (R7-22 ii): not lost, unavailable, nothing destroyed. Which of the two
    /// failed is known from [`Watched`] during boot: a ring read stops the
    /// whole node.
    Unreadable,
    Open(Found),
}

impl<M: Medium> Store<M> {
    /// First boot: an empty global record at generation 0.
    ///
    /// Only a medium that holds no session can be formatted (R7-21): the
    /// global record has no loadable generation and every record slot of every
    /// hot and cold record id reads as erased or destroyed. That is a blank
    /// medium, or a first format that a power loss interrupted. Then every key
    /// slot and every record slot is destroyed and a new global record is
    /// written. On any other medium nothing is changed.
    ///
    /// # Errors
    /// [`StoreError::Parse`] if the medium boots (its global record loads);
    /// [`StoreError::Unavailable`] if the global record does not load and the
    /// medium is not an interrupted first format (session record slots are
    /// programmed, or the global record is of a later `version`): nothing is
    /// destroyed, and the node tries again at the next boot;
    /// [`StoreError::Medium`] with [`MediumError::Io`] if any read of the
    /// check failed: R7-21 needs every read to succeed, so nothing is
    /// destroyed;
    /// [`StoreError::Entropy`] if the wrapping key cannot be drawn;
    /// a medium error. The medium is dropped; see [`Store::format_keeping`].
    pub fn format<E: Entropy>(medium: M, rng: &mut CheckedEntropy<E>) -> Result<Self, StoreError> {
        match Self::format_keeping(medium, rng) {
            Ok(store) => Ok(store),
            Err(kept) => Err(kept.error),
        }
    }

    /// [`Store::format`], returning the medium on failure.
    ///
    /// # Errors
    /// Same as [`Store::format`].
    pub fn format_keeping<E: Entropy>(
        mut medium: M,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Self, KeptMedium<M>> {
        // A medium that boots is never formatted, and neither is one that
        // holds a session record or a global record of a later build: an
        // unloadable global record does not show that the sessions are gone
        // (R7-21). What is left is a blank medium or an interrupted first
        // format, which is wiped: every key slot, then every record slot. An
        // erased medium needs no wipe and no mutation.
        match format_state(&medium) {
            FormatState::Boots => {
                return Err(KeptMedium {
                    error: StoreError::Parse,
                    medium,
                })
            }
            FormatState::Keep => {
                return Err(KeptMedium {
                    error: StoreError::Unavailable,
                    medium,
                })
            }
            FormatState::Unreadable => {
                return Err(KeptMedium {
                    error: StoreError::Medium(MediumError::Io),
                    medium,
                })
            }
            FormatState::Blank => {}
        }
        if let Err(error) = wipe(&mut medium) {
            return Err(KeptMedium { error, medium });
        }
        let key = match crate::keyring::draw32(rng) {
            Ok(key) => key,
            Err(error) => return Err(KeptMedium { error, medium }),
        };
        let plain = match record::encode_global(&SessionTable::empty(), &[]) {
            Ok(plain) => SecretBuf::new(plain),
            Err(error) => return Err(KeptMedium { error, medium }),
        };
        match write_initial(&mut medium, GLOBAL_ID, key, plain) {
            Ok(global) => Ok(Self::from_loaded(
                medium,
                SessionTable::empty(),
                SecretSettings::empty(),
                global,
                Self::no_sessions(),
                [None; MAX_SESSIONS],
                [false; MAX_SESSIONS],
            )),
            Err(step) => Err(KeptMedium {
                error: step.error,
                medium,
            }),
        }
    }

    /// Boot steps 1 to 3. Nothing is released to the caller until every listed
    /// record has either been committed or found lost or unavailable. A lost
    /// or unavailable session's row, keys and records are left as they are.
    ///
    /// # Errors
    /// [`StoreError::Lost`] (S-01, R7-19 iii, R7-22 iii) or
    /// [`StoreError::Parse`] (S-02) when the global record itself cannot be
    /// used, and [`StoreError::Unavailable`] when it is of a later `version`
    /// (R7-20); nothing is written in these cases;
    /// [`StoreError::Medium`] with [`MediumError::Io`] when the key ring or
    /// the global record cannot be read (R7-22 ii), wherever in the boot the
    /// read is made, or when the global record's boot commit finds the key it
    /// loaded gone from the ring: nothing is written or destroyed after the
    /// failed read, boot step 3 included;
    /// [`StoreError::Medium`] with [`MediumError::PowerLoss`] when power fails;
    /// [`StoreError::BootCommit`] (S-04) when the boot commit fails for another
    /// medium reason. The medium is dropped; see [`Store::boot_keeping`].
    pub fn boot<E: Entropy>(
        medium: M,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(Self, BootReport), StoreError> {
        match Self::boot_keeping(medium, rng) {
            Ok(pair) => Ok(pair),
            Err(kept) => Err(kept.error),
        }
    }

    /// [`Store::boot`], returning the medium on failure.
    ///
    /// # Errors
    /// Same as [`Store::boot`].
    pub fn boot_keeping<E: Entropy>(
        medium: M,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(Self, BootReport), KeptMedium<M>> {
        let mut watched = Watched::new(medium);
        let outcome = boot_steps(&mut watched, rng);
        let ring_failed = watched.ring_failed.get();
        let medium = watched.inner;
        match outcome {
            // R7-22 (ii): a read error of the key ring cannot be attributed to
            // one record, wherever in the boot it happened, so the whole node
            // is unavailable. `boot_steps` stops at the failed read, so nothing
            // is written or destroyed after it, boot step 3 included.
            _ if ring_failed => Err(KeptMedium {
                error: StoreError::Medium(MediumError::Io),
                medium,
            }),
            Ok(booted) => Ok((
                Self::from_loaded(
                    medium,
                    booted.table,
                    booted.secret,
                    booted.global,
                    booted.sessions,
                    booted.down,
                    booted.lost,
                ),
                booted.report,
            )),
            Err(error) => Err(KeptMedium { error, medium }),
        }
    }
}

/// The medium as boot sees it: every call is passed through, and a read that
/// fails is remembered, so a read error is known for what it is however the
/// step that made it reports it (a commit step reports a failed ring read and
/// a missing key alike as `Io`).
struct Watched<M> {
    inner: M,
    /// A read of the key ring failed (R7-22 ii: the whole node).
    ring_failed: Cell<bool>,
    /// Any read failed: boot step 3 destroys nothing (R7-22 ii).
    read_failed: Cell<bool>,
}

impl<M> Watched<M> {
    fn new(inner: M) -> Self {
        Self {
            inner,
            ring_failed: Cell::new(false),
            read_failed: Cell::new(false),
        }
    }

    fn seen<T>(&self, read: Result<T, MediumError>, ring: bool) -> Result<T, MediumError> {
        if read.is_err() {
            self.read_failed.set(true);
            if ring {
                self.ring_failed.set(true);
            }
        }
        read
    }
}

impl<M: Medium> Medium for Watched<M> {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.seen(self.inner.key_slots(), true)
    }

    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }

    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.seen(self.inner.record_ids(), false)
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.seen(self.inner.read_record(record_id, slot), false)
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.inner.write_record(record_id, slot, bytes)
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// What a boot that did not fail hands to [`Store::from_loaded`].
struct Booted {
    table: SessionTable,
    secret: SecretSettings,
    global: LoadedKey,
    sessions: [Option<LoadedSession>; MAX_SESSIONS],
    down: [Option<StoreError>; MAX_SESSIONS],
    lost: [bool; MAX_SESSIONS],
    report: BootReport,
}

/// Boot steps 1 to 3. It returns at the first failed read of the key ring,
/// before anything more is written; [`Store::boot_keeping`] turns that into
/// the node-level `Medium(Io)`.
fn boot_steps<M: Medium, E: Entropy>(
    medium: &mut Watched<M>,
    rng: &mut CheckedEntropy<E>,
) -> Result<Booted, StoreError> {
    let found = match scan(medium, GLOBAL_ID) {
        Scan::Open(found) => found,
        Scan::Missing | Scan::OnlyInvalid | Scan::Conflict => return Err(StoreError::Lost),
        Scan::OtherVersion => return Err(StoreError::Unavailable),
        Scan::Unreadable => return Err(StoreError::Medium(MediumError::Io)),
    };
    // R7-22 (iii): no generation H+1 exists, so the record is lost.
    if found.highest_generation == u64::MAX {
        return Err(StoreError::Lost);
    }
    let (table, secret) = record::decode_global(found.plaintext.as_slice())?;
    let from = LoadedKey {
        generation: found.highest_generation,
        record_slot: found.slot,
        key: found.highest_key,
    };
    let mut plaintext = found.plaintext;
    // Key slots of unlisted records that a boot commit destroyed to make room
    // (ruling U7-S5); boot step 3 reports them with its own.
    let mut freed = Vec::new();
    let global = boot_commit(
        medium,
        GLOBAL_ID,
        &from,
        &mut plaintext,
        Some(rng),
        found.loaded_elsewhere,
        (&table, &mut freed),
    )
    .map_err(global_failure)?;
    drop(plaintext);
    destroy_below(medium, GLOBAL_ID, global.generation).map_err(boot_error)?;

    let mut sessions = Store::<M>::no_sessions();
    let mut down = [None; MAX_SESSIONS];
    let mut lost = [false; MAX_SESSIONS];
    let mut lost_sessions = Vec::new();
    let mut unavailable_sessions = Vec::new();
    // Ruling U7-S3: a session found without a valid key while the ring holds
    // slots that fail their check keeps every such slot through boot step 3.
    let mut keep_invalid = false;
    for (index, (entry, session_slot)) in table.entries.iter().zip(sessions.iter_mut()).enumerate()
    {
        if entry.is_none() {
            continue;
        }
        // Every listed row is loaded, whatever its stored status: lost is
        // determined again at every boot from what loads (R7-20).
        let outcome = load_session_record(medium, index, rng, (&table, &mut freed));
        // R7-22 (ii): a ring read error stops the boot here, in this session's
        // scan, boot commit or clean-up alike; the next session is not
        // touched and boot step 3 does not run.
        if medium.ring_failed.get() {
            return Err(StoreError::Medium(MediumError::Io));
        }
        let id = u8::try_from(index).map_err(|_| StoreError::Parse)?;
        match outcome {
            Ok(Loaded::Session(session)) => *session_slot = Some(session),
            Ok(Loaded::Unavailable(error)) => {
                // S-04, or a record of a later version, for this session
                // only. Whatever a failed commit left on the medium is what
                // a power loss would have left; the next boot finishes it.
                down[index] = Some(error);
                unavailable_sessions.push(id);
            }
            Ok(Loaded::NoValidKey) => {
                // Ruling U7-S3: one of the invalid slots may be its key; the
                // next boot reads the ring again.
                down[index] = Some(StoreError::Unavailable);
                unavailable_sessions.push(id);
                keep_invalid = true;
            }
            Ok(Loaded::Unreadable) => {
                // R7-22 (ii): not lost; nothing of it is written or
                // destroyed, and the next boot reads it again.
                down[index] = Some(StoreError::Medium(MediumError::Io));
                unavailable_sessions.push(id);
            }
            Ok(Loaded::Lost) => {
                // Shown, not stored: the row, the keys and the records
                // stay as they are (R7-20).
                lost[index] = true;
                lost_sessions.push(id);
            }
            Err(step) => return Err(boot_error(step.error)),
        }
    }

    // R7-22 (ii): a boot that saw a read error destroys nothing in step 3.
    let mut destroyed_unlisted = if medium.read_failed.get() {
        Vec::new()
    } else {
        match destroy_unlisted(medium, &table, keep_invalid) {
            Ok(ids) => ids,
            Err(StepError {
                error,
                wrote: false,
            }) => return Err(error),
            Err(step) => return Err(boot_error(step.error)),
        }
    };
    destroyed_unlisted.extend(freed);
    destroyed_unlisted.sort_unstable();
    destroyed_unlisted.dedup();
    lost_sessions.sort_unstable();
    Ok(Booted {
        table,
        secret,
        global,
        sessions,
        down,
        lost,
        report: BootReport {
            lost_sessions,
            destroyed_unlisted,
            unavailable_sessions,
        },
    })
}

/// What [`Store::format`] may do with a medium.
enum FormatState {
    /// [`Store::boot`] gets past the global record: a generation opens, it is
    /// a session table, and the ratchet has a next generation.
    Boots,
    /// The global record does not load, and the medium may still hold
    /// sessions or a later build's global record (R7-20, R7-21): keep it.
    Keep,
    /// The global record does not load and every record slot of every hot and
    /// cold record id reads as erased or destroyed: a blank medium or an
    /// interrupted first format (R7-21).
    Blank,
    /// A read of the check failed: R7-21's "every read succeeded" is false,
    /// so nothing may be wiped.
    Unreadable,
}

fn format_state<M: Medium>(medium: &M) -> FormatState {
    match scan(medium, GLOBAL_ID) {
        Scan::Open(found) => match record::decode_table(found.plaintext.as_slice()) {
            Ok(_) if found.highest_generation != u64::MAX => return FormatState::Boots,
            // A table of an inner version this build does not know is
            // another build's global record (ruling U7-S1): keep it.
            Err(StoreError::Unavailable) => return FormatState::Keep,
            _ => {}
        },
        Scan::OtherVersion => return FormatState::Keep,
        Scan::Unreadable => return FormatState::Unreadable,
        Scan::Missing | Scan::OnlyInvalid | Scan::Conflict => {}
    }
    // R7-21: every read succeeded. The ring, the listing of record ids and
    // both slots of the global record and of every hot and cold record id are
    // read, and a failed read is never taken for an erased slot.
    if KeySlots::read(medium).is_err() || medium.record_ids().is_err() {
        return FormatState::Unreadable;
    }
    for slot in [RecordSlot::A, RecordSlot::B] {
        if medium.read_record(GLOBAL_ID, slot).is_err() {
            return FormatState::Unreadable;
        }
    }
    let mut programmed = false;
    for index in 0..MAX_SESSIONS {
        for id in [hot_id(index), cold_id(index)] {
            for slot in [RecordSlot::A, RecordSlot::B] {
                match medium.read_record(id, slot) {
                    Ok(None) => {}
                    Ok(Some(_)) => programmed = true,
                    Err(_) => return FormatState::Unreadable,
                }
            }
        }
    }
    if programmed {
        FormatState::Keep
    } else {
        FormatState::Blank
    }
}

/// Destroy every key slot, then every record slot. Keys go first: a power loss
/// in between leaves ciphertext without a key, and `format` runs this again.
fn wipe<M: Medium>(medium: &mut M) -> Result<(), StoreError> {
    destroy_slots(medium, |_| true)?;
    for id in medium.record_ids().map_err(StoreError::Medium)? {
        for slot in [RecordSlot::A, RecordSlot::B] {
            if medium
                .read_record(id, slot)
                .map_err(StoreError::Medium)?
                .is_some()
            {
                medium
                    .destroy_record(id, slot)
                    .map_err(StoreError::Medium)?;
            }
        }
    }
    Ok(())
}

/// A failed boot commit of the global record stops the node (R7-22 i). One
/// that wrote nothing and failed with `Io` is a read of the key ring that
/// failed or found the loaded key gone: `Medium(Io)`, as for any read error
/// of the ring or the global record, not `BootCommit`.
fn global_failure(step: StepError) -> StoreError {
    match step {
        StepError {
            error: StoreError::Medium(MediumError::Io),
            wrote: false,
        } => StoreError::Medium(MediumError::Io),
        StepError { error, .. } => boot_error(error),
    }
}

fn boot_error(error: StoreError) -> StoreError {
    match error {
        StoreError::Medium(MediumError::PowerLoss) => error,
        StoreError::Medium(_) => StoreError::BootCommit,
        other => other,
    }
}

/// What boot found for one listed session.
enum Loaded {
    /// Loaded and committed as generation H+1.
    Session(LoadedSession),
    /// No loadable generation (S-01), contents that do not parse (S-02), two
    /// keys for one generation (R7-19 iii), or a ratchet with no next
    /// generation (R7-22 iii). Nothing is written or destroyed (R7-20).
    Lost,
    /// Out of service for this boot, nothing destroyed: the boot commit
    /// failed for a reason other than a power loss (S-04,
    /// [`StoreError::BootCommit`]), or a record is of a later `version`
    /// (R7-20, [`StoreError::Unavailable`]).
    Unavailable(StoreError),
    /// No valid key slot of its hot record while the ring holds a slot that
    /// fails its check (ruling U7-S3): out of service for this boot
    /// ([`StoreError::Unavailable`]), nothing written or destroyed, and boot
    /// step 3 keeps the slots that fail their check.
    NoValidKey,
    /// A record slot of it could not be read (R7-22 ii): out of service for
    /// this boot, nothing written or destroyed. (A ring read error is not
    /// this session's: boot stops the node, see [`Watched`].)
    Unreadable,
}

/// Boot steps 1 and 2 for one session. `Err` is a power loss: the device is
/// off and the boot is over. A failed ring read returns at once, as whatever
/// the failing step makes of it; the caller sees it on [`Watched`] and stops
/// the node. Any other failure concerns this session only.
fn load_session_record<M: Medium, E: Entropy>(
    medium: &mut Watched<M>,
    index: usize,
    _rng: &mut CheckedEntropy<E>,
    unlisted: (&SessionTable, &mut Vec<u16>),
) -> Result<Loaded, StepError> {
    let found = match scan(medium, hot_id(index)) {
        Scan::Open(found) => found,
        Scan::Missing | Scan::Conflict => return Ok(Loaded::Lost),
        Scan::OnlyInvalid => return Ok(Loaded::NoValidKey),
        Scan::OtherVersion => return Ok(Loaded::Unavailable(StoreError::Unavailable)),
        Scan::Unreadable => return Ok(Loaded::Unreadable),
    };
    // A slot at the last generation leaves no H+1: the boot commit cannot be
    // made, so the record is lost (R7-22 iii). Its material stays (R7-20).
    if found.highest_generation == u64::MAX {
        return Ok(Loaded::Lost);
    }
    // Every copy opened here (the envelope, the hot bytes inside it, the cold
    // plaintext) is in a wiping container, so each return path wipes them.
    // An envelope of an inner version this build does not know was written
    // by another build: unavailable, not S-02 (ruling U7-S1).
    let parts = match record::decode_hot(found.plaintext.as_slice()) {
        Ok(parts) => parts,
        Err(StoreError::Unavailable) => return Ok(Loaded::Unavailable(StoreError::Unavailable)),
        Err(_) => return Ok(Loaded::Lost),
    };
    match cold_state(
        medium,
        index,
        parts.cold_slot,
        parts.cold_generation,
        &parts.cold_key,
    ) {
        Cold::Opens => {}
        Cold::OtherVersion => return Ok(Loaded::Unavailable(StoreError::Unavailable)),
        Cold::Missing => return Ok(Loaded::Lost),
        Cold::Unreadable => return Ok(Loaded::Unreadable),
    }
    // Read before anything is written, so a read error writes nothing.
    let Ok(unnamed) = unnamed_cold_generation(medium, index, parts.cold_slot) else {
        return Ok(Loaded::Unreadable);
    };
    let cold_written = parts.cold_generation.max(unnamed.unwrap_or(0));
    // Ruling U7-S4: a cold counter with no next value would refuse every
    // later cold change of this session, at every boot, and nothing but a
    // cold write could change that. It is reported instead: the session is
    // unavailable, and nothing of it is written or destroyed. The header that
    // raised the counter is not authenticated, so this is damage or a writer
    // of the medium, never a counter that really ran out.
    if cold_written == u64::MAX {
        return Ok(Loaded::Unavailable(StoreError::Unavailable));
    }
    let from = LoadedKey {
        generation: found.highest_generation,
        record_slot: found.slot,
        key: found.highest_key,
    };
    // A boot commit is not a Braid-epoch reseed. The global record reseeds; a
    // hot record uses the ordinary step from the highest key (§8).
    let reseed: Option<&mut CheckedEntropy<E>> = None;
    let mut plaintext = found.plaintext;
    let hot = match boot_commit(
        medium,
        hot_id(index),
        &from,
        &mut plaintext,
        reseed,
        found.loaded_elsewhere,
        unlisted,
    ) {
        Ok(hot) => hot,
        Err(step) => return session_failure(step),
    };
    drop(plaintext);
    if let Err(error) = destroy_below(medium, hot_id(index), hot.generation) {
        // The commit is durable but an older key may be too: not in service.
        return session_failure(StepError { error, wrote: true });
    }
    Ok(Loaded::Session(LoadedSession {
        hot,
        cold_slot: parts.cold_slot,
        cold_generation: parts.cold_generation,
        cold_written,
        cold_key: parts.cold_key,
    }))
}

/// A boot commit (§8 boot step 2) of `plain` as one past `from`. When the
/// ring has no room for the new key slot (a refusal of step 1, which writes
/// nothing), the key slots of records the table does not list are destroyed
/// first, as boot step 3 would destroy them, and the commit is tried once
/// more (ruling U7-S5): a ring filled by slots that only step 3 removes would
/// otherwise refuse every boot. Nothing is destroyed for this in a boot that
/// saw a read error (R7-22 ii). The ids destroyed are added to `unlisted.1`.
fn boot_commit<M: Medium, E: Entropy>(
    medium: &mut Watched<M>,
    record_id: u16,
    from: &LoadedKey,
    plain: &mut SecretBuf,
    mut reseed: Option<&mut CheckedEntropy<E>>,
    loaded_elsewhere: Option<SlotAddr>,
    unlisted: (&SessionTable, &mut Vec<u16>),
) -> Result<LoadedKey, StepError> {
    let (table, freed) = unlisted;
    match advance_lent(
        medium,
        record_id,
        from,
        plain,
        reseed.as_deref_mut(),
        loaded_elsewhere,
    ) {
        Err(StepError {
            error: StoreError::Medium(MediumError::NoErasedLocation),
            wrote: false,
        }) if !medium.read_failed.get() => {
            let ids = destroy_unlisted_keys(medium, table)?;
            if ids.is_empty() {
                return Err(StepError {
                    error: StoreError::Medium(MediumError::NoErasedLocation),
                    wrote: false,
                });
            }
            freed.extend(ids);
            advance_lent(medium, record_id, from, plain, reseed, loaded_elsewhere)
        }
        other => other,
    }
}

fn session_failure(step: StepError) -> Result<Loaded, StepError> {
    if matches!(step.error, StoreError::Medium(MediumError::PowerLoss)) {
        Err(step)
    } else {
        Ok(Loaded::Unavailable(StoreError::BootCommit))
    }
}

/// Generation in the header of the cold slot the loaded hot record does not
/// name, if a cold record frame was programmed there (whole or torn).
///
/// That slot holds the previous cold record, or one a commit wrote before it
/// lost power. Either way its key is gone after this boot, so it cannot be
/// opened; its header is read only so that the cold counter continues above
/// it and no cold generation is written twice (M1-F9). The header is not
/// authenticated: a wrong value can only raise the counter.
fn unnamed_cold_generation<M: Medium>(
    medium: &M,
    index: usize,
    named: RecordSlot,
) -> Result<Option<u64>, MediumError> {
    let Some(bytes) = medium.read_record(cold_id(index), named.other())? else {
        return Ok(None);
    };
    Ok(record::frame_header(&bytes)
        .filter(|(record_id, _)| *record_id == cold_id(index))
        .map(|(_, generation)| generation))
}

/// What the cold record the loaded hot record names holds.
enum Cold {
    Opens,
    /// It opens under the cold key and is of a later `version` (R7-20).
    OtherVersion,
    /// It is not there or does not open as that generation (S-01).
    Missing,
    /// It could not be read (R7-22 ii).
    Unreadable,
}

fn cold_state<M: Medium>(
    medium: &M,
    index: usize,
    slot: RecordSlot,
    generation: u64,
    key: &SecretBytes<32>,
) -> Cold {
    let bytes = match medium.read_record(cold_id(index), slot) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Cold::Missing,
        Err(_) => return Cold::Unreadable,
    };
    if record::opens_as_other_version(&bytes, cold_id(index), key) {
        return Cold::OtherVersion;
    }
    match record::open_record(&bytes, key) {
        Some(opened) if opened.record_id == cold_id(index) && opened.generation == generation => {
            Cold::Opens
        }
        _ => Cold::Missing,
    }
}

fn scan<M: Medium>(medium: &M, record_id: u16) -> Scan {
    // Every valid slot of the record is a candidate (§8 boot step 1). Two slots
    // of one generation with the same key are one candidate (R7-19 ii); with
    // different keys the key ring is corrupted and the record is lost
    // (R7-19 iii), whichever of them opens a record.
    //
    // The capacity is reserved once and the candidates are ordered through an
    // index, so no key is copied by a reallocation or by a sort.
    let Ok(slots) = KeySlots::read(medium) else {
        return Scan::Unreadable;
    };
    let mut keys: Vec<(u64, SlotAddr, SecretBytes<32>)> = Vec::with_capacity(slots.len());
    let mut invalid_seen = false;
    for (addr, bytes) in slots.iter() {
        let Some(decoded) = decode_slot(bytes) else {
            invalid_seen |= !is_blank(bytes);
            continue;
        };
        if decoded.record_id != record_id {
            continue;
        }
        if keys
            .iter()
            .any(|(generation, _, key)| *generation == decoded.generation && key == &decoded.key)
        {
            continue;
        }
        if keys
            .iter()
            .any(|(generation, _, _)| *generation == decoded.generation)
        {
            return Scan::Conflict;
        }
        keys.push((decoded.generation, addr, decoded.key));
    }
    if keys.is_empty() {
        return if invalid_seen {
            Scan::OnlyInvalid
        } else {
            Scan::Missing
        };
    }
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|position| core::cmp::Reverse(keys[*position].0));
    // wk_H, from which the boot commit derives wk_(H+1): one key per
    // generation is left, so it is the key of the highest generation.
    let highest = order[0];
    for position in &order {
        let (generation, addr, key) = &keys[*position];
        // Ruling U7-S1 (R7-20): the generations are tried from the highest
        // down, and the first one that opens decides. A record slot that
        // opens under this generation's key with a `version` byte this build
        // does not know was written by another build that held the key:
        // loading a lower generation or committing over it would destroy
        // that record, so the record is unavailable. A record of another
        // version under a lower key than the one that opens is superseded
        // and does not stop the record from loading (an interrupted
        // migration leaves one).
        match opens_as_other_version_in_either_slot(medium, record_id, key) {
            Ok(true) => return Scan::OtherVersion,
            Ok(false) => {}
            Err(_) => return Scan::Unreadable,
        }
        match open_both(medium, record_id, *generation, key) {
            OpenBoth::None => {}
            OpenBoth::One { slot, plaintext } => {
                return Scan::Open(Found {
                    slot,
                    plaintext,
                    highest_generation: keys[highest].0,
                    highest_key: copy_key(&keys[highest].2),
                    loaded_elsewhere: (*position != highest).then_some(*addr),
                });
            }
            OpenBoth::Conflict => return Scan::Conflict,
            OpenBoth::Unreadable => return Scan::Unreadable,
        }
    }
    Scan::Missing
}

/// True when either record slot of `record_id` holds a frame of another
/// `version` that opens under `key` (R7-20).
fn opens_as_other_version_in_either_slot<M: Medium>(
    medium: &M,
    record_id: u16,
    key: &SecretBytes<32>,
) -> Result<bool, MediumError> {
    for slot in [RecordSlot::A, RecordSlot::B] {
        if let Some(bytes) = medium.read_record(record_id, slot)? {
            if record::opens_as_other_version(&bytes, record_id, key) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

enum OpenBoth {
    None,
    Conflict,
    Unreadable,
    One {
        slot: RecordSlot,
        plaintext: SecretBuf,
    },
}

fn open_both<M: Medium>(
    medium: &M,
    record_id: u16,
    generation: u64,
    key: &SecretBytes<32>,
) -> OpenBoth {
    let (Ok(left), Ok(right)) = (
        open_slot(medium, record_id, RecordSlot::A, generation, key),
        open_slot(medium, record_id, RecordSlot::B, generation, key),
    ) else {
        return OpenBoth::Unreadable;
    };
    match (left, right) {
        (Some(left), Some(right)) if !same_bytes(left.as_slice(), right.as_slice()) => {
            OpenBoth::Conflict
        }
        (Some(left), Some(_)) | (Some(left), None) => OpenBoth::One {
            slot: RecordSlot::A,
            plaintext: left,
        },
        (None, Some(right)) => OpenBoth::One {
            slot: RecordSlot::B,
            plaintext: right,
        },
        (None, None) => OpenBoth::None,
    }
}

fn open_slot<M: Medium>(
    medium: &M,
    record_id: u16,
    slot: RecordSlot,
    generation: u64,
    key: &SecretBytes<32>,
) -> Result<Option<SecretBuf>, MediumError> {
    let Some(bytes) = medium.read_record(record_id, slot)? else {
        return Ok(None);
    };
    let Some(mut opened) = record::open_record(&bytes, key) else {
        return Ok(None);
    };
    if opened.record_id == record_id && opened.generation == generation {
        Ok(Some(SecretBuf::new(core::mem::take(&mut opened.plaintext))))
    } else {
        Ok(None)
    }
}

fn same_bytes(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// After a boot commit to `new_generation` (§8 boot step 2): destroy every
/// valid slot of the record below it, and every invalid slot that claims the
/// record. The slot of `new_generation` itself is not below it and stays.
fn destroy_below<M: Medium>(
    medium: &mut M,
    record_id: u16,
    new_generation: u64,
) -> Result<(), StoreError> {
    destroy_slots(medium, |bytes| match decode_slot(bytes) {
        Some(slot) => slot.record_id == record_id && slot.generation < new_generation,
        None => claims_record(bytes, record_id),
    })
}

/// Boot step 3 (§8, S-03). Every key slot whose record id the table does not
/// list is destroyed, whether or not a record slot of that record survives:
/// the ring is walked, not the record ids. Keys go before record slots, so a
/// power loss inside this step leaves at most ciphertext without a key.
///
/// With `keep_invalid` (a listed session had no valid key at this boot, while
/// slots failed their check: ruling U7-S3) a slot that fails its check is not
/// destroyed, whatever record id it claims: its record id is not
/// authenticated, and it may be that session's only key, read wrongly.
///
/// The ring and the record ids are read before anything is destroyed. If the
/// listing of record ids fails, this step destroys nothing (R7-22 ii) and the
/// next boot does it; if the ring cannot be read, the boot fails with that
/// error and nothing is destroyed. `Err` with `wrote` false destroyed nothing.
fn destroy_unlisted<M: Medium>(
    medium: &mut M,
    table: &SessionTable,
    keep_invalid: bool,
) -> Result<Vec<u16>, StepError> {
    let listed = listed_rows(table);
    let doomed = |bytes: &[u8; KEY_SLOT_LEN]| unlisted_doomed(bytes, &listed, keep_invalid);
    let Ok(ids) = medium.record_ids() else {
        return Ok(Vec::new());
    };
    let mut destroyed: Vec<u16> = {
        let slots = KeySlots::read(medium).map_err(|error| StepError {
            error: StoreError::Medium(error),
            wrote: false,
        })?;
        slots
            .iter()
            .filter(|(_, bytes)| !is_blank(bytes) && doomed(bytes))
            .map(|(_, bytes)| claimed_id(bytes))
            .collect()
    };
    let destroyed_any = |error| StepError { error, wrote: true };
    destroy_slots(medium, doomed).map_err(destroyed_any)?;
    // Every invalid slot left now claims the hot id of a listed session that
    // did not load at this boot (an invalid slot of a loaded record went with
    // its boot commit, boot step 2), or is kept by `keep_invalid`. It is that
    // session's material and stays until a later boot commits the session or
    // a delete unlists it (R7-20).
    for id in ids {
        if record_listed(id, &listed) {
            continue;
        }
        medium
            .destroy_record(id, RecordSlot::A)
            .map_err(|error| destroyed_any(StoreError::Medium(error)))?;
        medium
            .destroy_record(id, RecordSlot::B)
            .map_err(|error| destroyed_any(StoreError::Medium(error)))?;
        destroyed.push(id);
    }
    destroyed.sort_unstable();
    destroyed.dedup();
    Ok(destroyed)
}

/// The key-slot half of boot step 3, run before a boot commit that has no
/// room (ruling U7-S5): every key slot that [`destroy_unlisted`] would
/// destroy is destroyed now, the record slots are left for step 3. A slot
/// that fails its check is kept when a listed session has no valid key slot
/// on the ring (ruling U7-S3: it may be that session's key, read wrongly).
/// Returns the record ids claimed by the slots destroyed. `Err` with `wrote`
/// false (the ring could not be read) destroyed nothing.
fn destroy_unlisted_keys<M: Medium>(
    medium: &mut M,
    table: &SessionTable,
) -> Result<Vec<u16>, StepError> {
    let listed = listed_rows(table);
    let (ids, keep_invalid) = {
        let slots = KeySlots::read(medium).map_err(|error| StepError {
            error: StoreError::Medium(error),
            wrote: false,
        })?;
        let keyless = (0..MAX_SESSIONS).any(|index| {
            listed[index]
                && !slots.iter().any(|(_, bytes)| {
                    decode_slot(bytes).is_some_and(|slot| slot.record_id == hot_id(index))
                })
        });
        let mut ids: Vec<u16> = slots
            .iter()
            .filter(|(_, bytes)| !is_blank(bytes) && unlisted_doomed(bytes, &listed, keyless))
            .map(|(_, bytes)| claimed_id(bytes))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        (ids, keyless)
    };
    destroy_slots(medium, |bytes| {
        unlisted_doomed(bytes, &listed, keep_invalid)
    })
    .map_err(|error| StepError { error, wrote: true })?;
    Ok(ids)
}

fn listed_rows(table: &SessionTable) -> [bool; MAX_SESSIONS] {
    let mut listed = [false; MAX_SESSIONS];
    for (index, entry) in table.entries.iter().enumerate() {
        listed[index] = entry.is_some();
    }
    listed
}

/// A valid slot's record id is its first two bytes; an invalid slot is
/// attributed to the id it claims.
fn claimed_id(bytes: &[u8; KEY_SLOT_LEN]) -> u16 {
    u16::from_be_bytes([bytes[0], bytes[1]])
}

/// Boot step 3's rule for one key slot: its claimed record id is not listed,
/// and it is not an invalid slot that `keep_invalid` keeps (ruling U7-S3).
fn unlisted_doomed(
    bytes: &[u8; KEY_SLOT_LEN],
    listed: &[bool; MAX_SESSIONS],
    keep_invalid: bool,
) -> bool {
    !key_listed(claimed_id(bytes), listed) && !(keep_invalid && decode_slot(bytes).is_none())
}

/// Only the global record and the hot record of a listed session have key
/// slots (§8 "Frame: wrap key slot": global or hot only).
fn key_listed(record_id: u16, sessions: &[bool; MAX_SESSIONS]) -> bool {
    if record_id == GLOBAL_ID {
        return true;
    }
    let index = usize::from((record_id - 1) / 2);
    record_id % 2 == 1 && index < MAX_SESSIONS && sessions[index]
}

fn record_listed(record_id: u16, sessions: &[bool; MAX_SESSIONS]) -> bool {
    if record_id == GLOBAL_ID {
        return true;
    }
    let index = usize::from(record_id.saturating_sub(1) / 2);
    index < MAX_SESSIONS
        && sessions[index]
        && (hot_id(index) == record_id || cold_id(index) == record_id)
}

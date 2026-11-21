//! First boot and every later boot (§8 steps 1 to 3).
//!
//! Boot loads the highest generation that opens, commits it as one past the
//! highest valid key (so a generation is never sealed twice), and only then
//! destroys older and invalid key slots. Sessions that do not open are marked
//! lost. Record ids the global record does not list are destroyed.

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};

use crate::commit::{
    advance, erase_session_material, write_initial, LoadedKey, LoadedSession, StepError,
};
use crate::keyring::{copy_key, decode_slot};
use crate::medium::{Medium, MediumError, RecordSlot, SessionStatus, SessionTable};
use crate::record::{self, cold_id, hot_id, GLOBAL_ID};
use crate::wipe::{is_blank, KeySlots, SecretBuf};
use crate::{BootReport, SlotAddr, Store, StoreError, MAX_SESSIONS};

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
    highest_addr: SlotAddr,
    highest_key: SecretBytes<32>,
    /// Slot of the generation that opened, when that is not the highest one.
    loaded_elsewhere: Option<SlotAddr>,
}

enum Scan {
    Missing,
    /// Both record slots of one generation open to different plaintexts, or two
    /// different keys of one generation each open a record, or the highest
    /// generation has several keys and the record that opens is older. Not loadable.
    Conflict,
    Open(Found),
}

impl<M: Medium> Store<M> {
    /// First boot: an empty global record at generation 0.
    ///
    /// # Errors
    /// [`StoreError::Parse`] if the medium boots (its global record loads);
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
        // A medium that boots is never formatted. Anything else (a first boot,
        // a format that lost power, S-01 or S-02 of the global record) holds
        // nothing a boot could load, so it is wiped: every key slot, then
        // every record slot. An erased medium needs no wipe and no mutation.
        if global_loads(&medium) {
            return Err(KeptMedium {
                error: StoreError::Parse,
                medium,
            });
        }
        if let Err(error) = wipe(&mut medium) {
            return Err(KeptMedium { error, medium });
        }
        let key = match crate::keyring::draw32(rng) {
            Ok(key) => key,
            Err(error) => return Err(KeptMedium { error, medium }),
        };
        let plain = match record::encode_table(&SessionTable::empty()) {
            Ok(plain) => SecretBuf::new(plain),
            Err(error) => return Err(KeptMedium { error, medium }),
        };
        match write_initial(&mut medium, GLOBAL_ID, key, plain) {
            Ok(global) => Ok(Self::from_loaded(
                medium,
                SessionTable::empty(),
                global,
                Self::no_sessions(),
                [false; MAX_SESSIONS],
            )),
            Err(step) => Err(KeptMedium {
                error: step.error,
                medium,
            }),
        }
    }

    /// Boot steps 1 to 3. Nothing is released to the caller until every listed
    /// record has either been committed or marked lost.
    ///
    /// # Errors
    /// [`StoreError::Lost`] (S-01) or [`StoreError::Parse`] (S-02) when the
    /// global record itself cannot be used;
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
        mut medium: M,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(Self, BootReport), KeptMedium<M>> {
        let found = match scan(&medium, GLOBAL_ID) {
            Scan::Open(found) => found,
            Scan::Missing | Scan::Conflict => {
                return Err(KeptMedium {
                    error: StoreError::Lost,
                    medium,
                });
            }
        };
        let mut table = match record::decode_table(found.plaintext.as_slice()) {
            Ok(table) => table,
            Err(error) => return Err(KeptMedium { error, medium }),
        };
        let from = LoadedKey {
            generation: found.highest_generation,
            record_slot: found.slot,
            addr: found.highest_addr,
            key: found.highest_key,
        };
        let global = match advance(
            &mut medium,
            GLOBAL_ID,
            &from,
            found.plaintext,
            Some(rng),
            found.loaded_elsewhere,
        ) {
            Ok(global) => global,
            Err(step) => return Err(fail(medium, step)),
        };
        if let Err(error) = destroy_below(&mut medium, GLOBAL_ID, global.generation, global.addr) {
            return Err(KeptMedium {
                error: boot_error(error),
                medium,
            });
        }

        let mut sessions = Self::no_sessions();
        let mut unavailable = [false; MAX_SESSIONS];
        let mut lost_sessions = Vec::new();
        let mut unavailable_sessions = Vec::new();
        let mut changed = false;
        for (index, (entry, session_slot)) in table
            .entries
            .iter_mut()
            .zip(sessions.iter_mut())
            .enumerate()
        {
            if entry.is_none() {
                continue;
            }
            // A row already marked lost is never loaded again, whatever its
            // slots hold: an older generation that still opened would be a
            // rollback. Its material is destroyed below.
            let outcome = if matches!(entry, Some((_, SessionStatus::Lost))) {
                Ok(Loaded::Lost)
            } else {
                load_session_record(&mut medium, index, rng)
            };
            let Ok(id) = u8::try_from(index) else {
                return Err(KeptMedium {
                    error: StoreError::Parse,
                    medium,
                });
            };
            match outcome {
                Ok(Loaded::Session(session)) => *session_slot = Some(session),
                Ok(Loaded::Unavailable) => {
                    // S-04 for this session only. Whatever its commit left on
                    // the medium is what a power loss would have left; the
                    // next boot finishes it.
                    unavailable[index] = true;
                    unavailable_sessions.push(id);
                }
                Ok(Loaded::Lost) => {
                    lost_sessions.push(id);
                    if !matches!(entry, Some((_, SessionStatus::Lost))) {
                        let fingerprint = match entry {
                            Some((fingerprint, _)) => *fingerprint,
                            None => [0u8; 32],
                        };
                        *entry = Some((fingerprint, SessionStatus::Lost));
                        changed = true;
                    }
                }
                Err(step) => return Err(fail(medium, step)),
            }
        }
        let global = if changed {
            let plain = match record::encode_table(&table) {
                Ok(plain) => SecretBuf::new(plain),
                Err(error) => return Err(KeptMedium { error, medium }),
            };
            match advance(&mut medium, GLOBAL_ID, &global, plain, Some(rng), None) {
                Ok(global) => {
                    if let Err(error) =
                        destroy_below(&mut medium, GLOBAL_ID, global.generation, global.addr)
                    {
                        return Err(KeptMedium {
                            error: boot_error(error),
                            medium,
                        });
                    }
                    global
                }
                Err(step) => return Err(fail(medium, step)),
            }
        } else {
            global
        };

        // A lost session keeps no key and no record (R10; §8 "no older key
        // survives a boot"). The Lost status is durable first, so a power loss
        // in here cannot let a later boot load what is left.
        for session in &lost_sessions {
            if let Err(error) = erase_session_material(&mut medium, usize::from(*session)) {
                return Err(KeptMedium {
                    error: boot_error(error),
                    medium,
                });
            }
        }

        let destroyed_unlisted = match destroy_unlisted(&mut medium, &table) {
            Ok(ids) => ids,
            Err(error) => {
                return Err(KeptMedium {
                    error: boot_error(error),
                    medium,
                })
            }
        };
        lost_sessions.sort_unstable();
        Ok((
            Self::from_loaded(medium, table, global, sessions, unavailable),
            BootReport {
                lost_sessions,
                destroyed_unlisted,
                unavailable_sessions,
            },
        ))
    }
}

/// True when [`Store::boot`] would get past the global record: a generation
/// opens, it is a session table, and the ratchet has a next generation.
fn global_loads<M: Medium>(medium: &M) -> bool {
    match scan(medium, GLOBAL_ID) {
        Scan::Open(found) => {
            record::decode_table(found.plaintext.as_slice()).is_ok()
                && found.highest_generation != u64::MAX
        }
        Scan::Missing | Scan::Conflict => false,
    }
}

/// Destroy every key slot, then every record slot. Keys go first: a power loss
/// in between leaves ciphertext without a key, and `format` runs this again.
fn wipe<M: Medium>(medium: &mut M) -> Result<(), StoreError> {
    let slots = KeySlots::read(medium);
    for (addr, bytes) in slots.iter() {
        if is_blank(bytes) {
            continue;
        }
        medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
    }
    for id in medium.record_ids() {
        for slot in [RecordSlot::A, RecordSlot::B] {
            if medium.read_record(id, slot).is_some() {
                medium
                    .destroy_record(id, slot)
                    .map_err(StoreError::Medium)?;
            }
        }
    }
    Ok(())
}

fn fail<M>(medium: M, step: StepError) -> KeptMedium<M> {
    KeptMedium {
        error: boot_error(step.error),
        medium,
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
    /// No loadable generation (S-01), contents that do not parse (S-02), or a
    /// ratchet with no next generation. The row is marked lost.
    Lost,
    /// The boot commit failed for a reason other than a power loss (S-04).
    Unavailable,
}

/// Boot steps 1 and 2 for one session. `Err` is a power loss: the device is
/// off and the boot is over. Any other failure concerns this session only.
fn load_session_record<M: Medium, E: Entropy>(
    medium: &mut M,
    index: usize,
    _rng: &mut CheckedEntropy<E>,
) -> Result<Loaded, StepError> {
    let found = match scan(medium, hot_id(index)) {
        Scan::Open(found) => found,
        Scan::Missing | Scan::Conflict => return Ok(Loaded::Lost),
    };
    // A slot at the last generation leaves no H+1: the boot commit can never
    // be made, at this boot or a later one, so nothing can be sent or accepted
    // for this session again. That is a lost session, not a retry.
    if found.highest_generation == u64::MAX {
        return Ok(Loaded::Lost);
    }
    // Every copy opened here (the envelope, the hot bytes inside it, the cold
    // plaintext) is in a wiping container, so each return path wipes them.
    let Ok(parts) = record::decode_hot(found.plaintext.as_slice()) else {
        return Ok(Loaded::Lost);
    };
    if !cold_opens(
        medium,
        index,
        parts.cold_slot,
        parts.cold_generation,
        &parts.cold_key,
    ) {
        return Ok(Loaded::Lost);
    }
    let from = LoadedKey {
        generation: found.highest_generation,
        record_slot: found.slot,
        addr: found.highest_addr,
        key: found.highest_key,
    };
    // A boot commit is not a Braid-epoch reseed. The global record reseeds; a
    // hot record uses the ordinary step from the highest key (§8).
    let reseed: Option<&mut CheckedEntropy<E>> = None;
    let hot = match advance(
        medium,
        hot_id(index),
        &from,
        found.plaintext,
        reseed,
        found.loaded_elsewhere,
    ) {
        Ok(hot) => hot,
        Err(step) => return session_failure(step),
    };
    if let Err(error) = destroy_below(medium, hot_id(index), hot.generation, hot.addr) {
        // The commit is durable but an older key may be too: not in service.
        return session_failure(StepError { error, wrote: true });
    }
    let unnamed = unnamed_cold_generation(medium, index, parts.cold_slot);
    Ok(Loaded::Session(LoadedSession {
        hot,
        cold_slot: parts.cold_slot,
        cold_generation: parts.cold_generation,
        cold_written: parts.cold_generation.max(unnamed.unwrap_or(0)),
        cold_key: parts.cold_key,
    }))
}

fn session_failure(step: StepError) -> Result<Loaded, StepError> {
    if matches!(step.error, StoreError::Medium(MediumError::PowerLoss)) {
        Err(step)
    } else {
        Ok(Loaded::Unavailable)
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
fn unnamed_cold_generation<M: Medium>(medium: &M, index: usize, named: RecordSlot) -> Option<u64> {
    let bytes = medium.read_record(cold_id(index), named.other())?;
    record::frame_header(&bytes)
        .filter(|(record_id, _)| *record_id == cold_id(index))
        .map(|(_, generation)| generation)
}

fn cold_opens<M: Medium>(
    medium: &M,
    index: usize,
    slot: RecordSlot,
    generation: u64,
    key: &SecretBytes<32>,
) -> bool {
    let Some(bytes) = medium.read_record(cold_id(index), slot) else {
        return false;
    };
    match record::open_record(&bytes, key) {
        Some(opened) => opened.record_id == cold_id(index) && opened.generation == generation,
        None => false,
    }
}

fn scan<M: Medium>(medium: &M, record_id: u16) -> Scan {
    // Every valid slot of the record is a candidate (§8 boot step 1). Two slots
    // of one generation with the same key are one candidate; with different
    // keys they are two, and the one whose record opens is the key.
    //
    // The capacity is reserved once and the candidates are ordered through an
    // index, so no key is copied by a reallocation or by a sort.
    let slots = KeySlots::read(medium);
    let mut keys: Vec<(u64, SlotAddr, SecretBytes<32>)> = Vec::with_capacity(slots.len());
    for (addr, bytes) in slots.iter() {
        let Some(decoded) = decode_slot(bytes) else {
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
        keys.push((decoded.generation, addr, decoded.key));
    }
    if keys.is_empty() {
        return Scan::Missing;
    }
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by_key(|position| core::cmp::Reverse(keys[*position].0));
    let highest_generation = keys[order[0]].0;
    let at_highest = keys
        .iter()
        .filter(|entry| entry.0 == highest_generation)
        .count();
    // (candidate index, record slot, plaintext) of the generation that loads.
    let mut loaded: Option<(usize, RecordSlot, SecretBuf)> = None;
    for position in &order {
        let (generation, _, key) = &keys[*position];
        if let Some((winner, _, _)) = &loaded {
            if keys[*winner].0 != *generation {
                break;
            }
        }
        match open_both(medium, record_id, *generation, key) {
            OpenBoth::None => {}
            OpenBoth::One { slot, plaintext } => {
                if loaded.is_some() {
                    // Two different keys of one generation each open a record.
                    return Scan::Conflict;
                }
                loaded = Some((*position, slot, plaintext));
            }
            OpenBoth::Conflict => return Scan::Conflict,
        }
    }
    let Some((winner, slot, plaintext)) = loaded else {
        return Scan::Missing;
    };
    // wk_H, from which the boot commit derives wk_(H+1). With one key at H it
    // is that key. With several it is the one that opened the record; if the
    // record that opened is older than H, nothing says which key at H belongs
    // to this record's ratchet, and the record is not loadable.
    let highest = if at_highest == 1 {
        order[0]
    } else if keys[winner].0 == highest_generation {
        winner
    } else {
        return Scan::Conflict;
    };
    Scan::Open(Found {
        slot,
        plaintext,
        highest_generation,
        highest_addr: keys[highest].1,
        highest_key: copy_key(&keys[highest].2),
        loaded_elsewhere: (winner != highest).then_some(keys[winner].1),
    })
}

enum OpenBoth {
    None,
    Conflict,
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
    let left = open_slot(medium, record_id, RecordSlot::A, generation, key);
    let right = open_slot(medium, record_id, RecordSlot::B, generation, key);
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
) -> Option<SecretBuf> {
    let bytes = medium.read_record(record_id, slot)?;
    let mut opened = record::open_record(&bytes, key)?;
    if opened.record_id == record_id && opened.generation == generation {
        Some(SecretBuf::new(core::mem::take(&mut opened.plaintext)))
    } else {
        None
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

fn destroy_below<M: Medium>(
    medium: &mut M,
    record_id: u16,
    new_generation: u64,
    keep: SlotAddr,
) -> Result<(), StoreError> {
    let slots = KeySlots::read(medium);
    for (addr, bytes) in slots.iter() {
        if addr == keep || is_blank(bytes) {
            continue;
        }
        let destroy = match decode_slot(bytes) {
            Some(slot) => slot.record_id == record_id && slot.generation < new_generation,
            None => u16::from_be_bytes([bytes[0], bytes[1]]) == record_id,
        };
        if destroy {
            medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
        }
    }
    Ok(())
}

/// Boot step 3 (§8, S-03). Every key slot whose record id the table does not
/// list is destroyed, whether or not a record slot of that record survives:
/// the ring is walked, not the record ids. Keys go before record slots, so a
/// power loss inside this step leaves at most ciphertext without a key.
fn destroy_unlisted<M: Medium>(
    medium: &mut M,
    table: &SessionTable,
) -> Result<Vec<u16>, StoreError> {
    let mut listed = [false; MAX_SESSIONS];
    for (index, entry) in table.entries.iter().enumerate() {
        listed[index] = entry.is_some();
    }
    let mut destroyed = Vec::new();
    let slots = KeySlots::read(medium);
    for (addr, bytes) in slots.iter() {
        if is_blank(bytes) {
            continue;
        }
        // A valid slot's record id is these two bytes; an invalid slot is
        // attributed to the id it claims.
        let id = u16::from_be_bytes([bytes[0], bytes[1]]);
        if key_listed(id, &listed) {
            continue;
        }
        medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
        destroyed.push(id);
    }
    let ids = medium.record_ids();
    for id in ids {
        if record_listed(id, &listed) {
            continue;
        }
        medium
            .destroy_record(id, RecordSlot::A)
            .map_err(StoreError::Medium)?;
        medium
            .destroy_record(id, RecordSlot::B)
            .map_err(StoreError::Medium)?;
        destroyed.push(id);
    }
    let slots = KeySlots::read(medium);
    for (addr, bytes) in slots.iter() {
        if is_blank(bytes) {
            continue;
        }
        if decode_slot(bytes).is_none() {
            medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
        }
    }
    destroyed.sort_unstable();
    destroyed.dedup();
    Ok(destroyed)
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

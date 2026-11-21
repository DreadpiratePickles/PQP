//! Commits, session creation and session deletion (§8).
//!
//! A commit programs the new wrapping key, then the cold record when it
//! changes, then the new record, and only then destroys the key it derived
//! from. RAM is updated only after that sequence returns. A medium error
//! poisons the store: the caller reboots instead of retrying the same generation.

use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use zeroize::Zeroize;

use crate::keyring::{self, copy_key, decode_slot, KEY_SLOT_LEN};
use crate::medium::{Medium, MediumError, RecordSlot, SessionStatus, SessionTable, SlotAddr};
use crate::record::{self, cold_id, hot_id, GLOBAL_ID};
use crate::wipe::{is_blank, KeySlots, SecretBuf};
use crate::{StoreError, MAX_SESSIONS};

pub(crate) struct LoadedKey {
    pub generation: u64,
    pub record_slot: RecordSlot,
    pub addr: SlotAddr,
    pub key: SecretBytes<32>,
}

pub(crate) struct LoadedSession {
    pub hot: LoadedKey,
    pub cold_slot: RecordSlot,
    pub cold_generation: u64,
    pub cold_key: SecretBytes<32>,
    /// Highest cold generation ever programmed for this session as far as the
    /// medium shows: at least `cold_generation`, and more when a commit wrote
    /// a cold record and lost power before a hot record named it. The next
    /// cold write takes the generation above it (§8: "a counter that
    /// increases by 1 on every write").
    pub cold_written: u64,
}

pub(crate) struct StepError {
    pub error: StoreError,
    pub wrote: bool,
}

/// The store. Hot and cold bytes are not cached: [`Store::load_session`] reads
/// them back from the medium and opens them under the keys of the last commit.
pub struct Store<M: Medium> {
    medium: M,
    table: SessionTable,
    global: LoadedKey,
    sessions: [Option<LoadedSession>; MAX_SESSIONS],
    /// Sessions whose boot commit failed (S-04): out of service until a boot.
    unavailable: [bool; MAX_SESSIONS],
    poison: Option<StoreError>,
}

impl<M: Medium> core::fmt::Debug for Store<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Store")
            .field("poison", &self.poison)
            .field(
                "sessions",
                &self
                    .table
                    .entries
                    .iter()
                    .filter(|entry| entry.is_some())
                    .count(),
            )
            .finish_non_exhaustive()
    }
}

impl<M: Medium> Store<M> {
    pub(crate) fn from_loaded(
        medium: M,
        table: SessionTable,
        global: LoadedKey,
        sessions: [Option<LoadedSession>; MAX_SESSIONS],
        unavailable: [bool; MAX_SESSIONS],
    ) -> Self {
        Self {
            medium,
            table,
            global,
            sessions,
            unavailable,
            poison: None,
        }
    }

    pub(crate) fn no_sessions() -> [Option<LoadedSession>; MAX_SESSIONS] {
        [(); MAX_SESSIONS].map(|_| None)
    }

    fn guard(&self) -> Result<(), StoreError> {
        match self.poison {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn poison_from(&mut self, step: StepError) -> StoreError {
        if step.wrote
            || matches!(
                step.error,
                StoreError::Medium(MediumError::PowerLoss | MediumError::Io)
            )
        {
            self.poison = Some(step.error);
        }
        step.error
    }

    /// The session table of the last successful global commit.
    #[must_use]
    pub fn table(&self) -> &SessionTable {
        &self.table
    }

    /// `Some` once a call has failed after the medium may have changed (a
    /// power loss, an `Io` error, or any error after the first program of a
    /// commit). From then on every mutating call returns that error and writes
    /// nothing, because a retry would seal the same generation again.
    ///
    /// The failed call's outcome is then not known from its error alone. A
    /// commit, create or delete that failed this way may or may not be durable
    /// (M1-F13: a create can fail on its last step after the global record
    /// already lists the session). The caller must reboot, call
    /// [`Store::boot`], and take [`Store::table`] and [`Store::load_session`]
    /// of the new store as the truth: for P-15, delete a session it finds
    /// there and did not confirm. `None` after a failed call means the call
    /// was refused and nothing of it remains.
    #[must_use]
    pub fn poisoned(&self) -> Option<StoreError> {
        self.poison
    }

    /// The medium, including after a poisoned commit. Reads do not clear a fault.
    #[must_use]
    pub fn medium(&self) -> &M {
        &self.medium
    }

    /// Mutable medium. Arming a fault is the intended use; writing slots through
    /// this borrows past the store's RAM, which a later boot rebuilds.
    pub fn medium_mut(&mut self) -> &mut M {
        &mut self.medium
    }

    /// Give the medium back. Secrets in RAM are wiped by `Drop`.
    #[must_use]
    pub fn into_medium(self) -> M {
        self.medium
    }

    /// Replace the settings and the status of existing rows. Every global
    /// commit reseeds when `rng` accepts the draw, and uses the ordinary
    /// ratchet when it does not (§8).
    ///
    /// The set of rows is not the caller's to change here: a row is added only
    /// by [`Store::create_session`], which writes its records first, and
    /// removed only by [`Store::delete_session`], which destroys its keys
    /// (§8 Session creation and Session deletion). `Lost` is set only by boot
    /// and is never cleared.
    ///
    /// # Errors
    /// [`StoreError::Parse`] if `table` adds or removes a row, changes a row's
    /// fingerprint, or moves a row into or out of [`SessionStatus::Lost`], or
    /// if settings do not fit in a `u16` length. Nothing is written.
    /// A medium error, which poisons the store when the medium may have changed.
    pub fn commit_table<E: Entropy>(
        &mut self,
        table: &SessionTable,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        if !same_rows(&self.table, table) {
            return Err(StoreError::Parse);
        }
        self.commit_global(table, rng)
    }

    /// Commit `table` as the next generation of the global record.
    fn commit_global<E: Entropy>(
        &mut self,
        table: &SessionTable,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        let plain = SecretBuf::new(record::encode_table(table)?);
        match advance(
            &mut self.medium,
            GLOBAL_ID,
            &self.global,
            plain,
            Some(rng),
            None,
        ) {
            Ok(global) => {
                self.global = global;
                self.table = table.clone();
                for index in 0..MAX_SESSIONS {
                    if self.table.entries[index].is_none() {
                        self.sessions[index] = None;
                    }
                }
                Ok(())
            }
            Err(step) => Err(self.poison_from(step)),
        }
    }

    /// Hot record, and the cold record when `cold` is `Some`. `reseed: None` is
    /// the ordinary ratchet. `Some` reseeds, falling back to ordinary if the
    /// draw fails (§8).
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if `s` is out of range or empty;
    /// [`StoreError::Lost`] if the row is lost;
    /// [`StoreError::BootCommit`] if this session's boot commit failed (S-04);
    /// a medium error, which poisons the store when the medium may have changed.
    pub fn commit_session<E: Entropy>(
        &mut self,
        s: u8,
        hot: &[u8],
        cold: Option<&[u8]>,
        reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let index = session_index(s)?;
        if self.table.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        if matches!(self.table.entries[index], Some((_, SessionStatus::Lost))) {
            return Err(StoreError::Lost);
        }
        if self.unavailable[index] {
            return Err(StoreError::BootCommit);
        }
        let Some(session) = self.sessions[index].as_ref() else {
            return Err(StoreError::Lost);
        };
        let from = LoadedKey {
            generation: session.hot.generation,
            record_slot: session.hot.record_slot,
            addr: session.hot.addr,
            key: copy_key(&session.hot.key),
        };
        let mut cold_slot = session.cold_slot;
        let mut cold_generation = session.cold_generation;
        let mut cold_key = copy_key(&session.cold_key);
        let mut cold_written = session.cold_written;
        // End the borrow of `session` before mutating the medium.
        let _ = session;

        let generation = match from.generation.checked_add(1) {
            Some(generation) => generation,
            None => return Err(StoreError::Parse),
        };
        // Both counters are known to fit before anything is drawn or written,
        // so an exhausted counter is a refusal and not a half-made commit.
        let next_cold_generation = match cold {
            Some(_) => Some(cold_written.checked_add(1).ok_or(StoreError::Parse)?),
            None => None,
        };
        // Draw only after the generation is known to fit, so a refusal does not consume entropy.
        let next = keyring::next_wrapping(&from.key, reseed)?;
        let addr = match program_key(
            &mut self.medium,
            hot_id(index),
            generation,
            &next,
            Some(from.addr),
            None,
        ) {
            Ok(addr) => addr,
            Err(step) => return Err(self.poison_from(step)),
        };
        let wrote = true;

        if let (Some(cold_plain), Some(new_generation)) = (cold, next_cold_generation) {
            let new_key = match keyring::derive_cold(&next) {
                Ok(key) => key,
                Err(error) => return Err(self.poison_from(StepError { error, wrote })),
            };
            let new_slot = cold_slot.other();
            let mut plain = SecretBuf::new(cold_plain.to_vec());
            if let Err(step) = program_record(
                &mut self.medium,
                cold_id(index),
                new_slot,
                new_generation,
                &new_key,
                &mut plain,
            ) {
                return Err(self.poison_from(StepError {
                    error: step.error,
                    wrote: true,
                }));
            }
            cold_slot = new_slot;
            cold_generation = new_generation;
            cold_written = new_generation;
            cold_key = new_key;
        }

        let mut envelope = match record::encode_hot(cold_slot, cold_generation, &cold_key, hot) {
            Ok(envelope) => envelope,
            Err(error) => return Err(self.poison_from(StepError { error, wrote })),
        };
        let write_slot = from.record_slot.other();
        if let Err(step) = program_record(
            &mut self.medium,
            hot_id(index),
            write_slot,
            generation,
            &next,
            &mut envelope,
        ) {
            return Err(self.poison_from(StepError {
                error: step.error,
                wrote: true,
            }));
        }

        if let Err(step) = destroy_addr(&mut self.medium, from.addr) {
            return Err(self.poison_from(StepError {
                error: step.error,
                wrote: true,
            }));
        }
        self.sessions[index] = Some(LoadedSession {
            hot: LoadedKey {
                generation,
                record_slot: write_slot,
                addr,
                key: next,
            },
            cold_slot,
            cold_generation,
            cold_key,
            cold_written,
        });
        Ok(())
    }

    /// Write generation 0 of a session, then list it in the global record.
    /// If the global commit fails, the new key and both record slots are destroyed
    /// when power is still on (P-15). Boot step 3 is the backstop when it is not.
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if `s` is out of range;
    /// [`StoreError::SessionExists`] if the row or the fingerprint is taken;
    /// [`StoreError::Parse`] if `status` is [`SessionStatus::Lost`] or settings no longer encode;
    /// [`StoreError::Entropy`] if the first wrapping key cannot be drawn;
    /// a medium error.
    pub fn create_session<E: Entropy>(
        &mut self,
        s: u8,
        fingerprint: [u8; 32],
        status: SessionStatus,
        hot: &[u8],
        cold: &[u8],
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let index = session_index(s)?;
        if self.table.entries[index].is_some() {
            return Err(StoreError::SessionExists);
        }
        if self
            .table
            .entries
            .iter()
            .flatten()
            .any(|(existing, _)| *existing == fingerprint)
        {
            return Err(StoreError::SessionExists);
        }
        if matches!(status, SessionStatus::Lost) {
            return Err(StoreError::Parse);
        }
        let key = keyring::draw32(rng)?;
        let cold_key = keyring::derive_cold(&key)?;
        // wk_0 is fresh (§8 key ratchet). A key slot or record slot left under
        // these record ids belongs to an earlier session at this index: it is
        // destroyed first, so no boot can take it for this session's key.
        if let Err(error) = erase_session_material(&mut self.medium, index) {
            return Err(self.poison_from(StepError {
                error,
                wrote: false,
            }));
        }
        let addr = match program_key(&mut self.medium, hot_id(index), 0, &key, None, None) {
            Ok(addr) => addr,
            Err(step) => return Err(self.fail_create(index, step)),
        };
        let mut cold_plain = SecretBuf::new(cold.to_vec());
        if let Err(step) = program_record(
            &mut self.medium,
            cold_id(index),
            RecordSlot::A,
            0,
            &cold_key,
            &mut cold_plain,
        ) {
            return Err(self.fail_create(index, step));
        }
        let mut envelope = match record::encode_hot(RecordSlot::A, 0, &cold_key, hot) {
            Ok(envelope) => envelope,
            Err(error) => return Err(self.fail_create(index, StepError { error, wrote: true })),
        };
        if let Err(step) = program_record(
            &mut self.medium,
            hot_id(index),
            RecordSlot::A,
            0,
            &key,
            &mut envelope,
        ) {
            return Err(self.fail_create(index, step));
        }
        let mut table = self.table.clone();
        table.entries[index] = Some((fingerprint, status));
        let plain = match record::encode_table(&table) {
            Ok(plain) => SecretBuf::new(plain),
            Err(error) => return Err(self.fail_create(index, StepError { error, wrote: true })),
        };
        match advance(
            &mut self.medium,
            GLOBAL_ID,
            &self.global,
            plain,
            Some(rng),
            None,
        ) {
            Ok(global) => {
                self.global = global;
                self.table = table;
                self.unavailable[index] = false;
                self.sessions[index] = Some(LoadedSession {
                    hot: LoadedKey {
                        generation: 0,
                        record_slot: RecordSlot::A,
                        addr,
                        key,
                    },
                    cold_slot: RecordSlot::A,
                    cold_generation: 0,
                    cold_key,
                    cold_written: 0,
                });
                Ok(())
            }
            Err(step) => Err(self.fail_create(index, step)),
        }
    }

    fn fail_create(&mut self, index: usize, step: StepError) -> StoreError {
        // P-15 destroys a session the global record does not list. If a loadable
        // global record already lists it, the data has to stay: wiping it would
        // make the next boot mark a committed session lost.
        let cleanup = if session_is_listed(&self.medium, index) {
            Ok(())
        } else {
            erase_session_material(&mut self.medium, index)
        };
        let wrote = step.wrote
            || matches!(
                cleanup,
                Err(StoreError::Medium(MediumError::PowerLoss | MediumError::Io))
            );
        self.poison_from(StepError {
            error: step.error,
            wrote,
        })
    }

    /// Commit the global record without this session, then destroy its wrapping keys.
    /// Record slots are left for boot step 3; without the key they do not open.
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if `s` is out of range or empty; a medium error.
    pub fn delete_session<E: Entropy>(
        &mut self,
        s: u8,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let index = session_index(s)?;
        if self.table.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        let mut table = self.table.clone();
        table.entries[index] = None;
        self.commit_global(&table, rng)?;
        self.sessions[index] = None;
        self.unavailable[index] = false;
        match destroy_record_keys(&mut self.medium, hot_id(index)) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.poison = Some(error);
                Err(error)
            }
        }
    }

    /// Decrypt the hot and cold plaintexts of the last commit of session `s`.
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`], [`StoreError::Lost`], [`StoreError::Parse`],
    /// or [`StoreError::BootCommit`] if this session's boot commit failed (S-04).
    /// A failure returns no plaintext, and every opened copy is wiped on every
    /// path: the hot frame holds the cold key. The two buffers returned on
    /// success are the caller's to wipe.
    pub fn load_session(&self, s: u8) -> Result<(Vec<u8>, Vec<u8>), StoreError> {
        let index = session_index(s)?;
        if self.table.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        if matches!(self.table.entries[index], Some((_, SessionStatus::Lost))) {
            return Err(StoreError::Lost);
        }
        if self.unavailable[index] {
            return Err(StoreError::BootCommit);
        }
        let Some(session) = self.sessions[index].as_ref() else {
            return Err(StoreError::Lost);
        };
        let hot_bytes = self
            .medium
            .read_record(hot_id(index), session.hot.record_slot)
            .ok_or(StoreError::Lost)?;
        let opened = record::open_record(&hot_bytes, &session.hot.key).ok_or(StoreError::Lost)?;
        if opened.record_id != hot_id(index) || opened.generation != session.hot.generation {
            return Err(StoreError::Lost);
        }
        let parts = record::decode_hot(&opened.plaintext)?;
        if parts.cold_slot != session.cold_slot
            || parts.cold_generation != session.cold_generation
            || parts.cold_key != session.cold_key
        {
            return Err(StoreError::Parse);
        }
        let cold_bytes = self
            .medium
            .read_record(cold_id(index), session.cold_slot)
            .ok_or(StoreError::Lost)?;
        let mut cold =
            record::open_record(&cold_bytes, &session.cold_key).ok_or(StoreError::Lost)?;
        if cold.record_id != cold_id(index) || cold.generation != session.cold_generation {
            return Err(StoreError::Lost);
        }
        Ok((parts.hot.release(), core::mem::take(&mut cold.plaintext)))
    }
}

/// True when `new` has the rows of `old`: the same indices occupied, each by
/// the same fingerprint, and `Lost` exactly where it was.
fn same_rows(old: &SessionTable, new: &SessionTable) -> bool {
    old.entries
        .iter()
        .zip(new.entries.iter())
        .all(|pair| match pair {
            (None, None) => true,
            (Some((was, old_status)), Some((is, new_status))) => {
                was == is
                    && matches!(old_status, SessionStatus::Lost)
                        == matches!(new_status, SessionStatus::Lost)
            }
            _ => false,
        })
}

pub(crate) fn session_index(session: u8) -> Result<usize, StoreError> {
    let index = usize::from(session);
    if index < MAX_SESSIONS {
        Ok(index)
    } else {
        Err(StoreError::NoSuchSession)
    }
}

/// Commit `plaintext` as generation H+1 derived from `from`, into the record
/// slot that does not hold the loaded generation. `plain` is wiped.
///
/// The new key slot is never in the erase sector of `from` (§8 step 1).
/// `loaded_elsewhere` is the slot of the generation that is loaded when that
/// is not `from` itself (a boot that loaded G below H): the new slot keeps out
/// of its sector too when the ring has room (M1-F14).
pub(crate) fn advance<M: Medium, E: Entropy>(
    medium: &mut M,
    record_id: u16,
    from: &LoadedKey,
    mut plain: SecretBuf,
    reseed: Option<&mut CheckedEntropy<E>>,
    loaded_elsewhere: Option<SlotAddr>,
) -> Result<LoadedKey, StepError> {
    let generation = from.generation.checked_add(1).ok_or(StepError {
        error: StoreError::Parse,
        wrote: false,
    })?;
    let next = keyring::next_wrapping(&from.key, reseed).map_err(|error| StepError {
        error,
        wrote: false,
    })?;
    let addr = program_key(
        medium,
        record_id,
        generation,
        &next,
        Some(from.addr),
        loaded_elsewhere,
    )?;
    if let Err(step) = program_record(
        medium,
        record_id,
        from.record_slot.other(),
        generation,
        &next,
        &mut plain,
    ) {
        return Err(StepError {
            error: step.error,
            wrote: true,
        });
    }
    destroy_addr(medium, from.addr)?;
    Ok(LoadedKey {
        generation,
        record_slot: from.record_slot.other(),
        addr,
        key: next,
    })
}

/// Generation 0 of a record that has no previous key: program the key, then the
/// record in slot A. There is nothing to destroy. `plaintext` is wiped.
pub(crate) fn write_initial<M: Medium>(
    medium: &mut M,
    record_id: u16,
    key: SecretBytes<32>,
    mut plaintext: SecretBuf,
) -> Result<LoadedKey, StepError> {
    let addr = program_key(medium, record_id, 0, &key, None, None)?;
    if let Err(step) = program_record(medium, record_id, RecordSlot::A, 0, &key, &mut plaintext) {
        return Err(StepError {
            error: step.error,
            wrote: true,
        });
    }
    Ok(LoadedKey {
        generation: 0,
        record_slot: RecordSlot::A,
        addr,
        key,
    })
}

fn program_key<M: Medium>(
    medium: &mut M,
    record_id: u16,
    generation: u64,
    key: &SecretBytes<32>,
    not_in: Option<SlotAddr>,
    prefer_not_in: Option<SlotAddr>,
) -> Result<SlotAddr, StepError> {
    let mut image = keyring::encode_slot(record_id, generation, key);
    let result = medium.write_key_slot_avoiding(&image, not_in, prefer_not_in);
    image.zeroize();
    match result {
        Ok(addr) => Ok(addr),
        Err(error) => Err(StepError {
            wrote: matches!(error, MediumError::PowerLoss | MediumError::Io),
            error: StoreError::Medium(error),
        }),
    }
}

fn program_record<M: Medium>(
    medium: &mut M,
    record_id: u16,
    slot: RecordSlot,
    generation: u64,
    key: &SecretBytes<32>,
    plaintext: &mut SecretBuf,
) -> Result<(), StepError> {
    let sealed = record::seal_record(record_id, generation, key, plaintext.as_slice());
    // Sealed or not, the plaintext is not needed again: wipe it before the
    // medium is touched.
    plaintext.wipe();
    let sealed = match sealed {
        Ok(sealed) => sealed,
        Err(error) => {
            return Err(StepError {
                error,
                wrote: false,
            });
        }
    };
    match medium.write_record(record_id, slot, &sealed) {
        Ok(()) => Ok(()),
        Err(error) => Err(StepError {
            error: StoreError::Medium(error),
            wrote: true,
        }),
    }
}

fn destroy_addr<M: Medium>(medium: &mut M, addr: SlotAddr) -> Result<(), StepError> {
    match medium.destroy_key_slot(addr) {
        Ok(()) => Ok(()),
        Err(error) => Err(StepError {
            error: StoreError::Medium(error),
            wrote: true,
        }),
    }
}

/// Destroy every key slot that claims the session's hot or cold record id,
/// then the record slots of both that are still programmed. Keys go first, so
/// a power loss in between leaves ciphertext without a key. Used before a
/// create, for P-15 cleanup and for a lost session. A blank (all-zero) key
/// slot is already destroyed and is skipped; an absent record slot is skipped.
pub(crate) fn erase_session_material<M: Medium>(
    medium: &mut M,
    index: usize,
) -> Result<(), StoreError> {
    destroy_record_keys(medium, hot_id(index))?;
    destroy_record_keys(medium, cold_id(index))?;
    for id in [hot_id(index), cold_id(index)] {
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

pub(crate) fn destroy_record_keys<M: Medium>(
    medium: &mut M,
    record_id: u16,
) -> Result<(), StoreError> {
    let slots = KeySlots::read(medium);
    for (addr, bytes) in slots.iter() {
        if claims_record(bytes, record_id) {
            medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
        }
    }
    Ok(())
}

/// True when any generation of the global record that actually opens lists `index`.
fn session_is_listed<M: Medium>(medium: &M, index: usize) -> bool {
    let slots = KeySlots::read(medium);
    for (_, bytes) in slots.iter() {
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        if slot.record_id != GLOBAL_ID {
            continue;
        }
        for which in [RecordSlot::A, RecordSlot::B] {
            let Some(stored) = medium.read_record(GLOBAL_ID, which) else {
                continue;
            };
            let Some(opened) = record::open_record(&stored, &slot.key) else {
                continue;
            };
            if opened.record_id != GLOBAL_ID || opened.generation != slot.generation {
                continue;
            }
            if let Ok(table) = record::decode_table(&opened.plaintext) {
                if table.entries.get(index).is_some_and(Option::is_some) {
                    return true;
                }
            }
        }
    }
    false
}

fn claims_record(bytes: &[u8; KEY_SLOT_LEN], record_id: u16) -> bool {
    // A valid slot's record id is its first two bytes; an invalid slot is
    // attributed to the id it claims.
    !is_blank(bytes) && u16::from_be_bytes([bytes[0], bytes[1]]) == record_id
}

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
use crate::medium::{
    Medium, MediumError, RecordSlot, SecretSettings, SessionStatus, SessionTable, SlotAddr,
};
use crate::record::{self, cold_id, hot_id, GLOBAL_ID};
use crate::wipe::{is_blank, KeySlots, SecretBuf};
use crate::{StoreError, MAX_SESSIONS};

/// The key a record is loaded under. The slot's address is not kept: a medium
/// that reclaims a sector moves the live slots in it (§8 "Destroying a key
/// slot", case b), so a slot is found by what it holds each time it is needed.
pub(crate) struct LoadedKey {
    pub generation: u64,
    pub record_slot: RecordSlot,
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
    /// The session table as the global record holds it.
    stored: SessionTable,
    /// `stored` with [`SessionStatus::Lost`] shown for every row in `lost`.
    /// Never encoded: lost is not stored (R7-20).
    table: SessionTable,
    /// The secret part of the node-wide settings, committed in every global
    /// record together with `stored`.
    secret: SecretSettings,
    global: LoadedKey,
    sessions: [Option<LoadedSession>; MAX_SESSIONS],
    /// Sessions out of service until a boot, and the error their calls return:
    /// [`StoreError::BootCommit`] (S-04) or [`StoreError::Unavailable`] (a
    /// record of a later version, R7-20).
    down: [Option<StoreError>; MAX_SESSIONS],
    /// Sessions found lost at this boot (S-01, S-02). Held in RAM only and
    /// determined again at the next boot (R7-20).
    lost: [bool; MAX_SESSIONS],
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
        secret: SecretSettings,
        global: LoadedKey,
        sessions: [Option<LoadedSession>; MAX_SESSIONS],
        down: [Option<StoreError>; MAX_SESSIONS],
        lost: [bool; MAX_SESSIONS],
    ) -> Self {
        let shown = shown_table(&table, &lost);
        Self {
            medium,
            stored: table,
            table: shown,
            secret,
            global,
            sessions,
            down,
            lost,
            poison: None,
        }
    }

    /// Why session `index` is out of service, if it is: lost at this boot, or
    /// down until the next one.
    fn out_of_service(&self, index: usize) -> Result<(), StoreError> {
        if self.lost[index] {
            return Err(StoreError::Lost);
        }
        match self.down[index] {
            Some(error) => Err(error),
            None => Ok(()),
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

    /// The session table of the last successful global commit, with each row
    /// found lost at this boot shown as [`SessionStatus::Lost`]. The global
    /// record keeps such a row's own status: lost is not stored (R7-20).
    #[must_use]
    pub fn table(&self) -> &SessionTable {
        &self.table
    }

    /// `Some` once a call has failed after the medium may have changed (a
    /// power loss, an `Io` error, any error after the first program of a
    /// commit, or any failed create that has made a call on the medium, R7-40).
    /// From then on every mutating call returns that error and writes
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
    /// (§8 Session creation and Session deletion). `Lost` is shown by boot
    /// and is not the caller's to set or clear. A row shown lost keeps its
    /// stored status in the global record, whatever `table` says for it.
    ///
    /// # Errors
    /// [`StoreError::Parse`] if `table` adds or removes a row, changes a row's
    /// fingerprint, or moves a row into or out of [`SessionStatus::Lost`]
    /// compared with [`Store::table`], or if settings do not fit in a `u16`
    /// length. Nothing is written.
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
        let mut stored = table.clone();
        for (index, row) in stored.entries.iter_mut().enumerate() {
            if self.lost[index] {
                *row = self.stored.entries[index];
            }
        }
        self.commit_global(&stored, rng)
    }

    /// The secret part of the node-wide settings as the last global commit
    /// holds it (empty on a new store).
    #[must_use]
    pub fn secret_settings(&self) -> &SecretSettings {
        &self.secret
    }

    /// Replace the secret settings in one global commit; the table is
    /// committed as it is. On success the previous value is dropped, which
    /// wipes it; on failure `secret` is dropped and wiped and the previous
    /// value stays.
    ///
    /// # Errors
    /// [`StoreError::Parse`] if `secret` does not fit in a `u16` length, and
    /// nothing is written; a medium error, which poisons the store when the
    /// medium may have changed.
    pub fn commit_secret_settings<E: Entropy>(
        &mut self,
        secret: SecretSettings,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let plain = SecretBuf::new(record::encode_global(&self.stored, secret.expose())?);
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
                self.secret = secret;
                Ok(())
            }
            Err(step) => Err(self.poison_from(step)),
        }
    }

    /// Commit `table` as the next generation of the global record.
    fn commit_global<E: Entropy>(
        &mut self,
        table: &SessionTable,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        let plain = SecretBuf::new(record::encode_global(table, self.secret.expose())?);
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
                self.stored = table.clone();
                for index in 0..MAX_SESSIONS {
                    if self.stored.entries[index].is_none() {
                        self.sessions[index] = None;
                        self.down[index] = None;
                        self.lost[index] = false;
                    }
                }
                self.table = shown_table(&self.stored, &self.lost);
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
    /// [`StoreError::Lost`] if the session was found lost at this boot;
    /// [`StoreError::BootCommit`] if this session's boot commit failed (S-04);
    /// [`StoreError::Unavailable`] if a record of it is of a later version;
    /// a medium error, which poisons the store when the medium may have changed.
    /// A refusal writes nothing.
    pub fn commit_session<E: Entropy>(
        &mut self,
        s: u8,
        hot: &[u8],
        cold: Option<&[u8]>,
        reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let index = session_index(s)?;
        if self.stored.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        self.out_of_service(index)?;
        let Some(session) = self.sessions[index].as_ref() else {
            return Err(StoreError::Lost);
        };
        let from = LoadedKey {
            generation: session.hot.generation,
            record_slot: session.hot.record_slot,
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
        let superseded = match locate(&self.medium, hot_id(index), &from) {
            Ok(superseded) => superseded,
            Err(step) => return Err(self.poison_from(step)),
        };
        // Draw only after the generation is known to fit, so a refusal does not consume entropy.
        let next = keyring::next_wrapping(&from.key, reseed)?;
        if let Err(step) = program_key(
            &mut self.medium,
            hot_id(index),
            generation,
            &next,
            &superseded,
            None,
        ) {
            return Err(self.poison_from(step));
        }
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

        if let Err(step) = destroy_generation(&mut self.medium, hot_id(index), from.generation) {
            return Err(self.poison_from(step));
        }
        self.sessions[index] = Some(LoadedSession {
            hot: LoadedKey {
                generation,
                record_slot: write_slot,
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
    /// a medium error. A refusal for the index, a taken row or fingerprint, a
    /// lost status or the entropy source makes no call on the medium and
    /// leaves the store usable. Every other failure poisons the store until
    /// reboot, after the cleanup has run (R7-40).
    pub fn create_session<E: Entropy>(
        &mut self,
        s: u8,
        fingerprint: [u8; 32],
        status: SessionStatus,
        hot: &[u8],
        cold: &[u8],
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        let parts = NewRecords { hot, cold };
        self.create(s, fingerprint, status, parts, rng, Create::Fresh)
    }

    /// R's replacing pairing (§6.4 "Re-keying in person"): create a Pending
    /// session at the free index `s` beside the one row that already lists
    /// `fingerprint`. The old row stays until [`Store::supersede`] removes it
    /// at promotion. Otherwise as [`Store::create_session`].
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if no row lists `fingerprint`, or `s` is
    /// out of range; [`StoreError::SessionExists`] if `s` is taken or two
    /// rows list it already; otherwise as [`Store::create_session`].
    pub fn create_pending_beside<E: Entropy>(
        &mut self,
        s: u8,
        fingerprint: [u8; 32],
        hot: &[u8],
        cold: &[u8],
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        let parts = NewRecords { hot, cold };
        let status = SessionStatus::Pending;
        self.create(s, fingerprint, status, parts, rng, Create::Beside)
    }

    /// I's replacing pairing at Done (§6.4): create a session at the free
    /// index `s` and, in the same global commit, remove the row `old`, which
    /// must list `fingerprint`, and every other row that lists it (a device
    /// that was R in a replacement still in progress holds two: S1 review
    /// B1); then destroy the removed rows' wrapping keys as
    /// [`Store::delete_session`] does. A power loss leaves either the old rows
    /// or the new one, never both and never neither.
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if `old` is empty, out of range or lists
    /// another fingerprint; otherwise as [`Store::create_session`].
    #[allow(clippy::too_many_arguments)]
    pub fn create_replacing<E: Entropy>(
        &mut self,
        s: u8,
        old: u8,
        fingerprint: [u8; 32],
        status: SessionStatus,
        hot: &[u8],
        cold: &[u8],
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        let old = session_index(old)?;
        let parts = NewRecords { hot, cold };
        self.create(s, fingerprint, status, parts, rng, Create::Replacing(old))
    }

    /// R's promotion of a replacement (§6.4): in one global commit set row
    /// `keep` to `status` and remove row `drop`, which must list the same
    /// fingerprint; then destroy `drop`'s wrapping keys as
    /// [`Store::delete_session`] does.
    ///
    /// # Errors
    /// [`StoreError::NoSuchSession`] if either row is empty or out of range,
    /// or they are one row or list different fingerprints;
    /// [`StoreError::Parse`] for a `Lost` status; a medium error.
    pub fn supersede<E: Entropy>(
        &mut self,
        keep: u8,
        drop: u8,
        status: SessionStatus,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<(), StoreError> {
        self.guard()?;
        let keep = session_index(keep)?;
        let drop = session_index(drop)?;
        let (Some((kept, _)), Some((dropped, _))) =
            (self.stored.entries[keep], self.stored.entries[drop])
        else {
            return Err(StoreError::NoSuchSession);
        };
        if keep == drop || kept != dropped {
            return Err(StoreError::NoSuchSession);
        }
        if matches!(status, SessionStatus::Lost) {
            return Err(StoreError::Parse);
        }
        let mut table = self.stored.clone();
        table.entries[keep] = Some((kept, status));
        table.entries[drop] = None;
        self.commit_global(&table, rng)?;
        self.sessions[drop] = None;
        match destroy_record_keys(&mut self.medium, hot_id(drop)) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.poison = Some(error);
                Err(error)
            }
        }
    }

    fn create<E: Entropy>(
        &mut self,
        s: u8,
        fingerprint: [u8; 32],
        status: SessionStatus,
        parts: NewRecords<'_>,
        rng: &mut CheckedEntropy<E>,
        mode: Create,
    ) -> Result<(), StoreError> {
        let NewRecords { hot, cold } = parts;
        self.guard()?;
        let index = session_index(s)?;
        if self.stored.entries[index].is_some() {
            return Err(StoreError::SessionExists);
        }
        let listed = self
            .table
            .entries
            .iter()
            .flatten()
            .filter(|(existing, _)| *existing == fingerprint)
            .count();
        match mode {
            Create::Fresh if listed > 0 => return Err(StoreError::SessionExists),
            Create::Beside if listed == 0 => return Err(StoreError::NoSuchSession),
            Create::Beside if listed > 1 => return Err(StoreError::SessionExists),
            Create::Replacing(old)
                if !self.stored.entries[old].is_some_and(|(held, _)| held == fingerprint) =>
            {
                return Err(StoreError::NoSuchSession)
            }
            _ => {}
        }
        if matches!(status, SessionStatus::Lost) {
            return Err(StoreError::Parse);
        }
        let mut table = self.stored.clone();
        // Replacing: `old` and every other row of this fingerprint go in the
        // commit that lists the new row.
        let mut removed = [false; MAX_SESSIONS];
        if let Create::Replacing(_) = mode {
            for (at, row) in table.entries.iter_mut().enumerate() {
                if row.is_some_and(|(held, _)| held == fingerprint) {
                    *row = None;
                    removed[at] = true;
                }
            }
        }
        table.entries[index] = Some((fingerprint, status));
        // Refused before anything is drawn or written: a second row for one
        // fingerprint where neither row is Pending does not encode.
        if !record::fingerprints_ok(&table) {
            return Err(StoreError::SessionExists);
        }
        let key = keyring::draw32(rng)?;
        let cold_key = keyring::derive_cold(&key)?;
        // wk_0 is fresh (§8 key ratchet). A key slot or record slot left under
        // these record ids belongs to an earlier session at this index: it is
        // destroyed first, so no boot can take it for this session's key
        // (R7-19 i). A failure of any one of those destroys fails the create
        // before anything of the new session is written, and, as the medium
        // may have changed, stops the store until the next boot.
        if let Err(error) = erase_session_material(&mut self.medium, index) {
            return Err(self.poison_from(StepError { error, wrote: true }));
        }
        if let Err(step) = program_key(&mut self.medium, hot_id(index), 0, &key, &[], None) {
            return Err(self.fail_create(index, step));
        }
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
        let plain = match record::encode_global(&table, self.secret.expose()) {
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
                self.stored = table;
                self.down[index] = None;
                self.lost[index] = false;
                self.table = shown_table(&self.stored, &self.lost);
                self.sessions[index] = Some(LoadedSession {
                    hot: LoadedKey {
                        generation: 0,
                        record_slot: RecordSlot::A,
                        key,
                    },
                    cold_slot: RecordSlot::A,
                    cold_generation: 0,
                    cold_key,
                    cold_written: 0,
                });
                for old in (0..MAX_SESSIONS).filter(|at| removed[*at]) {
                    self.sessions[old] = None;
                    self.down[old] = None;
                    self.lost[old] = false;
                }
                self.table = shown_table(&self.stored, &self.lost);
                for old in (0..MAX_SESSIONS).filter(|at| removed[*at]) {
                    if let Err(error) = destroy_record_keys(&mut self.medium, hot_id(old)) {
                        self.poison = Some(error);
                        return Err(error);
                    }
                }
                Ok(())
            }
            Err(step) => Err(self.fail_create(index, step)),
        }
    }

    fn fail_create(&mut self, index: usize, step: StepError) -> StoreError {
        // P-15 destroys a session the global record does not list. If a loadable
        // global record already lists it, the data has to stay: wiping it would
        // make the next boot find a committed session lost. The cleanup is
        // destroys only and writes nothing under a generation key, so it may
        // follow a failed write (R7-39).
        //
        // Whatever step failed and however the cleanup ends, the store is then
        // stopped until the next boot (R7-40): every call here comes after the
        // create's first call on the medium, so the medium's state is not known
        // from the error alone. Refusals decided from the arguments and the
        // in-RAM table return before the medium is touched and never come here.
        if !session_is_listed(&self.medium, index) {
            // Its outcome does not change what follows: the store is poisoned.
            let _cleanup = erase_session_material(&mut self.medium, index);
        }
        self.poison = Some(step.error);
        step.error
    }

    /// Commit the global record without this session, then destroy its wrapping keys.
    /// Record slots are left for boot step 3; without the key they do not open.
    /// A session that is lost or unavailable at this boot is deleted the same
    /// way: this is the only call that destroys a lost session's material
    /// (R7-20; a replacing pairing deletes the old session through it).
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
        if self.stored.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        let mut table = self.stored.clone();
        table.entries[index] = None;
        self.commit_global(&table, rng)?;
        self.sessions[index] = None;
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
    /// [`StoreError::BootCommit`] if this session's boot commit failed (S-04), or
    /// [`StoreError::Unavailable`] if a record of it is of a later version.
    /// A failure returns no plaintext, and every opened copy is wiped on every
    /// path: the hot frame holds the cold key. The two buffers returned on
    /// success are the caller's to wipe.
    pub fn load_session(&self, s: u8) -> Result<(Vec<u8>, Vec<u8>), StoreError> {
        let index = session_index(s)?;
        if self.stored.entries[index].is_none() {
            return Err(StoreError::NoSuchSession);
        }
        self.out_of_service(index)?;
        let Some(session) = self.sessions[index].as_ref() else {
            return Err(StoreError::Lost);
        };
        let hot_bytes = self
            .medium
            .read_record(hot_id(index), session.hot.record_slot)
            .map_err(StoreError::Medium)?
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
            .map_err(StoreError::Medium)?
            .ok_or(StoreError::Lost)?;
        let mut cold =
            record::open_record(&cold_bytes, &session.cold_key).ok_or(StoreError::Lost)?;
        if cold.record_id != cold_id(index) || cold.generation != session.cold_generation {
            return Err(StoreError::Lost);
        }
        Ok((parts.hot.release(), core::mem::take(&mut cold.plaintext)))
    }
}

/// What a create may find already listed under its fingerprint.
#[derive(Clone, Copy)]
enum Create {
    /// Nothing: [`Store::create_session`].
    Fresh,
    /// Exactly one row: [`Store::create_pending_beside`].
    Beside,
    /// This row and every other row of the fingerprint, removed in the same
    /// global commit: [`Store::create_replacing`].
    Replacing(usize),
}

/// The plaintexts of a new session's generation 0.
struct NewRecords<'a> {
    hot: &'a [u8],
    cold: &'a [u8],
}

/// `table` with the status of every row in `lost` shown as `Lost`.
fn shown_table(table: &SessionTable, lost: &[bool; MAX_SESSIONS]) -> SessionTable {
    let mut shown = table.clone();
    for (row, is_lost) in shown.entries.iter_mut().zip(lost.iter()) {
        if let (Some((_, status)), true) = (row.as_mut(), *is_lost) {
            *status = SessionStatus::Lost;
        }
    }
    shown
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
    advance_lent(
        medium,
        record_id,
        from,
        &mut plain,
        reseed,
        loaded_elsewhere,
    )
}

/// [`advance`] on a lent plaintext, which is wiped once it is sealed. A
/// failure with `wrote` false and [`MediumError::NoErasedLocation`] is a
/// refusal of step 1: nothing was sealed and `plain` is intact, so the caller
/// may make room and call again (boot, ruling U7-S5).
pub(crate) fn advance_lent<M: Medium, E: Entropy>(
    medium: &mut M,
    record_id: u16,
    from: &LoadedKey,
    plain: &mut SecretBuf,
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
    let superseded = locate(medium, record_id, from)?;
    program_key(
        medium,
        record_id,
        generation,
        &next,
        &superseded,
        loaded_elsewhere,
    )?;
    if let Err(step) = program_record(
        medium,
        record_id,
        from.record_slot.other(),
        generation,
        &next,
        plain,
    ) {
        return Err(StepError {
            error: step.error,
            wrote: true,
        });
    }
    destroy_generation(medium, record_id, from.generation)?;
    Ok(LoadedKey {
        generation,
        record_slot: from.record_slot.other(),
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
    program_key(medium, record_id, 0, &key, &[], None)?;
    if let Err(step) = program_record(medium, record_id, RecordSlot::A, 0, &key, &mut plaintext) {
        return Err(StepError {
            error: step.error,
            wrote: true,
        });
    }
    Ok(LoadedKey {
        generation: 0,
        record_slot: RecordSlot::A,
        key,
    })
}

/// Where the valid slot of `loaded` is now. More than one address means the
/// medium was interrupted while it moved the slot (both copies are the same
/// key). None means the key the store is loaded under is no longer on the
/// medium: nothing may be committed on top of that, so it is an `Io` failure.
fn locate<M: Medium>(
    medium: &M,
    record_id: u16,
    loaded: &LoadedKey,
) -> Result<Vec<SlotAddr>, StepError> {
    let slots = KeySlots::read(medium).map_err(|error| StepError {
        error: StoreError::Medium(error),
        wrote: false,
    })?;
    let found: Vec<SlotAddr> = slots
        .iter()
        .filter_map(|(addr, bytes)| {
            decode_slot(bytes)
                .filter(|slot| {
                    slot.record_id == record_id
                        && slot.generation == loaded.generation
                        && slot.key == loaded.key
                })
                .map(|_| addr)
        })
        .collect();
    if found.is_empty() {
        return Err(StepError {
            error: StoreError::Medium(MediumError::Io),
            wrote: false,
        });
    }
    Ok(found)
}

/// Step 1 of a commit: program the slot of the new generation outside the
/// erase sector of the slot it supersedes (§8). `superseded` is empty for
/// generation 0. When the superseded key has two copies in two sectors, the
/// new slot keeps out of the sector of one of them, whichever the ring allows:
/// a refusal for want of room writes nothing, so the other is then tried.
fn program_key<M: Medium>(
    medium: &mut M,
    record_id: u16,
    generation: u64,
    key: &SecretBytes<32>,
    superseded: &[SlotAddr],
    prefer_not_in: Option<SlotAddr>,
) -> Result<(), StepError> {
    let mut image = keyring::encode_slot(record_id, generation, key);
    let mut result = Err(MediumError::NoErasedLocation);
    if superseded.is_empty() {
        result = medium.write_key_slot_avoiding(&image, None, prefer_not_in);
    }
    for addr in superseded {
        result = medium.write_key_slot_avoiding(&image, Some(*addr), prefer_not_in);
        if !matches!(result, Err(MediumError::NoErasedLocation)) {
            break;
        }
    }
    image.zeroize();
    match result {
        Ok(_) => Ok(()),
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

/// Step 4 of a commit: destroy the key slot (r, g), every copy of it.
fn destroy_generation<M: Medium>(
    medium: &mut M,
    record_id: u16,
    generation: u64,
) -> Result<(), StepError> {
    destroy_slots(medium, |bytes| {
        decode_slot(bytes)
            .is_some_and(|slot| slot.record_id == record_id && slot.generation == generation)
    })
    .map_err(|error| StepError { error, wrote: true })
}

/// Destroy every key slot for which `doomed` is true, one at a time.
///
/// The ring is read again after each destroy and no address is carried from
/// one read to the next: a medium that destroys by erasing a sector moves the
/// other slots of that sector (§8 case b). The last read, which finds nothing
/// left, is also the check that the medium really destroyed what it reported:
/// a slot that is still there after as many destroys as the ring had slots is
/// an `Io` failure (R10).
pub(crate) fn destroy_slots<M: Medium>(
    medium: &mut M,
    doomed: impl Fn(&[u8; KEY_SLOT_LEN]) -> bool,
) -> Result<(), StoreError> {
    let mut budget: Option<usize> = None;
    loop {
        let slots = KeySlots::read(medium).map_err(StoreError::Medium)?;
        let Some(addr) = slots
            .iter()
            .find(|(_, bytes)| !is_blank(bytes) && doomed(bytes))
            .map(|(addr, _)| addr)
        else {
            return Ok(());
        };
        let left = budget.get_or_insert(slots.len());
        if *left == 0 {
            return Err(StoreError::Medium(MediumError::Io));
        }
        *left -= 1;
        drop(slots);
        medium.destroy_key_slot(addr).map_err(StoreError::Medium)?;
    }
}

/// Destroy every key slot that claims the session's hot or cold record id,
/// then the record slots of both that are still programmed. Keys go first, so
/// a power loss in between leaves ciphertext without a key. Used before a
/// create (R7-19 i) and for P-15 cleanup, only ever at an index the loaded
/// global record does not list. A blank (all-zero) key slot is already
/// destroyed and is skipped; an absent record slot is skipped.
pub(crate) fn erase_session_material<M: Medium>(
    medium: &mut M,
    index: usize,
) -> Result<(), StoreError> {
    destroy_record_keys(medium, hot_id(index))?;
    destroy_record_keys(medium, cold_id(index))?;
    for id in [hot_id(index), cold_id(index)] {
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

pub(crate) fn destroy_record_keys<M: Medium>(
    medium: &mut M,
    record_id: u16,
) -> Result<(), StoreError> {
    destroy_slots(medium, |bytes| claims_record(bytes, record_id))
}

/// True when any generation of the global record that actually opens lists
/// `index`, and also when the key ring or a global record slot cannot be
/// read: a read error never leads to a destroy (R7-22 ii), so the material is
/// kept for boot to judge.
fn session_is_listed<M: Medium>(medium: &M, index: usize) -> bool {
    let Ok(slots) = KeySlots::read(medium) else {
        return true;
    };
    for (_, bytes) in slots.iter() {
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        if slot.record_id != GLOBAL_ID {
            continue;
        }
        for which in [RecordSlot::A, RecordSlot::B] {
            let stored = match medium.read_record(GLOBAL_ID, which) {
                Ok(Some(stored)) => stored,
                Ok(None) => continue,
                Err(_) => return true,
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

/// A valid slot's record id is its first two bytes; an invalid slot is
/// attributed to the id it claims.
pub(crate) fn claims_record(bytes: &[u8; KEY_SLOT_LEN], record_id: u16) -> bool {
    !is_blank(bytes) && u16::from_be_bytes([bytes[0], bytes[1]]) == record_id
}

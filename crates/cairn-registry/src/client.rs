//! The sans-I/O gossip client: a local replica of the log, checkpoints observed from
//! sources, split-view detection and confirmed lookups.

use crate::entry::{
    next_head, resolve, verify_entry, Checkpoint, IdentityKey, KeyStatus, LogEntry, RegistryId,
    GENESIS_HEAD, MAX_SIGNATURE_BYTES, SIGNATURE_LEN,
};
use crate::RegistryError;
use alloc::vec::Vec;

/// Most conflict records kept for audit; the oldest is dropped beyond it.
pub const MAX_CONFLICT_HISTORY: usize = 32;

/// A checkpoint source, named by the caller (an RPC endpoint, a relay, a peer). The
/// client counts distinct ids; that distinct ids are independent, authenticated sources
/// is the caller's responsibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceId(pub u32);

/// Client bounds. Every bound is enforced; exceeding one is a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Distinct sources that must report exactly the local checkpoint before a lookup
    /// is answered. At least 2: the source the log came from and one independent one.
    pub min_sources: usize,
    /// Largest log the client replicates (heads, 32 bytes each).
    pub max_entries: usize,
    /// Most distinct sources tracked at once (one latest report each, plus up to this
    /// many older reports still ahead of the local log). At least `min_sources`.
    pub max_sources: usize,
    /// Most watched identities.
    pub max_watched: usize,
    /// Most entries kept for watched identities. Only valid, distinct entries are kept,
    /// so only holders of a watched identity's signing keys can fill it.
    pub max_kept: usize,
}

/// Two checkpoints with the same count and different heads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConflictEvidence {
    /// The shared count.
    pub count: u64,
    /// One head.
    pub head_a: [u8; 32],
    /// The other head.
    pub head_b: [u8; 32],
    /// Who reported `head_a`: `None` is the local log.
    pub source_a: Option<SourceId>,
    /// Who reported `head_b`.
    pub source_b: Option<SourceId>,
}

impl ConflictEvidence {
    fn involves(&self, source: SourceId) -> bool {
        self.source_a == Some(source) || self.source_b == Some(source)
    }
}

/// The client. Feed it the log in order ([`Client::ingest`]) and the checkpoints that
/// sources report ([`Client::observe`]); it answers [`Client::lookup`] only when enough
/// sources confirm the local checkpoint and no conflict is active.
pub struct Client {
    registry: RegistryId,
    config: Config,
    watched: Vec<IdentityKey>,
    /// `heads[n]` is the head after `n` entries; `heads[0]` is the genesis head.
    heads: Vec<[u8; 32]>,
    /// Valid, distinct entries of watched identities, in log order.
    kept: Vec<LogEntry>,
    /// The latest report of each source (replaced by its next report).
    latest: Vec<(SourceId, Checkpoint)>,
    /// Earlier reports, replaced while still ahead of the local log, kept until the log
    /// reaches their count and they are checked. Oldest dropped beyond `max_sources`.
    pending: Vec<(SourceId, Checkpoint)>,
    conflict: Option<ConflictEvidence>,
    history: Vec<ConflictEvidence>,
}

impl Client {
    /// A client for `registry` that keeps the valid entries of the `watched` identities.
    ///
    /// # Errors
    /// [`RegistryError::InvalidConfig`] when `min_sources < 2`, `max_entries == 0` or
    /// `max_sources < min_sources`; [`RegistryError::CapacityExceeded`] when `watched`
    /// holds more than `max_watched` distinct identities.
    pub fn new(
        registry: RegistryId,
        config: Config,
        watched: &[IdentityKey],
    ) -> Result<Client, RegistryError> {
        if config.min_sources < 2
            || config.max_entries == 0
            || config.max_sources < config.min_sources
        {
            return Err(RegistryError::InvalidConfig);
        }
        let mut keys: Vec<IdentityKey> = Vec::new();
        for key in watched {
            if keys.iter().any(|k| k.identity() == key.identity()) {
                continue;
            }
            if keys.len() >= config.max_watched {
                return Err(RegistryError::CapacityExceeded);
            }
            keys.push(key.clone());
        }
        Ok(Client {
            registry,
            config,
            watched: keys,
            heads: alloc::vec![GENESIS_HEAD],
            kept: Vec::new(),
            latest: Vec::new(),
            pending: Vec::new(),
            conflict: None,
            history: Vec::new(),
        })
    }

    /// The local checkpoint: the number of entries ingested and the head after them.
    #[must_use]
    pub fn checkpoint(&self) -> Checkpoint {
        let count = self.heads.len().saturating_sub(1);
        Checkpoint {
            count: u64::try_from(count).unwrap_or(u64::MAX),
            head: self.heads.last().copied().unwrap_or(GENESIS_HEAD),
        }
    }

    /// The active conflict, if any. While it is set every call refuses.
    #[must_use]
    pub fn conflict(&self) -> Option<ConflictEvidence> {
        self.conflict
    }

    /// Every conflict recorded (the active one included), oldest first, at most
    /// [`MAX_CONFLICT_HISTORY`]. [`Client::forget_source`] never removes a record.
    #[must_use]
    pub fn conflict_history(&self) -> &[ConflictEvidence] {
        &self.history
    }

    /// Number of entries kept for watched identities.
    #[must_use]
    pub fn kept_len(&self) -> usize {
        self.kept.len()
    }

    fn head_at(&self, count: u64) -> Option<[u8; 32]> {
        usize::try_from(count)
            .ok()
            .and_then(|i| self.heads.get(i))
            .copied()
    }

    fn refuse_if_conflicted(&self) -> Result<(), RegistryError> {
        if self.conflict.is_some() {
            Err(RegistryError::Conflict)
        } else {
            Ok(())
        }
    }

    fn record_conflict(&mut self, evidence: ConflictEvidence) -> RegistryError {
        if self.conflict.is_none() {
            self.conflict = Some(evidence);
            if self.history.len() >= MAX_CONFLICT_HISTORY {
                self.history.remove(0);
            }
            self.history.push(evidence);
        }
        RegistryError::Conflict
    }

    fn reports(&self) -> impl Iterator<Item = &(SourceId, Checkpoint)> {
        self.latest.iter().chain(self.pending.iter())
    }

    /// Whether `entry` is kept: a watched identity, the exact signature length, valid,
    /// and not equal to a kept entry.
    fn keeps(&self, entry: &LogEntry) -> bool {
        if entry.signature.len() != SIGNATURE_LEN {
            return false;
        }
        let Some(key) = self.watched.iter().find(|k| k.identity() == entry.identity) else {
            return false;
        };
        let duplicate = self.kept.iter().any(|k| {
            k.identity == entry.identity
                && k.version == entry.version
                && k.bundle_hash == entry.bundle_hash
        });
        !duplicate && verify_entry(&self.registry, key, entry)
    }

    /// Appends the next log entry and advances the head. Reports at the new count are
    /// checked against the new head; checked reports that are not a source's latest are
    /// dropped.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`] while a conflict is active, or when the new head
    /// contradicts a report at the new count (the entry is then appended and the
    /// conflict recorded); [`RegistryError::OutOfOrder`] when `entry.index` is not the
    /// local count; [`RegistryError::CapacityExceeded`] (`max_entries`, or `max_kept`);
    /// [`RegistryError::MalformedEntry`] for an entry the contract refuses. Nothing is
    /// appended on any other error.
    pub fn ingest(&mut self, entry: LogEntry) -> Result<(), RegistryError> {
        self.refuse_if_conflicted()?;
        let local = self.checkpoint();
        if entry.index != local.count {
            return Err(RegistryError::OutOfOrder);
        }
        if self.heads.len() > self.config.max_entries {
            return Err(RegistryError::CapacityExceeded);
        }
        if entry.version == 0
            || entry.signature.is_empty()
            || entry.signature.len() > MAX_SIGNATURE_BYTES
        {
            return Err(RegistryError::MalformedEntry);
        }
        let keep = self.keeps(&entry);
        if keep && self.kept.len() >= self.config.max_kept {
            return Err(RegistryError::CapacityExceeded);
        }
        let head = next_head(&local.head, &entry);
        self.heads.push(head);
        if keep {
            self.kept.push(entry);
        }
        let count = local.count.saturating_add(1);
        let contradicted = self
            .reports()
            .find(|(_, cp)| cp.count == count && cp.head != head)
            .copied();
        self.pending.retain(|(_, cp)| cp.count > count);
        if let Some((source, cp)) = contradicted {
            return Err(self.record_conflict(ConflictEvidence {
                count,
                head_a: head,
                head_b: cp.head,
                source_a: None,
                source_b: Some(source),
            }));
        }
        Ok(())
    }

    /// Records the checkpoint `source` reports, replacing that source's previous report,
    /// and checks it against the local log and every report held.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`] when it contradicts the local head at its count or
    /// another report with the same count (recorded; active until
    /// [`Client::forget_source`] removes a source it involves), or while a conflict is
    /// active; [`RegistryError::CapacityExceeded`] for a new source when `max_sources`
    /// sources are tracked.
    pub fn observe(&mut self, source: SourceId, cp: Checkpoint) -> Result<(), RegistryError> {
        self.refuse_if_conflicted()?;
        if let Some(local) = self.head_at(cp.count) {
            if local != cp.head {
                return Err(self.record_conflict(ConflictEvidence {
                    count: cp.count,
                    head_a: local,
                    head_b: cp.head,
                    source_a: None,
                    source_b: Some(source),
                }));
            }
        }
        let other = self
            .reports()
            .find(|(_, seen)| seen.count == cp.count && seen.head != cp.head)
            .copied();
        if let Some((other_source, seen)) = other {
            return Err(self.record_conflict(ConflictEvidence {
                count: cp.count,
                head_a: seen.head,
                head_b: cp.head,
                source_a: Some(other_source),
                source_b: Some(source),
            }));
        }
        let local_count = self.checkpoint().count;
        if let Some(slot) = self.latest.iter_mut().find(|(s, _)| *s == source) {
            let previous = core::mem::replace(&mut slot.1, cp);
            if previous != cp && previous.count > local_count {
                if self.pending.len() >= self.config.max_sources {
                    self.pending.remove(0);
                }
                self.pending.push((source, previous));
            }
            return Ok(());
        }
        if self.latest.len() >= self.config.max_sources {
            return Err(RegistryError::CapacityExceeded);
        }
        self.latest.push((source, cp));
        Ok(())
    }

    /// Stops tracking `source`: its reports are dropped, and an active conflict that it
    /// is part of is cleared. The record stays in [`Client::conflict_history`]. This is a
    /// trust decision (that source is judged faulty) and belongs to policy or a human,
    /// never to an automatic retry.
    pub fn forget_source(&mut self, source: SourceId) {
        self.latest.retain(|(s, _)| *s != source);
        self.pending.retain(|(s, _)| *s != source);
        if self.conflict.is_some_and(|c| c.involves(source)) {
            self.conflict = None;
        }
    }

    /// The local checkpoint, if it is confirmed: no active conflict, no source's latest
    /// report ahead of it, and at least `min_sources` distinct sources whose latest
    /// report is exactly the local checkpoint.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`], [`RegistryError::Stale`] or
    /// [`RegistryError::NotConfirmed`].
    pub fn confirmed(&self) -> Result<Checkpoint, RegistryError> {
        self.refuse_if_conflicted()?;
        let local = self.checkpoint();
        let mut agreeing = 0usize;
        for (_, cp) in &self.latest {
            if cp.count > local.count {
                return Err(RegistryError::Stale);
            }
            if *cp == local {
                agreeing = agreeing.saturating_add(1);
            }
        }
        if agreeing < self.config.min_sources {
            return Err(RegistryError::NotConfirmed);
        }
        Ok(local)
    }

    /// What the confirmed log says about the identity of `identity_key` (a spec §5
    /// identity public key frame). See [`resolve`] for the rules.
    ///
    /// # Errors
    /// Any error of [`Client::confirmed`]; [`RegistryError::InvalidIdentityKey`];
    /// [`RegistryError::NotWatched`]; any error of [`resolve`].
    pub fn lookup(&self, identity_key: &[u8]) -> Result<KeyStatus, RegistryError> {
        self.confirmed()?;
        let key = IdentityKey::parse(identity_key)?;
        if !self.watched.iter().any(|k| k.identity() == key.identity()) {
            return Err(RegistryError::NotWatched);
        }
        resolve(&self.registry, &key, &self.kept)
    }
}

//! The sans-I/O gossip client: a local replica of the log, checkpoints observed from
//! sources, split-view detection and confirmed lookups.

use crate::entry::{
    next_head, resolve, Checkpoint, IdentityKey, KeyStatus, LogEntry, RegistryId, GENESIS_HEAD,
    MAX_SIGNATURE_BYTES,
};
use crate::RegistryError;
use alloc::vec::Vec;

/// A checkpoint source, named by the caller (an RPC endpoint, a relay, a peer). The
/// client counts distinct ids; that distinct ids are independent sources is the
/// caller's responsibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceId(pub u32);

/// Client bounds. Every bound is enforced; exceeding one is a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Distinct sources that must report exactly the local checkpoint before a lookup
    /// is answered. At least 2: the source the log came from and one independent one.
    pub min_sources: usize,
    /// Largest log the client replicates.
    pub max_entries: usize,
    /// Largest number of distinct observations kept.
    pub max_observations: usize,
}

/// Two checkpoints with the same count and different heads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConflictEvidence {
    /// The shared count.
    pub count: u64,
    /// One head (the local head when the local log was one side).
    pub head_a: [u8; 32],
    /// The other head.
    pub head_b: [u8; 32],
}

/// The client. Feed it the log in order ([`Client::ingest`]) and the checkpoints that
/// sources report ([`Client::observe`]); it answers [`Client::lookup`] only when enough
/// sources confirm the local checkpoint and no conflict was ever seen.
pub struct Client {
    registry: RegistryId,
    config: Config,
    watched: Vec<[u8; 32]>,
    /// `heads[n]` is the head after `n` entries; `heads[0]` is the genesis head.
    heads: Vec<[u8; 32]>,
    /// Entries of watched identities only, in log order.
    kept: Vec<LogEntry>,
    observations: Vec<(SourceId, Checkpoint)>,
    conflict: Option<ConflictEvidence>,
}

impl Client {
    /// A client for `registry` that keeps the entries of the `watched` identities.
    ///
    /// # Errors
    /// [`RegistryError::InvalidConfig`] when `min_sources < 2`, `max_entries == 0` or
    /// `max_observations < min_sources`.
    pub fn new(
        registry: RegistryId,
        config: Config,
        watched: &[[u8; 32]],
    ) -> Result<Client, RegistryError> {
        if config.min_sources < 2
            || config.max_entries == 0
            || config.max_observations < config.min_sources
        {
            return Err(RegistryError::InvalidConfig);
        }
        let heads = alloc::vec![GENESIS_HEAD];
        Ok(Client {
            registry,
            config,
            watched: watched.to_vec(),
            heads,
            kept: Vec::new(),
            observations: Vec::new(),
            conflict: None,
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

    /// The conflict evidence, once a split view was seen.
    #[must_use]
    pub fn conflict(&self) -> Option<ConflictEvidence> {
        self.conflict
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

    fn record_conflict(&mut self, count: u64, a: [u8; 32], b: [u8; 32]) -> RegistryError {
        if self.conflict.is_none() {
            self.conflict = Some(ConflictEvidence {
                count,
                head_a: a,
                head_b: b,
            });
        }
        RegistryError::Conflict
    }

    /// Appends the next log entry and advances the head.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`] once conflicted, or when the new head contradicts an
    /// observation at the new count; [`RegistryError::OutOfOrder`] when `entry.index`
    /// is not the local count; [`RegistryError::CapacityExceeded`];
    /// [`RegistryError::MalformedEntry`] for an entry the contract refuses. Nothing is
    /// appended on error, except that a contradicted observation is recorded as a
    /// conflict after the append.
    pub fn ingest(&mut self, entry: LogEntry) -> Result<(), RegistryError> {
        self.refuse_if_conflicted()?;
        let count = self.checkpoint().count;
        if entry.index != count {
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
        let watched = self.watched.contains(&entry.identity);
        let head = next_head(&self.checkpoint().head, &entry);
        self.heads.push(head);
        if watched {
            self.kept.push(entry);
        }
        let new_count = count.saturating_add(1);
        let contradicted = self
            .observations
            .iter()
            .find(|(_, cp)| cp.count == new_count && cp.head != head)
            .map(|(_, cp)| cp.head);
        if let Some(other) = contradicted {
            return Err(self.record_conflict(new_count, head, other));
        }
        Ok(())
    }

    /// Records the checkpoint `source` reports and checks it against the local log and
    /// every earlier observation.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`] (sticky) when it contradicts the local head at its
    /// count or another observation with the same count;
    /// [`RegistryError::CapacityExceeded`] when too many distinct observations are kept.
    pub fn observe(&mut self, source: SourceId, cp: Checkpoint) -> Result<(), RegistryError> {
        self.refuse_if_conflicted()?;
        if let Some(local) = self.head_at(cp.count) {
            if local != cp.head {
                return Err(self.record_conflict(cp.count, local, cp.head));
            }
        }
        let other = self
            .observations
            .iter()
            .find(|(_, seen)| seen.count == cp.count && seen.head != cp.head)
            .map(|(_, seen)| seen.head);
        if let Some(other) = other {
            return Err(self.record_conflict(cp.count, other, cp.head));
        }
        if self.observations.contains(&(source, cp)) {
            return Ok(());
        }
        if self.observations.len() >= self.config.max_observations {
            return Err(RegistryError::CapacityExceeded);
        }
        self.observations.push((source, cp));
        Ok(())
    }

    /// The local checkpoint, if it is confirmed: no conflict, no source ahead of it,
    /// and at least `min_sources` distinct sources whose highest reported checkpoint is
    /// exactly the local one.
    ///
    /// # Errors
    /// [`RegistryError::Conflict`], [`RegistryError::Stale`] or
    /// [`RegistryError::NotConfirmed`].
    pub fn confirmed(&self) -> Result<Checkpoint, RegistryError> {
        self.refuse_if_conflicted()?;
        let local = self.checkpoint();
        let mut agreeing: Vec<SourceId> = Vec::new();
        for (source, _) in &self.observations {
            let highest = self
                .observations
                .iter()
                .filter(|(s, _)| s == source)
                .map(|(_, cp)| *cp)
                .max_by_key(|cp| cp.count);
            let Some(highest) = highest else { continue };
            if highest.count > local.count {
                return Err(RegistryError::Stale);
            }
            if highest == local && !agreeing.contains(source) {
                agreeing.push(*source);
            }
        }
        if agreeing.len() < self.config.min_sources {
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
        if !self.watched.contains(&key.identity()) {
            return Err(RegistryError::NotWatched);
        }
        resolve(&self.registry, &key, &self.kept)
    }
}

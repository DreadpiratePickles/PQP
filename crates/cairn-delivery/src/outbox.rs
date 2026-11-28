//! The outbox and its state machine (U6 design note sections 2 to 7).

use alloc::vec::Vec;
use cairn_core::frame::FrameType;
use cairn_core::node::{Node, Output, SessionRow};
use cairn_core::{CapsFailure, CoreError, Fingerprint};
use cairn_primitives::Entropy;
use cairn_store::{Medium, SessionStatus, Store, StoreError, MAX_SESSIONS};
use zeroize::Zeroizing;

use crate::record::{self, Meta, Stored};
use crate::{
    Body, Carriers, DeliveryError, EntryState, EntryView, Event, MessageId, NotSentReason,
    OutboxConfig, Pumped, Refused,
};

/// The session an entry belongs to, as the node's table shows it now
/// (design note section 2, C9O-2).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    /// The table lists no row for the peer.
    Gone,
    /// The send row is served with another `th`.
    Replaced,
    /// A row is listed and not served at this boot. Not gone: it may be
    /// served at the next boot, so it decides nothing.
    Unavailable,
    /// The entry's own session is served.
    Available,
}

/// One row of the region, in RAM. Only `meta` mirrors the region; the rest
/// is rate and display state, which a boot resets (design note section 2).
struct Row {
    /// The store row index.
    s: u8,
    id: MessageId,
    /// `None`: unreadable at this open (T10).
    meta: Option<Meta>,
    attempts: u32,
    next_retry: Option<u64>,
    /// The `now_ms` of the last retryable refusal.
    last_try: u64,
    waiting: bool,
    /// This open has handed the `Sealed` entry's frames to the platform.
    released: bool,
    /// Became not sent during the pump that is running, so T13 waits for the
    /// next one.
    fresh: bool,
}

impl Row {
    fn new(s: u8, id: MessageId, meta: Option<Meta>) -> Self {
        Self {
            s,
            id,
            meta,
            attempts: 0,
            next_retry: None,
            last_try: 0,
            waiting: false,
            released: false,
            fresh: false,
        }
    }

    /// `entries()` order: unreadable rows first, then by `seq`.
    fn order(&self) -> (bool, u64, u8) {
        (
            self.meta.is_some(),
            self.meta.map_or(0, |meta| meta.seq),
            self.s,
        )
    }

    fn stored(&self) -> Option<Stored> {
        self.meta.map(|meta| meta.stored)
    }

    fn view(&self) -> EntryView {
        match self.meta {
            None => EntryView {
                id: self.id,
                seq: 0,
                peer: None,
                th: None,
                carriers: Carriers::from_bits(0),
                state: EntryState::NotSent(NotSentReason::Unreadable),
                body_kept: false,
                not_sent_at_ms: None,
                waiting: false,
                attempts: 0,
                next_retry_ms: None,
            },
            Some(meta) => {
                let (state, not_sent_at_ms) = match meta.stored {
                    Stored::Queued => (EntryState::Queued, None),
                    Stored::Sealed => (EntryState::Sealed, None),
                    Stored::NotSentBody(reason) | Stored::NotSentSealed(reason) => {
                        (EntryState::NotSent(reason), Some(meta.not_sent_at))
                    }
                };
                EntryView {
                    id: self.id,
                    seq: meta.seq,
                    peer: Some(meta.peer),
                    th: Some(meta.th),
                    carriers: meta.carriers,
                    state,
                    body_kept: meta.stored.body_kept(),
                    not_sent_at_ms,
                    waiting: self.waiting,
                    attempts: self.attempts,
                    next_retry_ms: self.next_retry,
                }
            }
        }
    }
}

/// What the global record of a booted region says it is.
enum Region {
    /// The marker of version `0x01`.
    Outbox,
    /// A first open that a power loss interrupted before the marker: no row,
    /// no settings, no secret settings.
    Blank,
    /// Anything else, a marker of another version included.
    Foreign,
}

fn region_of<M: Medium>(store: &Store<M>) -> Region {
    let table = store.table();
    let no_secret = store.secret_settings().is_empty();
    if table.settings == record::settings() && no_secret {
        return Region::Outbox;
    }
    let no_rows = table.entries.iter().all(Option::is_none);
    if table.settings.is_empty() && no_secret && no_rows {
        return Region::Blank;
    }
    Region::Foreign
}

/// A store error of a call that drew: a refused draw is [`DeliveryError::Rng`].
fn from_store(error: StoreError) -> DeliveryError {
    match error {
        StoreError::Entropy => DeliveryError::Rng,
        other => DeliveryError::Store(other),
    }
}

/// A message frame (DATA, DATA_RK: §7.1 table of types) carries a body; a
/// RESYNC does not. Anything that is not a RESYNC counts as a message frame,
/// so a frame of an unknown type is never handed over unsealed (O2).
fn is_resync(frame: &[u8]) -> bool {
    frame.first().copied().and_then(FrameType::from_code) == Some(FrameType::Resync)
}

/// T2f: what of a send's outputs is handed over when the seal commit failed.
/// Message frames (and a frame of a type this build does not know) are
/// dropped (O2, ruling item 4); RESYNC frames, which carry no body and which
/// the core committed, pass; so does every output that is not a frame, such
/// as a `Status` (C9B-4 a): the application must still see it.
fn passes_a_failed_seal(output: &Output) -> bool {
    match output {
        Output::Carrier { frame, .. } => is_resync(frame),
        _ => true,
    }
}

/// The row `Node::send` uses for `peer`, from `Node::sessions`: the first
/// row that is not a served Pending session, otherwise the first
/// (`node/rows.rs` `send_row_of`).
fn send_row<NM: Medium, E: Entropy>(node: &Node<NM, E>, peer: &Fingerprint) -> Option<SessionRow> {
    let rows: Vec<SessionRow> = node
        .sessions()
        .into_iter()
        .filter(|row| row.peer == *peer)
        .collect();
    let served = rows
        .iter()
        .copied()
        .find(|row| !(row.view.is_some() && row.status == SessionStatus::Pending));
    served.or_else(|| rows.first().copied())
}

fn class<NM: Medium, E: Entropy>(node: &Node<NM, E>, peer: &Fingerprint, th: &[u8; 32]) -> Class {
    if !node.sessions().iter().any(|row| row.peer == *peer) {
        return Class::Gone;
    }
    match node.session_th(peer) {
        Some(served) if served == *th => Class::Available,
        Some(_) => Class::Replaced,
        None => Class::Unavailable,
    }
}

/// The node's timer rule (`node/carrier.rs` `gap_passed`): a clock that went
/// back below the last refusal counts as passed, so a wait never lasts
/// longer than its bound.
fn retry_due(row: &Row, now: u64) -> bool {
    row.next_retry
        .is_none_or(|next| now < row.last_try || now >= next)
}

/// T13: the retention bound passed, or the clock went back below the time
/// the entry became not sent (erasure wins).
fn expired(meta: &Meta, now: u64, retention: u64) -> bool {
    now < meta.not_sent_at || now - meta.not_sent_at >= retention
}

/// The persistent outbox over one region (design note 9.1).
pub struct Outbox<M: Medium> {
    store: Store<M>,
    config: OutboxConfig,
    /// Every listed row, in `entries()` order.
    rows: Vec<Row>,
}

impl<M: Medium> Outbox<M> {
    /// Refuse [`DeliveryError::Config`] for a config out of range, then
    /// [`DeliveryError::Rng`] while `node.rng_ok()` is false, with the medium
    /// untouched; boot or format the region (design note section 6); load
    /// every row (T10); return the frames of every `Sealed` entry whose
    /// session is available (T6), in `seq` order. Writes only the store's own
    /// boot commits, a format, and the marker.
    ///
    /// # Errors
    /// The error and the medium: [`DeliveryError::NotAnOutbox`] for a region
    /// with rows or settings but no marker of version `0x01`, nothing of it
    /// destroyed; [`DeliveryError::Rng`] for a refused draw; otherwise the
    /// store's error.
    pub fn open<NM: Medium, E: Entropy>(
        medium: M,
        node: &mut Node<NM, E>,
        config: OutboxConfig,
    ) -> Result<(Self, Vec<Event>), Refused<M>> {
        if !config.is_valid() {
            return Err(Refused {
                error: DeliveryError::Config,
                medium,
            });
        }
        if !node.rng_ok() {
            return Err(Refused {
                error: DeliveryError::Rng,
                medium,
            });
        }
        let mut store = match node.holder_boot(medium) {
            Ok((store, _report)) => store,
            Err(kept) if kept.error == StoreError::Lost => match node.holder_format(kept.medium) {
                Ok(store) => store,
                Err(kept) => {
                    return Err(Refused {
                        error: from_store(kept.error),
                        medium: kept.medium,
                    })
                }
            },
            Err(kept) => {
                return Err(Refused {
                    error: from_store(kept.error),
                    medium: kept.medium,
                })
            }
        };
        match region_of(&store) {
            Region::Outbox => {}
            Region::Blank => {
                let mut table = store.table().clone();
                table.settings = record::settings();
                if let Err(error) = node.holder_commit_table(&mut store, &table) {
                    return Err(Refused {
                        error: from_store(error),
                        medium: store.into_medium(),
                    });
                }
            }
            Region::Foreign => {
                return Err(Refused {
                    error: DeliveryError::NotAnOutbox,
                    medium: store.into_medium(),
                })
            }
        }
        let mut outbox = Self {
            store,
            config,
            rows: Vec::new(),
        };
        outbox.load_rows();
        let mut recovered = Vec::new();
        for at in 0..outbox.rows.len() {
            let row = &outbox.rows[at];
            let Some(meta) = row.meta else {
                continue;
            };
            if meta.stored != Stored::Sealed
                || class(node, &meta.peer, &meta.th) != Class::Available
            {
                // T6u, and T7 at the next pump for a session that ended.
                continue;
            }
            // T6: byte-identical, in order; no write.
            if let Ok(frames) = outbox.frames(row.s) {
                let id = row.id;
                recovered.extend(frames.into_iter().map(|frame| Event::Carrier {
                    id,
                    peer: meta.peer,
                    frame,
                }));
                outbox.rows[at].released = true;
            }
        }
        Ok((outbox, recovered))
    }

    /// Every listed row: readable when both records load and parse as
    /// version `0x01`, otherwise unreadable (T10). Nothing is written or
    /// destroyed for a row that does not load (R7-20).
    fn load_rows(&mut self) {
        let mut rows = Vec::new();
        for (index, listed) in self.store.table().entries.iter().enumerate() {
            let Some((fingerprint, _)) = listed else {
                continue;
            };
            let Ok(s) = u8::try_from(index) else {
                continue;
            };
            let (id, well_formed) = record::row_id(fingerprint);
            let meta = if well_formed { self.read(s) } else { None };
            rows.push(Row::new(s, id, meta));
        }
        rows.sort_by_key(Row::order);
        self.rows = rows;
    }

    /// The meta of row `s` when its records load and both parse.
    fn read(&self, s: u8) -> Option<Meta> {
        let (hot, cold) = self.store.load_session(s).ok()?;
        let (hot, cold) = (Zeroizing::new(hot), Zeroizing::new(cold));
        let meta = record::decode_hot(&hot)?;
        let cold_ok = if meta.stored.body_kept() {
            !cold.is_empty()
        } else {
            // The decoded copies are wiped as they go.
            record::decode_frames(&cold).map(Zeroizing::new).is_some()
        };
        cold_ok.then_some(meta)
    }

    /// The frames of a sealed row, from its cold record.
    fn frames(&self, s: u8) -> Result<Vec<Vec<u8>>, DeliveryError> {
        let (hot, cold) = self.store.load_session(s).map_err(DeliveryError::Store)?;
        let (_hot, cold) = (Zeroizing::new(hot), Zeroizing::new(cold));
        record::decode_frames(&cold).ok_or(DeliveryError::Store(StoreError::Parse))
    }

    /// The body of a row whose cold record holds it, zeroized on drop.
    fn load_body(&self, s: u8) -> Result<Zeroizing<Vec<u8>>, DeliveryError> {
        let (hot, cold) = self.store.load_session(s).map_err(DeliveryError::Store)?;
        drop(Zeroizing::new(hot));
        Ok(Zeroizing::new(cold))
    }

    fn position(&self, id: &MessageId) -> Option<usize> {
        self.rows.iter().position(|row| row.id == *id)
    }

    fn guard(&self) -> Result<(), DeliveryError> {
        match self.store.poisoned() {
            Some(error) => Err(DeliveryError::Poisoned(error)),
            None => Ok(()),
        }
    }

    /// The error of a failed commit of entry `id`: `Unknown` once the store
    /// is poisoned (the commit may be durable; the next open decides),
    /// otherwise the refusal, after which nothing of it remains.
    fn failed(&self, id: MessageId, error: StoreError) -> DeliveryError {
        if self.store.poisoned().is_some() {
            DeliveryError::Unknown { id }
        } else {
            from_store(error)
        }
    }

    /// T1 and T1r. Refusals in this order, each writing and drawing nothing:
    /// `Poisoned`, `Rng` (`rng_ok()` false), `Carrier`, `BodyEmpty`,
    /// `BodyTooLong`, `NoSession`, `Full`, `PeerFull`, then `Rng` for a
    /// refused draw. The id is returned only after the create commit (O1).
    ///
    /// # Errors
    /// As listed; `Unknown { id }` when the create failed after the region
    /// may have changed (the outbox is then poisoned until reboot, and the
    /// next open lists the entry whole or not at all); `Store` for another
    /// refusal of the store, with nothing written.
    pub fn accept<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        peer: &Fingerprint,
        body: &[u8],
        carriers: Carriers,
    ) -> Result<MessageId, DeliveryError> {
        self.guard()?;
        if !node.rng_ok() {
            return Err(DeliveryError::Rng);
        }
        if carriers != Carriers::MESH {
            return Err(DeliveryError::Carrier);
        }
        if body.is_empty() {
            return Err(DeliveryError::BodyEmpty);
        }
        if body.len() > self.config.max_body {
            return Err(DeliveryError::BodyTooLong);
        }
        // R7-C8 (draft §7.8.4): once the exchange is complete, the peer's
        // stated limit, which may be lower than the configured one.
        if node
            .max_user_body(peer)
            .is_some_and(|limit| body.len() > limit)
        {
            return Err(DeliveryError::BodyTooLong);
        }
        let th = node.session_th(peer).ok_or(DeliveryError::NoSession)?;
        if self.rows.len() >= self.config.capacity {
            return Err(DeliveryError::Full);
        }
        let of_peer = self
            .rows
            .iter()
            .filter(|row| row.meta.is_some_and(|meta| meta.peer == *peer))
            .count();
        if of_peer >= self.config.per_peer {
            return Err(DeliveryError::PeerFull);
        }
        let table = self.store.table();
        let s = (0..MAX_SESSIONS)
            .find(|index| table.entries[*index].is_none())
            .and_then(|index| u8::try_from(index).ok())
            .ok_or(DeliveryError::Full)?;
        let mut drawn = [0u8; 16];
        node.holder_id(&mut drawn).map_err(|_| DeliveryError::Rng)?;
        let id = MessageId(drawn);
        // One more than the largest readable `seq`. An unreadable row's
        // `seq` is not known, so an entry accepted while one is listed may
        // take its `seq` and be offered before it once it reads (C9B-3,
        // README): an order change to one peer, never a loss or a second
        // delivery.
        let seq = self
            .rows
            .iter()
            .filter_map(|row| row.meta.map(|meta| meta.seq))
            .max()
            .map_or(0, |max| max.saturating_add(1));
        let meta = Meta {
            seq,
            peer: *peer,
            th,
            carriers,
            stored: Stored::Queued,
            not_sent_at: 0,
        };
        let hot = record::encode_hot(&meta);
        let fingerprint = record::row_fingerprint(&id);
        let created = node.holder_create(
            &mut self.store,
            s,
            fingerprint,
            SessionStatus::Paired,
            &hot,
            body,
        );
        if let Err(error) = created {
            return Err(self.failed(id, error));
        }
        self.rows.push(Row::new(s, id, Some(meta)));
        self.rows.sort_by_key(Row::order);
        Ok(id)
    }

    /// One pass: T7 and T6p, then T13, then the head of every peer (T2 to
    /// T5), the peers in `seq` order of their heads, at most one offer per
    /// peer and at most one commit per entry. Stops at the first error,
    /// which is returned beside the events before it.
    pub fn pump<NM: Medium, E: Entropy>(&mut self, node: &mut Node<NM, E>, now_ms: u64) -> Pumped {
        let mut events = Vec::new();
        let error = self.pump_steps(node, now_ms, &mut events).err();
        Pumped { events, error }
    }

    fn pump_steps<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        self.guard()?;
        for row in &mut self.rows {
            row.fresh = false;
        }
        self.sealed_step(node, now, events)?;
        self.expiry_step(node, now, events)?;
        self.heads_step(node, now, events)
    }

    /// T7, T6p and T6u for every `Sealed` entry.
    fn sealed_step<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let sealed: Vec<MessageId> = self
            .rows
            .iter()
            .filter(|row| row.stored() == Some(Stored::Sealed))
            .map(|row| row.id)
            .collect();
        for id in sealed {
            let Some(at) = self.position(&id) else {
                continue;
            };
            let Some(meta) = self.rows[at].meta else {
                continue;
            };
            match class(node, &meta.peer, &meta.th) {
                Class::Gone => {
                    self.not_sent::<E>(at, NotSentReason::NoSession, now, events)?;
                }
                Class::Replaced => {
                    self.not_sent::<E>(at, NotSentReason::Replaced, now, events)?;
                }
                // T6u: nothing; retried at every later open.
                Class::Unavailable => {}
                Class::Available => {
                    // T6p (C9O-10): defensive. With today's `Node` a session
                    // is served only from `Node::boot`, so one that was not
                    // available at `open` does not become available later in
                    // the same open, and an entry sealed in this open is
                    // released by its seal; this branch then never runs. It
                    // is kept for a core that loads rows after boot: the
                    // frames go out once per open, byte-identical, which
                    // section 5 allows.
                    if !self.rows[at].released {
                        let frames = self.frames(self.rows[at].s)?;
                        events.extend(frames.into_iter().map(|frame| Event::Carrier {
                            id,
                            peer: meta.peer,
                            frame,
                        }));
                        self.rows[at].released = true;
                    }
                }
            }
        }
        Ok(())
    }

    /// T13 for every readable `NotSent` entry that was not sent before this
    /// pump. A refused erase is returned (C9O-11): the body outlives its
    /// retention only with the error shown.
    fn expiry_step<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let retention = self.config.not_sent_retention_ms;
        let due: Vec<MessageId> = self
            .rows
            .iter()
            .filter(|row| !row.fresh)
            .filter(|row| {
                row.meta.is_some_and(|meta| {
                    matches!(
                        meta.stored,
                        Stored::NotSentBody(_) | Stored::NotSentSealed(_)
                    ) && expired(&meta, now, retention)
                })
            })
            .map(|row| row.id)
            .collect();
        for id in due {
            self.erase(node, &id)?;
            events.push(Event::Expired { id });
        }
        Ok(())
    }

    /// The head of every peer: its `Queued` entry with the lowest `seq`.
    fn heads_step<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let mut peers: Vec<Fingerprint> = Vec::new();
        let mut heads: Vec<MessageId> = Vec::new();
        for row in &self.rows {
            if let Some(meta) = row.meta {
                if meta.stored == Stored::Queued && !peers.contains(&meta.peer) {
                    peers.push(meta.peer);
                    heads.push(row.id);
                }
            }
        }
        for id in heads {
            self.head(node, &id, now, events)?;
        }
        Ok(())
    }

    fn head<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        id: &MessageId,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let Some(at) = self.position(id) else {
            return Ok(());
        };
        let Some(meta) = self.rows[at].meta else {
            return Ok(());
        };
        match class(node, &meta.peer, &meta.th) {
            Class::Gone => return self.not_sent::<E>(at, NotSentReason::NoSession, now, events),
            Class::Replaced => return self.not_sent::<E>(at, NotSentReason::Replaced, now, events),
            Class::Unavailable => {
                self.wait(&meta.peer, events);
                return Ok(());
            }
            Class::Available => {}
        }
        let Some(session) = send_row(node, &meta.peer) else {
            self.wait(&meta.peer, events);
            return Ok(());
        };
        if session.status == SessionStatus::Halted || session.view.is_some_and(|view| view.halted) {
            return self.not_sent::<E>(at, NotSentReason::Halted, now, events);
        }
        if session.status == SessionStatus::Pending || session.capped() || session.limit() {
            self.wait(&meta.peer, events);
            return Ok(());
        }
        if !retry_due(&self.rows[at], now) {
            return Ok(());
        }
        let body = self.load_body(self.rows[at].s)?;
        let sent = node.send(&meta.peer, &body);
        drop(body);
        // R7-C8: the exchange gate (K-09) is a wait (T3) that keeps its
        // episode: no attempt, nothing written, `Waiting` shown once.
        if matches!(sent, Err(CoreError::Capability(CapsFailure::K09))) {
            self.wait(&meta.peer, events);
            return Ok(());
        }
        self.rows[at].waiting = false;
        match sent {
            Ok(outputs) => self.seal::<E>(at, outputs, now, events),
            Err(CoreError::Capped | CoreError::Pending) => {
                self.wait(&meta.peer, events);
                Ok(())
            }
            Err(CoreError::UnknownPeer) => {
                self.not_sent::<E>(at, NotSentReason::NoSession, now, events)
            }
            Err(CoreError::Halted | CoreError::HaltedBy(_)) => {
                self.not_sent::<E>(at, NotSentReason::Halted, now, events)
            }
            Err(CoreError::EpochLimit) => {
                self.not_sent::<E>(at, NotSentReason::EpochLimit, now, events)
            }
            Err(CoreError::BodyTooLong | CoreError::BodyEmpty) => {
                self.not_sent::<E>(at, NotSentReason::TooLong, now, events)
            }
            // T4: any other refusal is retryable; RAM only.
            Err(_) => {
                self.back_off(at, now);
                Ok(())
            }
        }
    }

    /// T4's schedule: one more attempt, the next no earlier than the backoff.
    fn back_off(&mut self, at: usize, now: u64) {
        let row = &mut self.rows[at];
        row.attempts = row.attempts.saturating_add(1);
        row.last_try = now;
        row.next_retry = Some(now.saturating_add(self.config.backoff(row.attempts)));
    }

    /// T2 and T2f: commit the entry `Sealed` with the frames the core
    /// released, then hand them over (O2). If the commit fails the message
    /// frames are dropped and the RESYNC frames, which carry no body and
    /// which the core committed, are handed over as `Event::Node`.
    fn seal<E: Entropy>(
        &mut self,
        at: usize,
        outputs: Vec<Output>,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let (id, s) = (self.rows[at].id, self.rows[at].s);
        let Some(meta) = self.rows[at].meta else {
            return Ok(());
        };
        let frames: Vec<&[u8]> = outputs
            .iter()
            .filter_map(|output| match output {
                Output::Carrier { peer, frame } if *peer == meta.peer => Some(frame.as_slice()),
                _ => None,
            })
            .collect();
        let sealed = Meta {
            stored: Stored::Sealed,
            ..meta
        };
        let hot = record::encode_hot(&sealed);
        let committed = match record::encode_frames(&frames) {
            Some(cold) => {
                let cold = Zeroizing::new(cold);
                self.store.commit_session::<E>(s, &hot, Some(&cold), None)
            }
            None => Err(StoreError::Parse),
        };
        if let Err(error) = committed {
            // T2f.
            for output in outputs {
                if passes_a_failed_seal(&output) {
                    events.push(Event::Node(output));
                }
            }
            let error = self.failed(id, error);
            if self.store.poisoned().is_none() {
                self.back_off(at, now);
            }
            return Err(error);
        }
        let row = &mut self.rows[at];
        row.meta = Some(sealed);
        row.released = true;
        row.attempts = 0;
        row.next_retry = None;
        row.waiting = false;
        for output in outputs {
            match output {
                Output::Carrier { peer, frame } if peer == meta.peer => {
                    events.push(Event::Carrier { id, peer, frame });
                }
                other => events.push(Event::Node(other)),
            }
        }
        Ok(())
    }

    /// T5 and T7: commit the entry not sent, hot record only (the body or the
    /// frames stay as its cold record), with the time it became not sent.
    fn not_sent<E: Entropy>(
        &mut self,
        at: usize,
        reason: NotSentReason,
        now: u64,
        events: &mut Vec<Event>,
    ) -> Result<(), DeliveryError> {
        let (id, s) = (self.rows[at].id, self.rows[at].s);
        let Some(meta) = self.rows[at].meta else {
            return Ok(());
        };
        let stored = match meta.stored {
            Stored::Queued => Stored::NotSentBody(reason),
            Stored::Sealed => Stored::NotSentSealed(reason),
            _ => return Ok(()),
        };
        let next = Meta {
            stored,
            not_sent_at: now,
            ..meta
        };
        let hot = record::encode_hot(&next);
        // `commit_session` without a reseed draws nothing; the type parameter
        // only names the source type the call would take.
        if let Err(error) = self.store.commit_session::<E>(s, &hot, None, None) {
            return Err(self.failed(id, error));
        }
        let row = &mut self.rows[at];
        row.meta = Some(next);
        row.fresh = true;
        row.waiting = false;
        events.push(Event::NotSent { id, reason });
        Ok(())
    }

    /// Show every queued entry of `peer` waiting, once per episode (T3).
    fn wait(&mut self, peer: &Fingerprint, events: &mut Vec<Event>) {
        for row in &mut self.rows {
            let queued = row
                .meta
                .is_some_and(|meta| meta.stored == Stored::Queued && meta.peer == *peer);
            if queued && !row.waiting {
                row.waiting = true;
                events.push(Event::Waiting { id: row.id });
            }
        }
    }

    /// Erase row `id` (T8, T9, T13): the global commit without it, then its
    /// wrapping keys destroyed (§8 line 688).
    fn erase<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        id: &MessageId,
    ) -> Result<(), DeliveryError> {
        let at = self.position(id).ok_or(DeliveryError::NotFound)?;
        let s = self.rows[at].s;
        if let Err(error) = node.holder_delete(&mut self.store, s) {
            return Err(self.failed(*id, error));
        }
        self.rows.remove(at);
        Ok(())
    }

    /// T8 and T12: the platform took every frame of a `Sealed` entry; erase
    /// it. Refusals: `Poisoned`, `NotFound`, `WrongState`, `Rng`.
    ///
    /// # Errors
    /// As listed; `Unknown { id }` when the erase failed after the region may
    /// have changed; `Store` for a refusal with nothing written.
    pub fn carried<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        id: &MessageId,
    ) -> Result<(), DeliveryError> {
        self.guard()?;
        let at = self.position(id).ok_or(DeliveryError::NotFound)?;
        if self.rows[at].stored() != Some(Stored::Sealed) {
            return Err(DeliveryError::WrongState);
        }
        if !node.rng_ok() {
            return Err(DeliveryError::Rng);
        }
        self.erase(node, id)
    }

    /// T9 and T11: erase a `Queued`, `NotSent` or unreadable entry. A
    /// `Sealed` one is refused: its frames are out; use `carried`. Refusals:
    /// `Poisoned`, `NotFound`, `WrongState`, `Rng`.
    ///
    /// # Errors
    /// As [`Outbox::carried`].
    pub fn cancel<NM: Medium, E: Entropy>(
        &mut self,
        node: &mut Node<NM, E>,
        id: &MessageId,
    ) -> Result<(), DeliveryError> {
        self.guard()?;
        let at = self.position(id).ok_or(DeliveryError::NotFound)?;
        if self.rows[at].stored() == Some(Stored::Sealed) {
            return Err(DeliveryError::WrongState);
        }
        if !node.rng_ok() {
            return Err(DeliveryError::Rng);
        }
        self.erase(node, id)
    }

    /// Every row, in `seq` order, unreadable rows first.
    #[must_use]
    pub fn entries(&self) -> Vec<EntryView> {
        self.rows.iter().map(Row::view).collect()
    }

    /// The body of an entry that keeps it.
    ///
    /// # Errors
    /// `NotFound`; `WrongState` for `Sealed` and `NotSent` after a seal; the
    /// store's error for an unreadable row.
    pub fn body(&self, id: &MessageId) -> Result<Body, DeliveryError> {
        let at = self.position(id).ok_or(DeliveryError::NotFound)?;
        let row = &self.rows[at];
        match row.stored() {
            Some(stored) if stored.body_kept() => {}
            Some(_) => return Err(DeliveryError::WrongState),
            None => {
                // Unreadable: the store's error, or `WrongState` when the
                // records load and are not this format.
                let (hot, cold) = self
                    .store
                    .load_session(row.s)
                    .map_err(DeliveryError::Store)?;
                drop((Zeroizing::new(hot), Zeroizing::new(cold)));
                return Err(DeliveryError::WrongState);
            }
        }
        let mut body = self.load_body(row.s)?;
        Ok(Body(core::mem::take(&mut *body)))
    }

    /// `Some` once a call failed after the region may have changed; every
    /// later call refuses until a reboot.
    #[must_use]
    pub fn poisoned(&self) -> Option<StoreError> {
        self.store.poisoned()
    }

    /// The region's medium, for a test that counts mutations.
    #[must_use]
    pub fn medium(&self) -> &M {
        self.store.medium()
    }

    /// The region's medium, for a test that arms a fault.
    pub fn medium_mut(&mut self) -> &mut M {
        self.store.medium_mut()
    }

    /// Power loss: RAM is gone, the region is kept.
    #[must_use]
    pub fn into_medium(self) -> M {
        self.store.into_medium()
    }
}

#[cfg(test)]
mod tests {
    use super::passes_a_failed_seal;
    use alloc::vec;
    use cairn_core::frame::FrameType;
    use cairn_core::node::{Output, Status};

    fn carrier(kind: u8) -> Output {
        Output::Carrier {
            peer: [3; 32],
            frame: vec![kind, 1, 2, 3, 4, 5],
        }
    }

    /// C9B-4 (a): a failed seal hands over its statuses (R-04 `RngError` is
    /// one a send returns beside its frames) and its RESYNC frames, and
    /// drops every message frame and every frame of an unknown type.
    #[test]
    fn a_failed_seal_keeps_statuses_and_resyncs_and_drops_message_frames() {
        for status in [Status::RngError, Status::WaitingForPeer, Status::StoreError] {
            let output = Output::Status {
                peer: Some([3; 32]),
                status,
            };
            assert!(passes_a_failed_seal(&output), "{status:?}");
        }
        assert!(passes_a_failed_seal(&Output::Controller(vec![1])));
        assert!(passes_a_failed_seal(&carrier(FrameType::Resync.code())));
        for kind in [FrameType::Data.code(), FrameType::DataRk.code(), 0xee] {
            assert!(!passes_a_failed_seal(&carrier(kind)), "{kind:#x}");
        }
    }
}

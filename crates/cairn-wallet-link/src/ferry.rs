//! The ferry: carries one application message as pieces that each fit one
//! Cairn body, and survives a lossy carrier with an application-level ack and
//! retransmit.
//!
//! Sans-I/O and carrier-agnostic: the caller hands in bodies received from the
//! peer ([`Ferry::on_body`]) and takes out bodies to send ([`Ferry::poll`]).
//! The [`crate::adapters::node`] adapter drives it over a `cairn-core` node; a
//! QR, USB or BLE adapter (slice S7b) drives the same type.
//!
//! Body format (wallet-link v1, this crate's own numbers):
//!
//! | kind | body                                                               |
//! |------|--------------------------------------------------------------------|
//! | 0x01 | `ver | 0x01 | msg_id u64 | index u16 | count u16 | data (>= 1 byte)` |
//! | 0x02 | `ver | 0x02 | msg_id u64 | count u16 | bitmap`                      |
//! | 0x03 | `ver | 0x03 | msg_id u64`                                          |
//!
//! Kind 0x01 is a piece, 0x02 a partial ack (bit `i` of the bitmap, least
//! significant bit of byte `i / 8` first, says piece `i` is held; padding bits
//! are zero), 0x03 says the whole message was delivered.
//!
//! Rules (decisions of 2026-11-23, `stages/00_design/output/decisions.md`):
//! - One ferry per authenticated Cairn session instance, dropped when the
//!   session is replaced. Over a node the ferry is bound to the peer and to
//!   the session's pairing transcript hash, and the adapter replaces a ferry
//!   whose session is gone (a re-pair starts the ids again at the bottom).
//!   Replay protection is the session's; `msg_id` only removes the
//!   duplicates that retransmission makes.
//! - Delivered ids are held in RAM only: after a reboot the message in
//!   flight may be delivered once more, which the signer answers with a
//!   second display and a fresh confirm (ruling 15). An ack is the
//!   receiver's state, so pieces a rebooted receiver lost are sent again.
//! - The sender sends one message at a time, in submit order (stop and wait
//!   per message, a window of pieces inside it). So the receiver's set of the
//!   last [`COMPLETED_IDS`] delivered ids always covers every id the sender
//!   can still retransmit, and nothing is delivered twice.
//! - Memory is bounded: at most [`MAX_OUTGOING`] queued messages, at most
//!   [`MAX_INCOMING`] messages in reassembly, each at most [`MAX_MESSAGE`]
//!   bytes in at most [`MAX_PIECES`] pieces. A piece for a new message when
//!   reassembly is full is dropped, never evicting one in progress; one idle
//!   for `incoming_idle_ms` is discarded by [`Ferry::poll`].
//! - A piece transmitted `max_transmissions` times without an ack fails its
//!   message ([`FerryEvent::Failed`]); nothing retries forever.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

/// The only ferry version this build reads and writes.
pub const FERRY_VERSION: u8 = 0x01;
/// Largest message in bytes.
pub const MAX_MESSAGE: usize = 32 * 1024;
/// Most pieces of one message.
pub const MAX_PIECES: usize = 256;
/// Messages the sender queues at most, the one in flight included.
pub const MAX_OUTGOING: usize = 8;
/// Messages in reassembly at most.
pub const MAX_INCOMING: usize = 2;
/// Delivered message ids the receiver remembers.
pub const COMPLETED_IDS: usize = 64;
/// Bytes of a piece before its data.
pub const PIECE_HEADER: usize = 14;

const K_PIECE: u8 = 0x01;
const K_ACK: u8 = 0x02;
const K_DONE: u8 = 0x03;

/// Smallest body limit the ferry accepts: room for the largest ack (header
/// 12, bitmap 32) and a piece header with 30 data bytes.
pub const MIN_BODY: usize = 44;

/// Bytes before an ack's bitmap: version, kind, msg_id u64, count u16.
const ACK_HEADER: usize = 12;
/// A Done body: version, kind, msg_id u64.
const DONE_LEN: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FerryConfig {
    /// Largest body the carrier takes (for a node, what `Node::send` accepts).
    pub max_body: usize,
    /// Time after a transmission before an unacked piece is sent again.
    pub rto_ms: u64,
    /// Pieces of the message in flight sent by one [`Ferry::poll`] at most.
    pub window: usize,
    /// Transmissions of one piece before its message fails.
    pub max_transmissions: u16,
    /// A message in reassembly that hears nothing for this long is dropped.
    pub incoming_idle_ms: u64,
}

impl FerryConfig {
    /// `max_body`, a 3-second retransmit timer, a window of 8, 16
    /// transmissions per piece and a 60-second reassembly idle limit. These
    /// are this build's choices for the simulated carrier, not measured
    /// carrier figures.
    #[must_use]
    pub fn new(max_body: usize) -> Self {
        Self {
            max_body,
            rto_ms: 3_000,
            window: 8,
            max_transmissions: 16,
            incoming_idle_ms: 60_000,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FerryError {
    /// The configuration cannot carry a message (body limit too small,
    /// window or transmissions zero).
    BadConfig,
    /// The payload is empty, above [`MAX_MESSAGE`] or needs more than
    /// [`MAX_PIECES`] pieces at this body limit.
    BadPayload,
    /// [`MAX_OUTGOING`] messages are queued.
    QueueFull,
    /// A received body is malformed: wrong version or kind, a field out of
    /// range, a length that disagrees, padding bits set.
    Malformed,
    /// A piece disagrees with the first piece seen for its message (count),
    /// or with an earlier copy of the same piece. The message is dropped.
    Inconsistent,
    /// A piece of a new message while [`MAX_INCOMING`] are in reassembly.
    Busy,
    /// The pieces held for a message would exceed [`MAX_MESSAGE`]. The
    /// message is dropped.
    TooLarge,
    /// The body came under a session other than the one this ferry is bound
    /// to (a re-pair replaced it). Nothing changed.
    Stale,
}

/// What the sender learned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FerryEvent {
    /// The peer said the whole message arrived.
    Delivered(u64),
    /// A piece reached `max_transmissions` without an ack; the message was
    /// dropped. The peer may or may not have it.
    Failed(u64),
}

/// What a body from [`Ferry::poll`] is, so a carrier that could not take it
/// can hand it back with [`Ferry::unsent`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Piece { msg_id: u64, index: u16 },
    Ack { msg_id: u64 },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outgoing {
    pub tag: Tag,
    pub body: Vec<u8>,
}

struct OutMsg {
    id: u64,
    pieces: Vec<Vec<u8>>,
    acked: Vec<bool>,
    sent_at: Vec<Option<u64>>,
    sends: Vec<u16>,
}

struct InMsg {
    id: u64,
    count: u16,
    pieces: Vec<Option<Vec<u8>>>,
    held: usize,
    bytes: usize,
    last_heard: u64,
}

/// Which acks are owed: `true` for a full (Done) ack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct AckDue {
    id: u64,
    done: bool,
}

pub struct Ferry {
    config: FerryConfig,
    next_id: u64,
    peer: Option<[u8; 32]>,
    session: Option<[u8; 32]>,
    outgoing: VecDeque<OutMsg>,
    incoming: Vec<InMsg>,
    completed: VecDeque<u64>,
    acks: Vec<AckDue>,
    events: Vec<FerryEvent>,
}

impl core::fmt::Debug for Ferry {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Ferry")
            .field("outgoing", &self.outgoing.len())
            .field("incoming", &self.incoming.len())
            .finish()
    }
}

fn read_u16(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

fn read_u64(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at + 8)?;
    let mut a = [0u8; 8];
    a.copy_from_slice(s);
    Some(u64::from_be_bytes(a))
}

fn bitmap_len(count: u16) -> usize {
    usize::from(count).div_ceil(8)
}

impl Ferry {
    /// A ferry whose first message id is `first_id`, bound to no peer.
    /// The receiver drops a message whose id it already delivered, so ids
    /// must never repeat within one session: over a Cairn node, build the
    /// ferry with [`crate::adapters::node::ferry_for`], which derives the
    /// first id from the session's send position and binds the ferry to the
    /// peer and the session instance; `send_due` refuses a ferry that is not
    /// bound to its peer and replaces one whose session instance is gone.
    ///
    /// # Errors
    /// [`FerryError::BadConfig`].
    pub fn new(config: FerryConfig, first_id: u64) -> Result<Self, FerryError> {
        if config.max_body < MIN_BODY || config.window == 0 || config.max_transmissions == 0 {
            return Err(FerryError::BadConfig);
        }
        Ok(Self {
            config,
            next_id: first_id,
            peer: None,
            session: None,
            outgoing: VecDeque::new(),
            incoming: Vec::new(),
            completed: VecDeque::new(),
            acks: Vec::new(),
            events: Vec::new(),
        })
    }

    /// The peer this ferry was bound to by
    /// [`crate::adapters::node::ferry_for`], if any.
    #[must_use]
    pub fn peer(&self) -> Option<[u8; 32]> {
        self.peer
    }

    /// The pairing transcript hash of the session this ferry was bound to by
    /// [`crate::adapters::node::ferry_for`], if any.
    #[must_use]
    pub fn session(&self) -> Option<[u8; 32]> {
        self.session
    }

    pub(crate) fn bind(&mut self, peer: [u8; 32], session: [u8; 32]) {
        self.peer = Some(peer);
        self.session = Some(session);
    }

    /// Become `fresh`, a ferry for the session that replaced this one's.
    /// Nothing of this ferry is sent, acked or delivered again: every message
    /// still queued is reported [`FerryEvent::Failed`] (the peer may or may
    /// not have it), after the events not yet taken.
    pub(crate) fn renew(&mut self, fresh: Ferry) {
        let mut events = core::mem::take(&mut self.events);
        events.extend(self.outgoing.iter().map(|m| FerryEvent::Failed(m.id)));
        *self = fresh;
        events.append(&mut self.events);
        self.events = events;
    }

    #[must_use]
    pub fn config(&self) -> FerryConfig {
        self.config
    }

    /// Data bytes one piece carries.
    #[must_use]
    pub fn piece_data(&self) -> usize {
        self.config.max_body - PIECE_HEADER
    }

    /// Queue `payload` for sending; returns its message id.
    ///
    /// # Errors
    /// [`FerryError::BadPayload`], [`FerryError::QueueFull`]; nothing is
    /// queued.
    pub fn submit(&mut self, payload: &[u8]) -> Result<u64, FerryError> {
        if payload.is_empty() || payload.len() > MAX_MESSAGE {
            return Err(FerryError::BadPayload);
        }
        let per = self.piece_data();
        let count = payload.len().div_ceil(per);
        if count > MAX_PIECES {
            return Err(FerryError::BadPayload);
        }
        if self.outgoing.len() >= MAX_OUTGOING {
            return Err(FerryError::QueueFull);
        }
        let count16 = u16::try_from(count).map_err(|_| FerryError::BadPayload)?;
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let mut pieces = Vec::with_capacity(count);
        for (index, data) in payload.chunks(per).enumerate() {
            let index16 = u16::try_from(index).map_err(|_| FerryError::BadPayload)?;
            let mut body = Vec::with_capacity(PIECE_HEADER + data.len());
            body.push(FERRY_VERSION);
            body.push(K_PIECE);
            body.extend_from_slice(&id.to_be_bytes());
            body.extend_from_slice(&index16.to_be_bytes());
            body.extend_from_slice(&count16.to_be_bytes());
            body.extend_from_slice(data);
            pieces.push(body);
        }
        self.outgoing.push_back(OutMsg {
            id,
            pieces,
            acked: vec![false; count],
            sent_at: vec![None; count],
            sends: vec![0; count],
        });
        Ok(id)
    }

    /// Messages queued, the one in flight included.
    #[must_use]
    pub fn queued(&self) -> usize {
        self.outgoing.len()
    }

    /// Messages in reassembly.
    #[must_use]
    pub fn receiving(&self) -> usize {
        self.incoming.len()
    }

    /// `true` when nothing is queued, in reassembly or owed as an ack.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.outgoing.is_empty() && self.incoming.is_empty() && self.acks.is_empty()
    }

    /// Events since the last call.
    pub fn take_events(&mut self) -> Vec<FerryEvent> {
        core::mem::take(&mut self.events)
    }

    /// Bodies to send now: the acks owed, then the pieces of the message in
    /// flight that were never sent or whose timer ran out, at most `window`.
    /// Also drops reassembly that has been idle too long and fails a message
    /// whose piece ran out of transmissions.
    pub fn poll(&mut self, now_ms: u64) -> Vec<Outgoing> {
        let idle = self.config.incoming_idle_ms;
        self.incoming
            .retain(|m| now_ms < m.last_heard.saturating_add(idle));
        let mut out = Vec::new();
        for due in core::mem::take(&mut self.acks) {
            if let Some(body) = self.ack_body(due) {
                out.push(Outgoing {
                    tag: Tag::Ack { msg_id: due.id },
                    body,
                });
            }
        }
        while let Some(head) = self.outgoing.front_mut() {
            let rto = self.config.rto_ms;
            let mut failed = false;
            let mut sent = 0usize;
            for i in 0..head.pieces.len() {
                if sent >= self.config.window {
                    break;
                }
                if head.acked[i] {
                    continue;
                }
                let due = match head.sent_at[i] {
                    None => true,
                    Some(at) => now_ms >= at.saturating_add(rto),
                };
                if !due {
                    continue;
                }
                if head.sends[i] >= self.config.max_transmissions {
                    failed = true;
                    break;
                }
                head.sends[i] += 1;
                head.sent_at[i] = Some(now_ms);
                sent += 1;
                out.push(Outgoing {
                    tag: Tag::Piece {
                        msg_id: head.id,
                        index: u16::try_from(i).unwrap_or(u16::MAX),
                    },
                    body: head.pieces[i].clone(),
                });
            }
            if failed {
                let id = head.id;
                // Pieces of the failed message gathered in this call go too.
                out.retain(|o| !matches!(o.tag, Tag::Piece { msg_id, .. } if msg_id == id));
                self.outgoing.pop_front();
                self.events.push(FerryEvent::Failed(id));
                continue;
            }
            break;
        }
        out
    }

    /// The carrier did not take `tag`'s body (for a node, `Capped`): it is
    /// owed again and goes out on the next [`Ferry::poll`].
    pub fn unsent(&mut self, tag: Tag) {
        match tag {
            Tag::Ack { msg_id } => {
                let done = self.completed.contains(&msg_id);
                self.owe_ack(msg_id, done);
            }
            Tag::Piece { msg_id, index } => {
                if let Some(m) = self.outgoing.iter_mut().find(|m| m.id == msg_id) {
                    let i = usize::from(index);
                    if let (Some(at), Some(n)) = (m.sent_at.get_mut(i), m.sends.get_mut(i)) {
                        *at = None;
                        *n = n.saturating_sub(1);
                    }
                }
            }
        }
    }

    fn owe_ack(&mut self, id: u64, done: bool) {
        if let Some(due) = self.acks.iter_mut().find(|a| a.id == id) {
            due.done |= done;
        } else {
            self.acks.push(AckDue { id, done });
        }
    }

    fn ack_body(&self, due: AckDue) -> Option<Vec<u8>> {
        let mut body = vec![FERRY_VERSION];
        if due.done || self.completed.contains(&due.id) {
            body.push(K_DONE);
            body.extend_from_slice(&due.id.to_be_bytes());
            return Some(body);
        }
        let m = self.incoming.iter().find(|m| m.id == due.id)?;
        body.push(K_ACK);
        body.extend_from_slice(&m.id.to_be_bytes());
        body.extend_from_slice(&m.count.to_be_bytes());
        let mut bitmap = vec![0u8; bitmap_len(m.count)];
        for (i, piece) in m.pieces.iter().enumerate() {
            if piece.is_some() {
                bitmap[i / 8] |= 1 << (i % 8);
            }
        }
        body.extend_from_slice(&bitmap);
        Some(body)
    }

    /// One body from the peer, received under `session`: for a ferry over a
    /// node, the transcript hash of the session that delivered it
    /// (`Node::session_th`, read right after the `on_carrier` call that
    /// output the body); `None` for a carrier with no Cairn session. A body
    /// whose `session` is not the one this ferry is bound to
    /// ([`Ferry::session`], `None` for an unbound ferry) is refused with
    /// [`FerryError::Stale`] and changes nothing: no delivery, no ack. Returns
    /// a message when this body completed it; every message is returned at
    /// most once.
    ///
    /// # Errors
    /// A [`FerryError`]; nothing is returned and, for `Inconsistent` and
    /// `TooLarge`, the message in reassembly is dropped.
    pub fn on_body(
        &mut self,
        body: &[u8],
        session: Option<[u8; 32]>,
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, FerryError> {
        if session != self.session {
            return Err(FerryError::Stale);
        }
        if body.len() < DONE_LEN || body[0] != FERRY_VERSION {
            return Err(FerryError::Malformed);
        }
        let id = read_u64(body, 2).ok_or(FerryError::Malformed)?;
        match body[1] {
            K_PIECE => self.on_piece(id, body, now_ms),
            K_ACK => {
                self.on_ack(id, body)?;
                Ok(None)
            }
            K_DONE => {
                if body.len() != DONE_LEN {
                    return Err(FerryError::Malformed);
                }
                if self.outgoing.front().is_some_and(|m| m.id == id) {
                    self.outgoing.pop_front();
                    self.events.push(FerryEvent::Delivered(id));
                }
                Ok(None)
            }
            _ => Err(FerryError::Malformed),
        }
    }

    fn on_ack(&mut self, id: u64, body: &[u8]) -> Result<(), FerryError> {
        let count = read_u16(body, 10).ok_or(FerryError::Malformed)?;
        if count == 0 || usize::from(count) > MAX_PIECES {
            return Err(FerryError::Malformed);
        }
        let map = body.get(ACK_HEADER..).ok_or(FerryError::Malformed)?;
        if map.len() != bitmap_len(count) {
            return Err(FerryError::Malformed);
        }
        let n = usize::from(count);
        for i in n..map.len() * 8 {
            if map[i / 8] & (1 << (i % 8)) != 0 {
                return Err(FerryError::Malformed);
            }
        }
        let Some(head) = self.outgoing.front_mut() else {
            return Ok(());
        };
        if head.id != id {
            return Ok(());
        }
        if head.pieces.len() != n {
            return Err(FerryError::Inconsistent);
        }
        let held = |i: usize| map[i / 8] & (1 << (i % 8)) != 0;
        let all = (0..n).all(|i| head.acked[i] || held(i));
        if all {
            // A receiver holding every piece says Done, never a partial ack.
            // This one lost pieces it acked before (a reboot, or reassembly
            // dropped when idle): its bitmap is what it holds now, and the
            // rest goes out again. Without this the sender would count every
            // piece acked, send nothing and wait for a Done forever.
            for i in 0..n {
                head.acked[i] = held(i);
            }
        } else {
            for i in 0..n {
                if held(i) {
                    head.acked[i] = true;
                }
            }
        }
        Ok(())
    }

    fn on_piece(
        &mut self,
        id: u64,
        body: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, FerryError> {
        let index = read_u16(body, 10).ok_or(FerryError::Malformed)?;
        let count = read_u16(body, 12).ok_or(FerryError::Malformed)?;
        let data = body.get(PIECE_HEADER..).ok_or(FerryError::Malformed)?;
        if data.is_empty()
            || count == 0
            || usize::from(count) > MAX_PIECES
            || index >= count
            || body.len() > self.config.max_body
        {
            return Err(FerryError::Malformed);
        }
        if self.completed.contains(&id) {
            // A retransmission of a delivered message: say Done again.
            self.owe_ack(id, true);
            return Ok(None);
        }
        let at = match self.incoming.iter().position(|m| m.id == id) {
            Some(at) => at,
            None => {
                if self.incoming.len() >= MAX_INCOMING {
                    return Err(FerryError::Busy);
                }
                self.incoming.push(InMsg {
                    id,
                    count,
                    pieces: vec![None; usize::from(count)],
                    held: 0,
                    bytes: 0,
                    last_heard: now_ms,
                });
                self.incoming.len() - 1
            }
        };
        let m = &mut self.incoming[at];
        if m.count != count {
            self.incoming.remove(at);
            return Err(FerryError::Inconsistent);
        }
        m.last_heard = now_ms;
        let i = usize::from(index);
        match &m.pieces[i] {
            Some(held) if held.as_slice() != data => {
                self.incoming.remove(at);
                return Err(FerryError::Inconsistent);
            }
            Some(_) => {}
            None => {
                if m.bytes + data.len() > MAX_MESSAGE {
                    self.incoming.remove(at);
                    return Err(FerryError::TooLarge);
                }
                m.bytes += data.len();
                m.held += 1;
                m.pieces[i] = Some(data.to_vec());
            }
        }
        if m.held < usize::from(m.count) {
            self.owe_ack(id, false);
            return Ok(None);
        }
        let m = self.incoming.remove(at);
        let mut payload = Vec::with_capacity(m.bytes);
        for piece in m.pieces.into_iter().flatten() {
            payload.extend_from_slice(&piece);
        }
        if self.completed.len() >= COMPLETED_IDS {
            self.completed.pop_front();
        }
        self.completed.push_back(id);
        self.owe_ack(id, true);
        Ok(Some(payload))
    }
}

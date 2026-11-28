//! The mailbox carrier of the acceptance harness (plan unit S1-U1): one relay
//! per conversation, one queue per direction, created through the in-process
//! transport, replaces the per-direction `cairn-sim` channel.
//!
//! Queue `d` is written by side `d` and read by side `1 - d`. The harness draws
//! each queue's `queue_secret` and `recv_cap` from its own seeded stream (never
//! from a node's entropy) and installs them directly: control messages and
//! descriptors are a later unit (S1-U3). Experimental: no claim of safety.

use std::collections::{HashMap, HashSet};

use cairn_mailbox::wire::{self, CreateFields, Response};
use cairn_mailbox::{
    cell_digest, open_cell, put_frame, recv_verifier, seal_cell, send_verifier, CellKeys, PutError,
    PutOutcome, QueueClient, QueueShape, RecvQueue, Transport, TransportError,
};
use cairn_primitives::{hash, SecretBytes};
use cairn_relay::{IdSource, InProcessLink, MemStore, Policy, Relay, SharedRelay, Store};
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::sync::{Arc, Mutex};

/// A queue holds 1024 cells (draft 4.5: "`quota_cells` 1024").
const QUOTA_CELLS: u16 = 1024;
/// A stored cell is kept 14 days (draft 4.5: "`retention_s` 14 days").
const RETENTION_S: u32 = 14 * SECONDS_PER_DAY;
/// A queue accepts PUT for 30 days (draft 4.5: "`lifetime_s` 30 days").
const LIFETIME_S: u32 = 30 * SECONDS_PER_DAY;
const SECONDS_PER_DAY: u32 = 86_400;
/// `max_cells` of every FETCH: the draft's largest page (draft 4.2 FETCH).
const MAX_CELLS: u8 = wire::MAX_PAGE;
/// Mixed into the scenario seed for the harness's own stream.
const STREAM: u64 = 0x4D41_494C_424F_5853;

/// The shortest receipt commit that returns, in medium mutations (measured:
/// 3 or 4 on every accepted frame of the held-out run). A power cut at
/// mutation index `COMMIT_MIN_MUTATIONS - 1` or later in a receipt call
/// strikes the last step of the commit; earlier cuts leave the frame
/// acceptable. `driver.rs` stops the run as a harness failure if a commit
/// of 1 or 2 mutations is ever seen, so the figure cannot drift unnoticed.
pub const COMMIT_MIN_MUTATIONS: u64 = 3;

/// What the end audit found a still-held cell to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldClass {
    /// Its frame was accepted and the cell was never deleted although the
    /// client had every chance: a violation (`CellNeverDeleted`).
    NeverDeleted,
    /// Its frame was accepted and deleted; the sender re-put a byte-identical
    /// copy after the recipient's deleted-digest set (RAM) was lost. Allowed,
    /// counted apart (draft 4.6, first kind of residue).
    RePutResidue,
    /// A message lost for good: power was cut in the last step of its
    /// receipt's commit, so the state is saved, the body was never released
    /// and the cell can no longer be opened. Offered once more at the end the
    /// core says `NoTag`, and the cut is on record. Allowed, counted apart
    /// (spec v0.3 7.4).
    LostAtCommit,
    /// Never accepted, yet the core accepts it when offered at the end: the
    /// client skipped it. A violation (`CellNotReoffered`).
    NotReoffered,
    /// Never accepted and not explained: a violation (`CellNeverAccepted`).
    NeverAccepted,
}

/// A cell still held at the relay at the end of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldCell {
    /// The queue: written by side `queue`, read by side `1 - queue`.
    pub queue: u8,
    pub seq: u64,
    /// The frame was accepted by the core (earlier, or at the end audit).
    pub accepted: bool,
    /// The cell is a message lost at a power cut in the last step of its
    /// receipt's commit (`HeldClass::LostAtCommit`). The field keeps its first
    /// name, "in doubt", because committed tests read it.
    pub in_doubt: bool,
    pub class: HeldClass,
}

/// A held cell as the relay has it, with what the harness knows of its frame.
#[derive(Clone, Debug)]
pub struct HeldFrame {
    pub queue: u8,
    pub seq: u64,
    pub cell_digest: [u8; 32],
    /// The opened frame; `None` when the cell does not open.
    pub frame: Option<Vec<u8>>,
    /// The core accepted this frame at an earlier offer.
    pub accepted: bool,
    /// The cut index (medium mutation, 0-based, within the call) of the power
    /// loss that met this frame's offer, when one did.
    pub cut_index: Option<u64>,
    /// The cell was stored, deleted, and stored again.
    pub reput: bool,
    /// The reader's client no longer remembers deleting this cell.
    pub forgotten: bool,
}

/// What the core said when the end audit offered a held frame once more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinalOffer {
    Accepted,
    NoTag,
    /// `Kept`, `NotCommitted`, or no call could run.
    Other,
}

/// The rule of the end audit for one held cell (plan S1-U1 pass rule, with
/// review findings S1B-1 and S1B-4).
#[must_use]
pub fn classify(held: &HeldFrame, final_offer: Option<FinalOffer>) -> HeldClass {
    if held.accepted {
        return if held.reput && held.forgotten {
            HeldClass::RePutResidue
        } else {
            HeldClass::NeverDeleted
        };
    }
    match final_offer {
        Some(FinalOffer::Accepted) => HeldClass::NotReoffered,
        Some(FinalOffer::NoTag)
            if held
                .cut_index
                .is_some_and(|k| k >= COMMIT_MIN_MUTATIONS - 1) =>
        {
            HeldClass::LostAtCommit
        }
        _ => HeldClass::NeverAccepted,
    }
}

/// The relay's `recv_id` and `send_id` come from a counter, so a run is
/// reproducible.
struct CounterIds(u64);

impl IdSource for CounterIds {
    fn draw_id(&mut self) -> [u8; 16] {
        self.0 += 1;
        let mut id = [0u8; 16];
        id[8..].copy_from_slice(&self.0.to_be_bytes());
        id
    }
}

/// What the harness installed for one queue (test values).
struct QueueSetup {
    recv_id: [u8; 16],
    recv_cap: [u8; 32],
    queue_secret: [u8; 32],
    shape: QueueShape,
}

impl QueueSetup {
    fn keys(&self) -> Result<CellKeys, String> {
        CellKeys::derive(&SecretBytes::new(self.queue_secret)).map_err(|e| format!("derive: {e:?}"))
    }
}

/// What one PUT attempt of the outbox came to.
pub enum PutStep {
    Stored,
    /// QUOTA, BUSY, RATE, NOQUEUE or a lost link: the frame stays queued.
    Retry,
    /// The frame can never be put (too long or too short): dropped and counted.
    Dropped,
}

pub struct Mailbox {
    relay: SharedRelay,
    setups: [QueueSetup; 2],
    put_keys: [CellKeys; 2],
    put_links: [InProcessLink; 2],
    poll_links: [InProcessLink; 2],
    clients: [QueueClient; 2],
    /// Per queue: SHA-256 of every frame the core accepted from it.
    accepted: [HashSet<[u8; 32]>; 2],
    /// Per queue: SHA-256 of every frame whose offer a power loss cut, with
    /// the cut's index within the call (medium mutations, 0-based).
    cut: [HashMap<[u8; 32], u64>; 2],
    /// Per queue: cells stored, deleted and stored again.
    reput: [HashSet<[u8; 32]>; 2],
    /// Per queue: cell digest to frame digest of every cell the relay stored.
    puts: [HashMap<[u8; 32], [u8; 32]>; 2],
    /// Planted fault G2: every cell the reader deleted is put once more, by a
    /// sender that re-releases a frame the relay already stored.
    reput_every: bool,
    /// Frame by cell digest of every cell put while `reput_every` is set.
    released: [HashMap<[u8; 32], Vec<u8>>; 2],
    /// Per queue: frames waiting to be put again.
    pending_reput: [Vec<Vec<u8>>; 2],
    /// Frames refused as too long or too short for the cell (zero required).
    pub oversize: u64,
    /// Harness failures that must never happen on an in-process link.
    pub failures: Vec<String>,
}

fn create(link: &mut InProcessLink, setup: &QueueSetup) -> Result<QueueSetup, String> {
    let keys = setup.keys()?;
    let request = wire::create_request(&CreateFields {
        recv_verifier: recv_verifier(&SecretBytes::new(setup.recv_cap)),
        send_verifier: send_verifier(keys.send_cap()),
        cell_len: setup.shape.cell_len,
        quota_cells: QUOTA_CELLS,
        retention_s: RETENTION_S,
        lifetime_s: LIFETIME_S,
        token: Vec::new(),
    })
    .ok_or("CREATE not encodable")?;
    let answer = link
        .exchange(&request)
        .map_err(|e| format!("CREATE: {e:?}"))?;
    match wire::parse_response(&answer, setup.shape.cell_len) {
        Ok(Response::Created {
            recv_id,
            send_id,
            cell_len,
            quota_cells,
            ..
        }) if cell_len == setup.shape.cell_len && quota_cells == QUOTA_CELLS => Ok(QueueSetup {
            recv_id,
            recv_cap: setup.recv_cap,
            queue_secret: setup.queue_secret,
            shape: QueueShape { send_id, cell_len },
        }),
        other => Err(format!("CREATE answered {other:?}")),
    }
}

fn client(setup: &QueueSetup, side: usize) -> Result<QueueClient, String> {
    Ok(QueueClient::new(
        RecvQueue {
            session: u32::try_from(side).map_err(|_| "side".to_string())?,
            recv_id: setup.recv_id,
            recv_cap: SecretBytes::new(setup.recv_cap),
            keys: setup.keys()?,
            shape: setup.shape,
        },
        MAX_CELLS,
    ))
}

impl Mailbox {
    /// One relay and two queues, `cell_len` each: at least the receiving
    /// side's profile `max_frame` + 30, so every frame the core seals fits a
    /// cell (plan S1-U1 "Cell length"). `seed` is the conversation's.
    ///
    /// # Errors
    /// A reason when the relay refuses a CREATE or an answer is not as expected.
    pub fn new(seed: u64, max_frame: usize) -> Result<Mailbox, String> {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ STREAM);
        let relay: SharedRelay = Arc::new(Mutex::new(Relay::new(
            MemStore::new(),
            Box::new(CounterIds(0)),
        )));
        relay
            .lock()
            .map_err(|_| "relay lock".to_string())?
            .set_policy(Policy::default());
        let cell_len = max_frame
            .checked_add(30)
            .and_then(|n| u16::try_from(n).ok())
            .map(|n| n.max(wire::MIN_CELL_LEN))
            .ok_or("cell_len does not fit a u16")?;
        let mut admin = InProcessLink::new(relay.clone());
        let draw = |rng: &mut ChaCha8Rng| {
            let mut bytes = [0u8; 32];
            rng.fill_bytes(&mut bytes);
            bytes
        };
        let mut made = Vec::new();
        for _ in 0..2 {
            let wanted = QueueSetup {
                recv_id: [0; 16],
                recv_cap: draw(&mut rng),
                queue_secret: draw(&mut rng),
                shape: QueueShape {
                    send_id: [0; 16],
                    cell_len,
                },
            };
            made.push(create(&mut admin, &wanted)?);
        }
        let (Some(q1), Some(q0)) = (made.pop(), made.pop()) else {
            return Err("two queues".into());
        };
        let setups = [q0, q1];
        let put_keys = [setups[0].keys()?, setups[1].keys()?];
        Ok(Mailbox {
            clients: [client(&setups[1], 0)?, client(&setups[0], 1)?],
            put_links: [
                InProcessLink::new(relay.clone()),
                InProcessLink::new(relay.clone()),
            ],
            poll_links: [
                InProcessLink::new(relay.clone()),
                InProcessLink::new(relay.clone()),
            ],
            relay,
            setups,
            put_keys,
            accepted: [HashSet::new(), HashSet::new()],
            cut: [HashMap::new(), HashMap::new()],
            reput: [HashSet::new(), HashSet::new()],
            puts: [HashMap::new(), HashMap::new()],
            reput_every: false,
            released: [HashMap::new(), HashMap::new()],
            pending_reput: [Vec::new(), Vec::new()],
            oversize: 0,
            failures: Vec::new(),
        })
    }

    /// A node's power loss: its queue client, with the RAM deleted-digest set,
    /// is rebuilt. The relay is not touched.
    pub fn reset_client(&mut self, side: usize) {
        let queue = 1 - (side & 1);
        match client(&self.setups[queue], side & 1) {
            Ok(fresh) => self.clients[side & 1] = fresh,
            Err(reason) => self.failures.push(reason),
        }
    }

    /// Planted fault G2 (build review): the sender puts every cell the reader
    /// deleted once more.
    pub fn plant_reput_every(&mut self) {
        self.reput_every = true;
    }

    /// The cells the relay holds in `queue` now (digests).
    #[must_use]
    pub fn held_digests(&self, queue: usize) -> HashSet<[u8; 32]> {
        let Ok(relay) = self.relay.lock() else {
            return HashSet::new();
        };
        relay
            .store()
            .find_by_recv_id(&self.setups[queue & 1].recv_id)
            .map(|r| r.cells.iter().map(|c| c.digest).collect())
            .unwrap_or_default()
    }

    /// Reader `side` finished a fetch cycle that began with `before` held in
    /// its queue: every cell gone since was deleted. A deleted cell whose frame
    /// was accepted, and that was not re-put before, is queued for a re-put
    /// when the sender re-releases frames.
    pub fn note_cycle(&mut self, side: usize, before: &HashSet<[u8; 32]>) {
        let queue = 1 - (side & 1);
        let now = self.held_digests(queue);
        let mut gone: Vec<[u8; 32]> = before.difference(&now).copied().collect();
        gone.sort_unstable();
        for cell in gone {
            let accepted = self.puts[queue]
                .get(&cell)
                .is_some_and(|frame| self.accepted[queue].contains(frame));
            if self.reput_every && accepted && !self.reput[queue].contains(&cell) {
                if let Some(frame) = self.released[queue].get(&cell) {
                    self.pending_reput[queue].push(frame.clone());
                }
            }
        }
    }

    /// Puts the frames queued for a re-put; returns whether a cell was stored.
    pub fn flush_reputs(&mut self, side: usize) -> bool {
        let side = side & 1;
        let mut progress = false;
        for frame in std::mem::take(&mut self.pending_reput[side]) {
            match self.put(side, &frame) {
                PutStep::Stored => progress = true,
                PutStep::Retry => self.pending_reput[side].push(frame),
                PutStep::Dropped => {}
            }
        }
        progress
    }

    /// Planted fault G2: reader `side`'s client loses its deleted-digest set
    /// although the node did not reboot.
    pub fn forget_deleted_set(&mut self, side: usize) {
        self.reset_client(side);
    }

    /// Puts one frame the node of `side` released into its queue.
    pub fn put(&mut self, side: usize, frame: &[u8]) -> PutStep {
        let side = side & 1;
        let shape = self.setups[side].shape;
        match put_frame(
            &mut self.put_links[side],
            &shape,
            &self.put_keys[side],
            frame,
        ) {
            Ok(PutOutcome::Stored { dup }) => {
                match seal_cell(&self.put_keys[side], &shape, frame) {
                    Ok(cell) => {
                        let digest = cell_digest(&cell);
                        if !dup && self.puts[side].contains_key(&digest) {
                            self.reput[side].insert(digest);
                        }
                        self.puts[side].insert(digest, hash::sha256(&[frame]));
                        if self.reput_every {
                            self.released[side].insert(digest, frame.to_vec());
                        }
                    }
                    Err(e) => self.failures.push(format!("reseal: {e:?}")),
                }
                PutStep::Stored
            }
            Ok(PutOutcome::Quota | PutOutcome::Backoff | PutOutcome::NoQueue)
            | Err(PutError::Link) => PutStep::Retry,
            Err(PutError::FrameTooLong | PutError::FrameTooShort) => {
                self.oversize += 1;
                PutStep::Dropped
            }
            Err(e) => {
                self.failures.push(format!("put: {e:?}"));
                PutStep::Dropped
            }
        }
    }

    /// Everything a poll of reader `side` needs, split so the node can be
    /// borrowed meanwhile: its client, its link, the set it records accepted
    /// frames in, and the queue's identifiers (for a planted fault).
    pub fn poll_parts(&mut self, side: usize) -> PollParts<'_> {
        let side = side & 1;
        let queue = 1 - side;
        let setup = &self.setups[queue];
        PollParts {
            client: &mut self.clients[side],
            link: &mut self.poll_links[side],
            accepted: &mut self.accepted[queue],
            cut: &mut self.cut[queue],
            failures: &mut self.failures,
            recv_id: setup.recv_id,
            recv_cap: setup.recv_cap,
            cell_len: setup.shape.cell_len,
        }
    }

    /// The end audit's input: every cell still held, with what the harness
    /// knows of its frame.
    #[must_use]
    pub fn held_frames(&self) -> Vec<HeldFrame> {
        let Ok(relay) = self.relay.lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (queue, setup) in self.setups.iter().enumerate() {
            let Some(record) = relay.store().find_by_recv_id(&setup.recv_id) else {
                continue;
            };
            let Ok(keys) = setup.keys() else { continue };
            for stored in &record.cells {
                let frame = open_cell(&keys, &setup.shape, &stored.cell).ok();
                let frame_digest = frame.as_ref().map(|f| hash::sha256(&[f]));
                out.push(HeldFrame {
                    queue: queue as u8,
                    seq: stored.seq,
                    cell_digest: stored.digest,
                    accepted: frame_digest.is_some_and(|d| self.accepted[queue].contains(&d)),
                    cut_index: frame_digest.and_then(|d| self.cut[queue].get(&d).copied()),
                    reput: self.reput[queue].contains(&stored.digest),
                    forgotten: !self.clients[1 - queue].deleted_set_contains(&stored.digest),
                    frame,
                });
            }
        }
        out
    }

    /// Queues with a stored cell that is gone from the relay although its
    /// frame was never accepted: one entry per such cell. The delete rule
    /// forbids it.
    #[must_use]
    pub fn gone_unaccepted(&self) -> Vec<u8> {
        let Ok(relay) = self.relay.lock() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (queue, setup) in self.setups.iter().enumerate() {
            let held: HashSet<[u8; 32]> = relay
                .store()
                .find_by_recv_id(&setup.recv_id)
                .map(|r| r.cells.iter().map(|c| c.digest).collect())
                .unwrap_or_default();
            let mut gone: Vec<(&[u8; 32], &[u8; 32])> = self.puts[queue]
                .iter()
                .filter(|(cell, _)| !held.contains(*cell))
                .collect();
            gone.sort();
            for (_, frame) in gone {
                if !self.accepted[queue].contains(frame) {
                    out.push(queue as u8);
                }
            }
        }
        out
    }
}

pub struct PollParts<'a> {
    pub client: &'a mut QueueClient,
    pub link: &'a mut InProcessLink,
    pub accepted: &'a mut HashSet<[u8; 32]>,
    pub cut: &'a mut HashMap<[u8; 32], u64>,
    pub failures: &'a mut Vec<String>,
    pub recv_id: [u8; 16],
    pub recv_cap: [u8; 32],
    pub cell_len: u16,
}

/// Planted fault `DeleteBeforeCommit`: a client that sends DELETE for a page as
/// soon as it has read it, before it offers any frame to the core. Without a
/// power loss the frames are still offered from memory and nothing shows; with
/// one inside the receive, the frame is lost for good.
pub struct DeleteBeforeCommitLink<'a> {
    pub inner: &'a mut InProcessLink,
    pub recv_id: [u8; 16],
    pub recv_cap: [u8; 32],
    pub cell_len: u16,
}

impl Transport for DeleteBeforeCommitLink<'_> {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        let answer = self.inner.exchange(request)?;
        if request.first() == Some(&wire::OP_FETCH) {
            if let Ok(Response::Cells { cells, .. }) = wire::parse_response(&answer, self.cell_len)
            {
                let entries: Vec<(u64, [u8; 32])> = cells
                    .iter()
                    .map(|(seq, cell)| (*seq, cell_digest(cell)))
                    .collect();
                if let Some(delete) = wire::delete_request(&self.recv_id, &self.recv_cap, &entries)
                {
                    let _ = self.inner.exchange(&delete);
                }
            }
        }
        Ok(answer)
    }
}

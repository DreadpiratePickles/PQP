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

/// A cell still held at the relay at the end of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldCell {
    /// The queue: written by side `queue`, read by side `1 - queue`.
    pub queue: u8,
    pub seq: u64,
    /// The cell opens, and its frame was among those the core accepted.
    pub accepted: bool,
    /// Not accepted, but its frame met a power loss during its receipt commit
    /// and is NoTag since: a torn commit may have landed (draft 4.6 "Residue").
    pub in_doubt: bool,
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
    /// Per queue: SHA-256 of every frame whose receipt commit a power loss cut.
    in_doubt: [HashSet<[u8; 32]>; 2],
    /// Per queue: cell digest to frame digest of every cell the relay stored.
    puts: [HashMap<[u8; 32], [u8; 32]>; 2],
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
            in_doubt: [HashSet::new(), HashSet::new()],
            puts: [HashMap::new(), HashMap::new()],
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
            Ok(PutOutcome::Stored { .. }) => {
                match seal_cell(&self.put_keys[side], &shape, frame) {
                    Ok(cell) => {
                        self.puts[side].insert(cell_digest(&cell), hash::sha256(&[frame]));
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
            in_doubt: &mut self.in_doubt[queue],
            recv_id: setup.recv_id,
            recv_cap: setup.recv_cap,
            cell_len: setup.shape.cell_len,
        }
    }

    /// The end audit: every cell still held, and whether its frame was accepted.
    #[must_use]
    pub fn held(&self) -> Vec<HeldCell> {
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
                let digest = open_cell(&keys, &setup.shape, &stored.cell)
                    .ok()
                    .map(|frame| hash::sha256(&[&frame]));
                let accepted = digest.is_some_and(|d| self.accepted[queue].contains(&d));
                let in_doubt =
                    !accepted && digest.is_some_and(|d| self.in_doubt[queue].contains(&d));
                out.push(HeldCell {
                    queue: queue as u8,
                    seq: stored.seq,
                    accepted,
                    in_doubt,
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
    pub in_doubt: &'a mut HashSet<[u8; 32]>,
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

//! The node: every session of one device over one store (plan Task 15, as
//! amended by the rebuild plan's Q-1, Q-3, Q-5 and Q-10).
//!
//! This is the one place a checked entropy source is constructed (threat
//! T7): [`Node::boot`] wraps the platform source, and every later draw goes
//! through that value. Every frame and every body the node outputs was
//! committed by the call that produced it (§7.3 step 4, §7.4 step 7); a
//! failure outputs nothing that depends on it.
//!
//! With the feature `pairing` the node also runs the controller link and the
//! pairing link (`wiring.rs`: §5 provisioning, §6.1, §6.2, §6.4, §12 after
//! Done). What it does not do yet: chunks and Braid (`slot`,
//! `request_healing`), and a message queue, which Phase 1 does not have
//! (Q-1, R7-37): a `send` to a capped session returns [`CoreError::Capped`]
//! and the node keeps no copy of the body.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use cairn_primitives::{CheckedEntropy, Entropy};
use cairn_store::{Medium, SessionStatus, Store, StoreError, MAX_SESSIONS};
use zeroize::Zeroize;

use crate::audit::{Audit, AuditEvent, NoAudit};
use crate::error::{CoreError, FailureId};
use crate::frame::{FrameType, FRAME_OVERHEAD, MAX_CANDIDATES};
use crate::profile::Profile;
use crate::session::{CreateAs, Diagnostics, Session, SessionSeed};
use crate::{Fingerprint, Role};

#[cfg(feature = "pairing")]
mod wiring;

/// Bytes of each of the two startup-test draws. This build's choice, not a
/// specification value: the startup test's parameters are a Phase 3 choice
/// (§6.5, §15). Two draws let the continuous test's repeat check run once.
const STARTUP_SAMPLE: usize = 32;

/// Node settings. `max_queued` of the Phase 1 plan is gone: the node holds no
/// message queue (rebuild plan Q-1, R7-37).
#[derive(Clone, Copy, Debug)]
pub struct NodeConfig {
    pub profile: Profile,
    /// §12 busy-mesh pacing. Not read yet: chunk pacing comes with `slot`.
    pub busy_mesh: bool,
    /// Q-3: the least time between two boot RESYNCs that [`Node::tick`]
    /// releases. Boot releases the first one at once.
    pub boot_resync_gap_ms: u64,
    /// The platform's RNG startup test (§6.5), run at every boot on two
    /// draws taken through the checked source. Its parameters are a Phase 3
    /// choice; the continuous test of `CheckedEntropy` runs on every draw.
    pub rng_startup_test: fn(&[u8]) -> bool,
}

impl NodeConfig {
    /// `profile`, no busy-mesh pacing, a 1-second boot RESYNC gap and a
    /// startup test that adds nothing to the continuous test.
    #[must_use]
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            busy_mesh: false,
            boot_resync_gap_ms: 1_000,
            rng_startup_test: no_extra_test,
        }
    }
}

fn no_extra_test(_sample: &[u8]) -> bool {
    true
}

/// What a call asks the platform to do. A `Carrier` frame and a `Deliver`
/// body are output only after the commit that records them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Output {
    Carrier {
        peer: Fingerprint,
        frame: Vec<u8>,
    },
    Deliver {
        peer: Fingerprint,
        body: Vec<u8>,
    },
    Status {
        peer: Option<Fingerprint>,
        status: Status,
    },
    /// Bytes for the pairing link: §6.2 pairing link records, or §12 fast
    /// link records once this device's pairing run reached Done (§6.2,
    /// revision 6).
    PairingLink(Vec<u8>),
    /// One controller message for this node's phone (§6.1), `msg_type ||
    /// body`; the controller link's own framing delimits it.
    Controller(Vec<u8>),
}

/// What the phone shows (§6.1 RESULT and the §13 actions).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// §7.6 send cap: the session cannot send until the peer is heard.
    WaitingForPeer,
    /// The session halted (§10.3): only a new pairing in person helps.
    RePairInPerson,
    /// §13 S-01, S-02: the session did not load.
    SessionLost,
    /// §6.5, P-10: the RNG startup test failed.
    RngError,
    /// §13 M-08, M-09, S-04: a store commit failed.
    StoreError,
    PairingFailed(FailureId),
    /// A pairing ended on a §6.4 Fail row that has no §13 row: CANCEL, a
    /// START during the run, or an internal refusal.
    PairingStopped,
    /// A controller message refused outside a pairing: P-11 (§6.1), P-13
    /// (CERT_INSTALL, the previous certificate kept) or P-14.
    Refused(FailureId),
    Paired,
    Pending,
}

/// The status a new session is saved with (§6.4: R Pending, I Paired).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallStatus {
    Pending,
    Paired,
}

pub struct Node<M: Medium, E: Entropy> {
    store: Store<M>,
    rng: CheckedEntropy<E>,
    config: NodeConfig,
    rng_ok: bool,
    /// Loaded sessions by session index. `None` for an empty row, and for a
    /// row that is lost or out of service at this boot.
    sessions: Vec<Option<Session>>,
    /// Boot RESYNCs sealed and committed at boot, not yet released (Q-3).
    held: VecDeque<(Fingerprint, Vec<u8>)>,
    last_release_ms: Option<u64>,
    audit: Box<dyn Audit>,
    /// The controller link and the pairing link.
    #[cfg(feature = "pairing")]
    wiring: wiring::Wiring,
}

impl<M: Medium, E: Entropy> Node<M, E> {
    /// Run the RNG startup test, boot the store (§8), or format a blank
    /// medium, load every listed session and seal one boot RESYNC per Paired
    /// session (§7.6 rule (a), R7-01). The first is returned; [`Node::tick`]
    /// releases the rest (Q-3).
    ///
    /// # Errors
    /// [`FailureId::P10`] when the medium is blank and the RNG test failed (a
    /// record is created only after the test passed, §8); a store error when
    /// the global record does not boot (S-01 is [`StoreError::Lost`], also for
    /// a medium that holds sessions and cannot be formatted, R7-21).
    pub fn boot(
        medium: M,
        entropy: E,
        config: NodeConfig,
    ) -> Result<(Self, Vec<Output>), CoreError> {
        Self::boot_with_audit(medium, entropy, config, Box::new(NoAudit))
    }

    /// [`Node::boot`] with the audit hook in place from the start, so that
    /// the boot RESYNCs' `Sealed` events reach it (a harness that watches
    /// resync entries across reboots, S1 review N1).
    ///
    /// # Errors
    /// As [`Node::boot`].
    pub fn boot_with_audit(
        medium: M,
        entropy: E,
        config: NodeConfig,
        audit: Box<dyn Audit>,
    ) -> Result<(Self, Vec<Output>), CoreError> {
        let mut rng = CheckedEntropy::new(entropy);
        let rng_ok = startup_test(&mut rng, config.rng_startup_test);
        let mut outputs = Vec::new();
        if !rng_ok {
            outputs.push(Output::Status {
                peer: None,
                status: Status::RngError,
            });
        }
        let store = match Store::boot_keeping(medium, &mut rng) {
            Ok((store, _report)) => store,
            Err(kept) if kept.error == StoreError::Lost => {
                if !rng_ok {
                    return Err(CoreError::Reject(FailureId::P10));
                }
                match Store::format_keeping(kept.medium, &mut rng) {
                    Ok(store) => store,
                    Err(kept) if kept.error == StoreError::Unavailable => {
                        return Err(CoreError::Store(StoreError::Lost))
                    }
                    Err(kept) => return Err(CoreError::Store(kept.error)),
                }
            }
            Err(kept) => return Err(CoreError::Store(kept.error)),
        };
        #[cfg(feature = "pairing")]
        let wiring = wiring::Wiring::load(store.secret_settings());
        let mut node = Self {
            store,
            rng,
            config,
            rng_ok,
            sessions: (0..MAX_SESSIONS).map(|_| None).collect(),
            held: VecDeque::new(),
            last_release_ms: None,
            audit,
            #[cfg(feature = "pairing")]
            wiring,
        };
        node.load_sessions(&mut outputs);
        node.seal_boot_resyncs(&mut outputs);
        outputs.extend(node.release_held());
        Ok((node, outputs))
    }

    fn load_sessions(&mut self, outputs: &mut Vec<Output>) {
        for index in 0..MAX_SESSIONS {
            let Some((peer, status)) = self.store.table().entries[index] else {
                continue;
            };
            let lost = Output::Status {
                peer: Some(peer),
                status: Status::SessionLost,
            };
            if status == SessionStatus::Lost {
                outputs.push(lost);
                continue;
            }
            let Ok(s) = u8::try_from(index) else {
                continue;
            };
            match Session::reload(&self.store, s, self.config.profile) {
                // The cold record names the peer; a row that disagrees is
                // treated as contents that fail to parse (S-02).
                Ok(session) if session.peer() != peer => outputs.push(lost),
                Ok(session) => {
                    if session.status() == SessionStatus::Pending {
                        outputs.push(Output::Status {
                            peer: Some(peer),
                            status: Status::Pending,
                        });
                    }
                    self.sessions[index] = Some(session);
                }
                // S-01, S-02: the records do not load or do not parse.
                Err(CoreError::Store(StoreError::Lost | StoreError::Parse))
                | Err(CoreError::Reject(_)) => outputs.push(lost),
                // S-04 and read errors: out of service for this boot.
                Err(_) => outputs.push(Output::Status {
                    peer: Some(peer),
                    status: Status::StoreError,
                }),
            }
        }
    }

    fn seal_boot_resyncs(&mut self, outputs: &mut Vec<Output>) {
        for slot in self.sessions.iter_mut() {
            let Some(session) = slot.as_mut() else {
                continue;
            };
            // A Pending session sends no frame of any type (§6.4); a halted
            // one sends nothing (§10.3).
            if session.status() != SessionStatus::Paired {
                continue;
            }
            let peer = session.peer();
            match session.take_resync::<M, E>(&mut self.store, &mut *self.audit) {
                Ok(Some(frame)) => self.held.push_back((peer, frame)),
                Ok(None) => {}
                Err(CoreError::Reject(FailureId::M10)) => {
                    if session.send_check(&[0]) == Err(CoreError::Capped) {
                        outputs.push(Output::Status {
                            peer: Some(peer),
                            status: Status::WaitingForPeer,
                        });
                    }
                }
                Err(_) => outputs.push(Output::Status {
                    peer: Some(peer),
                    status: Status::StoreError,
                }),
            }
        }
    }

    fn release_held(&mut self) -> Option<Output> {
        self.held
            .pop_front()
            .map(|(peer, frame)| Output::Carrier { peer, frame })
    }

    /// Save a new session from a completed pairing, committed (§8 Session
    /// creation) before this returns, so R's flight 4 may be released after
    /// it (§6.4). R saves it `Pending`: it sends nothing until its first
    /// accepted frame from I promotes it. I saves it `Paired` and its hello
    /// (§7.6 rule (d), a RESYNC announcing block 1) is returned as a
    /// `Carrier` output; the pairing wiring may send it over the pairing link
    /// instead.
    ///
    /// # Errors
    /// [`FailureId::P10`] when the RNG startup test failed (no key
    /// generation); [`FailureId::P12`] when a session with this peer exists
    /// or the contact limit is reached; a store error (P-15: the store
    /// destroys what it wrote of the session, §8).
    pub fn install_session(
        &mut self,
        seed: SessionSeed,
        status: InstallStatus,
    ) -> Result<Vec<Output>, CoreError> {
        self.install(seed, status, CreateAs::Fresh)
    }

    /// [`Node::install_session`] with the store call a replacing pairing
    /// needs: `Beside` keeps the old row until promotion (R beside a row that
    /// is not Pending), `Replacing` removes the old row and every other row of
    /// the peer in the same commit (I at Done; R replacing a Pending row,
    /// which §6.4 erases when a later pairing reaches Done on R).
    fn install(
        &mut self,
        seed: SessionSeed,
        status: InstallStatus,
        how: CreateAs,
    ) -> Result<Vec<Output>, CoreError> {
        if !self.rng_ok {
            return Err(CoreError::Reject(FailureId::P10));
        }
        let role = seed.role;
        let peer = match role {
            Role::I => seed.fp_r,
            Role::R => seed.fp_i,
        };
        let table = self.store.table().clone();
        let listed = table
            .entries
            .iter()
            .flatten()
            .filter(|(held, _)| *held == peer)
            .count();
        let allowed = match how {
            CreateAs::Fresh => listed == 0,
            CreateAs::Beside => listed == 1 && status == InstallStatus::Pending,
            CreateAs::Replacing(old) => {
                table.entries[usize::from(old)].is_some_and(|(held, _)| held == peer)
            }
        };
        if !allowed {
            return Err(CoreError::Reject(FailureId::P12));
        }
        let Some(index) = table.entries.iter().position(Option::is_none) else {
            return Err(CoreError::Reject(FailureId::P12));
        };
        let s = u8::try_from(index).map_err(|_| CoreError::Reject(FailureId::P12))?;
        let (stored, shown) = match status {
            InstallStatus::Pending => (SessionStatus::Pending, Status::Pending),
            InstallStatus::Paired => (SessionStatus::Paired, Status::Paired),
        };
        let mut session = Session::establish_as(
            &mut self.store,
            s,
            peer,
            seed,
            self.config.profile,
            &mut self.rng,
            stored,
            how,
        )?;
        if let CreateAs::Replacing(_) = how {
            // Every older row of the peer went in the commit that listed this
            // one (the store's `create_replacing`).
            for (at, row) in table.entries.iter().enumerate() {
                if at != index && row.is_some_and(|(held, _)| held == peer) {
                    self.sessions[at] = None;
                }
            }
            self.held.retain(|(held, _)| *held != peer);
        }
        let mut outputs = alloc::vec![Output::Status {
            peer: Some(peer),
            status: shown,
        }];
        if role == Role::I && stored == SessionStatus::Paired {
            session.mark_hello();
            match session.take_resync::<M, E>(&mut self.store, &mut *self.audit) {
                Ok(Some(frame)) => outputs.push(Output::Carrier { peer, frame }),
                Ok(None) => {}
                Err(_) => outputs.push(Output::Status {
                    peer: Some(peer),
                    status: Status::StoreError,
                }),
            }
        }
        self.sessions[index] = Some(session);
        Ok(outputs)
    }

    /// One frame from the carrier (§7.4). The tag is looked up once in the
    /// union of every loaded session's held tags; a frame no session holds
    /// costs no AEAD trial. The sessions that hold it are tried in table
    /// order and share the four trials of step 4. A body is output only after
    /// its commit. A Pending session that accepts a frame is promoted, and
    /// the node then commits the table (Q-5).
    pub fn on_carrier(&mut self, frame: &[u8]) -> Vec<Output> {
        let mut outputs = Vec::new();
        // §7.4 steps 1 and 2 (M-01, M-02), before the tag table.
        if frame.len() > self.config.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return outputs;
        }
        let Some(ty) = FrameType::from_code(frame[0]) else {
            return outputs;
        };
        // Step 3 (M-03).
        self.audit.event(AuditEvent::TagLookup);
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let matched: Vec<usize> = (0..MAX_SESSIONS)
            .filter(|index| {
                self.sessions[*index]
                    .as_ref()
                    .is_some_and(|session| session.candidate_count(tag, ty) > 0)
            })
            .collect();
        let mut budget = MAX_CANDIDATES;
        for index in matched {
            if budget == 0 {
                break;
            }
            let Some(session) = self.sessions[index].as_mut() else {
                continue;
            };
            let peer = session.peer();
            let result = session.receive::<M, E>(&mut self.store, frame, &mut *self.audit, budget);
            let mine = match result {
                Ok(received) => {
                    budget = budget.saturating_sub(received.trials);
                    if let Some(body) = received.body {
                        outputs.push(Output::Deliver { peer, body });
                    }
                    if received.promoted {
                        let status = match self.promote(index) {
                            Ok(()) => Status::Paired,
                            Err(_) => Status::StoreError,
                        };
                        outputs.push(Output::Status {
                            peer: Some(peer),
                            status,
                        });
                        // §6.4 Session status: R's node then sends RESULT
                        // paired to its phone.
                        #[cfg(feature = "pairing")]
                        if status == Status::Paired {
                            outputs.push(Output::Controller(
                                crate::controller::ControllerMsg::Result(
                                    crate::controller::PairResult::Paired,
                                )
                                .encode(),
                            ));
                        }
                    }
                    received.opened
                }
                Err(CoreError::Reject(FailureId::M09)) | Err(CoreError::Store(_)) => {
                    outputs.push(Output::Status {
                        peer: Some(peer),
                        status: Status::StoreError,
                    });
                    true
                }
                // Authentic and dropped (M-05, M-07), or halted by it.
                Err(_) => true,
            };
            self.mirror_halt(index, &mut outputs);
            if mine {
                break;
            }
        }
        outputs
    }

    /// Send `body` to `peer` (§7.3). A boot RESYNC still held for that
    /// session goes first (§7.6 rule (a)), then any RESYNC the rules call for,
    /// then the message; each was committed before it is output.
    ///
    /// # Errors
    /// [`CoreError::UnknownPeer`] for a fingerprint the node does not store;
    /// [`CoreError::Halted`] for a session halted, lost or out of service;
    /// [`CoreError::Pending`]; [`CoreError::BodyEmpty`],
    /// [`CoreError::BodyTooLong`]; [`CoreError::Capped`] at the send cap, and
    /// the node keeps no copy of the body (Q-1); M-10 at the counter limit;
    /// M-08 when a commit fails, and nothing is output.
    pub fn send(&mut self, peer: &Fingerprint, body: &[u8]) -> Result<Vec<Output>, CoreError> {
        let index = self.send_row_of(peer).ok_or(CoreError::UnknownPeer)?;
        let session = self.sessions[index].as_mut().ok_or(CoreError::Halted)?;
        // §7.3 step 1: every refusal before anything changes.
        session.send_check(body)?;
        let resync = match session.take_resync::<M, E>(&mut self.store, &mut *self.audit) {
            Ok(frame) => frame,
            // A RESYNC the cap does not allow; the message check above passed.
            Err(CoreError::Reject(FailureId::M10)) => None,
            Err(error) => {
                let mut ignored = Vec::new();
                self.mirror_halt(index, &mut ignored);
                return Err(error);
            }
        };
        let message = session.send::<M, E>(&mut self.store, body, &mut *self.audit, None);
        let message = match message {
            Ok(frame) => frame,
            Err(error) => {
                let mut ignored = Vec::new();
                self.mirror_halt(index, &mut ignored);
                return Err(error);
            }
        };
        let mut outputs = Vec::new();
        if let Some(at) = self.held.iter().position(|(held, _)| held == peer) {
            if let Some((held, frame)) = self.held.remove(at) {
                outputs.push(Output::Carrier { peer: held, frame });
            }
        }
        if let Some(frame) = resync {
            outputs.push(Output::Carrier { peer: *peer, frame });
        }
        outputs.push(Output::Carrier {
            peer: *peer,
            frame: message,
        });
        self.mirror_halt(index, &mut outputs);
        Ok(outputs)
    }

    /// Monotonic time: the reply limiter of each session, and the pacing of
    /// the held boot RESYNCs (Q-3), one per `boot_resync_gap_ms`. Never a
    /// security decision.
    pub fn tick(&mut self, monotonic_ms: u64) -> Vec<Output> {
        for session in self.sessions.iter_mut().flatten() {
            session.tick(monotonic_ms);
        }
        let mut outputs = Vec::new();
        if self.held.is_empty() {
            return outputs;
        }
        let due = match self.last_release_ms {
            None => true,
            Some(last) => monotonic_ms >= last.saturating_add(self.config.boot_resync_gap_ms),
        };
        if due {
            outputs.extend(self.release_held());
            self.last_release_ms = Some(monotonic_ms);
        }
        outputs
    }

    /// Every row of the table with the status the node runs it under: the
    /// loaded session's, or the table's (`Lost` for a row lost at this boot).
    pub fn sessions(&self) -> Vec<(Fingerprint, SessionStatus)> {
        self.store
            .table()
            .entries
            .iter()
            .zip(self.sessions.iter())
            .filter_map(|(row, session)| {
                row.map(|(peer, status)| (peer, session.as_ref().map_or(status, Session::status)))
            })
            .collect()
    }

    /// The epoch, block and index of the entry the next [`Node::send`] to
    /// `peer` would use; `None` for an unknown peer, a session not loaded, or
    /// the counter limit. Read only. Every entry already used, before or
    /// after a boot, is below it, so an application can derive identifiers
    /// from it that never repeat within the session (the wallet link's ferry
    /// does).
    pub fn send_position(&self, peer: &Fingerprint) -> Option<(u32, u32, u8)> {
        let index = self.send_row_of(peer)?;
        self.sessions[index].as_ref()?.next_send_position()
    }

    /// The pairing transcript hash `th` (§6) of the session [`Node::send`]
    /// to `peer` would use; `None` for an unknown peer or a session not
    /// loaded. Read only, and public (§9 keeps `th` with `fp_I` and `fp_R` as
    /// the session's public pairing values): it is new at every pairing run,
    /// so an application can tell a new session with the same peer from the
    /// one it started with (the wallet link binds each ferry to it). It
    /// carries no key material.
    pub fn session_th(&self, peer: &Fingerprint) -> Option<[u8; 32]> {
        let index = self.send_row_of(peer)?;
        self.sessions[index].as_ref().map(Session::transcript_hash)
    }

    /// The §13 "count" diagnostics of a loaded session.
    pub fn diagnostics(&self, peer: &Fingerprint) -> Option<Diagnostics> {
        let index = self.row_of(peer)?;
        self.sessions[index].as_ref().map(Session::diagnostics)
    }

    /// DELETE_SESSION (§6.1, §8 Session deletion): commit the table without
    /// the session, destroy its hot key slots, then discard its RAM state and
    /// any boot RESYNC held for it. A lost or out-of-service session is
    /// deleted the same way. While a replacement is in progress the peer has
    /// two rows; then only the Pending one is deleted and the working session
    /// stays, and a second call deletes the remaining row (controller's
    /// ruling of 2026-11-22, `stages/00_design/output/decisions.md`).
    ///
    /// # Errors
    /// [`FailureId::P14`] when no stored session has this fingerprint, and
    /// nothing changes; a store error otherwise.
    pub fn delete_session(&mut self, peer: &Fingerprint) -> Result<(), CoreError> {
        let first = self.row_of(peer).ok_or(CoreError::Reject(FailureId::P14))?;
        let index = self.pending_row_of(peer).unwrap_or(first);
        let s = u8::try_from(index).map_err(|_| CoreError::Reject(FailureId::P14))?;
        let result = self.store.delete_session(s, &mut self.rng);
        // After a poisoned call the outcome is not known; the RAM state goes
        // either way, and the next boot takes the store as the truth.
        if result.is_ok() || self.store.poisoned().is_some() {
            self.sessions[index] = None;
            if self.row_of(peer).is_none() {
                self.held.retain(|(held, _)| held != peer);
            }
        }
        result.map_err(CoreError::Store)
    }

    /// The Pending row of `peer` when the table lists the peer twice (a
    /// replacement in progress), by the status the node runs it under.
    fn pending_row_of(&self, peer: &Fingerprint) -> Option<usize> {
        let rows: Vec<usize> = self
            .store
            .table()
            .entries
            .iter()
            .enumerate()
            .filter(|(_, row)| row.is_some_and(|(held, _)| held == *peer))
            .map(|(index, _)| index)
            .collect();
        if rows.len() < 2 {
            return None;
        }
        rows.into_iter()
            .find(|index| self.status_at(*index) == Some(SessionStatus::Pending))
    }

    /// The status row `index` runs under: the loaded session's, or the table's.
    fn status_at(&self, index: usize) -> Option<SessionStatus> {
        let (_, stored) = self.store.table().entries[index]?;
        Some(
            self.sessions[index]
                .as_ref()
                .map_or(stored, Session::status),
        )
    }

    /// `false` when the RNG startup test of this boot failed (§6.5).
    pub fn rng_ok(&self) -> bool {
        self.rng_ok
    }

    /// The audit hook of plan Task 17. Events carry digests, never keys.
    pub fn set_audit(&mut self, audit: Box<dyn Audit>) {
        self.audit = audit;
    }

    /// The medium, for a test that counts mutations.
    pub fn medium(&self) -> &M {
        self.store.medium()
    }

    /// The medium, for a test that arms a fault.
    pub fn medium_mut(&mut self) -> &mut M {
        self.store.medium_mut()
    }

    /// Power loss: RAM is gone, the medium is kept.
    pub fn into_medium(self) -> M {
        self.store.into_medium()
    }

    /// The row a send to `peer` uses: while a replacing pairing on R holds an
    /// old row and a Pending one for the peer, the old one (a Pending session
    /// sends nothing, §6.4).
    fn send_row_of(&self, peer: &Fingerprint) -> Option<usize> {
        let rows = self
            .store
            .table()
            .entries
            .iter()
            .enumerate()
            .filter(|(_, row)| row.is_some_and(|(held, _)| held == *peer))
            .map(|(index, _)| index);
        let mut first = None;
        for index in rows {
            first.get_or_insert(index);
            let pending = self.sessions[index]
                .as_ref()
                .is_some_and(|session| session.status() == SessionStatus::Pending);
            if !pending {
                return Some(index);
            }
        }
        first
    }

    /// Promotion of the Pending session in row `index` (§7.4 step 7, Q-5).
    /// When another row lists the same peer (a replacing pairing on R, §6.4
    /// "Re-keying in person"), one global commit promotes this row and
    /// removes the other, whose keys are then destroyed. The other row is
    /// removed only when it is not Pending itself: a Pending row never
    /// supersedes another Pending row (S1 review B1; the node no longer
    /// creates two, and this keeps an older one from winning if a table holds
    /// them).
    fn promote(&mut self, index: usize) -> Result<(), CoreError> {
        let Some((peer, _)) = self.store.table().entries[index] else {
            return Ok(());
        };
        let other = self
            .store
            .table()
            .entries
            .iter()
            .enumerate()
            .position(|(at, row)| at != index && row.is_some_and(|(held, _)| held == peer));
        let other = other.filter(|at| self.status_at(*at) != Some(SessionStatus::Pending));
        let Some(other) = other else {
            return self.commit_row(index, SessionStatus::Paired);
        };
        let keep = u8::try_from(index).map_err(|_| CoreError::Reject(FailureId::P12))?;
        let drop = u8::try_from(other).map_err(|_| CoreError::Reject(FailureId::P12))?;
        let result = self
            .store
            .supersede(keep, drop, SessionStatus::Paired, &mut self.rng);
        if result.is_ok() || self.store.poisoned().is_some() {
            self.sessions[other] = None;
            self.held.retain(|(held, _)| *held != peer);
        }
        result.map_err(CoreError::Store)
    }

    /// The table row of `peer`, whatever its status.
    fn row_of(&self, peer: &Fingerprint) -> Option<usize> {
        self.store
            .table()
            .entries
            .iter()
            .position(|row| row.is_some_and(|(held, _)| held == *peer))
    }

    /// Commit the table with row `index` at `status`. Nothing to do when the
    /// row already says so; a lost row is not the node's to change.
    fn commit_row(&mut self, index: usize, status: SessionStatus) -> Result<(), CoreError> {
        let mut table = self.store.table().clone();
        let Some((peer, current)) = table.entries[index] else {
            return Ok(());
        };
        if current == status || current == SessionStatus::Lost {
            return Ok(());
        }
        table.entries[index] = Some((peer, status));
        self.store
            .commit_table(&table, &mut self.rng)
            .map_err(CoreError::Store)
    }

    /// Q-10: a session that halted in RAM is mirrored into the table for
    /// listing, in a commit after the one that halted it.
    fn mirror_halt(&mut self, index: usize, outputs: &mut Vec<Output>) {
        let Some(session) = self.sessions[index].as_ref() else {
            return;
        };
        if session.status() != SessionStatus::Halted {
            return;
        }
        let peer = session.peer();
        let shown = self.store.table().entries[index].map(|(_, status)| status);
        if shown == Some(SessionStatus::Halted) {
            return;
        }
        let status = match self.commit_row(index, SessionStatus::Halted) {
            Ok(()) => Status::RePairInPerson,
            Err(_) => Status::StoreError,
        };
        outputs.push(Output::Status {
            peer: Some(peer),
            status,
        });
    }
}

/// §6.5 startup test: two draws through the checked source (stuck and
/// repeated output fail there) and the platform's own test on each.
fn startup_test<E: Entropy>(rng: &mut CheckedEntropy<E>, platform: fn(&[u8]) -> bool) -> bool {
    let mut ok = true;
    let mut sample = [0u8; STARTUP_SAMPLE];
    for _ in 0..2 {
        if rng.fill(&mut sample).is_err() || !platform(&sample) {
            ok = false;
        }
    }
    sample.zeroize();
    ok
}

//! The §7.6 resync machine composed into the session (plan 2026-11-21, 1.7;
//! rulings G1 to G14). The pure functions of `crate::resync` decide; this
//! file reads the session's stored and RAM state into them and applies what
//! they decide, in place, for the caller's single commit (1.5).
//!
//! RAM of G1 ("Not stored"): `boot_due`, `heard`, the rule (g) block and
//! latch, the deferred replies of the legacy receive path, the limiter and
//! the window tags. Everything else the rules read is in the hot record.

use alloc::vec::Vec;
use cairn_primitives::hash::sha256;

use super::Session;
use crate::audit::AuditEvent;
use crate::error::{CoreError, FailureId};
use crate::frame::{seal_frame, Plain, ResyncFields};
use crate::resync::{
    self, DecisionPoint, LastResync, RecvResync, Report, ResyncDecision, ResyncParams, ResyncRule,
    RuleSet, SendResyncRam, SendView, WindowTags, RESYNC_FRAME_LEN,
};
use crate::session::ChainRole;
use crate::Role;

/// The bit of `rule` in a [`RuleSet`] (decisions.md 2026-11-23, M3 item 3).
pub(super) fn bit(rule: ResyncRule) -> u8 {
    1u8 << (rule as u8)
}

pub(super) fn has(set: u8, rule: ResyncRule) -> bool {
    set & bit(rule) != 0
}

/// What the window tags were built for: the chain's epoch, b, r and k.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct WindowKey {
    epoch: u32,
    b: u32,
    recv: RecvResync,
}

/// The current receive chain's window (G12), with the state it was built for.
pub(super) struct Window {
    pub(super) key: WindowKey,
    pub(super) tags: WindowTags,
}

/// One RESYNC a decision released: a fresh seal (with its audit event, to
/// emit after the commit) or F again.
pub(super) enum Applied {
    Fresh(Vec<u8>, Option<AuditEvent>),
    Again(Vec<u8>),
}

impl Session {
    /// The constants of §7.6 (lines 53, 560, 602 to 604).
    pub(super) fn params() -> ResyncParams {
        ResyncParams::spec()
    }

    /// The sending chain as the machine sees it: positions only.
    pub(super) fn send_view(&self) -> SendView {
        let chain = &self.state.hot.send;
        let (epoch, block, index) = chain.position();
        SendView {
            epoch,
            block,
            index: u32::from(index),
            entered: chain.entered(),
            lease: chain.send_lease(),
        }
    }

    /// G1 "the report": the newest epoch in which a frame from the peer was
    /// accepted, and b in that chain (the current receive chain).
    pub(super) fn report(&self) -> Report {
        let recv = &self.state.hot.recv;
        Report {
            ack_epoch: recv.epoch(),
            ack_block: recv.current_block(),
        }
    }

    /// G2, from the state this session holds.
    pub(super) fn capped_now(&self) -> bool {
        resync::is_capped(
            &Self::params(),
            &self.send_view(),
            &self.state.hot.send_resync,
        )
    }

    /// F is current and flagged (G1 derived).
    fn capped_announcement(&self) -> bool {
        let st = &self.state.hot.send_resync;
        !st.sealed_since && st.last.is_some_and(|last| last.capped)
    }

    /// G6 item 2: the chain stands at (a, 0) with F current.
    pub(super) fn at_announced(&self) -> bool {
        let st = &self.state.hot.send_resync;
        let Ok((block, index, _)) = self.state.hot.send.next_position() else {
            return false;
        };
        index == 0
            && st.announced != 0
            && block == st.announced
            && st.last.is_some()
            && !st.sealed_since
    }

    /// G1 derived: rule (d) is due while I's chain of epoch 0 has sealed
    /// nothing (no lease written, nothing announced, no block entered).
    pub(super) fn hello_due(&self) -> bool {
        let chain = &self.state.hot.send;
        self.role() == Role::I
            && chain.position().0 == 0
            && chain.send_lease() == 0
            && !chain.entered()
            && self.state.hot.send_resync.announced == 0
    }

    /// G10: b of the acknowledged chain is at least L + 64, with L the
    /// report of F if F names that epoch, else 0. Recomputed from stored
    /// state, so a reboot does not lose it (N10).
    pub(super) fn rule_c_due(&self) -> bool {
        let report = self.report();
        let last = match self.state.hot.send_resync.last {
            Some(last) if last.ack_epoch == report.ack_epoch => last.ack_block,
            _ => 0,
        };
        let stale = u64::from(last).saturating_add(u64::from(Self::params().stale));
        u64::from(report.ack_block) >= stale
    }

    /// `owed` with rule (e) added while capped without a capped announcement
    /// (G7 item 1).
    pub(super) fn with_capped_bit(&self, owed: u8) -> u8 {
        if self.capped_now() && !self.capped_announcement() {
            owed | bit(ResyncRule::Capped)
        } else {
            owed
        }
    }

    /// `resync::decide` on the state now, each owed rule given both as a bit
    /// and in the matching RAM field (decisions.md 2026-11-23, M3 item 4).
    pub(super) fn decide_now(&self, owed: u8, at: DecisionPoint) -> ResyncDecision {
        let ram = SendResyncRam {
            boot_due: has(owed, ResyncRule::Boot),
            heard: self.sync.heard,
            rule_g_block: self.sync.rule_g_block,
            rule_g_owed: u32::from(has(owed, ResyncRule::PeerBehind)),
            reply_owed: u32::from(has(owed, ResyncRule::Reply)),
        };
        resync::decide(
            &Self::params(),
            &self.send_view(),
            &self.state.hot.send_resync,
            &ram,
            self.report(),
            RuleSet(owed),
            at,
        )
    }

    /// Apply a decision in place: a fresh RESYNC is sealed (G3; the caller
    /// commits), F is handed back as it is stored, nothing is nothing.
    pub(super) fn apply_decision(
        &mut self,
        decision: ResyncDecision,
        wants_digests: bool,
    ) -> Result<Option<Applied>, CoreError> {
        match decision {
            ResyncDecision::Fresh {
                block,
                capped,
                report,
                rules,
            } => {
                let (frame, event) =
                    self.seal_resync(block, capped, report, rules, wants_digests)?;
                Ok(Some(Applied::Fresh(frame, event)))
            }
            ResyncDecision::Retransmit => Ok(self.last_frame().map(Applied::Again)),
            ResyncDecision::Nothing => Ok(None),
        }
    }

    /// F, byte-identical (line 600, G7 item 3).
    pub(super) fn last_frame(&self) -> Option<Vec<u8>> {
        self.state
            .hot
            .send_resync
            .last
            .as_ref()
            .map(|last| last.frame.to_vec())
    }

    /// G3 in place: move the chain to block `block` (the rest of the block it
    /// was in is skipped, line 600), raise the lease to `block + 1`, seal the
    /// RESYNC under `resync_entry(block)` of the sending chain's `RSK` (G14),
    /// store a, F and m = 0, and clear the RAM rules it serves (`rules`, the
    /// decision's). Never a block at or below a or below the lease (G3): such
    /// a call changes nothing.
    pub(super) fn seal_resync(
        &mut self,
        block: u32,
        capped: bool,
        report: Report,
        rules: RuleSet,
        wants_digests: bool,
    ) -> Result<(Vec<u8>, Option<AuditEvent>), CoreError> {
        let st = &self.state.hot.send_resync;
        let chain = &self.state.hot.send;
        let (_, at, _) = chain.position();
        if block == 0
            || block <= st.announced
            || block < chain.send_lease()
            || block < at
            || (block == at && chain.entered())
        {
            return Err(CoreError::Reject(FailureId::M10));
        }
        let epoch = chain.position().0;
        let plain = Plain::Resync(ResyncFields {
            epoch,
            block,
            ack_epoch: report.ack_epoch,
            ack_block: report.ack_block,
            capped,
        });
        let entry = resync::resync_entry(&self.state.hot.send_rsk, block);
        let entry_digest = wants_digests.then(|| entry.digest());
        let frame = seal_frame(entry, &plain)?;
        let Ok(bytes) = <[u8; RESYNC_FRAME_LEN]>::try_from(frame.as_slice()) else {
            return Err(CoreError::Reject(FailureId::S02));
        };
        // Nothing has changed yet; from here on the chain moves.
        let chain = &mut self.state.hot.send;
        if chain.entered() {
            chain.skip_to_next_block()?;
        }
        while chain.position().1 < block {
            chain.skip_to_next_block()?;
        }
        chain.raise_lease(block.saturating_add(1));
        let last = LastResync {
            frame: bytes,
            ack_epoch: report.ack_epoch,
            ack_block: report.ack_block,
            capped,
        };
        self.state.hot.send_resync = resync::sealed(&self.state.hot.send_resync, block, last);
        // G1: "heard" is false at each block entry; the RESYNC serves the
        // rules it was sealed for (G5 last item). Rule (g) acts once per
        // block (line 602), and G6 item 1 leaves it out of what a seal for
        // another rule satisfies: G1's "block for which rule (g) has already
        // acted" is set only when rule (g) is among this seal's rules
        // (decisions.md 2026-11-23, M3 Stage D item 2, as corrected).
        self.sync.heard = false;
        self.sync.boot_due = false;
        self.sync.reply_owed = 0;
        if has(rules.0, ResyncRule::PeerBehind) {
            self.sync.rule_g_owed = 0;
            self.sync.rule_g_block = Some(block);
        }
        let event = entry_digest.map(|entry_digest| AuditEvent::Sealed {
            session: self.peer,
            dir: self.dir(),
            epoch,
            counter: block,
            resync: true,
            entry_digest,
            frame_digest: sha256(&[&frame]),
        });
        Ok((frame, event))
    }

    /// The window tags of every live receive chain (the current one first,
    /// then the ahead chains), each rebuilt when the chain's epoch, b, r or k
    /// changes (G12: "built once per change of b or r"; each live chain holds a
    /// window, and a retained chain holds none, G14). A build that fails
    /// leaves that chain without a window: its RESYNCs are not recognised
    /// (fail closed).
    pub(super) fn ensure_window(&mut self) {
        let hot = &self.state.hot;
        // (key, chain): `usize::MAX` names the current receive chain, else an
        // index into `hot.others`.
        let mut want: Vec<(WindowKey, usize)> = Vec::new();
        want.push((
            WindowKey {
                epoch: hot.recv.epoch(),
                b: hot.recv.current_block(),
                recv: hot.recv_resync,
            },
            usize::MAX,
        ));
        for (index, other) in hot.others.iter().enumerate() {
            if other.role == ChainRole::Ahead {
                if let Some((recv, _)) = &other.resync {
                    want.push((
                        WindowKey {
                            epoch: other.chain.epoch(),
                            b: other.chain.current_block(),
                            recv: *recv,
                        },
                        index,
                    ));
                }
            }
        }
        let mut old = core::mem::take(&mut self.windows);
        let mut windows = Vec::with_capacity(want.len());
        for (key, index) in want {
            let window = match old.iter().position(|window| window.key == key) {
                Some(at) => Some(old.remove(at)),
                None => {
                    let rsk = match index {
                        usize::MAX => &hot.recv_rsk,
                        at => &hot.others[at].resync.as_ref().expect("ahead chain").1,
                    };
                    WindowTags::build(&Self::params(), rsk, key.b, &key.recv)
                        .ok()
                        .map(|tags| Window { key, tags })
                }
            };
            if let Some(window) = window {
                windows.push(window);
            }
        }
        self.windows = windows;
    }

    /// Line 589, G8, decisions.md 2026-11-23 M3 item 1: after a boot the
    /// chain resumes at `(send_lease, 0)`, the rest of the block it was in
    /// skipped. In RAM; the next commit writes it.
    pub(super) fn move_to_lease(&mut self) -> Result<(), CoreError> {
        let chain = &mut self.state.hot.send;
        if chain.entered() {
            chain.skip_to_next_block()?;
        }
        while chain.position().1 < chain.send_lease() {
            chain.skip_to_next_block()?;
        }
        Ok(())
    }

    /// G8: a boot RESYNC is due for the chain if it sealed anything before.
    pub(super) fn boot_due_at_load(&self) -> bool {
        let chain = &self.state.hot.send;
        chain.send_lease() > 0 || self.state.hot.send_resync.announced > 0
    }

    /// Every window's hits for `tag`, each with the epoch of the chain whose
    /// window held it (empty without a window).
    pub(super) fn window_hits(&self, tag: [u8; 4]) -> Vec<(u32, resync::WindowHit)> {
        let mut out = Vec::new();
        for window in &self.windows {
            out.extend(window.tags.lookup(tag).map(|hit| (window.key.epoch, hit)));
        }
        out
    }
}

/// `DecisionPoint` of a legacy `take_resync` call (decisions.md 2026-11-23,
/// M3 item 10): the block-start rules at a block start, the `Poll` rules
/// elsewhere.
pub(super) fn legacy_point(at_start: bool) -> DecisionPoint {
    if at_start {
        DecisionPoint::BlockStart
    } else {
        DecisionPoint::Poll
    }
}

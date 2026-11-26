//! What an epoch change does to the chains (plan 2026-11-21, 1.7; R7-07, G14,
//! R7-25): the proposed and the ahead chain of a step, the switch of the
//! sending chain, the receive chain that becomes current, the retained chain
//! and its end, and the skipped-key cap across all of them (§7.5).
//!
//! Chains are moved between slots of `hot.others` with `mem::replace`, so a
//! slot or a buffer that is given up holds no key bytes.

use alloc::vec::Vec;
use core::mem;

use cairn_primitives::SecretBytes;

use super::{place, ChainRole, OtherRecvChain, ProposedChain, Session};
use crate::chain::{RecvChain, SendChain};
use crate::error::{CoreError, FailureId};
use crate::frame::remove_wiped;
use crate::ratchet::EpochKeys;
use crate::resync::{self, RecvResync, SendResyncRam};
use crate::skipped::SKIPPED_CAP;
use crate::Role;

/// Line 590: "retained until 64 frames have been accepted in the new epoch".
const RETENTION_FRAMES: u16 = 64;
/// R7-07: at most three receive chains, the current one and two others.
const MAX_OTHERS: usize = 2;

const DAMAGED: CoreError = CoreError::Reject(FailureId::S02);

fn zero() -> SecretBytes<32> {
    SecretBytes::new([0u8; 32])
}

/// Move a secret out; the place it leaves is zero.
fn take_secret(secret: &mut SecretBytes<32>) -> SecretBytes<32> {
    mem::replace(secret, zero())
}

/// Move a chain out of its slot; the slot holds no key afterwards.
fn take_slot(slot: &mut OtherRecvChain) -> OtherRecvChain {
    mem::replace(
        slot,
        OtherRecvChain {
            role: ChainRole::Retained,
            chain: RecvChain::blank(),
            resync: Some((RecvResync::default(), zero())),
        },
    )
}

/// Append without letting the vector move its content: a move would free the
/// old buffer with every key still in it.
fn push_other(others: &mut Vec<OtherRecvChain>, chain: OtherRecvChain) {
    if others.len() == others.capacity() {
        let mut bigger = Vec::with_capacity(MAX_OTHERS.max(others.len().saturating_add(1)));
        for slot in others.iter_mut() {
            bigger.push(take_slot(slot));
        }
        *others = bigger;
    }
    others.push(chain);
}

impl Session {
    /// `S_(next)` was computed (§9.1): this party's new sending chain is the
    /// proposed one (a `Switched` effect makes it current), the peer's new
    /// chain is held ahead. A further epoch secret ends retention (R7-07
    /// item 3). At most two ahead chains can be held, because the machine
    /// steps only while cs is at most one above the current receive epoch.
    pub(super) fn step_chains(
        &mut self,
        next_epoch: u32,
        keys: &mut EpochKeys,
    ) -> Result<(), CoreError> {
        let (send_key, send_rsk, recv_key, recv_rsk) = match self.role() {
            Role::I => (
                &mut keys.ck_i2r,
                &mut keys.rsk_i2r,
                &mut keys.ck_r2i,
                &mut keys.rsk_r2i,
            ),
            Role::R => (
                &mut keys.ck_r2i,
                &mut keys.rsk_r2i,
                &mut keys.ck_i2r,
                &mut keys.rsk_i2r,
            ),
        };
        let chain = RecvChain::new(next_epoch, take_secret(recv_key))?;
        self.erase_retained();
        let hot = &mut self.state.hot;
        let known = hot.recv.epoch() >= next_epoch
            || hot.others.iter().any(|o| o.chain.epoch() >= next_epoch);
        if known || hot.others.len() >= MAX_OTHERS || hot.proposed.is_some() {
            return Err(DAMAGED);
        }
        hot.proposed = Some(ProposedChain {
            epoch: next_epoch,
            chain_key: take_secret(send_key),
            rsk: take_secret(send_rsk),
        });
        push_other(
            &mut hot.others,
            OtherRecvChain {
                role: ChainRole::Ahead,
                chain,
                resync: Some((RecvResync::default(), take_secret(recv_rsk))),
            },
        );
        Ok(())
    }

    /// The proposed chain of epoch `cs` becomes the sending chain (§9.2 lines
    /// 737, 749, 750). G14: the old chain goes with its `RSK`, a, F, m and A,
    /// and with its RAM (a boot RESYNC due, rule (g)); cadence (a) starts at
    /// zero (R7-25).
    pub(super) fn switch_sending(&mut self, cs: u32) -> Result<(), CoreError> {
        let hot = &mut self.state.hot;
        let Some(slot) = hot.proposed.as_mut().filter(|p| p.epoch == cs) else {
            return Err(DAMAGED);
        };
        let chain_key = take_secret(&mut slot.chain_key);
        let rsk = take_secret(&mut slot.rsk);
        hot.proposed = None;
        hot.send = SendChain::new(cs, chain_key);
        hot.send_rsk = rsk;
        place::put_send_resync(&mut hot.send_resync, resync::chain_replaced());
        hot.counters.cadence_a = 0;
        self.sync = SendResyncRam::default();
        Ok(())
    }

    /// R7-07 item 2: the first frame accepted under the ahead chain of `epoch`
    /// makes it current. The chain one below it becomes the retained chain and
    /// loses its resync part (G14); every chain and every skipped row of an
    /// older epoch is erased; a chain further ahead stays. The retention count
    /// starts again (the caller counts this frame). Nothing to do when `epoch`
    /// is not above the current one.
    pub(super) fn advance_recv_epoch(&mut self, epoch: u32) -> Result<(), CoreError> {
        let hot = &mut self.state.hot;
        if epoch <= hot.recv.epoch() {
            return Ok(());
        }
        let mut held = mem::take(&mut hot.others);
        let incoming = held
            .iter_mut()
            .find(|o| o.chain.epoch() == epoch && o.role == ChainRole::Ahead && o.resync.is_some())
            .map(take_slot);
        let Some(OtherRecvChain {
            chain,
            resync: Some((recv_resync, rsk)),
            ..
        }) = incoming
        else {
            hot.others = held;
            return Err(DAMAGED);
        };
        let old = mem::replace(&mut hot.recv, chain);
        hot.recv_resync = recv_resync;
        hot.recv_rsk = rsk;
        let kept = epoch.saturating_sub(1);
        let mut others = Vec::with_capacity(MAX_OTHERS);
        let retain = |chain: RecvChain| OtherRecvChain {
            role: ChainRole::Retained,
            chain,
            resync: None,
        };
        if old.epoch() == kept {
            others.push(retain(old));
        }
        for slot in &mut held {
            // A slot already moved out is blank, and not `Ahead`; so is a
            // retained chain, which is older than `kept`.
            let at = slot.chain.epoch();
            if slot.role != ChainRole::Ahead || others.len() >= MAX_OTHERS {
                continue;
            }
            if at == kept {
                others.push(retain(take_slot(slot).chain));
            } else if at > epoch {
                others.push(take_slot(slot));
            }
        }
        hot.others = others;
        hot.skipped.remove_below(kept);
        hot.counters.retention = 0;
        Ok(())
    }

    /// Erase the retained chain and every skipped row of its epoch (R7-07
    /// items 3 and 4).
    fn erase_retained(&mut self) {
        let hot = &mut self.state.hot;
        let Some(at) = hot
            .others
            .iter()
            .position(|o| o.role == ChainRole::Retained)
        else {
            return;
        };
        if let Some(slot) = hot.others.get_mut(at) {
            let gone = take_slot(slot);
            hot.skipped.remove_epoch(gone.chain.epoch());
        }
        remove_wiped(&mut hot.others, at);
    }

    /// Count one accepted frame, of any type and any held epoch (M4b ruling
    /// 6), toward the 64 that end retention (R7-07 item 3). A session without
    /// a ratchet stays in epoch 0 and counts nothing.
    pub(super) fn count_accepted(&mut self) {
        if self.state.cold.ratchet.is_none() {
            return;
        }
        let counters = &mut self.state.hot.counters;
        counters.retention = counters.retention.saturating_add(1);
        if counters.retention >= RETENTION_FRAMES {
            self.erase_retained();
        }
    }

    /// Line 586 across the skipped rows and the retained chain's stored
    /// entries together (line 590): while more than 64 are held, the lowest
    /// counter of the oldest epoch is erased.
    pub(super) fn enforce_skipped_cap(&mut self) {
        let hot = &mut self.state.hot;
        let Some(retained) = hot
            .others
            .iter_mut()
            .find(|o| o.role == ChainRole::Retained)
        else {
            return; // `Skipped::push` holds the cap alone.
        };
        let epoch = retained.chain.epoch();
        while hot
            .skipped
            .len()
            .saturating_add(retained.chain.stored_count())
            > SKIPPED_CAP
        {
            let stored = retained.chain.lowest_stored().map(|n| (epoch, n));
            match (hot.skipped.lowest(), stored) {
                (Some(row), Some(entry)) if entry < row => retained.chain.erase_lowest_stored(),
                (Some((epoch, counter)), _) => {
                    hot.skipped.take(epoch, counter);
                }
                (None, _) => retained.chain.erase_lowest_stored(),
            }
        }
    }

    /// b and the resync part of the live receive chain of `epoch` (current or
    /// ahead; a retained chain has none, G14).
    pub(super) fn live_chain(&self, epoch: u32) -> Option<(u32, RecvResync, &SecretBytes<32>)> {
        self.live_chains()
            .find(|(chain, _, _)| chain.epoch() == epoch)
            .map(|(chain, part, rsk)| (chain.current_block(), part, rsk))
    }

    /// The live receive chains, the current one first.
    pub(super) fn live_chains(
        &self,
    ) -> impl Iterator<Item = (&RecvChain, RecvResync, &SecretBytes<32>)> {
        let hot = &self.state.hot;
        let ahead = hot
            .others
            .iter()
            .filter(|o| o.role == ChainRole::Ahead)
            .filter_map(|o| {
                let (part, rsk) = o.resync.as_ref()?;
                Some((&o.chain, *part, rsk))
            });
        core::iter::once((&hot.recv, hot.recv_resync, &hot.recv_rsk)).chain(ahead)
    }

    /// R7-08 (ii): the resync entry of `block` opened a frame that was
    /// dropped; r of the chain whose entry it was rises to it.
    pub(super) fn raise_opened(&mut self, epoch: u32, block: u32) {
        let hot = &mut self.state.hot;
        if hot.recv.epoch() == epoch {
            hot.recv_resync = resync::on_resync_entry_dropped(&hot.recv_resync, block);
            return;
        }
        for other in &mut hot.others {
            if other.chain.epoch() == epoch {
                if let Some((part, _)) = other.resync.as_mut() {
                    *part = resync::on_resync_entry_dropped(part, block);
                }
            }
        }
    }
}

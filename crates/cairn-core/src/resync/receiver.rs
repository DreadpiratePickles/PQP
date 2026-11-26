//! Behaviour of the §7.6 receiver and its window (plan 2026-11-21, 1.6.1;
//! rulings G12, G13, R7-04, R7-08, R7-29, R7-36). Pure functions; block
//! arithmetic is exact (`u64`), so no input panics or wraps.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use super::sender::wide;
use super::{resync_entry, RecvResync, ResyncParams, ResyncReceipt, WindowHit, WindowTags};
use crate::error::{CoreError, FailureId};
use crate::frame::ResyncFields;

impl WindowTags {
    /// G12: the tags of `resync_entry(j)` for j from w to min(b + window,
    /// max_block - 1), and of k while k is set (k is below w whenever the
    /// record is valid; a k inside the fresh range is not added twice). Line
    /// 604 is read with w = max(b, r + 1) (ruling R7-C7): block b stays fresh
    /// until a RESYNC at b is accepted, so a RESYNC overtaken by data of its
    /// own block still finds its tag. One derivation per tag, nothing else.
    pub fn build(
        p: &ResyncParams,
        rsk: &SecretBytes<32>,
        b: u32,
        st: &RecvResync,
    ) -> Result<Self, CoreError> {
        let from = window_floor(b, st);
        let to = wide(b, p.window).min(u64::from(p.max_block).saturating_sub(1));
        let mut tags = Vec::new();
        let mut expands = 0u64;
        let mut j = from;
        while j <= to {
            let Ok(block) = u32::try_from(j) else {
                break;
            };
            tags.push((resync_entry(rsk, block).tag(), WindowHit::Fresh(block)));
            expands = expands.saturating_add(1);
            j = j.saturating_add(1);
        }
        let kept = u64::from(st.kept);
        if st.kept != 0 && kept < from && st.kept < p.max_block {
            tags.push((resync_entry(rsk, st.kept).tag(), WindowHit::Kept(st.kept)));
            expands = expands.saturating_add(1);
        }
        Ok(Self { tags, expands })
    }

    pub fn lookup(&self, tag: [u8; 4]) -> impl Iterator<Item = WindowHit> + '_ {
        // Tags travel in clear (§7.1); comparing them is not a secret comparison.
        self.tags
            .iter()
            .filter(move |(held, _)| *held == tag)
            .map(|(_, hit)| *hit)
    }

    pub fn len(&self) -> usize {
        self.tags.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    /// Derivations made by `build`, for v10 and m3-jump-walk-bound.
    pub fn expands(&self) -> u64 {
        self.expands
    }

    /// Every held tag, fresh blocks first, then k (§7.4 step 3 table order).
    pub(crate) fn all(&self) -> impl Iterator<Item = ([u8; 4], WindowHit)> + '_ {
        self.tags.iter().copied()
    }
}

/// w of line 604 as ruling R7-C7 reads it: max(b, r + 1). Exact in `u64`.
fn window_floor(b: u32, st: &RecvResync) -> u64 {
    u64::from(b).max(wide(st.opened, 1))
}

/// R7-08 (i) and Stage C ruling 1, then line 605 (position) and G1 (r, k).
/// `Err` is M-07; the caller consumes the entry either way. A hit the window
/// could not have produced (a fresh block below w = max(b, r + 1) or beyond
/// the top, or a kept block that is not k) is M-07 too: fail closed. A fresh
/// RESYNC at j = b (R7-C7, overtaken by data of its block) sets r = k = b and
/// moves no position.
pub(super) fn on_resync(
    p: &ResyncParams,
    st: &RecvResync,
    chain_epoch: u32,
    b: u32,
    hit: WindowHit,
    fields: &ResyncFields,
) -> Result<(RecvResync, ResyncReceipt), FailureId> {
    let block = match hit {
        WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
    };
    if fields.epoch != chain_epoch
        || fields.block != block
        || fields.block >= p.max_block
        || fields.ack_block >= p.max_block
    {
        return Err(FailureId::M07);
    }
    match hit {
        WindowHit::Kept(j) => {
            if j == 0 || j != st.kept {
                return Err(FailureId::M07);
            }
            Ok((*st, ResyncReceipt::ReopenedKept))
        }
        WindowHit::Fresh(j) => {
            let from = window_floor(b, st);
            let top = wide(b, p.window);
            let at = u64::from(j);
            if at < from || at > top {
                return Err(FailureId::M07);
            }
            let jump_to = (at > wide(b, 1)).then_some(j);
            Ok((
                RecvResync {
                    opened: st.opened.max(j),
                    kept: j,
                },
                ResyncReceipt::Accepted { jump_to },
            ))
        }
    }
}

/// R7-08 (ii): an M-05, M-06 or M-07 drop of a frame opened by a resync
/// entry raises r to that entry's block (w passes it); k stays.
pub(super) fn on_resync_entry_dropped(st: &RecvResync, block: u32) -> RecvResync {
    RecvResync {
        opened: st.opened.max(block),
        kept: st.kept,
    }
}

/// G12 (R7-29): a message frame from block `frame_block` clears k only if
/// `frame_block >= k`.
pub(super) fn on_message_frame(st: &RecvResync, frame_block: u32) -> RecvResync {
    let clear = st.kept != 0 && frame_block >= st.kept;
    RecvResync {
        opened: st.opened,
        kept: if clear { 0 } else { st.kept },
    }
}

//! Receipt-durable delivery (ruling R7-C11, draft
//! `docs/spec-drafts/v0.4/inbox.md` §8.6, design note
//! `stages/00_design/output/inbox_design.md` round 3, section 3.H): the one
//! body a session holds, the record wrapper that carries it outside the
//! codec, and the session's half of the signal and the removal.
//!
//! Every number here is copied from the draft, which cites the frozen
//! `docs/spec/cairn-wire-v0.3.md` (SHA-256
//! `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`). The
//! draft file's SHA-256 when this was written:
//! `a3b998b84c3d3d46a3668abd7ba45cb02fa8326f27d3a493372a03bccbf53070`.
//!
//! The codec (`codec.rs`, version 3) and `hot_bound()` are not touched: a
//! record holding a body is the codec's bytes behind a wrapper (§8.6.1).
//! Decoding the wrapper never reads the running configuration. The held
//! content is plaintext: every copy this module makes lives in a
//! [`Zeroizing`] buffer of exact capacity, so it is wiped when dropped
//! (removal, replacement, a refused receipt, the session dropped).

use alloc::vec::Vec;
use zeroize::Zeroizing;

use super::Session;
use crate::caps::APP_TYPE_LEN;
use crate::error::{CoreError, FailureId};
use crate::frame::FRAME_OVERHEAD;
use crate::Dir;

/// Draft §8.6.1 "Record wrapper: held body", field `tag`: 0x83.
pub(crate) const WRAPPER_TAG: u8 = 0x83;
/// Draft §8.6.1, fields `epoch` (4), `counter` (4) and `len` (2), each
/// big-endian, after the one-byte tag: the 11 of "Total 11 + len + inner".
const EPOCH_LEN: usize = 4;
const COUNTER_LEN: usize = 4;
const LEN_LEN: usize = 2;
pub(crate) const WRAPPER_FIXED: usize = 1 + EPOCH_LEN + COUNTER_LEN + LEN_LEN;
/// Draft §8.6.1 `len`: 1 to 65,480, "the fast link's 65,535-byte frame
/// (v0.3 line 995) minus 21 (line 484), minus 33 (line 516), minus the
/// application type byte (§7.8.1)". Computed from the code's figures, which
/// a unit test checks against the draft's 65,480.
pub(crate) const MAX_CONTENT: usize =
    crate::profile::FAST_LINK.max_frame - FRAME_OVERHEAD - super::DATA_RK_FIXED - APP_TYPE_LEN;
/// Draft §8.6.4: "`record_plaintext_bytes < hot_bound() + 12`" is refused at
/// boot: the wrapper plus one byte of content.
pub(crate) const LEAST_HELD: usize = WRAPPER_FIXED + 1;

/// Draft §8.6.2 "Identifier": `th` (32, SHA-256 output, v0.3 line 49).
const TH_LEN: usize = 32;
/// Draft §8.6.2 Total: th 32 + dir 1 + epoch 4 + counter 4 = 41.
pub(crate) const ID_LEN: usize = TH_LEN + 1 + EPOCH_LEN + COUNTER_LEN;
/// Draft §8.6.2 `dir`: "0x00 I to R, 0x01 R to I".
const DIR_I2R: u8 = 0x00;
const DIR_R2I: u8 = 0x01;

/// The one body a session holds (draft §8.6.1, §8.6.3).
pub(crate) struct HeldBody {
    /// The §7.2 epoch and counter of the entry that opened the frame.
    epoch: u32,
    counter: u32,
    /// The user message content, without its application type byte.
    content: Zeroizing<Vec<u8>>,
    /// The platform's `kept(id)` for this body (RAM only, §8.6.3 item 4).
    marked: bool,
}

impl HeldBody {
    fn new(epoch: u32, counter: u32, content: &[u8]) -> Self {
        let mut copy = Zeroizing::new(Vec::with_capacity(content.len()));
        copy.extend_from_slice(content);
        Self {
            epoch,
            counter,
            content: copy,
            marked: false,
        }
    }
}

/// The session's inbox state in RAM. `incoming` exists only while a receipt
/// commit that holds a new body is staged: it becomes `held` when that
/// commit returns and is dropped (wiped) otherwise, so a refused or failed
/// receipt leaves `held` and its mark exactly as they were (INB-19, draft
/// §8.6.3 item 1).
#[derive(Default)]
pub(crate) struct Inbox {
    held: Option<HeldBody>,
    incoming: Option<HeldBody>,
    /// The largest content a new body may have (draft §8.6.4), `None` while
    /// the platform has the inbox off. Set by the node.
    budget: Option<usize>,
    /// H-05 was shown since the last mark (draft §8.6.5).
    unkept_shown: bool,
    /// H-01 was shown for this session since it was loaded.
    not_held_shown: bool,
    /// H-01's count: bodies above the budget delivered as in v0.3 (RAM).
    not_held: u32,
}

/// The wrapper split off a stored hot record (draft §8.6.1 "Decoding"):
/// the held body, if any, and the codec's bytes behind it.
///
/// # Errors
/// `Reject(S02)` for a 0x83 record whose `len` is 0 or above 65,480 or
/// whose wrapper is truncated. Inner bytes are the codec's to refuse.
pub(super) fn split(hot: &[u8]) -> Result<(Option<HeldBody>, &[u8]), CoreError> {
    if hot.first() != Some(&WRAPPER_TAG) {
        return Ok((None, hot));
    }
    let s02 = CoreError::Reject(FailureId::S02);
    let mut at = 1usize;
    let mut take = |width: usize| -> Result<&[u8], CoreError> {
        let end = at.checked_add(width).ok_or(s02)?;
        let field = hot.get(at..end).ok_or(s02)?;
        at = end;
        Ok(field)
    };
    let epoch = take(EPOCH_LEN)?;
    let epoch = u32::from_be_bytes(epoch.try_into().map_err(|_| s02)?);
    let counter = take(COUNTER_LEN)?;
    let counter = u32::from_be_bytes(counter.try_into().map_err(|_| s02)?);
    let len = take(LEN_LEN)?;
    let len = usize::from(u16::from_be_bytes(len.try_into().map_err(|_| s02)?));
    if len == 0 || len > MAX_CONTENT {
        return Err(s02);
    }
    let content = take(len)?;
    let held = HeldBody::new(epoch, counter, content);
    let inner = hot.get(at..).ok_or(s02)?;
    Ok((Some(held), inner))
}

/// `inner` behind the wrapper of `held` (draft §8.6.1), in one buffer of
/// exact size that is wiped when dropped.
fn wrap(held: &HeldBody, inner: &[u8]) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let len = u16::try_from(held.content.len()).map_err(|_| CoreError::Reject(FailureId::S02))?;
    let size = WRAPPER_FIXED
        .saturating_add(held.content.len())
        .saturating_add(inner.len());
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    out.push(WRAPPER_TAG);
    out.extend_from_slice(&held.epoch.to_be_bytes());
    out.extend_from_slice(&held.counter.to_be_bytes());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&held.content);
    out.extend_from_slice(inner);
    Ok(out)
}

impl Session {
    /// The platform's switch (`NodeConfig::inbox`): the largest content a
    /// new body may have, or `None` with the inbox off. A body already held
    /// is released and removed whatever this says (draft §8.6.5, last
    /// paragraph).
    pub(crate) fn set_inbox_budget(&mut self, budget: Option<usize>) {
        self.inbox.budget = budget;
    }

    /// The inbox is on for new bodies.
    pub(super) fn inbox_on(&self) -> bool {
        self.inbox.budget.is_some()
    }

    /// The held body found in the loaded record, before any boot commit.
    pub(super) fn put_loaded_body(&mut self, held: Option<HeldBody>) {
        self.inbox.held = held;
    }

    /// Whether a received user content of `len` bytes is held (draft
    /// §8.6.4): the inbox is on and `11 + len <= record_plaintext_bytes -
    /// hot_bound()`, which the node folded into the budget.
    pub(super) fn holds_content_of(&self, len: usize) -> bool {
        self.inbox
            .budget
            .is_some_and(|budget| (1..=budget.min(MAX_CONTENT)).contains(&len))
    }

    /// Stage `content` of the entry `(epoch, counter)` for the receipt
    /// commit about to run (draft §8.6.3 item 1).
    pub(super) fn stage_incoming(&mut self, epoch: u32, counter: u32, content: &[u8]) {
        self.inbox.incoming = Some(HeldBody::new(epoch, counter, content));
    }

    /// A staged body whose receipt commit did not return: gone (wiped).
    pub(super) fn drop_incoming(&mut self) {
        self.inbox.incoming = None;
    }

    /// The hot bytes a commit writes: `hot` itself, or behind the wrapper of
    /// the body this commit holds. A staged body is held by this commit; a
    /// marked body is removed by it (draft §8.6.3 item 6); an unmarked one
    /// is written again (item 5).
    pub(super) fn hot_with_body(
        &self,
        hot: Zeroizing<Vec<u8>>,
    ) -> Result<Zeroizing<Vec<u8>>, CoreError> {
        let body = match (&self.inbox.incoming, &self.inbox.held) {
            (Some(incoming), _) => incoming,
            (None, Some(held)) if !held.marked => held,
            _ => return Ok(hot),
        };
        wrap(body, &hot)
    }

    /// A commit that wrote [`Session::hot_with_body`]'s bytes returned: the
    /// staged body is held now, or a marked body was removed. The body it
    /// replaces is wiped as it drops.
    pub(super) fn body_committed(&mut self) {
        if let Some(incoming) = self.inbox.incoming.take() {
            self.inbox.held = Some(incoming);
        } else if self.inbox.held.as_ref().is_some_and(|held| held.marked) {
            self.inbox.held = None;
        }
    }

    /// H-05 (draft §8.6.5): this session holds a body the platform has not
    /// signalled. No frame is tried for it.
    pub(crate) fn holds_unmarked(&self) -> bool {
        self.inbox.held.as_ref().is_some_and(|held| !held.marked)
    }

    /// A marked body waits for its removing commit (draft §8.6.3 item 6).
    pub(crate) fn holds_marked(&self) -> bool {
        self.inbox.held.as_ref().is_some_and(|held| held.marked)
    }

    /// H-05 shown for this session now, once until a mark: `true` when the
    /// caller is to show it.
    pub(crate) fn note_unkept(&mut self) -> bool {
        !core::mem::replace(&mut self.inbox.unkept_shown, true)
    }

    /// H-01 (draft §8.6.5): counted; `true` the first time for this session.
    pub(super) fn note_not_held(&mut self) -> bool {
        self.inbox.not_held = self.inbox.not_held.saturating_add(1);
        !core::mem::replace(&mut self.inbox.not_held_shown, true)
    }

    /// H-01's count since the session was loaded (bodies above the budget,
    /// delivered as in v0.3). RAM only; a diagnostic.
    pub fn inbox_not_held(&self) -> u32 {
        self.inbox.not_held
    }

    /// The direction byte of draft §8.6.2 for the frames this party receives.
    fn dir_byte(&self) -> u8 {
        match self.receive_dir() {
            Dir::I2R => DIR_I2R,
            Dir::R2I => DIR_R2I,
        }
    }

    /// The identifier of the held body (draft §8.6.2), and its content, for
    /// a release. `None` when nothing is held.
    pub(crate) fn held_release(&self) -> Option<([u8; ID_LEN], &[u8])> {
        let held = self.inbox.held.as_ref()?;
        Some((self.id_of(held), held.content.as_slice()))
    }

    fn id_of(&self, held: &HeldBody) -> [u8; ID_LEN] {
        let mut id = [0u8; ID_LEN];
        let th = self.transcript_hash();
        let (head, rest) = id.split_at_mut(TH_LEN);
        head.copy_from_slice(&th);
        if let Some((dir, rest)) = rest.split_first_mut() {
            *dir = self.dir_byte();
            let (epoch, counter) = rest.split_at_mut(EPOCH_LEN);
            epoch.copy_from_slice(&held.epoch.to_be_bytes());
            counter.copy_from_slice(&held.counter.to_be_bytes());
        }
        id
    }

    /// The platform's signal (draft §8.6.3 item 4): marks the held body if
    /// its identifier is exactly `id`. Commits nothing. `true` when marked
    /// (also when it was marked before).
    pub(crate) fn mark_kept(&mut self, id: &[u8; ID_LEN]) -> bool {
        let Some(held) = self.inbox.held.as_ref() else {
            return false;
        };
        // Identifiers are public values (draft §8.6.2): no secret comparison.
        if self.id_of(held) != *id {
            return false;
        }
        if let Some(held) = self.inbox.held.as_mut() {
            held.marked = true;
        }
        self.inbox.unkept_shown = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The draft's figures, as printed in §8.6.1 and §8.6.2.
    #[test]
    fn figures_match_the_draft() {
        assert_eq!(MAX_CONTENT, 65_480);
        assert_eq!(WRAPPER_FIXED, 11);
        assert_eq!(ID_LEN, 41);
    }

    #[test]
    fn a_wrapper_round_trips_and_strictness_holds() {
        let held = HeldBody::new(7, 9, b"body");
        let inner = [crate::codec::HOT_VERSION, 1, 2];
        let bytes = wrap(&held, &inner).expect("wrap");
        let (back, rest) = split(&bytes).expect("split");
        let back = back.expect("held");
        assert_eq!((back.epoch, back.counter), (7, 9));
        assert_eq!(back.content.as_slice(), b"body");
        assert!(!back.marked);
        assert_eq!(rest, inner);
        // Every truncation of the wrapper is refused.
        for cut in 1..WRAPPER_FIXED + 4 {
            assert!(split(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        // len 0 is refused.
        let mut empty = bytes.to_vec();
        empty[9] = 0;
        empty[10] = 0;
        assert!(split(&empty).is_err());
        // A record without the tag is the codec's, untouched.
        let (none, same) = split(&inner).expect("plain");
        assert!(none.is_none());
        assert_eq!(same, inner);
    }
}

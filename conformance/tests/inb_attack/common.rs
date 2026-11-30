//! Shared pieces of the ATK-INB units: a safe reader of the stored wrapper
//! (the frozen `Draft::unwrap` panics on a malformed one), the platform's
//! ledger of releases, and small frame and output helpers.

use std::collections::BTreeMap;

use cairn_core::node::{Output, Status};
use cairn_core::Fingerprint;

use crate::inbox::Rel;
use crate::support::{stored_hot, Dev, Draft, Got};

/// Where the fixed wrapper fields lie, from the draft's table.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub epoch_at: usize,
    pub epoch_len: usize,
    pub counter_at: usize,
    pub counter_len: usize,
    pub len_at: usize,
    pub len_len: usize,
}

pub fn layout(d: &Draft) -> Layout {
    let mut at = 0;
    let mut lay = Layout {
        epoch_at: 0,
        epoch_len: 0,
        counter_at: 0,
        counter_len: 0,
        len_at: 0,
        len_len: 0,
    };
    for (name, width) in &d.fixed_fields {
        match name.as_str() {
            "epoch" => {
                lay.epoch_at = at;
                lay.epoch_len = *width;
            }
            "counter" => {
                lay.counter_at = at;
                lay.counter_len = *width;
            }
            "len" => {
                lay.len_at = at;
                lay.len_len = *width;
            }
            _ => {}
        }
        at += width;
    }
    assert_eq!(at, d.fixed, "the wrapper fields cover the fixed prefix");
    lay
}

pub fn read_int(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte))
}

/// Big-endian into `dest`, truncated to its width.
pub fn write_int(dest: &mut [u8], value: u64) {
    let mut rest = value;
    for slot in dest.iter_mut().rev() {
        *slot = (rest & 0xff) as u8;
        rest >>= 8;
    }
}

/// The body a well-formed wrapper names (draft §8.6.1 "Decoding": the tag,
/// the fixed fields present, `len` in range and the content inside the
/// record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredBody {
    pub epoch: u32,
    pub counter: u32,
    pub content: Vec<u8>,
}

/// `None` for a record that does not start with the tag or whose wrapper is
/// malformed. Never panics.
pub fn stored_body(d: &Draft, lay: &Layout, hot: &[u8]) -> Option<StoredBody> {
    if hot.first() != Some(&d.tag) || hot.len() < d.fixed {
        return None;
    }
    let len = usize::try_from(read_int(&hot[lay.len_at..lay.len_at + lay.len_len])).ok()?;
    if len < d.len_min || len > d.len_max {
        return None;
    }
    let end = d.fixed.checked_add(len)?;
    if end > hot.len() {
        return None;
    }
    let epoch = read_int(&hot[lay.epoch_at..lay.epoch_at + lay.epoch_len]);
    let counter = read_int(&hot[lay.counter_at..lay.counter_at + lay.counter_len]);
    Some(StoredBody {
        epoch: u32::try_from(epoch).ok()?,
        counter: u32::try_from(counter).ok()?,
        content: hot[d.fixed..end].to_vec(),
    })
}

/// The held content of session `s` in the record the next boot loads.
pub fn held_content(dev: &Dev, s: usize) -> Option<Vec<u8>> {
    let hot = stored_hot(&dev.flash, s)?;
    stored_body(&dev.d, &layout(&dev.d), &hot).map(|body| body.content)
}

/// Whether the record the next boot loads for session `s` starts with the
/// wrapper's tag.
pub fn wrapped(dev: &Dev, s: usize) -> bool {
    stored_hot(&dev.flash, s).is_some_and(|hot| hot.first() == Some(&dev.d.tag))
}

/// A frame of type `ty` under `tag`, then `rest` (not authentic).
pub fn tag_frame(ty: u8, tag: [u8; 4], rest: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(1 + tag.len() + rest.len());
    frame.push(ty);
    frame.extend_from_slice(&tag);
    frame.extend_from_slice(rest);
    frame
}

/// Status outputs of `status` for `peer`.
pub fn count_for(out: &[Output], peer: Fingerprint, status: Status) -> usize {
    out.iter()
        .filter(|output| {
            matches!(output, Output::Status { peer: Some(p), status: s } if *p == peer && *s == status)
        })
        .count()
}

pub fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else {
        "non-string panic".to_string()
    }
}

/// The platform's view of every release (ruling R7-C11 item 3, draft
/// §8.6.3): it stores each released body by id and treats a repeated id as
/// the same message. A body delivered as new twice shows here as one
/// content under two ids, or as a `Deliver` of a body the inbox holds. A
/// body released after the platform saw it removed shows as a release of a
/// retired id.
#[derive(Default, Debug)]
pub struct Ledger {
    pub by_id: BTreeMap<Vec<u8>, Vec<u8>>,
    pub by_body: BTreeMap<Vec<u8>, Vec<u8>>,
    /// Ids whose removal the test saw reach the medium.
    pub retired: Vec<Vec<u8>>,
    /// Every release, repeats included.
    pub releases: usize,
}

impl Ledger {
    pub fn note_rels(&mut self, rels: &[Rel], what: &str) {
        for rel in rels {
            self.releases += 1;
            assert!(
                !self.retired.contains(&rel.id),
                "{what}: expected no release of an id whose removal reached the medium; \
                 got Received {:02x?} again (ReleasedAfterRemoval)",
                rel.id
            );
            match self.by_id.get(&rel.id) {
                Some(old) => assert_eq!(
                    old, &rel.body,
                    "{what}: expected one content per id; got a second content under {:02x?} \
                     (IdConflict)",
                    rel.id
                ),
                None => {
                    self.by_id.insert(rel.id.clone(), rel.body.clone());
                }
            }
            match self.by_body.get(&rel.body) {
                Some(old_id) => assert_eq!(
                    old_id, &rel.id,
                    "{what}: expected one id per body; the same body was released as new \
                     under a second id (delivered twice)"
                ),
                None => {
                    self.by_body.insert(rel.body.clone(), rel.id.clone());
                }
            }
        }
    }

    /// Every `Received` of `got`, and no `Deliver` at all (every body of
    /// these units is within the budget, so a `Deliver` is a second
    /// delivery path).
    pub fn note(&mut self, got: &Got, what: &str) {
        assert!(
            got.delivered.is_empty(),
            "{what}: expected no Deliver for a body within the budget; got {:?}",
            got.delivered
        );
        self.note_rels(&got.received, what);
    }

    pub fn retire(&mut self, id: &[u8]) {
        if !self.retired.iter().any(|r| r == id) {
            self.retired.push(id.to_vec());
        }
    }

    pub fn id_of(&self, body: &[u8]) -> Option<&Vec<u8>> {
        self.by_body.get(body)
    }
}

"""M2-F5 and F14 in frame.rs: entries are used and wiped in place; plaintext is wiped."""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()


def swap(old: str, new: str) -> None:
    global text
    if text.count(old) != 1:
        raise SystemExit(f"expected exactly one match for: {old[:70]!r}")
    text = text.replace(old, new)


swap(
    """//! `seal_frame` consumes the entry. `open_frame` tries at most four candidates
//! and leaves them in place when none opens.

use alloc::vec::Vec;
use cairn_primitives::{aead, SecretBytes};
use zeroize::Zeroize;
""",
    """//! `seal_frame` consumes the entry. `open_frame` tries at most four candidates
//! and leaves them in place when none opens.
//!
//! An [`Entry`] never hands out its key. Inside the crate an entry is used
//! where it lies and wiped where it lies ([`Entry::wipe`]), so that taking one
//! out of a vector leaves no copy of its key in the vector's memory.

use alloc::vec::Vec;
use cairn_primitives::{aead, SecretBytes};
use zeroize::{Zeroize, Zeroizing};
""",
)
swap(
    """const TAG_LEN: usize = 4;
""",
    """const TAG_LEN: usize = 4;
/// Bytes of an entry: key 32, nonce 12, tag 4 (§7.2 "Frame: message entry").
pub(crate) const ENTRY_LEN: usize = 48;
""",
)
start = text.index("    /// The 48-byte entry. The caller wipes the copy; it holds the key.")
end = text.index("impl Drop for Entry {")
text = (
    text[:start]
    + """    /// Write the 48 bytes of the entry into `out`, which must be 48 bytes long
    /// and is wiped by its owner. Returns `false`, writing nothing, otherwise.
    pub(crate) fn write_wire(&self, out: &mut [u8]) -> bool {
        if out.len() != ENTRY_LEN {
            return false;
        }
        out[..32].copy_from_slice(self.key.expose());
        out[32..44].copy_from_slice(&self.nonce);
        out[44..].copy_from_slice(&self.tag);
        true
    }

    /// A second copy of this entry. The caller wipes or drops one of the two.
    pub(crate) fn duplicate(&self) -> Self {
        let mut key = *self.key.expose();
        let copy = Self {
            key: SecretBytes::new(key),
            nonce: self.nonce,
            tag: self.tag,
            resync: self.resync,
        };
        key.zeroize();
        copy
    }

    /// Overwrite key, nonce and tag where they lie.
    pub(crate) fn wipe(&mut self) {
        // The assignment drops the old key in place, which zeroizes it there.
        self.key = SecretBytes::new([0u8; 32]);
        self.nonce.zeroize();
        self.tag.zeroize();
    }

    /// The entry, leaving a wiped one behind.
    pub(crate) fn move_out(&mut self) -> Self {
        let copy = self.duplicate();
        self.wipe();
        copy
    }
}

/// Remove element `at`, which the caller has wiped. The tail is rotated, not
/// shifted, so no element is left behind as a second copy in the vector's memory.
pub(crate) fn remove_wiped<T>(items: &mut Vec<T>, at: usize) {
    if at < items.len() {
        items[at..].rotate_left(1);
        items.pop();
    }
}

"""
    + text[end:]
)
swap(
    """#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Plain {""",
    """/// A frame's plaintext. The bodies are the user's message: they are wiped on
/// drop, `Debug` prints lengths only, and there is no `Clone`.
#[derive(PartialEq, Eq)]
pub enum Plain {""",
)
swap(
    """impl Plain {
    /// The user's body, taken out""",
    """impl Drop for Plain {
    fn drop(&mut self) {
        match self {
            Plain::Data { body } => body.zeroize(),
            Plain::DataRk {
                ratchet_pk, body, ..
            } => {
                ratchet_pk.zeroize();
                body.zeroize();
            }
            Plain::Chunk { chunk } => chunk.zeroize(),
            Plain::Ack { .. } | Plain::Resync(_) => {}
        }
    }
}

impl core::fmt::Debug for Plain {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Plain::Data { body } => write!(f, "Data({} bytes)", body.len()),
            Plain::DataRk { body, .. } => write!(f, "DataRk({} bytes)", body.len()),
            Plain::Chunk { chunk } => write!(f, "Chunk({} bytes)", chunk.len()),
            Plain::Ack { object_id } => write!(f, "Ack({object_id})"),
            Plain::Resync(fields) => write!(f, "Resync({fields:?})"),
        }
    }
}

impl Plain {
    /// The user's body, taken out""",
)
start = text.index("/// Seal `plain` under `entry` and wipe the entry.")
end = text.index("/// `open_frame`, calling `on_trial`")
text = (
    text[:start]
    + """/// Seal `plaintext` as a frame of type `ty` under `entry`, which stays where
/// it lies. The frame is `type || tag || seal`.
pub(crate) fn seal_with(
    entry: &Entry,
    ty: FrameType,
    plaintext: &[u8],
) -> Result<Vec<u8>, CoreError> {
    let mut aad = [0u8; TYPE_LEN + TAG_LEN];
    aad[0] = ty.code();
    aad[1..].copy_from_slice(&entry.tag);
    let sealed =
        aead::try_seal(&entry.key, &entry.nonce, &aad, plaintext).map_err(CoreError::Prim)?;
    let mut frame = Vec::with_capacity(aad.len() + sealed.len());
    frame.extend_from_slice(&aad);
    frame.extend_from_slice(&sealed);
    Ok(frame)
}

/// Seal `plain` under `entry` and wipe the entry. The frame is `type || tag || seal`.
pub fn seal_frame(entry: Entry, plain: &Plain) -> Result<Vec<u8>, CoreError> {
    let body = Zeroizing::new(plain.encode());
    seal_with(&entry, plain.frame_type(), &body)
}

"""
    + text[end:]
)
swap(
    """    on_trial: &mut dyn FnMut(),
) -> Result<(usize, FrameType, Vec<u8>), FailureId> {""",
    """    on_trial: &mut dyn FnMut(),
) -> Result<(usize, FrameType, Zeroizing<Vec<u8>>), FailureId> {""",
)
swap(
    """            return Ok((index, ty, plain));""",
    """            return Ok((index, ty, Zeroizing::new(plain)));""",
)
swap(
    """    open_counted(candidates, frame, &mut || {})
}""",
    """    let (index, ty, mut plain) = open_counted(candidates, frame, &mut || {})?;
    Ok((index, ty, core::mem::take(&mut *plain)))
}""",
)
path.write_text(text)
print("ok")

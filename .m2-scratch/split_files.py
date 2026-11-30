"""Keep files under 400 lines: RecvChain to chain/recv.rs, the fast link to fastlink.rs."""
import pathlib
import sys

root = pathlib.Path(sys.argv[1])

# ---- chain.rs -> chain.rs + chain/recv.rs
chain = (root / "chain.rs").read_text()
cut = chain.index("pub struct RecvChain {")
head, recv = chain[:cut], chain[cut:]
head = head.replace(
    """use crate::frame::{remove_wiped, Entry};
use crate::labels::{LABEL_CHAIN_NEXT, LABEL_MSG};
use crate::skipped::Skipped;
""",
    """use crate::frame::{remove_wiped, Entry};
use crate::labels::{LABEL_CHAIN_NEXT, LABEL_MSG};

mod recv;

pub use recv::RecvChain;
""",
)
assert "mod recv;" in head
(root / "chain").mkdir(exist_ok=True)
(root / "chain" / "recv.rs").write_text(
    """//! The receiving chain of specification §7.5: block `b` stored, block `b+1`
//! and `BK_(b+2)` in RAM, and the move of unused entries to the skipped window.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use super::{
    counter_at, derive_entries, expand32, EntryRef, ENTRIES_PER_BLOCK, MAX_BLOCK, MAX_JUMP,
};
use crate::error::{CoreError, FailureId};
use crate::frame::{remove_wiped, Entry};
use crate::labels::LABEL_CHAIN_NEXT;
use crate::skipped::Skipped;

"""
    + recv
)
(root / "chain.rs").write_text(head.rstrip() + "\n")

# ---- frame.rs -> frame.rs + fastlink.rs
frame = (root / "frame.rs").read_text()
cut = frame.index("/// `length u16 || frame` (§12). An empty frame is refused")
head, fast = frame[:cut], frame[cut:]
batch = '''/// Frames one call of [`split_fast_link`] returns. Not a wire constant: it
/// bounds what one call allocates, whatever the stream holds.
pub const FAST_LINK_BATCH: usize = 16;
'''
assert head.count(batch) == 1
head = head.replace(batch, "")
(root / "frame.rs").write_text(head.rstrip() + "\n")
(root / "fastlink.rs").write_text(
    """//! The fast link record of specification §12: `length u16 || frame`.

use alloc::vec::Vec;

use crate::error::{CoreError, FailureId};

"""
    + batch
    + "\n"
    + fast
)

lib = (root / "lib.rs").read_text()
old = """pub use frame::{
    fast_link_record, next_fast_link, open_frame, seal_frame, source_fits, split_fast_link, Entry,
    FrameType, Plain, ResyncFields, FAST_LINK_BATCH, MAX_CANDIDATES,
};"""
assert lib.count(old) == 1
lib = lib.replace(
    old,
    """pub use fastlink::{fast_link_record, next_fast_link, split_fast_link, FAST_LINK_BATCH};
pub use frame::{
    open_frame, seal_frame, source_fits, Entry, FrameType, Plain, ResyncFields, MAX_CANDIDATES,
};""",
)
assert lib.count("pub mod error;\n") == 1
lib = lib.replace("pub mod error;\n", "pub mod error;\npub mod fastlink;\n")
(root / "lib.rs").write_text(lib)
print("ok")

"""Give recv_resync a trial budget and an exact AeadTrial count."""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()


def swap(old: str, new: str) -> None:
    global text
    if text.count(old) != 1:
        raise SystemExit(f"expected exactly one match for: {old[:60]!r}")
    text = text.replace(old, new)


swap(
    """use crate::frame::{open_frame, seal_frame, source_fits, Entry, Plain, FRAME_OVERHEAD};""",
    """use crate::frame::{open_counted, seal_frame, source_fits, Entry, Plain, FRAME_OVERHEAD};""",
)
swap(
    """use crate::{Dir, Fingerprint, Role};
""",
    """use crate::{Dir, Fingerprint, Role};

mod receive;
""",
)
swap(
    """    fn recv_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
    ) -> Result<Option<Vec<u8>>, CoreError> {""",
    """    /// `budget` is how many of the four AEAD trials of §7.4 step 4 are left
    /// after the message entries that matched the tag.
    fn recv_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
    ) -> Result<Option<Vec<u8>>, CoreError> {""",
)
swap(
    """            if held == tag && blocks.len() < 4 {""",
    """            if held == tag && blocks.len() < budget {""",
)
swap(
    """        for _ in &blocks {
            audit.event(AuditEvent::AeadTrial);
        }
""",
    "",
)
swap(
    """        let (index, ty, bytes) = match open_frame(&borrowed, frame) {""",
    """        let opened = open_counted(&borrowed, frame, &mut || {
            audit.event(AuditEvent::AeadTrial);
        });
        let (index, ty, bytes) = match opened {""",
)
path.write_text(text)
print("ok")

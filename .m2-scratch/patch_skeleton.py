"""Skeleton for M2-F12 (diagnostic counts): the API, with nothing counting yet."""
import pathlib
import sys

root = pathlib.Path(sys.argv[1])


def patch(name: str, pairs: list[tuple[str, str]]) -> None:
    path = root / name
    text = path.read_text()
    for old, new in pairs:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: expected exactly one match for: {old[:70]!r}")
        text = text.replace(old, new)
    path.write_text(text)


patch(
    "session.rs",
    [
        (
            """pub struct Session {
    role: Role,""",
            """/// The per-contact counters §13 calls "count": shown in diagnostics, kept in
/// RAM only, and never part of a decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Diagnostics {
    /// M-04: frames whose tag matched a held entry and which no candidate opened.
    pub aead_failures: u32,
    /// M-06: authentic frames whose plaintext was invalid for their type.
    pub invalid_plaintexts: u32,
}

pub struct Session {
    diagnostics: Diagnostics,
    role: Role,""",
        ),
        (
            """        let session = Self {
            role: seed.role,""",
            """        let session = Self {
            diagnostics: Diagnostics::default(),
            role: seed.role,""",
        ),
        (
            """        Ok(Self {
            role: cold.role,""",
            """        Ok(Self {
            diagnostics: Diagnostics::default(),
            role: cold.role,""",
        ),
        (
            """    pub fn set_status(&mut self, status: SessionStatus) {""",
            """    /// The M-04 and M-06 counts of this contact since the session was loaded.
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics
    }

    pub fn set_status(&mut self, status: SessionStatus) {""",
        ),
    ],
)
patch(
    "lib.rs",
    [
        (
            "pub use session::{Session, SessionSeed};",
            "pub use session::{Diagnostics, Session, SessionSeed};",
        ),
    ],
)
print("ok")

"""M2-F12: the M-04 and M-06 counts."""
import pathlib
import sys

root = pathlib.Path(sys.argv[1])


def patch(name, pairs):
    path = root / name
    text = path.read_text()
    for old, new in pairs:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: expected one match for: {old[:70]!r}")
        text = text.replace(old, new)
    path.write_text(text)


patch(
    "session/receive.rs",
    [
        (
            """            // M-03 (no candidate) or M-04 (none opened): entries kept, nothing changed.
            return Ok(None);""",
            """            // M-03 (no candidate) or M-04 (none opened): entries kept, nothing
            // stored changes. M-04 is counted for diagnostics (§13 "count").
            if tried > 0 {
                self.count_aead_failure();
            }
            return Ok(None);""",
        ),
        (
            """            Err(FailureId::M06) => {
                self.erase(held)?;""",
            """            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                self.erase(held)?;""",
        ),
        (
            """    /// Held message entries whose tag is `tag`,""",
            """    pub(super) fn count_aead_failure(&mut self) {
        self.diagnostics.aead_failures = self.diagnostics.aead_failures.saturating_add(1);
    }

    pub(super) fn count_invalid_plaintext(&mut self) {
        self.diagnostics.invalid_plaintexts = self.diagnostics.invalid_plaintexts.saturating_add(1);
    }

    /// Held message entries whose tag is `tag`,""",
        ),
    ],
)
patch(
    "session.rs",
    [
        (
            """        if blocks.is_empty() {
            return Ok(None);
        }""",
            """        if blocks.is_empty() {
            if budget < MAX_CANDIDATES {
                // Message entries were tried and none opened: M-04.
                self.count_aead_failure();
            }
            return Ok(None);
        }""",
        ),
        (
            """            Ok(opened) => opened,
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03 | FailureId::M04) => {
                return Ok(None)
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        if let Err(id) = source_fits(entries[index].is_resync(), ty) {""",
            """            Ok(opened) => opened,
            Err(FailureId::M04) => {
                self.count_aead_failure();
                return Ok(None);
            }
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03) => return Ok(None),
            Err(other) => return Err(CoreError::Reject(other)),
        };
        if let Err(id) = source_fits(entries[index].is_resync(), ty) {""",
        ),
        (
            """            Err(FailureId::M06) => return Ok(None),
            Err(other) => return Err(CoreError::Reject(other)),
        };
        let crate::frame::Plain::Resync(fields) = plain else {""",
            """            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                return Ok(None);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        let crate::frame::Plain::Resync(fields) = plain else {""",
        ),
        (
            """Plain, FRAME_OVERHEAD,
};""",
            """Plain, FRAME_OVERHEAD,
    MAX_CANDIDATES,
};""",
        ),
    ],
)
print("ok")

"""M2-F9: Sealed and Opened audit events."""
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
    "audit.rs",
    [
        (
            """//! Counts the core emits for tests. Task 17's harness uses the same names.
//!
//! Digests are SHA-256 of the bytes named. They are not keys.
""",
            """//! Counts the core emits for tests. Task 17's harness uses the same names.
//!
//! Digests are SHA-256 of the bytes named. They are not keys.
//!
//! What the session emits today: `TagLookup` once per frame that reaches the
//! tag table; `AeadTrial` once per AEAD-Open that is run; `BlockEntered` when
//! a send enters a block, naming that block; `Sealed` for every message frame
//! sealed, whether or not its commit then succeeds; `Opened` for every message
//! frame accepted, after its commit. RESYNC frames emit neither `Sealed` nor
//! `Opened` yet, and `RecordSealed` belongs to the store, which has no hook.
""",
        ),
        (
            """pub trait Audit {
    fn event(&mut self, e: AuditEvent);
}""",
            """pub trait Audit {
    fn event(&mut self, e: AuditEvent);

    /// `false` lets the core skip the two SHA-256 computations of a `Sealed`
    /// or `Opened` event, which is then not emitted.
    fn wants_digests(&self) -> bool {
        true
    }
}""",
        ),
        (
            """    fn event(&mut self, _event: AuditEvent) {}
}""",
            """    fn event(&mut self, _event: AuditEvent) {}

    fn wants_digests(&self) -> bool {
        false
    }
}""",
        ),
    ],
)
patch(
    "frame.rs",
    [
        (
            "use cairn_primitives::{aead, SecretBytes};",
            "use cairn_primitives::hash::sha256;\nuse cairn_primitives::{aead, SecretBytes};",
        ),
        (
            """    /// The entry, leaving a wiped one behind.""",
            """    /// SHA-256 of the 48 entry bytes, for the audit hook. Not a key.
    pub(crate) fn digest(&self) -> [u8; 32] {
        let mut wire = [0u8; ENTRY_LEN];
        self.write_wire(&mut wire);
        let digest = sha256(&[&wire]);
        wire.zeroize();
        digest
    }

    /// The entry, leaving a wiped one behind.""",
        ),
    ],
)
patch(
    "chain.rs",
    [
        (
            "fn counter_at(block: u32, index: u8) -> u32 {",
            "pub(crate) fn counter_at(block: u32, index: u8) -> u32 {",
        ),
    ],
)
patch(
    "session.rs",
    [
        (
            "use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};",
            "use cairn_primitives::hash::sha256;\nuse cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};",
        ),
        (
            "use crate::chain::{RecvChain, SendChain, MAX_BLOCK};",
            "use crate::chain::{counter_at, RecvChain, SendChain, MAX_BLOCK};",
        ),
        (
            """        let frame = {
            let (entry, entered) = self.send.front()?;""",
            """        let (frame, entry_digest) = {
            let (entry, entered) = self.send.front()?;""",
        ),
        (
            """            match plain_rk {
                Some((ratchet_pk, absorb)) => {
                    // DATA_RK plaintext: ratchet_pk, absorb, body (§7.1).
                    let mut plaintext = Zeroizing::new(Vec::with_capacity(33 + body.len()));
                    plaintext.extend_from_slice(&ratchet_pk);
                    plaintext.push(u8::from(absorb));
                    plaintext.extend_from_slice(body);
                    seal_with(entry, FrameType::DataRk, &plaintext)?
                }
                None => seal_with(entry, FrameType::Data, body)?,
            }
        };
        self.send.erase_front();
        let _ = index;
        self.commit::<M, E>(store, None, FailureId::M08)?;""",
            """            let frame = match plain_rk {
                Some((ratchet_pk, absorb)) => {
                    // DATA_RK plaintext: ratchet_pk, absorb, body (§7.1).
                    let mut plaintext = Zeroizing::new(Vec::with_capacity(33 + body.len()));
                    plaintext.extend_from_slice(&ratchet_pk);
                    plaintext.push(u8::from(absorb));
                    plaintext.extend_from_slice(body);
                    seal_with(entry, FrameType::DataRk, &plaintext)?
                }
                None => seal_with(entry, FrameType::Data, body)?,
            };
            (frame, audit.wants_digests().then(|| entry.digest()))
        };
        self.send.erase_front();
        if let Some(entry_digest) = entry_digest {
            audit.event(AuditEvent::Sealed {
                session: self.peer,
                dir,
                epoch,
                counter: counter_at(block, index),
                resync: false,
                entry_digest,
                frame_digest: sha256(&[&frame]),
            });
        }
        self.commit::<M, E>(store, None, FailureId::M08)?;""",
        ),
    ],
)
patch(
    "session/receive.rs",
    [
        (
            """            match result {
                Ok((index, _, bytes)) => (Some((candidates[index].0, bytes)), candidates.len()),
                Err(_) => (None, candidates.len()),
            }""",
            """            match result {
                Ok((index, _, bytes)) => {
                    let (held, entry) = candidates[index];
                    let digest = audit.wants_digests().then(|| entry.digest());
                    (Some((held, digest, bytes)), candidates.len())
                }
                Err(_) => (None, candidates.len()),
            }""",
        ),
        (
            "        let Some((held, bytes)) = opened else {",
            "        let Some((held, entry_digest, bytes)) = opened else {",
        ),
        (
            "        let (epoch, _counter) = self.position_of(held);",
            "        let (epoch, counter) = self.position_of(held);",
        ),
        (
            """        self.commit::<M, E>(store, None, FailureId::M09)?;
        Ok(plain.take_body())""",
            """        self.commit::<M, E>(store, None, FailureId::M09)?;
        if let Some(entry_digest) = entry_digest {
            audit.event(AuditEvent::Opened {
                session: self.peer,
                dir: self.receive_dir(),
                epoch,
                counter,
                resync: false,
                reopen_of_kept: false,
                entry_digest,
            });
        }
        Ok(plain.take_body())""",
        ),
        (
            """    pub(super) fn count_aead_failure(&mut self) {""",
            """    /// The direction of the frames this party receives.
    fn receive_dir(&self) -> Dir {
        match self.role {
            Role::I => Dir::R2I,
            Role::R => Dir::I2R,
        }
    }

    pub(super) fn count_aead_failure(&mut self) {""",
        ),
        (
            "use crate::frame::{open_counted, Entry, FrameType, Plain, FRAME_OVERHEAD, MAX_CANDIDATES};",
            "use crate::frame::{open_counted, Entry, FrameType, Plain, FRAME_OVERHEAD, MAX_CANDIDATES};\nuse crate::{Dir, Role};",
        ),
    ],
)
print("ok")

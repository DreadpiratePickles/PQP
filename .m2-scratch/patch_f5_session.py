"""M2-F5 in session.rs: wiped record buffers, entries sealed where they lie."""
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
            "use zeroize::Zeroize;\n",
            "use zeroize::{Zeroize, Zeroizing};\n",
        ),
        (
            "use crate::frame::{open_counted, seal_frame, source_fits, Entry, Plain, FRAME_OVERHEAD};",
            "use crate::frame::{\n    open_counted, seal_frame, seal_with, source_fits, Entry, FrameType, Plain, FRAME_OVERHEAD,\n};",
        ),
        (
            """            Role::I => (
                keys.ck_i2r,
                keys.ck_r2i,
                SecretBytes::new(*keys.rsk_i2r.expose()),
                SecretBytes::new(*keys.rsk_r2i.expose()),
            ),
            Role::R => (
                keys.ck_r2i,
                keys.ck_i2r,
                SecretBytes::new(*keys.rsk_r2i.expose()),
                SecretBytes::new(*keys.rsk_i2r.expose()),
            ),
        };
        let session = Self {""",
            """            Role::I => (
                keys.ck_i2r,
                keys.ck_r2i,
                copy_secret(&keys.rsk_i2r),
                copy_secret(&keys.rsk_r2i),
            ),
            Role::R => (
                keys.ck_r2i,
                keys.ck_i2r,
                copy_secret(&keys.rsk_r2i),
                copy_secret(&keys.rsk_i2r),
            ),
        };
        let session = Self {""",
        ),
        (
            """            &keys.rsk_i2r,
            &keys.rsk_r2i,
        );
        store""",
            """            &keys.rsk_i2r,
            &keys.rsk_r2i,
        )?;
        store""",
        ),
        (
            """        let (hot, cold) = store.load_session(index).map_err(CoreError::Store)?;
        let cold = codec::decode_cold(&cold)?;""",
            """        // Both plaintexts hold keys: they are wiped when this function returns.
        let (hot, cold) = store.load_session(index).map_err(CoreError::Store)?;
        let (hot, cold) = (Zeroizing::new(hot), Zeroizing::new(cold));
        let cold = codec::decode_cold(&cold)?;""",
        ),
        (
            """            Role::I => (
                SecretBytes::new(*cold.rsk_i2r.expose()),
                SecretBytes::new(*cold.rsk_r2i.expose()),
            ),
            Role::R => (
                SecretBytes::new(*cold.rsk_r2i.expose()),
                SecretBytes::new(*cold.rsk_i2r.expose()),
            ),
        };""",
            """            Role::I => (cold.rsk_i2r, cold.rsk_r2i),
            Role::R => (cold.rsk_r2i, cold.rsk_i2r),
        };""",
        ),
        (
            """        let s0 = SecretBytes::new(*seed.s0.expose());""",
            """        let s0 = copy_secret(&seed.s0);""",
        ),
        (
            """        let (entry, entered) = self.send.next_entry()?;
        if entered {
            audit.event(AuditEvent::BlockEntered {
                session: self.peer,
                dir: self.dir(),
                epoch,
                block,
            });
        }
        let counter = block.saturating_mul(32) + u32::from(index);
        let plain = if let Some((pk, absorb)) = plain_rk {
            Plain::DataRk {
                ratchet_pk: pk,
                absorb,
                body: body.to_vec(),
            }
        } else {
            Plain::Data {
                body: body.to_vec(),
            }
        };
        let frame = seal_frame(entry, &plain)?;
        self.commit::<M, E>(store, None, FailureId::M08)?;
        let _ = counter;
        Ok(frame)""",
            """        // §7.3 steps 3 and 4: the entry seals the frame where it lies, is
        // erased there, and the commit comes before the frame is handed back.
        let frame = {
            let (entry, entered) = self.send.front()?;
            if entered {
                audit.event(AuditEvent::BlockEntered {
                    session: self.peer,
                    dir,
                    epoch,
                    block,
                });
            }
            match plain_rk {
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
        self.commit::<M, E>(store, None, FailureId::M08)?;
        Ok(frame)""",
        ),
        (
            """        let epoch = self.send.position().0;
        let (block, index, enters) = self.send.next_position()?;""",
            """        let dir = self.dir();
        let epoch = self.send.position().0;
        let (block, index, enters) = self.send.next_position()?;""",
        ),
        (
            """fn expand_label(""",
            """/// A second copy of a secret, made without leaving the bytes in a temporary.
fn copy_secret(secret: &SecretBytes<32>) -> SecretBytes<32> {
    let mut bytes = *secret.expose();
    let copy = SecretBytes::new(bytes);
    bytes.zeroize();
    copy
}

fn expand_label(""",
        ),
    ],
)
patch(
    "session/receive.rs",
    [
        (
            "Held::Live(reference) => self.recv.take(reference, &mut self.skipped).map(|_| ()),",
            "Held::Live(reference) => self.recv.take(reference, &mut self.skipped),",
        ),
        (
            "                self.recv.take(reference, &mut self.skipped).map(|_| ())",
            "                self.recv.take(reference, &mut self.skipped)",
        ),
        (
            """                drop(self.skipped.take(epoch, counter));
                Ok(())""",
            """                if self.skipped.take(epoch, counter) {
                    Ok(())
                } else {
                    Err(CoreError::Reject(FailureId::M03))
                }""",
        ),
    ],
)
print("ok")

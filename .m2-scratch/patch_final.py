"""Last adjustments: plan signature of RecvChain::take, no window walk with no budget, one more S-02 test."""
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
    "src/chain/recv.rs",
    [
        (
            """    /// Erase the entry `reference` names: it has opened a frame. An entry of
    /// block `b+1` also sets `b := b+1`, and the unused entries of the old
    /// block become skipped keys (§7.5). An entry that is not held is M-03 and
    /// changes nothing.
    pub fn take(&mut self, reference: EntryRef, skipped: &mut Skipped) -> Result<(), CoreError> {
        match reference.ahead {
            0 => erase_slot(&mut self.stored, &mut self.stored_index, reference.index),
            1 => {
                erase_slot(&mut self.ram, &mut self.ram_index, reference.index)?;
                self.advance_block(skipped)
            }
            _ => Err(CoreError::Reject(FailureId::M03)),
        }
    }""",
            """    /// Take the entry `reference` names out of the chain: it has opened a
    /// frame. Its slot is wiped; the returned copy is wiped when dropped. An
    /// entry of block `b+1` also sets `b := b+1`, and the unused entries of the
    /// old block become skipped keys (§7.5). An entry that is not held is M-03
    /// and changes nothing.
    pub fn take(&mut self, reference: EntryRef, skipped: &mut Skipped) -> Result<Entry, CoreError> {
        match reference.ahead {
            0 => erase_slot(&mut self.stored, &mut self.stored_index, reference.index),
            1 => {
                let entry = erase_slot(&mut self.ram, &mut self.ram_index, reference.index)?;
                self.advance_block(skipped)?;
                Ok(entry)
            }
            _ => Err(CoreError::Reject(FailureId::M03)),
        }
    }""",
        ),
        (
            """/// Wipe and remove the entry with index `index`. Not held: M-03, nothing changed.
fn erase_slot(entries: &mut Vec<Entry>, indexes: &mut Vec<u8>, index: u8) -> Result<(), CoreError> {""",
            """/// Copy out, wipe and remove the entry with index `index`. Not held: M-03, nothing changed.
fn erase_slot(
    entries: &mut Vec<Entry>,
    indexes: &mut Vec<u8>,
    index: u8,
) -> Result<Entry, CoreError> {""",
        ),
        (
            """    entry.wipe();
    remove_wiped(entries, at);
    indexes.remove(at);
    Ok(())
}""",
            """    let taken = entry.move_out();
    remove_wiped(entries, at);
    indexes.remove(at);
    Ok(taken)
}""",
        ),
    ],
)
patch(
    "src/session/receive.rs",
    [
        (
            "Held::Live(reference) => self.recv.take(reference, &mut self.skipped),",
            "Held::Live(reference) => self.recv.take(reference, &mut self.skipped).map(drop),",
        ),
        (
            "                self.recv.take(reference, &mut self.skipped)\n",
            "                self.recv.take(reference, &mut self.skipped).map(drop)\n",
        ),
        (
            """            if ty == FrameType::Resync {
                // Resync entries come after message entries in table order and
                // share the four trials.
                return self.recv_resync::<M, E>(store, frame, audit, MAX_CANDIDATES - tried);
            }""",
            """            if ty == FrameType::Resync && tried < MAX_CANDIDATES {
                // Resync entries come after message entries in table order and
                // share the four trials.
                return self.recv_resync::<M, E>(store, frame, audit, MAX_CANDIDATES - tried);
            }""",
        ),
    ],
)
patch(
    "tests/m2_send_and_state.rs",
    [
        (
            """    assert_eq!(
        chain.take(EntryRef { ahead: 1, index: 0 }, &mut skipped),
        Err(CoreError::Reject(FailureId::M03))
    );""",
            """    assert_eq!(
        chain
            .take(EntryRef { ahead: 1, index: 0 }, &mut skipped)
            .err(),
        Some(CoreError::Reject(FailureId::M03))
    );""",
        ),
        (
            """    refused("65 skipped entries", &|b| b[skipped] = 65);""",
            """    refused("65 skipped entries", &|b| b[skipped] = 65);
    // 65 well-formed rows: only the bound on the count refuses this one.
    let rows: Vec<(u32, u32, [u8; 48])> = (0..65u32).map(|n| (0, n, [7u8; 48])).collect();
    let fresh = hot(&_fresh_store);
    assert_eq!(decode_hot(&with_skipped(fresh.clone(), &rows[..64])).err(), None);
    assert_eq!(decode_hot(&with_skipped(fresh, &rows)).err(), Some(S02));""",
        ),
        (
            """fn f10_impossible_hot_records_are_refused() {
    let (_rng, mut si, mut i, mut sr, mut r) = pair();""",
            """fn f10_impossible_hot_records_are_refused() {
    let (_, _fresh_store, _, _, _) = pair();
    let (_rng, mut si, mut i, mut sr, mut r) = pair();""",
        ),
    ],
)
print("ok")

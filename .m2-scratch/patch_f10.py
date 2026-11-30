"""M2-F10: strict hot and cold decoding, and a receive chain that cannot overflow."""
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


S02 = "CoreError::Reject(FailureId::S02)"

patch(
    "codec.rs",
    [
        (
            """use crate::chain::{RecvChain, SendChain, ENTRIES_PER_BLOCK};""",
            """use crate::chain::{RecvChain, SendChain, ENTRIES_PER_BLOCK, MAX_BLOCK};""",
        ),
        (
            """    fn u8(&mut self) -> Result<u8, CoreError> {""",
            """    /// Every byte must have been read: trailing bytes are a parse failure (S-02).
    fn end(&self) -> Result<(), CoreError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(CoreError::Reject(FailureId::S02))
        }
    }

    /// A boolean is 0 or 1 and nothing else.
    fn flag(&mut self) -> Result<bool, CoreError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(CoreError::Reject(FailureId::S02)),
        }
    }

    /// A count that may not exceed `most`.
    fn count(&mut self, most: usize) -> Result<usize, CoreError> {
        let n = usize::from(self.u8()?);
        if n > most {
            return Err(CoreError::Reject(FailureId::S02));
        }
        Ok(n)
    }

    fn u8(&mut self) -> Result<u8, CoreError> {""",
        ),
        (
            """    Ok(ColdParts {
        role,
        th: input.arr()?,
        fp_i: input.arr()?,
        fp_r: input.arr()?,
        rk: SecretBytes::new(input.arr()?),
        rsk_i2r: SecretBytes::new(input.arr()?),
        rsk_r2i: SecretBytes::new(input.arr()?),
    })
}""",
            """    let parts = ColdParts {
        role,
        th: input.arr()?,
        fp_i: input.arr()?,
        fp_r: input.arr()?,
        rk: SecretBytes::new(input.arr()?),
        rsk_i2r: SecretBytes::new(input.arr()?),
        rsk_r2i: SecretBytes::new(input.arr()?),
    };
    input.end()?;
    Ok(parts)
}""",
        ),
        (
            """    let epoch = input.u32()?;
    let block = input.u32()?;
    let index = input.u8()?;
    let entered = input.u8()? == 1;
    let lease = input.u32()?;
    let pending = SecretBytes::new(input.arr()?);
    let n = input.u8()?;
    let mut entries = Vec::new();
    for _ in 0..n {""",
            """    let per_block = usize::from(ENTRIES_PER_BLOCK);
    let epoch = input.u32()?;
    let block = input.u32()?;
    let index = input.u8()?;
    let entered = input.flag()?;
    let lease = input.u32()?;
    let pending = SecretBytes::new(input.arr()?);
    let n = input.count(per_block)?;
    // A block that is not entered holds no entry and has used none. An entered
    // block holds exactly the entries it has not used. `block == MAX_BLOCK` is
    // a spent chain (§7.2), which sends nothing more.
    let consistent = if entered {
        block < MAX_BLOCK && usize::from(index) + n == per_block
    } else {
        block <= MAX_BLOCK && index == 0 && n == 0
    };
    if !consistent || lease > MAX_BLOCK {
        return Err(CoreError::Reject(FailureId::S02));
    }
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {""",
        ),
        (
            """    let stored_n = input.u8()?;
    let mut stored = Vec::new();
    let mut stored_index = Vec::new();
    for _ in 0..stored_n {""",
            """    let stored_n = input.count(per_block)?;
    let mut stored = Vec::with_capacity(stored_n);
    let mut stored_index = Vec::with_capacity(stored_n);
    for _ in 0..stored_n {""",
        ),
        (
            """    let skip_n = input.u8()?;
    let mut skipped = Skipped::new();
    for _ in 0..skip_n {
        let skip_epoch = input.u32()?;
        let counter = input.u32()?;
        let mut wire = input.arr::<48>()?;
        skipped.push(skip_epoch, counter, Entry::from_bytes(&wire, false));
        wire.zeroize();
    }
    Ok(HotParts {""",
            """    let skip_n = input.count(SKIPPED_CAP)?;
    let mut skipped = Skipped::new();
    for _ in 0..skip_n {
        let skip_epoch = input.u32()?;
        let counter = input.u32()?;
        // The counter maximum is 2^24 - 1 (§7.2); one position is held once.
        if counter >= MAX_BLOCK * u32::from(ENTRIES_PER_BLOCK)
            || skipped.contains(skip_epoch, counter)
        {
            return Err(CoreError::Reject(FailureId::S02));
        }
        let mut wire = input.arr::<48>()?;
        skipped.push(skip_epoch, counter, Entry::from_bytes(&wire, false));
        wire.zeroize();
    }
    input.end()?;
    Ok(HotParts {""",
        ),
    ],
)

patch(
    "skipped.rs",
    [
        (
            """    /// Keep `entry`. Evicts first when the window is full.""",
            """    /// True when the entry at this position is held.
    pub fn contains(&self, epoch: u32, counter: u32) -> bool {
        self.items
            .iter()
            .any(|item| item.epoch == epoch && item.counter == counter)
    }

    /// Keep `entry`. Evicts first when the window is full.""",
        ),
    ],
)

patch(
    "chain.rs",
    [
        (
            """    /// Restore the stored half. RAM for `b+1` is derived again (§7.5).
    pub fn restored(
        epoch: u32,
        b: u32,
        stored: Vec<Entry>,
        stored_index: Vec<u8>,
        bk_b1: SecretBytes<32>,
    ) -> Result<Self, CoreError> {
""",
            """    /// Restore the stored half. RAM for `b+1` is derived again (§7.5).
    ///
    /// Refused as a record that does not parse (S-02): a block at or beyond
    /// 2^19, more than 32 entries, an entry without its index, or indexes that
    /// are not below 32 and strictly increasing.
    pub fn restored(
        epoch: u32,
        b: u32,
        stored: Vec<Entry>,
        stored_index: Vec<u8>,
        bk_b1: SecretBytes<32>,
    ) -> Result<Self, CoreError> {
        let ordered = stored_index.windows(2).all(|pair| pair[0] < pair[1]);
        let in_block = stored_index
            .last()
            .is_none_or(|last| *last < ENTRIES_PER_BLOCK);
        if b >= MAX_BLOCK || stored.len() != stored_index.len() || !ordered || !in_block {
            return Err(CoreError::Reject(FailureId::S02));
        }
""",
        ),
        (
            """    fn fill_ram(&mut self) -> Result<(), CoreError> {
        self.expands += u64::from(ENTRIES_PER_BLOCK) + 1;""",
            """    fn fill_ram(&mut self) -> Result<(), CoreError> {
        if self.b.saturating_add(1) >= MAX_BLOCK {
            // No block lies beyond the last one (§7.2: `j < 2^19`), so there is
            // no look-ahead to hold and `b` can never pass it.
            self.ram = Vec::new();
            self.ram_index = Vec::new();
            return Ok(());
        }
        self.expands += u64::from(ENTRIES_PER_BLOCK) + 1;""",
        ),
        (
            """                let counter = old_b.saturating_mul(u32::from(ENTRIES_PER_BLOCK)) + u32::from(index);
                skipped.push(self.epoch, counter, entry);""",
            """                skipped.push(self.epoch, counter_at(old_b, index), entry);""",
        ),
        (
            """                skipped.push(
                    self.epoch,
                    block.saturating_mul(u32::from(ENTRIES_PER_BLOCK)) + u32::from(index),
                    entry,
                );
            }
        }
        let ahead = block.saturating_add(1);""",
            """                skipped.push(self.epoch, counter_at(block, index), entry);
            }
        }
        let ahead = block.saturating_add(1);""",
        ),
        (
            """                skipped.push(
                    self.epoch,
                    ahead.saturating_mul(u32::from(ENTRIES_PER_BLOCK)) + u32::from(index),
                    entry,
                );""",
            """                skipped.push(self.epoch, counter_at(ahead, index), entry);""",
        ),
        (
            """        self.b
            .saturating_add(u32::from(reference.ahead))
            .saturating_mul(u32::from(ENTRIES_PER_BLOCK))
            .saturating_add(u32::from(reference.index))
    }""",
            """        counter_at(
            self.b.saturating_add(u32::from(reference.ahead)),
            reference.index,
        )
    }""",
        ),
        (
            """fn expand32(""",
            """/// The message counter `n = 32 j + i` of §7.2. It cannot overflow for a
/// block below 2^19; the arithmetic saturates all the same.
fn counter_at(block: u32, index: u8) -> u32 {
    block
        .saturating_mul(u32::from(ENTRIES_PER_BLOCK))
        .saturating_add(u32::from(index))
}

fn expand32(""",
        ),
    ],
)
print("ok")

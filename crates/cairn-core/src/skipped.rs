//! Skipped message entries of specification §7.5.
//!
//! A contact holds at most 64. The 65th erases the lowest counter of the oldest
//! epoch. An entry is wiped where it lies when it is used or evicted, and the
//! window grows by copying entries out and wiping the old slots, so no key is
//! left in memory the window has given up.

use alloc::vec::Vec;

use crate::frame::{remove_wiped, Entry};

/// The §2 skipped-key window ("Skipped-key window: 64 stored keys per contact").
pub const SKIPPED_CAP: usize = 64;
/// Slots the window starts with. It doubles from here up to [`SKIPPED_CAP`].
const FIRST_SLOTS: usize = 8;

struct Item {
    epoch: u32,
    counter: u32,
    entry: Entry,
}

pub struct Skipped {
    items: Vec<Item>,
}

impl Skipped {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn tags(&self) -> Vec<([u8; 4], u32, u32)> {
        self.items
            .iter()
            .map(|item| (item.entry.tag(), item.epoch, item.counter))
            .collect()
    }

    /// Every held entry with its epoch and counter, oldest insertion first.
    pub(crate) fn held(&self) -> impl Iterator<Item = (u32, u32, &Entry)> {
        self.items
            .iter()
            .map(|item| (item.epoch, item.counter, &item.entry))
    }

    /// True when the entry at this position is held.
    pub fn contains(&self, epoch: u32, counter: u32) -> bool {
        self.items
            .iter()
            .any(|item| item.epoch == epoch && item.counter == counter)
    }

    /// Keep `entry`. Evicts first when the window is full.
    pub fn push(&mut self, epoch: u32, counter: u32, entry: Entry) {
        if self.items.len() >= SKIPPED_CAP {
            self.evict_one();
        }
        self.make_room();
        self.items.push(Item {
            epoch,
            counter,
            entry,
        });
    }

    /// Make sure one more item fits without the vector moving itself: a move
    /// would free the old memory with every key still in it.
    fn make_room(&mut self) {
        if self.items.len() < self.items.capacity() {
            return;
        }
        let slots = (self.items.capacity() * 2).clamp(FIRST_SLOTS, SKIPPED_CAP);
        let mut bigger = Vec::with_capacity(slots.max(self.items.len() + 1));
        for item in &mut self.items {
            bigger.push(Item {
                epoch: item.epoch,
                counter: item.counter,
                entry: item.entry.move_out(),
            });
        }
        // The old vector now holds wiped entries only.
        self.items = bigger;
    }

    /// Erase the entry at this position: it has opened a frame, and can never
    /// open another. `false` when it was not held.
    pub fn take(&mut self, epoch: u32, counter: u32) -> bool {
        let Some(index) = self
            .items
            .iter()
            .position(|item| item.epoch == epoch && item.counter == counter)
        else {
            return false;
        };
        self.erase_at(index);
        true
    }

    fn erase_at(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.entry.wipe();
            remove_wiped(&mut self.items, index);
        }
    }

    /// Erase every row of `epoch`: the chain of that epoch is erased, so its
    /// rows are not counted and hold no tags (R7-07 item 4).
    pub fn remove_epoch(&mut self, epoch: u32) {
        let mut at = 0;
        while at < self.items.len() {
            if self.items[at].epoch == epoch {
                self.erase_at(at);
            } else {
                at += 1;
            }
        }
    }

    fn evict_one(&mut self) {
        let oldest = self.items.iter().map(|item| item.epoch).min().unwrap_or(0);
        let mut best: Option<usize> = None;
        for (index, item) in self.items.iter().enumerate() {
            if item.epoch != oldest {
                continue;
            }
            let replace = best.is_none_or(|at| item.counter < self.items[at].counter);
            if replace {
                best = Some(index);
            }
        }
        if let Some(index) = best {
            self.erase_at(index);
        }
    }
}

impl Default for Skipped {
    fn default() -> Self {
        Self::new()
    }
}

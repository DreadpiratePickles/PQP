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
        let slots = self
            .items
            .capacity()
            .saturating_mul(2)
            .clamp(FIRST_SLOTS, SKIPPED_CAP);
        let mut bigger = Vec::with_capacity(slots.max(self.items.len().saturating_add(1)));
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

    /// The position of the lowest counter of the oldest epoch (line 586).
    pub(crate) fn lowest(&self) -> Option<(u32, u32)> {
        self.items
            .iter()
            .map(|item| (item.epoch, item.counter))
            .min()
    }

    /// Erase every row of `epoch`, whose chain is erased (R7-07 item 4).
    pub(crate) fn remove_epoch(&mut self, epoch: u32) {
        self.remove_where(|at| at == epoch);
    }

    /// Erase every row of an epoch below `epoch` (R7-07 item 2).
    pub(crate) fn remove_below(&mut self, epoch: u32) {
        self.remove_where(|at| at < epoch);
    }

    fn remove_where(&mut self, gone: impl Fn(u32) -> bool) {
        while let Some(at) = self.items.iter().position(|item| gone(item.epoch)) {
            self.erase_at(at);
        }
    }

    /// Erase the lowest counter of the oldest epoch (line 586).
    fn evict_one(&mut self) {
        if let Some((epoch, counter)) = self.lowest() {
            self.take(epoch, counter);
        }
    }
}

impl Default for Skipped {
    fn default() -> Self {
        Self::new()
    }
}

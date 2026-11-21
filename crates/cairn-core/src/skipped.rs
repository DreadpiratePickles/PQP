//! Skipped message entries of specification §7.5.
//!
//! A contact holds at most 64. The 65th erases the lowest counter of the oldest
//! epoch. Entries are wiped on drop.

use alloc::vec::Vec;

use crate::frame::Entry;

/// The §2 skipped-key window.
pub const SKIPPED_CAP: usize = 64;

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
        self.items.push(Item {
            epoch,
            counter,
            entry,
        });
    }

    pub fn export(&self) -> Vec<(u32, u32, [u8; 48])> {
        self.items
            .iter()
            .map(|item| (item.epoch, item.counter, item.entry.to_bytes()))
            .collect()
    }

    pub fn take(&mut self, epoch: u32, counter: u32) -> Option<Entry> {
        let index = self
            .items
            .iter()
            .position(|item| item.epoch == epoch && item.counter == counter)?;
        Some(self.items.remove(index).entry)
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
            self.items.remove(index);
        }
    }
}

impl Default for Skipped {
    fn default() -> Self {
        Self::new()
    }
}

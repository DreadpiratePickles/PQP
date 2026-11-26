//! Containers that wipe the secret copies the store holds in RAM (R10).
//!
//! The store reads every key slot of the ring and opens records into heap
//! buffers. Each such copy lives in one of these two types from the moment it
//! exists, so it is zeroized on every path out of a function, including the
//! error paths. Neither type is `Clone`, `Copy` or `Debug`.

use alloc::vec::Vec;
use zeroize::Zeroize;

use crate::keyring::{decode_slot, KEY_SLOT_LEN};
use crate::medium::{Medium, MediumError, SlotAddr};

/// A heap buffer holding record plaintext, wiped when dropped.
pub(crate) struct SecretBuf(Vec<u8>);

impl SecretBuf {
    pub(crate) fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Zero the contents now and keep the length. Used once a plaintext has
    /// been sealed and is no longer needed, before the medium is touched.
    pub(crate) fn wipe(&mut self) {
        self.0.as_mut_slice().zeroize();
    }

    /// Give the bytes to the caller of the store's API, who then owns the
    /// duty to wipe them. Nothing is copied.
    pub(crate) fn release(mut self) -> Vec<u8> {
        core::mem::take(&mut self.0)
    }
}

impl Drop for SecretBuf {
    fn drop(&mut self) {
        // `Vec::zeroize` also zeroes the spare capacity.
        self.0.zeroize();
    }
}

/// The medium's key ring as [`Medium::key_slots`] returned it: every wrapping
/// key on the device, valid or superseded. Wiped when dropped.
pub(crate) struct KeySlots(Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>);

impl KeySlots {
    /// The ring, with every slot that fails its check read a second time
    /// (decision of 2026-11-26, "Ruling 3 of the store review replaced", which
    /// covers every destroy: review finding U7F-6). When a slot fails its
    /// check, the ring is read once more and that slot's bytes are taken from
    /// the second read, so the store acts on a slot as failing only when two
    /// reads in a row fail its check. A transient misread of a slot's record
    /// id, into any id, then destroys nothing, at boot or in a create, a
    /// delete or the P-15 cleanup; a slot that fails again is destroyed as
    /// any invalid slot is (erasure wins, R10). Every key-ring read of the
    /// store, `destroy_slots` included, comes through here.
    ///
    /// # Errors
    /// The medium's read error, of either read: there is then no list at all.
    pub(crate) fn read<M: Medium>(medium: &M) -> Result<Self, MediumError> {
        let mut first = Self(medium.key_slots()?);
        if first.iter().any(|(_, bytes)| fails_check(bytes)) {
            let again = Self(medium.key_slots()?);
            for (addr, bytes) in &mut first.0 {
                if !fails_check(bytes) {
                    continue;
                }
                if let Some((_, reread)) = again.iter().find(|(at, _)| at == addr) {
                    bytes.copy_from_slice(reread);
                }
            }
        }
        Ok(first)
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (SlotAddr, &[u8; KEY_SLOT_LEN])> {
        self.0.iter().map(|(addr, bytes)| (*addr, bytes))
    }

    pub(crate) fn wipe(&mut self) {
        for (_, bytes) in &mut self.0 {
            bytes.zeroize();
        }
    }
}

impl Drop for KeySlots {
    fn drop(&mut self) {
        self.wipe();
    }
}

/// A programmed slot whose check does not hold.
pub(crate) fn fails_check(bytes: &[u8; KEY_SLOT_LEN]) -> bool {
    !is_blank(bytes) && decode_slot(bytes).is_none()
}

/// True for a destroyed key slot (programmed to zero), which holds no key.
pub(crate) fn is_blank(bytes: &[u8; KEY_SLOT_LEN]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::medium::RecordSlot;

    struct OneSlot;

    impl Medium for OneSlot {
        fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
            Ok(alloc::vec![
                (
                    SlotAddr {
                        sector: 0,
                        index: 0
                    },
                    [0xa5; KEY_SLOT_LEN]
                ),
                (
                    SlotAddr {
                        sector: 1,
                        index: 3
                    },
                    [0x5a; KEY_SLOT_LEN]
                ),
            ])
        }
        fn write_key_slot(
            &mut self,
            _bytes: &[u8; KEY_SLOT_LEN],
            _not_in_sector_of: Option<SlotAddr>,
        ) -> Result<SlotAddr, MediumError> {
            Err(MediumError::Io)
        }
        fn destroy_key_slot(&mut self, _at: SlotAddr) -> Result<(), MediumError> {
            Err(MediumError::Io)
        }
        fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
            Ok(Vec::new())
        }
        fn read_record(
            &self,
            _record_id: u16,
            _slot: RecordSlot,
        ) -> Result<Option<Vec<u8>>, MediumError> {
            Ok(None)
        }
        fn write_record(
            &mut self,
            _record_id: u16,
            _slot: RecordSlot,
            _bytes: &[u8],
        ) -> Result<(), MediumError> {
            Err(MediumError::Io)
        }
        fn destroy_record(
            &mut self,
            _record_id: u16,
            _slot: RecordSlot,
        ) -> Result<(), MediumError> {
            Err(MediumError::Io)
        }
    }

    #[test]
    fn key_ring_copy_is_all_zero_after_wipe() {
        let mut slots = KeySlots::read(&OneSlot).expect("the test ring reads");
        assert_eq!(slots.len(), 2);
        assert!(slots.iter().all(|(_, bytes)| !is_blank(bytes)));
        // `Drop` calls exactly this.
        slots.wipe();
        assert_eq!(slots.len(), 2);
        assert!(slots.iter().all(|(_, bytes)| is_blank(bytes)));
    }

    #[test]
    fn plaintext_buffer_is_all_zero_after_wipe_and_release_moves_it() {
        let mut buf = SecretBuf::new(alloc::vec![7u8; 40]);
        buf.wipe();
        assert_eq!(buf.as_slice(), &[0u8; 40]);
        let buf = SecretBuf::new(alloc::vec![9u8; 3]);
        assert_eq!(buf.release(), alloc::vec![9u8; 3]);
    }
}

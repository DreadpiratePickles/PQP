# F0: the landed store API against plan section 1.4a

Base: `rebuild/base` = `origin/main` at `5576a3a` (store rulings merged as PR 17; P0 reduces to this comparison).
Source: `crates/cairn-store/src/{medium,commit,mem,boot}.rs`. Signatures are quoted from the code.

## Result: no difference that changes a call site; three additions and two doc gaps

Every item of 1.4a exists with the stated behaviour:

- `Medium::read_record(&self, record_id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError>`: `Err(Io)` when the slot cannot be read; `Ok(None)` only for erased or destroyed.
- `Medium::key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError>`: `Err(Io)` when any location cannot be read; no partial list.
- `MemMedium::fail_reads(&mut self, fault: ReadFault)` (feature `test-util`, `cairn_store::mem`); `ReadFault::{Record(u16), KeySlot(SlotAddr), RecordIds}`.
- `Store::load_session(&self, s: u8) -> Result<(Vec<u8>, Vec<u8>), StoreError>`: errors `NoSuchSession`, `Lost`, `Parse`, `BootCommit`, `Unavailable`, `Medium(MediumError)` (a record read that fails maps to `Medium(Io)`). Takes `&self`: writes nothing, does not check or set the stop.
- `Store::commit_session<E: Entropy>(&mut self, s: u8, hot: &[u8], cold: Option<&[u8]>, reseed: Option<&mut CheckedEntropy<E>>) -> Result<(), StoreError>`: stopped store is refused first (before `NoSuchSession`), via `guard`; locate read failure poisons (`poison_from`: poison when `wrote` or error is `Medium(PowerLoss | Io)`).
- `Store::poisoned(&self) -> Option<StoreError>`.
- `StoreError`: `NotImplemented, Medium(MediumError), Lost, Parse, BootCommit, NoSuchSession, SessionExists, Entropy, Unavailable` (`Clone, Copy, PartialEq, Eq, Debug`, no key material). `MediumError`: `PowerLoss, NoErasedLocation, Io`.
- `test-util` is `default = []` and the dev-dependencies of `cairn-core` and `conformance` name it.

## Differences and additions to know

1. `StoreError::NotImplemented`, `SessionExists`, `Entropy` are not in 1.4a's list. `Entropy` can come out of `commit_session` (`keyring::next_wrapping` with a refusing draw) with nothing written (does not poison, since `?` returns it before `poison_from`); F0's `commit_and_release` maps by `store.poisoned()`, so it is handled as "refused, `CoreError::Store(e)`". `NotImplemented` is never returned.
2. `ReadFault::RecordIds` (listing of record ids fails; slot reads still work) is a third fault kind beyond `Record` and `KeySlot`; `fail_reads` pushes (several faults accumulate). Other `MemMedium` hooks: `fail_at(nth_mutation: u64, torn: bool)`, `mutations() -> u64`, `reboot(self) -> Self`.
3. 1.4a's `commit_session` item says an exhausted counter returns `Parse` with nothing written; the code does that (hot generation `checked_add`, cold `cold_written.checked_add`) before any draw or write.
4. Doc gap in the store: the `# Errors` text of `load_session` does not list `Medium(Io)`, though the code returns it (`.map_err(StoreError::Medium)` on both record reads). 1.4a item 1 already states it; code is right.
5. `load_session` returns `Parse` also when the hot record's embedded cold slot, generation or key does not match the loaded session (not only for undecodable plaintext).

# cairn-chunk

Splits an object (for example a 1,088-byte key-exchange ciphertext) into
erasure-coded chunks that each fit one LoRa packet, and rebuilds it from any `k`
of them (requirement R7). `no_std` with `alloc`, no `unsafe`.

## Chunk format

`object_id u16 BE | k u8 | index u8 | object_len u16 BE | payload`
(`CHUNK_HEADER_LEN` = 6). Indices `0..k` are data, `k..255` are parity, so one
object emits at most 255 chunks. The payload length is not in the header: the
receiver takes it from the first chunk and rejects a later chunk of another
length as `InconsistentHeader`. The last data chunk is zero-padded and
`object_len` truncates the rebuilt object. Chunks are not authenticated here;
Phase 1 wraps each one in an encrypted frame.

Limits: payload 32 to 249 bytes per chunk, `k <= 64`, object at most 16,384
bytes. The reassembler accepts any payload of 1 to 249 bytes.

## Erasure code decision

`reed-solomon-erasure` 6.0.0 with `default-features = false` was tried first, as
the plan requires:

```
cargo build -p cairn-chunk --target riscv32imac-unknown-none-elf
   Compiling reed-solomon-erasure v6.0.0
   Compiling cairn-chunk v0.0.0
    Finished `dev` profile [unoptimized + debuginfo] target(s)
```

It builds for the bare-metal target, and `cargo deny check licenses advisories`
passes with it, so it is used; no in-crate Reed-Solomon was written. It is a
systematic code over GF(2^8): chunks `0..k` are the data itself, and any `k` of
the 255 chunks rebuild the object.

## Dependencies

- `reed-solomon-erasure` 6.0.0 (MIT): the GF(2^8) Reed-Solomon encoder and decoder.
- Dev only: `cairn-sim` (seeded lossy channel for the completion tests) and
  `proptest` (property tests).

## Memory bound

An object in progress holds at most `k` distinct chunk payloads; once `k` are held
it is rebuilt and the payloads are freed. A reassembler therefore holds at most
`max_objects * 64 * 249` payload bytes. It never evicts an object in progress to
make room: a chunk for a new object when `max_objects` are in progress is
`BufferFull` (so `max_objects` of 0 refuses everything). It remembers the last 16
completed object ids, and a chunk for one of them returns `Ok(None)`. Rebuilding
allocates a table of 255 shard slots, transient.

The chunker keeps a padded copy of the object and computes all parity shards the
first time a parity chunk is requested (at most 255 * 249 bytes).

## Completion rates (2,368 bytes, payload 206, k = 12; 2,000 seeds)

Measured in `tests/completion.rs`: 1,984 complete at 20% independent loss with a
budget of 20 chunks, 1,985 at 40% with 30, 1,984 under `BURSTY_16` with 30. Under
`BURSTY_16` a budget of 20 falls below 1,900, which is why the budget is 30.

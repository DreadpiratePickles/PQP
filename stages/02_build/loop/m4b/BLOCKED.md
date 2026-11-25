# M4b Stage D: one oracle unit blocked (needs the oracle author)

Unit: `m3-no-boot-resync-after-chain-replaced`.
Command: `cargo test --manifest-path conformance/Cargo.toml --locked --test m4b -- m3_no_boot_resync_after_chain_replaced`.
First error line: `tests/m4b/epochs.rs:957:10: control: the send's message`.

**Defect.** The unit's reader cannot read the frame its control waits for.
`capped_r_at_load` puts R's epoch-0 sending chain at block `cap + 1` = 241
(`epochs.rs` line 897). The control releases the cap, then requires the
message of R's next send to be read as `Read::Msg`. The reader's table of
message tags stops at `MSG_UPTO` = 16 blocks (line 77, "every unit stays far
below it"), so a message in block 241 is always `Read::Unknown` and
`position(..Read::Msg..)` is `None` whatever the implementation does.

**Evidence.** In a copy of the tree outside the repository, with only
`const MSG_UPTO: u32 = 260;` changed, the unit passes against this
implementation: 1 passed, 0 failed, 59.84 s on a loaded machine (the table is
built once per chain key). No frozen file was edited. The rest of the unit (no
boot RESYNC after the chain is replaced, the first frame of the new chain is
its message (0, 0)) therefore holds.

**Requested change.** Raise `MSG_UPTO` in `conformance/tests/m4b/epochs.rs` to
at least 241, or give the control its own reader for block `cap + 1`. It
weakens no assertion. It re-hashes `ORACLE_m4b`.

# M4b Stage D: two oracle units blocked, both resolved

**Status: RESOLVED 2026-11-24.** Both were oracle defects, corrected by the oracle author in `eea9a14` ("oracle(m4b): erratum, control reader and bodies lost at key destruction"; recorded in `1bde221`, ruling in `stages/00_design/output/decisions.md`), merged here in `422b9d5`. The text below is kept as the evidence at the time; nothing is blocked. The results against the erratum are in `progress.md`.

## 1. The reader's table is too short (resolved by `eea9a14`)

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

## 2. The last body's receipt may lose its body (commit before deliver) (resolved by `eea9a14`)

Unit: `m4-power-loss-at-every-mutation`.
Command: `cargo test --manifest-path conformance/Cargo.toml --locked --test m4b -- m4_power_loss_at_every_mutation`.
First error line: `tests/m4b/property.rs:1638:13: assertion left == right failed: power loss at I mutation 224 (torn false): a last body from 1 is delivered` (left 70, right 71).

**Defect.** The last mutation of `Store::commit_session` destroys the old
wrapping key, after the new hot record has landed. A power loss there makes the
commit return an error. §7.4 step 7 (line 579) says the body goes to the user
only after the commit succeeds, so `recv` returns the error and delivers
nothing (R9, plan 1.5). After the boot the stored state is the one after the
receipt, so the redelivered frame is M-03 and its body is never delivered.
Line 613 allows this ("at most one body"). The script already accepts it for
every earlier body (`Err(Reject(M03)) if again`), but its closing check
requires `bodies.count` to rise by one for each of the two last bodies, also
when the power loss falls on that receipt's last mutation.

**Evidence.** In a copy of the tree outside the repository, the closing check
was changed to accept exactly the case "this body's redelivery was M-03 after
its receipt failed". All 904 runs then pass (309 s on a loaded machine). Only
four runs use the exception: I mutation 224 and R mutation 223, plain and torn,
each the key destruction of the receipt of a last body. The checks on entry
reuse, double delivery, halts, the absorbed key and cs 3 hold in all 904.
No frozen file was edited.

**Requested change.** In the closing check, accept a last body that is not
delivered when its redelivery after the power loss was M-03. The plan's line
1178 asks for no entry reused, no body twice and the same cs, not for the
delivery of every body. Any other way to make the unit pass would deliver a
body from a commit that returned an error.

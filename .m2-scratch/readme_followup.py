"""README: known gaps with finding ids; where the two conformance files run."""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
text = path.read_text()
start = text.index("## Known gaps in the M2 part")
end = text.index("## Dependencies")
gaps = """## Known gaps

Each is open on this branch. The ids are those of `stages/03_verify/output/m2_message_chain_review.md` (M2-), `m2_fix_review.md` (M2R-) and `m3_resync_review.md` (M3-).

- **M2R-1 (blocks the resync rebuild).** The send cap needs `A`, the largest block the peer has acknowledged, and `A` is held in RAM only. After a reboot `A` is 0 again, so a sender that was past block 239 gets `Capped` from `Session::send` and `Reject(M10)` from `Session::take_resync`, and can send nothing until the peer sends a RESYNC of its own. The fix is to store the resync state in the hot record (§8). Test: `review_m2_fix.rs` `v09`, ignored.
- **M2-F7, other half of M-05.** A frame of a type other than RESYNC is not looked up among the resync entries, so one that would open under a resync entry is dropped as M-03 and the resync entry is kept. Test: `review_m2_fix.rs` `v11`, ignored.
- **M2R-2 / M3-F10.** A RESYNC-type frame with an unknown tag makes the resync window derive its whole tag list (up to 256 `Expand` calls), although §7.5 allows an unauthenticated frame no hashing. `Session::expands` does not count those derivations. Tests: `review_m2_fix.rs` `v10` and `m2_receive.rs` `an_unauthenticated_resync_type_frame_costs_no_hashing`, both ignored.
- **M2-X1 / M3-F5.** `Session::take_resync` can seal two different plaintexts under one resync entry. Test: `review_m2.rs` `e14`, ignored.
- **M2-F11.** Whether a 65th skipped entry that is itself the oldest should be the one evicted is waiting for the owner's ruling (R7-09). Today the window evicts among the 64 it holds. Test: `review_m2.rs` `e16`, ignored.
- **M2-F3, rest.** A capped send returns `Capped` and does nothing else: it queues nothing and does not start the capped RESYNC of §7.6 rule (e). Nothing calls `ResyncSend::mark_capped`.
- **M2-F9, rest.** `Sealed` and `Opened` are not emitted for RESYNC frames, and `RecordSealed` is never emitted: `cairn-store` has no audit hook.
- **§7.4 step 7.** `Session::recv` does not promote a Pending session to Paired. A Pending session delivers bodies and refuses to send.
- **M-08, M-09.** A commit that fails leaves the session's RAM state ahead of the store ("reload from store on next boot"); the session does not reload itself.
- **M2-F5, rest.** Keys that move pass through the stack, and the stack is not wiped or checked.

## Tests outside `make verify`

`conformance/tests/m2_constants.rs` and `conformance/tests/m2_heap_scan.rs` are test files of the conformance package. They run with `cargo test --manifest-path conformance/Cargo.toml --locked` and are not run by `make verify`. `m2_heap_scan.rs` holds an `unsafe` global allocator; the conformance package is not a member of the `forbid(unsafe_code)` workspace.

"""
text = text[:start] + gaps + text[end:]
old = "The test `conformance/tests/m2_heap_scan.rs` checks this by searching every freed heap block for a key during establish, send, receive, reload and drop."
assert text.count(old) == 1
text = text.replace(
    old,
    "The test `conformance/tests/m2_heap_scan.rs` checks this by searching every heap block, as it is given back, for a key during establish, send, receive, a block advance into the skipped window, use of a skipped key, reload and drop.",
)
path.write_text(text)
print("ok")

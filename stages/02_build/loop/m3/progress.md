# M3 (resync, §7.6, rulings Part 3): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.5, 1.6.1, 1.7, Section 2 A and B, 4.2).
Branch `oracle/m3`, cut from `origin/oracle/f0` at `7afcbf1` (the F0 skeleton and oracle after its Stage C fixes, not yet frozen; the freeze waits on the owner's C0 decision). The checklist baseline is `7afcbf1`.
Owner's hard rule of 2026-11-22 applies: no test file on `origin/main`, `tests/vectors/` file, frozen spec, `protected.sha256` file, F0 oracle file (`stages/02_build/loop/f0/oracle_files.txt`) or F0 skeleton signature is edited. This branch adds files only.

## Stage A: what was written

- 70 units: the 69 of 4.2 and `m3-rule-b-at-every-block-start` (below). `conformance/tests/m3.rs` holds one-line wrappers; the bodies are in `conformance/tests/m3/{sender,receiver,limiter,session,boot,cap,liveness,property}.rs`, the reference model in `m3/model.rs` and the fixtures in `m3/support.rs`.
- Pure-machine units (`sender.rs`, `receiver.rs`, the limiter units of `limiter.rs`, the harness of `liveness.rs`) call `cairn_core::resync::{gate, is_capped, fresh_block, decide, on_peer_ack, on_resync, on_message_frame}`, `WindowTags` and `ReplyLimiter` directly, with `ResyncParams::spec()`. Every machine unit first checks `ResyncParams::spec()` against the specification through `support::p()`.
- Session-level units use two `Session`s from the legacy `establish` (epoch 0, no ratchet), through the F0 API (`send_message`, `on_frame`, `poll`, `load`, `encode_state`, `view`, `tags`) and `codec::{decode_state, encode_state}`. Far positions (capped senders, a receiver at b = 239) are reached by state surgery through the codec (`Side::edit_stored`: `decode_state`, edit, `encode_state`, `Store::commit_session`) followed by a power loss, `Store::boot` and `Session::load`, never by thousands of sends.
- Constants: every number is read from the frozen text in `m3/support.rs` (unique anchors: "each block key gives 32", "A + 240", "A + 255", "b + 256", "advanced 64", "j >= A + 2", "j < 2^19", "at most one reply per 60 seconds", the grant list "at 0, 60, 180, 420, 900 and 1,860 seconds") or through `cairn_conformance::spec` (`frame_total`, `frame_fields`, `labels`, `failure_ids`, the "Frame types" table). One hour is 3,600 s by definition. The scaled constants of R7-02 in `liveness.rs` carry a comment naming the ruling. Keys and entries are derived by the test from §7.2, line 595 and §9.1 with the §3 labels (`resync_entry` itself is not used to build expected values).
- `rules.tsv` (69 rule units; the table unit `m3-s13-m-07` comes from the generator) and `checklist.json` (70 units), generated with this branch's `scripts/gen_checklist.py m3 --baseline 7afcbf1 --rules stages/02_build/loop/m3/rules.tsv` (M3 is already in its `FAILURE_SELECT`; no script change).
- `oracle_files.txt`.

## The S1 finding

`origin/s1/rule-b` (commit `1bacee9`; no branch `s1/final` exists on the remote) found that rule (b)'s "start of a block" must include the position after all 32 entries of a block are used, and that "heard" must be cleared on block entry (ruling G1). No 4.2 unit pinned either: `m3-rule-b-quiet-block` could be met by a skip. Added unit `m3-rule-b-at-every-block-start` (`sender.rs`): at machine level `full(j)` (block j entered, all entries used) is a block start of j + 1 for `fresh_block`, `decide` (rule (b)) and `is_capped`; at session level rule (b) fires at a natural block start after 32 sends, a frame heard in block j - 1 suppresses it at j, a frame heard only in block j - 2 does not (heard cleared on entering j - 1), and a frame heard after the last entry of block j - 1 but before block j is entered suppresses it at j. `m3-rule-b-quiet-block` also reaches its block by filling the previous one.

## Deviations from 4.2, and why

1. Unit count 70, not 69: `m3-rule-b-at-every-block-start` added (above).
2. `m3-late-frame-does-not-drop-kept-entry` also runs W5's first case at session level (R keeps k = 240, a late DATA from block 1 opens under a skipped key, k stays, the next retransmission reopens and is answered), so the unit is not satisfied by the skeleton's identity placeholder.
3. `m3-capped-is-derived-from-stored-state`: the "after a reload" half boots sessions at leases A + cap - 2 to A + cap and checks `view().capped` and `is_capped` on the stored state.
4. `m3-release-is-reported-to-caller` (ii) uses next block cap + 1 (A from 0 to 1 after a reboot) instead of 250, so no headroom is spent; (iv) runs `fail_at` at every mutation of the receipt commit; (vii) "a frame that halts" is not reachable with `establish` sessions (no ratchet, no Braid) and is not written: needs M4 or M5 (parked below).
5. `m3-rule-c-survives-reboot` uses an R that has sealed nothing, so no boot RESYNC hides rule (c), and requires at least one failure point that keeps the receipt and loses the emission.
6. `m3-capped-boot-seals-nothing` also checks W3's lead-in (boots at cap - 2 and cap - 1 seal unflagged RESYNCs, the boot at cap seals the flagged one).
7. `m3-send-cap` cannot cover CHUNK or ACK frames (Braid, M5); it covers user frames.
8. `m3-junk-resync-frame-derives-nothing` reads `Session::expands()` only; `WindowTags::expands` is not reachable through the session API (needs F0 change, below).
9. Extra cases beyond their lines: M-07 also checks that a second copy is M-03 with no AEAD trial; `m3-rule-f-reply` checks that an unflagged RESYNC gets no reply; `m3-kept-block-stored-as-number` checks that k survives a reboot.
LIVENESS_DEVIATIONS

## Oracle assumptions (for the reviewer)

- `RuleSet` bit n is the n-th `ResyncRule` variant in declaration order (`1 << (rule as u8)`); 1.6.1 says only "one bit per ResyncRule".
- `decide` receives each owed rule both as a `RuleSet` bit and in the matching `SendResyncRam` field (`boot_due`, `reply_owed`, `rule_g_owed`; `heard` as the session holds it), so either reading of the interface sees it. `decide` must ignore rule (b) at block 0 (G6 item 1) even when it is passed.
- A chain right after sealing RESYNC(a) stands at `(a, 0)` with `send_lease = a + 1`, represented either as block a not entered or as block a entered with no entry used; units that build such a `SendView` require the same answer for both. A chain after a boot is at `send_lease`, not entered, `lease == block`.
- Each rule's decision point (plan 1.7): (a) `Load`; (b), (d), (g) `BlockStart`; (c), (f) `Reply`; rule (e) and the capped retransmission `Poll`. A capped sender with a capped announcement and nothing owed returns `Retransmit` at `Poll`.
- `view().capped` follows G2 (the next message entry is the first entry of a block n >= A + 240). It equals `send_lease >= A + 240` only right after a load (see "needs F0 change").
- Rule (e) after filling block A + 239 is sealed by the next `poll` (or the next emission), not inside the 32nd send (4.2's `m3-capped-send-refused-without-state-change` reads the same way).
- A capped boot's `load` releases exactly one fresh frame, the flagged RESYNC at A + cap, which also discharges rule (a) (W3); while capped with a capped announcement, `load` releases nothing fresh.
- Rejects and drops are `Err(Reject(id))`, M-03 included (as in F0). A resync-entry drop's "consumed" state is the stored record with `recv_resync.opened` raised to the entry's block and nothing else (relies on `encode_state(decode_state(x)) == x`, F0's round trip).
- The reply limiter is checked call for call against a transcription of R7-24 (`limiter.rs`, `Rule`): a reading below the reference moves the reference and re-measures the current interval from it; equal readings change nothing; a sum beyond `u64` means "not yet" (no grant at `u64::MAX`). The gaps are line 606's list (60, 120, 240, 480, 960 s) then one hour, as the protected `m3_limiter_schedule_anomalies_and_reset` also pins. A fresh flagged RESYNC is answered without the limiter (G9) and resets it.
LIVENESS_ASSUMPTIONS

## Needs an F0 change (not made; for the controller)

- `SessionView::capped` doc in the protected `session/state.rs` says "`send_lease >= A + 240`, from stored state". G2 and 4.2's `m3-capped-state-reported-at-boot` ("not capped before it with a = A + 239 and `send_lease` = A + 240") make it differ from that formula on a running session that stands at (A + 239, 0) after RESYNC(A + 239). The M3 units assert G2. Proposed doc: "authoritative cap level (R7-37, G2): the next message entry is the first entry of a block n >= A + 240; from stored state; right after `load` this is `send_lease >= A + 240`".
- No public read of the G1 RAM fields (boot due, heard, the rule (g) block and owed counts, the owed reply, the limiter's reference reading) or of `WindowTags::expands` through a `Session`. `m3-capped-send-refused-without-state-change` checks them only through behaviour (the next `poll`, `tags()`, commit counts), `m3-resync-state-stored-and-restored` cannot observe that "heard" and the rule (g) block restart at boot (the boot RESYNC meets rules (b) and (g) at the leased block), and `m3-junk-resync-frame-derives-nothing` cannot read the window's derivation count. A conformance hook behind `test-hooks` (for example `Session::test_resync_ram() -> (SendResyncRam, u64 /* window expands */)` and the limiter's reference reading) would close all three.
- `RuleSet`'s bit order is not stated in 1.6.1; a one-line doc on `RuleSet` in `resync.rs` would remove the assumption above.

## Parked for the owner

- The heap-scan test `m3_refused_body_leaves_no_marker` belongs in the protected `conformance/tests/m2_heap_scan.rs` (4.2, `m3-core-holds-no-message-queue` hygiene clause). That file's allocator needle is process-wide state ("One test function only"), so with F0's parked `f0_staged_path_leaves_no_secret` also added the controller must either merge the three into one `#[test]` or run the target with `--test-threads=1`. Body, written against that file's helpers (`freed_blocks_holding`, `label`, `seed`, `SeqEntropy`, `SECRET`, `NONE`, `NEEDLE_LEN`):

```rust
HEAP_SCAN_BODY
```

- `m3-release-is-reported-to-caller` case (vii), "a frame that halts: no `CapReleased`": no frame halts an `establish` session in M3 (no ratchet, no Braid); `test_halt_now` is not a frame. Proposed home: an M4 unit (a frame halting through R-0x) or M5 (B-0x), with the same assertion.
- Everything F0 parks (C0 retirements, B8) also gates these units: every session-level M3 unit writes version-2 records through `establish`, so none can pass while `m2_send_and_state.rs::f10_*` decode stored records with the version-1 codec (F0 progress, "Parked").

## Stage B results (2026-11-22)

STAGE_B

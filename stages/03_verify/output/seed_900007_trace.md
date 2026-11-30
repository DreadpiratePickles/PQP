# L4 trace: seed 900007

Worktree `wt-red` at `e7dcde3`. No source edit. `git -C wt-red status --short` is empty (no test file). Verdict **(a)**.

## Reproduce

`accept --help` is not a trace flag. Unknown arguments print usage and exit 2. There is no verbose switch: `run_carrier(&scenario, false, Carrier::Mailbox)` is hardcoded (`crates/cairn-accept/src/bin/accept.rs:93`).

```
cargo run --release -p cairn-accept --bin accept --locked -- --conversations 1 --base-seed 900007 --cell internet-basic
```

```
HELD seed 900007: queue 1 seq 2 (data frame lost at a power cut in its receipt commit)
cell internet-basic: 1 conversations (seeds 900007..900008), 88 messages sent, 88 delivered, 2 reboots (2 injected power losses), 1 sends refused (0 of them K-09), 0 conversations completed the exchange over the pairing link, 1 parted early (exchange by carrier), 0 conversations with violations, 1 cells still held at the end in 1 conversations: 1 data frames ... and 0 other frames ...
```

Exit 0. Queue 1 is written by side 1 (R) and read by side 0 (I). Relay sequence numbers start at 1 (`cairn-mailbox/src/wire.rs:61`, `FIRST_SEQ`), so seq 2 is the second cell stored on R's queue. This seed duplicated 0 PUTs, so that cell is the second frame R released.

## What the cell carries

The public event stream (`run_carrier(..., verbose: true, ...)`) numbers R's released frames. The first four:

```
L4 RFRAME 1 call=2 seals=["1 R2I e0 c0"] sent=None
L4 RFRAME 2 call=6 seals=["1 R2I e0 c1"] sent=None
L4 RFRAME 3 call=13 seals=["1 R2I e0 c2"] sent=Some("from=1 R#0000")
L4 RFRAME 4 call=19 seals=["1 R2I e0 c3"] sent=None
L4 DELIV to=0 R#0000
L4 SUM sent=88 delivered=88 lost_bodies=[] extra_bodies=[] held=[HeldCell { queue: 1, seq: 2, accepted: false, in_doubt: true, is_message: true, class: LostAtCommit }] violations=0
L4 LOG       I lost power and rebooted from its medium
L4 LOG       I lost power and rebooted from its medium
```

`Dir::R2I` is R to I (`crates/cairn-core/src/lib.rs:67-69`).

Queue 1 seq 2 is R's second frame: one `Event::Sealed` in that call, node 1, direction R→I, epoch 0, counter 1, and no `Event::Sent`. Each of those two early calls released exactly one frame, so the frame is that seal, not a RESYNC sitting beside it. R's first application body `R#0000` is the next frame (epoch 0 counter 2) and is a different counter. It was delivered once, to I.

A message counter with no `Event::Sent` is not the harness's `Op::Send`. `stats.sent` and `Event::Sent` are recorded only when `Op::Send` returns `Ok` (`driver.rs:439-446`). The other send-row frames are capability statements: `Session::poll_statement` sends an owed statement or answer "as an application message through the §9.2 SEND row" (`crates/cairn-core/src/session/statement.rs:300-342`), body `APP_CAPS` plus the statement. `Node::tick` releases that from `poll` (`crates/cairn-core/src/node/carrier.rs:462-465`). `app_check` classifies `APP_CAPS` as `App::Statement`, not `App::User` (`statement.rs:182-198`), so it never becomes `Output::Deliver`. `Event::Delivered` is only `Output::Deliver` (`driver.rs:492-497`).

`is_message` is frame byte 0 in {DATA, DATA_RK, CHUNK} (`driver.rs:1027-1034`). A statement rides that row, so the held cell is `is_message` even though it is not one of the 88 harness messages. Counter 1 is before the cadence of 32, so this is a DATA frame, not a proposal.

## Delivered events

Every `Event::Sent` body is in the `Delivered` set and nothing else is (`lost_bodies=[]`, `extra_bodies=[]`). 88 sent, 88 delivered. `R#0000` appears once (`L4 DELIV to=0 R#0000`). Zero violations. A second delivery of the same body would be `Violation::DeliveredTwice` (`checker.rs:275-286`); a delivery with no prior `Opened` would be `DeliverBeforeCommit` (same block). Neither fired.

The held cell is `accepted: false` and `LostAtCommit`. That class is only the end offer `NoTag` together with a first re-offer `NoTag` (`mailbox.rs:156-164`): the cut left the entry consumed, and this frame was never accepted. Its counter is not the counter of `R#0000`. The statement bytes are not in any `Delivered` event. I rebooted twice; both injected losses are on side 0, the reader of queue 1 (`scenario.rs` steps for this seed: `PowerLoss { side: 0, after: 5 }` then later `PowerLoss { side: 0, after: 3 }`, and the log's two "I lost power" lines).

## Verdict (a)

Benign accounting. The tally line treats every DATA, DATA_RK and CHUNK frame as one of "the messages" whose sent and delivered counts are "the exact tally" (`accept.rs:170`, `README.md:59`). Statement frames are DATA frames and are not in that tally. On seed 900007 the one lost data frame is that statement (queue 1 seq 2, R epoch 0 counter 1). It was not accepted, so its body was not released from the cut frame. Every application body was delivered once, by its own later frame. This is not a delivery of the cut frame's body, and not a double delivery.

No RED test.

## README sentence

Replace the clause in `crates/cairn-accept/README.md:59`:

> in the one conversation where the two differ (seed 900007) a lost data frame's message was delivered anyway; not traced further.

with:

> in the one conversation where the two differ (seed 900007) the extra lost data frame is not an application message. It is queue 1 seq 2, the second frame R released: sealed on a non-send call as epoch 0 counter 1, a capability statement (`poll_statement` sends it on the send row, so `is_message` counts the DATA frame and the harness `Sent`/`Delivered` tally does not). R's first application body `R#0000` is the next frame (epoch 0 counter 2) and was delivered once to I, as were all 88 application bodies, none twice. The cut frame was not accepted.

`README.md:67` repeats the same claim ("a data frame is counted lost at commit while its message is counted delivered"). Replace that sentence with: "The seed 900007 gap is a statement frame, not an application message: queue 1 seq 2, R epoch 0 counter 1, lost at the commit, while all 88 application bodies were delivered once."

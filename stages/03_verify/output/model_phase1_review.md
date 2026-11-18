**PASS WITH FIXES** (F1 to F4 below; none changes a verdict, a query or `expected_phase1.json`)

# Task 7 review: `model/healing_queue.pv` (absorb queue across two Braid epochs)

Reviewer: independent deep-tier session, 2026-11-18. Worktree `a separate worktree`, branch `task7-model`, 7afb3f9..62e6858, read only. All runs were in scratch: `<scratch>/review-task7/`.

Summary: the model is faithful to §9.1, §9.2, §10.3 and §10.4 within the bounds it states. The queue really is a FIFO queue with two live entries, and the attacker's forged flags exercise it. I reproduced every verdict. The H1a/H1b results are not vacuous: leaking K_pq(2) makes all four false, and the reachability check shows the honest run happens. The controls fail for the reason the README gives. I found no unsound abstraction for the secrecy claim. The README overstates nothing, but it leaves out two things this review established: forged flags can stop a party from absorbing K_pq(2) at all (shown by ProVerif, below), and the specification does not bound the queue. Both should be in "What this does not show". The specification-level finding (concern c) should be recorded for the owner. It is not a defect of this task.

## Findings

### Critical

None.

### Important

**I1. Forged flags can prevent healing in one party's view; the README does not say so** (`model/README.md:660-663`). I ran a probe (desync.pv, below). ProVerif found a trace with these steps:
1. The attacker sends R a forged epoch-0 proposal with absorb = 0. R keeps K_pq(1).
2. R proposes epoch 2 and pops K_pq(1). I receives it with absorb = 1 and pops K_pq(2).
3. The attacker sends R a forged epoch-2 proposal with absorb = 0.

At the end, I has absorbed both keys. R has absorbed only K_pq(1) and never absorbs K_pq(2), and R's epoch-3 secret is derivable. H1a stays true only because, in R's view, no epoch "absorbed K_pq(2)". The README's agreement bullet says only that the parties "may end with different epoch secrets".

**Smallest fix (F1):** add one sentence to that bullet: "In a found trace (forged absorb = 0 to R at classical steps 1 and 3), R never absorbs K_pq(2) within the three steps. H1a and H1b are then vacuous in R's view, and R's epoch-3 entries are not secret. No §9.2 row halts on this."

**I2. Queue capacity 2 hides an open specification question** (`model/healing_queue.pv:72-73`, `model/README.md:584-585`). The README says "Queue capacity 2. Pushing a third key fails; no schedule here pushes one." But the specification sets no bound either:
- §9.1 does not bound the queue.
- §10.3 transitions 5 and 7 "append" unconditionally.
- No row in §9.2 or §10.3 handles a third unabsorbed key.
- §8 (spec line 685) sizes the cold record for "two queued output keys".

Braid epochs need no classical step to complete (Ct2Sampled → KeysUnsampled → DUE). So a party whose classical steps stall can reach three keys: a party in Wait that is never sent a proposal, or a party whose DATA_RK frames are dropped (dropping is allowed even under H1a's premise, and DATA_RK is recognisable by its clear type byte, threat model line 15). The model's bound is therefore not just a completeness loss. It matches a gap in the specification.

**Smallest fix (F2):** append to the README bullet: "The specification does not bound the queue either (§9.1; §10.3 transitions 5 and 7; §8 sizes the record for two keys), so behaviour on a third key is open in the specification, not only unmodelled." The controller should also record the item for the owner (see concern c).

### Minor (6)

**m1.** `model/healing_queue.pv:196-197`: the H2b sub-query 1 comment does not say "in I's view", and `results_phase1.txt` cannot say it. **Fix (F3):** add "in I's view" to the comment. The README at line 547 already says it.

**m2.** `model/README.md:643-646`: "H1a and H1b stay true under both mutations" should also cover this review's receiver-does-not-pop mutation (H1a/H1b true; only X_reach_healing detects it) and its authenticator mutation (no query changes; see m3). **Fix (F4):** one sentence: "H1a/H1b are also insensitive to a receiver that does not pop (only X_reach_healing detects it), and no query depends on the Braid authenticator."

**m3.** `model/README.md:652-657` says that in S_Q the Braid MACs "authenticate nothing" against this attacker. More generally, no query in any scenario depends on KDF_AUTH, MacHdr or MacCt. Braid objects come only from the honest table, so the table, not the MACs, supplies authenticity. The mutation `au2 = au1` changes no result. This is consistent with §10.6's no-injection premise and is not unsound. It is worth one clause in the README.

**m4.** `model/README.md:571-578`: the claim that the interleaved schedule "yields no term S_Q does not" is argued, not run, and the README says so. It holds in S_Q only because S_1 is derivable there (epoch 1 began before t), which lets the attacker reproduce honest-looking proposals with any flag. It would not carry over to a scenario in which epoch 1 began after t. The schedule cadence (b) normally produces (I absorbs K_pq(1) before epoch 2 begins, so the queue never holds two keys) is the one the model does not run.

**m5.** `model/README.md` top file table (lines 67-118) does not list `healing_queue.pv`. This is acceptable under the instruction to add only one new section (author's concern 5). Leave it for the next README edit that is allowed to touch that table.

**m6.** H2 sub-query 1 (`healing_queue.pv:191-192`) is a control of the premise only: R's queue is empty at step 2 under every queue discipline, so it cannot detect a queue error. Only sub-query 2 is a control on confirmation. The README describes both correctly, so no fix is needed. This is noted for whoever relies on "H2 false" later.

## Fidelity table

| Model element (healing_queue.pv) | Specification sentence | Departure | Effect |
|---|---|---|---|
| `qcons` list, head oldest, `qpush` at tail (64-77) | §9.1 "Both parties keep an ordered queue…" | Capacity 2; a third push fails silently | Bound. Also a gap in the specification (I2) |
| `qconfirm` (79-86) | §10.4 "confirmed for the ek sender when transition 5 passes VfyCt, and for the ek receiver when it receives A(CT2,e)" | ABS(e) route omitted (the comment's "..." elides it; README 586-588 states it) | Completeness only: ABS adds runs, and in the model the receiver ignores the confirmed flag anyway |
| `tx_pop`: absorb = 1 iff head confirmed (88-96) | §9.1 "The proposer sets it only if that key is confirmed"; cadence (b) | A proposal is always made. With an unconfirmed head it carries absorb = 0 (allowed by cadence (a)) | Superset of the specification's runs; sound |
| `rx_pop`: pops on 1, fails on empty or other a (98-106) | §9.2 Wait RX_P guards and the "any guard fails → Halted" row; §9.1 "confirmed or not" | Halt is the process stopping; nothing after it is modelled | Sound for secrecy |
| e_abs = epoch stored in the popped entry, never sent (116-123) | §9.1 ctx = u32(c+1) ‖ u64(e_abs) | None. The flag is the byte, as the §10.6 modelling note asks | Faithful |
| `step` combine (120-123) | §9.1 S_(c+1) | fp_I, fp_R, th omitted (public) | None |
| I_E1/R_E1, I_E2/R_E2 (295-404) | §10.3 transitions 1-3, 5, 6, 7, 10, 12, 13; §10.1 role alternation | Chunking abstracted; transitions 8/11 order folded into table lookups; DUE immediate | Completeness only |
| Braid objects only via `table net` (147-153) | §10.6 "injects no frame and modifies no frame between t and the completion" | No Braid injection ever, even after completion | Matches the premise; makes the MACs inert (m3) |
| Classical frames on `c` after each party completes epoch 2 (155-161) | §10.6 H1a premise (injection allowed after completion) | Injection to R begins at R's transition 5, before I's A(CT2,2) | Gives the attacker more; sound |
| S_H2 private channel `hon_H2` (162) | §10.6 H2 "no Braid epoch begun after t completing" | Honest-only classical frames | Faithful to the H2 premise |
| Frame markers (direction, epoch) (239, 245, 272, 289) | §9.2 "Frame under c" | Tags abstracted; Turn/Proposing replay rows (RX_P(c-1)) omitted | Completeness only |
| Three classical steps (229-293) | §9.1 turn rule | Bounded at epoch 3 | Bound. It can hide absorption at epoch ≥ 4 (concern b) |
| Reveal in phase 1 (406-447) | §10.6 "full state of both parties once, at time t" | S_Q2b epoch 1 before t is summarised as k1pre | Gives the attacker at least as much; sound |
| Schedule: both Braid epochs before the first proposal | (no sentence; a schedule choice) | Interleaved schedule argued, not run (m4) | Unchecked completeness |
| Agreement / halting | §9.1 "names the same key on both sides" | Not queried | Desynchronisation is reachable (I1) |

Is it really a queue? Yes. In S_Q both entries are live at I's and R's first pop. The honest X_reach run requires FIFO order. The author's stack mutation flips H2b-1 and the reachability check. My receiver-no-pop mutation flips all three reachability sub-queries. The desync probe shows the attacker exercising the order through forged flags.

## What each query establishes (ProVerif "true" means not derivable in this model)

- **H1a-1 / H1b-1 (true):** in S_Q, take the attacker who:
  - holds both full states at t, including dk1, so K_pq(1) and the epoch-1 and epoch-2 authenticators are derivable;
  - holds every X25519 secret;
  - cannot inject Braid objects at all;
  - may inject any classical proposal (any X, any flag) once the receiving party has completed epoch 2.

  Against this attacker, the first i2r (resp. r2i) entry of any classical epoch ≤ 3 whose step popped K_pq(2) in that party's view is not derivable.
- **H1a-2 / H1b-2 (true):** the same for epoch 3 when K_pq(2) was popped at step 1 or 2 in that view. This is at most one "later" epoch.
- **H2-1 / H2-2 (false):** in S_H2 (honest classical frames only; dk1 revealed; epoch 2 stopped after transition 7), the attacker derives the epoch-2 and epoch-3 i2r entries. The cause is that K_pq(1) is derivable from dk1 and nothing secret is absorbed later. H2-2 also depends on the proposer refusing the unconfirmed K_pq(2) (author's mutation).
- **H2b-1 (false):** in S_Q, in I's view, the entry of the epoch that absorbed K_pq(1) is derivable, because dk1 is revealed. With LIFO order it would be true.
- **H2b-2 (false):** in S_Q2b, the entry of the epoch that absorbed K_pq(2) is derivable, because dk2 is revealed (epoch 2 began before t).
- **X_reach_healing 1-3 (false = reachable):** in each scenario some run reaches both parties' step 3 with the same epoch-3 i2r entry: having popped K_pq(2) at step 2 (S_Q, S_Q2b), or nothing at step 2 (S_H2). This makes the H1a/H1b secrets' emission points reachable, so their "true" is not vacuous.

These match the README's Queries section (lines 527-561) and the query IDs and counts in `expected_phase1.json`. One addition: H1a's "in either party's view" is vacuous in a view that never pops K_pq(2), which forged flags can cause (I1).

## Concerns

**(a) H2b-1 in I's view only.** What is given up is a check that R's view of the K_pq(1)-absorbing epoch is also derivable. Nothing a claim rests on is lost. The R-side value is derivable in the honest run as well (R pops K_pq(1) on I's honest absorb = 1), so this is a ProVerif trace-reconstruction artefact: it reconstructs from one chosen derivation, here an injected one, and fails. The README statement (lines 600-604) is accurate. A reader of `results_phase1.txt` alone would not know about the restriction, because the file cannot carry it. F3 puts it in the query comment. Acceptable.

**(b) H1a/H1b follow the popping epoch, bounded at classical epoch 3.** This is the right reading of §10.6 ("every classical epoch whose step absorbed K_pq(e)"). But it bounds both the absorbing epoch and "every later epoch" at 3. Runs where absorption happens at epoch ≥ 4 (in R's view, after forged absorb = 0 at steps 1 and 3) are unchecked, and an absorption at epoch 3 has no later epoch checked. So it is a bound-weakening of §10.6's unbounded "every later epoch". It could in principle hide an attack, though I see no mechanism for one. It is stated at README 580-583. I1 adds what the bound hides: the trace in which R does not absorb at all within the bound.

**(c) The finding: specification judgement.**

Trace in protocol terms (steps 1-3 checked by ProVerif, desync.pv; steps 4-5 derived by hand, not model-checked):

1. **Capture.** At t the attacker copies both states while Braid epoch 1 is in progress (dk1 in I's state). From the state it computes K_pq(1) (from the public CT1(1) and CT2(1)), the authenticator after epoch 1, S_0's chains and RK_0.
2. **Epoch 2.** Epoch 2 begins after t and completes with no injection (the §10.6 H1a premise holds). Both queues are [K_pq(1) confirmed, K_pq(2) confirmed].
3. **Forged flags.** I proposes epoch 1 with absorb = 1 and pops K_pq(1). The attacker drops it and, under epoch 0 (its chains are known), sends R a forged DATA_RK with its own X and absorb = 0 (§9.2 Wait RX_P row: guards pass). R computes an S_1 without any Braid key, which is known to the attacker, and R's queue still holds K_pq(1). R proposes epoch 2 with absorb = 1 and pops K_pq(1) (oldest). The attacker relays a proposal to I, which I accepts under its own S_1 (known: K_pq(1) is known) with absorb = 1: I pops K_pq(2). The attacker then sends R a forged epoch-2 proposal with absorb = 0. Result: I is healed in its own view. R is not, and has no secret key in its chain. Both queues now name different "oldest" keys, which contradicts §9.1's Decision ("names the same key on both sides"). That Decision assumes no injection after t, which H1a's premise does not ensure after completion.
4. **No row catches the divergence** (hand-derived). The two parties' RK chains now differ permanently, because every later step includes RK_c and a different e_abs. Their frames fail tag lookup at each other (§7.4 step 3, M-03 "reject, silent"). No §9.2 or §10.3 row reaches Halted, so neither user is told to re-pair. The attacker can keep relaying, man-in-the-middle, for as long as it can compute R's secrets. That is until R pops K_pq(2) as proposer, and R reaches Turn only when the attacker delivers it a proposal. If the attacker stops, the session is silently dead.
5. **The same capture also defeats the threat model's detection claim** (hand-derived). The state copy always gives the attacker the authenticator for the first epoch begun after t, because the in-progress epoch's dk or encapsulation secret, or its emitted key, is in the state. So the attacker can also run the healing epoch itself man-in-the-middle with valid MacHdr and MacCt. Honest duplicates fall into "Other → Drop" rows. No MAC failure is guaranteed.

Classification:
- **Secrecy of absorbed epochs:** (i), conceded and consistent. §10.6 H1a speaks only of epochs "whose step absorbed K_pq(e)". threat_model.md:47 makes "no claim that healing works against an attacker who injects frames during the healing epoch". The model's secrecy result stands.
- **Desynchronisation / non-healing after completion:** not a modelling artefact (ProVerif trace above). §10.6 H1a's literal statement survives. But threat_model.md:16 ("after a Braid epoch … completes without the attacker injecting … messages in the classical epoch whose step absorbs that epoch's key … are secret again") is only literally true, because an active attacker after completion can keep a party from ever absorbing. And threat_model.md:54 ("can stop healing by injecting frames; the honest party then sees a Braid MAC failure and the session halts, which is detection") does not hold: neither forged classical flags (steps 3-4) nor a man-in-the-middle Braid epoch (step 5) need cause a MAC failure or a halt.
- **Unbounded queue:** (iii), a gap in the specification as written (I2): no bound, no row for a third key, and the §8 record sized for two. It is reachable without a state copy, by dropping DATA_RK frames while CHUNK/ACK pass (hand-derived).

**Recommendation to the controller: yes, record for the owner** (no protocol change is proposed here; wording and one open item). Suggested wording:

> "Task 7 review (2026-11-18): (1) threat_model.md line 54's 'the honest party then sees a Braid MAC failure and the session halts, which is detection' does not hold against an attacker with a full state copy: it can compute the authenticator of the next Braid epoch and forge classical absorb flags under compromised epochs, desynchronising the absorb queues with no MAC failure and no Halted transition (ProVerif trace in healing_queue.pv probe; the silent-dead-session consequence is hand-derived). Healing also requires that the absorbing proposal reach the peer unmodified, not only that the Braid epoch complete without injection; threat_model.md line 16 should say so. (2) §9.1/§10.3 do not bound the absorb queue or define what happens when a Braid key is appended while two are unabsorbed; §8 sizes the cold record for two. Braid epochs can complete while classical steps are stalled (e.g. DATA_RK frames dropped), so a third key is reachable. Owner to decide: bound plus a defined action (halt, or stop DUE while two keys are unabsorbed), or a wording change."

## Reproduction and mutations

Setup: `cp -r model scripts Makefile` to scratch; ProVerif 2.05 at `~/.opam/default/bin/proverif`. The machine was loaded: six ProVerif jobs in parallel plus other sessions, so the times are wall time under load.

| Run | Command | Wall time | Result |
|---|---|---:|---|
| Baseline | `/usr/bin/time -p proverif model/healing_queue.pv > base.log` | 545.8 s, exit 0 | H1a t,t; H1b t,t; H2 f,f; H2b f,f; X_reach f,f,f. No warning. |
| Checker | `python3.11 -I mklog.py …` (adds the `== MODEL/QUERY/SECONDS` headers check_model.py writes), then `python3.11 -I scripts/check_model.py check model/expected_phase1.json base.run.log` | — | "every query matches", exit 0. Same verdicts as the committed `results_phase1.txt` |
| leak2: `out(c, k2)` after R's transition 5 (line 354) | as baseline on `mut/leak2.pv` | 835.1 s | **H1a f,f; H1b f,f**; others unchanged. H1a/H1b depend on K_pq(2)'s secrecy: not vacuous |
| nokey: step drops the braid component (line 122) | `mut/nokey.pv` | 632.2 s | **H1a f,f; H1b f,f**; others unchanged |
| rxnopop: receiver does not pop on a = 1 (line 106) | `mut/rxnopop.pv` | 747.8 s | H1a/H1b **true**; H2, H2b false; **X_reach t,t,t**. Only the reachability check detects a one-sided pop (m2) |
| noauth: `au2 = au1` in I_E2 and R_E2 (312, 352) | `mut/noauth.pv` | 555.4 s | **No query changes.** The Braid authenticator is inert in this model (m3) |
| desync probe: queries replaced by `event(ReachR(S_Q,E1,y))` and `event(ReachI(S_Q,E2,x)) && event(ReachR(S_Q,E1,y))` | `mut/desync.pv` | 2243.7 s | **Both false, traces found**: forged absorb = 0 to R at steps 1 and 3 (I1, concern c) |

The mutation files and logs are in `…/scratchpad/review-task7/mut/`.

## Mechanics

- `expected_phase1.json` has the `{"expect", "count"}` format that `load_expected` requires. Counts are 2/2/2/2/3 against 11 `QUERY` comments. Strict comparison passed on my log.
- `results_phase1.txt` matches the run's verdicts. Its 454.2 s is the author's run under load; mine was 545.8 s under heavier load.
- Makefile: `model-phase1` is a separate target with `.PHONY` on its own line, and line 1 is untouched. `MODELS`, `model` and `verify` are unchanged. It uses the same `--timeout-s` mechanism and 10,800 s budget as `model-roles`.
- Diff stat: only Makefile, model/README.md (an appended section), and three new files changed. No protected file, existing model, `expected.json` or `results.txt` changed.

## README section (lines 463-666)

No sentence calls anything secure or proven. Line 664 explicitly disclaims security. Result statements are bounded by the scenarios (S_Q, S_H2, S_Q2b), by "up to epoch 3" and by "in I's view". The only sentences that imply more than is established are:
- line 559-561: "the two queues name the same key": true of the honest run only. Acceptable, since it says "in the honest run".
- the agreement bullet (660-663), which understates what is now shown (I1, F1).

Apply F1 to F4. No re-run is needed: none of them changes the model's semantics. F3 is a comment, and the checker reads only `QUERY` lines.

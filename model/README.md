# Cairn symbolic model (ProVerif)

A ProVerif model of the security claims of the wire specification
`docs/spec/cairn-wire-v0.3.md`: pairing (§4, §6), the message layer (§7) and
healing (§9 classical ratchet, §10 ML-KEM Braid). Run it with `make model`.

## Specification revision

The model was written against revision 2 of the specification (SHA-256
`43cc01056ddf23110707d8dbf61217871bb83df7f0fe9c77a23ba4eb57cafcb1`) and then
checked against the frozen revision 4 (commit `000dcf2`, SHA-256
`362afc08a2de94d3c55cb86d732a2ef455cef91d84625e50a66521c5de615ceb`). The
statements of P1 to P3 (§6.6), M1 and M2 (§7.7) and H1a, H1b, H2 and H2b
(§10.6) are the same in both revisions.

Where revision 3 changed the steps, the model follows revision 3 and 4, not
revision 2:

- `pairing_lib.pvl`: the responder records its Pending session (event `RPending`)
  **before** it sends flight 4 (§6.4, revision 3). In revision 2's order
  flight 4 went out first, so a run in which R stops between sending flight 4
  and saving would give a Done of I with no Pending save of R, against P3's
  first half. The model was not run in revision 2's order.
- `pairing_lib.pvl`: the SAS transcript hash uses the label `cairn/v1/pair/th12`
  (constant `L_th12`), revision 3's name.
- `pairing_lib.pvl`: the hello frame is under the resync entry of block 1
  (`BLOCK1` in `hello_key`), as revision 3 names it.
- `messages.pv` and `healing.pv`: no step of these files changed between
  revisions 2 and 4.

No step of the model follows revision 2's order where revision 4 differs.
Revision 4 changed §6.4's handling of an unconfirmed Pending session (the user
is asked instead of automatic deletion); the model never deletes a Pending
session, so the change does not touch it.

## Installing ProVerif

ProVerif 2.05, installed through opam:

```
brew install opam
opam init
opam install proverif
eval $(opam env)
proverif --help    # first line: "Proverif 2.05"
```

`make model` runs `proverif` from the path; give another binary with
`make model PROVERIF=/path/to/proverif`. If ProVerif is missing, the target
stops with a one-line message.

## Files and what `make model` does

| File | Covers | Queries |
|---|---|---|
| `pairing_lib.pvl` | §4, §6.1 to §6.5: primitives, roles I and R, scenario process | none (library) |
| `pairing_p1.pv` | scenario S_P1 | P1, X_reach_pairing |
| `pairing_p2a.pv` | scenario S_P2a | P2a, X_reach_pairing |
| `pairing_p2b.pv` | scenario S_P2b | P2b, X_reach_pairing |
| `pairing_p2c.pv` | scenario S_P2c | P2c, X_reach_pairing |
| `pairing_p3_optical.pv` | scenario S_H, optical mode | P3, X_reach_pairing |
| `pairing_p3_sas.pv` | scenario S_H, sas mode | P3, X_reach_pairing |
| `messages.pv` | §7.1 to §7.5, §7.7, §9.1 epoch 0 | M1, M2, X_M1_lazy, X_reach_messages |
| `healing.pv` | §9.1, §9.2, §10.1 to §10.6 | H1a, H1b, H2, H2b, X_reach_healing |
| `expected.json` | the expected result of every query ID | |

Pairing is split into one file per scenario that share `pairing_lib.pvl`.
A single file with all five scenarios was stopped unfinished after 400
seconds; split, no run takes more than about 4 minutes (table below). A
model file names its library on a line `(* LIB pairing_lib.pvl *)`, and the
checker passes it to ProVerif as `-lib`. Query IDs that span files (P3, X_reach_pairing) match only if every
sub-query in every file gives the expected result.

`scripts/check_model.py run` runs ProVerif on each file in turn, writes the
run log to `target/model/run.log`, and compares every result with
`expected.json`. Each query in a model is preceded by a comment
`(* QUERY <ID> *)` and a one-line plain statement; an ID that labels several
sub-queries matches only if all of them give the expected result.
"cannot be proved" never matches, whatever is expected. All queries of a file
are in one `query` declaration, so ProVerif saturates once per file.

Query IDs are those of the specification (§6.6, §7.7, §10.6, §14). The IDs
starting with `X_` are model sanity checks added here, not specification
queries:

- `X_reach_pairing`, `X_reach_messages`, `X_reach_healing` are reachability
  checks, expected **false** (`not event(...)` is false means the event is
  reachable). They show that the honest runs the secrecy and agreement
  queries talk about actually happen, so that a "true" is not vacuous.
- `X_M1_lazy` is a control for M1: the same reveal plus the block key of the
  target's block, which a careless implementation would still hold. It must
  be false (the attacker derives the entry), showing that M1's reveal is
  strong enough to matter.

H2 and H2b are the specification's own controls; both must be false.

## Results of the last run

`make model` on 2026-11-17 (ProVerif 2.05, one core of an 8-core Mac),
exit 0, 638 s in all. Times are the checker's per-file wall clock.

| File | Time | Results |
|---|---:|---|
| `pairing_p1.pv` | 4.8 s | P1 true (2 of 2); X_reach_pairing false (2 of 2) |
| `pairing_p2a.pv` | 157.3 s | P2a true (2 of 2); X_reach_pairing false (2 of 2) |
| `pairing_p2b.pv` | 76.5 s | P2b true (2 of 2); X_reach_pairing false (2 of 2) |
| `pairing_p2c.pv` | 9.3 s | P2c true; X_reach_pairing false |
| `pairing_p3_optical.pv` | 210.2 s | P3 true (2 of 2); X_reach_pairing false |
| `pairing_p3_sas.pv` | 179.5 s | P3 true (2 of 2); X_reach_pairing false |
| `messages.pv` | 0.2 s | M1 true; M2 true; X_M1_lazy false; X_reach_messages false (2 of 2) |
| `healing.pv` | 0.2 s | H1a true (2 of 2); H1b true (2 of 2); H2 false; H2b false; X_reach_healing false (4 of 4) |

ProVerif prints a "Termination warning: Selecting an hypothesis matching
the conclusion" for `pairing_p2a.pv` and both P3 files (it is advice in case
saturation does not stop; it did stop), and "identifier sid rebound" for
`messages.pv` (a shadowed name, harmless). No other warning.

## Modelling conventions

- **Secrecy of a key** `k` is written with a ghost output
  `out(c, senc(k, SEC))` and the query `attacker(SEC)`: SEC is derivable
  exactly when k is.
- **Algorithm break.** Every KEM family has a sound form, where decapsulation
  is a destructor that needs the secret key, and a broken form, a public
  function `brk_*(ct, pk)` that returns the shared secret of any ciphertext:
  "the attacker is handed that primitive's secrets". Each scenario of
  `pairing_lib.pvl` fixes which families are broken:

  | Scenario | Sound | Broken | os | Queries |
  |---|---|---|---|---|
  | S_P1 | none | X25519, ML-KEM, FrodoKEM | secret | P1 |
  | S_P2a | X25519 | ML-KEM, FrodoKEM | given to the attacker | P2a |
  | S_P2b | ML-KEM | X25519, FrodoKEM | given to the attacker | P2b |
  | S_P2c | FrodoKEM | X25519, ML-KEM | given to the attacker | P2c |
  | S_H | X25519 | ML-KEM, FrodoKEM | secret (optical) | P3 |

  Each scenario runs in its own file with its own two honest devices. P3 is
  shown in S_H, against an attacker who also holds every ML-KEM and FrodoKEM
  secret: a stronger attacker than §6.6's "all roles honest". The broken form
  gives the attacker every value the sound form gives and more, so the
  result is meant to cover the honest case; a variant with every family
  sound was tried and did not finish in 5 minutes, so that is an argument,
  not a run.
- **X-Wing** is modelled internally (§6.6 note on P2a and P2b): a key pair is
  an ML-KEM-768 secret and an X25519 secret, and the combiner `xw_comb`
  hashes ss_M, ss_X, ct_X and pk_X.
- **X25519 as a KEM.** X25519 appears only inside X-Wing and in the ratchet
  step. In `pairing_lib.pvl` it is the DH-as-KEM abstraction: the shared
  value `dh_ss(pk_X, e)` is computable from (pk_X, e) or, through the
  destructor `dh_dec`, from (x, exp(g, e)). With the commutation equation
  `exp(exp(g,x),y) = exp(exp(g,y),x)` the pairing model did not finish in
  5 minutes. Stated weakening: a received point that is not of the form
  exp(g, e) makes decapsulation fail (the run ends), where X25519 would
  return a value, so attacks that rely on sending such a point are not
  covered. `healing.pv` keeps the equation, since every X25519 secret is
  given to the attacker there anyway.
- **RK0's Combine inputs.** §4.2 feeds each component's ciphertext and public
  key into Combine. `pairing_lib.pvl` omits them: th already hashes all of them
  (flights 1 and 2 and ct_s_R) and they are public, so dropping them changes
  neither who can compute RK0 nor which runs agree on it.
- **Selection hints.** `pairing_lib.pvl` declares
  `nounif x: bitstring; attacker(mlkem_pk(x))` and the same for `frodo_pk`.
  These change only the order in which ProVerif resolves clauses; they never
  add or remove an attack, and a "true" stays sound. Without them P2b did not
  finish in 5 minutes.
- **No axioms, no restrictions, no lemmas** are used in any file.

## Abstractions and bounds

These are stated weakenings. Each one narrows what a "true" means.

### Network and devices

- The network (pairing link and every carrier) is the attacker: it reads,
  drops, delays, reorders, replays and injects any frame it can build.
- Erasure coding, chunking and reassembly (§10.5, §11) are abstracted away:
  an object is one message.
- The controller link (§6.1) and the phones are outside the attacker's reach,
  as §6.6 says. The optical secret `os` is a fresh name per in-person attempt,
  carried to both devices over that private link; in the P2 scenarios it is
  then handed to the attacker.
- **sas mode.** The commit-then-reveal is modelled as §6.3 writes it (the
  commitment in flight 1, the opening in flight 3). The users' comparison is
  an authentic, non-confidential out-of-band channel: in each attempt, each
  device shows `(th12, n_I, n_R)` (it is also sent to the attacker) and
  continues only if the other device of the same attempt showed the same
  triple (a table keyed by the attempt). In an attempt with an attacker
  device, the attacker is the other user and approves any triple.
  The 1-in-a-million (20-bit) guessing bound of §6.3 cannot be expressed in a
  symbolic model and is not shown.
- Certificates (§5) are abstracted: a device certificate is its X-Wing key,
  the attacker may present any key it likes, and the phone's expiry verdict
  (PEER_OK) is always accept. The two honest devices of a scenario know each
  other's key, and agreement is claimed only for runs with that key.
- Every attempt draws its randomness when it starts (`new` moved to the top
  of each role). A fresh value drawn earlier is the same fresh value.

### Pairing (`pairing_lib.pvl` and the `pairing_*.pv` files)

- Unbounded sessions: unboundedly many in-person attempts between the two
  honest devices of each scenario.
- P3 in optical mode (`pairing_p3_optical.pv`) also has unboundedly many
  optical attempts of each honest device with an attacker device, for which
  the attacker knows `os`.
- P3 in sas mode (`pairing_p3_sas.pv`) has honest sas attempts only, **without
  attempts against attacker devices**: with them, saturation did not finish
  in 5 minutes. This is a bound on the sas result: it does not cover an
  attacker who also runs sas pairings with the same two devices under its own
  identity. Attempts of the honest devices with an attacker device are
  covered in optical mode.
- P1 and the P2 queries are checked in optical mode only, and without
  attempts against attacker devices. sas mode differs only in the os
  component, which P2 already gives to the attacker, and in the SAS
  comparison, which is authentication, not key secrecy. Attempts against an
  attacker device give the attacker keys of those attempts only; they are
  covered for P3 in S_H.
- P2c is **matched-session** secrecy: the RK0 that an honest I and an honest
  R both derived in the same attempt is secret. With both halves of X-Wing
  and ML-KEM-1024 broken and `os` known, an active attacker can play R
  towards I in optical mode (nothing in the flights authenticates R once
  every KEM but FrodoKEM is broken; FrodoKEM is ephemeral), so unilateral
  secrecy of I's RK0 is false in that scenario and is not what P2c means.
  P1, P2a and P2b are shown unilaterally: each party's RK0 is secret.
- P3's promotion is "the first frame from I that R accepts" (the hello
  under `hello_key(RK0)`), not the whole §7 receive path.
- The flight-4-loss run (I Failed, R Pending, never promoted) is in the
  model: R records Pending and may never be promoted, and P3 holds with no
  Done of I matching that run. The model's R sends nothing under a Pending
  session, so "R must never send under it" holds by construction; it is not
  checked as a separate query.
- §6.4 timeouts, the CANCEL and failure branches, and the controller message
  formats are not modelled: a failed check simply ends the role.

### Message layer (`messages.pv`)

- One classical epoch (c = 0) from an S_0 that pairing left secret and shared
  by exactly I and R (P1 to P3).
- Bounded unrolling: 3 blocks (j = 0, 1, 2) of each chain and 2 entries
  (i = 0, 1) of each block, so 6 frames per direction; unboundedly many
  sessions.
- Each receiving position runs once and every position is recognisable at
  once: a superset of the §7.5 window, so loss and reordering are attacker
  moves.
- M1's reveal is one worst-case state per session, given in phase 1 after
  the target frame was sent and accepted: every entry except the target, the
  block keys of every later block, RK_0, both resync keys (the stated §7.7
  exception) and the whole other chain. M1 is checked for targets
  (j, i) = (0,0), (0,1), (1,0), (1,1), (2,0) in i2r and (1,1) in r2i.
- M2 abstracts tag collisions between different entries (tags are a one-way
  function of distinct entries) and the commit ordering of §7.6 and §8 under
  power loss; "at most once" is injectivity of `Delivered` over `Sent`.
- Resync (§7.6) and its liveness claims are not modelled.

### Healing (`healing.pv`)

- One session per scenario (H1, H2, H2b), from a pairing root that is secret
  before t.
- The reveal at time t is one full state of each party (§7.7 list), in
  phase 1. From t the attacker holds every X25519 secret (each new ratchet
  secret is output) and is **passive**: frames go through a table, so it may
  drop, delay, reorder and replay, but never inject or modify, as §10.6
  conditions H1a and H1b. Injection after the epoch completed is not
  modelled.
- One schedule: I is the ek sender of Braid epoch 1, the epoch completes, I
  proposes classical epoch 1 with absorb = 1 (cadence (b)), and R proposes
  epoch 2 with absorb = 0. The schedule where R is the ek sender, and later
  Braid epochs, are not modelled; by the symmetry of §10 they would be the
  mirror image.
- The §9.1 absorb flag is modelled as the one-byte flag in DATA_RK, and the
  absorb queue as holding the one key K_pq(1); `e_abs` appears in the step's
  ctx exactly as §9.1 writes it, read from the queue head, not as a free
  epoch number.
- Secrecy is checked for the first message entry of each chain of epochs 1
  and 2 (H1a: i2r, H1b: r2i); every other entry of those chains is a hash of
  the same chain key.

## What this model does not show

- Anything about real cryptography: primitives are perfect (hashes have no
  collisions and no inverse, AEAD and MAC cannot be forged, KEMs are either
  perfect or fully broken). No computational bound is shown.
- The 20-bit SAS guessing bound and grinding resistance (§6.3).
- Liveness (§7.6), timeouts, resynchronisation and any availability claim.
- Erasure from storage, power-loss commit ordering, flash remanence (§8,
  R10): the model's "erased" means "not in the revealed state".
- Side channels, timing, implementation bugs, the encodings of §2, §3 and
  §5, and the chunk layer (§11).
- Certificates, revocation and the identity layer (§5), and the controller
  link's own security, which is a precondition.
- Healing under an active attacker after t, healing schedules other than
  the one above, and more than one Braid epoch.
- Messages beyond 3 blocks of 2 entries per direction, and classical epochs
  other than 0 in `messages.pv`.

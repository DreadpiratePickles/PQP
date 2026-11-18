# Symbolic model findings (Task 3)

Findings of the ProVerif model in `model/` against the wire specification
`docs/spec/cairn-wire-v0.3.md`. A finding is a property statement of the
specification that the model shows false as written.

## F1. P2c as stated in revision 4 is false (corrected in revision 5)

**Statement, revision 4 (commit 000dcf2, SHA-256 362afc08…), §6.6:**
"P2c. RK0 is secret when the attacker holds `os` and every key-exchange
secret except the FrodoKEM-1344 secret."

**Result.** False for each party's own RK0. The model's control
`X_P2c_plain` (file `model/pairing_p2c.pv`) queries exactly that
statement, per party, and ProVerif finds an attack for both: I's RK0 with its
intended peer R, and R's RK0 with its intended peer I. It is kept in every run
as a recorded control, expected false.

**Counterexample, at design level (I's side; R's is the mirror image).**
- What the attacker holds: `os` of the attempt; every X25519 secret and
  every ML-KEM secret, so both halves of every X-Wing key, including R's
  static X-Wing key and every ephemeral one; the ML-KEM-1024 secrets. It
  does not hold FrodoKEM secrets. It controls the pairing link.
- The honest I starts an optical pairing with R. The attacker stops I's
  flight 1 from reaching R and answers I itself, playing R's device:
  - it sends flight 2 with R's certificate key pk_R;
  - it builds ct_s_I, ct_ee and ct_1024 itself, so it knows their shared
    secrets;
  - it encapsulates to I's ephemeral FrodoKEM key epk_fr itself, so it knows
    ss_fr.
- I encapsulates ct_s_R to pk_R. The attacker decapsulates it with R's
  static X-Wing secret, which it holds. It then knows every component of
  RK0 (os, ss_s_R, ss_s_I, ss_ee, ss_1024, ss_fr) and th, so it computes I's
  RK0. It also computes conf_R, so I reaches Done believing it paired with R.
- **Why FrodoKEM does not stop it.** FrodoKEM-1344 is used only as an
  ephemeral KEM (I's fresh key, R's encapsulation). Nobody's identity is
  bound to a FrodoKEM key, so whoever answers I can encapsulate to it and
  know the secret. FrodoKEM authenticates neither side; it protects only a
  pairing that the attacker recorded but did not take part in.

**What holds.** In the same scenario, secrecy of an RK0 that the honest I
and the honest R derived together (matched session) is true. That is query
P2c in the model.

**Status.** Corrected by revision 5 of the specification (commit 69c80d4,
SHA-256 7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9).
§6.6 P2c now states secrecy only for an RK0 that the honest I and the honest
R derived together, and says that an attacker active during the pairing who
holds these secrets can impersonate either device. The model's P2c matches
the revision 5 wording. Making authentication rest on a second lattice family
(for example a static FrodoKEM key in the certificate) is a design change
left to the owner (revision 5, "Changes in revision 5").

**How it was found.** During Task 3, the model's P2c was first written as
matched-session secrecy, because the per-party form was false. The Task 3
review asked for this record and for the control.

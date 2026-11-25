# The four open questions

Restated from the repository README on 2026-11-24, with the pointers a
reviewer needs. These are the focus of the gate G3 review; answers about
the code rather than the design are welcome but secondary.

1. **The chunked Braid.** Does carrying the Braid in chunks, each inside
   its own authenticated frame, keep the properties the Braid text argues
   for? ([§10](../../docs/spec/cairn-wire-v0.3.md#10-ml-kem-braid),
   [§11](../../docs/spec/cairn-wire-v0.3.md#11-chunk-header))

2. **The absorb flag.** A holder of a full state copy can forge the
   one-byte absorb flag and leave the two absorb queues naming different
   keys, with no MAC failure and no halt (threat model, residual risk
   4). Is stating that limit enough, or does the proposal have to name
   the Braid epoch?

3. **The resync rules.** One reviewer found a path in which the literal
   text of §7.6 permits a resync entry to be used twice. The rebuild
   follows the ruling recorded in `revision7_rulings.md`; is the ruling
   right, and should the spec text change to match it?

4. **SAS pairing.** The short-authentication-string pairing mode rests
   on an argument in §6.3 that the model does not prove
   ([§6.3](../../docs/spec/cairn-wire-v0.3.md#63-sas-verification)).

import pathlib, sys
p = pathlib.Path(sys.argv[1]); t = p.read_text()
pairs = [
 ("**Key hygiene.** No function that is `pub` returns key bytes; keys are reachable only as `SecretBytes` or inside an `Entry`.",
  "**Key hygiene.** In the M2 modules (`chain.rs`, `chain/recv.rs`, `skipped.rs`, `frame.rs`, `codec.rs`, `combine.rs`, `session.rs`, `session/receive.rs`) no `pub` function returns key bytes; a key is reachable only as `SecretBytes` or inside an `Entry`, and `SendChain::holds_block_key` compares in constant time."),
 ("**Fast link (§12).** `fast_link_record`", "**Fast link (§12), `fastlink.rs`.** `fast_link_record`"),
 ("**Windows (§7.5).** The receive chain", "**Windows (§7.5), `chain/recv.rs` and `skipped.rs`.** The receive chain"),
]
for a, b in pairs:
    assert t.count(a) == 1, a
    t = t.replace(a, b)
p.write_text(t)

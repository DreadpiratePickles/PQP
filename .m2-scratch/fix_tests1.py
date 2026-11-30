import pathlib, sys
root = pathlib.Path(sys.argv[1])
def patch(name, pairs):
    path = root / name
    text = path.read_text()
    for old, new in pairs:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: expected one match for: {old[:70]!r}")
        text = text.replace(old, new)
    path.write_text(text)
patch("m2_support/mod.rs", [
    ("""/// A fresh hot record rewritten so that the sending chain has used every
/// entry of `block` and holds `lease`.
pub fn hot_with_spent_block(store: &St, block: u32, lease: u32) -> Vec<u8> {
    let mut record = hot(store);
""", """/// A fresh hot record rewritten so that the sending chain has used every
/// entry of `block` and holds `lease`.
pub fn hot_with_spent_block(fresh: &[u8], block: u32, lease: u32) -> Vec<u8> {
    let mut record = fresh.to_vec();
"""),
])
patch("m2_send_and_state.rs", [
    ("""    drop(i);
    let record = hot_with_spent_block(&si, 238, 239);
    put_hot(&mut si, &record);""", """    drop(i);
    let fresh = hot(&si);
    let record = hot_with_spent_block(&fresh, 238, 239);
    put_hot(&mut si, &record);"""),
    ("""    let record = hot_with_spent_block(&si, 239, 240);""", """    let record = hot_with_spent_block(&fresh, 239, 240);"""),
    ("""    let record = hot_with_spent_block(&si, BLOCK_LIMIT - 1, BLOCK_LIMIT);""", """    let record = hot_with_spent_block(&hot(&si), BLOCK_LIMIT - 1, BLOCK_LIMIT);"""),
    ("""        for (_, reference) in parts.recv.tags() {
            let _ = parts.recv.take(reference, &mut parts.skipped);
        }
""", """        // One entry of block b, then one of the look-ahead (which moves b).
        let held = parts.recv.tags();
        for (_, reference) in held.first().into_iter().chain(held.last()) {
            let _ = parts.recv.take(*reference, &mut parts.skipped);
        }
"""),
])

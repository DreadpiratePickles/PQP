"""Mutation run for milestone M2. Each mutation is applied alone, the tests are
run, and the files are restored from git. Line numbers are those of the
commit this script was written against; every edit checks its old text first.

Usage: python3.11 .m2-scratch/mutate.py <worktree root> [ids...]
"""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(sys.argv[1]).resolve()
SRC = "crates/cairn-core/src/"
BASELINE = {
    "e14_resync_entry_is_not_used_for_two_plaintexts",
    "e16_eviction_is_oldest_first_when_the_newcomer_is_oldest",
}
M08 = "self.commit::<M, E>(store, None, FailureId::M08)?;"
M09 = "self.commit::<M, E>(store, None, FailureId::M09)?;"

# id, description, [(file, line, old, new)]
MUTATIONS = [
    ("1", "receive entry of block b not erased when used",
     [("chain/recv.rs", 164, "erase_slot(&mut self.stored, &mut self.stored_index, reference.index)",
       "self.peek(reference).map(Entry::duplicate).ok_or(CoreError::Reject(FailureId::M03))")]),
    ("2", "sender does not erase the entry it used (reuses it)",
     [("chain.rs", 229, "entry.wipe();", ""), ("chain.rs", 230, "remove_wiped(&mut self.entries, 0);", "")]),
    ("3", "send: result of the post-seal commit ignored (release before commit)",
     [("session.rs", 361, M08, "let _ = self.commit::<M, E>(store, None, FailureId::M08);")]),
    ("4", "recv: result of the pre-delivery commit ignored (deliver before commit)",
     [("session/receive.rs", 113, M09, "let _ = self.commit::<M, E>(store, None, FailureId::M09);")]),
    ("5", "open: a fifth AEAD candidate is tried",
     [("frame.rs", 381, "tried == MAX_CANDIDATES", "tried == MAX_CANDIDATES + 1")]),
    ("5c", "open and session lookup: five candidates",
     [("frame.rs", 381, "tried == MAX_CANDIDATES", "tried == MAX_CANDIDATES + 1"),
      ("session/receive.rs", 165, ".take(MAX_CANDIDATES)", ".take(MAX_CANDIDATES + 1)")]),
    ("6", "skipped window keeps 65",
     [("skipped.rs", 63, ">= SKIPPED_CAP", "> SKIPPED_CAP")]),
    ("7", "chain labels swapped (entries from chain/next, next key from msg)",
     [("chain.rs", 18, "use crate::labels::{LABEL_CHAIN_NEXT, LABEL_MSG};",
       "use crate::labels::{LABEL_CHAIN_NEXT as LABEL_MSG, LABEL_MSG as LABEL_CHAIN_NEXT};")]),
    ("8", "recv: over-long frame check removed",
     [("session/receive.rs", 48, "frame.len() > self.profile.max_frame || ", "")]),
    ("9", "CHUNK minimum 38 to 1",
     [("frame.rs", 298, "bytes.len() < 38", "bytes.len() < 1")]),
    ("10", "counter limit: >= MAX_BLOCK to > MAX_BLOCK",
     [("chain.rs", 188, "block >= MAX_BLOCK", "block > MAX_BLOCK")]),
    ("11", "send: lease pre-commit removed",
     [("session.rs", 322, "self.commit::<M, E>(store, Some(block.saturating_add(1)), FailureId::M08)?;", "")]),
    ("12", "recv: M-06 drop no longer erases the entry",
     [("session/receive.rs", 100, "self.erase(held)?;", "")]),
    ("13", "skipped window evicts the highest counter",
     [("skipped.rs", 121, "item.counter < self.items", "item.counter > self.items")]),
    ("14", "type codes of DATA and DATA_RK swapped",
     [("frame.rs", 38, "0x01", "0x02"), ("frame.rs", 39, "0x02", "0x01"),
      ("frame.rs", 48, "0x01", "0x02"), ("frame.rs", 49, "0x02", "0x01")]),
    ("15", "31 entries per block",
     [("chain.rs", 25, "= 32;", "= 31;")]),
    ("16", "open: minimum frame length 21 to 5",
     [("frame.rs", 368, "frame.len() < FRAME_OVERHEAD", "frame.len() < 5")]),
    ("16b", "recv: minimum frame length 21 to 5",
     [("session/receive.rs", 48, "frame.len() < FRAME_OVERHEAD", "frame.len() < 5")]),
    ("17", "reload: lease resume removed",
     [("session.rs", 144, "while parts.send.position().1 < parts.send.send_lease() {", "while false {")]),
    ("18", "RESYNC flags check removed",
     [("frame.rs", 314, " || (bytes[16] != 0 && bytes[16] != 1)", "")]),
    ("19", "combine: suite byte left out of IKM",
     [("combine.rs", 41, "ikm.push(suite);", "let _ = suite;")]),
    ("20", "combine: empty secret accepted",
     [("combine.rs", 35, "|| components.iter().any(|component| component.ss.is_empty())", "")]),
    ("21", "MeshCore 40% allowance (22, 22) to (21, 22)",
     [("profile.rs", 36, "(22, 22)", "(21, 22)")]),
    ("22", "Reticulum largest frame 465 to 500",
     [("profile.rs", 44, "465", "500")]),
    # Mutations of the fixes made on this branch.
    ("23", "F1: skipped keys not looked up",
     [("session/receive.rs", 163, ".chain(skipped)", "")]),
    ("24", "F1: a used skipped entry is not erased",
     [("skipped.rs", 103, "self.erase_at(index);", "")]),
    ("26", "F3: send cap check removed",
     [("session.rs", 306, "if enters && !self.control.may_enter(block, false) {", "if false {")]),
    ("27", "F6: recv does not check Halted or Lost",
     [("session/receive.rs", 43, "return Err(CoreError::Halted),", "{}")]),
    ("28", "F7: M-05 does not erase the entry",
     [("session/receive.rs", 91, "self.erase(held)?;", "")]),
    ("30", "F10: decode_hot accepts trailing bytes",
     [("codec.rs", 352, "input.end()?;", "")]),
    ("30b", "F10: decode_cold accepts trailing bytes",
     [("codec.rs", 242, "input.end()?;", "")]),
    ("30c", "F10: counts are not bounded",
     [("codec.rs", 152, "if n > most {", "if false {")]),
    ("31", "F5: an entry is removed by shifting the vector (stale copy of a key)",
     [("frame.rs", 150, "items[at..].rotate_left(1);", "items.remove(at); return;")]),
    ("32", "F5: a used entry's key is not wiped where it lies",
     [("frame.rs", 124, "self.key = SecretBytes::new([0u8; 32]);", "")]),
    ("33", "F5: loaded record plaintexts are not wiped",
     [("session.rs", 141, "let (hot, cold) = (Zeroizing::new(hot), Zeroizing::new(cold));", "")]),
    ("34", "F9: Sealed reports counter 0",
     [("session.rs", 355, "counter_at(block, index)", "0")]),
    ("35", "F12: M-04 is not counted",
     [("session/receive.rs", 84, "self.count_aead_failure();", "")]),
    ("36", "F13: split_fast_link is not bounded",
     [("fastlink.rs", 42, "while frames.len() < FAST_LINK_BATCH {", "loop {")]),
    ("36b", "F13: the writer accepts an empty frame",
     [("fastlink.rs", 13, "if frame.is_empty() {", "if false {")]),
    ("37", "F14: block-key comparison looks at the last byte only",
     [("chain.rs", 84, "diff |= x ^ y;", "diff = x ^ y;")]),
    ("V14", "resync entries get four trials of their own after message entries failed",
     [("session/receive.rs", 76, " && tried < MAX_CANDIDATES", ""),
      ("session/receive.rs", 79, "MAX_CANDIDATES - tried", "MAX_CANDIDATES")]),
    ("V31", "Skipped::make_room never copies out (a reallocation frees live keys)",
     [("skipped.rs", 77, "if self.items.len() < self.items.capacity() {", "if true {")]),
    ("V36", "decode_hot: index + n == 32 weakened to <=",
     [("codec.rs", 316, "+ n == per_block", "+ n <= per_block")]),
    ("38", "F15: jump limit back to 255",
     [("chain.rs", 32, "= 256;", "= 255;")]),
]

CORE = ["cargo", "test", "-p", "cairn-core", "--locked", "--offline", "--no-fail-fast"]
CONF = ["cargo", "test", "--manifest-path", "conformance/Cargo.toml", "--locked", "--offline",
        "--no-fail-fast", "--test", "m2", "--test", "m2_constants", "--test", "m2_heap_scan"]


def run(command):
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    text = done.stdout + done.stderr
    failed = set(re.findall(r"^test (\S+) \.\.\. FAILED", text, flags=re.M))
    built = "could not compile" not in text
    return built, failed - BASELINE


def apply(edits):
    touched = set()
    for name, line, old, new in edits:
        path = ROOT / SRC / name
        lines = path.read_text().split("\n")
        if old not in lines[line - 1]:
            raise SystemExit(f"{name}:{line}: {old!r} is not on that line: {lines[line - 1]!r}")
        lines[line - 1] = lines[line - 1].replace(old, new, 1)
        path.write_text("\n".join(lines))
        touched.add(SRC + name)
    return sorted(touched)


def main():
    wanted = set(sys.argv[2:])
    dirty = subprocess.run(["git", "status", "--porcelain", "--", "crates", "conformance"],
                           cwd=ROOT, capture_output=True, text=True).stdout.strip()
    if dirty:
        raise SystemExit("tree is not clean:\n" + dirty)
    out = ROOT / ".m2-scratch" / "mutation_results.tsv"
    with out.open("a") as log:
        for ident, what, edits in MUTATIONS:
            if wanted and ident not in wanted:
                continue
            touched = apply(edits)
            try:
                built, core = run(CORE)
                conf_built, conf = (True, set())
                if built:
                    conf_built, conf = run(CONF)
            finally:
                subprocess.run(["git", "checkout", "--"] + touched, cwd=ROOT, check=True)
            if not built or not conf_built:
                verdict = "DID NOT COMPILE"
            elif core or conf:
                verdict = "caught"
            else:
                verdict = "MISSED"
            row = "\t".join([ident, what, verdict,
                             "core: " + ", ".join(sorted(core)), "conformance: " + ", ".join(sorted(conf))])
            print(row, flush=True)
            log.write(row + "\n")
            log.flush()


main()

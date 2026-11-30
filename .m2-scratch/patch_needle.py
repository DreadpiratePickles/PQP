"""Heap scan: search for the entry that enters the skipped window first, so it is in every block the window gives up while growing."""
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
lines = path.read_text().split("\n")
for number in (269, 274, 294, 295):
    line = lines[number - 1]
    assert "(0, 5)" in line or "(0,5)" in line, line
    lines[number - 1] = line.replace("(0, 5)", "(0, 31)").replace("(0,5)", "(0,31)")
text = "\n".join(lines)
old = """    // through several sizes on the way. Entry (0,5) is one of them and stays
    // held, so no block given back may hold its key."""
assert text.count(old) == 1
text = text.replace(
    old,
    """    // through several sizes on the way. Entry (0,31) enters the window first
    // and stays held, so it is in every block the window gives up while it
    // grows, and none of those blocks may still hold its key.""",
)
path.write_text(text)
print("ok")

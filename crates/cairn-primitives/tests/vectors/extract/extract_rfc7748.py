"""Extract X25519 vectors (RFC 7748 sections 5.2 and 6.1) to JSON.

usage: python3.11 -I extract_rfc7748.py <rfc7748.txt> <out.json>
"""
import json
import re
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from _text import is_hex_line, read_clean_lines  # noqa: E402


def hex_after(lines, i):
    """Hex on the line(s) following lines[i] (a label line ending in a colon)."""
    out = ""
    j = i + 1
    while j < len(lines) and is_hex_line(lines[j]):
        out += lines[j].strip()
        j += 1
    return out


def main(src, dst):
    digest, lines = read_clean_lines(src)
    s52 = next(i for i, l in enumerate(lines) if l.startswith("5.2.  Test Vectors"))
    x448 = next(i for i, l in enumerate(lines) if i > s52 and l.strip() == "X448:")
    pairs = []
    for i in range(s52, x448):
        if lines[i].strip() == "Input scalar:":
            cur = {"scalar": hex_after(lines, i)}
            pairs.append(cur)
        elif lines[i].strip() == "Input u-coordinate:":
            cur["u"] = hex_after(lines, i)
        elif lines[i].strip() == "Output u-coordinate:":
            cur["out"] = hex_after(lines, i)
    # Iterated test, X25519 half only: the lines after the first "X25519:" label
    # that follows the "second type of test vector" paragraph.
    it0 = next(i for i, l in enumerate(lines) if "The second type of test vector" in l)
    iters = {}
    x448_it = next(i for i, l in enumerate(lines) if i > it0 and l.strip() == "X448:")
    for i in range(it0, x448_it):
        m = re.match(r"^\s+After (one iteration|1,000 iterations):", lines[i])
        if m and not iters.get(m.group(1)):
            iters[m.group(1)] = hex_after(lines, i)
    s61 = next(i for i, l in enumerate(lines) if l.startswith("6.1.  Curve25519"))
    dh = {}
    for i in range(s61, s61 + 80):
        t = lines[i].strip()
        for key, label in (
            ("alice_private", "Alice's private key, a:"),
            ("alice_public", "Alice's public key, X25519(a, 9):"),
            ("bob_private", "Bob's private key, b:"),
            ("bob_public", "Bob's public key, X25519(b, 9):"),
            ("shared", "Their shared secret, K:"),
        ):
            if t == label and key not in dh:
                dh[key] = hex_after(lines, i)
    assert len(pairs) == 2 and all(len(p) == 3 and all(len(v) == 64 for v in p.values()) for p in pairs), pairs
    assert set(iters) == {"one iteration", "1,000 iterations"}, iters
    assert len(dh) == 5 and all(len(v) == 64 for v in dh.values()), dh
    json.dump({"source_sha256": digest, "x25519": pairs,
               "iterated": {"1": iters["one iteration"], "1000": iters["1,000 iterations"]},
               "diffie_hellman": dh}, open(dst, "w"), indent=1, sort_keys=True)
    print("ok")


main(sys.argv[1], sys.argv[2])

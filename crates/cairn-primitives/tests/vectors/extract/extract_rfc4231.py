"""Extract the HMAC-SHA-256 test vectors (RFC 4231 section 4) to JSON.

Test case 5 is a 128-bit truncation in the RFC; it is recorded with
`truncated: true` and compared on its own length.

usage: python3.11 -I extract_rfc4231.py <rfc4231.txt> <out.json>
"""
import json
import re
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from _text import read_clean_lines  # noqa: E402

HEAD = re.compile(r"^4\.(\d+)\.  Test Case (\d+)$")
FIELD = re.compile(r"^   (Key|Data|HMAC-SHA-\d+)\s*=?\s+([0-9a-f]+)(?:\s+.*)?$")
CONT = re.compile(r"^ {10,}([0-9a-f]+)(?:\s+.*)?$")
NBYTES = re.compile(r"\((\d+) bytes\)")
KEY_LEN = {1: 20, 2: 4, 3: 20, 4: 25, 5: 20, 6: 131, 7: 131}
DATA_LEN = {3: 50, 4: 50, 7: 152}


def main(src, dst):
    digest, lines = read_clean_lines(src)
    heads = [(i, int(HEAD.match(l).group(2))) for i, l in enumerate(lines) if HEAD.match(l)]
    end = next(i for i, l in enumerate(lines) if l.startswith("5.  Security Considerations"))
    bounds = heads + [(end, 0)]
    cases = []
    for (a, num), (b, _) in zip(bounds, bounds[1:]):
        fields, cur = {}, None
        for line in lines[a:b]:
            m = FIELD.match(line)
            if m:
                cur, value = m.groups()
                fields[cur] = value
            elif cur and CONT.match(line):
                fields[cur] += CONT.match(line).group(1)
            elif line.strip() and not line.startswith("   Test") and not NBYTES.search(line):
                cur = None if not line.startswith(" " * 10) else cur
        key, data, mac = fields["Key"], fields["Data"], fields["HMAC-SHA-256"]
        assert len(key) == 2 * KEY_LEN[num], (num, len(key))
        if num in DATA_LEN:
            assert len(data) == 2 * DATA_LEN[num], (num, len(data))
        truncated = len(mac) == 32
        assert len(mac) == (32 if num == 5 else 64), (num, len(mac))
        cases.append({"test_case": num, "key": key, "data": data, "hmac_sha256": mac,
                      "truncated": truncated})
    assert [c["test_case"] for c in cases] == [1, 2, 3, 4, 5, 6, 7], cases
    json.dump({"source_sha256": digest, "cases": cases}, open(dst, "w"), indent=1, sort_keys=True)
    print(f"{len(cases)} cases")


main(sys.argv[1], sys.argv[2])

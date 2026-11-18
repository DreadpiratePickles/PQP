"""Extract the SHA-256 HKDF test vectors (RFC 5869 Appendix A.1 to A.3) to JSON.

usage: python3.11 -I extract_rfc5869.py <rfc5869.txt> <out.json>
"""
import json
import re
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from _text import read_clean_lines  # noqa: E402

FIELD = re.compile(r"^   (Hash|IKM|salt|info|L|PRK|OKM)\s*= (.*)$")
OCTETS = re.compile(r"\((\d+) octets\)")


def parse_case(block):
    case, field = {}, None
    for line in block:
        m = FIELD.match(line)
        if m:
            field, rest = m.groups()
            case[field] = rest.strip()
        elif field and line.startswith("          ") and line.strip():
            case[field] += " " + line.strip()
        else:
            field = None
    return case


def hex_of(text):
    """Hex digits of a field such as '0x0b0b (22 octets)', and the stated octet count."""
    if text.startswith("(0 octets)"):
        return "", 0
    count = int(OCTETS.search(text).group(1))
    body = OCTETS.sub("", text).replace("0x", "").replace(" ", "")
    assert re.fullmatch(r"[0-9a-f]*", body), text
    assert len(body) == 2 * count, (text, count)
    return body, count


def main(src, dst):
    digest, lines = read_clean_lines(src)
    start = next(i for i, l in enumerate(lines) if l.startswith("A.1.  Test Case 1"))
    heads = [i for i in range(start, len(lines)) if re.match(r"^A\.\d+\.  Test Case", lines[i])]
    heads.append(len(lines))
    cases = []
    for a, b in zip(heads, heads[1:]):
        case = parse_case(lines[a:b])
        if case.get("Hash") != "SHA-256":
            continue
        out = {"ikm": hex_of(case["IKM"])[0], "salt": hex_of(case["salt"])[0],
               "info": hex_of(case["info"])[0], "length": int(case["L"]),
               "prk": hex_of(case["PRK"])[0], "okm": hex_of(case["OKM"])[0]}
        assert len(out["prk"]) == 64 and len(out["okm"]) == 2 * out["length"], out
        cases.append(out)
    assert len(cases) == 3, len(cases)
    json.dump({"source_sha256": digest, "cases": cases}, open(dst, "w"), indent=1, sort_keys=True)
    print(f"{len(cases)} cases")


main(sys.argv[1], sys.argv[2])

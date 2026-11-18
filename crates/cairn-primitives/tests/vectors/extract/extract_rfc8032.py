"""Extract the Ed25519 test vectors of RFC 8032 section 7.1 to JSON.

usage: python3.11 -I extract_rfc8032.py <rfc8032.txt> <out.json>

Takes the five blocks between "7.1.  Test Vectors for Ed25519" and "7.2." (TEST 1,
TEST 2, TEST 3, TEST 1024, TEST SHA(abc)); each has sk, pk, message and signature.
"""
import hashlib
import json
import re
import sys

NOISE = re.compile(r"^(Josefsson & Liusvaara|RFC 8032 |\f)")


def main(src, dst):
    raw = open(src, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    lines = [l.rstrip("\r") for l in raw.decode("utf-8").split("\n") if not NOISE.match(l)]
    start = next(i for i, l in enumerate(lines) if l.startswith("7.1.  Test Vectors for Ed25519") and i > 200)
    end = next(i for i, l in enumerate(lines) if i > start and l.startswith("7.2.  Test Vectors"))
    cases, cur, field = [], None, None
    for line in lines[start:end]:
        s = line.strip()
        m = re.fullmatch(r"-----TEST (.+)", s)
        if m:
            cur = {"name": m.group(1), "sk": "", "pk": "", "msg": "", "sig": ""}
            cases.append(cur)
            field = None
        elif s == "SECRET KEY:":
            field = "sk"
        elif s == "PUBLIC KEY:":
            field = "pk"
        elif s.startswith("MESSAGE (length"):
            field = "msg"
            cur["msg_len"] = int(re.search(r"length (\d+) byte", s).group(1))
        elif s == "SIGNATURE:":
            field = "sig"
        elif s == "-----":
            field = None
        elif field and cur is not None and re.fullmatch(r"[0-9a-fA-F]+", s):
            cur[field] += s.lower()
    assert [c["name"] for c in cases] == ["1", "2", "3", "1024", "SHA(abc)"], cases
    for c in cases:
        assert len(c["sk"]) == 64 and len(c["pk"]) == 64 and len(c["sig"]) == 128, c["name"]
        assert len(c["msg"]) == 2 * c["msg_len"], c["name"]
    json.dump({"source_sha256": digest, "cases": cases}, open(dst, "w"), indent=1, sort_keys=True)
    print(f"{len(cases)} cases")


main(sys.argv[1], sys.argv[2])

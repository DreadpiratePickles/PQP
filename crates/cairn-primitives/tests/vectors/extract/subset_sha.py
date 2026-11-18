"""Build a deterministic SHA-256 and SHA3-256 subset from NIST ACVP-Server files.

usage: python3.11 -I subset_sha.py <sha2-256 prompt.json> <sha2-256 expectedResults.json>
         <sha3-256 prompt.json> <sha3-256 expectedResults.json> <out.json>

Keeps the first KEEP byte-aligned AFT (algorithm functional test) cases of each
algorithm, merging prompt and expected result by tcId. Message length in bits is
kept as `len`; every kept case has len divisible by 8.
"""
import hashlib
import json
import sys

KEEP = 40


def load(path):
    raw = open(path, "rb").read()
    return hashlib.sha256(raw).hexdigest(), json.loads(raw)


def subset(prompt, expected):
    exp = {(g["tgId"], t["tcId"]): t for g in expected["testGroups"] for t in g["tests"]}
    out = []
    for g in prompt["testGroups"]:
        if g["testType"] != "AFT":
            continue
        for t in g["tests"]:
            if t["len"] % 8 != 0:
                continue
            md = exp[(g["tgId"], t["tcId"])]["md"]
            assert len(md) == 64 and len(t["msg"]) >= 2 * (t["len"] // 8)
            out.append({"tcId": t["tcId"], "len": t["len"], "msg": t["msg"][: 2 * (t["len"] // 8)].lower(), "md": md.lower()})
            if len(out) == KEEP:
                return out
    raise SystemExit("not enough byte-aligned cases")


def main(p2, e2, p3, e3, dst):
    d = {}
    out = {}
    for key, (pp, ee) in (("sha256", (p2, e2)), ("sha3_256", (p3, e3))):
        hp, jp = load(pp)
        he, je = load(ee)
        d[key] = {"prompt_sha256": hp, "expected_sha256": he}
        out[key] = subset(jp, je)
    json.dump({"source_sha256": d, **out}, open(dst, "w"), indent=1, sort_keys=True)
    print({k: len(v) for k, v in out.items()})


main(*sys.argv[1:6])

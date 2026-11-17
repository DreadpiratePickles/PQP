"""Build a deterministic FrodoKEM-976 subset from the FrodoKEM team's KAT files.

usage: python3.11 -I subset_frodo.py <PQCkemKAT_31296.rsp> <PQCkemKAT_31296_shake.rsp> <out.json>

Keeps record `count = 0` of each file (the upstream files hold 100 records of
about 125 KB each and are 12 MB apiece). Fields kept: pk, sk, ct, ss.
"""
import hashlib
import json
import sys

KEEP_COUNTS = (0,)


def records(path):
    raw = open(path, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    title = None
    rec = None
    out = []
    for line in raw.decode("ascii").splitlines():
        if line.startswith("# "):
            title = line[2:].strip()
        elif line.startswith("count = "):
            rec = {"count": int(line.split("=")[1])}
            out.append(rec)
        elif " = " in line and rec is not None:
            k, v = line.split(" = ", 1)
            rec[k] = v.strip()
    return digest, title, out


def main(aes, shake, dst):
    result = {"sources": {}, "cases": []}
    for path in (aes, shake):
        digest, title, recs = records(path)
        result["sources"][title] = digest
        for r in recs:
            if r["count"] in KEEP_COUNTS:
                result["cases"].append({
                    "algorithm": title, "count": r["count"],
                    "pk": r["pk"], "sk": r["sk"], "ct": r["ct"], "ss": r["ss"],
                })
    json.dump(result, open(dst, "w"), indent=1, sort_keys=True)
    print(len(result["cases"]), "cases")


main(*sys.argv[1:4])

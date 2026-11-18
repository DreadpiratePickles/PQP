"""Build a deterministic FrodoKEM-1344-SHAKE subset from the FrodoKEM team's KAT file.

usage: python3.11 -I subset_frodo.py <PQCkemKAT_43088_shake.rsp> <out.json>

Keeps record `count = 0` (the upstream file holds 100 records of
about 173 KB each and is 17 MB). Fields kept: pk, sk, ct, ss.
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


def main(shake, dst):
    result = {"sources": {}, "cases": []}
    for path in (shake,):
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


main(*sys.argv[1:3])

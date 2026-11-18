"""Build deterministic ML-DSA-65 verification subsets from two primary sources.

usage: python3.11 -I subset_mldsa.py <ACVP sigVer prompt.json> <ACVP sigVer expectedResults.json>
         <wycheproof mldsa_65_verify_test.json> <out_acvp.json> <out_wycheproof.json>

ACVP (ML-DSA-sigVer-FIPS204): every ML-DSA-65 case of the `external` interface with
`pure` prehash (15 cases, each with its own context string; the node's wrapper always
passes the empty context, so only the case with an empty context is expected to
verify). Prompt and expected results are merged by (tgId, tcId).
Wycheproof (C2SP, testvectors_v1/mldsa_65_verify_test.json): the first PER_CLASS cases of
every class (result, flags, context empty or not), taken in file order. Each case
carries its group's public key.
"""
import hashlib
import json
import sys

PER_CLASS = 1


def load(path):
    raw = open(path, "rb").read()
    return hashlib.sha256(raw).hexdigest(), json.loads(raw)


def acvp(prompt, expected):
    exp = {(g["tgId"], t["tcId"]): t["testPassed"] for g in expected["testGroups"] for t in g["tests"]}
    out = []
    for g in prompt["testGroups"]:
        if g["parameterSet"] != "ML-DSA-65" or g["signatureInterface"] != "external" or g.get("preHash") != "pure":
            continue
        for t in g["tests"]:
            out.append({
                "tgId": g["tgId"], "tcId": t["tcId"], "pk": t["pk"].lower(), "message": t["message"].lower(),
                "context": t["context"].lower(), "signature": t["signature"].lower(),
                "testPassed": exp[(g["tgId"], t["tcId"])],
            })
    assert len(out) == 15
    return out


def wycheproof(w):
    assert w["algorithm"] == "ML-DSA-65"
    seen, out = {}, []
    for g in w["testGroups"]:
        for t in g["tests"]:
            ctx = t.get("ctx", "")
            cls = (t["result"], tuple(t["flags"]), bool(ctx))
            if seen.get(cls, 0) >= PER_CLASS:
                continue
            seen[cls] = seen.get(cls, 0) + 1
            out.append({
                "tcId": t["tcId"], "comment": t["comment"], "flags": t["flags"], "result": t["result"],
                "pk": g["publicKey"], "msg": t["msg"], "ctx": ctx, "sig": t["sig"],
            })
    return out


def main(ap, ae, wp, out_acvp, out_wy):
    hp, jp = load(ap)
    he, je = load(ae)
    hw, jw = load(wp)
    a = acvp(jp, je)
    w = wycheproof(jw)
    json.dump({"source_sha256": {"prompt": hp, "expectedResults": he}, "cases": a}, open(out_acvp, "w"), indent=1, sort_keys=True)
    json.dump({"source_sha256": hw, "cases": w}, open(out_wy, "w"), indent=1, sort_keys=True)
    print(f"acvp {len(a)} cases, wycheproof {len(w)} cases")


main(*sys.argv[1:6])

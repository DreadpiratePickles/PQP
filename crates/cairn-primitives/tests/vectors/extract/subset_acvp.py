"""Build a deterministic ML-KEM subset from NIST ACVP-Server files.

usage: python3.11 -I subset_acvp.py <keyGen prompt.json> <keyGen expectedResults.json>
         <encapDecap prompt.json> <encapDecap expectedResults.json> <out_keygen.json> <out_encapdecap.json>

Keeps ML-KEM-768 and ML-KEM-1024 only (the parameter sets cairn-primitives wraps).
keyGen: the first KEYGEN_KEEP cases of each set. encapDecap: the first ENCAP_KEEP
encapsulation cases of each set, plus every decapsulation and encapsulation-key-check
case of each set (these include the invalid and implicit-rejection edge cases).
Each kept case merges the prompt inputs with the expected results by tcId.
"""
import hashlib
import json
import sys

SETS = ("ML-KEM-768", "ML-KEM-1024")
KEYGEN_KEEP = 10
ENCAP_KEEP = 5


def load(path):
    raw = open(path, "rb").read()
    return hashlib.sha256(raw).hexdigest(), json.loads(raw)


def merge(prompt, expected, keep_first):
    exp_groups = {g["tgId"]: {t["tcId"]: t for t in g["tests"]} for g in expected["testGroups"]}
    out = []
    for g in prompt["testGroups"]:
        if g["parameterSet"] not in SETS:
            continue
        func = g.get("function")
        if func in ("decapsulationKeyCheck",):
            continue  # decapsulation key check is not exposed by the wrapper
        limit = keep_first if func in (None, "encapsulation") else None
        tests = []
        for t in g["tests"][:limit]:
            case = dict(t)
            case.update(exp_groups[g["tgId"]][t["tcId"]])
            tests.append(case)
        out.append({"tgId": g["tgId"], "parameterSet": g["parameterSet"],
                    "function": func, "tests": tests})
    return out


def main(kg_p, kg_e, ed_p, ed_e, out_kg, out_ed):
    hashes = {}
    docs = {}
    for name, path in (("kg_p", kg_p), ("kg_e", kg_e), ("ed_p", ed_p), ("ed_e", ed_e)):
        hashes[name], docs[name] = load(path)
    kg = {"source_sha256": {"prompt.json": hashes["kg_p"], "expectedResults.json": hashes["kg_e"]},
          "mode": "keyGen", "groups": merge(docs["kg_p"], docs["kg_e"], KEYGEN_KEEP)}
    ed = {"source_sha256": {"prompt.json": hashes["ed_p"], "expectedResults.json": hashes["ed_e"]},
          "mode": "encapDecap", "groups": merge(docs["ed_p"], docs["ed_e"], ENCAP_KEEP)}
    json.dump(kg, open(out_kg, "w"), indent=1, sort_keys=True)
    json.dump(ed, open(out_ed, "w"), indent=1, sort_keys=True)
    print(sum(len(g["tests"]) for g in kg["groups"]), sum(len(g["tests"]) for g in ed["groups"]))


main(*sys.argv[1:7])

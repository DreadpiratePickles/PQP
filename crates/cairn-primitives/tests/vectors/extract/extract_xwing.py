"""Extract the X-Wing test vectors (draft-connolly-cfrg-xwing-kem, Appendix C) to JSON.

usage: python3.11 -I extract_xwing.py <draft.txt> <out.json>
"""
import json
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from _text import is_hex_line, read_clean_lines  # noqa: E402

FIELDS = ("seed", "sk", "pk", "eseed", "ct", "ss")


def main(src, dst):
    digest, lines = read_clean_lines(src)
    start = next(i for i, l in enumerate(lines) if l.startswith("Appendix C.  Test vectors"))
    end = next(i for i, l in enumerate(lines) if i > start and l.startswith("Appendix D."))
    vectors, cur, field = [], None, None
    for line in lines[start:end]:
        parts = line.split()
        if parts and parts[0] in FIELDS and line[0] != " ":
            if parts[0] == "seed":
                cur = {}
                vectors.append(cur)
            field = parts[0]
            cur[field] = "".join(parts[1:])
        elif field and cur is not None and is_hex_line(line):
            cur[field] += line.strip()
    for v in vectors:
        assert set(v) == set(FIELDS), sorted(v)
        assert len(v["seed"]) == 64 and v["seed"] == v["sk"]
        assert len(v["pk"]) == 2 * 1216 and len(v["eseed"]) == 128
        assert len(v["ct"]) == 2 * 1120 and len(v["ss"]) == 64
    assert len(vectors) >= 1
    json.dump({"source_sha256": digest, "vectors": vectors}, open(dst, "w"), indent=1, sort_keys=True)
    print(f"{len(vectors)} vectors")


main(sys.argv[1], sys.argv[2])

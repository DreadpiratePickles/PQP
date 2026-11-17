"""Extract AEAD_AES_256_GCM_SIV vectors (RFC 8452 Appendix C.2 and C.3) to JSON.

usage: python3.11 -I extract_rfc8452.py <rfc8452.txt> <out.json>
"""
import json
import re
import sys

sys.path.insert(0, __file__.rsplit("/", 1)[0])
from _text import is_hex_line, read_clean_lines  # noqa: E402

FIELD = re.compile(r"^   (Plaintext|AAD|Key|Nonce|Result)(?: \((\d+) bytes\))? =\s*(.*)$")


def main(src, dst):
    digest, lines = read_clean_lines(src)
    start = next(i for i, l in enumerate(lines) if l.startswith("C.2.  AEAD_AES_256_GCM_SIV"))
    end = next(i for i, l in enumerate(lines) if i > start and l.startswith("Authors' Addresses"))
    cases, cur, field = [], None, None
    for line in lines[start:end]:
        m = FIELD.match(line)
        if m:
            name, nbytes, hexpart = m.groups()
            if name == "Plaintext":
                cur = {}
                cases.append(cur)
            cur[name] = hexpart.strip()
            if nbytes is not None:
                cur[name + "_len"] = int(nbytes)
            field = name
        elif field and cur is not None and line.startswith("    ") and is_hex_line(line):
            cur[field] += line.strip()
        elif line.strip():
            field = None
    out = []
    for c in cases:
        assert len(c["Key"]) == 64 and len(c["Nonce"]) == 24, c
        assert len(c["Plaintext"]) == 2 * c["Plaintext_len"]
        assert len(c["AAD"]) == 2 * c["AAD_len"]
        assert len(c["Result"]) == 2 * c["Result_len"]
        out.append({
            "key": c["Key"], "nonce": c["Nonce"], "aad": c["AAD"],
            "plaintext": c["Plaintext"], "result": c["Result"],
        })
    json.dump({"source_sha256": digest, "cases": out}, open(dst, "w"), indent=1, sort_keys=True)
    print(f"{len(out)} cases")


main(sys.argv[1], sys.argv[2])

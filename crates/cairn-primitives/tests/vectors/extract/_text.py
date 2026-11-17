"""Shared helpers for the vector extraction scripts (python3.11, standard library only)."""
import hashlib
import re

PAGE_NOISE = re.compile(
    r"^(Langley, et al\.|Gueron, et al\.|Connolly, et al\.|Internet-Draft|RFC \d+ |\f)"
)


def read_clean_lines(path):
    """Return (sha256 of the file, lines without page headers and footers)."""
    raw = open(path, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    lines = []
    for line in raw.decode("utf-8").split("\n"):
        line = line.rstrip("\r")
        if PAGE_NOISE.match(line):
            continue
        lines.append(line)
    return digest, lines


def is_hex_line(line):
    s = line.strip()
    return bool(s) and re.fullmatch(r"[0-9a-fA-F]+", s) is not None

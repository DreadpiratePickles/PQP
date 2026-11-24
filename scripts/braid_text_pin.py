#!/usr/bin/env python3.11
"""Recompute the pinned Signal ML-KEM Braid body hash from a saved page.

R7-28 (stages/00_design/output/revision7_rulings.md), applying the line-7
steps of docs/spec/cairn-wire-v0.3.md and the ruling's clauses:

1. decode the page bytes as UTF-8;
2. delete every <script> and every <style> element, with its content;
3. delete every remaining tag ("<" to the next ">");
4. replace HTML character references by their characters (html.unescape);
5. delete every character matched by Python 3.11 re.sub(r"\\s", "", ...);
6. the body starts at the first occurrence of "TheML-KEMBraidProtocolRevision1"
   and the start must occur exactly once;
7. the body ends immediately before the last occurrence of "5.Acknowledgements";
8. hash the body encoded as UTF-8 with SHA-256 and compare it with the
   body-sha256 recorded in docs/spec/refs/mlkembraid.sha256.

Usage: python3.11 scripts/braid_text_pin.py [saved-page.html]
The default pin file and page are the repository's; both may be overridden
(positionally) for an independent fetch. Exits 0 on a hash match, 1 on any
mismatch or procedure failure, 2 on usage errors.
"""
from __future__ import annotations

import hashlib
import html
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PIN = ROOT / "docs/spec/refs/mlkembraid.sha256"
PAGE = ROOT / "stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html"

START = "TheML-KEMBraidProtocolRevision1"
END = "5.Acknowledgements"
BODY_RE = re.compile(r"^#?\s*body-sha256:\s*([0-9a-f]{64})\s*$", re.MULTILINE)


def fail(message: str) -> int:
    print(f"braid-pin: {message}")
    return 1


def body_hash(page: pathlib.Path) -> tuple[str, int]:
    text = page.read_bytes().decode("utf-8")
    text = re.sub(r"<script\b[^>]*>.*?</script>", "", text, flags=re.IGNORECASE | re.DOTALL)
    text = re.sub(r"<style\b[^>]*>.*?</style>", "", text, flags=re.IGNORECASE | re.DOTALL)
    text = re.sub(r"<[^>]*>", "", text, flags=re.DOTALL)
    text = html.unescape(text)
    text = re.sub(r"\s", "", text)
    starts = [m.start() for m in re.finditer(re.escape(START), text)]
    if len(starts) != 1:
        raise ValueError(f"start string occurs {len(starts)} times, expected exactly 1")
    end = text.rfind(END)
    if end == -1:
        raise ValueError("end string not found")
    if end <= starts[0]:
        raise ValueError("end string does not follow the start string")
    body = text[starts[0]:end]
    return hashlib.sha256(body.encode("utf-8")).hexdigest(), len(body)


def main(argv: list[str]) -> int:
    if len(argv) > 2:
        print(__doc__)
        return 2
    page = pathlib.Path(argv[1]) if len(argv) == 2 else PAGE
    pin_text = PIN.read_text(encoding="utf-8")
    match = BODY_RE.search(pin_text)
    if match is None:
        return fail(f"no body-sha256 line in {PIN}")
    pinned = match.group(1)
    if not page.is_file():
        return fail(f"no saved page at {page}")
    try:
        digest, chars = body_hash(page)
    except (OSError, UnicodeDecodeError, ValueError) as error:
        return fail(f"procedure failed on {page}: {error}")
    print(f"body: {chars} characters, sha256 {digest}")
    print(f"pin:  {pinned}")
    if digest != pinned:
        return fail("MISMATCH")
    print("match")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

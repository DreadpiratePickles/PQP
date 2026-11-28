#!/usr/bin/env python3.11
"""Generate the known-answer vectors of the cairn-mailbox cell (plan S1-U1, R7-C10).

A vector-GENERATION tool only. The Rust tests read the vector file this writes
and never call OpenSSL. Usage, from the repository root:

    python3.11 -I crates/cairn-mailbox/tests/vectors/gen_cell_vectors.py \
        crates/cairn-mailbox/tests/vectors/cell_vectors.txt

What comes from where (no cryptographic size, label or parameter is typed here):
- Labels: the table of ruling R7-C10 in stages/00_design/output/revision7_rulings.md,
  cross-checked against the table of draft section 3.1.
- Sizes (nonce, tag, length field, overhead, key length, send_id length, smallest
  cell_len, frame overhead), the LP encoding and the AAD layout: read from draft
  sections 2.4, 3.1, 3.2 and v0.3 sections 1 and 2 by the parsers below, which
  stop if the text is not as expected.
- HKDF-Expand (RFC 5869 section 2.3, written out over hmac), HMAC-SHA-256 and
  SHA-256: the Python standard library.
- AES-256-GCM-SIV: the system OpenSSL through ctypes. Before anything is written
  the script reproduces every AES-256-GCM-SIV case recorded in
  crates/cairn-primitives/tests/vectors/aes_256_gcm_siv_rfc8452.json (RFC 8452
  appendix C) and refuses to write if one fails. It also opens every cell it makes
  with OpenSSL (a round trip). The library is found by name at run time: the
  CAIRN_LIBCRYPTO variable if set, else the lib directory beside the openssl
  executable on PATH, else the usual library names. A macOS system stub that
  aborts the process on load is never opened.
- The only values typed here are test inputs that are not protocol constants:
  the filler pattern and LARGE_CELL_LEN.
"""
import ctypes
import hashlib
import hmac
import json
import os
import re
import shutil
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
DRAFT = ROOT / "docs/spec-drafts/v0.4/internet-slice.md"
RULINGS = ROOT / "stages/00_design/output/revision7_rulings.md"
SPEC = ROOT / "docs/spec/cairn-wire-v0.3.md"
RFC8452_JSON = ROOT / "crates/cairn-primitives/tests/vectors/aes_256_gcm_siv_rfc8452.json"
PRIM_SOURCE = ROOT / "crates/cairn-primitives/tests/vectors/SOURCE.md"

# A test input (the "one larger value" of the plan), not a protocol constant.
LARGE_CELL_LEN = 512


def sha256_file(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


# ---------------------------------------------------------------- text readers

def table_under(text, heading_re):
    """Data rows (cells) of the first table under the one heading matching heading_re."""
    lines = text.splitlines()
    start = None
    for i, line in enumerate(lines):
        if re.match(r"#{1,6} ", line) and re.search(heading_re, line):
            if start is not None:
                raise SystemExit(f"heading {heading_re!r} is not unique")
            start = i
    if start is None:
        raise SystemExit(f"heading {heading_re!r} not found")
    j = start + 1
    while j < len(lines) and not lines[j].lstrip().startswith("|"):
        if re.match(r"#{1,6} ", lines[j]):
            raise SystemExit(f"no table under {heading_re!r}")
        j += 1
    rows = []
    while j < len(lines) and lines[j].lstrip().startswith("|"):
        rows.append([c.strip() for c in lines[j].strip().strip("|").split("|")])
        j += 1
    return rows[2:]  # header and separator row removed


def need(text, fragment, what):
    if fragment not in text:
        raise SystemExit(f"{what}: expected text not found: {fragment!r}")


def number(pattern, text, what):
    m = re.search(pattern, text)
    if not m:
        raise SystemExit(f"{what}: pattern not found: {pattern!r}")
    return int(m.group(1))


def read_inputs():
    draft = DRAFT.read_text()
    rulings = RULINGS.read_text()
    spec = SPEC.read_text()
    labels = {}
    for cells in table_under(rulings, r"^### R7-C10 "):
        label = cells[0].strip("`")
        assert label.startswith("cairn/v1/mbx/"), label
        labels[label.rsplit("/", 1)[1]] = label
    assert set(labels) == {"send-cap", "envelope", "cell-nonce", "send-verifier",
                           "recv-verifier", "cell-aad"}, sorted(labels)
    infos = {c[0].strip("`"): c[1].strip("`") for c in table_under(draft, r"^### 3\.1 ")}
    assert infos == {"send_cap": labels["send-cap"], "k_env": labels["envelope"],
                     "k_nonce": labels["cell-nonce"]}, infos
    cell_rows = {c[0]: c[1] for c in table_under(draft, r"^### 3\.2 ")}
    plain_rows = {c[0]: c[1] for c in table_under(draft, r"^#### Frame: cell plaintext$")}
    p = dict(
        labels=labels,
        nonce_len=int(cell_rows["nonce"]),
        tag_len=int(cell_rows["aead_tag"]),
        len_field=int(plain_rows["frame_len"]),
        key_len=number(r"derive three (\d+)-byte values", draft, "draft 3.1"),
        send_id_len=number(r"`send_id` \((\d+) bytes\)", draft, "draft 3.2"),
        min_cell_len=number(r"Smallest cell_len \| (\d+) =", draft, "draft 2.4"),
        min_frame_len=number(r"\| Frame overhead \| (\d+) bytes", spec, "v0.3 section 2"),
    )
    p["overhead"] = p["nonce_len"] + p["len_field"] + p["tag_len"]
    assert p["overhead"] == number(r"Overhead of a cell \| (\d+) bytes", draft, "draft 2.4")
    need(spec, "`LP(x)` = `u32(len(x)) || x`", "v0.3 section 1")
    need(spec, "`u16(x)`", "v0.3 section 1")
    need(draft, '`AAD = "cairn/v1/mbx/cell-aad" || send_id || u16(cell_len)`', "draft 3.2")
    need(draft, "`HMAC(k_nonce, LP(frame))`, first 12 bytes", "draft 3.2")
    need(draft, "21 to `cell_len - 30` bytes", "draft 3.2")
    need(draft, 'send_verifier = SHA-256("cairn/v1/mbx/send-verifier" || send_cap)', "draft 3.1")
    need(draft, 'recv_verifier = SHA-256("cairn/v1/mbx/recv-verifier" || recv_cap)', "draft 3.1")
    assert p["nonce_len"] == 12 and p["min_frame_len"] == 21 and p["overhead"] == 30
    return p


# ------------------------------------------------------------- stdlib crypto

def hkdf_expand(prk, info, length):
    okm, block, counter = b"", b"", 1
    while len(okm) < length:
        block = hmac.new(prk, block + info + bytes([counter]), hashlib.sha256).digest()
        okm += block
        counter += 1
    return okm[:length]


def lp(x):
    return struct.pack(">I", len(x)) + x


# ------------------------------------------------------------------- OpenSSL

class Siv:
    """AES-256-GCM-SIV through the system OpenSSL (ctypes)."""

    CTRL_GET_TAG, CTRL_SET_TAG = 0x10, 0x11

    def __init__(self):
        self.lib, self.lib_sha256 = self._load()
        lib = self.lib
        lib.OpenSSL_version.restype = ctypes.c_char_p
        lib.OpenSSL_version.argtypes = [ctypes.c_int]
        self.version = lib.OpenSSL_version(0).decode()
        lib.EVP_CIPHER_fetch.restype = ctypes.c_void_p
        lib.EVP_CIPHER_fetch.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.EVP_CIPHER_CTX_new.restype = ctypes.c_void_p
        lib.EVP_CIPHER_CTX_free.argtypes = [ctypes.c_void_p]
        init = [ctypes.c_void_p] * 2 + [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_void_p]
        lib.EVP_EncryptInit_ex2.argtypes = init
        lib.EVP_DecryptInit_ex2.argtypes = init
        upd = [ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_int),
               ctypes.c_char_p, ctypes.c_int]
        lib.EVP_EncryptUpdate.argtypes = upd
        lib.EVP_DecryptUpdate.argtypes = upd
        fin = [ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_int)]
        lib.EVP_EncryptFinal_ex.argtypes = fin
        lib.EVP_DecryptFinal_ex.argtypes = fin
        lib.EVP_CIPHER_CTX_ctrl.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int,
                                            ctypes.c_void_p]
        self.cipher = lib.EVP_CIPHER_fetch(None, b"AES-256-GCM-SIV", None)
        if not self.cipher:
            raise SystemExit("this OpenSSL has no AES-256-GCM-SIV: install nothing; record "
                             "the gap (the tests then run round trip and fixed inputs only)")

    @staticmethod
    def _candidates():
        env = os.environ.get("CAIRN_LIBCRYPTO")
        if env:
            yield env
        exe = shutil.which("openssl")
        if exe:
            libdir = Path(exe).resolve().parent.parent / "lib"
            if libdir.is_dir():
                for p in sorted(libdir.glob("libcrypto*.dylib")) + sorted(libdir.glob("libcrypto.so*")):
                    yield str(p)
        for name in ("libcrypto.so.3", "libcrypto.so.4", "libcrypto.4.dylib", "libcrypto.3.dylib"):
            yield name

    def _load(self):
        for cand in self._candidates():
            if sys.platform == "darwin" and cand.startswith("/usr/lib/"):
                continue  # the system stub aborts the process when loaded
            try:
                lib = ctypes.CDLL(cand)
                lib.EVP_CIPHER_fetch  # must exist (OpenSSL 3 or later)
            except (OSError, AttributeError):
                continue
            path = getattr(lib, "_name", cand)
            return lib, (sha256_file(path) if os.path.isfile(path) else "not-a-file")
        raise SystemExit("no OpenSSL 3 libcrypto found by name; set CAIRN_LIBCRYPTO")

    def seal(self, key, nonce, aad, plaintext):
        lib, n = self.lib, ctypes.c_int(0)
        ctx = lib.EVP_CIPHER_CTX_new()
        try:
            assert lib.EVP_EncryptInit_ex2(ctx, self.cipher, key, nonce, None) == 1
            if aad:
                assert lib.EVP_EncryptUpdate(ctx, None, ctypes.byref(n), aad, len(aad)) == 1
            out = ctypes.create_string_buffer(len(plaintext) + 16)
            assert lib.EVP_EncryptUpdate(ctx, out, ctypes.byref(n), plaintext, len(plaintext)) == 1
            produced = n.value
            assert lib.EVP_EncryptFinal_ex(ctx, ctypes.byref(out, produced), ctypes.byref(n)) == 1
            produced += n.value
            tag = ctypes.create_string_buffer(16)
            assert lib.EVP_CIPHER_CTX_ctrl(ctx, self.CTRL_GET_TAG, 16, tag) == 1
            return out.raw[:produced], tag.raw
        finally:
            lib.EVP_CIPHER_CTX_free(ctx)

    def open(self, key, nonce, aad, ciphertext, tag):
        lib, n = self.lib, ctypes.c_int(0)
        ctx = lib.EVP_CIPHER_CTX_new()
        try:
            assert lib.EVP_DecryptInit_ex2(ctx, self.cipher, key, nonce, None) == 1
            tagbuf = ctypes.create_string_buffer(tag, 16)
            assert lib.EVP_CIPHER_CTX_ctrl(ctx, self.CTRL_SET_TAG, 16, tagbuf) == 1
            if aad:
                assert lib.EVP_DecryptUpdate(ctx, None, ctypes.byref(n), aad, len(aad)) == 1
            out = ctypes.create_string_buffer(len(ciphertext) + 16)
            assert lib.EVP_DecryptUpdate(ctx, out, ctypes.byref(n), ciphertext, len(ciphertext)) == 1
            produced = n.value
            ok = lib.EVP_DecryptFinal_ex(ctx, ctypes.byref(out, produced), ctypes.byref(n)) == 1
            return out.raw[:produced] if ok else None
        finally:
            lib.EVP_CIPHER_CTX_free(ctx)


def selfcheck_rfc8452(siv):
    """Reproduce every recorded RFC 8452 AES-256-GCM-SIV case; return the count."""
    recorded = RFC8452_JSON.read_bytes()
    row = [l for l in PRIM_SOURCE.read_text().splitlines()
           if l.startswith("| `aes_256_gcm_siv_rfc8452.json`")]
    assert len(row) == 1, "primitives SOURCE.md row not found"
    assert hashlib.sha256(recorded).hexdigest() in row[0], \
        "the recorded RFC 8452 file does not match its SOURCE.md hash"
    cases = json.loads(recorded)["cases"]
    assert cases, "no recorded cases"
    for i, case in enumerate(cases):
        key, nonce = bytes.fromhex(case["key"]), bytes.fromhex(case["nonce"])
        aad, pt = bytes.fromhex(case["aad"]), bytes.fromhex(case["plaintext"])
        ct, tag = siv.seal(key, nonce, aad, pt)
        if ct + tag != bytes.fromhex(case["result"]):
            raise SystemExit(f"RFC 8452 recorded case {i} NOT reproduced; nothing written")
        if siv.open(key, nonce, aad, ct, tag) != pt:
            raise SystemExit(f"RFC 8452 recorded case {i} does not open; nothing written")
    return len(cases)


# --------------------------------------------------------------------- vectors

def pattern(seed, n):
    """Fixed low-entropy filler bytes for test inputs (not key material)."""
    return bytes((seed + 7 * i) & 0xFF for i in range(n))


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: gen_cell_vectors.py <output file>")
    p = read_inputs()
    labels = p["labels"]
    siv = Siv()
    checked = selfcheck_rfc8452(siv)
    sections = []

    def derive(ikm):
        return {
            "send_cap": hkdf_expand(ikm, labels["send-cap"].encode(), p["key_len"]),
            "k_env": hkdf_expand(ikm, labels["envelope"].encode(), p["key_len"]),
            "k_nonce": hkdf_expand(ikm, labels["cell-nonce"].encode(), p["key_len"]),
        }

    for name, seed in (("d1", 0x11), ("d2", 0xA5)):
        ikm = pattern(seed, p["key_len"])
        d = derive(ikm)
        recv_cap = pattern(seed ^ 0x5A, p["key_len"])
        sections.append((f"derive {name}", [
            ("ikm", ikm), ("send_cap", d["send_cap"]), ("k_env", d["k_env"]),
            ("k_nonce", d["k_nonce"]),
            ("send_verifier", hashlib.sha256(labels["send-verifier"].encode() + d["send_cap"]).digest()),
            ("recv_cap", recv_cap),
            ("recv_verifier", hashlib.sha256(labels["recv-verifier"].encode() + recv_cap).digest())]))

    def cell(name, ikm, send_id, cell_len, frame):
        d = derive(ikm)
        max_frame = cell_len - p["overhead"]
        assert p["min_frame_len"] <= len(frame) <= max_frame
        nonce = hmac.new(d["k_nonce"], lp(frame), hashlib.sha256).digest()[: p["nonce_len"]]
        body_len = cell_len - (p["nonce_len"] + p["tag_len"])
        plain = struct.pack(">H", len(frame)) + frame
        plain += bytes(body_len - len(plain))
        aad = labels["cell-aad"].encode() + send_id + struct.pack(">H", cell_len)
        ct, tag = siv.seal(d["k_env"], nonce, aad, plain)
        assert len(plain) == body_len and len(ct) == body_len and len(tag) == p["tag_len"]
        whole = nonce + ct + tag
        assert len(whole) == cell_len
        assert siv.open(d["k_env"], nonce, aad, ct, tag) == plain, "OpenSSL round trip failed"
        sections.append((f"cell {name}", [
            ("ikm", ikm), ("send_id", send_id), ("cell_len", str(cell_len)),
            ("frame", frame), ("aad", aad), ("nonce", nonce), ("plaintext", plain),
            ("ciphertext", ct), ("tag", tag), ("cell", whole),
            ("digest", hashlib.sha256(whole).digest())]))

    for name, cell_len, seed in (("small", p["min_cell_len"], 0x11), ("large", LARGE_CELL_LEN, 0xA5)):
        ikm = pattern(seed, p["key_len"])
        send_id = pattern(seed + 0x20, p["send_id_len"])
        max_frame = cell_len - p["overhead"]
        middle = (p["min_frame_len"] + max_frame) // 2
        for tag, n in (("min", p["min_frame_len"]), ("mid", middle), ("max", max_frame)):
            cell(f"{name}_{tag}", ikm, send_id, cell_len, pattern(0x40 + n, n))

    header = [
        "# cairn-mailbox cell known-answer vectors (plan S1-U1, ruling R7-C10).",
        "# GENERATED by gen_cell_vectors.py; do not edit. See SOURCE.md.",
        "format = 1",
        f"openssl_version = {siv.version}",
        f"libcrypto_sha256 = {siv.lib_sha256}",
        f"selfcheck = {checked} of {checked} AES-256-GCM-SIV cases recorded in the cairn-primitives "
        "RFC 8452 vector file reproduced",
        f"draft_sha256 = {sha256_file(DRAFT)}",
        f"rulings_sha256 = {sha256_file(RULINGS)}",
        f"spec_v03_sha256 = {sha256_file(SPEC)}",
    ]
    for short, label in sorted(labels.items()):
        header.append(f"label {short} = {label}")
    for name in ("nonce_len", "tag_len", "len_field", "overhead", "key_len", "send_id_len",
                 "min_cell_len", "min_frame_len"):
        header.append(f"size {name} = {p[name]}")
    lines = list(header)
    for title, fields in sections:
        lines += ["", f"[{title}]"]
        for k, v in fields:
            lines.append(f"{k} = {v if isinstance(v, str) else v.hex()}")
    Path(sys.argv[1]).write_text("\n".join(lines) + "\n")
    print(f"wrote {len(sections)} sections; self-check {checked}/{checked}; {siv.version}")


if __name__ == "__main__":
    main()

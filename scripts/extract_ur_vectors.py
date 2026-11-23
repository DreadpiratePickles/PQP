#!/usr/bin/env python3.11
"""Extract the UR / bytewords / fountain-code test vectors and tables mechanically from the
primary sources (fetched into a directory, never typed). Usage:

    python3.11 -I scripts/extract_ur_vectors.py SRC_DIR OUT_VECTORS OUT_TABLES_RS

SRC_DIR holds the files named in SOURCES. The script writes their URLs and SHA-256 into
both outputs. Nothing here is a constant from memory.
"""
import hashlib
import html
import re
import sys
from pathlib import Path

src = Path(sys.argv[1])
RAW = "https://raw.githubusercontent.com/BlockchainCommons"
SOURCES = [
    ("bcr-2020-005-ur.md", RAW + "/Research/master/papers/bcr-2020-005-ur.md"),
    ("bcr-2020-012-bytewords.md", RAW + "/Research/master/papers/bcr-2020-012-bytewords.md"),
    ("bcr-2024-001-multipart-ur.md", RAW + "/Research/master/papers/bcr-2024-001-multipart-ur.md"),
    ("URTests.swift", RAW + "/URKit/master/Tests/URKitTests/URTests.swift"),
    ("BytewordsTests.swift", RAW + "/URKit/master/Tests/URKitTests/BytewordsTests.swift"),
    ("TestUtils.swift", RAW + "/URKit/master/Tests/URKitTests/TestUtils.swift"),
    (
        "ms-abs-crc32.html",
        "https://learn.microsoft.com/en-us/openspecs/office_protocols/ms-abs/06966aa2-70da-4bf9-8448-3355f277cd77",
    ),
]


def sha(n):
    return hashlib.sha256((src / n).read_bytes()).hexdigest()


header = [
    "# UR, bytewords and fountain-code vectors, extracted mechanically by scripts/extract_ur_vectors.py.",
    "# Fetched 2026-11-23. URKit test files are BSD-2-Clause Plus Patent (Blockchain Commons); used as data.",
]
for n, u in SOURCES:
    header.append(f"# {n}  {u}  sha256={sha(n)}")

mur = (src / "bcr-2024-001-multipart-ur.md").read_text()
byw = (src / "bcr-2020-012-bytewords.md").read_text()
ur5 = (src / "bcr-2020-005-ur.md").read_text()
urt = (src / "URTests.swift").read_text()
bwt = (src / "BytewordsTests.swift").read_text()
out = list(header)


def ints(s):
    return ",".join(x.strip() for x in s.split(",") if x.strip())


def add(k, v):
    out.append(f"{k}\t{v}")


add("crc32_wolf", re.search(r"XCTAssertEqual\(checksum, (0x[0-9a-f]+)\)", mur).group(1)[2:])
add("crc32_2_input", re.search(r'toData\(hex: "([0-9a-f]+)"\)', mur).group(1))
add("crc32_2", re.search(r"XCTAssertEqual\(checksum, (0x2f19f3bb)\)", mur).group(1)[2:])
add("sha256_in", re.search(r'let input = "(abcdbc[a-z]+)"', mur).group(1))
add("sha256_out", re.search(r'digest256.hex, "([0-9a-f]{64})"', mur).group(1))
nums = re.findall(r"let expectedNumbers = \[([0-9, ]+)\]", mur)
assert len(nums) == 3
for i, n in enumerate(nums, 1):
    add(f"rng{i}", ints(n))
add("sampler_samples", ints(re.search(r"let expectedSamples = \[([0-9, ]+)\]", mur).group(1)))
add("sampler_totals", ints(re.search(r"XCTAssertEqual\(sortedValues, \[([0-9, ]+)\]\)", mur).group(1)))
for m in re.finditer(
    r"findNominalFragmentLength\(messageLen: ([0-9_]+), minFragmentLen: ([0-9_]+), maxFragmentLen: ([0-9_]+)\), ([0-9_]+)\)", mur
):
    add("find_fragment_len", ",".join(x.replace("_", "") for x in m.groups()))
frs = re.search(r"let expectedFragments = \[(.*?)\]\n", mur, re.S).group(1)
add("fragments_1024", ",".join(re.findall(r'"([0-9a-f]+)"', frs)))
add("degrees", ints(re.search(r"let expectedDegrees = \[([0-9, ]+)\]", mur).group(1)))
add("degree_totals", ints(re.search(r"XCTAssertEqual\(sortedDegrees, \[([0-9, ]+)\]\)", mur).group(1)))
sh = re.search(r"let expectedResult = \[(.*?)\n    \]", mur, re.S).group(1)
add("shuffle", ";".join(ints(x) for x in re.findall(r"\[([0-9, ]+)\]", sh)))
fc = re.search(r"let expectedFragmentIndexes = \[(.*?)\n    \]", mur, re.S).group(1)
add("fragment_chooser", ";".join(ints(x) for x in re.findall(r"\[([0-9, ]+)\]", fc)))
add("part_cbor", re.search(r'XCTAssertEqual\(cbor.hex, "([0-9a-f]+)"\)', mur).group(1))
add("xor", ",".join(re.findall(r'data[123]\.hex, "([0-9a-f]+)"', mur)))
ep = re.search(r"func testEncoderCBOR.*?let expectedParts = \[(.*?)\n    \]", mur, re.S).group(1)
add("encoder_cbor_256_30", ",".join(re.findall(r'"([0-9a-f]+)"', ep)))
# Bytewords, BCR-2020-012
add("bw_body", re.search(r"\* Body as a hex string:\n\n```\n([0-9a-f]+)\n```", byw).group(1))
add("bw_crc", re.search(r"\* CRC32 Checksum:\n\n```\n([0-9a-f]+)\n```", byw).group(1))
blocks = re.findall(r"\* Bytewords[^\n]*:\n\n```\n(.*?)\n```", byw, re.S)
add("bw_standard", " ".join(blocks[0].split()))
add("bw_uri", "".join(blocks[1].split()))
add("bw_minimal", blocks[2].strip())
# URKit bytewords tests
for st, v in re.findall(r'Bytewords.encode\(input, style: \.(\w+)\) == "([a-z -]+)"', bwt):
    add(f"urkit_bw1_{st}", v)
din = re.search(r"let input = Data\(\[([0-9, ]+)\]\)\n        #expect", bwt).group(1)
add("urkit_bw1_input", "".join(f"{int(x):02x}" for x in re.findall(r"\d+", din)))
din = re.search(r"func test2\(\) \{\s+let input = Data\(\[(.*?)\]\)", bwt, re.S).group(1)
add("urkit_bw2_input", "".join(f"{int(x):02x}" for x in re.findall(r"\d+", din)))
std = re.search(r'let encoded = """\n(.*?)\n        """', bwt, re.S).group(1)
add("urkit_bw2_standard", " ".join(std.replace("\\", "").split()))
mn = re.search(r'let encodedMinimal = """\n(.*?)\n        """', bwt, re.S).group(1)
add("urkit_bw2_minimal", "".join(mn.replace("\\", "").split()))
# UR, BCR-2020-005 examples
add("ur5_seed_cbor", re.search(r"```\n(a10150c7[0-9a-f]+)\n```", ur5).group(1))
add("ur5_seed_ur", re.search(r"```\n(ur:seed/oyad[a-z]+)\n```", ur5).group(1))
add("ur5_multipart_example", re.search(r"```\n(ur:seed/1-3/[a-z]+)\n```", ur5).group(1))
# URKit UR tests
add("urkit_single_50", re.search(r'let expected = "(ur:bytes/hdey[a-z]+)"', urt).group(1))
add("urkit_parts_256_30", ",".join(re.findall(r'"(ur:bytes/\d+-9/[a-z]+)"', urt)))
Path(sys.argv[2]).write_text("\n".join(out) + "\n")

# ---- tables.rs ----
bw = re.findall(r"^0x[0-9a-f]{2}: ([a-z ]+)$", byw, re.M)
words = " ".join(bw).split()
assert len(words) == 256 and all(len(w) == 4 for w in words)
t = (src / "ms-abs-crc32.html").read_text()
t = re.sub(r"<(script|style)[^>]*>.*?</\1>", " ", t, flags=re.S)
t = html.unescape(re.sub(r"<[^>]+>", " ", t))
s = re.sub(r"\s+", " ", t)
i = s.index("crc32_table as unsigned integer [256] = Begin")
tab = re.findall(r"0x[0-9A-Fa-f]{8}", s[i : i + 6000])[:256]
assert len(tab) == 256
r = [
    "// Generated by scripts/extract_ur_vectors.py from primary sources. Do not edit.",
    "// WORDS: BCR-2020-012 'Word List', " + RAW + "/Research/master/papers/bcr-2020-012-bytewords.md",
    f"//   sha256 {sha('bcr-2020-012-bytewords.md')}",
    "// CRC32_TABLE: [MS-ABS] 5.1 32-Bit CRC Algorithm (the page BCR-2020-012 cites for CRC32),",
    "//   https://learn.microsoft.com/en-us/openspecs/office_protocols/ms-abs/06966aa2-70da-4bf9-8448-3355f277cd77",
    f"//   sha256 {sha('ms-abs-crc32.html')}",
    "",
    "/// The 256 bytewords, indexed by byte value.",
    "pub const WORDS: [&str; 256] = [",
]
for k in range(0, 256, 8):
    r.append("    " + ", ".join(f'"{w}"' for w in words[k : k + 8]) + ",")
r += ["];", "", "/// The CRC-32 table, as the algorithm in the source uses it.", "pub const CRC32_TABLE: [u32; 256] = ["]
for k in range(0, 256, 4):
    r.append("    " + ", ".join(tab[k : k + 4]) + ",")
r.append("];")
Path(sys.argv[3]).write_text("\n".join(r) + "\n")

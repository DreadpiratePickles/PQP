# Fixture specification

## §1 Notation

Plain text.

## §2 Constants

Constants.

## §3 Label registry

| Label | Purpose |
|---|---|
| cairn/v1/msg | message key |
| cairn/v1/tag | tag key |

## §4 Combiner

KDF(cairn/v1/msg, k); KDF(cairn/v1/tag, k).

## §7 Message frame

#### Frame: message entry

| Field | Bytes |
|---|---|
| version | 1 |
| counter | 4 |
| tag | 16 |

Total: 21

## §14 Requirement matrix

| ID | Verified by |
|---|---|
| R1 | test_r1 |
| R2 | test_r2 |
| R3 | test_r3 |
| R4 | test_r4 |
| R5 | test_r5 |
| R6 | test_r6 |
| R7 | test_r7 |
| R8 | test_r8 |
| R9 | test_r9 |
| R10 | test_r10 |
| R11 | test_r11 |
| R12 | test_r12 |

## §15 Deferred

TBD: introductions.

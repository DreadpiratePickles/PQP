# Worktree cleanup report

Disk before: /dev/disk3s5 926Gi 826Gi used 63Gi avail 93%. After: unchanged (nothing removed).

Removal was blocked by the agent-guard PreToolUse hook (destructive git). 47 worktrees are classified CANDIDATE (would be REMOVED) but were left in place.

| worktree | branch | action | reason | size |
|---|---|---|---|---|
| agent-a04c57aa9cd0d307a | s7/wallet-core | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 3.4G |
| agent-a089fddd7365cb3d4 | pqp/m7-followups | KEPT | locked | 4.9G |
| agent-a0d4abb8cff196876 | pqp/u7f6 | KEPT | locked | 5.6G |
| agent-a0eaa1ac76c25483a | docs/wallet-registry-plan | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 7.4M |
| agent-a12b452fbf9b9a8f1 | s7/wallet-adapters | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 4.4G |
| agent-a16cb82edbfd583da | s1/demo | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.7G |
| agent-a1714a005a8c8ffbf | docs/status-2026-11-23 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 8.9M |
| agent-a1e8175c055c063d6 | s1/node | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.8G |
| agent-a22122b63bf64b373 | s7/ferry-binding | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 3.3G |
| agent-a33ef130a854f5601 | oracle/m4b | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.5G |
| agent-a3574e730cda9a218 | oracle/m1-rulings-2 | ARCHIVED | dirty; committed to archive/wt-agent-a3574e730cda9a218 (kept) | 894M |
| agent-a3a1d8462ae6ecf9b | pqp/m7s-fixes | KEPT | locked | 5.1G |
| agent-a3c0fbea0e2cc8c6a | s6/registry | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.6G |
| agent-a4a491047eda7d68c | DETACHED | ARCHIVED | dirty; committed to archive/wt-agent-a4a491047eda7d68c (kept) | 285M |
| agent-a4ebfa25badb0e726 | pqp/u10-docs | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| agent-a50c141b65a39cdc6 | s1/rule-b | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.0G |
| agent-a5928f4e57332e5be | s1/pairing | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.8G |
| agent-a5c66e3987da58223 | pqp/review-oracle-c7 | KEPT | locked | 323M |
| agent-a667fb6bcc15c7cd1 | pqp/review-u7f6 | KEPT | locked | 3.2G |
| agent-a6ce1f1e22e38cdf9 | pqp/u4-capped-driver | KEPT | locked | 4.3G |
| agent-a723905ad53b296d8 | pqp/c9-build | KEPT | locked | 6.3G |
| agent-a787efae33ff5835f | m4a/build | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.2G |
| agent-a7a9b753a1e0c4a35 | pqp/oracle-c7-r2 | KEPT | locked | 6.2G |
| agent-a7b27e8c3497f308f | pqp/m7-fixes | KEPT | locked | 6.2G |
| agent-a81c6c84a375771d7 | pqp/review-c8-oracle | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 291M |
| agent-a86d1e0d0324dba0e | pqp/review-c9-oracle | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  12M |
| agent-a88e31d024cb2563a | s1/assemble | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 553M |
| agent-a8a33eec3d77785f7 | pqp/review-m7-slice | KEPT | locked | 5.3G |
| agent-a8ba5975d8d7c9f88 | fix/m1-store | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 3.0G |
| agent-a8bc7a9c96d9a2125 | pqp/u6-design | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  12M |
| agent-a934fc6f6895b6250 | m3/build | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 5.6G |
| agent-a9b5f2f4d8e330f92 | s1/final | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.3G |
| agent-aa1c2e4b88a95ed06 | s1/fixes | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.8G |
| agent-aad9eff14b44d86be | pqp/c7-build | KEPT | locked | 4.9G |
| agent-ab92d08456e1ed0dd | fix/m2-message-chain | ARCHIVED | dirty; committed to archive/wt-agent-ab92d08456e1ed0dd (kept) | 1.5G |
| agent-abe17dcba3b540a54 | pqp/u7-store-review | KEPT | locked | 3.3G |
| agent-ac21bcf17e12c9372 | fix/m1-store-rulings | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.5G |
| agent-ac4099c63b2c8edf9 | ci/speed | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 4.6G |
| agent-ac62496155bf70da9 | rebuild/base | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.5G |
| agent-ac7d87cacfe078334 | oracle/f0 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.0G |
| agent-acb3c612800c10975 | s1/wiring | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 2.4G |
| agent-acd73a185a9d6084e | pqp/review-c9-build | KEPT | locked | 5.7G |
| agent-acf09e527533f8d72 | archive/u5-round3-superseded | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 970M |
| agent-ad3afcb55c6b4d0c0 | f0/oracle-fix-2 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 3.2G |
| agent-ad3b388b9d59ad39d | wip/m3-oracle-draft | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 308M |
| agent-af2ff3a989a1ef2fc | pqp/u9-packet | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| agent-af5edeadefe46985e | f0/build | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 7.0G |
| bisect-base | DETACHED | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 9.9M |
| braid-pin | chore/braid-pin | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 9.0M |
| drop-seal | chore/drop-aead-seal | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 9.0M |
| freeze | docs/session-2026-11-24 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 9.1M |
| kimi-m4b-build | m4b/build-kimi | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 1.3G |
| kimi-m5a-oracle | oracle/m5a-draft | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 800M |
| m4b-erratum | oracle/m4b-erratum | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| m4b-review | review/m4b | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 7.4G |
| m7-accept | m7/accept-overtaken | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| m7-fix-review | review/m7-fix | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| m7-node | m7/node-ratchet | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  12M |
| m7-review | review/m7 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  11M |
| pq-agreement | model/pq-agreement | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  17M |
| pq-review | DETACHED | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 9.2M |
| r7-40 | s0/r7-40 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle | 638M |
| session-2026-11-25 | docs/session-2026-11-25 | KEPT (removal blocked by hook) | eligible: clean, on origin, idle |  10M |

## Archive branches
agent-a3574e730cda9a218|archive/wt-agent-a3574e730cda9a218|d9b3952|files=51|skipped:|status_after=0
agent-a4a491047eda7d68c|archive/wt-agent-a4a491047eda7d68c|c12a270|files=1|skipped:|status_after=0
agent-ab92d08456e1ed0dd|archive/wt-agent-ab92d08456e1ed0dd|9627dbc|files=20|skipped:|status_after=0

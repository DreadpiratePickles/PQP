# Review: P=QP 9211754 -> 62be9e1 (acceptance harness U11 + inbox edge tests)

Read-only review: git show/diff/log on refs only. No checkout, no cargo.

## Scope confirmed
- 12cf703..62be9e1 has no non-.md files (`git diff --name-only 12cf703 62be9e1 | grep -v '\.md$'` is empty).
- 9211754..12cf703 code: only crates/cairn-accept/src/{driver.rs,scenario.rs,lib.rs}, plus test files. checker.rs, mailbox.rs and src/bin/* are byte-identical, so no violation class, oracle or accept-bin summary changed.
- TDD order: 6d89e5c (RED) comes before 790cabd (fix), and 08ed698 (RED) before a535303 (feat). 790cabd and a535303 touch no test file (driver/scenario/lib/README only). e38a750, 692bab0 and e5b4257 are test-only commits that land after their fix.

## Q1 drain fix (790cabd): no silent pass path
- driver.rs:943-987 @12cf703: the probe loop runs to PROBE_BOUND_MS (45 min of node time, line 38). Every exit without both probes sent falls through to `Event::ProbeUnsent`, which is a violation (checker unchanged). The DrainEnd check for ProbeNotDelivered is unchanged.
- Nothing is skipped, truncated or excluded. The loop only exits early when both probes were sent and round>=2, the same rule as before.
- The timeout path is tested exactly: `an_unsent_probe_ends_at_the_bound_with_no_reboot` (u11_drain_probe_wait.rs) asserts `violations == [ProbeUnsent{0}, ProbeUnsent{1}]`, wait == bound, 0 reboots and the exact K-09 count.

## Q2 capped cell: adds coverage, existing cells unchanged
- `generate` is untouched. `generate_capped` uses its own XOR'd seed stream. `Step::Outage` is produced only by `generate_capped` and hand-built tests.
- `lost_from` starts as None and is cleared at the end of the steps (driver.rs ~893), so existing scenarios run unchanged up to the drain.
- accept.rs does not call `generate_capped`, so accept and accept-smoke seeds and params are unchanged.

## Q3 test edits: all add or strengthen
- inb_attack/budget.rs swaps a code-derived `hot_bound()` for the draft's 10,317. That is stricter, because the test now pins the spec value.
- cuts.rs and kept.rs each add a `steps > 0` premise.
- wrapper.rs changes `Expect::Any` to `Expect::Lost`, and the fuzz test now asserts its tally.
- refusal.rs (e620b82): `listed` is replaced by `served().view.is_some()`, which also asserts exactly one row, so it is stricter. It also adds the second-refusal and later-commit checks.
- f4a4445 only reshapes arguments.
- In e38a750 and 692bab0, the only non-comment removals are a loop reshaped to add seeds. e5b4257 widens the seeds from 3 to 8.
- The diff adds no `#[ignore]`, `cfg` gate or `should_panic`.

## Findings

M1 MAJOR (documented, not a code defect). 790cabd, driver.rs:903-916 (channels made lossless before the armed reboot) together with the checker having no lost-message class.
- On the old harness, seeds 1005047 and 3002023 ended as ProbeNotDelivered. That was the only way the gate ever surfaced the OPEN silent-loss finding: 78 and 83 accepted sends were unreadable to the peer.
- On the new harness both pass (`open_gate_stalls_heal_in_a_few_drain_rounds`). The same state is still reachable from a boot RESYNC lost in the lossy part, which the gate now reports as clean.
- Net effect: 2 of 40,000 detections become 0. status.md @62be9e1 lines 150-151 says exactly this ("The gate passes silent loss today").

M2 MINOR. 790cabd: liveness tolerance widened from about 60 s with reboots to 45 min without them.
- Example: a regression that keeps the K-09 gate shut, or a probe refused, for 1 to 44 min now passes clean. `Err(_)` retries any error.
- probe_wait_ms is not printed by accept.rs (unchanged, lines 138-149). Documented as open, on lane pqp/u11-wait.

M3 MINOR. The capped cell runs only as crate tests, not as a cell of make accept or accept-smoke. This is documented.

N1 NIT. crates/cairn-accept/README.md:25 @62be9e1 says the capped cell is pinned "for seeds 1 to 3". The test uses 1-8 (e5b4257).

## Counts / verdict
0 blocker, 1 major, 2 minor, 1 nit. No assertion was weakened and no oracle changed.

Verdict: YES WITH CONDITIONS.
1. The silent-loss row stays OPEN, and no 10,000-per-cell or exit-gate pass is claimed on this harness until the U11-SEE count lands.
2. accept results are not cited as liveness evidence until the probe-wait reporting (pqp/u11-wait) lands.

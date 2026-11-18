.PHONY: verify model model-roles push-check conformance conformance-done conformance-list accept-smoke accept

# Gate for every task. Every cargo line uses --locked, so a stale Cargo.lock
# fails instead of being rewritten. The bare-metal line builds the whole
# workspace except the host-only simulator, so a new crate is covered by
# default (the pairing-frodo feature stays off there: it needs std).
# `cargo deny --all-features` checks the optional dependency tree too.
verify:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked
	cargo test -p cairn-primitives --features pairing-frodo --locked
	cargo build --workspace --exclude cairn-sim --target riscv32imac-unknown-none-elf --locked
	cargo deny --locked --all-features check licenses advisories bans sources
	cargo clippy -p cairn-primitives --all-targets --features pairing-frodo --locked -- -D warnings
	python3.11 scripts/check_baremetal_graph.py
	python3.11 scripts/r7_budget.py docs/spec/cairn-wire-v0.3.md
	python3.11 scripts/run_py_tests.py
	python3.11 scripts/check_spec.py docs/spec
	python3.11 scripts/check_protected.py --require-core protected.sha256

# Symbolic model (Task 3). Not part of `verify`, because ProVerif is not on
# every machine; see model/README.md for how to install it.
PROVERIF ?= proverif
MODELS = model/pairing_p1.pv model/pairing_p2a.pv model/pairing_p2b.pv model/pairing_p2c.pv \
         model/pairing_p3_optical.pv model/pairing_p3_sas.pv model/pairing_p3_roles.pv model/messages.pv model/healing.pv

model:
	@command -v "$(PROVERIF)" >/dev/null 2>&1 || { echo "model: ProVerif not found ('$(PROVERIF)'); install it as model/README.md says, or run make model PROVERIF=/path/to/proverif"; exit 1; }
	python3.11 scripts/check_model.py run --proverif "$(PROVERIF)" --log target/model/run.log --results model/results.txt model/expected.json $(MODELS)

# Role-mixed pairing runs: each file is its single-orientation counterpart with
# the scenario's with_reverse argument set to true and no query changed. They
# take 10 to 23 minutes each (P2b is the longest), so they are not part of `model`.
# See model/README.md ("Role-mixed runs").
ROLE_MODELS = model/pairing_p2a_roles.pv model/pairing_p2b_roles.pv \
              model/pairing_p3_optical_roles.pv model/pairing_p3_sas_roles.pv
MODEL_ROLES_TIMEOUT_S ?= 10800

model-roles:
	@command -v "$(PROVERIF)" >/dev/null 2>&1 || { echo "model-roles: ProVerif not found ('$(PROVERIF)'); see model/README.md"; exit 1; }
	python3.11 scripts/check_model.py run --proverif "$(PROVERIF)" --timeout-s $(MODEL_ROLES_TIMEOUT_S) --log target/model/roles/run.log --results model/results_roles.txt model/expected_roles.json $(ROLE_MODELS)

# Absorb queue across two Braid epochs (Phase 1 plan Task 7). Not part of
# `model` or `verify`: a budget of 3 hours (10,800 s) per file, as model-roles.
# See model/README.md ("Absorb queue, two Braid epochs (Phase 1)").
PHASE1_MODELS = model/healing_queue.pv
MODEL_PHASE1_TIMEOUT_S ?= 10800

.PHONY: model-phase1
model-phase1:
	@command -v "$(PROVERIF)" >/dev/null 2>&1 || { echo "model-phase1: ProVerif not found ('$(PROVERIF)'); see model/README.md"; exit 1; }
	python3.11 scripts/check_model.py run --proverif "$(PROVERIF)" --timeout-s $(MODEL_PHASE1_TIMEOUT_S) --log target/model/phase1/run.log --results model/results_phase1.txt model/expected_phase1.json $(PHASE1_MODELS)

# Gate for every push: `make push-check && git push ...`. The scan's own exit
# status decides; never pipe it through another command (a pipe hid two
# findings on 2026-11-18 and the push went out; both were false positives).
push-check:
	gitleaks detect --no-banner

# Loop oracle targets. Filled in by the plan tasks named here; until then they
# fail on purpose so no loop can pass on a missing check.
conformance conformance-done conformance-list:
	@echo "not built yet: Phase 1 plan Task 8"; exit 1

accept-smoke accept:
	@echo "not built yet: Phase 1 plan Task 17"; exit 1

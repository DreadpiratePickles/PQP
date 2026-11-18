.PHONY: verify model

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
	python3.11 scripts/run_py_tests.py
	python3.11 scripts/check_spec.py docs/spec
	python3.11 scripts/check_protected.py protected.sha256

# Symbolic model (Task 3). Not part of `verify`, because ProVerif is not on
# every machine; see model/README.md for how to install it.
PROVERIF ?= proverif
MODELS = model/pairing_p1.pv model/pairing_p2a.pv model/pairing_p2b.pv model/pairing_p2c.pv \
         model/pairing_p3_optical.pv model/pairing_p3_sas.pv model/pairing_p3_roles.pv model/messages.pv model/healing.pv

model:
	@command -v "$(PROVERIF)" >/dev/null 2>&1 || { echo "model: ProVerif not found ('$(PROVERIF)'); install it as model/README.md says, or run make model PROVERIF=/path/to/proverif"; exit 1; }
	python3.11 scripts/check_model.py run --proverif "$(PROVERIF)" --log target/model/run.log --results model/results.txt model/expected.json $(MODELS)

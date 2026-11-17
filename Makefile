.PHONY: verify model

# Gate for every task. Packages not yet created are added to the bare-metal
# line by the task that creates them. Task 2 adds the two python lines.
verify:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	cargo test -p cairn-primitives --features pairing-frodo
	cargo build -p cairn-airtime -p cairn-chunk -p cairn-primitives --target riscv32imac-unknown-none-elf
	cargo deny check licenses advisories
	python3.11 -m unittest discover -s scripts/tests -v
	python3.11 scripts/check_spec.py docs/spec

model:
	@echo "model: not yet defined"
	@exit 1

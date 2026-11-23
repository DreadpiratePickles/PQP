# 2026-11-23 S7b wallet-link adapters

Branch `s7/wallet-adapters` (from `s7/wallet-core`, merged `origin/main` after PR #27). Built UR/bytewords/fountain
adapter (no `ur` crate: CC0 transitive dependency), USB/BLE envelope adapter, `cairn-wallet-demo` crate, `make wallet-demo`
in `make verify`. Sources fetched with URLs and SHA-256 in `crates/cairn-wallet-link/README.md`. Rulings in `decisions.md`.
Adapters receive through `adapters::node::receive` so the session binding is passed, never `None`.

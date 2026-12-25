kind: test: persistant-kv tests for the mutation survivors in stats, speed, fault, traced, copy, durability, tx_conformance and conformance
---
Adds unit tests in `persistant-kv` for the survivors of the mutation run in `stats.rs`, `speed.rs`, `fault.rs`, `traced.rs`, `copy.rs`, `durability.rs`, `tx_conformance.rs` and `conformance.rs` (the last with a `MemoryKv` wrapper that lies in one chosen way). `docs/MUTATION.md` records the scoped reruns with their `--list` controls, the survivors that remain and why, and what is still queued (`on_relational.rs`: 98 of 165 run, 67 queued, no result).

Dependencies moved to their newest crates.io versions, one commit each with `Cargo.lock`: tokio 1.55.0, uuid 1.30.0, napi 3.18.0, napi-derive 3.9.0, napi-build 2.8.0 and capant 0.1.38 (a patch release; the later breaking `Config::with` change is not applied). Each bump passed `cargo check --workspace --all-targets --all-features`.

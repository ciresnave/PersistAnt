kind: test: persistant-kv tests for the mutation survivors in stats, speed, fault, traced, copy, durability, tx_conformance and conformance
---
Adds unit tests in `persistant-kv` for the survivors of the mutation run in `stats.rs`, `speed.rs`, `fault.rs`, `traced.rs`, `copy.rs`, `durability.rs`, `tx_conformance.rs` and `conformance.rs` (the last with a `MemoryKv` wrapper that lies in one chosen way). `docs/MUTATION.md` records the scoped reruns with their `--list` controls, the survivors that remain and why, and what is still queued (`on_relational.rs`: 98 of 165 run, 67 queued, no result).

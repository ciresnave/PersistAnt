kind: persistant-redis mutation run: tests for the survivors
---
Tests and documentation only. A `cargo mutants --all-features` run over `persistant-redis` (105 mutants, `-j1`, against a `redis:8` container) left 12 missed and 5 timeouts; new unit tests in `src/lib.rs` and a live test in `tests/live.rs` kill 11 of the misses and 3 of the timeouts. What remains is listed in `docs/MUTATION.md`: one mutant that differs only at the last millisecond of a key's life, and two `data_prefix` mutants detected by the test timeout. The durability test (needs Docker control) was not part of the run.

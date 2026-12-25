kind: test: persistant-kv TextIndex tests, SQLite version-gate test, bound-transaction test; mutation record updated
---
Adds unit tests for `TextIndex` (`text.rs` had none), a `persistant-sqlx` test that `KvOnRelational::open` refuses SQLite older than 3.42, tests for `remove_prefix_erased` over SQLite, and a test for a bound `KvTx`. `docs/MUTATION.md` records the `text.rs` mutation run (107 mutants, a scoped rerun caught the 5 targeted survivors) and the partial shim runs, saying which mutants were queued and not run.

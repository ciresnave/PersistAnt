kind: persistant-tokio-postgres mutation run: tests for the survivors
---
Tests and documentation only. A `cargo mutants --all-features` run over `persistant-tokio-postgres` (138 mutants, `-j1`, against a `postgres:17` container) left 7 missed; new live tests in `tests/live.rs` (Debug output, explicit rollback and commit with the reported row count, SQLSTATE classes 08 and 57P, a rollback on a connection the server ended) kill 5 of them. The two that remain need a TLS server and are listed in `docs/MUTATION.md`; the TLS tests were not part of the run.

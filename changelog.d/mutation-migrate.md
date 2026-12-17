kind: tests for the survivors of a cargo-mutants run over persistant-migrate; one more justified row in docs/MUTATION.md (tests and docs only)
---
A `cargo mutants` run over `persistant-migrate` (87 mutants) missed nine. New tests pin the exit codes 3 to 7, both PostgreSQL URL spellings, the refusal of the snapshot-only flags by `up`, `status` and `verify-fresh`, and the newline joining of migration files that end without one. `docs/MUTATION.md` gains the `persistant-migrate` result and the one `persistant-core` survivor that cannot be reached. No library code changed.

kind: test: persistant-relational wrapper, SQL-helper and leaf-internal mutation survivors killed with named tests
---
The mutation record for `conformance.rs` lists, for each survivor of the earlier run, the test that now kills it and the mutant it fails on. New tests: `rel_defective_sqlite` (the `Defective` wrapper), unit tests for the SQL helpers, and `rel_leaf_faults` (a wrapper that alters one statement result, run on PostgreSQL 17, MariaDB 11.4 and SQLite). One survivor is argued equivalent, not proven; two earlier timeouts are recorded as unconfirmed.

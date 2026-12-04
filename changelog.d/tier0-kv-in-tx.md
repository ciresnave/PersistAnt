kind: key-value operations inside the caller's relational transaction
---
`KvOnRelational` gains `get_in`, `put_in`, `delete_in`, `put_if_absent_in`, `compare_and_swap_in` and `compare_and_delete_in`, which run on a transaction the caller began, so the program's own rows and its keys commit or roll back together. They never commit, roll back or retry, return `RelError` unchanged, and do not take the lock `batch` takes; nothing checks that the transaction came from this database. New leaf `kv.in_relational_transaction` (`persistant_kv::tx_conformance`), with three known-bad controls (autocommit inside the transaction, own writes not visible, rollback swallowed), recorded for PostgreSQL, MySQL, MariaDB and SQLite. Additive.

PersistAnt now takes `capant` 0.1.15, whose `write` no longer turns a fact map holding a semicolon, tab or line break into a file that reads back as something else: it writes `!unwritable` in its place, so a matrix with such a caller-supplied value is refused with an error when it is read, instead of being silently mis-read. The `RUSTSEC-2026-0543` (chrono) ignore is renewed once, to 2027-01-16; ROADMAP row 54 removes `chrono` from the `persistant-sqlx` decoder.

ROADMAP: tier-0 row order (PM, 2026-12-04), completeness rows 48 to 53 from a by-reading audit at `d3c8fe4`, and row 15 (bindings) reopened.

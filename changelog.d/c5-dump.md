kind: Added
---
`persistant_sqlx::dump` (feature `dump`, PostgreSQL): `dump` writes every table of the current schema, read in one snapshot, to a directory encrypted with `age` under a passphrase (plaintext only when asked for by name). `restore` loads it into a database with the same migrations and empty tables, and reads every table and trigger state back before it commits, so a difference rolls everything back. `check` verifies a directory without a database, and `table_digests` gives a row count and SHA-256 per table to compare two databases. Limits are in `docs/DESIGN-DUMP.md`.

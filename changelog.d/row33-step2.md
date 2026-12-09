kind: **BREAKING**: three relational capability leaves (two unique-index, one transaction-local setting); a `create_exclusive` power-cut target
---
**Machine test only:** a new power-cut target, `opendal-fs-create` (`create_exclusive` on `fs` with `atomic_write_dir` and `sync_directories()`, keys in new subdirectories; ROADMAP row 33 step 2). No matrix row for it until a run has measured it.

**BREAKING:** three relational capability leaves with their contract tests: `rel.unique_index.partial` (missing on MySQL and MariaDB), `rel.unique_index.expression` (missing on MariaDB) and `rel.session_setting` (a transaction-local setting a trigger reads; PostgreSQL only). `conformance::Leaf` has three new variants and `Leaf::ALL` is now `[Leaf; 18]` (was `[Leaf; 15]`). Run on SQLite, PostgreSQL 16, MySQL 8.4 and MariaDB 11.4; two mutations of the index probes caught on SQLite and two of the setting probe on PostgreSQL.

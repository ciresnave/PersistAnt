kind: **BREAKING**: six relational capability leaves (two unique-index, one transaction-local setting, one JSON column, one array column, one catalog read) and one key-value leaf (`kv.prefix_list.exactly_once`); a `create_exclusive` power-cut target
---
**Machine test only:** a new power-cut target, `opendal-fs-create` (`create_exclusive` on `fs` with `atomic_write_dir` and `sync_directories()`, keys in new subdirectories; ROADMAP row 33 step 2). No matrix row for it until a run has measured it.

**BREAKING:** six relational capability leaves with their contract tests: `rel.unique_index.partial` (missing on MySQL and MariaDB), `rel.unique_index.expression` (missing on MariaDB) and `rel.session_setting` (a transaction-local setting a trigger reads; PostgreSQL only), `rel.json` (a JSON column that refuses non-JSON text and is filtered by field; missing on SQLite), `rel.array` (a text array column filtered by element; PostgreSQL only) and `rel.catalog` (triggers and stored functions are listed by name; missing on SQLite). `conformance::Leaf` has six new variants and `Leaf::ALL` is now `[Leaf; 21]` (was `[Leaf; 15]`). Run on SQLite, PostgreSQL 16, MySQL 8.4 and MariaDB 11.4; two mutations of the index probes caught on SQLite and two each of the setting, array and catalog probes on PostgreSQL.

**BREAKING:** the key-value leaf `kv.prefix_list.exactly_once` (`kv.prefix_list`, and no key comes back twice, also when keys are written between pages) has its contract test. `persistant_kv::conformance::Leaf` has a new variant and its `Leaf::ALL` is now `[Leaf; 25]` (was `[Leaf; 24]`); `Defect::ListCursorIsInclusive` is its new known-bad control.

New: `persistant_relational::require_dialect(&backend, &Dialect::Postgres, &[16])` refuses a server of another dialect or an older version (`rel.dialect(d, min)`; MariaDB is not MySQL).

New: `persistant_sqlx::native::certify_bulk_copy` decides the leaf `rel.bulk_copy` (`COPY FROM STDIN` and `COPY TO STDOUT` keep quotes, line breaks, NULL and the empty string; PostgreSQL only).

**BREAKING:** relational capability leaf `rel.error.constraint_name` (a unique, a foreign-key and a check violation each report the declared constraint name): PostgreSQL only; missing on SQLite, MySQL and MariaDB, whose driver reports no name. `conformance::Leaf` has one more variant and `Leaf::ALL` is now `[Leaf; 22]`.

New crate `persistant-python` (`publish = false`): `open_kv(backend, needs=..., durability=..., path | url | url_env)` returns blocking `get`, `put` and `delete` over the registry; errors cross as `PersistAntError` with a `kind`; `decode_record` and `encode_record` read the same schema files and fixtures as the Node binding. Python 3.10 or later (PyO3 0.30.1, stable ABI). Verified by `python -m unittest` (CI job `python`).

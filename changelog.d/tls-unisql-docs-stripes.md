kind: **BREAKING**: `unisql` 0.28.0; `OpenOptions::with_tls`; MySQL batch stripes; docs
---
**`unisql` 0.28.0.** `persistant::relational::embed` (a re-export of `unisql-embed`) gains `Binding::EpochSeconds` and `Binding::JsonText`,
and `Rendered` gains `epoch_columns` and `json_columns`. A `Sql` that asks for a column codec is refused with
`RelError::Unsupported`.

**`registry::OpenOptions::with_tls`: a TLS policy for `open_named_with`.** `OpenOptions::with_tls(TlsPolicy)` (with `registry-postgres` or `registry-mysql`) secures every server connection a
registry open makes and overrides the URL's `sslmode`, so a program can require `VerifyFull` whatever URL it was
configured with. Any other backend refuses it (`OpenError::TlsUnsupported`) before touching anything. Tested against
loopback servers that offer no TLS, each with the same URL opened without the policy as the control
(`tests/registry_tls.rs`).

**MySQL and MariaDB key-value batches lock per-key stripes.** `KvOnRelational` on MySQL and MariaDB now locks one `persistant_kv_batch` row per stripe of the keys a batch names, as on PostgreSQL, in place of the one global row; `open` inserts rows 2..=256 (`INSERT IGNORE`). Measured with 8 workers on MySQL 8.4 and MariaDB 11.4: "store token" 2.7 to 3.0 times faster; with 1 or 2 workers up to 30 percent slower (`bench/mysql-store-lock-stripes.txt`). New tests `kv_batch_stripes_mysql` (6, in both CI server jobs); locking everything on stripe 1, and locking in operation order, each fail them on both servers.

Mixed versions on one store: an older process locks row 1 and a newer one locks stripes, so they do not exclude each other on that row and the deadlock it prevented can return; the retry is the backstop. A mixed run (8 workers each, the same three keys, 3 runs per server) lost no update and saw no error or retry.

**crate READMEs, documented public items, three examples.** Every published member crate has a `README.md` (its crates.io page). Every library crate warns on `missing_docs`, which CI's `-D warnings` turns into a failure; the 18 undocumented fields in `persistant-core` and `persistant-opendal` are documented.
New examples `relational`, `migrations` and `lease` (feature `registry-sqlite`), each run in CI.

**docs: upgrade guide (ROADMAP row 50) and a design note for non-Rust bindings (row 15).** New `docs/UPGRADING.md`: the code change at each breaking release from 0.5.0 on, and what happens to data an earlier version wrote (key-value tables, batch lock rows, typed records, leases, generated matrices). The stored-data statements come from reading the source; no old release was run against a new one.

New `docs/DESIGN-BINDINGS.md` (row 15): a design note only, nothing built; the record-schema question is proposed, not decided.

# Upgrading

What to change in your code at each breaking release, and what happens to data an earlier version wrote.
`CHANGELOG.md` has the full entry for each. Pre-1.0, a change of the **second** number is the breaking one.
Versions before 0.5.0 are not covered.

## Stored data

Read from the source, not tested by running an old release against a new one.

| Data | Format | Across versions |
|---|---|---|
| Key-value table `persistant_kv` | `k`, `v`, `expires_ms`; one definition per dialect | The column definitions have not changed since each dialect was added (PostgreSQL 0.4.22, SQLite 0.4.36, MySQL/MariaDB 0.5.1). Tables are created only if missing |
| `persistant_kv_batch` | lock rows | Created by `open` if missing (0.6.4). PostgreSQL gained rows 2 to 256 in 0.18.36; the existing row is kept. See "Rolling upgrades" |
| Typed records (`Store::put_record`) | JSON `{"kind", "schema", "data"}` | A newer `schema` or another `kind` is a typed error. An older `schema` goes through your `Record::upgrade` |
| Leases | `owner`, then `\0#`, then the fencing token in decimal | Written since 0.18.27. See "Leases" |
| Matrix files you generated | rows carry the crate's `MAJOR.MINOR` | Rows for another minor are not evidence: regenerate your own at each minor upgrade. The registry's built-in rows ship with the crate |

### Leases (0.18.27)

A lease written by an earlier version has no token suffix. It reads as token 0, and a 0.18.27 or later holder
cannot renew or release it: it takes the key over only after it expires. Upgrade every holder of a key together.

### Rolling upgrades across 0.18.36 (PostgreSQL)

Before 0.18.36 every `batch` locked one row; from 0.18.36 it locks one row per key stripe. While both run against
one database, an old and a new batch on the same key do not wait for each other on that lock. Preconditions still
hold, by reading the code (a `Require` locks the row it reads, and a write that requires absence is an insert that
refuses an existing row), and by one measurement:

Measured 2026-12-05, `persistant-kv` and `persistant-sqlx` 0.18.30 (crates.io) beside 0.19.0, one local
PostgreSQL 16, one process, three runs. Four workers of each version incremented one key (800 increments) and three
keys named in opposite orders (400 each); old and new raced for 200 pairs of absent keys. No update was lost, no
pair had two winners, no winner or a split write, and no call returned an error. The new side retried 39 batches
over the whole program (0.18.30 does not count its retries). Controls: a held old lock row stopped the 0.18.30 batch
and not the 0.19.0 one, and the same workers without preconditions lost updates (104 of 800 kept).

Not measured: other versions below 0.18.36, several processes or hosts, and batches whose writes have no
precondition.

### `fs-durable` on Windows (0.29.6)

`fs-durable` is now offered on Windows as well as Unix: it flushes the file and every directory from the key's up to the root before a change returns. Nothing to change in your code; a program that asks for `Durability::Machine` on blob leaves may now get `fs-durable` there.

Scope of the claim: six operations (`create_exclusive`, `write`, `replace_atomic`, `delete`, `append`, key-value `put`) each held 3 of 3 power cuts of a Windows Server 2025 guest on NTFS, in two runs (`matrix/opendal-machine-windows.tsv`). The stores without the directory flush held too, so those runs do not show what the flush adds on NTFS. Not covered: host power loss, the disk's own cache, ReFS, network shares, torn sectors, macOS. The runs are manual and not in CI.

## Breaking releases

### Next breaking release: PostgreSQL is its own feature

`sqlx`'s `postgres` driver is no longer compiled into every build of `persistant-sqlx`; a build for files, SQLite or MySQL
no longer carries `sqlx-postgres`. `PgBackend`, `PgTx`, `TestDb`, `persistant_sqlx::native` and `persistant_sqlx::advisory` now
need the feature `postgres` (`dump` and `bridge` switch it on themselves). What to change:

- Depending on `persistant-sqlx` directly: add `features = ["postgres"]` if you use any of those.
- Depending on `persistant` with `sqlx-driver` only and naming `persistant::sqlx_driver::PgBackend`: turn on
  `registry-postgres` (which enables `persistant-sqlx/postgres`) or depend on `persistant-sqlx` with `postgres` yourself.
- `registry-sqlite` and `registry-mysql` no longer pull `sqlx-postgres`; nothing to change unless you relied on that.
- `persistant-migrate` and `persistant-tokio-postgres` enable the feature for themselves.
- SQLite certification rows exist for the bundled SQLite of this release only (3.54.1). If your lockfile still resolves an older `libsqlite3-sys` (SQLite 3.51.3), the registry finds no row and reports the SQLite provider unmet until you update `libsqlite3-sys`; older versions are no longer served.

No stored data changes. `tests/driver_features.rs` measures which feature pulls which driver, with a mutation seen red.

### The `unisql` 0.36 and OpenDAL 0.60 release: minimum Rust 1.95

Every crate requires Rust 1.95. If you pass your own `opendal` types to PersistAnt, move to `opendal` 0.60 too
(its `Capability` fields became methods, among other changes).

### The release after 0.20.0: `unisql` 0.28.0

If you use `persistant::relational::embed`: give matches on `Binding` arms for `EpochSeconds` and `JsonText`, and
add `epoch_columns` and `json_columns` to `Rendered` literals. A `Sql` that asks for a column codec is refused with
`RelError::Unsupported`.

The same release changes MySQL and MariaDB batch locking from one row of `persistant_kv_batch` to one per key
stripe. While old and new processes share a store they do not exclude each other on the old row, so the deadlock
it prevented can return and the retry is the backstop. A mixed run (8 workers each, the same three keys, 3 runs per
server) lost no update and saw no error or retry. The retry is bounded (16 attempts), so under sustained
opposite-order contention `batch` can return an error.

### Next breaking release: the `chrono` features are gone

`persistant`'s `sql-chrono` and `persistant-relational`'s `chrono` are removed. Use `sql-jiff` (or `jiff`):
`DateTime<Utc>` becomes `jiff::Timestamp`, `NaiveDateTime`, `NaiveDate` and `NaiveTime` become
`jiff::civil::{DateTime, Date, Time}`. The text read and written is the same. `sqlx_query!` and
`sqlx_query_scalar!` now give date and time columns these `jiff` types, so the calling crate needs `jiff` as a
dependency and `sql-jiff` on. To keep `chrono` values at a call, use `sqlx::query!` with sqlx's own `chrono` feature.

### 0.20.0: `persistant-sqlx` no longer depends on `chrono`

If your `sqlx::query!` sites return `chrono` types, enable the feature yourself:
`sqlx = { version = "0.9", features = ["chrono"] }`. A PostgreSQL `date`, `timestamp` or `timestamptz` in year 10000
or later is now an error (it was text): select it as `::text`, or use `PgBackend::pool`. The `persistant` feature
`sql-chrono` and the `persistant-relational` feature `chrono` are deprecated here and removed by a later release (see
below); `sql-jiff` and `jiff` are the replacements (`CHANGELOG.md` says what `sqlx_query!` does not check with them).

### 0.19.0: a connection string with no TLS mode requires TLS

`persistant-sqlx` (`connect`, `connect_secret`), the registry (`open_named`) and `persistant-migrate`. A server
without TLS is now refused with "server does not support TLS". To keep a plain connection, say so in the URL:
`?sslmode=disable`, or `?ssl-mode=DISABLED` for MySQL and MariaDB. `Require` does not check the server's
certificate; use `sslmode=verify-full` (`ssl-mode=VERIFY_IDENTITY`) over an untrusted network. Versions before
0.19.0 can connect in plain text without an error: put `sslmode=require` or stronger in the URL.

### 0.18.0: `RelError` keeps the server's SQLSTATE and message

Add `..` to patterns on `UniqueViolation`, `ForeignKeyViolation` and `CheckViolation`. Add a `Database { .. }`
arm or a wildcard. A PostgreSQL error with no category of its own is now `Database`, not `Backend(String)`: read
its code and message through `server_error()`. A driver builds the variants with `RelError::unique_violation`,
`foreign_key_violation`, `check_violation` and `database`.

### 0.17.0: `ConnectOptions` is `#[non_exhaustive]`

Replace struct literals with `ConnectOptions::default().with_tls(..).with_max_connections(..)` and the other
`with_*` methods. `Endpoint::Url` is deprecated (a `-D warnings` build must change): use
`Endpoint::Secret(ConnectionSecret::literal(url))` or `Endpoint::url_env("NAME")`.

### 0.16.0: `conformance::Leaf::MaxValueSize`

An exhaustive match on the blob `Leaf` needs the new arm.

### 0.14.0: a `yes` matrix row needs its probe

`Matrix::lookup` and `enabled` answer `NoRow` for a `yes` row with no probe id, or with evidence from another
environment or past its age. Give each `yes` row in a hand-written matrix a `probe=<id>`.

### 0.13.0: `capant` 0.1

Your own `capant` dependency must be `0.1`. Give matches on its result types, `Role` and `Outcome` a wildcard arm.

### 0.12.0: selection is decided by `capant`

A hand-written matrix needs a `probe=<id>` on each `yes` row. `ProviderUnmet` gains `unverified`. The unmet text
`kv.ttl no-row` is now `kv.ttl unverified(no row)`.

### 0.11.0: `bench::Environment` gains `host`

Add `host: None` to struct literals. Data files without `host=` still parse.

### 0.10.0: `sql!` checks comparison operand classes

With `source = postgres`, a column compared with an operand PostgreSQL has no operator for no longer builds. Fix
the statement.

### 0.9.0: `sql!` needs a schema decision

Add `schema = "path"` (a snapshot or a `.sql` file) or `schema = none`, or provide `persistant-schema.json`
beside `Cargo.toml`. See `COMPILE-TIME-SQL.md` section 3.2.

### 0.8.0: `MigrateReport` gains `checksums`

Add the field to struct literals; a backend whose ledger keeps no checksum leaves it empty.

### 0.7.0: `RelationalBackend::begin` takes an `Isolation`

Pass `Isolation::ReadCommitted` for the old behaviour. An implementer of the trait adds the parameter, and
returns `RelError::Unsupported` for a level it does not know.

### 0.6.0: benchmarking types moved to `persistant-core`

Build a `persistant_kv::choose::Need` with `choose::need(&[Leaf], min, Workload, env)`; leaves and workloads are
now id strings, and `Why::Contract` carries `LeafFailure`s. The `persistant_kv::speed` paths still work.

### 0.5.0: minimum Rust 1.94

Every crate requires Rust 1.94.

kind: **BREAKING**: `persistant-sqlx` no longer depends on `chrono`; `connection()` added on its transactions
---
- `persistant-sqlx` no longer depends on `chrono` or enables sqlx's `chrono` feature (the
  `RUSTSEC-2026-0543` unmaintained notice, ROADMAP row 54). Its row decoder reads dates and times
  into `jiff` types.
  - **If your `sqlx::query!` sites return chrono types**, enable sqlx's `chrono` feature in your own
    `Cargo.toml`: `sqlx = { version = "0.9", features = ["chrono"] }`. Nothing else here provided it
    on purpose.
  - Date and time columns decode to the same canonical `Value::Text` as before: `2026-10-17`,
    `12:34:56.789`, `2026-10-17T12:34:56.789`, and with a trailing `Z` for `timestamptz` and MySQL
    `TIMESTAMP`; MySQL `TIME` as `-838:59:59`.
  - **One difference:** a PostgreSQL `date`, `timestamp` or `timestamptz` in year 10000 or later
    was text and is now an error naming the range (`jiff` ends at 9999). Select it as `::text`, or
    use `PgBackend::pool`. `infinity`, `-infinity` and `24:00:00` were errors and still are; only
    the wording of the error changed.

Added:

- `persistant-relational` feature `jiff` and `persistant` feature `sql-jiff`: `FromValue` / `ToValue`
  for `jiff::Timestamp`, `jiff::civil::{DateTime, Date, Time}`, reading and writing the same text as
  the `chrono` ones.
  - **They do not pass sqlx's own check.** With sqlx 0.9.1, a `jiff` value as a checked parameter or
    `query_as!` field does not compile, `as _` included. Under `sqlx-query-checked`, such a call needs
    the option `sqlx = none,` written inside the macro call, before the SQL string
    (`sqlx_query!(sqlx = none, "SELECT ..", value)`); that call then gets no sqlx check.
    `sqlx_query!` still gives date and time columns `chrono` types;
    name a `jiff` type in the column to change that.
- `PgTx::connection`, `MysqlTx::connection` and `SqliteTx::connection`: the transaction's own sqlx
  connection, so `sqlx::query!` and other sqlx statements run inside a PersistAnt transaction.

Deprecated:

- `persistant` feature `sql-chrono` and `persistant-relational` feature `chrono`
  (`RUSTSEC-2026-0543`). They work as before and will be removed in a later breaking release, no
  later than 2027-01-09.

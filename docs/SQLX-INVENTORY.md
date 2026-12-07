# Where PersistAnt uses SQLx, and what UniSQL offers there

Read at `06ca187` (this repository) and UniSQL `969ee68` (its `README.md`, `CHANGELOG.md` and `crates/unisql/src/lib.rs`; `09732ca` for `create.rs`), by reading
and `git grep`; nothing was built or measured for this page. We use UniSQL 0.29.1 and sqlx 0.9. The direction is to use
what UniSQL offers where that breaks nothing. This page changes no code.

UniSQL translates and reads SQL text. Its library does no I/O and links no driver (its own `lib.rs`), so everything that
talks to a server has **no answer** from it today.

Marks: **today** (UniSQL offers it), **named work** (it could, with the work stated), **no answer**.

| Category | Where we use SQLx | UniSQL | Can it move now without a breaking change? |
|---|---|---|---|
| Connections and pools | `PgBackend`, `MysqlBackend`, `SqliteBackend` (`persistant-sqlx`), `TestDb`, `PgSession`; SQLite is the bundled library sqlx links | no answer | No. `from_pool`, `pool()`, `connection()`, `OnPool`, `OnConn` and `advisory::*` take or return sqlx types |
| Execution and parameter binding | the three drivers; `native` COPY and identifiers (PostgreSQL) | no answer for execution; translation and parameter order: today | Already used where we translate (`persistant-kv`, the bridge macros). Nothing further |
| TLS policy | `persistant-sqlx/src/options.rs` (`TlsPolicy`, the URL's `sslmode` / `ssl-mode`), rustls through sqlx's feature | no answer | No |
| Error classification | SQLSTATE and driver errors into `RelError` | no answer | No |
| Row decoding and types | `persistant-sqlx/src/decode.rs`, `array.rs` into `persistant_relational::Value`; `jiff` on our side | no answer for decoding; column codec rewrites are in UniSQL 0.28.0; what is open is ours (our `embed` refuses them) | No |
| Checked-query macros | `persistant::sql!` checks with `unisql-macro-core` and UniSQL's DDL reading, not sqlx. `sqlx_query!` reads `.sqlx` offline records; the `sqlx-query-checked` feature also runs `sqlx::query!` | `sql!` side: today. Parameter and result types as a live server reports them: no answer (our `.sqlx` records come from sqlx) | Already moved for `sql!`. The bridge exists to accept sqlx's argument shape and records |
| Migrations: loading | `persistant-migrate` `load_dir` uses `sqlx::migrate::Migrator`; public `migrations_from_sqlx` | no answer | Not through UniSQL. Our own loader would have to match sqlx's file naming, flags and checksums; `migrations_from_sqlx` stays |
| Migrations: ledger | `_sqlx_migrations`, written by our own runner in the three drivers, SHA-384 of the text, checked against sqlx's constructor | no answer (by design: ROADMAP row 57) | Not applicable: the shape is a compatibility promise and does not change |
| Schema reading from files | `snapshot --from-files`, `sql!` | today (`schema_from_ddl`) | Already moved |
| Schema reading from a server | `catalog` queries run through the drivers | no answer for running them; UniSQL has snapshot types | No |
| Transactions, savepoints, isolation, locks | `PgTx`, `MysqlTx`, `SqliteTx`, `begin_with` | no answer | No |
| DDL we run ourselves | `persistant_kv` tables: hand-written per dialect (`persistant-kv/src/translate.rs`) | named work: the `CREATE TABLE` subset (branch `lane/mappings`, not released) would have to give the same column types as ours (MySQL `VARBINARY(1024)` key, `LONGBLOB` value), proven per server. At `09732ca` (`lane/mappings`) it writes `LONGBLOB` for `bytea` and says that cannot be a whole key, so it cannot produce our MySQL and MariaDB tables yet | No |
| DDL of callers | executed as written | named work only as an opt-in authoring step (row 57) | Not applicable |

## Order for UniSQL

Nothing else can move today: what UniSQL offers (translation, DDL reading, the checked macro) we already use. In the
order that would let PersistAnt use more of it:

1. The `CREATE TABLE` subset (PostgreSQL to MySQL, MariaDB, SQLite), released, with types stated per dialect, including a bounded `bytea` key on MySQL and MariaDB (UniSQL's own first priority).
2. (Not UniSQL's work) Column codecs, already in 0.28.0: PersistAnt applying them in `embed`.
3. Parameter and result typing that does not need sqlx's offline records (needs a schema; UniSQL's DDL reading is the
   start).

Dialects in use here: PostgreSQL, MySQL, MariaDB, SQLite.

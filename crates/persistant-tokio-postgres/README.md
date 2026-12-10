# persistant-tokio-postgres

PersistAnt's relational driver for PostgreSQL over [`tokio-postgres`](https://crates.io/crates/tokio-postgres).

`TokioPgBackend` implements `persistant_relational::RelationalBackend` on a `deadpool-postgres` pool, for a program that already uses `tokio-postgres` and does not want a second driver. It takes the same statements and returns the same values and error classes as `PgBackend` in `persistant-sqlx`: the tests run both on one PostgreSQL 16 server and require every relational and key-value leaf to come out the same.

```rust,ignore
let db = TokioPgBackend::connect("postgres://app@db.example/app").await?;
let rows = db.query("SELECT $1::bigint + 1", &[Value::Int(41)]).await?;
```

The connection is encrypted unless the URL says `sslmode=disable`. By default the server's certificate is not checked; use `connect_with` and `TlsPolicy::VerifyFull` to check it.

Migrations (`persistant_relational::Migrates`) are kept in sqlx's `_sqlx_migrations` table under sqlx's advisory lock, so this driver, `persistant-sqlx` and `sqlx migrate run` can share a database. `Bounded` puts a timeout on every call.

The registry does not offer this driver yet.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

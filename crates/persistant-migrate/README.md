# persistant-migrate

A command-line tool for PersistAnt migrations on PostgreSQL, SQLite, MySQL and MariaDB.

```text
persistant-migrate <up|status|verify-fresh> --dir DIR [--url URL] [--allow-remote]
persistant-migrate snapshot [--scratch --dir DIR] [--url URL] [--out FILE] [--check] [--allow-remote]
persistant-migrate snapshot --from-files --dir DIR --dialect D [--out FILE] [--check]
```

The URL may come from `PERSISTANT_DATABASE_URL` (preferred: other users of the machine can see a command line). A target that is not loopback, a unix socket or an SQLite file is refused without `--allow-remote`. A server URL that names no TLS mode requires TLS. The ledger is sqlx's `_sqlx_migrations`, so `sqlx migrate run` can be used on the same database. Down files are checked for pairing, never run.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

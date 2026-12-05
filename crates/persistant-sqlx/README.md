# persistant-sqlx

PersistAnt's relational driver over sqlx.

PostgreSQL by default; features `sqlite` (compiles the bundled C library) and `mysql` (MySQL and MariaDB). Feature `bridge` runs `persistant::sqlx_query!` statements on an sqlx pool or connection. Failures are classified into `persistant_relational::RelError`. The concrete sqlx pool stays available, so `sqlx::query!` keeps working.

A server connection string that names no TLS mode requires TLS. For a server without TLS, say so: `?sslmode=disable` (MySQL: `?ssl-mode=DISABLED`).

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

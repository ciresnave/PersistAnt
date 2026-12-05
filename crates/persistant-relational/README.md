# persistant-relational

PersistAnt's relational kind: a deliberately small `RelationalBackend` trait, portable values and typed error classification. No driver.

The trait runs a statement with parameters, begins a transaction, and reports the dialect and server version. It is not a query builder or a row mapper. `persistant-sqlx` is a driver.

Features: `sql` (the value the `persistant::sql!` macro expands to), `catalog` (schema snapshot), `uuid`, `chrono`, `json`, `tracing`.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

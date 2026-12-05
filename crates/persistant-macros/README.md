# persistant-macros

The compile-time SQL macro behind `persistant::sql!`.

Use it through the `persistant` crate (feature `sql-macros`), not directly. The statement is parsed in the source dialect and translated by UniSQL for every named target at build time; what cannot be translated is a compile error. Nothing is looked up in a database.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/COMPILE-TIME-SQL.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/COMPILE-TIME-SQL.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

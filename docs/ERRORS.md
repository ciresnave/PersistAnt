# Errors: what to retry, what refuses at open, what a stalled server does

Each claim names the test that holds it. **"Code only"** marks a claim read from the source with no test of its own.
Match the enums with a wildcard arm where they are `#[non_exhaustive]`.

## Relational: `RelError`

| Variant | Meaning | Retry? | Test |
|---|---|---|---|
| `Serialization` | The transaction could not be serialised, or (MySQL, MariaDB 1205; SQLite busy or locked) a lock was not obtained in time | Yes: roll back, then run the **whole** transaction again, a bounded number of times | `rel.isolation.serializable` leaf; the MySQL and SQLite codes are code only |
| `Deadlock` | The server chose this transaction as the victim | Yes, as above | `rel.error.deadlock` leaf |
| `Unavailable` | The server could not be reached or went away, or the pool timed out or is closed | Reconnect and retry only what is safe to run twice: if it was a write or a commit, whether it took effect is unknown | `rel.error.unavailable` leaf (a killed connection); `persistant-sqlx/tests/tls.rs`, `an_exhausted_pool_is_an_error_after_the_bound_not_a_hang` (the pool case); the unknown outcome is code only |
| `Timeout` | `Bounded` cut the call off | As `Unavailable`. A transaction that saw one refuses everything but rollback, and applies nothing | `persistant-sqlx/tests/bounded.rs` |
| `UniqueViolation`, `ForeignKeyViolation`, `CheckViolation`, `NotNullViolation` | A constraint rejected the statement | No: the same statement fails again | `rel.error.unique`, `rel.foreign_key`, `rel.check_constraint` and `rel.error.not_null` leaves |
| `Database` | PostgreSQL gave a code with no category here; read `server_error()` | Depends on the code | `persistant-sqlx/tests/server_error.rs` |
| `Unsupported` | The backend cannot do it and does not approximate | No | `sql_ext` tests |
| `Backend` | Anything else (decode, bind, protocol). **On MySQL, MariaDB and SQLite an unclassified server error lands here**, not in `Database` | No by default | code only |

PostgreSQL's `statement_timeout` (`57014`) and `lock_timeout` (`55P03`) arrive as `Database`, not `Timeout` or
`Serialization` (code only: `classify` in `persistant-sqlx/src/lib.rs`).

## Key-value: `KvError`

| Variant | Retry? | Test |
|---|---|---|
| `TimedOut` | A batch applied nothing. A single write may or may not have happened | `persistant-sqlx/tests/bounded_sqlite.rs`, `kv.bounded_call` leaf |
| `Unsupported` | No | conformance suite |
| `Corrupt` | No: the stored record cannot be decoded | code only |
| `Backend` | Unknown from the type alone; the text is the driver's | code only |

`batch` on a relational store already reruns a batch the server aborted as a deadlock or serialisation victim, up to 16
times (`batch_retries()` counts them); after that it returns `Backend`. The single-key operations do not retry (code only:
`persistant-kv/src/on_relational.rs`).

`cas::update` stops after a bounded number of lost races with `UpdateError::Contended` and has written nothing; calling it
again is safe (`persistant-kv/src/cas.rs`, `a_key_that_always_changes_is_contended_after_the_bound_and_runs_the_closure_each_time`).

## Blob: `BlobError`, and the record store: `Error`

* `BlobError::Changed`: the value was replaced between `stat` and the read. `stat` again and restart the read
  (`persistant-blob/src/stream.rs`).
* `BlobError::Unsupported`: no. `BlobError::Backend`: the driver's text; not classified.
* `Error::NotFound` and `Error::AlreadyExists` are answers, not failures. A disk or network failure is `Error::Backend`
  (`tests/records.rs`, `a_backend_error_other_than_not_found_is_not_none`).
* `Error::Corrupt`, `KindMismatch`, `SchemaUnsupported`, `UpgradeFailed`: retrying reads the same bytes
  (`tests/records.rs`).

## Refused at open, before any data is touched

* `Error::Refused` lists every declared need the backend cannot give (`tests/capabilities.rs`).
* `OpenError::{UnknownBackend, WrongEndpoint, Unmet, BoundRequired, BoundUnsupported, LiveCheckUnsupported}`
  (`tests/registry.rs`).
* `OpenError::ServerMismatch` and `LiveCheck` come after connecting, with nothing left written
  (`tests/registry_servers.rs`).
* `OpenError::Open` is the only one worth retrying, and only when the cause is the server being away: the text does not
  say which (code only).

## Migrations: `MigrateError`

`ChecksumMismatch` (an applied migration was edited) and `NewerThanProgram` (the database is ahead of the program) need
a person (`persistant-sqlx/tests/migrations.rs`). `Failed` names the version and the database's `RelError`; that
migration's transaction was rolled back. `Dirty` needs a person (code only).

## A stalled server

A server that cannot make progress may never answer. MySQL on a full disk does exactly that: no result and no error
while it waits for space (observed in run 39325665814; `persistant-sqlx/src/bounded.rs`). PostgreSQL and SQLite
reported the full disk as an error in the same exercise (`persistant-kv/src/choose.rs`).

Nothing is bounded unless you ask. Wrap a relational backend in `Bounded`, or open through the registry with
`kv.bounded_call` and a `call_bound` ([for store users](REGISTRY-FOR-STORE-USERS.md)). `memory` and `fs` cannot be
bounded and refuse the option.

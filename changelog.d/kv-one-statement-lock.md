kind: **BREAKING**: more OpenDAL errors are `BlobError::Io`; one statement for a batch's stripe locks; `SecretSource`; `rel.trigger`; `ops.pitr`
---
A key-value batch on PostgreSQL, MySQL and MariaDB takes all its stripe locks with one statement, in ascending order, instead of one statement per stripe. No speed change is claimed. Verified: the row 47 tests on PostgreSQL 16 and MySQL 8.4, and a new ordering test that fails when the sort is reversed.

**BREAKING:** an OpenDAL `IsADirectory`, `NotADirectory` or `AlreadyExists` that is returned as an error is now `BlobError::Io`, as `NotFound` and `PermissionDenied` already were, and so is any OpenDAL error whose direct source is an I/O error (on Unix a read of a directory); a caller matching `Backend` for these must also match `Io`. Fixed: an executable file whose metadata cannot be read after creation is removed (not covered by a test: the failure cannot be induced). `BlobError::io_kind` documents that `Store` errors do not carry the kind.

**BREAKING:** `ConnectionSecret` is now `#[non_exhaustive]` and has a `Custom` variant for a program's own `SecretSource` (`ConnectionSecret::custom`); an exhaustive `match` needs a wildcard arm. `Debug` prints the source's label only, and two custom secrets are equal when their labels are. Verified: unit tests in `persistant-relational`.

New capability leaf `rel.trigger` (row 12), and `conformance::Leaf::ALL` has 15 entries. Verified on SQLite, PostgreSQL 16, MySQL 8.4 and MariaDB 11.4, with the schema without the trigger as the known-bad control.

`ops.pitr` (row 5) is measured: on for PostgreSQL 16 (base backup and archived WAL) and MariaDB 11.4 (dump and binary log), in `matrix/sqlx-pitr-*.tsv`. It says the method restores to an instant, not that your deployment takes backups. MySQL is untested.

kind: **BREAKING**: a `NOT NULL` violation is `RelError::NotNullViolation`, no longer `CheckViolation`; two relational error leaves
---
**BREAKING:** every driver (sqlx PostgreSQL, MySQL, MariaDB and SQLite, and tokio-postgres) now reports `NULL` for a `NOT NULL` column as the new variant `RelError::NotNullViolation`. Code that matched `CheckViolation` to catch it needs a `NotNullViolation { .. }` arm. A driver outside this project builds it with `RelError::not_null_violation`. On MySQL and MariaDB, leaving out a `NOT NULL` column with no default (error 1364), until now `Backend`, is this variant too.

**BREAKING:** relational capability leaves `rel.error.not_null` and `rel.error.unavailable` (after the server kills a transaction's connection, its next statement is `RelError::Unavailable`; missing on SQLite). `conformance::Leaf` has two new variants and `Leaf::ALL` is now `[Leaf; 24]`. Run on SQLite, PostgreSQL 16 (both drivers), MySQL 8.4 and MariaDB 11.4; two mutations of the drivers' classification caught.

New crate `persistant-c` (`publish = false`): a C ABI over the registry's key-value surface (`include/persistant.h`): `persistant_kv_open` takes its options as JSON, with no default for needs or durability; every failure is a status code plus a JSON object with a `kind`. Verified by a C program (CI job `c`, AddressSanitizer and UndefinedBehaviorSanitizer on Linux; MSVC on Windows by hand).

`persistant-tokio-postgres` has migrations (`Migrates`), kept in sqlx's `_sqlx_migrations` table under sqlx's advisory lock, so both drivers can share a database, and `Bounded`, the per-call timeout, which moved to `persistant-relational` (feature `bounded`; `persistant_sqlx::Bounded` is the same type). Verified on PostgreSQL 16 by running both drivers against one schema.

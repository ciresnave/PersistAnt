# Design: encrypted dump, per-table digest, restore check (adoption candidate C5)

Status: built, PostgreSQL only. Assigned by pm-ants 2026-12-09. The need is Humboldt's (`docs/ADOPTION-PLAN.md` at
`8e1a304`, section 2); its `backend/src/transfer.rs` is the working example this follows. Both are CireSnave's code.

## Where it lives

`persistant_sqlx::dump`, behind the feature `dump` (off by default: it adds `age`, `sha2`, `serde`). PostgreSQL only,
because it uses `COPY`. Not a trait: there is one consumer and one engine.

## Calls

- `dump(&PgBackend, dir, &DumpOptions)`: every table of the current schema into a new directory.
- `restore(&PgBackend, dir, &RestoreOptions)`: into a database that already has the schema and holds no rows.
- `check(dir, &Encryption)`: the directory against itself, no database.
- `table_digests(&PgBackend, &exclude)`: row count and SHA-256 per table, to compare two databases.

## What is promised

- **One snapshot.** The dump reads inside one `REPEATABLE READ READ ONLY` transaction.
- **Encrypted unless the caller says otherwise.** `Encryption::Plaintext` must be written out; a reader that expects
  one kind refuses the other.
- **A digest that does not depend on the database.** SHA-256 of the table's `COPY` text, rows ordered by their text
  under collation `"C"`, with the settings that change rendering pinned.
- **Restore is all or nothing, and is checked before commit.** Same migration ledger, same tables and columns, empty
  tables (except those the caller names in `replace`), then every table's digest read back from the target and
  compared, and the triggers' states compared. Any difference rolls back.
- **No silent partial read.** `row_security = off`, so a role under row-level security gets an error, not fewer rows.

## Encryption

`age`. The passphrase seals only the manifest (scrypt, one derivation per dump, not one per table). The manifest holds
a fresh key that the table files are encrypted to (`age`'s post-quantum hybrid, `age::pq`), and the SHA-256 of each table's plaintext.

## Limits

- The current schema only. Schema (DDL) is not dumped: apply migrations first.
- Each table is held in memory while it moves. For one application's database, not a warehouse.
- A foreign-key cycle between two or more tables is refused. A table that references itself is fine.
- Table inheritance other than partitioning is refused. Large objects are not dumped.
- The restoring role must own the tables (it disables user triggers during the load).
- `setval` is not undone by a rollback, so sequences are set last, after every check has passed.
- On Unix the directory is `0700` and files `0600`. On Windows they inherit the parent's permissions.

## Not built

A command-line front end, database-to-database transfer without a directory, SQLite and MySQL.

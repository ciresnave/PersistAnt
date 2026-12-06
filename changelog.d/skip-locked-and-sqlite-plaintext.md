kind: `rel.skip_locked` leaf; `storage.no_plaintext_at_rest` is tested on SQLite's files
---
- New leaf `rel.skip_locked` (`persistant_relational::conformance::Leaf::SkipLocked`): `SELECT .. FOR UPDATE
  SKIP LOCKED` on another connection returns, without waiting, exactly the rows no open transaction holds
  locked, and all of them once it ends. Recorded on for PostgreSQL, MySQL and MariaDB, off for SQLite, which
  has no row locks.
- The `sqlite` matrix records `storage.no_plaintext_at_rest` off (`missing`) on `sqlite`,
  `sqlite-full` and the secure profile: a canary written through the layer is found raw in the
  database and in the rollback journal or the WAL, read while a transaction is open. `secure_delete`
  does not change this: it is not encryption. No behaviour changes.
- `persistant-sqlx` 0.8.3 to 0.18.39 are yanked for returning a wrong MySQL TIMESTAMP on a non-UTC session;
  `persistant` and `persistant-migrate` 0.8.3 to 0.17.12 are yanked because they can only resolve to those
  `persistant-sqlx` versions.

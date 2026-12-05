kind: `storage.no_plaintext_at_rest` is tested on SQLite's files
---
- The `sqlite` matrix records `storage.no_plaintext_at_rest` off (`missing`) on `sqlite`,
  `sqlite-full` and the secure profile: a canary written through the layer is found raw in the
  database and in the rollback journal or the WAL, read while a transaction is open. `secure_delete`
  does not change this: it is not encryption. No behaviour changes.

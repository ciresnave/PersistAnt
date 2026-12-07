kind: `kv.in_relational_transaction`: `batch` and the scans in a transaction
---
- `KvOnRelational::batch_in`, `ordered_scan_in` and `ordered_scan_values_in` run on the caller's transaction,
  like the six `*_in` methods before them. `batch_in` runs under a savepoint: a failed `Require`, or a put that
  required absence and lost, returns `Ok(false)` and the caller's transaction is as it was before the call. It
  takes no stripe locks and never retries (an error is returned unchanged), so it can be a deadlock victim.
- The leaf now checks all three, with two new known-bad controls (a failed batch that leaves its writes; a
  scan that ignores the transaction's rows). Mutation: removing the `ROLLBACK TO SAVEPOINT` fails the leaf on
  SQLite ("a failed batch leaves no write behind"). Run on SQLite, PostgreSQL 17 and MySQL 8.4; MariaDB in CI.
- Additive; no change to `KvBackend`.

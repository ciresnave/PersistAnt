kind: opening a store no longer blocks batches on MySQL and MariaDB
---
- `KvOnRelational::open` first counts the lock rows with a plain read and inserts only when one is missing.
  Before, every open ran `INSERT IGNORE` over all of them: while a batch held one, the open waited and kept
  locks on the rows below it, so batches on those stripes waited too (reproduced on MariaDB 11.4.13 and
  MySQL 8.4.13). Seeding a database that is short of rows is unchanged and can still wait the same way.

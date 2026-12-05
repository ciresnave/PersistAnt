kind: MySQL and MariaDB key-value batches lock per-key stripes
---
`KvOnRelational` on MySQL and MariaDB now locks one `persistant_kv_batch` row per stripe of the keys a batch names, as on PostgreSQL, in place of the one global row; `open` inserts rows 2..=256 (`INSERT IGNORE`). Measured with 8 workers on MySQL 8.4 and MariaDB 11.4: "store token" 2.7 to 3.0 times faster; with 1 or 2 workers up to 30 percent slower (`bench/mysql-store-lock-stripes.txt`). New tests `kv_batch_stripes_mysql` (6, in both CI server jobs); locking everything on stripe 1, and locking in operation order, each fail them on both servers.

Mixed versions on one store: an older process locks row 1 and a newer one locks stripes, so they do not exclude each other on that row and the deadlock it prevented can return; the retry is the backstop. A mixed run (8 workers each, the same three keys, 3 runs per server) lost no update and saw no error or retry.

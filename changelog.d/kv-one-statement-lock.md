kind: one statement for a batch's stripe locks
---
A key-value batch on PostgreSQL, MySQL and MariaDB takes all its stripe locks with one statement, in ascending order, instead of one statement per stripe. No speed change is claimed. Verified: the row 47 tests on PostgreSQL 16 and MySQL 8.4, and a new ordering test that fails when the sort is reversed.

kind: `KvOnRelational` creates its MySQL and MariaDB table through UniSQL
---
`persistant_kv` on MySQL and MariaDB is now UniSQL's translation of one PostgreSQL `CREATE TABLE` with a
bounded `bytea` key, instead of a hand-written statement. The columns are unchanged (compared on each server
through `information_schema`); existing tables are left alone. SQLite stays hand-written, because UniSQL writes a
`STRICT` table there. ROADMAP row 59.

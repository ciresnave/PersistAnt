kind: relational Node.js binding on MySQL and MariaDB
---
`crates/persistant-node` (not published) now builds with `registry-mysql`, so `openRel` opens `mysql` and `mariadb`; CI runs `test/rel_mysql.test.mjs` against both servers. `docs/DESIGN-BINDINGS.md` section 6 is corrected on two points the tests found: a `TINYINT(1)` holding 0 or 1 reads as a boolean on these two servers, and their driver reports an error's kind without server fields.

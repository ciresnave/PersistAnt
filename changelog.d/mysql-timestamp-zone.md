kind: `persistant-sqlx`: a MySQL `TIMESTAMP` is given as UTC or refused
---
- `persistant-sqlx` (MySQL and MariaDB), 0.8.3 to 0.18.39: under a session `time_zone` other than
  UTC (set by the URL's `timezone` parameter or by `SET time_zone`), a `TIMESTAMP` was returned as
  that zone's wall clock labelled `Z`, a wrong instant. Reading one under such a session is now an
  `Unsupported` error; set `time_zone` to `+00:00` (sqlx's default) or select it as text with
  `CAST(.. AS CHAR)`. A query that returns a `TIMESTAMP` now asks the session for its zone, one
  more round trip.
- The refusal comes after the statement ran. A `RETURNING` statement outside a transaction is rolled
  back when refused (it now runs in one); a stored procedure that writes and returns a `TIMESTAMP`
  keeps what it wrote. Inside your own transaction, roll it back. Statements run directly on
  `MysqlBackend::pool` are sqlx's own and are not checked. A procedure that changes `time_zone` and
  restores it while returning rows is not detected, and after a refused or accepted `TIMESTAMP`
  query `FOUND_ROWS()` answers for the zone check.

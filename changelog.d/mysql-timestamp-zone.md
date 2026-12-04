kind: `persistant-sqlx`: a MySQL `TIMESTAMP` is given as UTC or refused
---
- `persistant-sqlx` (MySQL and MariaDB), 0.8.3 to 0.18.39: under a session `time_zone` other than
  UTC (set by the URL's `timezone` parameter or by `SET time_zone`), a `TIMESTAMP` was returned as
  that zone's wall clock labelled `Z`, a wrong instant. Reading one under such a session is now an
  `Unsupported` error; set `time_zone` to `+00:00` (sqlx's default) or select it as text with
  `CAST(.. AS CHAR)`. A query that returns a `TIMESTAMP` now asks the session for its zone, one
  more round trip.

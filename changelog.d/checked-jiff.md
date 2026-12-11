kind: sqlx check compiles with date and time values
---
Fixed: with feature `sqlx-query-checked`, `sqlx_query!`, `sqlx_query_as!` and `sqlx_query_scalar!` did not compile
when a parameter or column was a date or time, because sqlx's macros do not know `jiff`. In the never-run check only:
a date or time argument is not type-checked by sqlx (the others still are), and a statement with a date or time column
is checked by `query_as_unchecked!`, which verifies the SQL, the parameter count and the column names but no types.
The bridge now looks for `.sqlx` data where sqlx does, not only in `SQLX_OFFLINE_DIR`
(`crates/persistant-sqlx/tests/sqlx_checked_dates.rs`).

kind: the MySQL and MariaDB driver keeps the server's SQLSTATE and message
---
`persistant-sqlx` (feature `mysql`): `UniqueViolation`, `ForeignKeyViolation`, `CheckViolation` and `NotNullViolation` now carry a `ServerError` with `sqlstate` and `message` (`RelError::server_error()`, and `server` in the bindings). MySQL reports no table, column or detail, and the driver reports no constraint name. The message can quote row values. An error the driver does not classify is still `Backend`. Tested on MySQL 8.4 and MariaDB 11.4 (`tests/server_error_mysql.rs`).

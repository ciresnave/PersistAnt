kind: the expiry/count parity test no longer shares a database file between parallel tests (test only)
---
`persistant-sqlx/tests/kv_expiry_count_parity.rs` named its temporary database by the clock in nanoseconds; on macOS the clock ticks in microseconds, so two of its three parallel tests could pick the same file and the second `INSERT` failed with a unique violation (seen on #320's macOS SQLite job, which is not a required check, after #319 merged). The name now also carries a per-process counter. Nothing public changes.

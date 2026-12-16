kind: the Go and .NET callers of persistant-c also make the relational calls on SQLite (scripts only)
---
`scripts/wrapper-check/run.py` now has each of the Go and .NET callers open a new SQLite file through `persistant_rel_open`, create a table, insert a row with an integer and a text parameter, query it and read both values back through `persistant_rows_value` (the `persistant_value` struct crosses by pointer), and compare the id with the one it was told to expect; told a wrong one, each must fail. No library change; nothing public changes.

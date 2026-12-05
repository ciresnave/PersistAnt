kind: crate READMEs, documented public items, three examples
---
Every published member crate has a `README.md` (its crates.io page). Every library crate warns on `missing_docs`, which CI's `-D warnings` turns into a failure; the 18 undocumented fields in `persistant-core` and `persistant-opendal` are documented.
New examples `relational`, `migrations` and `lease` (feature `registry-sqlite`), each run in CI.

kind: relational kind in the Node.js binding
---
`crates/persistant-node` (not published) gains `openRel`: `execute`, `executeErased`, `query` and transactions, with values crossing as the kind the library has and errors as one kind per `RelError` variant (`docs/DESIGN-BINDINGS.md` section 6). Built for SQLite and PostgreSQL; MySQL, MariaDB, Python and C do not have it.

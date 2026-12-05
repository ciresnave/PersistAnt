kind: docs: upgrade guide (ROADMAP row 50) and a design note for non-Rust bindings (row 15)
---
New `docs/UPGRADING.md`: the code change at each breaking release from 0.5.0 to 0.19.0, and what happens to data an earlier version wrote (key-value tables, batch lock rows, typed records, leases, generated matrices). The stored-data statements come from reading the source; no old release was run against a new one.

New `docs/DESIGN-BINDINGS.md` (row 15): a design note only, nothing built; the record-schema question is proposed, not decided.

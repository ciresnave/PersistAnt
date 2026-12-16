kind: ROADMAP row 39 no longer says "unreleased"; the OpenDAL matrix comments say how they differ from SQLite (docs and comments only)
---
`ROADMAP.md` row 39: the text-index steps are released (they said "unreleased at writing"); the prefix queries are 0.28.0. A comment in `tests/checked_in_matrix_opendal.rs` and the OpenDAL compare step of `ci.yml` now say that older OpenDAL rows stay, unlike SQLite since 0.30.0, and point at row 69. No behaviour change.

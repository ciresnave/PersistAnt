kind: blob store in the C ABI
---
`persistant-c` (not published) gains `persistant_blob_open` and `persistant_blob_read`, `_write`, `_delete`, `_stat`,
`_list`, `_create_exclusive`, `_replace_atomic`, `_append` and `_close`, through the registry, so needs are refused as
in Rust. `needs` must name a `blob.*` capability. Ranged reads and streamed writes are not bound (`tests/smoke.c`).

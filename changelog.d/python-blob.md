kind: blob store in the Python binding
---
`persistant-python` (not published) gains `open_blob`: `read`, `write`, `delete`, `stat`, `list`, `create_exclusive`,
`replace_atomic` and `append`, through the registry, so needs are refused as in Rust. `needs` must name a `blob.*`
capability. Ranged reads and streamed writes are not bound (`tests/test_blob.py`).

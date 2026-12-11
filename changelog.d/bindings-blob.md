kind: blob store in the Node.js binding; array parameters can be assigned to a column
---
`persistant-node` (not published) gains `openBlob`: `read`, `write`, `delete`, `stat`, `list`, `createExclusive`,
`replaceAtomic` and `append`, through the registry, so needs are refused as in Rust. `needs` must name a `blob.*`
capability. Ranged reads and streamed writes are not bound (`test/blob.test.mjs`).

Fixed: `sqlx_query!` with an array parameter used as a plain value (`SET tags = $1`) compiled and then failed at run
time with "parameter $1 is an array, but the statement uses it as a single value". On PostgreSQL it now runs when sqlx
describes the parameter as an array. `persistant_relational::prepare_hinted` is new.

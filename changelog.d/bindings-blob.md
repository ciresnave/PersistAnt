kind: blob store in the Node.js binding
---
`persistant-node` (not published) gains `openBlob`: `read`, `write`, `delete`, `stat`, `list`, `createExclusive`,
`replaceAtomic` and `append`, through the registry, so needs are refused as in Rust. `needs` must name a `blob.*`
capability. Ranged reads and streamed writes are not bound (`test/blob.test.mjs`).

kind: Node.js binding for the key-value kind (not published)
---
New crate `persistant-node` (`publish = false`): `openKv(backend, { needs, durability, path | url | urlEnv })` returns `get`, `put` and `delete` over the registry, so refusal is the registry's own. Errors cross as a `PersistAntError` with a `kind`; `parseJson` and `stringifyJson` keep 64-bit integers. Needs Node 24 or later. Verified by `npm test` (CI job `node`).

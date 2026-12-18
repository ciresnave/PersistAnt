kind: typed records on the blocking registry handle
---
`blocking::registry::KvHandle::put_record` and `get_record`: the typed record of `persistant::put_record` for synchronous callers, on the handle's own worker (no thread or runtime per call, no compare-and-swap). Same `{kind, schema, data}` envelope as `Store`. It moves the typing, not the data.

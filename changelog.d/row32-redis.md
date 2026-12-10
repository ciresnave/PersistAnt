kind: New crate `persistant-redis` (key-value on Redis and Valkey)
---
`persistant_redis::RedisKv` implements `KvBackend` over Redis or Valkey 7 or later, with ordered scans from a sorted-set
index and multi-key operations as single Lua scripts. It refuses an unencrypted connection unless
`RedisOptions::allow_plaintext` is set, and a server that may evict keys. Not for Redis Cluster; durability after a server
crash is not claimed; the registry does not offer it yet. Verified by `crates/persistant-redis/tests/live.rs` (every
conformance leaf on except `kv.bounded_call`) on Redis 8 and Valkey 8, CI job `redis`.

A `rediss://` connection no longer panics for want of a rustls crypto provider: the crate builds with `ring` and installs it
for the process if the program has installed none. New `RedisOptions::root_certificate` for a server whose certificate a
private CA signed. Verified on Redis 8 and Valkey 8: TLS with the right CA works and without it is refused
(`tests/tls.rs`); with `appendonly yes` acknowledged writes survive the server process being killed, and with no
persistence they are all lost (`tests/durability.rs`). A power cut is not tested.

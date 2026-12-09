kind: New crate `persistant-redis` (key-value on Redis and Valkey)
---
`persistant_redis::RedisKv` implements `KvBackend` over Redis or Valkey 7 or later, with ordered scans from a sorted-set
index and multi-key operations as single Lua scripts. It refuses an unencrypted connection unless
`RedisOptions::allow_plaintext` is set, and a server that may evict keys. Not for Redis Cluster; durability after a server
crash is not claimed; the registry does not offer it yet. Verified by `crates/persistant-redis/tests/live.rs` (every
conformance leaf on except `kv.bounded_call`) on Redis 8 and Valkey 8, CI job `redis`.

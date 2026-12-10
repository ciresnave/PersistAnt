# persistant-redis

PersistAnt's key-value backend for Redis and Valkey (version 7 or later).

`RedisKv` implements `persistant_kv::KvBackend`. In the conformance tests every key-value leaf passes on Redis 8 and Valkey 8 except `kv.bounded_call`. Ordered scans come from a sorted-set index kept beside the values; multi-key operations are single Lua scripts.

It refuses an unencrypted connection unless `RedisOptions::allow_plaintext` is set, and a server that may evict keys. It does not work with Redis Cluster, What survives a server crash depends on the server: with `appendonly yes`, acknowledged writes survived the server process being killed; a power cut has not been tested. For a server whose certificate a private CA signed, set `RedisOptions::root_certificate`. The registry does not offer it yet.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.

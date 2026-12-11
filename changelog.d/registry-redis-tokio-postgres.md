kind: registry ids for Redis, Valkey and tokio-postgres
---
New feature `registry-redis` (part of `all-backends`) adds the registry ids `redis` and `valkey`, and re-exports
`persistant-redis` as `persistant::redis`. They open from a URL; a connection without TLS is refused unless
`OpenOptions::with_redis` allows it, which also sets the key namespace, a private CA and the reply timeout
(`OpenError::RedisOptionsUnsupported` on any other id). No durability class is declared, since what survives a crash is the
server's setting, so a need above Volatile does not list them. A newer patch of a recorded server version opens and says
so in `Handle::version_notes`. `RedisOptions` now implements `PartialEq` and `Eq`. Tested against Redis 8 and Valkey 8
(`tests/registry_redis.rs`, run by the CI `redis` job).

New feature `registry-tokio-postgres` (part of `all-backends`) adds the registry id `tokio-postgres`: PostgreSQL through
`persistant-tokio-postgres`, with no sqlx needed, re-exported as `persistant::tokio_postgres_driver`. It offers what
`postgres` offers except `rel.bulk_copy`. TLS policy and pool bounds come from `OpenOptions::with_tokio_postgres`
(`OpenError::TokioPostgresOptionsUnsupported` on any other id). Tested against a real PostgreSQL
(`tests/registry_tokio_postgres.rs`, run by the CI `postgres` job).

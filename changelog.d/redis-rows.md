kind: matrix rows for Redis and Valkey
---
`matrix/redis-redis.tsv` (Redis 8.12.2) and `matrix/redis-valkey.tsv` (Valkey 8.1.13) are checked in from the CI `redis`
job's artifacts, unedited; the job now fails if a fresh run differs. Every key-value leaf is on except `kv.bounded_call`
(no call timeout configured). The registry has no id for either yet.

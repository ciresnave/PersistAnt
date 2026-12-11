kind: registry id for the tokio-postgres driver
---
New feature `registry-tokio-postgres` (part of `all-backends`) adds the registry id `tokio-postgres`: PostgreSQL through
`persistant-tokio-postgres`, with no sqlx needed, re-exported as `persistant::tokio_postgres_driver`. It offers what
`postgres` offers except `rel.bulk_copy`. TLS policy and pool bounds come from `OpenOptions::with_tokio_postgres`
(`OpenError::TokioPostgresOptionsUnsupported` on any other id). Tested against a real PostgreSQL
(`tests/registry_tokio_postgres.rs`, run by the CI `postgres` job).

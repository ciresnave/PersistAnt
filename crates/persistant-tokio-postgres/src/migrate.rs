// SPDX-License-Identifier: MIT OR Apache-2.0
//! Migrations in **sqlx's ledger**, so a database can be handled by this driver, by
//! `persistant-sqlx` or by `sqlx migrate run` without a conversion: the `_sqlx_migrations` table,
//! the SHA-384 checksum of the migration text, and the advisory lock sqlx takes for a run.
//!
//! The table's shape and the lock's key follow sqlx 0.9.1 (`sqlx-postgres/src/migrate.rs`,
//! MIT OR Apache-2.0, <https://github.com/launchbadge/sqlx>).

use crate::{TokioPgBackend, Unfinished, classify, pool_error};
use deadpool_postgres::Object;
use persistant_relational::{MigrateError, MigrateReport, Migrates, Migration, RelError};
use sha2::{Digest, Sha384};

const CREATE_LEDGER: &str = "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
    version BIGINT PRIMARY KEY,
    description TEXT NOT NULL,
    installed_on TIMESTAMPTZ NOT NULL DEFAULT now(),
    success BOOLEAN NOT NULL,
    checksum BYTEA NOT NULL,
    execution_time BIGINT NOT NULL
)";

/// The key sqlx passes to `pg_advisory_lock` for the database called `name`.
fn lock_key(name: &str) -> i64 {
    const CRC: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);
    0x3d32_ad9e * i64::from(CRC.checksum(name.as_bytes()))
}

fn backend_error(e: tokio_postgres::Error) -> MigrateError {
    MigrateError::Backend(classify(e).to_string())
}

fn unavailable(e: RelError) -> MigrateError {
    MigrateError::Backend(e.to_string())
}

/// The ledger's rows, `(version, success, checksum)` ascending.
async fn ledger(client: &Object) -> Result<Vec<(i64, bool, Vec<u8>)>, MigrateError> {
    client
        .query(
            "SELECT version, success, checksum FROM _sqlx_migrations ORDER BY version",
            &[],
        )
        .await
        .map_err(backend_error)?
        .iter()
        .map(|row| Ok((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)))
        .collect::<Result<_, _>>()
        .map_err(backend_error)
}

/// Apply one migration and record it, in one transaction.
async fn apply(client: &Object, m: &Migration, checksum: &[u8]) -> Result<(), MigrateError> {
    let failed = |e| MigrateError::Failed {
        version: m.version,
        error: classify(e),
    };
    let started = std::time::Instant::now();
    client.batch_execute("BEGIN").await.map_err(backend_error)?;
    client.batch_execute(&m.sql).await.map_err(failed)?;
    client
        .execute(
            "INSERT INTO _sqlx_migrations \
             (version, description, success, checksum, execution_time) \
             VALUES ($1, $2, TRUE, $3, -1)",
            &[&m.version, &m.description, &checksum],
        )
        .await
        .map_err(backend_error)?;
    // A deferred constraint fails here, and it is the migration that failed.
    client.batch_execute("COMMIT").await.map_err(failed)?;
    let nanos = i64::try_from(started.elapsed().as_nanos()).unwrap_or(i64::MAX);
    // The migration is committed and recorded by now, so failing to write how long it took is not a
    // failure to migrate: the row keeps -1.
    let _ = client
        .execute(
            "UPDATE _sqlx_migrations SET execution_time = $1 WHERE version = $2",
            &[&nanos, &m.version],
        )
        .await;
    Ok(())
}

/// Everything done while the lock is held.
async fn locked_run(
    client: &Object,
    migrations: &[Migration],
) -> Result<MigrateReport, MigrateError> {
    client
        .batch_execute(CREATE_LEDGER)
        .await
        .map_err(backend_error)?;
    let applied = ledger(client).await?;
    if let Some((version, ..)) = applied.iter().find(|(_, success, _)| !success) {
        return Err(MigrateError::Dirty { version: *version });
    }
    let mut ordered: Vec<&Migration> = migrations.iter().collect();
    ordered.sort_by_key(|m| m.version);
    if let Some((version, ..)) = applied
        .iter()
        .find(|(v, ..)| ordered.binary_search_by_key(v, |m| m.version).is_err())
    {
        return Err(MigrateError::NewerThanProgram { version: *version });
    }
    let mut new = Vec::new();
    for m in ordered {
        let checksum = Sha384::digest(m.sql.as_bytes());
        match applied.iter().find(|(v, ..)| *v == m.version) {
            Some((_, _, recorded)) if recorded[..] != checksum[..] => {
                return Err(MigrateError::ChecksumMismatch { version: m.version });
            }
            Some(_) => {}
            None => {
                apply(client, m, &checksum[..]).await?;
                new.push(m.version);
            }
        }
    }
    Ok(MigrateReport {
        applied: new,
        already_applied: applied.iter().map(|(v, ..)| *v).collect(),
        checksums: ledger(client)
            .await?
            .into_iter()
            .map(|(v, _, c)| (v, c))
            .collect(),
    })
}

impl Migrates for TokioPgBackend {
    /// The run holds sqlx's advisory lock on a connection of its own. If it fails, or the future is
    /// dropped, that connection is closed, which releases the lock and rolls back.
    async fn migrate(&self, migrations: &[Migration]) -> Result<MigrateReport, MigrateError> {
        let client = self.pool.get().await.map_err(pool_error);
        let held = Unfinished(Some(client.map_err(unavailable)?));
        let Some(client) = held.0.as_ref() else {
            return Err(MigrateError::Backend("no connection".to_string()));
        };
        let database: String = client
            .query_one("SELECT current_database()::text", &[])
            .await
            .and_then(|row| row.try_get(0))
            .map_err(backend_error)?;
        let key = lock_key(&database);
        client
            .execute("SELECT pg_advisory_lock($1)", &[&key])
            .await
            .map_err(backend_error)?;
        let report = locked_run(client, migrations).await?;
        held.finish(&format!("SELECT pg_advisory_unlock({key})"))
            .await
            .map_err(unavailable)?;
        Ok(report)
    }

    async fn applied_versions(&self) -> Result<Vec<i64>, MigrateError> {
        let client = self.pool.get().await.map_err(pool_error);
        let client = client.map_err(unavailable)?;
        let exists: bool = client
            .query_one("SELECT to_regclass('_sqlx_migrations') IS NOT NULL", &[])
            .await
            .and_then(|row| row.try_get(0))
            .map_err(backend_error)?;
        if !exists {
            return Ok(Vec::new());
        }
        Ok(ledger(&client)
            .await?
            .into_iter()
            .filter_map(|(v, success, _)| success.then_some(v))
            .collect())
    }
}

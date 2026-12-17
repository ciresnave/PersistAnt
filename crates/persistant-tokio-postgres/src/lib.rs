// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's relational driver for PostgreSQL over `tokio-postgres`.
//!
//! [`TokioPgBackend`] implements [`persistant_relational::RelationalBackend`] on a
//! `deadpool-postgres` pool, for a program that already speaks `tokio-postgres` and does not want a
//! second driver. The pool is available through [`TokioPgBackend::pool`].
//!
//! It takes the same statements and returns the same values and error classes as `PgBackend` in
//! `persistant-sqlx`, and its migrations ([`persistant_relational::Migrates`]) share sqlx's ledger.
//!
//! ```no_run
//! use persistant_relational::{RelationalBackend, Value};
//! use persistant_tokio_postgres::TokioPgBackend;
//!
//! # async fn f() -> Result<(), persistant_relational::RelError> {
//! let db = TokioPgBackend::connect("postgres://app@db.example/app").await?;
//! let rows = db.query("SELECT $1::bigint + 1", &[Value::Int(41)]).await?;
//! assert_eq!(rows[0].int(0), Some(42));
//! # Ok(()) }
//! ```

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod migrate;
mod tls;
mod wire;

pub use deadpool_postgres;
/// A per-call timeout: `Bounded::new(backend, duration)`. It is the one `persistant-sqlx` offers.
pub use persistant_relational::{Bounded, BoundedTx, call_bound_from_env, parse_bound};
pub use tls::TlsPolicy;

use deadpool_postgres::{
    Manager, ManagerConfig, Object, Pool, PoolError, RecyclingMethod, Runtime,
};
use persistant_relational::{
    ConnectionSecret, Dialect, Isolation, RelError, RelationalBackend, RelationalTx, Row,
    ServerError, Value,
};
use std::str::FromStr;
use std::time::Duration;
use tokio_postgres::config::SslMode;
use tokio_postgres::types::{ToSql, Type};

/// Classify by SQLSTATE (<https://www.postgresql.org/docs/current/errcodes-appendix.html>).
fn classify(e: tokio_postgres::Error) -> RelError {
    let Some(db) = e.as_db_error() else {
        let io = std::error::Error::source(&e).is_some_and(|s| s.is::<std::io::Error>());
        return if e.is_closed() || io {
            RelError::Unavailable(describe(&e))
        } else {
            RelError::Backend(describe(&e))
        };
    };
    let code = db.code().code();
    let constraint = db.constraint().map(str::to_string);
    let server = Some(
        ServerError::new(code, db.message())
            .with_table(db.table().map(str::to_string))
            .with_column(db.column().map(str::to_string))
            .with_detail(db.detail().map(str::to_string)),
    );
    match code {
        "23505" => RelError::unique_violation(constraint, server),
        "23503" => RelError::foreign_key_violation(constraint, server),
        "23514" => RelError::check_violation(constraint, server),
        "23502" => RelError::not_null_violation(constraint, server),
        "40001" => RelError::Serialization,
        "40P01" => RelError::Deadlock,
        c if c.starts_with("08") || c.starts_with("57P") => RelError::Unavailable(describe(&e)),
        _ => RelError::database(constraint, server),
    }
}

/// The error and its causes: `tokio_postgres::Error` alone prints only the kind.
fn describe(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        s.push_str(": ");
        s.push_str(&cause.to_string());
        source = cause.source();
    }
    s
}

fn pool_error(e: PoolError) -> RelError {
    match e {
        PoolError::Backend(e) => classify(e),
        other => RelError::Unavailable(other.to_string()),
    }
}

/// Settings for [`TokioPgBackend::connect_with`]. `#[non_exhaustive]`: build one from
/// [`ConnectOptions::default`] with the `with_*` methods.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectOptions {
    /// How the connection is secured. Overrides the URL's `sslmode`.
    pub tls: TlsPolicy,
    /// Most connections the pool opens.
    pub max_connections: usize,
    /// How long a caller waits for a connection before [`RelError::Unavailable`] (default 10 s).
    pub acquire_timeout: Duration,
    /// The name the server shows for this connection; `None` leaves the URL's own.
    pub application_name: Option<String>,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        ConnectOptions {
            tls: TlsPolicy::default(),
            max_connections: 16,
            acquire_timeout: Duration::from_secs(10),
            application_name: None,
        }
    }
}

impl ConnectOptions {
    /// Set [`ConnectOptions::tls`].
    #[must_use]
    pub fn with_tls(mut self, tls: TlsPolicy) -> Self {
        self.tls = tls;
        self
    }

    /// Set [`ConnectOptions::max_connections`].
    #[must_use]
    pub fn with_max_connections(mut self, max_connections: usize) -> Self {
        self.max_connections = max_connections;
        self
    }

    /// Set [`ConnectOptions::acquire_timeout`].
    #[must_use]
    pub fn with_acquire_timeout(mut self, acquire_timeout: Duration) -> Self {
        self.acquire_timeout = acquire_timeout;
        self
    }

    /// Set [`ConnectOptions::application_name`].
    #[must_use]
    pub fn with_application_name(mut self, name: impl Into<String>) -> Self {
        self.application_name = Some(name.into());
        self
    }
}

fn parse(url: &str) -> Result<tokio_postgres::Config, RelError> {
    // The parser's own message can quote the string, and the string can hold a password.
    tokio_postgres::Config::from_str(url)
        .map_err(|_| RelError::Backend("connection string is not valid".to_string()))
}

/// A PostgreSQL database behind a `deadpool-postgres` pool.
#[derive(Clone)]
pub struct TokioPgBackend {
    pool: Pool,
    version: String,
}

impl std::fmt::Debug for TokioPgBackend {
    // Not derived: the pool's `Debug` prints its connection settings, the password included.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokioPgBackend")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl TokioPgBackend {
    /// Connect with default pool settings and read the server version.
    ///
    /// Prefer [`TokioPgBackend::connect_secret`]: a `&str` URL is one `Debug` print from a log file.
    ///
    /// **TLS:** [`TlsPolicy::Require`] (encrypted or an error; the certificate is **not** checked),
    /// unless the string says `sslmode=disable`. To check the certificate, use
    /// [`TokioPgBackend::connect_with`] and [`TlsPolicy::VerifyFull`].
    pub async fn connect(url: &str) -> Result<Self, RelError> {
        let config = parse(url)?;
        // `Prefer` is the parser's default and falls back to plain text without saying so.
        let tls = match config.get_ssl_mode() {
            SslMode::Disable => TlsPolicy::Disable,
            _ => TlsPolicy::Require,
        };
        Self::open(config, &ConnectOptions::default().with_tls(tls)).await
    }

    /// As [`TokioPgBackend::connect`], with the string held as a [`ConnectionSecret`]: resolved
    /// here, never printed, never part of an error.
    pub async fn connect_secret(secret: &ConnectionSecret) -> Result<Self, RelError> {
        let url = secret.resolve()?;
        Self::connect(url.expose()).await
    }

    /// Connect with an explicit TLS policy and pool bounds.
    pub async fn connect_with(
        secret: &ConnectionSecret,
        options: &ConnectOptions,
    ) -> Result<Self, RelError> {
        let url = secret.resolve()?;
        Self::open(parse(url.expose())?, options).await
    }

    async fn open(
        mut config: tokio_postgres::Config,
        options: &ConnectOptions,
    ) -> Result<Self, RelError> {
        config.ssl_mode(match options.tls {
            TlsPolicy::Disable => SslMode::Disable,
            _ => SslMode::Require,
        });
        if let Some(name) = &options.application_name {
            config.application_name(name);
        }
        let manager = Manager::from_config(
            config,
            tls::connector(&options.tls)?,
            ManagerConfig {
                recycling_method: RecyclingMethod::Fast,
            },
        );
        let pool = Pool::builder(manager)
            .max_size(options.max_connections)
            .wait_timeout(Some(options.acquire_timeout))
            .create_timeout(Some(options.acquire_timeout))
            .runtime(Runtime::Tokio1)
            .build()
            .map_err(|e| RelError::Backend(e.to_string()))?;
        Self::from_pool(pool).await
    }

    /// Wrap an existing pool (a program that already owns one keeps it).
    pub async fn from_pool(pool: Pool) -> Result<Self, RelError> {
        let client = pool.get().await.map_err(pool_error)?;
        let full: String = client
            .query_one("SHOW server_version", &[])
            .await
            .map_err(classify)?
            .try_get(0)
            .map_err(classify)?;
        drop(client);
        // "16.15 (Debian 16.15-1.pgdg13+2)" -> "16.15"
        let version = full.split_whitespace().next().unwrap_or("").to_string();
        Ok(TokioPgBackend { pool, version })
    }

    /// The concrete pool, for anything this layer does not carry.
    pub fn pool(&self) -> &Pool {
        &self.pool
    }

    /// Whether the connection is encrypted, as the **server** reports it (`pg_stat_ssl`).
    pub async fn connection_is_encrypted(&self) -> Result<bool, RelError> {
        let client = self.pool.get().await.map_err(pool_error)?;
        client
            .query_one(
                "SELECT ssl FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
                &[],
            )
            .await
            .and_then(|row| row.try_get(0))
            .map_err(classify)
    }
}

async fn run_execute(client: &Object, sql: &str, params: &[Value]) -> Result<u64, RelError> {
    let (statement, params) = prepare(client, sql, params).await?;
    client
        .execute(&statement, &borrowed(&params))
        .await
        .map_err(classify)
}

async fn run_query(client: &Object, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
    let (statement, params) = prepare(client, sql, params).await?;
    let rows = client
        .query(&statement, &borrowed(&params))
        .await
        .map_err(classify)?;
    rows.iter().map(wire::decode).collect()
}

async fn prepare<'p>(
    client: &Object,
    sql: &str,
    params: &'p [Value],
) -> Result<(tokio_postgres::Statement, Vec<wire::Param<'p>>), RelError> {
    let params = params
        .iter()
        .map(wire::Param::new)
        .collect::<Result<Vec<_>, _>>()?;
    let types = params
        .iter()
        .map(wire::Param::declared)
        .collect::<Result<Vec<Type>, _>>()?;
    let statement = client
        .prepare_typed_cached(sql, &types)
        .await
        .map_err(classify)?;
    Ok((statement, params))
}

fn borrowed<'a>(params: &'a [wire::Param<'_>]) -> Vec<&'a (dyn ToSql + Sync)> {
    params.iter().map(|p| p as &(dyn ToSql + Sync)).collect()
}

impl RelationalBackend for TokioPgBackend {
    type Tx<'a> = TokioPgTx;

    fn backend(&self) -> &str {
        "postgres"
    }

    fn version(&self) -> &str {
        &self.version
    }

    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        let client = self.pool.get().await.map_err(pool_error)?;
        run_execute(&client, sql, params).await
    }

    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        let client = self.pool.get().await.map_err(pool_error)?;
        run_query(&client, sql, params).await
    }

    async fn begin(&self, isolation: Isolation) -> Result<TokioPgTx, RelError> {
        let statement = match isolation {
            Isolation::ReadCommitted => "BEGIN",
            Isolation::RepeatableRead => "BEGIN ISOLATION LEVEL REPEATABLE READ",
            Isolation::Serializable => "BEGIN ISOLATION LEVEL SERIALIZABLE",
            other => return Err(RelError::Unsupported(format!("isolation level {other:?}"))),
        };
        // Held before `BEGIN` is sent, so a `begin` dropped half way still rolls back.
        let tx = TokioPgTx {
            client: Some(self.pool.get().await.map_err(pool_error)?),
        };
        tx.client()?
            .batch_execute(statement)
            .await
            .map_err(classify)?;
        Ok(tx)
    }
}

/// A PostgreSQL transaction on a connection of its own. Dropping it without `commit` rolls it
/// back, and the connection returns to the pool only once that has happened.
pub struct TokioPgTx {
    /// `None` once the transaction has ended.
    client: Option<Object>,
}

impl std::fmt::Debug for TokioPgTx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokioPgTx").finish_non_exhaustive()
    }
}

/// A connection that may be inside a transaction: unless it is released, it is closed rather than
/// returned to the pool, and closing it makes the server roll back.
struct Unfinished(Option<Object>);

impl Unfinished {
    async fn finish(mut self, statement: &str) -> Result<(), RelError> {
        let Some(client) = self.0.as_ref() else {
            return Ok(());
        };
        client.batch_execute(statement).await.map_err(classify)?;
        // Ended: back to the pool.
        drop(self.0.take());
        Ok(())
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if let Some(client) = self.0.take() {
            drop(Object::take(client));
        }
    }
}

impl TokioPgTx {
    fn client(&self) -> Result<&Object, RelError> {
        self.client
            .as_ref()
            .ok_or_else(|| RelError::Backend("the transaction has ended".to_string()))
    }

    /// The transaction's own connection, for `tokio-postgres` calls inside it. Do not send
    /// transaction control (`BEGIN`, `COMMIT`, `ROLLBACK`) on it.
    pub fn connection(&mut self) -> Result<&tokio_postgres::Client, RelError> {
        Ok(self.client()?)
    }
}

impl Drop for TokioPgTx {
    fn drop(&mut self) {
        let Some(client) = self.client.take() else {
            return;
        };
        let unfinished = Unfinished(Some(client));
        // With no runtime to send `ROLLBACK` on, `unfinished` drops here and closes the connection.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let _ = unfinished.finish("ROLLBACK").await;
            });
        }
    }
}

impl RelationalTx for TokioPgTx {
    async fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        run_execute(self.client()?, sql, params).await
    }

    async fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        run_query(self.client()?, sql, params).await
    }

    async fn commit(mut self) -> Result<(), RelError> {
        Unfinished(self.client.take()).finish("COMMIT").await
    }

    async fn rollback(mut self) -> Result<(), RelError> {
        Unfinished(self.client.take()).finish("ROLLBACK").await
    }
}

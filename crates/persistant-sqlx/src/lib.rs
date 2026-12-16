// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's relational driver over sqlx (PostgreSQL first).
//!
//! [`PgBackend`] implements [`persistant_relational::RelationalBackend`]. The concrete
//! [`sqlx::PgPool`] is available through [`PgBackend::pool`], so a program that wants
//! compile-time-checked `sqlx::query!` keeps it (D1, C+): this crate does not hide sqlx.
//!
//! Failures are classified from the server's SQLSTATE into [`persistant_relational::RelError`].

#![warn(missing_docs)]
// With none of `postgres`, `mysql` and `sqlite` there is no driver, so the shared helpers have no caller; that
// build is only checked to compile.
#![cfg_attr(
    not(any(feature = "postgres", feature = "mysql", feature = "sqlite")),
    allow(dead_code, unused_imports, unused_macros)
)]

#[cfg(feature = "postgres")]
pub mod advisory;
#[cfg(feature = "postgres")]
mod array;
#[cfg(feature = "bridge")]
mod bridge;
mod decode;
#[cfg(feature = "dump")]
pub mod dump;
mod migrate;
#[cfg(feature = "mysql")]
mod mysql;
#[cfg(feature = "postgres")]
pub mod native;
mod options;
#[cfg(feature = "postgres")]
mod pg;
#[cfg(feature = "sqlite")]
mod sqlite;
#[cfg(feature = "postgres")]
mod testdb;

#[cfg(feature = "bridge")]
pub use bridge::{OnConn, OnPool};
pub use migrate::{FromSqlxError, migrations_from_sqlx};
#[cfg(feature = "mysql")]
pub use mysql::{MysqlBackend, MysqlTx};
pub use options::{ConnectOptions, TlsPolicy};
pub use persistant_relational::{Bounded, BoundedTx, call_bound_from_env, parse_bound};
pub use persistant_relational::{MigrateError, MigrateReport, Migrates, Migration};
#[cfg(feature = "postgres")]
pub use pg::{PgBackend, PgTx};
#[cfg(feature = "sqlite")]
pub use sqlite::{SqliteBackend, SqliteTx};
#[cfg(feature = "postgres")]
pub use testdb::{Cleanup, TestDb, TestDbOptions, TestTemplate};

#[cfg(feature = "postgres")]
use persistant_relational::RelError;

#[cfg(feature = "postgres")]
/// Classify an sqlx error by SQLSTATE (https://www.postgresql.org/docs/current/errcodes-appendix.html).
pub(crate) fn classify(e: sqlx::Error) -> RelError {
    match &e {
        sqlx::Error::Database(db) => {
            let constraint = db.constraint().map(str::to_string);
            let server = db.code().map(|code| {
                let pg = db.try_downcast_ref::<sqlx::postgres::PgDatabaseError>();
                persistant_relational::ServerError::new(code.as_ref(), db.message())
                    .with_table(db.table().map(str::to_string))
                    .with_column(pg.and_then(|p| p.column()).map(str::to_string))
                    .with_detail(pg.and_then(|p| p.detail()).map(str::to_string))
            });
            match db.code().as_deref() {
                Some("23505") => RelError::unique_violation(constraint, server),
                Some("23503") => RelError::foreign_key_violation(constraint, server),
                Some("23514") => RelError::check_violation(constraint, server),
                Some("23502") => RelError::not_null_violation(constraint, server),
                Some("40001") => RelError::Serialization,
                Some("40P01") => RelError::Deadlock,
                Some(c) if c.starts_with("08") || c.starts_with("57P") => {
                    RelError::Unavailable(e.to_string())
                }
                _ => RelError::database(constraint, server),
            }
        }
        sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => {
            RelError::Unavailable(e.to_string())
        }
        _ => RelError::Backend(e.to_string()),
    }
}

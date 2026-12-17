// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's relational kind: a **deliberately small** trait, no driver.
//!
//! `docs/DESIGN-KINDS.md` §3 rule 4 and D1 (C+): the trait runs a statement with parameters,
//! begins a transaction, and reports the dialect and server version. It is not a query builder or
//! a row mapper; a program that wants its own SQL checked at compile time (Humboldt's
//! `sqlx::query!`) uses the concrete driver handle the driver crate hands out, not this trait. The
//! trait exists so the key-value adapter, the capability matrix and migrations have one thing to
//! call.
//!
//! Growth toward statement construction would turn this into Option B (§4.2) and carry its leaks;
//! resist it.

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod advisory;
mod backend;
#[cfg(feature = "sql")]
mod bound;
#[cfg(feature = "bounded")]
mod bounded;
#[cfg(feature = "catalog")]
pub mod catalog;
pub mod choose;
pub mod conformance;
pub mod contract;
mod error;
mod fault;
mod migrate;
pub mod migrate_conformance;
#[cfg(feature = "pg-wire")]
#[doc(hidden)]
pub mod pg_wire;
mod require;
#[cfg(feature = "sql")]
pub mod row;
pub mod speed;
#[cfg(feature = "sql")]
mod sql_ext;
mod sweep;
#[cfg(feature = "tracing")]
mod traced;
mod value;

pub use backend::{Isolation, RelationalBackend, RelationalTx};
#[cfg(feature = "bounded")]
pub use bounded::{Bounded, BoundedTx, call_bound_from_env, parse_bound};
pub use error::{RelError, ServerError};
pub use fault::{Faulty, FaultyTx};
pub use migrate::{MigrateError, MigrateReport, Migrates, Migration};
/// The handle itself lives in `persistant-core`, so that every kind of store takes the same one;
/// `ConnectionSecret` is its name here.
pub use persistant_core::{Redacted, Secret as ConnectionSecret, SecretError, SecretSource};
pub use require::require_dialect;
pub use sweep::{SweepError, SweepReport, sweep};
#[cfg(feature = "tracing")]
pub use traced::{Traced, TracedTx};
pub use value::{ArrayElem, Dialect, Row, Value};

#[cfg(feature = "sql")]
pub use bound::{Bound, InTx, Runner};
#[cfg(feature = "sql")]
pub use row::{Field, FieldKind, FromRow, FromValue, ToValue, TypedSql};
#[cfg(feature = "sql")]
pub use sql_ext::{
    RelationalRowsExt, RelationalSqlExt, RelationalTxRowsExt, RelationalTxSqlExt, Sql, prepare,
    prepare_hinted,
};
/// `Query`, `Rendered`, `Target` and `Binding`: what `persistant::sql!` expands to (UniSQL's
/// `unisql-embed`, re-exported so a consumer depends on neither).
#[cfg(feature = "sql")]
pub use unisql_embed as embed;

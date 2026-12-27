// SPDX-License-Identifier: MIT OR Apache-2.0
//! Contract tests for the relational kind: what [`RelationalBackend`] promises, decided against a real
//! database. Each leaf produces a matrix row, **on** only when the controls held.
//!
//! - `rel.values`: integers, text, bytes and floats written as parameters come back as written, and a
//!   `NULL` comes back as `Value::Null`.
//! - `rel.transaction`: a committed write is visible, a rolled-back one is not, and a transaction
//!   dropped without `commit` rolls back.
//! - `rel.error.unique`: a duplicate key is reported as [`RelError::UniqueViolation`], not as an
//!   opaque backend error.
//! - `rel.foreign_key`: a reference to a missing row is rejected as [`RelError::ForeignKeyViolation`].
//! - `rel.check_constraint`: a row violating a `CHECK` is rejected as [`RelError::CheckViolation`].
//! - `rel.error.not_null`: `NULL` written to a `NOT NULL` column, or the column left out, is reported as
//!   [`RelError::NotNullViolation`], while a `CHECK` on the same table is still a [`RelError::CheckViolation`].
//! - `rel.error.unavailable`: after another connection kills the one a transaction is on, that transaction's
//!   next statement is reported as [`RelError::Unavailable`]. SQLite has no server connection to kill, so it is off there.
//! - `rel.isolation.no_dirty_read`: a write inside an open transaction is invisible to another
//!   connection until it commits, and visible after (read committed or stronger).
//! - `rel.isolation.repeatable_read`: inside one transaction begun at that level a row read twice reads the same,
//!   and a table counted twice counts the same, though another connection committed an update and an insert in
//!   between. SQLite is off: its `begin` is `BEGIN IMMEDIATE`, which holds the write lock, so another connection
//!   cannot commit in between and the probe cannot run.
//! - `rel.isolation.serializable`: PostgreSQL: two concurrent serializable transactions that each read both rows and
//!   then change a different one (write skew) cannot both commit, while at read committed they can (the control).
//!   MySQL and MariaDB: a plain read inside a serializable transaction takes a shared lock, so another connection's
//!   `FOR UPDATE NOWAIT` on that row is refused, and is not at read committed or after the transaction ends.
//!   SQLite is off for the same reason as above.
//! - `rel.row_lock`: a row locked `FOR UPDATE` by an open transaction cannot be locked by another connection
//!   (probed with `SKIP LOCKED`, which skips it) until the transaction ends. SQLite has no row locks, so it is off there.
//! - `rel.trigger`: a `BEFORE UPDATE` row trigger that rejects a decrease stops that update, inside and outside a
//!   transaction, leaves the row as it was, and lets an increase through.
//! - `rel.unique_index.partial`: a unique index with a `WHERE` predicate refuses a duplicate among the rows the
//!   predicate selects, as [`RelError::UniqueViolation`], and allows it among the rows it does not. MySQL and MariaDB
//!   have no partial index, so it is off there.
//! - `rel.unique_index.expression`: a unique index on `lower(trim(name))` refuses a name that differs only in case
//!   and surrounding spaces, as [`RelError::UniqueViolation`]. MariaDB has no index on an expression, so it is off there.
//! - `rel.session_setting`: `set_config(name, value, true)` inside a transaction is what a trigger reads there, is
//!   not seen by another connection, and is gone after commit and after rollback. PostgreSQL only.
//! - `rel.json`: a `JSONB` (MySQL, MariaDB: `JSON`) column refuses text that is not JSON and can be filtered by a
//!   field of the document. SQLite has no JSON column type, so it is off there.
//! - `rel.array`: a `TEXT[]` column refuses text that is not an array and can be filtered by one whole element
//!   (an element containing a comma stays one element). PostgreSQL only.
//! - `rel.catalog`: `pg_trigger` and `pg_proc` (MySQL, MariaDB: `information_schema`) list a trigger and a
//!   stored function by name after they are created and not after they are dropped. SQLite has no stored
//!   functions, so it is off there.
//! - `rel.upsert_where`: `INSERT .. ON CONFLICT (..) DO UPDATE .. WHERE ..` (MySQL: `ON DUPLICATE KEY UPDATE n = IF(cond, new, n)`) updates only when the condition holds.
//!   MySQL and MariaDB have no such clause, so it is off there.
//! - `rel.savepoint`: inside a transaction, `ROLLBACK TO` a savepoint undoes the work after it and keeps the work before it.
//!
//! **Controls.** There is no reference relational engine to use as a positive control, so the positive
//! control is weaker than in the kv and blob suites: it is that the leaf's schema could be created on
//! the target at all (a failure to create it is "missing", not "wrong"). The **known-bad** controls are
//! real: a [`Defect`] wrapper that makes the same target misbehave in one way (no transactions, lossy
//! bytes, unclassified errors), and, for the two constraint leaves, the same test run against a schema
//! created *without* the constraint (for `rel.trigger`: without the trigger; for the two index leaves: without the index; for `rel.json` and `rel.array`: a plain text column; for `rel.catalog`: neither object created; for `rel.error.constraint_name`: the constraints under other names; for `rel.error.not_null`: a nullable column), which must be caught.
//!
//! Statements are written per dialect (this is a probe of the dialect itself, not of translation).
//! Booleans are left out of `rel.values`: how a driver returns one (`BOOL`, `TINYINT(1)`, `0/1`) is a
//! documented difference, not a contract.

use crate::{Dialect, Isolation, RelError, RelationalBackend, RelationalTx, Row, Value};
use persistant_core::{CapabilityId, Config, Controls, Reason, Row as MatrixRow, Verdict};
use std::collections::BTreeMap;

/// A leaf this module can decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Leaf {
    /// `rel.values`
    Values,
    /// `rel.transaction`
    Transaction,
    /// `rel.error.unique`
    UniqueClassified,
    /// `rel.error.deadlock`
    DeadlockClassified,
    /// `rel.foreign_key`
    ForeignKey,
    /// `rel.check_constraint`
    CheckConstraint,
    /// `rel.isolation.no_dirty_read`
    IsolationNoDirtyRead,
    /// `rel.isolation.repeatable_read`
    IsolationRepeatableRead,
    /// `rel.isolation.serializable`
    IsolationSerializable,
    /// `rel.savepoint`
    Savepoint,
    /// `rel.row_lock`
    RowLock,
    /// `rel.skip_locked`
    SkipLocked,
    /// `rel.advisory_lock`
    AdvisoryLock,
    /// `rel.upsert_where`
    UpsertWhere,
    /// `rel.trigger`
    Trigger,
    /// `rel.unique_index.partial`
    PartialUniqueIndex,
    /// `rel.unique_index.expression`
    ExpressionUniqueIndex,
    /// `rel.session_setting`
    SessionSetting,
    /// `rel.json`
    Json,
    /// `rel.array`
    Array,
    /// `rel.catalog`
    Catalog,
    /// `rel.error.constraint_name`
    ConstraintName,
    /// `rel.error.not_null`
    NotNullClassified,
    /// `rel.error.unavailable`
    UnavailableClassified,
}

impl Leaf {
    /// Every leaf with a test here.
    pub const ALL: [Leaf; 24] = [
        Leaf::Values,
        Leaf::Transaction,
        Leaf::UniqueClassified,
        Leaf::DeadlockClassified,
        Leaf::ForeignKey,
        Leaf::CheckConstraint,
        Leaf::IsolationNoDirtyRead,
        Leaf::IsolationRepeatableRead,
        Leaf::IsolationSerializable,
        Leaf::Savepoint,
        Leaf::RowLock,
        Leaf::SkipLocked,
        Leaf::AdvisoryLock,
        Leaf::UpsertWhere,
        Leaf::Trigger,
        Leaf::PartialUniqueIndex,
        Leaf::ExpressionUniqueIndex,
        Leaf::SessionSetting,
        Leaf::Json,
        Leaf::Array,
        Leaf::Catalog,
        Leaf::ConstraintName,
        Leaf::NotNullClassified,
        Leaf::UnavailableClassified,
    ];

    /// The capability id.
    pub fn id(self) -> &'static str {
        match self {
            Leaf::Values => "rel.values",
            Leaf::Transaction => "rel.transaction",
            Leaf::UniqueClassified => "rel.error.unique",
            Leaf::DeadlockClassified => "rel.error.deadlock",
            Leaf::ForeignKey => "rel.foreign_key",
            Leaf::CheckConstraint => "rel.check_constraint",
            Leaf::IsolationNoDirtyRead => "rel.isolation.no_dirty_read",
            Leaf::IsolationRepeatableRead => "rel.isolation.repeatable_read",
            Leaf::IsolationSerializable => "rel.isolation.serializable",
            Leaf::Savepoint => "rel.savepoint",
            Leaf::RowLock => "rel.row_lock",
            Leaf::SkipLocked => "rel.skip_locked",
            Leaf::AdvisoryLock => "rel.advisory_lock",
            Leaf::UpsertWhere => "rel.upsert_where",
            Leaf::Trigger => "rel.trigger",
            Leaf::PartialUniqueIndex => "rel.unique_index.partial",
            Leaf::ExpressionUniqueIndex => "rel.unique_index.expression",
            Leaf::SessionSetting => "rel.session_setting",
            Leaf::Json => "rel.json",
            Leaf::Array => "rel.array",
            Leaf::Catalog => "rel.catalog",
            Leaf::ConstraintName => "rel.error.constraint_name",
            Leaf::NotNullClassified => "rel.error.not_null",
            Leaf::UnavailableClassified => "rel.error.unavailable",
        }
    }

    fn defects(self) -> &'static [Defect] {
        match self {
            Leaf::Values => &[Defect::LossyBytes],
            Leaf::Transaction
            | Leaf::IsolationNoDirtyRead
            | Leaf::IsolationRepeatableRead
            | Leaf::IsolationSerializable
            | Leaf::Savepoint
            | Leaf::RowLock
            | Leaf::SkipLocked
            | Leaf::AdvisoryLock
            | Leaf::SessionSetting => &[Defect::NoTransactions],
            Leaf::DeadlockClassified => &[Defect::NoTransactions, Defect::UnclassifiedErrors],
            Leaf::UniqueClassified
            | Leaf::ConstraintName
            | Leaf::NotNullClassified
            | Leaf::UnavailableClassified => &[Defect::UnclassifiedErrors],
            Leaf::ForeignKey
            | Leaf::CheckConstraint
            | Leaf::UpsertWhere
            | Leaf::Trigger
            | Leaf::PartialUniqueIndex
            | Leaf::ExpressionUniqueIndex
            | Leaf::Json
            | Leaf::Array
            | Leaf::Catalog => &[],
        }
    }

    /// Whether the leaf has a "schema without the constraint" known-bad run.
    fn has_unconstrained_control(self) -> bool {
        matches!(
            self,
            Leaf::ForeignKey
                | Leaf::CheckConstraint
                | Leaf::NotNullClassified
                | Leaf::UpsertWhere
                | Leaf::Trigger
                | Leaf::PartialUniqueIndex
                | Leaf::ExpressionUniqueIndex
                | Leaf::Json
                | Leaf::Array
                | Leaf::Catalog
                | Leaf::ConstraintName
        )
    }
}

/// One way for a wrapped backend to be wrong, for the known-bad controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Defect {
    /// `begin` returns a transaction whose statements run at once and whose `rollback` and drop do
    /// nothing.
    NoTransactions,
    /// A byte parameter is cut to its first byte.
    LossyBytes,
    /// Every error comes back as `RelError::Backend`.
    UnclassifiedErrors,
    /// As a migrator ([`Migrates`](crate::Migrates)): no ledger, no checksum, no transaction; every
    /// migration runs again each time it is asked. Used by [`migrate_conformance`](crate::migrate_conformance).
    NoMigrationLedger,
}

/// A backend with one [`Defect`] injected. The wrapped backend does the work.
#[derive(Debug)]
pub struct Defective<'a, R> {
    inner: &'a R,
    defect: Defect,
}

impl<'a, R: RelationalBackend> Defective<'a, R> {
    /// Wrap `inner` so it is wrong in exactly the way `defect` says.
    pub fn new(inner: &'a R, defect: Defect) -> Self {
        Defective { inner, defect }
    }

    pub(crate) fn inner(&self) -> &'a R {
        self.inner
    }

    pub(crate) fn defect(&self) -> Defect {
        self.defect
    }
}

/// The transaction of a [`Defective`] backend.
pub enum DefectiveTx<'a, R: RelationalBackend + 'a> {
    /// The real transaction (the defect is elsewhere).
    Real(R::Tx<'a>, Defect),
    /// No transaction at all: statements run on the backend directly.
    Direct(&'a R),
}

impl<R: RelationalBackend> RelationalBackend for Defective<'_, R> {
    type Tx<'a>
        = DefectiveTx<'a, R>
    where
        Self: 'a;

    fn backend(&self) -> &str {
        self.inner.backend()
    }

    fn version(&self) -> &str {
        self.inner.version()
    }

    fn dialect(&self) -> Dialect {
        self.inner.dialect()
    }

    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        self.inner
            .execute(sql, &lossy(self.defect, params))
            .await
            .map_err(|e| unclassify(self.defect, e))
    }

    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        self.inner
            .query(sql, &lossy(self.defect, params))
            .await
            .map_err(|e| unclassify(self.defect, e))
    }

    async fn begin(&self, isolation: Isolation) -> Result<DefectiveTx<'_, R>, RelError> {
        if self.defect == Defect::NoTransactions {
            return Ok(DefectiveTx::Direct(self.inner));
        }
        Ok(DefectiveTx::Real(
            self.inner
                .begin(isolation)
                .await
                .map_err(|e| unclassify(self.defect, e))?,
            self.defect,
        ))
    }
}

fn lossy(defect: Defect, params: &[Value]) -> Vec<Value> {
    params
        .iter()
        .map(|p| match (defect, p) {
            (Defect::LossyBytes, Value::Bytes(b)) => {
                Value::Bytes(b.iter().take(1).copied().collect())
            }
            _ => p.clone(),
        })
        .collect()
}

fn unclassify(defect: Defect, e: RelError) -> RelError {
    if defect == Defect::UnclassifiedErrors {
        RelError::Backend(e.to_string())
    } else {
        e
    }
}

impl<R: RelationalBackend> RelationalTx for DefectiveTx<'_, R> {
    async fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        match self {
            DefectiveTx::Real(tx, d) => tx
                .execute(sql, &lossy(*d, params))
                .await
                .map_err(|e| unclassify(*d, e)),
            // With no transaction there is nothing for a savepoint to be in: the statements are
            // no-ops (run on a pool they would open a transaction on one connection and leak it).
            DefectiveTx::Direct(_)
                if sql.starts_with("SAVEPOINT")
                    || sql.starts_with("RELEASE")
                    || sql.starts_with("ROLLBACK TO") =>
            {
                Ok(0)
            }
            DefectiveTx::Direct(db) => db.execute(sql, params).await,
        }
    }

    async fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        match self {
            DefectiveTx::Real(tx, d) => tx
                .query(sql, &lossy(*d, params))
                .await
                .map_err(|e| unclassify(*d, e)),
            DefectiveTx::Direct(db) => db.query(sql, params).await,
        }
    }

    async fn commit(self) -> Result<(), RelError> {
        match self {
            DefectiveTx::Real(tx, d) => tx.commit().await.map_err(|e| unclassify(d, e)),
            DefectiveTx::Direct(_) => Ok(()),
        }
    }

    async fn rollback(self) -> Result<(), RelError> {
        match self {
            DefectiveTx::Real(tx, d) => tx.rollback().await.map_err(|e| unclassify(d, e)),
            DefectiveTx::Direct(_) => Ok(()),
        }
    }
}

/// Why a leaf's test did not pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The backend returned something other than the contract says.
    Wrong(String),
    /// The backend could not do something the test needs (including creating the leaf's schema).
    Backend(RelError),
}

impl From<RelError> for Failure {
    fn from(e: RelError) -> Self {
        Failure::Backend(e)
    }
}

fn wrong<T>(msg: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Wrong(msg.into()))
}

// ---- per-dialect statement text -------------------------------------------------------------

#[derive(Clone, Copy)]
pub(crate) enum Ty {
    Int,
    Text,
    Bytes,
    Float,
}

pub(crate) struct Sql(pub(crate) Dialect);

impl Sql {
    /// The placeholder for parameter `n` (1-based).
    pub(crate) fn p(&self, n: usize) -> String {
        match self.0 {
            Dialect::Postgres => format!("${n}"),
            Dialect::Sqlite => format!("?{n}"),
            _ => "?".to_string(),
        }
    }

    pub(crate) fn ty(&self, t: Ty) -> &'static str {
        match (&self.0, t) {
            (_, Ty::Int) => "BIGINT",
            (Dialect::Postgres, Ty::Text) => "TEXT",
            (Dialect::Sqlite, Ty::Text) => "TEXT",
            (_, Ty::Text) => "VARCHAR(255)",
            (Dialect::Postgres, Ty::Bytes) => "BYTEA",
            (Dialect::Sqlite, Ty::Bytes) => "BLOB",
            (_, Ty::Bytes) => "LONGBLOB",
            (Dialect::Postgres, Ty::Float) => "DOUBLE PRECISION",
            (_, Ty::Float) => "DOUBLE",
        }
    }

    /// Table options (InnoDB is explicit on MySQL so constraints and transactions exist).
    pub(crate) fn tail(&self) -> &'static str {
        match self.0 {
            Dialect::MySql | Dialect::MariaDb => " ENGINE=InnoDB",
            _ => "",
        }
    }

    /// An integer primary key column definition.
    pub(crate) fn pk(&self, name: &str) -> String {
        format!("{name} BIGINT NOT NULL PRIMARY KEY")
    }
}

fn supported(d: &Dialect) -> Result<(), Failure> {
    match d {
        Dialect::Postgres | Dialect::Sqlite | Dialect::MySql | Dialect::MariaDb => Ok(()),
        other => Err(Failure::Backend(RelError::Unsupported(format!(
            "the relational contract tests have no statements for {other}"
        )))),
    }
}

pub(crate) async fn drop_tables<R: RelationalBackend>(
    b: &R,
    names: &[&str],
) -> Result<(), RelError> {
    for n in names {
        b.execute(&format!("DROP TABLE IF EXISTS {n}"), &[]).await?;
    }
    Ok(())
}

/// Run one leaf's test against `b`. `constrained = false` creates the constraint leaves' schema without
/// the constraint (the known-bad control); it makes no difference to the other leaves. Writes only to
/// tables named `persistant_rel_*`, which it drops first and last.
pub async fn run_leaf<R: RelationalBackend>(
    leaf: Leaf,
    b: &R,
    constrained: bool,
) -> Result<(), Failure> {
    let d = b.dialect();
    supported(&d)?;
    let s = Sql(d);
    match leaf {
        Leaf::Values => values(b, &s).await,
        Leaf::Transaction => transaction(b, &s).await,
        Leaf::UniqueClassified => unique(b, &s).await,
        Leaf::DeadlockClassified => deadlock(b, &s).await,
        Leaf::ForeignKey => foreign_key(b, &s, constrained).await,
        Leaf::CheckConstraint => check(b, &s, constrained).await,
        Leaf::IsolationNoDirtyRead => no_dirty_read(b, &s).await,
        Leaf::IsolationRepeatableRead => repeatable_read(b, &s).await,
        Leaf::IsolationSerializable => serializable(b, &s).await,
        Leaf::Savepoint => savepoint(b, &s).await,
        Leaf::RowLock => row_lock(b, &s).await,
        Leaf::SkipLocked => skip_locked(b, &s).await,
        Leaf::AdvisoryLock => advisory_lock(b, &s).await,
        Leaf::UpsertWhere => upsert_where(b, &s, constrained).await,
        Leaf::Trigger => trigger(b, &s, constrained).await,
        Leaf::PartialUniqueIndex => partial_unique_index(b, &s, constrained).await,
        Leaf::ExpressionUniqueIndex => expression_unique_index(b, &s, constrained).await,
        Leaf::SessionSetting => session_setting(b, &s).await,
        Leaf::Json => json(b, &s, constrained).await,
        Leaf::Array => array(b, &s, constrained).await,
        Leaf::Catalog => catalog(b, &s, constrained).await,
        Leaf::ConstraintName => constraint_name(b, &s, constrained).await,
        Leaf::NotNullClassified => not_null(b, &s, constrained).await,
        Leaf::UnavailableClassified => unavailable(b, &s).await,
    }
}

async fn values<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_values";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, i {}, t {}, b {}, f {}){}",
            s.pk("id"),
            s.ty(Ty::Int),
            s.ty(Ty::Text),
            s.ty(Ty::Bytes),
            s.ty(Ty::Float),
            s.tail()
        ),
        &[],
    )
    .await?;
    let cases: Vec<(i64, Value, Value, Value, Value)> = vec![
        (
            1,
            Value::Int(i64::MIN),
            Value::Text("ünï ✓ \u{1F980}".to_string()),
            Value::Bytes(vec![0x00, 0xFF, 0x80, 0x00, 0x7F]),
            Value::Float(1.5),
        ),
        (
            2,
            Value::Int(i64::MAX),
            Value::Text(String::new()),
            Value::Bytes(vec![]),
            Value::Float(-0.25),
        ),
        (3, Value::Null, Value::Null, Value::Null, Value::Null),
    ];
    for (id, i, t, bytes, f) in &cases {
        b.execute(
            &format!(
                "INSERT INTO {T} (id, i, t, b, f) VALUES ({}, {}, {}, {}, {})",
                s.p(1),
                s.p(2),
                s.p(3),
                s.p(4),
                s.p(5)
            ),
            &[
                Value::Int(*id),
                i.clone(),
                t.clone(),
                bytes.clone(),
                f.clone(),
            ],
        )
        .await?;
    }
    let rows = b
        .query(&format!("SELECT id, i, t, b, f FROM {T} ORDER BY id"), &[])
        .await?;
    drop_tables(b, &[T]).await?;
    if rows.len() != cases.len() {
        return wrong(format!("wrote {} rows, read {}", cases.len(), rows.len()));
    }
    for (row, (id, i, t, bytes, f)) in rows.iter().zip(&cases) {
        let want = [
            Value::Int(*id),
            i.clone(),
            t.clone(),
            bytes.clone(),
            f.clone(),
        ];
        // An empty byte string and an empty text may come back as NULL on no engine here; they must not.
        if row.values != want {
            return wrong(format!("row {id}: wrote {want:?}, read {:?}", row.values));
        }
    }
    Ok(())
}

async fn count<R: RelationalBackend>(b: &R, table: &str) -> Result<i64, Failure> {
    let r = b
        .query(&format!("SELECT COUNT(*) FROM {table}"), &[])
        .await?;
    match r.first().and_then(|r| r.int(0)) {
        Some(n) => Ok(n),
        None => wrong("COUNT(*) did not come back as an integer"),
    }
}

async fn transaction<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_tx";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let result = async {
        // Commit: visible.
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        tx.execute(&ins, &[Value::Int(1), Value::Int(10)]).await?;
        let own = tx.query(&format!("SELECT COUNT(*) FROM {T}"), &[]).await?;
        if own.first().and_then(|r| r.int(0)) != Some(1) {
            return wrong("a transaction cannot see its own write");
        }
        tx.commit().await?;
        if count(b, T).await? != 1 {
            return wrong("a committed write is not visible");
        }
        // Rollback: not visible.
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        tx.execute(&ins, &[Value::Int(2), Value::Int(20)]).await?;
        tx.rollback().await?;
        if count(b, T).await? != 1 {
            return wrong("a rolled-back write is visible");
        }
        // Dropped without commit: rolled back.
        {
            let mut tx = b.begin(Isolation::ReadCommitted).await?;
            tx.execute(&ins, &[Value::Int(3), Value::Int(30)]).await?;
        }
        if count(b, T).await? != 1 {
            return wrong("a transaction dropped without commit was not rolled back");
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

async fn no_dirty_read<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_isolation";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let result = async {
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        tx.execute(&ins, &[Value::Int(1), Value::Int(1)]).await?;
        // `b.query` runs on another connection, outside `tx`.
        let outside = count(b, T).await?;
        if outside != 0 {
            let _ = tx.rollback().await;
            return wrong(format!(
                "another connection saw {outside} uncommitted row(s) (dirty read)"
            ));
        }
        tx.commit().await?;
        if count(b, T).await? != 1 {
            return wrong("a committed write is not visible to another connection");
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// SQLite's `begin` is `BEGIN IMMEDIATE`: it holds the write lock, so the probes that need another
/// connection to commit (or a second transaction to run) in the meantime cannot run.
fn no_concurrent_commit(s: &Sql) -> Result<(), Failure> {
    if matches!(s.0, Dialect::Sqlite) {
        return Err(Failure::Backend(RelError::Unsupported(
            "begin() is BEGIN IMMEDIATE: it holds the write lock, so no other connection can commit during the transaction and the probe cannot run"
                .to_string(),
        )));
    }
    Ok(())
}

/// Run one transaction's last two steps. `Ok(true)` committed, `Ok(false)` was refused with a
/// serialization failure (at the update or at the commit); any other error is the caller's.
async fn finish<T: RelationalTx>(mut tx: T, sql: &str) -> Result<bool, Failure> {
    match tx.execute(sql, &[]).await {
        Ok(_) => {}
        Err(RelError::Serialization) => {
            let _ = tx.rollback().await;
            return Ok(false);
        }
        Err(e) => {
            let _ = tx.rollback().await;
            return Err(e.into());
        }
    }
    match tx.commit().await {
        Ok(()) => Ok(true),
        Err(RelError::Serialization) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Two transactions at `level` each read how many rows have `n = 1` (two), then each sets a different
/// row to 0 (write skew). Returns whether each committed.
async fn write_skew<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    table: &str,
    level: Isolation,
) -> Result<(bool, bool), Failure> {
    b.execute(&format!("DELETE FROM {table}"), &[]).await?;
    let ins = format!("INSERT INTO {table} (id, n) VALUES ({}, 1)", s.p(1));
    b.execute(&ins, &[Value::Int(1)]).await?;
    b.execute(&ins, &[Value::Int(2)]).await?;
    let read = format!("SELECT COUNT(*) FROM {table} WHERE n = 1");
    let mut t1 = b.begin(level).await?;
    let mut t2 = b.begin(level).await?;
    t1.query(&read, &[]).await?;
    t2.query(&read, &[]).await?;
    let c1 = finish(t1, &format!("UPDATE {table} SET n = 0 WHERE id = 1")).await?;
    let c2 = finish(t2, &format!("UPDATE {table} SET n = 0 WHERE id = 2")).await?;
    Ok((c1, c2))
}

/// Poll two futures together until both finish. The conformance suite has no async runtime of its
/// own, and a deadlock cannot be made by awaiting one transaction at a time.
async fn join2<A: std::future::Future, B: std::future::Future>(
    a: A,
    b: B,
) -> (A::Output, B::Output) {
    use std::task::Poll;
    let mut a = Box::pin(a);
    let mut b = Box::pin(b);
    let mut ra = None;
    let mut rb = None;
    std::future::poll_fn(|cx| {
        if ra.is_none()
            && let Poll::Ready(v) = a.as_mut().poll(cx)
        {
            ra = Some(v);
        }
        if rb.is_none()
            && let Poll::Ready(v) = b.as_mut().poll(cx)
        {
            rb = Some(v);
        }
        if ra.is_some() && rb.is_some() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    (ra.unwrap(), rb.unwrap())
}

/// `rel.error.deadlock`: two transactions each hold one row and ask for the other's. The server picks
/// a victim; the contract is that the victim's error is [`RelError::Deadlock`] and the other
/// transaction completes and commits.
async fn deadlock<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_deadlock";
    if matches!(s.0, Dialect::Sqlite) {
        return Err(Failure::Backend(RelError::Unsupported(
            "SQLite takes one write lock for the whole database, so two writers cannot wait on each other in a cycle".to_string(),
        )));
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, 0)", s.p(1));
    b.execute(&ins, &[Value::Int(1)]).await?;
    b.execute(&ins, &[Value::Int(2)]).await?;
    let upd = |id: i64| format!("UPDATE {T} SET n = n + 1 WHERE id = {id}");
    let result = async {
        let mut t1 = b.begin(Isolation::ReadCommitted).await?;
        let mut t2 = b.begin(Isolation::ReadCommitted).await?;
        // Each holds one row ...
        t1.execute(&upd(1), &[]).await?;
        t2.execute(&upd(2), &[]).await?;
        // ... and now asks for the other's: a cycle, which the server must break.
        let (r1, r2) = join2(t1.execute(&upd(2), &[]), t2.execute(&upd(1), &[])).await;
        let (victim, survivor) = match (r1, r2) {
            (Err(RelError::Deadlock), Ok(_)) => (t1, t2),
            (Ok(_), Err(RelError::Deadlock)) => (t2, t1),
            (Ok(_), Ok(_)) => {
                let _ = t1.rollback().await;
                let _ = t2.rollback().await;
                return wrong("a lock cycle was not broken: both transactions completed");
            }
            (Err(RelError::Deadlock), Err(RelError::Deadlock)) => {
                let _ = t1.rollback().await;
                let _ = t2.rollback().await;
                return wrong("both transactions were refused as deadlock victims; one should survive");
            }
            (r1, r2) => {
                let _ = t1.rollback().await;
                let _ = t2.rollback().await;
                return wrong(format!(
                    "a lock cycle ended with {:?} and {:?}, not exactly one RelError::Deadlock and one success",
                    r1.err(),
                    r2.err()
                ));
            }
        };
        let _ = victim.rollback().await;
        survivor.commit().await?;
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

async fn serializable<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_serializable";
    match s.0 {
        Dialect::Postgres | Dialect::MySql | Dialect::MariaDb => {}
        _ => {
            no_concurrent_commit(s)?;
            return Err(Failure::Backend(RelError::Unsupported(format!(
                "no probe for {}",
                s.0
            ))));
        }
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = if matches!(s.0, Dialect::Postgres) {
        async {
            // Control: at read committed the schedule does commit both, so the probe can see the anomaly.
            let control = write_skew(b, s, T, Isolation::ReadCommitted).await?;
            if control != (true, true) {
                return wrong(format!(
                    "control: at read committed the write-skew schedule committed {control:?}, not both"
                ));
            }
            let (c1, c2) = write_skew(b, s, T, Isolation::Serializable).await?;
            if c1 && c2 {
                return wrong("two serializable transactions that each read both rows and wrote a different one both committed (write skew)");
            }
            if !c1 && !c2 {
                return wrong("both serializable transactions were refused: one should have committed");
            }
            Ok(())
        }
        .await
    } else {
        async {
            b.execute(
                &format!("INSERT INTO {T} (id, n) VALUES ({}, 1)", s.p(1)),
                &[Value::Int(1)],
            )
            .await?;
            let read = format!("SELECT n FROM {T} WHERE id = 1");
            let nowait = format!("SELECT id FROM {T} WHERE id = 1 FOR UPDATE NOWAIT");
            // Control: after a plain read at read committed the row is not locked.
            let mut rc = b.begin(Isolation::ReadCommitted).await?;
            rc.query(&read, &[]).await?;
            let free = b.query(&nowait, &[]).await;
            let _ = rc.rollback().await;
            if !matches!(&free, Ok(rows) if rows.len() == 1) {
                return wrong(format!(
                    "control: a plain read at read committed left the row locked ({free:?})"
                ));
            }
            let mut tx = b.begin(Isolation::Serializable).await?;
            tx.query(&read, &[]).await?;
            let held = b.query(&nowait, &[]).await;
            let _ = tx.rollback().await;
            if held.is_ok() {
                return wrong(
                    "a plain read in a serializable transaction did not lock the row it read",
                );
            }
            match b.query(&nowait, &[]).await {
                Ok(rows) if rows.len() == 1 => Ok(()),
                other => wrong(format!(
                    "the row is still locked after the serializable transaction ended ({other:?})"
                )),
            }
        }
        .await
    };
    drop_tables(b, &[T]).await?;
    result
}

async fn repeatable_read<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_repeatable";
    no_concurrent_commit(s)?;
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let read = format!("SELECT n FROM {T} WHERE id = 1");
    let result = async {
        b.execute(&ins, &[Value::Int(1), Value::Int(1)]).await?;
        let mut tx = b.begin(Isolation::RepeatableRead).await?;
        let first = tx.query(&read, &[]).await?;
        if first.first().and_then(|r| r.int(0)) != Some(1) {
            let _ = tx.rollback().await;
            return wrong("the first read did not return the row written before the transaction");
        }
        // `b.execute` runs on another connection, outside `tx`, and commits at once.
        b.execute(
            &format!("UPDATE {T} SET n = 2 WHERE id = 1"),
            &[],
        )
        .await?;
        b.execute(&ins, &[Value::Int(2), Value::Int(2)]).await?;
        let again = tx.query(&read, &[]).await?;
        let seen = again.first().and_then(|r| r.int(0));
        if seen != Some(1) {
            let _ = tx.rollback().await;
            return wrong(format!(
                "a row read twice in one transaction changed from 1 to {seen:?} (non-repeatable read)"
            ));
        }
        let rows = tx
            .query(&format!("SELECT COUNT(*) FROM {T}"), &[])
            .await?;
        let n = rows.first().and_then(|r| r.int(0));
        if n != Some(1) {
            let _ = tx.rollback().await;
            return wrong(format!(
                "a table counted inside one transaction went from 1 to {n:?} rows (phantom read)"
            ));
        }
        tx.commit().await?;
        let after = b.query(&read, &[]).await?;
        if after.first().and_then(|r| r.int(0)) != Some(2) {
            return wrong("the other connection's committed update is not visible after the transaction ends");
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

async fn savepoint<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_savepoint";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let result = async {
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        tx.execute(&ins, &[Value::Int(1), Value::Int(1)]).await?;
        tx.execute("SAVEPOINT persistant_sp", &[]).await?;
        tx.execute(&ins, &[Value::Int(2), Value::Int(2)]).await?;
        tx.execute("ROLLBACK TO SAVEPOINT persistant_sp", &[])
            .await?;
        tx.commit().await?;
        let rows = b
            .query(&format!("SELECT id FROM {T} ORDER BY id"), &[])
            .await?;
        let ids: Vec<Option<i64>> = rows.iter().map(|r| r.int(0)).collect();
        if ids != [Some(1)] {
            return wrong(format!(
                "after ROLLBACK TO a savepoint and commit, expected only row 1, found {ids:?}"
            ));
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

async fn row_lock<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_row_lock";
    if matches!(s.0, Dialect::Sqlite) {
        return Err(Failure::Backend(RelError::Unsupported(
            "SQLite has no row locks: a write locks the whole database".to_string(),
        )));
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    b.execute(
        &format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2)),
        &[Value::Int(1), Value::Int(1)],
    )
    .await?;
    let lock = format!("SELECT id FROM {T} WHERE id = 1 FOR UPDATE");
    let probe = format!("SELECT id FROM {T} WHERE id = 1 FOR UPDATE SKIP LOCKED");
    let result = async {
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        if tx.query(&lock, &[]).await?.len() != 1 {
            return wrong("FOR UPDATE did not return the row it locks");
        }
        // `b.query` runs on another connection, outside `tx`.
        let held = b.query(&probe, &[]).await;
        let held = match held {
            Ok(rows) => rows.len(),
            Err(e) => {
                let _ = tx.rollback().await;
                return Err(e.into());
            }
        };
        if held != 0 {
            let _ = tx.rollback().await;
            return wrong("another connection locked a row an open transaction holds FOR UPDATE");
        }
        tx.commit().await?;
        if b.query(&probe, &[]).await?.len() != 1 {
            return wrong("the row is still locked after the transaction committed");
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.skip_locked`: a work queue read. With one of three rows locked by an open transaction,
/// another connection gets exactly the other two; once it ends, all three.
async fn skip_locked<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_skip_locked";
    if matches!(s.0, Dialect::Sqlite) {
        return Err(Failure::Backend(RelError::Unsupported(
            "SQLite has no row locks: a write locks the whole database".to_string(),
        )));
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    for id in 1..=3 {
        b.execute(
            &format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2)),
            &[Value::Int(id), Value::Int(id)],
        )
        .await?;
    }
    let lock = format!("SELECT id FROM {T} WHERE id = 2 FOR UPDATE");
    let take = format!("SELECT id FROM {T} ORDER BY id FOR UPDATE SKIP LOCKED");
    let result = async {
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        if tx.query(&lock, &[]).await?.len() != 1 {
            return wrong("FOR UPDATE did not return the row it locks");
        }
        // `b.query` runs on another connection, outside `tx`, and its own locks end with it.
        let held = match b.query(&take, &[]).await {
            Ok(rows) => rows,
            Err(e) => {
                let _ = tx.rollback().await;
                return Err(e.into());
            }
        };
        let ids: Vec<Vec<Value>> = held.iter().map(|r| r.values.clone()).collect();
        if ids != [vec![Value::Int(1)], vec![Value::Int(3)]] {
            let _ = tx.rollback().await;
            return wrong("SKIP LOCKED did not return exactly the rows that are not locked");
        }
        tx.commit().await?;
        if b.query(&take, &[]).await?.len() != 3 {
            return wrong("a row is still skipped after the transaction committed");
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.advisory_lock`: a named lock held by an open transaction refuses another connection until that
/// transaction ends, and a different name is not held.
async fn advisory_lock<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    use crate::advisory;
    if !matches!(s.0, Dialect::Postgres) {
        return Err(Failure::Backend(RelError::Unsupported(format!(
            "{} has no transaction-scoped named lock",
            s.0
        ))));
    }
    const NAME: &str = "persistant-conformance/advisory/held";
    const OTHER: &str = "persistant-conformance/advisory/other";
    // A second connection tries the lock inside its own transaction, which it then ends: a lock it
    // took must not outlive the probe.
    async fn probe<R: RelationalBackend>(b: &R, name: &str) -> Result<bool, Failure> {
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        let got = advisory::try_lock(&mut tx, &Dialect::Postgres, name).await;
        let _ = tx.rollback().await;
        Ok(got?)
    }
    let mut holder = b.begin(Isolation::ReadCommitted).await?;
    advisory::lock(&mut holder, &Dialect::Postgres, NAME).await?;
    let held = async {
        if probe(b, NAME).await? {
            return wrong("another connection took a named lock an open transaction holds");
        }
        if !probe(b, OTHER).await? {
            return wrong("a lock on a different name was refused");
        }
        Ok(())
    }
    .await;
    if held.is_err() {
        let _ = holder.rollback().await;
        return held;
    }
    // The holder takes it again: no deadlock with itself.
    advisory::lock(&mut holder, &Dialect::Postgres, NAME).await?;
    holder.commit().await?;
    if !probe(b, NAME).await? {
        return wrong("the lock is still held after its transaction committed");
    }
    // A rolled-back holder releases it too.
    let mut holder = b.begin(Isolation::ReadCommitted).await?;
    advisory::lock(&mut holder, &Dialect::Postgres, NAME).await?;
    holder.rollback().await?;
    if !probe(b, NAME).await? {
        return wrong("the lock is still held after its transaction rolled back");
    }
    Ok(())
}

/// `constrained = false` drops the `WHERE`: the known-bad control, a backend that ignores the condition.
async fn upsert_where<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    constrained: bool,
) -> Result<(), Failure> {
    const T: &str = "persistant_rel_upsert";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    // MySQL and MariaDB have no `DO UPDATE .. WHERE`: the condition moves into the assignment.
    let up = if matches!(s.0, Dialect::MySql | Dialect::MariaDb) {
        let set = if constrained {
            format!("IF({T}.n < VALUES(n), VALUES(n), {T}.n)")
        } else {
            "VALUES(n)".to_string()
        };
        format!(
            "INSERT INTO {T} (id, n) VALUES ({}, {}) ON DUPLICATE KEY UPDATE n = {set}",
            s.p(1),
            s.p(2)
        )
    } else {
        let cond = if constrained {
            format!(" WHERE {T}.n < EXCLUDED.n")
        } else {
            String::new()
        };
        format!(
            "INSERT INTO {T} (id, n) VALUES ({}, {}) ON CONFLICT (id) DO UPDATE SET n = EXCLUDED.n{cond}",
            s.p(1),
            s.p(2)
        )
    };
    let result = async {
        // Absent: inserted. Then a lower value is refused by the WHERE, a higher one stored.
        for (n, want) in [(10, 10), (5, 10), (20, 20)] {
            b.execute(&up, &[Value::Int(1), Value::Int(n)]).await?;
            let rows = b
                .query(&format!("SELECT n FROM {T} WHERE id = 1"), &[])
                .await?;
            let got = rows.first().and_then(|r| r.int(0));
            if got != Some(want) {
                return wrong(format!(
                    "upsert of {n} left {got:?}, expected {want} (the WHERE must hold the row when n is not higher)"
                ));
            }
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

async fn unique<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_unique";
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let result = async {
        b.execute(&ins, &[Value::Int(1), Value::Int(1)]).await?;
        match b.execute(&ins, &[Value::Int(1), Value::Int(2)]).await {
            Err(RelError::UniqueViolation { .. }) => {}
            other => return wrong(format!("a duplicate key came back as {other:?}")),
        }
        // Inside a transaction too.
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        let dup = tx.execute(&ins, &[Value::Int(1), Value::Int(3)]).await;
        let _ = tx.rollback().await;
        match dup {
            Err(RelError::UniqueViolation { .. }) => Ok(()),
            other => wrong(format!(
                "a duplicate key in a transaction came back as {other:?}"
            )),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.unique_index.partial`: `code` is unique only among the rows with `live = 1`.
async fn partial_unique_index<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    constrained: bool,
) -> Result<(), Failure> {
    const T: &str = "persistant_rel_partial_index";
    if matches!(s.0, Dialect::MySql | Dialect::MariaDb) {
        return Err(Failure::Backend(RelError::Unsupported(
            "MySQL and MariaDB have no index with a WHERE predicate".to_string(),
        )));
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, code BIGINT NOT NULL, live BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        if constrained {
            b.execute(
                &format!("CREATE UNIQUE INDEX {T}_code ON {T} (code) WHERE live = 1"),
                &[],
            )
            .await?;
        }
        let ins = format!(
            "INSERT INTO {T} (id, code, live) VALUES ({}, {}, {})",
            s.p(1),
            s.p(2),
            s.p(3)
        );
        let row = |id, live| [Value::Int(id), Value::Int(7), Value::Int(live)];
        // Rows outside the predicate may repeat, beside each other and beside one inside it.
        for (id, live) in [(1, 0), (2, 0), (3, 1)] {
            match b.execute(&ins, &row(id, live)).await {
                Ok(_) => {}
                Err(RelError::UniqueViolation { .. }) => {
                    return wrong("a duplicate outside the index predicate was refused");
                }
                Err(e) => return Err(Failure::Backend(e)),
            }
        }
        match b.execute(&ins, &row(4, 1)).await {
            Err(RelError::UniqueViolation { .. }) => Ok(()),
            Err(e) => Err(Failure::Backend(e)),
            Ok(_) => wrong("a duplicate inside the index predicate was accepted"),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.unique_index.expression`: `name` is unique after `lower(trim(..))`.
async fn expression_unique_index<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    constrained: bool,
) -> Result<(), Failure> {
    const T: &str = "persistant_rel_expr_index";
    if matches!(s.0, Dialect::MariaDb) {
        return Err(Failure::Backend(RelError::Unsupported(
            "MariaDB has no index on an expression".to_string(),
        )));
    }
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, name {} NOT NULL){}",
            s.pk("id"),
            s.ty(Ty::Text),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        if constrained {
            // MySQL wants a functional key part in its own parentheses; the others accept them.
            b.execute(
                &format!("CREATE UNIQUE INDEX {T}_name ON {T} ((lower(trim(name))))"),
                &[],
            )
            .await?;
        }
        let ins = format!("INSERT INTO {T} (id, name) VALUES ({}, {})", s.p(1), s.p(2));
        let row = |id, name: &str| [Value::Int(id), Value::Text(name.to_string())];
        b.execute(&ins, &row(1, "Ada")).await?;
        b.execute(&ins, &row(2, "Grace")).await?;
        match b.execute(&ins, &row(3, "  aDA ")).await {
            Err(RelError::UniqueViolation { .. }) => Ok(()),
            Err(e) => Err(Failure::Backend(e)),
            Ok(_) => wrong("a name equal after lower(trim(..)) was accepted"),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.trigger`: the database itself enforces "n never goes down" with a row trigger.
async fn trigger<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_trigger";
    const F: &str = "persistant_rel_trigger_fn";
    const WHY: &str = "persistant: n may not decrease";
    // Dropping the table drops its trigger; PostgreSQL's trigger function outlives both.
    async fn clean<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), RelError> {
        drop_tables(b, &[T]).await?;
        if matches!(s.0, Dialect::Postgres) {
            b.execute(&format!("DROP FUNCTION IF EXISTS {F}()"), &[])
                .await?;
        }
        Ok(())
    }
    clean(b, s).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        if constrained {
            let on = format!("CREATE TRIGGER {T}_guard BEFORE UPDATE ON {T} FOR EACH ROW");
            match s.0 {
                Dialect::Postgres => {
                    b.execute(
                        &format!(
                            "CREATE FUNCTION {F}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN                              IF NEW.n < OLD.n THEN RAISE EXCEPTION '{WHY}'; END IF;                              RETURN NEW; END $$"
                        ),
                        &[],
                    )
                    .await?;
                    b.execute(&format!("{on} EXECUTE FUNCTION {F}()"), &[])
                        .await?;
                }
                Dialect::Sqlite => {
                    b.execute(
                        &format!(
                            "{on} WHEN NEW.n < OLD.n BEGIN SELECT RAISE(ABORT, '{WHY}'); END"
                        ),
                        &[],
                    )
                    .await?;
                }
                _ => {
                    b.execute(
                        &format!(
                            "{on} BEGIN IF NEW.n < OLD.n THEN                              SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = '{WHY}'; END IF; END"
                        ),
                        &[],
                    )
                    .await?;
                }
            }
        }
        b.execute(
            &format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2)),
            &[Value::Int(1), Value::Int(5)],
        )
        .await?;
        let set = format!("UPDATE {T} SET n = {} WHERE id = 1", s.p(1));
        let read = format!("SELECT n FROM {T} WHERE id = 1");
        let refused = |r: Result<u64, RelError>| match r {
            Err(e) if e.to_string().contains(WHY) => Ok(()),
            Err(e) => Err(Failure::Backend(e)),
            Ok(_) => wrong("an update the trigger forbids was accepted"),
        };
        refused(b.execute(&set, &[Value::Int(4)]).await)?;
        let mut tx = b.begin(Isolation::ReadCommitted).await?;
        let inside = tx.execute(&set, &[Value::Int(3)]).await;
        let _ = tx.rollback().await;
        refused(inside)?;
        let rows = b.query(&read, &[]).await?;
        if rows.first().map(|r| r.values.as_slice()) != Some(&[Value::Int(5)]) {
            return wrong("a refused update changed the row");
        }
        b.execute(&set, &[Value::Int(6)]).await?;
        let rows = b.query(&read, &[]).await?;
        if rows.first().map(|r| r.values.as_slice()) != Some(&[Value::Int(6)]) {
            return wrong("an allowed update did not take effect");
        }
        Ok(())
    }
    .await;
    clean(b, s).await?;
    result
}

/// `rel.json`: a JSON column refuses text that is not JSON and can be filtered by a field of the document.
/// `constrained = false` makes the column plain text, which must be caught accepting the bad value.
async fn json<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_json";
    // The parameter is bound as text, so PostgreSQL needs the casts spelled out.
    let (column, value, field) = match s.0 {
        Dialect::Postgres if constrained => {
            ("JSONB", "CAST(CAST($1 AS text) AS jsonb)", "doc ->> 'name'")
        }
        Dialect::Postgres => ("TEXT", "$1", "CAST(doc AS jsonb) ->> 'name'"),
        Dialect::MySql | Dialect::MariaDb => (
            if constrained { "JSON" } else { "LONGTEXT" },
            "?",
            "JSON_UNQUOTE(JSON_EXTRACT(doc, '$.name'))",
        ),
        _ => {
            return Err(Failure::Backend(RelError::Unsupported(format!(
                "{} has no JSON column type",
                s.0
            ))));
        }
    };
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, doc {column} NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        let ins = |id: i64| format!("INSERT INTO {T} (id, doc) VALUES ({id}, {value})");
        for (id, name) in [(1, "ant"), (2, "bee \u{2713}")] {
            let doc = format!("{{\"name\": \"{name}\", \"tags\": [1, 2]}}");
            b.execute(&ins(id), &[Value::Text(doc)]).await?;
        }
        let find = format!("SELECT id FROM {T} WHERE {field} = {}", s.p(1));
        for (id, name) in [(1, "ant"), (2, "bee \u{2713}")] {
            let rows = b.query(&find, &[Value::Text(name.to_string())]).await?;
            if rows.len() != 1 || rows[0].values != [Value::Int(id)] {
                return wrong(format!(
                    "filtering on a JSON field found {rows:?}, not row {id}"
                ));
            }
        }
        let bad = [Value::Text("{\"name\": ".to_string())];
        match b.execute(&ins(3), &bad).await {
            Ok(_) => wrong("text that is not JSON was accepted"),
            Err(e @ RelError::Unavailable(_)) => Err(Failure::Backend(e)),
            Err(_) => Ok(()),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.array`: a text array column refuses text that is not an array and can be filtered by one whole
/// element. `constrained = false` makes the column plain text, which must be caught accepting the bad value.
async fn array<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_array";
    if s.0 != Dialect::Postgres {
        return Err(Failure::Backend(RelError::Unsupported(format!(
            "{} has no array column type",
            s.0
        ))));
    }
    // The parameter is bound as text, so PostgreSQL needs the casts spelled out.
    let (column, value, elements) = if constrained {
        ("TEXT[]", "CAST(CAST($1 AS text) AS text[])", "tags")
    } else {
        ("TEXT", "$1", "CAST(tags AS text[])")
    };
    drop_tables(b, &[T]).await?;
    b.execute(
        &format!("CREATE TABLE {T} ({}, tags {column} NOT NULL)", s.pk("id")),
        &[],
    )
    .await?;
    let result = async {
        let ins = |id: i64| format!("INSERT INTO {T} (id, tags) VALUES ({id}, {value})");
        for (id, literal) in [(1, "{ant,\"a,b\"}"), (2, "{\"bee \u{2713}\"}")] {
            b.execute(&ins(id), &[Value::Text(literal.to_string())])
                .await?;
        }
        let find = format!("SELECT id FROM {T} WHERE $1 = ANY({elements}) ORDER BY id");
        for (element, id) in [
            ("ant", Some(1)),
            ("a,b", Some(1)),
            ("bee \u{2713}", Some(2)),
            ("a", None),
        ] {
            let rows = b.query(&find, &[Value::Text(element.to_string())]).await?;
            let found: Vec<_> = rows.iter().flat_map(|r| r.values.clone()).collect();
            let expected: Vec<_> = id.into_iter().map(Value::Int).collect();
            if found != expected {
                return wrong(format!(
                    "filtering on the element {element:?} found {found:?}, not {expected:?}"
                ));
            }
        }
        let bad = [Value::Text("{ant".to_string())];
        match b.execute(&ins(3), &bad).await {
            Ok(_) => wrong("text that is not an array was accepted"),
            Err(e @ RelError::Unavailable(_)) => Err(Failure::Backend(e)),
            Err(_) => Ok(()),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.catalog`: a trigger and a stored function are listed by name while they exist and not afterwards.
/// `constrained = false` creates neither, which must be caught as not listed.
async fn catalog<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_catalog";
    const F: &str = "persistant_rel_catalog_fn";
    const G: &str = "persistant_rel_catalog_guard";
    let (triggers, functions) = match s.0 {
        Dialect::Postgres => (
            "SELECT COUNT(*) FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid \
             WHERE c.relnamespace = CAST(current_schema() AS regnamespace) \
             AND c.relname = $1 AND t.tgname = $2",
            "SELECT COUNT(*) FROM pg_proc \
             WHERE pronamespace = CAST(current_schema() AS regnamespace) AND proname = $1",
        ),
        Dialect::MySql | Dialect::MariaDb => (
            "SELECT COUNT(*) FROM information_schema.triggers \
             WHERE trigger_schema = DATABASE() AND event_object_table = ? AND trigger_name = ?",
            "SELECT COUNT(*) FROM information_schema.routines \
             WHERE routine_schema = DATABASE() AND routine_type = 'FUNCTION' AND routine_name = ?",
        ),
        _ => {
            return Err(Failure::Backend(RelError::Unsupported(format!(
                "{} has no stored functions",
                s.0
            ))));
        }
    };
    let postgres = s.0 == Dialect::Postgres;
    // Dropping the table drops its trigger; the function outlives it.
    async fn clean<R: RelationalBackend>(b: &R, postgres: bool) -> Result<(), RelError> {
        drop_tables(b, &[T]).await?;
        let args = if postgres { "()" } else { "" };
        b.execute(&format!("DROP FUNCTION IF EXISTS {F}{args}"), &[])
            .await?;
        Ok(())
    }
    clean(b, postgres).await?;
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        if constrained {
            let on = format!("CREATE TRIGGER {G} BEFORE UPDATE ON {T} FOR EACH ROW");
            if postgres {
                b.execute(
                    &format!(
                        "CREATE FUNCTION {F}() RETURNS trigger LANGUAGE plpgsql \
                         AS $$ BEGIN RETURN NEW; END $$"
                    ),
                    &[],
                )
                .await?;
                b.execute(&format!("{on} EXECUTE FUNCTION {F}()"), &[])
                    .await?;
            } else {
                b.execute(
                    &format!("CREATE FUNCTION {F}() RETURNS INT DETERMINISTIC RETURN 1"),
                    &[],
                )
                .await?;
                b.execute(&format!("{on} SET NEW.n = NEW.n"), &[]).await?;
            }
        }
        let trigger_names = [Value::Text(T.to_string()), Value::Text(G.to_string())];
        let function_name = [Value::Text(F.to_string())];
        let listed = |what: &str, rows: &[Row], expected: i64| {
            let found = rows.first().map(|r| r.values.as_slice());
            if found == Some(&[Value::Int(expected)]) {
                Ok(())
            } else {
                wrong(format!(
                    "the catalog counted {found:?} of the {what}, not {expected}"
                ))
            }
        };
        listed("trigger", &b.query(triggers, &trigger_names).await?, 1)?;
        listed("function", &b.query(functions, &function_name).await?, 1)?;
        let table = if postgres {
            format!(" ON {T}")
        } else {
            String::new()
        };
        b.execute(&format!("DROP TRIGGER {G}{table}"), &[]).await?;
        listed(
            "dropped trigger",
            &b.query(triggers, &trigger_names).await?,
            0,
        )?;
        clean(b, postgres).await?;
        listed(
            "dropped function",
            &b.query(functions, &function_name).await?,
            0,
        )?;
        Ok(())
    }
    .await;
    clean(b, postgres).await?;
    result
}

/// `rel.session_setting`: a setting made for one transaction is what a trigger reads, only inside it.
/// The trigger refuses every delete unless the setting says `on`.
async fn session_setting<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    const T: &str = "persistant_rel_setting";
    const F: &str = "persistant_rel_setting_fn";
    const NAME: &str = "persistant.allow_delete";
    const WHY: &str = "persistant: delete not allowed";
    if !matches!(s.0, Dialect::Postgres) {
        return Err(Failure::Backend(RelError::Unsupported(format!(
            "{} has no transaction-local setting",
            s.0
        ))));
    }
    async fn clean<R: RelationalBackend>(b: &R) -> Result<(), RelError> {
        drop_tables(b, &[T]).await?;
        b.execute(&format!("DROP FUNCTION IF EXISTS {F}()"), &[])
            .await?;
        Ok(())
    }
    clean(b).await?;
    b.execute(
        &format!("CREATE TABLE {T} ({}){}", s.pk("id"), s.tail()),
        &[],
    )
    .await?;
    let result = async {
        b.execute(
            &format!(
                "CREATE FUNCTION {F}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN \
                 IF current_setting('{NAME}', true) IS DISTINCT FROM 'on' THEN \
                 RAISE EXCEPTION '{WHY}'; END IF; RETURN OLD; END $$"
            ),
            &[],
        )
        .await?;
        b.execute(
            &format!(
                "CREATE TRIGGER {T}_guard BEFORE DELETE ON {T} FOR EACH ROW EXECUTE FUNCTION {F}()"
            ),
            &[],
        )
        .await?;
        b.execute(&format!("INSERT INTO {T} (id) VALUES (1), (2), (3)"), &[])
            .await?;
        let set = format!("SELECT set_config('{NAME}', 'on', true)");
        let read = format!("SELECT current_setting('{NAME}', true)");
        let delete = format!("DELETE FROM {T} WHERE id = {}", s.p(1));
        let is_on = |rows: &[Row]| {
            rows.first().map(|r| r.values.as_slice()) == Some(&[Value::Text("on".to_string())])
        };
        let refused = |r: Result<u64, RelError>| match r {
            Err(e) if e.to_string().contains(WHY) => Ok(()),
            Err(e) => Err(Failure::Backend(e)),
            Ok(_) => wrong("a delete was accepted with no setting made for it"),
        };
        refused(b.execute(&delete, &[Value::Int(1)]).await)?;
        for (id, commit) in [(1, true), (2, false)] {
            let mut tx = b.begin(Isolation::ReadCommitted).await?;
            let inside = async {
                tx.query(&set, &[]).await?;
                if !is_on(&tx.query(&read, &[]).await?) {
                    return wrong("the transaction cannot read the setting it made");
                }
                if is_on(&b.query(&read, &[]).await?) {
                    return wrong("another connection reads a transaction's setting");
                }
                match tx.execute(&delete, &[Value::Int(id)]).await {
                    Ok(1) => Ok(()),
                    other => wrong(format!("the trigger did not see the setting: {other:?}")),
                }
            }
            .await;
            if commit && inside.is_ok() {
                tx.commit().await?;
            } else {
                let _ = tx.rollback().await;
            }
            inside?;
            // Several reads, so that a pool hands back the connection the transaction used.
            for _ in 0..16 {
                if is_on(&b.query(&read, &[]).await?) {
                    return wrong("the setting outlived its transaction");
                }
            }
            refused(b.execute(&delete, &[Value::Int(3)]).await)?;
        }
        Ok(())
    }
    .await;
    clean(b).await?;
    result
}

async fn foreign_key<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    constrained: bool,
) -> Result<(), Failure> {
    const P: &str = "persistant_rel_fk_parent";
    const C: &str = "persistant_rel_fk_child";
    drop_tables(b, &[C, P]).await?;
    b.execute(
        &format!("CREATE TABLE {P} ({}){}", s.pk("id"), s.tail()),
        &[],
    )
    .await?;
    let refs = if constrained {
        format!(", FOREIGN KEY (pid) REFERENCES {P}(id)")
    } else {
        String::new()
    };
    b.execute(
        &format!(
            "CREATE TABLE {C} ({}, pid BIGINT NOT NULL{refs}){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        b.execute(
            &format!("INSERT INTO {P} (id) VALUES ({})", s.p(1)),
            &[Value::Int(1)],
        )
        .await?;
        let ins = format!("INSERT INTO {C} (id, pid) VALUES ({}, {})", s.p(1), s.p(2));
        b.execute(&ins, &[Value::Int(1), Value::Int(1)]).await?;
        match b.execute(&ins, &[Value::Int(2), Value::Int(99)]).await {
            Err(RelError::ForeignKeyViolation { .. }) => {}
            Ok(_) => return wrong("a reference to a missing row was accepted"),
            other => {
                return wrong(format!(
                    "a reference to a missing row came back as {other:?}"
                ));
            }
        }
        match b
            .execute(
                &format!("DELETE FROM {P} WHERE id = {}", s.p(1)),
                &[Value::Int(1)],
            )
            .await
        {
            Err(RelError::ForeignKeyViolation { .. }) => Ok(()),
            Ok(_) => wrong("a referenced row was deleted"),
            other => wrong(format!("deleting a referenced row came back as {other:?}")),
        }
    }
    .await;
    drop_tables(b, &[C, P]).await?;
    result
}

async fn check<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_check";
    drop_tables(b, &[T]).await?;
    let ck = if constrained { " CHECK (n >= 0)" } else { "" };
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT NOT NULL{ck}){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let ins = format!("INSERT INTO {T} (id, n) VALUES ({}, {})", s.p(1), s.p(2));
    let result = async {
        b.execute(&ins, &[Value::Int(1), Value::Int(0)]).await?;
        match b.execute(&ins, &[Value::Int(2), Value::Int(-1)]).await {
            Err(RelError::CheckViolation { .. }) => Ok(()),
            Ok(_) => wrong("a row violating a CHECK was accepted"),
            other => wrong(format!("a row violating a CHECK came back as {other:?}")),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.error.not_null`: `NULL` given and column left out are both `NotNullViolation`, and a `CHECK`
/// on the same table is not. `constrained = false` makes the column nullable.
async fn not_null<R: RelationalBackend>(b: &R, s: &Sql, constrained: bool) -> Result<(), Failure> {
    const T: &str = "persistant_rel_not_null";
    drop_tables(b, &[T]).await?;
    let nn = if constrained { " NOT NULL" } else { "" };
    b.execute(
        &format!(
            "CREATE TABLE {T} ({}, n BIGINT{nn}, m BIGINT CHECK (m >= 0)){}",
            s.pk("id"),
            s.tail()
        ),
        &[],
    )
    .await?;
    let result = async {
        b.execute(&format!("INSERT INTO {T} (id, n) VALUES (1, 0)"), &[])
            .await?;
        for (what, sql) in [
            ("NULL", format!("INSERT INTO {T} (id, n) VALUES (2, NULL)")),
            ("no value", format!("INSERT INTO {T} (id) VALUES (3)")),
        ] {
            match b.execute(&sql, &[]).await {
                Err(RelError::NotNullViolation { .. }) => {}
                Ok(_) => return wrong(format!("{what} for a NOT NULL column was accepted")),
                other => {
                    return wrong(format!(
                        "{what} for a NOT NULL column came back as {other:?}"
                    ));
                }
            }
        }
        match b
            .execute(
                &format!("INSERT INTO {T} (id, n, m) VALUES (4, 0, -1)"),
                &[],
            )
            .await
        {
            Err(RelError::CheckViolation { .. }) => Ok(()),
            Ok(_) => wrong("a row violating a CHECK was accepted"),
            other => wrong(format!("a row violating a CHECK came back as {other:?}")),
        }
    }
    .await;
    drop_tables(b, &[T]).await?;
    result
}

/// `rel.error.unavailable`: a transaction pins one connection; another kills it on the server; the
/// transaction's next statement must say the server went away.
async fn unavailable<R: RelationalBackend>(b: &R, s: &Sql) -> Result<(), Failure> {
    let who = match s.0 {
        Dialect::Postgres => "SELECT pg_backend_pid()::bigint",
        Dialect::MySql | Dialect::MariaDb => "SELECT CAST(CONNECTION_ID() AS SIGNED)",
        _ => {
            return Err(Failure::Backend(RelError::Unsupported(
                "no server connection to kill".to_string(),
            )));
        }
    };
    let mut tx = b.begin(Isolation::ReadCommitted).await?;
    let rows = tx.query(who, &[]).await?;
    let Some(&Value::Int(id)) = rows.first().and_then(|r| r.values.first()) else {
        let _ = tx.rollback().await;
        return wrong(format!("the connection id came back as {rows:?}"));
    };
    let kill = match s.0 {
        // Waits (up to 5 s) until the backend has gone.
        Dialect::Postgres => format!("SELECT pg_terminate_backend({id}, 5000)"),
        _ => format!("KILL {id}"),
    };
    // A server that does not let this user kill its own connection cannot be probed.
    if let Err(e) = b.execute(&kill, &[]).await {
        let _ = tx.rollback().await;
        return Err(Failure::Backend(RelError::Unsupported(format!(
            "the connection could not be killed: {e}"
        ))));
    }
    let after = tx.query(who, &[]).await;
    let _ = tx.rollback().await;
    match after {
        Err(RelError::Unavailable(_)) => Ok(()),
        Ok(_) => wrong("a statement on a killed connection succeeded"),
        Err(e) => wrong(format!(
            "a statement on a killed connection came back as {e:?}"
        )),
    }
}

/// `rel.error.constraint_name`: a unique, a foreign-key and a check violation each name the
/// constraint the schema declared. A server that names none is "missing"; one that names another
/// is "wrong". `constrained = false` declares the same constraints under other names.
async fn constraint_name<R: RelationalBackend>(
    b: &R,
    s: &Sql,
    constrained: bool,
) -> Result<(), Failure> {
    const P: &str = "persistant_rel_cname_p";
    const C: &str = "persistant_rel_cname_c";
    const UNIQUE: &str = "persistant_cname_unique";
    const FOREIGN: &str = "persistant_cname_foreign";
    const CHECK: &str = "persistant_cname_check";
    let x = if constrained { "" } else { "_other" };
    drop_tables(b, &[C, P]).await?;
    b.execute(
        &format!("CREATE TABLE {P} ({}){}", s.pk("id"), s.tail()),
        &[],
    )
    .await?;
    let result = async {
        b.execute(
            &format!(
                "CREATE TABLE {C} ({}, u BIGINT NOT NULL, pid BIGINT NOT NULL, n BIGINT NOT NULL, \
                 CONSTRAINT {UNIQUE}{x} UNIQUE (u), \
                 CONSTRAINT {FOREIGN}{x} FOREIGN KEY (pid) REFERENCES {P} (id), \
                 CONSTRAINT {CHECK}{x} CHECK (n >= 0)){}",
                s.pk("id"),
                s.tail()
            ),
            &[],
        )
        .await?;
        b.execute(
            &format!("INSERT INTO {P} (id) VALUES ({})", s.p(1)),
            &[Value::Int(1)],
        )
        .await?;
        let ins = format!(
            "INSERT INTO {C} (id, u, pid, n) VALUES ({}, {}, {}, {})",
            s.p(1),
            s.p(2),
            s.p(3),
            s.p(4)
        );
        let row = |id, u, pid, n| [id, u, pid, n].map(Value::Int);
        b.execute(&ins, &row(1, 1, 1, 0)).await?;
        for (name, values) in [
            (UNIQUE, row(2, 1, 1, 0)),
            (FOREIGN, row(3, 3, 99, 0)),
            (CHECK, row(4, 4, 1, -1)),
        ] {
            let e = match b.execute(&ins, &values).await {
                Ok(_) => return wrong(format!("a row violating {name} was accepted")),
                Err(e) => e,
            };
            let classified = match name {
                UNIQUE => matches!(e, RelError::UniqueViolation { .. }),
                FOREIGN => matches!(e, RelError::ForeignKeyViolation { .. }),
                _ => matches!(e, RelError::CheckViolation { .. }),
            };
            if !classified {
                return wrong(format!("violating {name} came back as {e:?}"));
            }
            match e.constraint() {
                Some(got) if got == name => {}
                Some(got) => return wrong(format!("violating {name} named {got}")),
                None => {
                    return Err(Failure::Backend(RelError::Unsupported(format!(
                        "violating {name} reports no constraint name"
                    ))));
                }
            }
        }
        Ok(())
    }
    .await;
    drop_tables(b, &[C, P]).await?;
    result
}

// ---- certification --------------------------------------------------------------------------

/// The outcome of certifying one leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certified {
    /// The leaf.
    pub leaf: Leaf,
    /// The row to record.
    pub row: MatrixRow,
}

/// Run every leaf here against `target` and return one row per leaf.
///
/// A leaf is **on** only if the target passed *and* every known-bad control failed (see the module
/// docs for the positive control). `config` is the facts a gate can read for this target; `metadata`
/// is copied into every row with `test=rel::<leaf>` added.
pub async fn certify<R: RelationalBackend>(
    target: &R,
    config: &Config,
    metadata: &Config,
) -> Vec<Certified> {
    certify_leaves(target, config, metadata, &Leaf::ALL).await
}

/// As [`certify`], for the given leaves only (the eligibility check of a consumer that needs a few).
pub async fn certify_leaves<R: RelationalBackend>(
    target: &R,
    config: &Config,
    metadata: &Config,
    leaves: &[Leaf],
) -> Vec<Certified> {
    let mut out = Vec::new();
    for leaf in leaves.iter().copied() {
        let result = run_leaf(leaf, target, true).await;
        let positive_passed = !matches!(
            &result,
            Err(Failure::Backend(
                RelError::Unsupported(_) | RelError::Unavailable(_)
            ))
        );
        let mut known_bad_failed = true;
        for d in leaf.defects() {
            let bad = Defective::new(target, *d);
            if run_leaf(leaf, &bad, true).await.is_ok() {
                known_bad_failed = false;
            }
        }
        if leaf.has_unconstrained_control() && run_leaf(leaf, target, false).await.is_ok() {
            known_bad_failed = false;
        }
        let controls = Controls {
            positive_passed,
            known_bad_failed,
        };
        let id = CapabilityId::new(leaf.id()).expect("leaf id is valid");
        let md = metadata.clone().with("test", format!("rel::{}", leaf.id()));
        let off = |reason: Reason, note: String| MatrixRow {
            subject_kind: "capability".to_string(),
            subject: id.clone(),
            backend: target.backend().to_string(),
            version: target.version().to_string(),
            config: config.clone(),
            enabled: false,
            reason: Some(reason),
            metadata: md.clone(),
            note: note.replace(['\t', '\n'], " "),
            extra: BTreeMap::new(),
        };
        let row = match (
            &result,
            controls.positive_passed && controls.known_bad_failed,
        ) {
            (Ok(()), true) => Verdict::Exact
                .into_row(
                    id.clone(),
                    target.backend(),
                    target.version(),
                    config.clone(),
                    md.clone(),
                    controls,
                )
                .expect("both controls hold"),
            (Ok(()), false) => off(
                Reason::Untested,
                format!("controls did not hold: {controls:?}"),
            ),
            (Err(Failure::Wrong(m)), _) => off(Reason::Wrong, m.clone()),
            (Err(Failure::Backend(e)), _) => off(Reason::Missing, e.to_string()),
        };
        out.push(Certified { leaf, row });
    }
    out
}

#[cfg(test)]
mod mutation_survivor_tests {
    //! Which known-bad controls each leaf runs, pinned leaf by leaf: a leaf with no control stays
    //! on whatever the backend does, so an emptied list is invisible to `certify` itself.
    use super::{Defect, Leaf};

    #[test]
    fn each_leaf_names_the_defects_it_must_catch() {
        for leaf in Leaf::ALL {
            let want: &[Defect] = match leaf {
                Leaf::Values => &[Defect::LossyBytes],
                Leaf::Transaction
                | Leaf::IsolationNoDirtyRead
                | Leaf::IsolationRepeatableRead
                | Leaf::IsolationSerializable
                | Leaf::Savepoint
                | Leaf::RowLock
                | Leaf::SkipLocked
                | Leaf::AdvisoryLock
                | Leaf::SessionSetting => &[Defect::NoTransactions],
                Leaf::DeadlockClassified => &[Defect::NoTransactions, Defect::UnclassifiedErrors],
                Leaf::UniqueClassified
                | Leaf::ConstraintName
                | Leaf::NotNullClassified
                | Leaf::UnavailableClassified => &[Defect::UnclassifiedErrors],
                _ => &[],
            };
            assert_eq!(leaf.defects(), want, "{}", leaf.id());
        }
    }

    #[test]
    fn the_constraint_leaves_run_an_unconstrained_control() {
        let with: Vec<&str> = Leaf::ALL
            .iter()
            .filter(|l| l.has_unconstrained_control())
            .map(|l| l.id())
            .collect();
        assert_eq!(
            with,
            [
                "rel.foreign_key",
                "rel.check_constraint",
                "rel.upsert_where",
                "rel.trigger",
                "rel.unique_index.partial",
                "rel.unique_index.expression",
                "rel.json",
                "rel.array",
                "rel.catalog",
                "rel.error.constraint_name",
                "rel.error.not_null",
            ]
        );
    }

    #[test]
    fn placeholders_and_table_options_follow_the_dialect() {
        use super::Sql;
        use crate::Dialect;
        assert_eq!(Sql(Dialect::Postgres).p(2), "$2");
        assert_eq!(Sql(Dialect::Sqlite).p(2), "?2");
        assert_eq!(Sql(Dialect::MySql).p(2), "?");
        assert_eq!(Sql(Dialect::MariaDb).p(3), "?");
        assert_eq!(Sql(Dialect::MySql).tail(), " ENGINE=InnoDB");
        assert_eq!(Sql(Dialect::MariaDb).tail(), " ENGINE=InnoDB");
        assert_eq!(Sql(Dialect::Postgres).tail(), "");
        assert_eq!(Sql(Dialect::Sqlite).tail(), "");
    }

    #[test]
    fn only_the_four_known_dialects_are_supported() {
        use super::{Failure, supported};
        use crate::{Dialect, RelError};
        for d in [
            Dialect::Postgres,
            Dialect::Sqlite,
            Dialect::MySql,
            Dialect::MariaDb,
        ] {
            assert!(supported(&d).is_ok(), "{d}");
        }
        assert!(matches!(
            supported(&Dialect::Other("duckdb".into())),
            Err(Failure::Backend(RelError::Unsupported(_)))
        ));
    }

    #[test]
    fn column_types_follow_the_dialect() {
        use super::{Sql, Ty};
        use crate::Dialect;
        let all = [
            Dialect::Postgres,
            Dialect::Sqlite,
            Dialect::MySql,
            Dialect::MariaDb,
        ];
        for d in &all {
            assert_eq!(Sql(d.clone()).ty(Ty::Int), "BIGINT", "{d}");
        }
        assert_eq!(Sql(Dialect::Postgres).ty(Ty::Text), "TEXT");
        assert_eq!(Sql(Dialect::Sqlite).ty(Ty::Text), "TEXT");
        assert_eq!(Sql(Dialect::MySql).ty(Ty::Text), "VARCHAR(255)");
        assert_eq!(Sql(Dialect::MariaDb).ty(Ty::Text), "VARCHAR(255)");
        assert_eq!(Sql(Dialect::Postgres).ty(Ty::Bytes), "BYTEA");
        assert_eq!(Sql(Dialect::Sqlite).ty(Ty::Bytes), "BLOB");
        assert_eq!(Sql(Dialect::MySql).ty(Ty::Bytes), "LONGBLOB");
        assert_eq!(Sql(Dialect::MariaDb).ty(Ty::Bytes), "LONGBLOB");
        assert_eq!(Sql(Dialect::Postgres).ty(Ty::Float), "DOUBLE PRECISION");
        assert_eq!(Sql(Dialect::Sqlite).ty(Ty::Float), "DOUBLE");
        assert_eq!(Sql(Dialect::MySql).ty(Ty::Float), "DOUBLE");
        assert_eq!(Sql(Dialect::MariaDb).ty(Ty::Float), "DOUBLE");
    }
}

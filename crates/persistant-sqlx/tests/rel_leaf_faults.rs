// SPDX-License-Identifier: MIT OR Apache-2.0
//! Conformance leaves against a real server (or SQLite) wrapped so that exactly one statement result
//! is altered, with a count that the fault really fired. Written for the leaf-internal survivors of
//! the `persistant-relational` mutation run (`serializable`, `trigger`, `json`, `session_setting`,
//! `certify_leaves`): each needs a backend that misbehaves in one named way. See `docs/MUTATION.md`.
//! Needs `PERSISTANT_TEST_DATABASE_URL` / `PERSISTANT_TEST_MYSQL_URL` (skipped without them unless
//! `PERSISTANT_REQUIRE_DATABASE=1` / `PERSISTANT_REQUIRE_MYSQL=1`).
#![allow(dead_code, unused_imports)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use persistant_relational::conformance::{Failure, Leaf, certify_leaves, run_leaf};
use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Row, Value};

/// What a hook may substitute for a statement's real result.
enum Out {
    Err(RelError),
    Count(u64),
    Rows(Vec<Row>),
}

/// One call as the hook sees it. `tx` is the isolation of the transaction it runs in, if any;
/// `commit` is true for the `commit` call itself.
struct Call<'a> {
    sql: &'a str,
    params: &'a [Value],
    tx: Option<Isolation>,
}

type Hook = dyn Fn(&Call<'_>) -> Option<Out> + Send + Sync;

#[derive(Default)]
struct Counts {
    fired: AtomicUsize,
    commits: AtomicUsize,
    rollbacks: AtomicUsize,
}

struct Fault<'a, R> {
    inner: &'a R,
    hook: Arc<Hook>,
    counts: Arc<Counts>,
}

impl<'a, R> Fault<'a, R> {
    fn new(inner: &'a R, hook: impl Fn(&Call<'_>) -> Option<Out> + Send + Sync + 'static) -> Self {
        Fault {
            inner,
            hook: Arc::new(hook),
            counts: Arc::new(Counts::default()),
        }
    }
    fn fired(&self) -> usize {
        self.counts.fired.load(Ordering::SeqCst)
    }
    fn commits(&self) -> usize {
        self.counts.commits.load(Ordering::SeqCst)
    }
}

struct FaultTx<'a, R: RelationalBackend + 'a> {
    inner: R::Tx<'a>,
    iso: Isolation,
    hook: Arc<Hook>,
    counts: Arc<Counts>,
}

fn consult(hook: &Hook, counts: &Counts, call: &Call<'_>) -> Option<Out> {
    let out = hook(call);
    if out.is_some() {
        counts.fired.fetch_add(1, Ordering::SeqCst);
    }
    out
}

impl<'f, R: RelationalBackend + 'f> RelationalBackend for Fault<'f, R> {
    type Tx<'a>
        = FaultTx<'a, R>
    where
        Self: 'a;

    fn backend(&self) -> &str {
        self.inner.backend()
    }
    fn version(&self) -> &str {
        self.inner.version()
    }
    fn dialect(&self) -> persistant_relational::Dialect {
        self.inner.dialect()
    }

    async fn execute(&self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        match consult(
            &*self.hook,
            &self.counts,
            &Call {
                sql,
                params,
                tx: None,
            },
        ) {
            Some(Out::Err(e)) => Err(e),
            Some(Out::Count(n)) => Ok(n),
            Some(Out::Rows(_)) => panic!("hook gave rows for an execute"),
            None => self.inner.execute(sql, params).await,
        }
    }

    async fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        match consult(
            &*self.hook,
            &self.counts,
            &Call {
                sql,
                params,
                tx: None,
            },
        ) {
            Some(Out::Err(e)) => Err(e),
            Some(Out::Rows(r)) => Ok(r),
            Some(Out::Count(_)) => panic!("hook gave a count for a query"),
            None => self.inner.query(sql, params).await,
        }
    }

    async fn begin(&self, isolation: Isolation) -> Result<FaultTx<'_, R>, RelError> {
        Ok(FaultTx {
            inner: self.inner.begin(isolation).await?,
            iso: isolation,
            hook: self.hook.clone(),
            counts: self.counts.clone(),
        })
    }
}

impl<'x, R: RelationalBackend + 'x> RelationalTx for FaultTx<'x, R> {
    async fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, RelError> {
        match consult(
            &*self.hook,
            &self.counts,
            &Call {
                sql,
                params,
                tx: Some(self.iso),
            },
        ) {
            Some(Out::Err(e)) => Err(e),
            Some(Out::Count(n)) => Ok(n),
            Some(Out::Rows(_)) => panic!("hook gave rows for an execute"),
            None => self.inner.execute(sql, params).await,
        }
    }

    async fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Row>, RelError> {
        match consult(
            &*self.hook,
            &self.counts,
            &Call {
                sql,
                params,
                tx: Some(self.iso),
            },
        ) {
            Some(Out::Err(e)) => Err(e),
            Some(Out::Rows(r)) => Ok(r),
            Some(Out::Count(_)) => panic!("hook gave a count for a query"),
            None => self.inner.query(sql, params).await,
        }
    }

    async fn commit(self) -> Result<(), RelError> {
        self.counts.commits.fetch_add(1, Ordering::SeqCst);
        self.inner.commit().await
    }

    async fn rollback(self) -> Result<(), RelError> {
        self.counts.rollbacks.fetch_add(1, Ordering::SeqCst);
        self.inner.rollback().await
    }
}

fn wrong_with(r: Result<(), Failure>, needle: &str) {
    match r {
        Err(Failure::Wrong(m)) => assert!(m.contains(needle), "wrong, but says {m:?}"),
        other => panic!("expected Wrong containing {needle:?}, got {other:?}"),
    }
}

/// The nth (0-based) call the predicate accepts is the one that fires.
fn nth(
    n: usize,
    pred: impl Fn(&Call<'_>) -> bool + Send + Sync + 'static,
    out: impl Fn() -> Out + Send + Sync + 'static,
) -> impl Fn(&Call<'_>) -> Option<Out> + Send + Sync + 'static {
    let seen = AtomicUsize::new(0);
    move |c| {
        if pred(c) && seen.fetch_add(1, Ordering::SeqCst) == n {
            Some(out())
        } else {
            None
        }
    }
}

/// The tests here share one server's tables (`persistant_rel_trigger` and the like), so they run one at a
/// time: each takes this lock first and holds it to its end.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(feature = "postgres")]
async fn pg() -> Option<persistant_sqlx::PgBackend> {
    let Ok(url) = std::env::var("PERSISTANT_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
        return None;
    };
    Some(persistant_sqlx::PgBackend::connect(&url).await.unwrap())
}

#[cfg(feature = "mysql")]
async fn my() -> Option<persistant_sqlx::MysqlBackend> {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return None;
    };
    Some(persistant_sqlx::MysqlBackend::connect(&url).await.unwrap())
}

fn is_update(c: &Call<'_>) -> bool {
    c.sql.starts_with("UPDATE")
}

// ---- serializable (PostgreSQL branch: write skew) ----

#[cfg(feature = "postgres")]
#[tokio::test]
async fn serializable_where_both_transactions_are_refused_is_wrong() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    let f = Fault::new(&db, |c| {
        (c.tx == Some(Isolation::Serializable) && is_update(c))
            .then_some(Out::Err(RelError::Serialization))
    });
    wrong_with(
        run_leaf(Leaf::IsolationSerializable, &f, true).await,
        "both serializable transactions were refused",
    );
    assert_eq!(f.fired(), 2, "the fault must have refused both updates");
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn serializable_where_one_transaction_is_refused_passes() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    let f = Fault::new(
        &db,
        nth(
            0,
            |c| c.tx == Some(Isolation::Serializable) && is_update(c),
            || Out::Err(RelError::Serialization),
        ),
    );
    assert_eq!(
        run_leaf(Leaf::IsolationSerializable, &f, true).await,
        Ok(())
    );
    assert_eq!(f.fired(), 1, "the fault must have refused the first update");
}

// ---- serializable (row-lock branch, MariaDB) ----

#[cfg(feature = "mysql")]
#[tokio::test]
async fn serializable_where_the_row_vanishes_from_a_lock_probe_is_wrong() {
    let _serial = SERIAL.lock().await;
    let Some(db) = my().await else { return };
    // The third `FOR UPDATE NOWAIT` read outside a transaction is the one after the serializable
    // transaction ended; it answers "no rows" instead of the one row.
    let f = Fault::new(
        &db,
        nth(
            2,
            |c| c.tx.is_none() && c.sql.contains("FOR UPDATE NOWAIT"),
            || Out::Rows(vec![]),
        ),
    );
    wrong_with(
        run_leaf(Leaf::IsolationSerializable, &f, true).await,
        "still locked after the serializable transaction ended",
    );
    assert_eq!(f.fired(), 1);
}

// ---- trigger ----

#[cfg(feature = "postgres")]
#[tokio::test]
async fn trigger_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    let f = Fault::new(
        &db,
        nth(
            0,
            |c| c.tx.is_none() && is_update(c),
            || Out::Err(RelError::Backend("unrelated failure".to_string())),
        ),
    );
    assert_eq!(
        run_leaf(Leaf::Trigger, &f, true).await,
        Err(Failure::Backend(RelError::Backend(
            "unrelated failure".to_string()
        )))
    );
    assert_eq!(f.fired(), 1);
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn trigger_leaf_drops_what_it_made_and_what_an_earlier_run_left() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    // Leftovers of an earlier run, with a different shape, so that CREATE TABLE would fail on them.
    db.execute("DROP TABLE IF EXISTS persistant_rel_trigger", &[])
        .await
        .unwrap();
    db.execute("CREATE TABLE persistant_rel_trigger (junk BIGINT)", &[])
        .await
        .unwrap();
    db.execute(
        "CREATE OR REPLACE FUNCTION persistant_rel_trigger_fn() RETURNS integer \
         LANGUAGE sql AS 'SELECT 1'",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(run_leaf(Leaf::Trigger, &db, true).await, Ok(()));
    let left = db
        .query(
            "SELECT (SELECT COUNT(*) FROM information_schema.tables \
                     WHERE table_name = 'persistant_rel_trigger') \
                  + (SELECT COUNT(*) FROM pg_proc WHERE proname = 'persistant_rel_trigger_fn')",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        left[0].int(0),
        Some(0),
        "the leaf left its table or function"
    );
}

// ---- json ----

#[cfg(feature = "postgres")]
#[tokio::test]
async fn json_unconstrained_control_on_postgres_is_decided_not_unsupported() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    wrong_with(
        run_leaf(Leaf::Json, &db, false).await,
        "text that is not JSON was accepted",
    );
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn json_filter_that_finds_the_wrong_row_is_wrong() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    // The first filter probe answers exactly one row, but not the row asked for.
    let f = Fault::new(
        &db,
        nth(
            0,
            |c| c.tx.is_none() && c.sql.starts_with("SELECT id FROM persistant_rel_json"),
            || Out::Rows(vec![Row::new(vec![Value::Int(99)])]),
        ),
    );
    wrong_with(
        run_leaf(Leaf::Json, &f, true).await,
        "filtering on a JSON field found",
    );
    assert_eq!(f.fired(), 1);
}

// ---- session_setting ----

#[cfg(feature = "postgres")]
#[tokio::test]
async fn session_setting_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    let f = Fault::new(
        &db,
        nth(
            0,
            |c| c.tx.is_none() && c.sql.starts_with("DELETE FROM persistant_rel_setting"),
            || Out::Err(RelError::Backend("unrelated failure".to_string())),
        ),
    );
    assert_eq!(
        run_leaf(Leaf::SessionSetting, &f, true).await,
        Err(Failure::Backend(RelError::Backend(
            "unrelated failure".to_string()
        )))
    );
    assert_eq!(f.fired(), 1);
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn session_setting_leaf_commits_one_transaction_and_rolls_back_the_other() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    // A hook that never fires: the wrapper only counts commits and rollbacks.
    let f = Fault::new(&db, |_| None);
    assert_eq!(run_leaf(Leaf::SessionSetting, &f, true).await, Ok(()));
    assert_eq!(f.commits(), 1, "only the first transaction is committed");
    assert_eq!(f.counts.rollbacks.load(Ordering::SeqCst), 1);
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn session_setting_leaf_drops_what_it_made_and_what_an_earlier_run_left() {
    let _serial = SERIAL.lock().await;
    let Some(db) = pg().await else { return };
    db.execute("DROP TABLE IF EXISTS persistant_rel_setting", &[])
        .await
        .unwrap();
    db.execute("CREATE TABLE persistant_rel_setting (junk BIGINT)", &[])
        .await
        .unwrap();
    db.execute(
        "CREATE OR REPLACE FUNCTION persistant_rel_setting_fn() RETURNS integer \
         LANGUAGE sql AS 'SELECT 1'",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(run_leaf(Leaf::SessionSetting, &db, true).await, Ok(()));
    let left = db
        .query(
            "SELECT (SELECT COUNT(*) FROM information_schema.tables \
                     WHERE table_name = 'persistant_rel_setting') \
                  + (SELECT COUNT(*) FROM pg_proc WHERE proname = 'persistant_rel_setting_fn')",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        left[0].int(0),
        Some(0),
        "the leaf left its table or function"
    );
}

// ---- certify_leaves (SQLite) ----

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn a_leaf_whose_controls_do_not_hold_is_not_enabled() {
    let _serial = SERIAL.lock().await;
    use persistant_core::Config;
    use persistant_sqlx::SqliteBackend;
    let path = std::env::temp_dir().join(format!("persistant-relfault-{}.db", std::process::id()));
    let db = SqliteBackend::open(&path).await.expect("open");
    // A real CHECK violation to hand back, taken from a scratch table.
    db.execute("CREATE TABLE fault_scratch (n BIGINT CHECK (n >= 0))", &[])
        .await
        .unwrap();
    let violation = db
        .execute("INSERT INTO fault_scratch (n) VALUES (-1)", &[])
        .await
        .unwrap_err();
    assert!(matches!(violation, RelError::CheckViolation { .. }));
    db.execute("DROP TABLE fault_scratch", &[]).await.unwrap();

    // Control: on the plain backend the check leaf is enabled (its unconstrained control fails).
    let plain = certify_leaves(
        &db,
        &Config::new(),
        &Config::new(),
        &[Leaf::CheckConstraint],
    )
    .await;
    assert!(plain[0].row.enabled, "{}", plain[0].row.note);

    // The same leaf on a backend that refuses -1 even where there is no CHECK: the positive run
    // passes, and the unconstrained control passes too, so the "known-bad failed" control does not
    // hold and the row must be off.
    let v = violation.clone();
    let f = Fault::new(&db, move |c| {
        c.params
            .contains(&Value::Int(-1))
            .then(|| Out::Err(v.clone()))
    });
    let rows = certify_leaves(&f, &Config::new(), &Config::new(), &[Leaf::CheckConstraint]).await;
    assert!(f.fired() >= 2, "both runs must have met the fault");
    assert!(
        !rows[0].row.enabled,
        "enabled although the unconstrained control passed"
    );
    assert!(
        rows[0].row.note.contains("controls did not hold"),
        "{}",
        rows[0].row.note
    );
    let _ = std::fs::remove_file(&path);
}

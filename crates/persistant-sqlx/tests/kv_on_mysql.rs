// SPDX-License-Identifier: MIT OR Apache-2.0
//! The relational driver and `KvOnRelational` against a real MySQL (statements written in
//! PostgreSQL SQL and translated by UniSQL).
//!
//! Needs `PERSISTANT_TEST_MYSQL_URL`. Without it these tests print a note and pass, **unless**
//! `PERSISTANT_REQUIRE_MYSQL=1` (set by the CI job that provides a server).
#![cfg(feature = "mysql")]

use persistant_core::Config;
use persistant_kv::conformance::certify;
use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::{Dialect, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::MysqlBackend;

/// The tests share one server, and the key-value adapter keeps one table with fixed key prefixes:
/// two tests certifying at once would delete each other's keys. One at a time.
static SERVER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The server under test is MariaDB (`PERSISTANT_TEST_MYSQL_FLAVOR=mariadb`), not MySQL.
fn mariadb() -> bool {
    std::env::var("PERSISTANT_TEST_MYSQL_FLAVOR").as_deref() == Ok("mariadb")
}

fn flavor() -> &'static str {
    if mariadb() { "mariadb" } else { "mysql" }
}

async fn backend() -> Option<MysqlBackend> {
    match std::env::var("PERSISTANT_TEST_MYSQL_URL") {
        Ok(url) => Some(MysqlBackend::connect(&url).await.expect("connect")),
        Err(_) => {
            assert!(
                std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
                "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
            );
            eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
            None
        }
    }
}

#[tokio::test]
async fn statements_parameters_and_values_round_trip() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    // The same tests run against MariaDB when `PERSISTANT_TEST_MYSQL_URL` names one.
    if mariadb() {
        assert_eq!(db.dialect(), Dialect::MariaDb);
        assert!(
            db.version().starts_with("11."),
            "version {:?}",
            db.version()
        );
    } else {
        assert_eq!(db.dialect(), Dialect::MySql);
        assert!(db.version().starts_with("8."), "version {:?}", db.version());
    }
    let rows = db
        .query(
            "SELECT CAST(? AS SIGNED), CAST(? AS CHAR CHARACTER SET utf8mb4), CAST(? AS BINARY), CAST(? AS DOUBLE)",
            &[
                Value::Int(-7),
                Value::Text("ünï".into()),
                Value::Bytes(vec![0, 255, 1]),
                Value::Float(1.5),
            ],
        )
        .await
        .unwrap();
    assert_eq!(rows[0].values[0], Value::Int(-7));
    assert_eq!(rows[0].values[1], Value::Text("ünï".into()));
    assert_eq!(rows[0].values[2], Value::Bytes(vec![0, 255, 1]));
    assert_eq!(rows[0].values[3], Value::Float(1.5));
}

#[tokio::test]
async fn errors_are_classified_and_a_dropped_transaction_rolls_back() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    db.execute("DROP TABLE IF EXISTS persistant_t_errors", &[])
        .await
        .unwrap();
    db.execute(
        "CREATE TABLE persistant_t_errors (id BIGINT PRIMARY KEY, n BIGINT NOT NULL) ENGINE=InnoDB",
        &[],
    )
    .await
    .unwrap();
    db.execute("INSERT INTO persistant_t_errors VALUES (1, 1)", &[])
        .await
        .unwrap();
    let dup = db
        .execute("INSERT INTO persistant_t_errors VALUES (1, 2)", &[])
        .await;
    assert!(
        matches!(dup, Err(RelError::UniqueViolation { .. })),
        "{dup:?}"
    );
    {
        let mut tx = db
            .begin(persistant_relational::Isolation::ReadCommitted)
            .await
            .unwrap();
        tx.execute("INSERT INTO persistant_t_errors VALUES (3, 3)", &[])
            .await
            .unwrap();
    }
    let n = db
        .query("SELECT COUNT(*) FROM persistant_t_errors", &[])
        .await
        .unwrap();
    assert_eq!(
        n[0].values,
        vec![Value::Int(1)],
        "a dropped transaction must roll back"
    );
    db.execute("DROP TABLE persistant_t_errors", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn kv_on_mysql_certifies_every_leaf_on() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let kv = KvOnRelational::open(db).await.expect("open");
    kv.put("a", b"1".to_vec(), None).await.unwrap();
    assert_eq!(kv.get("a").await.unwrap().as_deref(), Some(&b"1"[..]));
    let config = Config::new().with("dialect", flavor());
    let rows = certify(&kv, &config, &Config::new()).await;
    // kv.bounded_call is off here by design: no call timeout is configured on this backend.
    let off: Vec<_> = rows
        .iter()
        .filter(|c| !c.row.enabled && c.leaf != persistant_kv::conformance::Leaf::BoundedCall)
        .map(|c| format!("{}: {:?} {}", c.leaf.id(), c.row.reason, c.row.note))
        .collect();
    assert!(off.is_empty(), "leaves off on MySQL: {off:#?}");
}

/// With a call timeout configured, `kv.bounded_call` is on: a batch blocked on the batch row's lock
/// by another session returns the timeout within the bound and leaves nothing applied.
#[tokio::test]
async fn kv_on_mysql_declares_bounded_call_when_a_timeout_is_set() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let bound = std::time::Duration::from_millis(3000);
    let kv = KvOnRelational::open(persistant_sqlx::Bounded::new(db, bound))
        .await
        .expect("open");
    let config = Config::new()
        .with("dialect", flavor())
        .with("call_timeout_ms", "3000");
    let rows = persistant_kv::conformance::certify_leaves(
        &kv,
        &config,
        &Config::new(),
        &[persistant_kv::conformance::Leaf::BoundedCall],
    )
    .await;
    assert!(rows[0].row.enabled, "{}", rows[0].row.note);
}

/// The fact `KvOnRelational::claim_two_step` is written around. If sqlx ever stops setting
/// `CLIENT_FOUND_ROWS` this fails, and the two-step can go back to one statement.
#[tokio::test]
async fn an_upsert_cannot_say_whether_it_stored() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    db.execute("DROP TABLE IF EXISTS persistant_t_upsert", &[])
        .await
        .unwrap();
    db.execute(
        "CREATE TABLE persistant_t_upsert (k BIGINT PRIMARY KEY, v BIGINT NOT NULL) ENGINE=InnoDB",
        &[],
    )
    .await
    .unwrap();
    let up = |k: i64, v: i64, set: &'static str| {
        let db = &db;
        async move {
            db.execute(
                &format!("INSERT INTO persistant_t_upsert VALUES (?, ?) ON DUPLICATE KEY UPDATE v = {set}"),
                &[Value::Int(k), Value::Int(v)],
            )
            .await
            .unwrap()
        }
    };
    assert_eq!(up(1, 1, "v").await, 1, "insert");
    assert_eq!(
        up(1, 1, "v").await,
        1,
        "existing row, nothing changed: 1 under CLIENT_FOUND_ROWS, 0 without"
    );
    assert_eq!(up(1, 2, "5").await, 2, "existing row, changed");
    db.execute("DROP TABLE persistant_t_upsert", &[])
        .await
        .unwrap();
}

/// Stage 2: the sampled-concurrency leaves, one attempt per run, five runs. One wrong run in five
/// is a flaky contract, not a pass. (Real-time leaves are left out: a stalled CI machine would fail
/// them for the wrong reason; `certify` retries those.)
#[tokio::test]
async fn the_concurrency_leaves_are_exact_on_every_run() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    use persistant_kv::conformance::Leaf;
    use persistant_kv::stats::measure;
    let kv = KvOnRelational::open(db).await.expect("open");
    let leaves = [
        Leaf::PutIfAbsent,
        Leaf::CompareAndSwap,
        Leaf::CompareAndDelete,
        Leaf::Take,
        Leaf::Index,
        Leaf::BatchRollback,
        Leaf::BatchConcurrentRead,
        Leaf::OptimisticSequence,
        Leaf::AbsentRace,
    ];
    for s in measure(&kv, &leaves, 5).await {
        assert!(
            s.is_exact(),
            "{}: {}/{} runs passed, {} wrong, {} errored; first failure: {:?}",
            s.leaf.id(),
            s.passed,
            s.runs,
            s.wrong,
            s.errored,
            s.first_failure
        );
    }
}

/// The relational contract (`persistant_relational::conformance`) on mysql: every leaf on, with its
/// known-bad controls caught.
#[tokio::test]
async fn the_relational_leaves_certify_on() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let config = Config::new().with("dialect", flavor());
    let rows = persistant_relational::conformance::certify(&db, &config, &Config::new()).await;
    let off: Vec<_> = rows
        .iter()
        .filter(|c| !c.row.enabled)
        .map(|c| format!("{}: {:?} {}", c.leaf.id(), c.row.reason, c.row.note))
        .collect();
    // MySQL spells the guarded upsert `ON DUPLICATE KEY UPDATE n = IF(..)`, so that leaf is on.
    // Its `GET_LOCK` belongs to the connection, not the transaction, so `rel.advisory_lock` (a lock a
    // transaction holds until it ends) is honestly missing, and so is `rel.session_setting` (a `@variable`
    // also belongs to the connection). Neither engine has a partial index, and
    // MariaDB has no index on an expression either. Neither has an array column. The driver reports
    // no constraint name on either.
    let ids: Vec<&str> = off.iter().map(|o| o.split(':').next().unwrap()).collect();
    let mut missing = vec!["rel.advisory_lock", "rel.unique_index.partial"];
    if flavor() == "mariadb" {
        missing.push("rel.unique_index.expression");
    }
    missing.extend([
        "rel.session_setting",
        "rel.array",
        "rel.error.constraint_name",
    ]);
    assert_eq!(ids, missing, "leaves off on {}: {off:#?}", flavor());
    assert!(off.iter().all(|o| o.contains("Some(Missing)")), "{off:#?}");
}

/// The migration ledger (`persistant_relational::migrate_conformance`) on mysql, in a scratch database
/// so the ledger is the test own. MySQL commits DDL implicitly, so exactly `rel.migrate.ddl_atomic` is off.
#[tokio::test]
async fn the_migration_leaves_certify_on() {
    let Some(admin) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let url = std::env::var("PERSISTANT_TEST_MYSQL_URL").unwrap();
    admin
        .execute("DROP DATABASE IF EXISTS persistant_mig_leaves", &[])
        .await
        .unwrap();
    admin
        .execute("CREATE DATABASE persistant_mig_leaves", &[])
        .await
        .unwrap();
    // The same server and credentials, the scratch database.
    let (head, tail) = url.split_once('?').unwrap_or((url.as_str(), ""));
    let base = head.rsplit_once('/').unwrap().0;
    let scoped = if tail.is_empty() {
        format!("{base}/persistant_mig_leaves")
    } else {
        format!("{base}/persistant_mig_leaves?{tail}")
    };
    let db = persistant_sqlx::MysqlBackend::connect(&scoped)
        .await
        .unwrap();
    let config = Config::new().with("dialect", flavor());
    let rows =
        persistant_relational::migrate_conformance::certify(&db, &config, &Config::new()).await;
    let off: Vec<_> = rows
        .iter()
        .filter(|c| !c.row.enabled)
        .map(|c| format!("{}: {:?} {}", c.leaf.id(), c.row.reason, c.row.note))
        .collect();
    assert_eq!(
        off.len(),
        1,
        "only rel.migrate.ddl_atomic is off on mysql: {off:#?}"
    );
    assert!(
        off[0].starts_with("rel.migrate.ddl_atomic: Some(Missing)"),
        "{off:#?}"
    );
    assert_eq!(
        rows.len(),
        persistant_relational::migrate_conformance::MigrateLeaf::ALL.len()
    );

    // A failed migration must not wedge the next run. sqlx holds a session advisory lock for a run and does
    // not release it on failure; without ending that session the next run, on another pooled connection,
    // waited for it forever (measured on MySQL 8.4: 550 s and counting).
    use persistant_relational::{MigrateError, Migrates, Migration};
    for t in ["persistant_wedge_t", "_sqlx_migrations"] {
        db.execute(&format!("DROP TABLE IF EXISTS {t}"), &[])
            .await
            .unwrap();
    }
    let bad = [
        Migration::new(
            1,
            "t",
            "CREATE TABLE persistant_wedge_t (id BIGINT PRIMARY KEY)",
        ),
        Migration::new(
            2,
            "bad",
            "INSERT INTO persistant_wedge_t (id) VALUES (1); INSERT INTO persistant_wedge_t (id) VALUES (1)",
        ),
    ];
    assert!(matches!(
        db.migrate(&bad).await,
        Err(MigrateError::Failed { version: 2, .. })
    ));
    let good = [
        bad[0].clone(),
        Migration::new(2, "good", "INSERT INTO persistant_wedge_t (id) VALUES (1)"),
    ];
    let next = tokio::time::timeout(std::time::Duration::from_secs(30), db.migrate(&good))
        .await
        .expect("the run after a failed migration waited on a lock the failed run left behind");
    assert_eq!(next.unwrap().applied, vec![2]);
    for t in ["persistant_wedge_t", "_sqlx_migrations"] {
        db.execute(&format!("DROP TABLE IF EXISTS {t}"), &[])
            .await
            .unwrap();
    }
}

/// `kv.in_relational_transaction` on this server, with its controls.
#[tokio::test]
async fn kv_operations_join_the_callers_transaction() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let kv = KvOnRelational::open(db).await.expect("open");
    let row = persistant_kv::tx_conformance::certify(&kv, &Config::new(), &Config::new()).await;
    assert!(row.enabled, "{:?} {}", row.reason, row.note);
}

/// The table `KvOnRelational` creates through UniSQL has the columns of the statement it used to be
/// written as, as this server reports them. The one-byte-shorter key shows the comparison can fail.
#[tokio::test]
async fn translated_table_has_the_hand_written_columns() {
    let Some(db) = backend().await else { return };
    let _serial = SERVER.lock().await;
    let hand = |name: &str, key: u32| {
        format!(
            "CREATE TABLE {name} (k VARBINARY({key}) NOT NULL PRIMARY KEY, v LONGBLOB NOT NULL, \
             expires_ms BIGINT) ENGINE=InnoDB"
        )
    };
    for t in ["persistant_kv", "persistant_t_hand", "persistant_t_short"] {
        db.execute(&format!("DROP TABLE IF EXISTS {t}"), &[])
            .await
            .unwrap();
    }
    db.execute(&hand("persistant_t_hand", 1024), &[])
        .await
        .unwrap();
    db.execute(&hand("persistant_t_short", 1023), &[])
        .await
        .unwrap();
    KvOnRelational::open(backend().await.unwrap())
        .await
        .unwrap();

    let mut shapes = Vec::new();
    for t in ["persistant_kv", "persistant_t_hand", "persistant_t_short"] {
        let rows = db
            .query(
                "SELECT CAST(c.column_name AS CHAR), CAST(c.column_type AS CHAR), \
                 CAST(c.is_nullable AS CHAR), CAST(c.column_key AS CHAR), CAST(t.engine AS CHAR) \
                 FROM information_schema.columns c JOIN information_schema.tables t \
                 ON t.table_schema = c.table_schema AND t.table_name = c.table_name \
                 WHERE c.table_schema = DATABASE() AND c.table_name = ? ORDER BY c.ordinal_position",
                &[Value::Text(t.into())],
            )
            .await
            .unwrap();
        assert_eq!(rows.len(), 3, "{t}");
        shapes.push(rows.into_iter().map(|r| r.values).collect::<Vec<_>>());
    }
    assert_eq!(shapes[0], shapes[1]);
    assert_ne!(shapes[0], shapes[2]);
    for t in ["persistant_t_hand", "persistant_t_short"] {
        db.execute(&format!("DROP TABLE {t}"), &[]).await.unwrap();
    }
}

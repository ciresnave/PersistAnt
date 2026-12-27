// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant_relational::conformance::Defective` on a real SQLite file: the wrapper must pass
//! everything through unchanged except the one thing its `Defect` breaks. Written for the
//! survivors of the mutation run of `persistant-relational` (the wrapper's pass-through methods
//! and `lossy`); see `docs/MUTATION.md`.
#![cfg(feature = "sqlite")]

use persistant_relational::conformance::{Defect, Defective};
use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::SqliteBackend;

async fn open(tag: &str) -> (SqliteBackend, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "persistant-reldef-{tag}-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    (SqliteBackend::open(&path).await.expect("open"), path)
}

fn cleanup(path: &std::path::Path) {
    for ext in ["", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        let _ = std::fs::remove_file(p);
    }
}

async fn count(db: &SqliteBackend) -> i64 {
    db.query("SELECT COUNT(*) FROM t", &[]).await.unwrap()[0]
        .int(0)
        .unwrap()
}

#[tokio::test]
async fn the_wrapper_names_the_wrapped_backend() {
    let (db, path) = open("name").await;
    let w = Defective::new(&db, Defect::LossyBytes);
    assert_eq!(w.backend(), db.backend());
    assert_eq!(w.version(), db.version());
    assert!(!w.backend().is_empty() && w.backend() != "xyzzy");
    assert!(!w.version().is_empty() && w.version() != "xyzzy");
    drop(db);
    cleanup(&path);
}

#[tokio::test]
async fn statements_pass_through_with_their_counts_and_rows() {
    let (db, path) = open("pass").await;
    let w = Defective::new(&db, Defect::LossyBytes);
    w.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, b BLOB)", &[])
        .await
        .unwrap();
    // Two rows: a stub returning Ok(0) or Ok(1) is told apart from the real count.
    let n = w
        .execute("INSERT INTO t (id, b) VALUES (1, NULL), (2, NULL)", &[])
        .await
        .unwrap();
    assert_eq!(n, 2);
    let rows = w.query("SELECT id FROM t ORDER BY id", &[]).await.unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].int(0), Some(1));
    assert_eq!(rows[1].int(0), Some(2));
    drop(db);
    cleanup(&path);
}

#[tokio::test]
async fn lossy_bytes_cut_a_byte_parameter_to_its_first_byte_and_nothing_else() {
    let (db, path) = open("lossy").await;
    db.execute(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, b BLOB, n INTEGER)",
        &[],
    )
    .await
    .unwrap();
    let w = Defective::new(&db, Defect::LossyBytes);
    w.execute(
        "INSERT INTO t (id, b, n) VALUES (1, ?1, ?2)",
        &[Value::Bytes(vec![9, 8, 7]), Value::Int(5)],
    )
    .await
    .unwrap();
    let r = db.query("SELECT b, n FROM t", &[]).await.unwrap();
    assert_eq!(r[0].bytes(0), Some(&[9u8][..]), "the bytes are cut to one");
    assert_eq!(r[0].int(1), Some(5), "other parameters are untouched");
    // Without the defect the same statement keeps every byte (control).
    let honest = Defective::new(&db, Defect::UnclassifiedErrors);
    honest
        .execute(
            "INSERT INTO t (id, b, n) VALUES (2, ?1, ?2)",
            &[Value::Bytes(vec![9, 8, 7]), Value::Int(6)],
        )
        .await
        .unwrap();
    let r = db.query("SELECT b FROM t WHERE id = 2", &[]).await.unwrap();
    assert_eq!(r[0].bytes(0), Some(&[9u8, 8, 7][..]));
    drop(db);
    cleanup(&path);
}

#[tokio::test]
async fn a_real_transaction_commits_and_rolls_back_through_the_wrapper() {
    let (db, path) = open("real").await;
    db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    let w = Defective::new(&db, Defect::LossyBytes);
    let mut tx = w.begin(Isolation::ReadCommitted).await.unwrap();
    let n = tx
        .execute("INSERT INTO t (id) VALUES (1), (2)", &[])
        .await
        .unwrap();
    assert_eq!(n, 2);
    let rows = tx.query("SELECT id FROM t", &[]).await.unwrap();
    assert_eq!(rows.len(), 2);
    tx.commit().await.unwrap();
    assert_eq!(count(&db).await, 2, "a commit through the wrapper commits");
    let mut tx = w.begin(Isolation::ReadCommitted).await.unwrap();
    tx.execute("INSERT INTO t (id) VALUES (3)", &[])
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(
        count(&db).await,
        2,
        "a rollback through the wrapper rolls back"
    );
    drop(db);
    cleanup(&path);
}

#[tokio::test]
async fn without_transactions_statements_run_at_once_and_savepoints_are_no_ops() {
    let (db, path) = open("direct").await;
    db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    let w = Defective::new(&db, Defect::NoTransactions);
    let mut tx = w.begin(Isolation::ReadCommitted).await.unwrap();
    // The three statement kinds the stand-in transaction swallows, each answering "0 rows".
    for sql in ["SAVEPOINT s", "RELEASE s", "ROLLBACK TO s"] {
        assert_eq!(tx.execute(sql, &[]).await.unwrap(), 0, "{sql}");
    }
    // Any other statement runs for real and says how many rows it changed.
    let n = tx
        .execute("INSERT INTO t (id) VALUES (1), (2)", &[])
        .await
        .unwrap();
    assert_eq!(n, 2);
    assert_eq!(tx.query("SELECT id FROM t", &[]).await.unwrap().len(), 2);
    // No rollback: the rows are there at once, whatever the transaction does next.
    tx.rollback().await.unwrap();
    assert_eq!(count(&db).await, 2);
    let tx = w.begin(Isolation::ReadCommitted).await.unwrap();
    tx.commit().await.unwrap();
    drop(db);
    cleanup(&path);
}

#[tokio::test]
async fn unclassified_errors_come_back_as_backend_errors_only_under_that_defect() {
    let (db, path) = open("errors").await;
    db.execute("CREATE TABLE t (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    db.execute("INSERT INTO t (id) VALUES (1)", &[])
        .await
        .unwrap();
    let dup = "INSERT INTO t (id) VALUES (1)";
    let bad = Defective::new(&db, Defect::UnclassifiedErrors);
    assert!(matches!(
        bad.execute(dup, &[]).await,
        Err(RelError::Backend(_))
    ));
    let ok = Defective::new(&db, Defect::LossyBytes);
    assert!(matches!(
        ok.execute(dup, &[]).await,
        Err(RelError::UniqueViolation { .. })
    ));
    drop(db);
    cleanup(&path);
}

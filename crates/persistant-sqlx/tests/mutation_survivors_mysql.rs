// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `persistant-sqlx/src/mysql.rs`
//! (see `docs/MUTATION.md`). Each test names the mutant it kills. Needs
//! `PERSISTANT_TEST_MYSQL_URL`; skipped without it unless `PERSISTANT_REQUIRE_MYSQL=1`.
#![cfg(feature = "mysql")]

use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::{Migrates, Migration, MysqlBackend};
use sha2::{Digest, Sha384};

async fn connect() -> Option<MysqlBackend> {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return None;
    };
    Some(MysqlBackend::connect(&url).await.expect("connect"))
}

fn maria() -> bool {
    std::env::var("PERSISTANT_TEST_MYSQL_FLAVOR").as_deref() == Ok("mariadb")
}

async fn signal(db: &MysqlBackend, errno: u32) -> RelError {
    db.execute(
        &format!("SIGNAL SQLSTATE '45000' SET MYSQL_ERRNO = {errno}, MESSAGE_TEXT = 'on purpose'"),
        &[],
    )
    .await
    .unwrap_err()
}

/// Kills the `classify` arms `Some(1213)` (deadlock) and `Some(1205)` (lock wait timeout).
#[tokio::test]
async fn deadlock_and_lock_timeout_keep_their_class() {
    let Some(db) = connect().await else { return };
    assert!(matches!(signal(&db, 1213).await, RelError::Deadlock));
    assert!(matches!(signal(&db, 1205).await, RelError::Serialization));
    // control: another number is the generic backend error
    assert!(matches!(signal(&db, 1234).await, RelError::Backend(_)));
}

/// Kills the `Io | PoolTimedOut | PoolClosed` arm of `classify`.
#[tokio::test]
async fn a_closed_pool_is_unavailable() {
    let Some(db) = connect().await else { return };
    db.pool().close().await;
    let e = db.query("SELECT 1", &[]).await.unwrap_err();
    assert!(matches!(e, RelError::Unavailable(_)), "{e:?}");
}

/// Kills `backend` -> `""` / `"xyzzy"`, the deleted `MariaDb` arm, and `version` -> `""` / `"xyzzy"`.
#[tokio::test]
async fn it_names_itself_and_its_server() {
    let Some(db) = connect().await else { return };
    assert_eq!(db.backend(), if maria() { "mariadb" } else { "mysql" });
    let full: String = sqlx::query_scalar("SELECT VERSION()")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(db.version(), full.split(['-', ' ']).next().unwrap());
    assert!(db.version().chars().next().unwrap().is_ascii_digit());
}

/// Kills `connection_is_encrypted` -> `Ok(true)` and the deleted `!` (a connection made with TLS
/// off is not encrypted) and `-> Ok(false)` (a default connection, TLS required, is). The server
/// under test offers TLS, or the default connect below would fail.
#[tokio::test]
async fn the_server_reports_whether_the_connection_is_encrypted() {
    let Some(db) = connect().await else { return };
    assert!(
        db.connection_is_encrypted().await.unwrap(),
        "the default policy requires TLS"
    );
    let url = std::env::var("PERSISTANT_TEST_MYSQL_URL").unwrap();
    let plain = MysqlBackend::connect_with(
        &persistant_relational::ConnectionSecret::literal(url),
        &persistant_sqlx::ConnectOptions::default().with_tls(persistant_sqlx::TlsPolicy::Disable),
    )
    .await
    .unwrap();
    assert!(!plain.connection_is_encrypted().await.unwrap());
}

/// Kills `MysqlTx::execute -> Ok(0)` and `MysqlTx::query -> Ok(vec![])` (both timeouts in the run),
/// and `MysqlTx::rollback -> Ok(())`: dropping the transaction rolls back too, so the rollback is
/// observed on a connection the server has killed, where it must fail.
#[tokio::test]
async fn a_transaction_executes_reads_and_rolls_back() {
    let Some(db) = connect().await else { return };
    let table = format!("pa_mut_tx_{}", std::process::id());
    db.execute(&format!("DROP TABLE IF EXISTS {table}"), &[])
        .await
        .unwrap();
    db.execute(&format!("CREATE TABLE {table} (n INT)"), &[])
        .await
        .unwrap();
    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    let n = tx
        .execute(&format!("INSERT INTO {table} VALUES (7), (8)"), &[])
        .await
        .unwrap();
    assert_eq!(n, 2, "rows affected");
    let n = tx
        .execute(&format!("INSERT INTO {table} VALUES (?)"), &[Value::Int(9)])
        .await
        .unwrap();
    assert_eq!(n, 1, "rows affected with a parameter");
    let rows = tx.query("SELECT CONNECTION_ID() AS id", &[]).await.unwrap();
    assert_eq!(rows.len(), 1, "the transaction's query returns its rows");
    let id = rows[0].get::<i64>(0).unwrap();
    let rows = tx
        .query(&format!("SELECT n FROM {table} ORDER BY n"), &[])
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    db.execute(&format!("KILL {id}"), &[]).await.unwrap();
    assert!(
        tx.rollback().await.is_err(),
        "a rollback on a connection the server killed is an error"
    );
    // control: a rollback on a live connection is Ok
    let tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    tx.rollback().await.unwrap();
    db.execute(&format!("DROP TABLE {table}"), &[])
        .await
        .unwrap();
}

fn two() -> Vec<Migration> {
    vec![
        Migration::new(
            1,
            "create",
            "CREATE TABLE pa_mut_things (id INT PRIMARY KEY)",
        ),
        Migration::new(
            2,
            "index",
            "CREATE INDEX pa_mut_things_id ON pa_mut_things (id)",
        ),
    ]
}

/// Kills `applied_checksums` -> `Ok(vec![..])` (all variants) and `applied_versions` -> `Ok(vec![])`
/// / `[0]` / `[1]`: in a database of its own the ledger starts absent and ends as migrate wrote it.
#[tokio::test]
async fn the_ledger_reads_return_what_migrate_wrote() {
    let Some(db) = connect().await else { return };
    let name = format!("pa_mut_led_{}", std::process::id());
    db.execute(&format!("DROP DATABASE IF EXISTS {name}"), &[])
        .await
        .unwrap();
    db.execute(&format!("CREATE DATABASE {name}"), &[])
        .await
        .unwrap();
    let url = std::env::var("PERSISTANT_TEST_MYSQL_URL").unwrap();
    let (base, _) = url.rsplit_once('/').unwrap();
    let scoped = MysqlBackend::connect(&format!("{base}/{name}"))
        .await
        .unwrap();
    assert!(scoped.applied_versions().await.unwrap().is_empty());
    assert!(scoped.applied_checksums().await.unwrap().is_empty());
    scoped.migrate(&two()).await.unwrap();
    assert_eq!(scoped.applied_versions().await.unwrap(), vec![1, 2]);
    let want: Vec<(i64, Vec<u8>)> = two()
        .iter()
        .map(|m| (m.version, Sha384::digest(m.sql.as_bytes()).to_vec()))
        .collect();
    assert_eq!(scoped.applied_checksums().await.unwrap(), want);
    scoped.pool().close().await;
    db.execute(&format!("DROP DATABASE {name}"), &[])
        .await
        .unwrap();
}

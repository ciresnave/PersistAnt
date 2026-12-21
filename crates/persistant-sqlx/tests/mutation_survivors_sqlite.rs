// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `persistant-sqlx/src/sqlite.rs`
//! (see `docs/MUTATION.md`): the error classes, the two profile accessors, the migration ledger
//! reads and a transaction rollback. Each test names the mutant it kills.

use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::{Migrates, Migration, SqliteBackend};
use sha2::{Digest, Sha384};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::time::Duration;

async fn mem() -> SqliteBackend {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    SqliteBackend::from_pool(pool).await.unwrap()
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("persistant-mut-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Kills `classify` arms "787" (foreign key), "275" (check) and "1299" (not null): each error
/// must come back as its own class, not as `Backend`.
#[tokio::test]
async fn constraint_errors_keep_their_class() {
    let db = mem().await;
    db.execute("CREATE TABLE parent (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    db.execute(
        "CREATE TABLE child (id INTEGER PRIMARY KEY, p INTEGER REFERENCES parent(id), \
         n INTEGER CHECK (n > 0), m TEXT NOT NULL DEFAULT 'x')",
        &[],
    )
    .await
    .unwrap();
    let fk = db
        .execute("INSERT INTO child (id, p, n) VALUES (1, 99, 1)", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(fk, RelError::ForeignKeyViolation { .. }),
        "foreign key: {fk:?}"
    );
    let ck = db
        .execute("INSERT INTO child (id, n) VALUES (2, 0)", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(ck, RelError::CheckViolation { .. }),
        "check: {ck:?}"
    );
    let nn = db
        .execute("INSERT INTO child (id, n, m) VALUES (3, 1, NULL)", &[])
        .await
        .unwrap_err();
    assert!(
        matches!(nn, RelError::NotNullViolation { .. }),
        "not null: {nn:?}"
    );
    // control: a row that breaks nothing goes in
    db.execute("INSERT INTO child (id, n) VALUES (4, 1)", &[])
        .await
        .unwrap();
}

/// Kills the `Io | PoolTimedOut | PoolClosed` arm of `classify`: a closed pool is `Unavailable`.
#[tokio::test]
async fn a_closed_pool_is_unavailable() {
    let db = mem().await;
    db.pool().close().await;
    let e = db.query("SELECT 1", &[]).await.unwrap_err();
    assert!(matches!(e, RelError::Unavailable(_)), "{e:?}");
}

/// Kills the `"5" | "6" | "261" | "517"` arm: a second connection that cannot get the write lock
/// inside its bound reports `Serialization`.
#[tokio::test]
async fn a_busy_database_is_a_serialization_error() {
    let dir = scratch("busy");
    let file = dir.join("busy.sqlite");
    let open = |ms: u64| {
        let file = file.clone();
        async move {
            let opts = SqliteConnectOptions::new()
                .filename(&file)
                .create_if_missing(true)
                .busy_timeout(Duration::from_millis(ms));
            let pool = SqlitePoolOptions::new()
                .max_connections(2)
                .connect_with(opts)
                .await
                .unwrap();
            SqliteBackend::from_pool(pool).await.unwrap()
        }
    };
    let holder = open(100).await;
    holder
        .execute("CREATE TABLE t (n INTEGER)", &[])
        .await
        .unwrap();
    let waiter = open(100).await;
    let tx = holder.begin(Isolation::Serializable).await.unwrap(); // BEGIN IMMEDIATE: the write lock
    let e = waiter
        .execute("INSERT INTO t VALUES (1)", &[])
        .await
        .unwrap_err();
    assert!(matches!(e, RelError::Serialization), "{e:?}");
    tx.rollback().await.unwrap();
    // control: with the lock released the same insert goes in
    waiter
        .execute("INSERT INTO t VALUES (1)", &[])
        .await
        .unwrap();
    drop((holder, waiter));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Kills `checkpoint_writes -> true` and `secure_delete -> true/false`.
#[tokio::test]
async fn the_profile_accessors_report_the_profile() {
    let dir = scratch("profile");
    let plain = SqliteBackend::open(dir.join("a.sqlite")).await.unwrap();
    assert!(!plain.secure_delete());
    assert!(!plain.checkpoint_writes());
    let secure = SqliteBackend::open_secure(dir.join("b.sqlite"))
        .await
        .unwrap();
    assert!(secure.secure_delete());
    assert!(!secure.checkpoint_writes());
    let wal = SqliteBackend::open_secure_wal(dir.join("c.sqlite"))
        .await
        .unwrap();
    assert!(wal.secure_delete());
    assert!(wal.checkpoint_writes());
    drop((plain, secure, wal));
    let _ = std::fs::remove_dir_all(&dir);
}

fn two() -> Vec<Migration> {
    vec![
        Migration::new(1, "create", "CREATE TABLE things (id INTEGER PRIMARY KEY)"),
        Migration::new(2, "index", "CREATE INDEX things_id ON things (id)"),
    ]
}

/// Kills `applied_checksums` -> `Ok(vec![..])` (all variants) and the `applied_versions` ones,
/// including `exists == 0` flipped: before any migration both are empty, after two they list both.
#[tokio::test]
async fn the_ledger_reads_return_what_migrate_wrote() {
    let db = mem().await;
    assert_eq!(db.applied_versions().await.unwrap(), Vec::<i64>::new());
    assert!(db.applied_checksums().await.unwrap().is_empty());
    db.migrate(&two()).await.unwrap();
    assert_eq!(db.applied_versions().await.unwrap(), vec![1, 2]);
    let want: Vec<(i64, Vec<u8>)> = two()
        .iter()
        .map(|m| (m.version, Sha384::digest(m.sql.as_bytes()).to_vec()))
        .collect();
    assert_eq!(db.applied_checksums().await.unwrap(), want);
}

/// Kills `SqliteTx::rollback -> Ok(())`: the insert must be gone afterwards.
#[tokio::test]
async fn rollback_undoes_the_writes() {
    let dir = scratch("rollback");
    let db = SqliteBackend::open(dir.join("r.sqlite")).await.unwrap();
    db.execute("CREATE TABLE t (n INTEGER)", &[]).await.unwrap();
    let mut tx = db.begin(Isolation::Serializable).await.unwrap();
    tx.execute("INSERT INTO t VALUES ($1)", &[Value::Int(1)])
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert!(db.query("SELECT n FROM t", &[]).await.unwrap().is_empty());
    // control: commit keeps it
    let mut tx = db.begin(Isolation::Serializable).await.unwrap();
    tx.execute("INSERT INTO t VALUES ($1)", &[Value::Int(2)])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(db.query("SELECT n FROM t", &[]).await.unwrap().len(), 1);
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}

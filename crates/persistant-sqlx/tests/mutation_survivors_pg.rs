// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over the PostgreSQL side of
//! `persistant-sqlx` (`lib.rs` classify, `pg.rs`; see `docs/MUTATION.md`). Each test names the
//! mutant it kills. Needs `PERSISTANT_TEST_DATABASE_URL`; skipped without it unless
//! `PERSISTANT_REQUIRE_DATABASE=1`.
#![cfg(feature = "postgres")]

use persistant_relational::{Isolation, RelError, RelationalBackend, RelationalTx, Value};
use persistant_sqlx::PgBackend;

async fn connect() -> Option<PgBackend> {
    let Ok(url) = std::env::var("PERSISTANT_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
        return None;
    };
    Some(PgBackend::connect(&url).await.expect("connect"))
}

/// Run a statement that raises `state` on purpose and hand back the error.
async fn raise(db: &PgBackend, state: &str) -> RelError {
    db.execute(
        &format!("DO $$ BEGIN RAISE EXCEPTION 'on purpose' USING ERRCODE = '{state}'; END $$"),
        &[],
    )
    .await
    .unwrap_err()
}

/// Kills the `classify` arms "23503", "23502", "40001" (lib.rs) and the `08`/`57P` guard (both its
/// replacement by `false` and `||` -> `&&`).
#[tokio::test]
async fn sqlstates_map_to_their_classes() {
    let Some(db) = connect().await else { return };
    assert!(matches!(
        raise(&db, "23503").await,
        RelError::ForeignKeyViolation { .. }
    ));
    assert!(matches!(
        raise(&db, "23502").await,
        RelError::NotNullViolation { .. }
    ));
    assert!(matches!(raise(&db, "40001").await, RelError::Serialization));
    assert!(matches!(raise(&db, "40P01").await, RelError::Deadlock));
    assert!(matches!(
        raise(&db, "08006").await,
        RelError::Unavailable(_)
    ));
    assert!(matches!(
        raise(&db, "57P01").await,
        RelError::Unavailable(_)
    ));
    // control: a code outside every arm is the generic database error
    assert!(matches!(
        raise(&db, "22012").await,
        RelError::Database { .. }
    ));
}

/// Kills the `Io | PoolTimedOut | PoolClosed` arm of `classify`.
#[tokio::test]
async fn a_closed_pool_is_unavailable() {
    let Some(db) = connect().await else { return };
    db.pool().close().await;
    let e = db.query("SELECT 1", &[]).await.unwrap_err();
    assert!(matches!(e, RelError::Unavailable(_)), "{e:?}");
}

/// Kills `backend` -> `""` / `"xyzzy"` and `version` -> `""` / `"xyzzy"`.
#[tokio::test]
async fn it_names_itself_and_its_server() {
    let Some(db) = connect().await else { return };
    assert_eq!(db.backend(), "postgres");
    let want: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(db.version(), want.split_whitespace().next().unwrap());
    assert!(db.version().chars().next().unwrap().is_ascii_digit());
}

/// Kills `UntypedNull::compatible -> false`: a NULL parameter binds on a fresh connection.
#[tokio::test]
async fn a_null_parameter_binds() {
    let Some(db) = connect().await else { return };
    let rows = db
        .query("SELECT $1::text IS NULL AS n", &[Value::Null])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].get::<bool>(0).unwrap());
}

/// Kills `PgTx::query -> Ok(vec![])` (a timeout in the run: whatever polled for rows never saw
/// any) and `PgTx::rollback -> Ok(())`: dropping the transaction would roll back too, so the
/// rollback is observed on a connection the server has terminated, where it must fail.
#[tokio::test]
async fn a_transaction_reads_and_its_rollback_is_the_servers() {
    let Some(db) = connect().await else { return };
    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    let rows = tx
        .query("SELECT 1::int8 AS one, pg_backend_pid()::int8 AS pid", &[])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "the transaction's query returns its rows");
    assert_eq!(rows[0].get::<i64>(0).unwrap(), 1);
    let pid = rows[0].get::<i64>(1).unwrap();
    let killed = db
        .query("SELECT pg_terminate_backend($1::int4)", &[Value::Int(pid)])
        .await
        .unwrap();
    assert!(killed[0].get::<bool>(0).unwrap());
    assert!(
        tx.rollback().await.is_err(),
        "a rollback on a connection the server ended is an error"
    );
    // control: a rollback on a live connection is Ok
    let tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    tx.rollback().await.unwrap();
}

/// Kills `PgBackend::connection_is_encrypted -> Ok(true)` for the plain-text container (the
/// `Ok(false)` mutant needs a TLS server: NOT EXERCISED here, see docs/MUTATION.md).
#[tokio::test]
async fn a_plain_connection_is_not_encrypted() {
    let Some(db) = connect().await else { return };
    let url = std::env::var("PERSISTANT_TEST_DATABASE_URL").unwrap();
    if url.contains("sslmode=disable") {
        assert!(!db.connection_is_encrypted().await.unwrap());
    }
}

/// Kills `scratch_run`'s deleted `!` (migrate.rs): `fresh_catalog` returns the schema the
/// migrations make (a catalog was asked for), and `verify_fresh` returns just the report.
#[tokio::test]
async fn fresh_catalog_returns_the_schema_the_migrations_make() {
    use persistant_sqlx::Migration;
    let Some(db) = connect().await else { return };
    let ms = vec![Migration::new(
        1,
        "things",
        "CREATE TABLE pa_mut_fresh_things (id INT PRIMARY KEY)",
    )];
    let catalog = db.fresh_catalog(&ms).await.unwrap();
    let shown = format!("{catalog:?}");
    assert!(shown.contains("pa_mut_fresh_things"), "{shown}");
    let report = db.verify_fresh(&ms).await.unwrap();
    assert_eq!(report.applied, vec![1]);
}

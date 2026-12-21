// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `testdb.rs` (see
//! `docs/MUTATION.md`). Each test names the mutant it kills. Needs `PERSISTANT_TEST_DATABASE_URL`;
//! skipped without it unless `PERSISTANT_REQUIRE_DATABASE=1`.
#![cfg(feature = "postgres")]

use persistant_relational::{Migration, RelationalBackend, Value};
use persistant_sqlx::{Cleanup, PgBackend, TestDb, TestDbOptions};
use sqlx::Connection;
use std::time::Duration;

async fn admin() -> Option<PgBackend> {
    match std::env::var("PERSISTANT_TEST_DATABASE_URL") {
        Ok(url) => Some(PgBackend::connect(&url).await.expect("connect")),
        Err(_) => {
            assert!(
                std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
                "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
            );
            eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
            None
        }
    }
}

async fn exists(admin: &PgBackend, name: &str) -> bool {
    let rows = admin
        .query(
            "SELECT COUNT(*) FROM pg_database WHERE datname = $1",
            &[Value::Text(name.to_string())],
        )
        .await
        .unwrap();
    rows[0].int(0) == Some(1)
}

fn unique_migrations() -> Vec<Migration> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    vec![Migration::new(
        1,
        "items",
        format!("-- {nanos}\nCREATE TABLE items (id BIGINT PRIMARY KEY)"),
    )]
}

/// Kills `TestDbOptions::from_env -> Default::default()`: the variable is read. This is the only
/// test in this file that touches `PERSISTANT_TESTDB_CLEANUP`, and the only reader of it.
#[test]
fn from_env_reads_the_cleanup_variable() {
    // SAFETY: nothing else in this process reads or writes this variable while the test runs.
    unsafe { std::env::set_var("PERSISTANT_TESTDB_CLEANUP", "DeFer") };
    let deferred = TestDbOptions::from_env().cleanup;
    unsafe { std::env::remove_var("PERSISTANT_TESTDB_CLEANUP") };
    let default = TestDbOptions::from_env().cleanup;
    assert_eq!(deferred, Cleanup::Defer);
    assert_eq!(default, Cleanup::Drop);
}

/// Kills `created_nanos`' `|| -> &&` before `!digits(nanos)`: a name with a non-numeric counter is
/// not ours, and `sweep` keeps it, while an old name with a numeric counter goes (the control).
#[tokio::test]
async fn sweep_keeps_a_name_with_a_non_numeric_counter() {
    let Some(admin) = admin().await else { return };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let old = now - 2 * 3600 * 1_000_000_000_u128;
    let pid = std::process::id();
    let ours = format!("persistant_test_{pid}_{old}_7");
    let decoys = [
        format!("persistant_test_{pid}_{old}_x"),
        format!("persistant_test_x{pid}_{old}_7"),
        format!("persistant_test_{pid}_{old}_7_8"),
    ];
    let all: Vec<&String> = std::iter::once(&ours).chain(decoys.iter()).collect();
    for n in &all {
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {n}")))
            .execute(admin.pool())
            .await
            .unwrap();
    }
    TestDb::sweep(&admin, Duration::from_secs(3600))
        .await
        .unwrap();
    assert!(!exists(&admin, &ours).await, "old and ours: dropped");
    for d in &decoys {
        assert!(exists(&admin, d).await, "{d} is not a TestDb name: kept");
    }
    for n in all {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE IF EXISTS {n} WITH (FORCE)"
        )))
        .execute(admin.pool())
        .await
        .unwrap();
    }
}

/// A connection held on the template database.
async fn hold(admin: &PgBackend, template: &persistant_sqlx::TestTemplate) -> sqlx::PgConnection {
    let options = (*admin.pool().connect_options())
        .clone()
        .database(template.name());
    sqlx::PgConnection::connect_with(&options).await.unwrap()
}

/// Kills the guard of the 55006 retry in `create_from_with` (replaced by `false`, `==` -> `!=`,
/// `<` -> `==` / `>`): the server itself waits about 5 s for the other session and then refuses with
/// 55006, so a session that lets go after 6.5 s is only survived by the retry.
#[tokio::test]
async fn a_copy_waits_for_a_session_that_lets_go_of_the_template() {
    let Some(admin) = admin().await else { return };
    let template = TestDb::template(&admin, &unique_migrations())
        .await
        .unwrap();
    let held = hold(&admin, &template).await;
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(6500)).await;
        drop(held);
    });
    let copy = TestDb::create_from(&template)
        .await
        .expect("the copy is made once the template is free");
    release.await.unwrap();
    copy.drop_database().await.unwrap();
    template.drop_database().await.unwrap();
}

/// Kills the guard replaced by `true`, `&& -> ||`, and `attempt += 1` -> `-=` / `*=`: an error that
/// is not 55006 (here: the template is gone) is returned at once, not retried. (A template that stays
/// held is not tested: the server itself waits about 5 s per attempt, so 100 attempts take minutes.)
#[tokio::test]
async fn a_copy_of_a_missing_template_fails_at_once() {
    let Some(admin) = admin().await else { return };
    let template = TestDb::template(&admin, &unique_migrations())
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "DROP DATABASE {} WITH (FORCE)",
        template.name()
    )))
    .execute(admin.pool())
    .await
    .unwrap();
    let r = tokio::time::timeout(Duration::from_secs(3), TestDb::create_from(&template))
        .await
        .expect("returns inside 3 s: a retried error would take 5 s or for ever");
    assert!(r.is_err());
}

/// Kills `TestTemplate::drop_database -> Ok(())` (the template must be gone) and `template_name`'s
/// `^ -> |` (the name is a function other releases must reproduce, so it is pinned by a value worked
/// out by hand from the documented encoding: FNV-1a over length-prefixed fields, two seeds).
#[tokio::test]
async fn a_template_has_its_pinned_name_and_drop_removes_it() {
    let Some(admin) = admin().await else { return };
    let migrations = vec![
        Migration::new(1, "items", "CREATE TABLE pa_mut_pin (id INT)"),
        Migration::new(2, "seed", "INSERT INTO pa_mut_pin VALUES (1)"),
    ];
    // Computed independently of the Rust (a short Python script over the same encoding).
    let want = "persistant_template_5e5bf78422b190415102c33ac37a4918";
    let template = TestDb::template(&admin, &migrations).await.unwrap();
    let name = template.name().to_string();
    assert_eq!(name, want);
    assert!(exists(&admin, &name).await);
    template.drop_database().await.unwrap();
    assert!(!exists(&admin, &name).await, "dropped for real");
}

// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `bridge.rs`: the plain
//! `Runner::run_query` and `run_execute` of `OnPool` and `OnConn` (the `sqlx_query!` macros call the
//! `_hinted` forms, so only a direct call reaches these). Needs `PERSISTANT_TEST_DATABASE_URL`;
//! skipped without it unless `PERSISTANT_REQUIRE_DATABASE=1`.
#![cfg(feature = "bridge")]

use persistant_relational::embed::{Binding, Query, Rendered, Target};
use persistant_relational::{Runner, Sql, Value};
use persistant_sqlx::{OnConn, OnPool};
use sqlx::Connection;

const ECHO: Sql = Query {
    params: 1,
    constructs: &[],
    rendered: &[Rendered {
        target: Target::Postgres,
        sql: "SELECT $1::int8 AS n",
        param_order: &[1],
        param_bindings: &[Binding::Scalar],
        epoch_columns: &[],
        json_columns: &[],
    }],
};

/// Inserts `$1` rows (1..=$1) into the table `pa_mut_bridge`.
const FILL: Sql = Query {
    params: 1,
    constructs: &[],
    rendered: &[Rendered {
        target: Target::Postgres,
        sql: "INSERT INTO pa_mut_bridge SELECT g FROM generate_series(1, $1) AS g",
        param_order: &[1],
        param_bindings: &[Binding::Scalar],
        epoch_columns: &[],
        json_columns: &[],
    }],
};

fn url() -> Option<String> {
    let url = std::env::var("PERSISTANT_TEST_DATABASE_URL").ok();
    if url.is_none() {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
    }
    url
}

/// Kills `OnPool::run_query -> Ok(vec![])` and `OnPool::run_execute -> Ok(0)` / `Ok(1)`: three rows
/// inserted is neither 0 nor 1.
#[tokio::test]
async fn on_pool_runs_plain_statements() {
    let Some(url) = url() else { return };
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    sqlx::query("DROP TABLE IF EXISTS pa_mut_bridge")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("CREATE TABLE pa_mut_bridge (n int8)")
        .execute(&pool)
        .await
        .unwrap();
    let rows = OnPool(&pool)
        .run_query(&ECHO, &[Value::Int(5)])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<i64>(0).unwrap(), 5);
    let n = OnPool(&pool)
        .run_execute(&FILL, &[Value::Int(3)])
        .await
        .unwrap();
    assert_eq!(n, 3);
    sqlx::query("DROP TABLE pa_mut_bridge")
        .execute(&pool)
        .await
        .unwrap();
}

/// Kills `OnConn::run_query -> Ok(vec![])` and `OnConn::run_execute -> Ok(0)` / `Ok(1)`.
#[tokio::test]
async fn on_conn_runs_plain_statements() {
    let Some(url) = url() else { return };
    let mut c = sqlx::PgConnection::connect(&url).await.unwrap();
    sqlx::query("CREATE TEMP TABLE pa_mut_bridge (n int8)")
        .execute(&mut c)
        .await
        .unwrap();
    let rows = OnConn(&mut c)
        .run_query(&ECHO, &[Value::Int(5)])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].get::<i64>(0).unwrap(), 5);
    let n = OnConn(&mut c)
        .run_execute(&FILL, &[Value::Int(3)])
        .await
        .unwrap();
    assert_eq!(n, 3);
}

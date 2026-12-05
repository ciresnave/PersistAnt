// SPDX-License-Identifier: MIT OR Apache-2.0
//! ROADMAP row 55: a MySQL `TIMESTAMP` is returned as UTC, or refused, whatever set the session's
//! `time_zone`. Needs `PERSISTANT_TEST_MYSQL_URL` (MySQL or MariaDB).
#![cfg(feature = "mysql")]

use persistant_relational::{
    Dialect, Isolation, RelError, RelationalBackend, RelationalTx, Row, Value,
};
use persistant_sqlx::MysqlBackend;
use sqlx::mysql::MySqlPoolOptions;

const STORED: &str = "2026-12-04T12:00:00Z";
const OFFSET: &str = "SET SESSION time_zone = '+05:30'";

fn refused(got: Result<Vec<Row>, RelError>) {
    let Err(RelError::Unsupported(why)) = got else {
        panic!("{got:?}");
    };
    assert!(why.contains("+05:30") && why.contains("+00:00"), "{why}");
}

fn stored(got: Result<Vec<Row>, RelError>) {
    let rows = got.expect("query");
    assert_eq!(rows, vec![Row::new(vec![Value::Text(STORED.into())])]);
}

#[tokio::test]
async fn a_timestamp_is_utc_or_refused() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return;
    };
    let table = format!("pa_tz_{}", std::process::id());
    let select = format!("SELECT c FROM {table}");
    let db = MysqlBackend::connect(&url).await.expect("connect");
    for sql in [
        format!("DROP TABLE IF EXISTS {table}"),
        format!("CREATE TABLE {table} (c TIMESTAMP NULL, d DATETIME NULL)"),
        format!("INSERT INTO {table} VALUES ('2026-12-04 12:00:00', '2026-12-04 12:00:00')"),
    ] {
        db.execute(&sql, &[]).await.expect("setup");
    }

    // The default session: the stored instant, from the pool and inside a transaction.
    stored(db.query(&select, &[]).await);
    let mut tx = db.begin(Isolation::ReadCommitted).await.expect("begin");
    stored(tx.query(&select, &[]).await);
    tx.rollback().await.expect("rollback");

    // The zone set by the URL.
    let sep = if url.contains('?') { '&' } else { '?' };
    let by_url = MysqlBackend::connect(&format!("{url}{sep}timezone=%2B05:30"))
        .await
        .expect("connect with a zone");
    refused(by_url.query(&select, &[]).await);
    let mut tx = by_url.begin(Isolation::ReadCommitted).await.expect("begin");
    refused(tx.query(&select, &[]).await);
    // No `Z` is claimed for these, so they are still returned.
    let plain = tx
        .query(&format!("SELECT d, CAST(c AS CHAR) FROM {table}"), &[])
        .await
        .expect("datetime and text");
    assert_eq!(
        plain,
        vec![Row::new(vec![
            Value::Text("2026-12-04T12:00:00".into()),
            Value::Text("2026-12-04 17:30:00".into()),
        ])]
    );
    tx.rollback().await.expect("rollback");

    // The zone set by a statement, on a pool of one connection and inside a transaction.
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("pool");
    let one = MysqlBackend::from_pool(pool).await.expect("backend");
    let mut tx = one.begin(Isolation::ReadCommitted).await.expect("begin");
    tx.execute(OFFSET, &[]).await.expect("set");
    refused(tx.query(&select, &[]).await);
    tx.execute("SET SESSION time_zone = '+00:00'", &[])
        .await
        .expect("set back");
    stored(tx.query(&select, &[]).await);
    tx.rollback().await.expect("rollback");
    one.execute(OFFSET, &[]).await.expect("set");
    refused(one.query(&select, &[]).await);

    // MariaDB: a write that returns the refused `TIMESTAMP` is not kept.
    if db.dialect() == Dialect::MariaDb {
        let insert = format!("INSERT INTO {table} (c) VALUES (NOW()) RETURNING c");
        refused(by_url.query(&insert, &[]).await);
        let count = db
            .query(&format!("SELECT COUNT(*) FROM {table}"), &[])
            .await;
        assert_eq!(count.expect("count"), vec![Row::new(vec![Value::Int(1)])]);
        assert_eq!(db.query(&insert, &[]).await.expect("utc insert").len(), 1);
        let count = db
            .query(&format!("SELECT COUNT(*) FROM {table}"), &[])
            .await;
        assert_eq!(count.expect("count"), vec![Row::new(vec![Value::Int(2)])]);
    }

    db.execute(&format!("DROP TABLE {table}"), &[])
        .await
        .expect("drop");
}

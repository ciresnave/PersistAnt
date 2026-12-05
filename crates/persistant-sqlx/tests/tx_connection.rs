// SPDX-License-Identifier: MIT OR Apache-2.0
//! `connection()` on each transaction type: a statement sqlx runs on it is part of the
//! transaction. The rolled-back round is the control: on any other connection the row would stay.

use persistant_relational::{Isolation, RelationalBackend, RelationalTx};

macro_rules! check {
    ($db:expr, $ph:literal) => {{
        let db = $db;
        let table = format!("pa_txconn_{}", std::process::id());
        db.execute(&format!("DROP TABLE IF EXISTS {table}"), &[])
            .await
            .expect("drop");
        db.execute(
            &format!("CREATE TABLE {table} (id BIGINT PRIMARY KEY)"),
            &[],
        )
        .await
        .expect("create");
        let insert = format!("INSERT INTO {table} VALUES ({})", $ph);
        for (id, commit) in [(1_i64, false), (2, true)] {
            let mut tx = db.begin(Isolation::ReadCommitted).await.expect("begin");
            sqlx::query(sqlx::AssertSqlSafe(insert.clone()))
                .bind(id)
                .execute(tx.connection())
                .await
                .expect("insert");
            let seen = tx
                .query(&format!("SELECT id FROM {table} WHERE id = {id}"), &[])
                .await
                .expect("query in tx");
            assert_eq!(seen.len(), 1, "the transaction sees its own row");
            if commit {
                tx.commit().await.expect("commit");
            } else {
                tx.rollback().await.expect("rollback");
            }
            let rows = db
                .query(&format!("SELECT id FROM {table}"), &[])
                .await
                .expect("query");
            assert_eq!(rows.len(), usize::from(commit), "commit={commit}");
        }
        db.execute(&format!("DROP TABLE {table}"), &[])
            .await
            .expect("drop");
    }};
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn sqlite() {
    let dir = std::env::temp_dir().join(format!("persistant-txconn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    let db = persistant_sqlx::SqliteBackend::open(dir.join("t.sqlite"))
        .await
        .expect("open");
    check!(db, "?1");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
        return;
    };
    let db = persistant_sqlx::PgBackend::connect(&url)
        .await
        .expect("connect");
    check!(db, "$1");
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn mysql_or_mariadb() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return;
    };
    let db = persistant_sqlx::MysqlBackend::connect(&url)
        .await
        .expect("connect");
    check!(db, "?");
}
